//! A tela do Windows pelo Windows.Graphics.Capture. O WebRTC também o usa, mas fica parado até a placa
//! de vídeo devolver cada quadro, e só então olha o seguinte: com um jogo aberto isso leva uns 30 ms, e a
//! live não chega a 60. Aqui vários quadros viajam ao mesmo tempo, e ninguém espera por nenhum.

pub(super) use super::webrtc::fontes;
use super::{Fonte, Miniatura, TipoDeFonte, converter, encolher, mandar, webrtc};
use crate::diario;
use ::windows::{
    Graphics::{
        Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession},
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
        SizeInt32,
    },
    Win32::{
        Foundation::{E_INVALIDARG, HMODULE, HWND, LUID},
        Graphics::{
            Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_UNKNOWN},
            Direct3D11::{
                D3D11_BOX, D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                D3D11_MAP_FLAG_DO_NOT_WAIT, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE,
                D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING, D3D11CreateDevice,
                ID3D11Device, ID3D11DeviceContext, ID3D11Multithread, ID3D11Texture2D,
            },
            Dxgi::{
                Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC},
                CreateDXGIFactory1, DXGI_ERROR_WAS_STILL_DRAWING, DXGI_OUTPUT_DESC, IDXGIAdapter,
                IDXGIDevice, IDXGIFactory1,
            },
            Gdi::{
                DISPLAY_DEVICEW, EnumDisplayDevicesW, GetMonitorInfoW, HMONITOR,
                MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
            },
        },
        System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
        System::WinRT::{
            Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess},
            Graphics::Capture::IGraphicsCaptureItemInterop,
        },
        UI::WindowsAndMessaging::IsWindow,
    },
    core::{Error, Interface, Result, factory, w},
};
use livekit::webrtc::video_source::native::NativeVideoSource;
use nucleo::qualidade::Qualidade;
use std::{
    collections::VecDeque,
    ptr, slice,
    sync::{
        Arc, Once,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

/// A tela parada não manda quadro nenhum, e quem acabou de abrir a live precisa de um.
const PARADA: Duration = Duration::from_millis(200);
/// Quantos quadros podem estar a caminho da memória ao mesmo tempo.
const A_CAMINHO: usize = 4;
/// Como o Windows entrega os quadros, e quantos ele pode ter prontos.
const PISCINA: (DirectXPixelFormat, i32) = (DirectXPixelFormat::B8G8R8A8UIntNormalized, 2);
const ESPIADA: Duration = Duration::from_millis(2);
/// Quantas vezes recomeçar quando a placa de vídeo reinicia, porque o driver travou ou se atualizou.
const TENTATIVAS: u32 = 5;

/// O Windows descarrega a DLL da captura com uma thread dela ainda rodando, e aí o programa inteiro cai.
/// Acontece quando a janela gravada fecha. Carregada por nós, ela fica até o fim.
fn segurar_a_dll() {
    static UMA_VEZ: Once = Once::new();
    UMA_VEZ.call_once(|| {
        let nome = w!("GraphicsCapture.dll");
        // SAFETY: é uma DLL do Windows, procurada só na pasta dele.
        let veio = unsafe { LoadLibraryExW(nome, None, LOAD_LIBRARY_SEARCH_SYSTEM32) };
        if let Err(erro) = veio {
            diario::anotar(format!("sem a DLL da captura: {erro}"));
        }
    });
}

pub(super) fn miniatura(fonte: &Fonte, abertas: &mut Preparo) -> Option<Miniatura> {
    let nossa = Gravacao::abrir(fonte, abertas).and_then(|mut gravacao| gravacao.foto());
    nossa
        .ok()
        .flatten()
        .or_else(|| webrtc::miniatura(fonte, &mut ()))
}

pub(super) fn rodar(
    fonte: &Fonte,
    qualidade: Qualidade,
    destino: NativeVideoSource,
    parar: &Arc<AtomicBool>,
) {
    for _ in 0..TENTATIVAS {
        let mut gravacao = match Gravacao::abrir(fonte, &mut Preparo::new()) {
            Ok(gravacao) => gravacao,
            Err(erro) => {
                let porque = format!("a captura do Windows não abriu, e vai a outra: {erro}");
                diario::anotar(porque);
                return webrtc::rodar(fonte, qualidade, destino, parar);
            }
        };
        match gravacao.rodar(qualidade, &destino, parar) {
            Ok(()) => return,
            Err(erro) => diario::anotar(format!("a captura da tela caiu: {erro}")),
        }
        thread::sleep(Duration::from_millis(500));
    }
}

/// Um quadro que a placa de vídeo está copiando para a memória.
struct Viagem {
    onde: ID3D11Texture2D,
    tamanho: (u32, u32),
    quando: Duration,
}

struct Gravacao {
    placa: Placa,
    aparelho: IDirect3DDevice,
    piscina: Direct3D11CaptureFramePool,
    sessao: GraphicsCaptureSession,
    tamanho: SizeInt32,
    /// Quando a fonte mudou de tamanho, enquanto não vem um quadro no tamanho novo.
    mudou: Option<Instant>,
    viagens: VecDeque<Viagem>,
    /// As texturas que já chegaram, para usar de novo.
    livres: Vec<Viagem>,
    comeco: Instant,
    monitor: HMONITOR,
    /// Sem ela, o que se grava é o monitor inteiro.
    janela: Option<HWND>,
    item: GraphicsCaptureItem,
}

impl Gravacao {
    fn abrir(fonte: &Fonte, abertas: &mut Preparo) -> Result<Self> {
        segurar_a_dll();
        let saidas = saidas()?;
        let janelas = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
        // SAFETY: são perguntas ao Windows, que recusa a tela e a janela que não existem mais.
        let (item, monitor, janela): (GraphicsCaptureItem, _, _) = unsafe {
            match fonte.tipo {
                TipoDeFonte::Tela => {
                    let nome = nome_da_tela(fonte.id as u32);
                    let dela = saidas.iter().find(|(_, saida)| saida.DeviceName == nome);
                    let (_, saida) = dela.ok_or_else(|| Error::from(E_INVALIDARG))?;
                    (
                        janelas.CreateForMonitor(saida.Monitor)?,
                        saida.Monitor,
                        None,
                    )
                }
                TipoDeFonte::Janela => {
                    let janela = HWND(ptr::with_exposed_provenance_mut(fonte.id as usize));
                    let monitor = MonitorFromWindow(janela, MONITOR_DEFAULTTONEAREST);
                    (janelas.CreateForWindow(janela)?, monitor, Some(janela))
                }
            }
        };
        // Em notebook com duas placas, trazer o quadro da outra custa caro.
        let dona = saidas.iter().find(|(_, saida)| saida.Monitor == monitor);
        let placa = Placa::de(dona.map(|(placa, _)| placa), abertas)?;
        let dela = placa.placa.cast::<IDXGIDevice>()?;
        // SAFETY: é a mesma placa, na cara que a captura pede, e ela a segura viva.
        let aparelho: IDirect3DDevice =
            unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dela)? }.cast()?;
        let tamanho = item.Size()?;
        let (piscina, sessao) = comecar(&aparelho, &item, tamanho)?;
        Ok(Self {
            placa,
            aparelho,
            piscina,
            sessao,
            tamanho,
            mudou: None,
            viagens: VecDeque::new(),
            livres: Vec::new(),
            comeco: Instant::now(),
            monitor,
            janela,
            item,
        })
    }

    fn rodar(
        &mut self,
        qualidade: Qualidade,
        destino: &NativeVideoSource,
        parar: &AtomicBool,
    ) -> Result<()> {
        let passo = Duration::from_secs(1) / qualidade.quadros();
        let (mut proximo, mut mandado) = (Instant::now(), Instant::now());
        let mut ultimo = None;
        while !parar.load(Ordering::Relaxed) {
            if !self.existe() {
                // O monitor que some pode só ter mudado de resolução: recomeçando, ele aparece de novo.
                let Some(_) = self.janela else {
                    return Err(Error::new(E_INVALIDARG, "o monitor mudou ou foi desligado"));
                };
                diario::anotar("a janela da live fechou");
                return Ok(());
            }
            let agora = Instant::now();
            if agora + ESPIADA >= proximo && self.viagens.len() < A_CAMINHO && self.partir()? {
                // Depois de uma pausa, a conta recomeça daqui em vez de correr atrás com uma rajada.
                proximo = (proximo + passo).max(agora + passo / 2);
            }
            let teto = qualidade.tamanho();
            while let Some((imagem, quando)) =
                self.chegar(|dados, passo, tamanho| converter(dados, passo, tamanho, teto))?
            {
                if let Some(imagem) = imagem {
                    mandar(&imagem, destino, quando);
                    (ultimo, mandado) = (Some(imagem), Instant::now());
                }
            }
            // Com um quadro a caminho não se repete: ele é de antes, e chegaria fora de ordem.
            if let Some(imagem) = &ultimo
                && self.viagens.is_empty()
                && mandado.elapsed() >= PARADA
            {
                mandar(imagem, destino, self.comeco.elapsed());
                mandado = Instant::now();
            }
            thread::sleep(ESPIADA);
        }
        Ok(())
    }

    /// O Windows também avisa quando a fonte acaba, mas só a uma thread com fila de mensagens.
    fn existe(&self) -> bool {
        // SAFETY: são perguntas sobre um número, que pode já não ser de ninguém.
        unsafe {
            match self.janela {
                Some(janela) => IsWindow(Some(janela)).as_bool(),
                None => {
                    let mut dele = MONITORINFO {
                        cbSize: size_of::<MONITORINFO>() as u32,
                        ..Default::default()
                    };
                    GetMonitorInfoW(self.monitor, &mut dele).as_bool()
                }
            }
        }
    }

    /// Manda o quadro mais novo da tela para a memória. Falso quando nada mudou nela.
    fn partir(&mut self) -> Result<bool> {
        let mut novo = None;
        loop {
            match self.piscina.TryGetNextFrame() {
                Ok(quadro) => novo = Some(quadro),
                // Sem quadro, o Windows responde vazio, que aqui é um erro de código bom.
                Err(vazio) if vazio.code().is_ok() => break,
                Err(erro) => return Err(erro),
            }
        }
        let Some(quadro) = novo else {
            // Quem mudou de tamanho e ficou quieto não manda outro quadro, e o último veio cortado.
            // Recomeçando, o primeiro sempre vem.
            if self.mudou.is_some_and(|quando| quando.elapsed() >= PARADA) {
                self.fechar();
                (self.piscina, self.sessao) = comecar(&self.aparelho, &self.item, self.tamanho)?;
                self.mudou = None;
            }
            return Ok(false);
        };
        self.mudou = None;
        let quando = self.comeco.elapsed();
        let conteudo = quadro.ContentSize()?;
        // SAFETY: o quadro está vivo, e a textura é dele.
        let textura: ID3D11Texture2D = unsafe {
            let acesso = quadro.Surface()?.cast::<IDirect3DDxgiInterfaceAccess>()?;
            acesso.GetInterface()?
        };
        // A janela que cresceu ainda vem cortada neste quadro; a que encolheu, com sobra.
        let lado = |dela: i32, cabe: i32| dela.min(cabe).max(0) as u32;
        let tamanho = (
            lado(conteudo.Width, self.tamanho.Width),
            lado(conteudo.Height, self.tamanho.Height),
        );
        if tamanho.0 >= 2 && tamanho.1 >= 2 {
            let onde = self.lugar(tamanho)?;
            let pedaco = D3D11_BOX {
                right: tamanho.0,
                bottom: tamanho.1,
                back: 1,
                ..Default::default()
            };
            // SAFETY: as duas texturas são desta placa, e o pedaço cabe nas duas.
            unsafe {
                let contexto = &self.placa.contexto;
                contexto.CopySubresourceRegion(&onde, 0, 0, 0, 0, &textura, 0, Some(&pedaco));
                contexto.Flush();
            }
            self.viagens.push_back(Viagem {
                onde,
                tamanho,
                quando,
            });
        }
        quadro.Close()?;
        if conteudo != self.tamanho && conteudo.Width > 0 && conteudo.Height > 0 {
            let (pontos, quantos) = PISCINA;
            self.piscina
                .Recreate(&self.aparelho, pontos, quantos, conteudo)?;
            self.tamanho = conteudo;
            self.mudou = Some(Instant::now());
        }
        Ok(true)
    }

    /// Uma textura que o processador consegue ler, do tamanho pedido.
    fn lugar(&mut self, tamanho: (u32, u32)) -> Result<ID3D11Texture2D> {
        self.livres.retain(|livre| livre.tamanho == tamanho);
        if let Some(livre) = self.livres.pop() {
            return Ok(livre.onde);
        }
        let feitio = D3D11_TEXTURE2D_DESC {
            Width: tamanho.0,
            Height: tamanho.1,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_STAGING,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            ..Default::default()
        };
        let mut nova = None;
        // SAFETY: o feitio e o lugar da resposta vivem até a chamada voltar.
        unsafe {
            self.placa
                .placa
                .CreateTexture2D(&feitio, None, Some(&mut nova))?
        };
        Ok(nova.expect("sem erro, a textura vem"))
    }

    /// O primeiro quadro, pequeno. A janela minimizada não manda nenhum.
    fn foto(&mut self) -> Result<Option<Miniatura>> {
        while self.comeco.elapsed() < Duration::from_millis(400) {
            self.partir()?;
            let encolher = |dados: &[u8], passo, tamanho| encolher(dados, passo as usize, tamanho);
            if let Some((Some(foto), _)) = self.chegar(encolher)? {
                return Ok(Some(foto));
            }
            thread::sleep(ESPIADA);
        }
        Ok(None)
    }

    /// O quadro mais antigo a caminho, se já chegou: o que `olhar` fez dele, e de quando ele é. Os pontos
    /// vêm em BGRA, com os bytes de cada linha e o tamanho.
    fn chegar<T>(
        &mut self,
        olhar: impl FnOnce(&[u8], u32, (i32, i32)) -> Option<T>,
    ) -> Result<Option<(Option<T>, Duration)>> {
        let Some(viagem) = self.viagens.front() else {
            return Ok(None);
        };
        let (l, a) = viagem.tamanho;
        let mut mapa = D3D11_MAPPED_SUBRESOURCE::default();
        let sem_esperar = D3D11_MAP_FLAG_DO_NOT_WAIT.0 as u32;
        // SAFETY: a textura está viva, e tudo o que se lê dela é entre o `Map` e o `Unmap`.
        let imagem = unsafe {
            let contexto = &self.placa.contexto;
            let aberta = contexto.Map(
                &viagem.onde,
                0,
                D3D11_MAP_READ,
                sem_esperar,
                Some(&mut mapa),
            );
            match aberta {
                Err(erro) if erro.code() == DXGI_ERROR_WAS_STILL_DRAWING => return Ok(None),
                outra => outra?,
            }
            let quantos = mapa.RowPitch as usize * a as usize;
            let dados = slice::from_raw_parts(mapa.pData.cast::<u8>(), quantos);
            let imagem = olhar(dados, mapa.RowPitch, (l as i32, a as i32));
            contexto.Unmap(&viagem.onde, 0);
            imagem
        };
        let quando = viagem.quando;
        self.livres.extend(self.viagens.pop_front());
        Ok(Some((imagem, quando)))
    }

    fn fechar(&self) {
        let _ = self.sessao.Close();
        let _ = self.piscina.Close();
    }
}

