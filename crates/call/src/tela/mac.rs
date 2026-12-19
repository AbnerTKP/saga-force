//! A tela do Mac pelo ScreenCaptureKit. O WebRTC também o usa, mas abre o seletor do próprio macOS por
//! cima do nosso, e até alguém escolher nele a live fica preta.

use super::{Fonte, MINIATURA, Miniatura, TipoDeFonte, converter, encolher, mandar};
use crate::{
    diario,
    mac::{Fluxo, conteudo},
};
use livekit::webrtc::video_source::native::NativeVideoSource;
use nucleo::qualidade::{Qualidade, caber};
use objc2::{AnyThread, rc::autoreleasepool};
use objc2_core_graphics::{CGDisplayCopyDisplayMode, CGDisplayMode};
use objc2_core_media::{CMSampleBuffer, CMTime};
use objc2_core_video::{
    CVPixelBufferGetBaseAddress, CVPixelBufferGetBytesPerRow, CVPixelBufferGetHeight,
    CVPixelBufferGetWidth, CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags,
    CVPixelBufferUnlockBaseAddress, kCVPixelFormatType_32BGRA,
};
use objc2_foundation::NSArray;
use objc2_screen_capture_kit::{
    SCContentFilter, SCDisplay, SCStreamConfiguration, SCStreamOutputType,
};
use std::{
    slice,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{RecvTimeoutError, sync_channel},
    },
    time::{Duration, Instant},
};

/// A tela parada não manda quadro nenhum, e quem acabou de abrir a live precisa de um.
const PARADA: Duration = Duration::from_millis(200);

pub(super) type Preparo = ();

/// Vazia quando falta a permissão de gravar a tela.
pub(super) fn fontes() -> Vec<Fonte> {
    let eu = std::process::id() as i32;
    autoreleasepool(|_| {
        let Ok(conteudo) = conteudo() else {
            return Vec::new();
        };
        // SAFETY: são perguntas a objetos vivos.
        let (telas, janelas) = unsafe { (conteudo.displays(), conteudo.windows()) };
        let telas = telas.iter().enumerate().map(|(i, tela)| Fonte {
            tipo: TipoDeFonte::Tela,
            // SAFETY: como acima.
            id: unsafe { tela.displayID() }.into(),
            titulo: format!("Tela {}", i + 1),
        });
        let janelas = janelas.iter().filter_map(|janela| {
            // SAFETY: como acima.
            let (titulo, dono, camada, id) = unsafe {
                (
                    janela.title()?.to_string(),
                    janela.owningApplication()?.processID(),
                    janela.windowLayer(),
                    janela.windowID(),
                )
            };
            // Fora da camada zero ficam o menu, o Dock e o que flutua.
            let vale = camada == 0 && dono != eu && !titulo.trim().is_empty();
            vale.then(|| Fonte {
                tipo: TipoDeFonte::Janela,
                id: id.into(),
                titulo,
            })
        });
        telas.chain(janelas).collect()
    })
}

/// Quantos pontos de verdade há em cada ponto da tela: dois, nas telas Retina.
fn escala(tela: &SCDisplay) -> f64 {
    // SAFETY: são perguntas a um objeto vivo.
    let (id, largura) = unsafe { (tela.displayID(), tela.width()) };
    let modo = CGDisplayCopyDisplayMode(id);
    let pontos = CGDisplayMode::pixel_width(modo.as_deref());
    (pontos as f64 / largura.max(1) as f64).max(1.)
}

/// Grava a fonte sem passar do `teto`. `chegou` recebe cada quadro que mudou, em BGRA.
fn gravar(
    fonte: &Fonte,
    teto: (u32, u32),
    quadros: u32,
    acabou: Arc<AtomicBool>,
    chegou: impl Fn(&[u8], u32, (i32, i32)) + Send + Sync + 'static,
) -> Result<Fluxo, String> {
    let conteudo = conteudo()?;
    // SAFETY: todos os objetos estão vivos, e os valores são dos que o sistema aceita.
    let (filtro, ajuste) = unsafe {
        let telas = conteudo.displays();
        let principal = telas
            .firstObject()
            .ok_or("o macOS não mostrou tela nenhuma")?;
        let (filtro, tamanho, escala) = match fonte.tipo {
            TipoDeFonte::Tela => {
                let dela = telas.iter().find(|t| u64::from(t.displayID()) == fonte.id);
                let tela = dela.ok_or("esta tela não existe mais")?;
                let filtro = SCContentFilter::initWithDisplay_excludingWindows(
                    SCContentFilter::alloc(),
                    &tela,
                    &NSArray::new(),
                );
                (filtro, tela.frame().size, escala(&tela))
            }
            TipoDeFonte::Janela => {
                let janelas = conteudo.windows();
                let dela = janelas.iter().find(|j| u64::from(j.windowID()) == fonte.id);
                let janela = dela.ok_or("esta janela não existe mais")?;
                let filtro = SCContentFilter::initWithDesktopIndependentWindow(
                    SCContentFilter::alloc(),
                    &janela,
                );
                (filtro, janela.frame().size, escala(&principal))
            }
        };
        let inteiro = |lado: f64| (lado * escala).round() as u32;
        let (largura, altura) = caber((inteiro(tamanho.width), inteiro(tamanho.height)), teto);
        let ajuste = SCStreamConfiguration::new();
        ajuste.setWidth(largura as usize);
        ajuste.setHeight(altura as usize);
        // A janela que muda de tamanho no meio da live continua cabendo no quadro.
        ajuste.setScalesToFit(true);
        ajuste.setPixelFormat(kCVPixelFormatType_32BGRA);
        ajuste.setMinimumFrameInterval(CMTime::new(1, quadros as i32));
        ajuste.setShowsCursor(true);
        (filtro, ajuste)
    };
    let tipo = SCStreamOutputType::Screen;
    Fluxo::abrir(&filtro, &ajuste, tipo, acabou, move |amostra| {
        olhar(amostra, &chegou);
    })
}