impl Drop for Gravacao {
    fn drop(&mut self) {
        self.fechar();
    }
}

fn comecar(
    aparelho: &IDirect3DDevice,
    item: &GraphicsCaptureItem,
    tamanho: SizeInt32,
) -> Result<(Direct3D11CaptureFramePool, GraphicsCaptureSession)> {
    let (pontos, quantos) = PISCINA;
    let piscina =
        Direct3D11CaptureFramePool::CreateFreeThreaded(aparelho, pontos, quantos, tamanho)?;
    let sessao = piscina.CreateCaptureSession(item)?;
    // O Windows 10 não sabe tirar a borda amarela.
    let _ = sessao.SetIsBorderRequired(false);
    sessao.StartCapture()?;
    Ok((piscina, sessao))
}

/// O nome que o Windows dá à tela deste número, que é o que a lista do WebRTC guarda.
fn nome_da_tela(numero: u32) -> [u16; 32] {
    let mut tela = DISPLAY_DEVICEW {
        cb: size_of::<DISPLAY_DEVICEW>() as u32,
        ..Default::default()
    };
    // SAFETY: a resposta vive até a chamada voltar, e diz o próprio tamanho. Sem essa tela, fica vazia.
    unsafe { _ = EnumDisplayDevicesW(None, numero, &mut tela, 0) };
    tela.DeviceName
}

/// Os monitores ligados, cada um com a placa de vídeo que o desenha.
fn saidas() -> Result<Vec<(IDXGIAdapter, DXGI_OUTPUT_DESC)>> {
    let mut todas = Vec::new();
    // SAFETY: são perguntas a objetos vivos.
    unsafe {
        let fabrica: IDXGIFactory1 = CreateDXGIFactory1()?;
        for placa in (0..).map_while(|n| fabrica.EnumAdapters(n).ok()) {
            for saida in (0..).map_while(|n| placa.EnumOutputs(n).ok()) {
                todas.push((placa.clone(), saida.GetDesc()?));
            }
        }
    }
    Ok(todas)
}

/// Uma placa de vídeo aberta.
#[derive(Clone)]
pub(super) struct Placa {
    de: Option<LUID>,
    placa: ID3D11Device,
    contexto: ID3D11DeviceContext,
}

/// Abrir uma placa leva centenas de milissegundos: quem fotografa várias janelas seguidas abre uma vez só.
pub(super) type Preparo = Vec<Placa>;

impl Placa {
    fn de(dona: Option<&IDXGIAdapter>, abertas: &mut Preparo) -> Result<Self> {
        // SAFETY: é uma pergunta a um objeto vivo.
        let de = dona.and_then(|dona| unsafe { dona.GetDesc() }.ok());
        let de = de.map(|feitio| feitio.AdapterLuid);
        if let Some(aberta) = abertas.iter().find(|aberta| aberta.de == de) {
            return Ok(aberta.clone());
        }
        let tipo = match dona {
            Some(_) => D3D_DRIVER_TYPE_UNKNOWN,
            None => D3D_DRIVER_TYPE_HARDWARE,
        };
        let (mut placa, mut contexto) = (None, None);
        // SAFETY: as respostas vivem até as chamadas voltarem.
        unsafe {
            D3D11CreateDevice(
                dona,
                tipo,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut placa),
                None,
                Some(&mut contexto),
            )?;
            let placa: ID3D11Device = placa.expect("sem erro, a placa vem");
            // O Windows entrega os quadros de uma thread dele, pela mesma placa.
            let protegida = placa.cast::<ID3D11Multithread>()?;
            let _ = protegida.SetMultithreadProtected(true);
            abertas.push(Self {
                de,
                placa,
                contexto: contexto.expect("sem erro, o contexto vem"),
            });
        }
        Ok(abertas[abertas.len() - 1].clone())
    }
}