/// Os pontos de um quadro. O que só avisa que nada mudou vem sem imagem.
fn olhar(amostra: &CMSampleBuffer, chegou: impl Fn(&[u8], u32, (i32, i32))) {
    const SO_LER: CVPixelBufferLockFlags = CVPixelBufferLockFlags::ReadOnly;
    // SAFETY: a amostra está viva durante a chamada, e a imagem vem retida.
    let Some(imagem) = (unsafe { amostra.image_buffer() }) else {
        return;
    };
    // SAFETY: tranca-se aqui e solta-se logo abaixo, uma vez cada.
    if unsafe { CVPixelBufferLockBaseAddress(&imagem, SO_LER) } != 0 {
        return;
    }
    let passo = CVPixelBufferGetBytesPerRow(&imagem);
    let (l, a) = (
        CVPixelBufferGetWidth(&imagem),
        CVPixelBufferGetHeight(&imagem),
    );
    let onde = CVPixelBufferGetBaseAddress(&imagem).cast::<u8>();
    if !onde.is_null() {
        // SAFETY: trancada, a imagem tem este tanto de bytes neste lugar.
        let dados = unsafe { slice::from_raw_parts(onde, passo * a) };
        chegou(dados, passo as u32, (l as i32, a as i32));
    }
    // SAFETY: como acima.
    unsafe { CVPixelBufferUnlockBaseAddress(&imagem, SO_LER) };
}

pub(super) fn miniatura(fonte: &Fonte, (): &mut Preparo) -> Option<Miniatura> {
    let (manda, chegou) = sync_channel(1);
    let ouvir = move |dados: &[u8], passo: u32, tamanho: (i32, i32)| {
        if let Some(foto) = encolher(dados, passo as usize, tamanho) {
            let _ = manda.try_send(foto);
        }
    };
    let gravado = autoreleasepool(|_| gravar(fonte, MINIATURA, 30, Arc::default(), ouvir));
    let _fluxo = gravado.ok()?;
    chegou.recv_timeout(Duration::from_millis(500)).ok()
}

pub(super) fn rodar(
    fonte: &Fonte,
    qualidade: Qualidade,
    destino: NativeVideoSource,
    parar: &Arc<AtomicBool>,
) {
    let (manda, chegou) = sync_channel(1);
    let teto = qualidade.tamanho();
    let ouvir = move |dados: &[u8], passo: u32, tamanho: (i32, i32)| {
        // Com o anterior ainda na fila, este se perde: o próximo já vem.
        if let Some(imagem) = converter(dados, passo, tamanho, teto) {
            let _ = manda.try_send(imagem);
        }
    };
    let acabou = parar.clone();
    let gravado = autoreleasepool(|_| gravar(fonte, teto, qualidade.quadros(), acabou, ouvir));
    let _fluxo = match gravado {
        Ok(fluxo) => fluxo,
        Err(erro) => return diario::anotar(format!("a captura da tela não abriu: {erro}")),
    };
    let comeco = Instant::now();
    let mut ultimo = None;
    while !parar.load(Ordering::Relaxed) {
        match chegou.recv_timeout(PARADA) {
            Ok(imagem) => ultimo = Some(imagem),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if let Some(imagem) = &ultimo {
            mandar(imagem, &destino, comeco.elapsed());
        }
    }
}

#[cfg(test)]
pub(super) mod testes {
    use super::*;
    use objc2_core_foundation::CGPoint;
    use std::thread;

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGWarpMouseCursorPosition(onde: CGPoint) -> i32;
    }

    /// Leva o cursor de um lado para o outro até ser largado. Só no GitHub: é o mouse de verdade.
    pub(crate) struct Passeio(Arc<AtomicBool>);

    impl Passeio {
        pub(crate) fn comecar() -> Self {
            let parar = Arc::new(AtomicBool::new(false));
            let para = parar.clone();
            thread::spawn(move || {
                for n in 0.. {
                    if para.load(Ordering::Relaxed) {
                        return;
                    }
                    let onde = CGPoint::new(f64::from(100 + n * 3 % 600), 300.);
                    // SAFETY: só muda o cursor de lugar.
                    unsafe { CGWarpMouseCursorPosition(onde) };
                    thread::sleep(Duration::from_millis(5));
                }
            });
            Self(parar)
        }
    }

    impl Drop for Passeio {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Relaxed);
        }
    }
}