///   cargo test -p call -- --ignored --nocapture
#[cfg(test)]
mod testes {
    use super::*;
    use ::windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SetWindowPos,
        WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP, WS_VISIBLE,
    };

    fn esperar(o_que: &str, mut aconteceu: impl FnMut() -> bool) {
        let comeco = Instant::now();
        while !aconteceu() {
            assert!(comeco.elapsed() < Duration::from_secs(5), "{o_que}");
            thread::sleep(ESPIADA);
        }
    }

    /// Sem isto, a captura que não abre passa despercebida: a do WebRTC entra no lugar dela.
    #[test]
    #[ignore = "captura a tela deste computador"]
    fn toda_tela_abre_por_aqui() {
        let telas = fontes().into_iter().filter(|f| f.tipo == TipoDeFonte::Tela);
        for tela in telas {
            let mut gravacao = Gravacao::abrir(&tela, &mut Preparo::new()).expect(&tela.titulo);
            esperar("a tela não mandou quadro", || {
                gravacao.partir().unwrap();
                gravacao.chegar(|_, _, _| Some(())).unwrap().is_some()
            });
        }
    }

    #[test]
    #[ignore = "abre uma janela, fora da tela"]
    fn a_janela_muda_de_tamanho_e_fecha() {
        let inicial = (640, 480);
        // SAFETY: a janela é desta thread, que a fecha no fim.
        let janela = unsafe {
            CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                w!("STATIC"),
                w!("janela do teste"),
                WS_POPUP | WS_VISIBLE,
                -20_000,
                -20_000,
                inicial.0,
                inicial.1,
                None,
                None,
                None,
                None,
            )
        }
        .unwrap();
        let fonte = Fonte {
            tipo: TipoDeFonte::Janela,
            id: janela.0.expose_provenance() as u64,
            titulo: String::new(),
        };
        let mut gravacao = Gravacao::abrir(&fonte, &mut Preparo::new()).unwrap();
        for (l, a) in [inicial, (900, 700), (400, 300)] {
            let jeito = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOZORDER;
            // SAFETY: a janela está viva.
            unsafe { SetWindowPos(janela, None, 0, 0, l, a, jeito) }.unwrap();
            esperar("o quadro não veio no tamanho novo", || {
                gravacao.partir().unwrap();
                let chegou = gravacao.chegar(|_, _, tamanho| Some(tamanho)).unwrap();
                chegou.is_some_and(|(tamanho, _)| tamanho == Some((l, a)))
            });
        }
        assert!(gravacao.existe());
        // SAFETY: como acima, e ninguém a usa depois.
        unsafe { DestroyWindow(janela) }.unwrap();
        assert!(!gravacao.existe());
    }
}
