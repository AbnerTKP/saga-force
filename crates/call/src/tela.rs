//! A captura da tela: o capturador do próprio WebRTC, numa thread só dele.

use livekit::webrtc::{
    desktop_capturer::{
        CaptureError, DesktopCaptureSourceType, DesktopCapturer, DesktopCapturerOptions,
        DesktopFrame,
    },
    native::yuv_helper,
    prelude::*,
    video_source::native::NativeVideoSource,
};
use nucleo::qualidade::{Qualidade, caber};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TipoDeFonte {
    Tela,
    Janela,
}

/// Uma tela ou janela que dá para transmitir.
#[derive(Debug, Clone, PartialEq)]
pub struct Fonte {
    pub tipo: TipoDeFonte,
    pub id: u64,
    pub titulo: String,
}

/// No Wayland, nenhum programa vê as telas dos outros: quem pergunta o que mostrar é o sistema, quando
/// a captura começa.
#[cfg(target_os = "linux")]
fn o_sistema_pergunta() -> bool {
    let sessao = std::env::var("XDG_SESSION_TYPE").unwrap_or_default();
    sessao.starts_with("wayland") && std::env::var_os("WAYLAND_DISPLAY").is_some()
}

#[cfg(not(target_os = "linux"))]
const fn o_sistema_pergunta() -> bool {
    false
}

fn capturador(tipo: TipoDeFonte) -> Option<DesktopCapturer> {
    let mut opcoes = DesktopCapturerOptions::new(match tipo {
        #[cfg(target_os = "linux")]
        _ if o_sistema_pergunta() => DesktopCaptureSourceType::Generic,
        TipoDeFonte::Tela => DesktopCaptureSourceType::Screen,
        TipoDeFonte::Janela => DesktopCaptureSourceType::Window,
    });
    opcoes.set_include_cursor(true);
    DesktopCapturer::new(opcoes)
}

/// As telas e, depois, as janelas com título. Demora um pouco: chame fora da thread da janela.
pub fn fontes() -> Vec<Fonte> {
    if o_sistema_pergunta() {
        return vec![Fonte {
            tipo: TipoDeFonte::Tela,
            id: 0,
            titulo: "Escolher a tela ou a janela no próximo passo".into(),
        }];
    }
    let mut achadas = Vec::new();
    for tipo in [TipoDeFonte::Tela, TipoDeFonte::Janela] {
        let Some(c) = capturador(tipo) else { continue };
        for (i, f) in c.get_source_list().into_iter().enumerate() {
            let titulo = match tipo {
                // O Windows não dá nome às telas.
                TipoDeFonte::Tela => format!("Tela {}", i + 1),
                TipoDeFonte::Janela if f.title().trim().is_empty() => continue,
                TipoDeFonte::Janela => f.title(),
            };
            achadas.push(Fonte {
                tipo,
                id: f.id(),
                titulo,
            });
        }
    }
    achadas
}

/// Como uma fonte está agora, pequena: BGRA, sem sobra no fim das linhas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Miniatura {
    pub largura: u32,
    pub altura: u32,
    pub pontos: Vec<u8>,
}

const MINIATURA: (u32, u32) = (320, 180);

/// Uma foto só da fonte. Demora um pouco: chame fora da thread da janela. No Mac e no Wayland, começar a
/// capturar abre a pergunta do sistema, e por isso lá não há miniatura.
pub fn miniatura(fonte: &Fonte) -> Option<Miniatura> {
    if cfg!(target_os = "macos") || o_sistema_pergunta() {
        return None;
    }
    let mut c = capturador(fonte.tipo)?;
    let escolhida = c
        .get_source_list()
        .into_iter()
        .find(|f| f.id() == fonte.id)?;
    let (manda, chegou) = std::sync::mpsc::channel();
    c.start_capture(Some(escolhida), move |resultado| {
        if let Ok(quadro) = resultado {
            let _ = manda.send(encolher(
                quadro.data(),
                quadro.stride() as usize,
                (quadro.width(), quadro.height()),
            ));
        }
    });
    // O primeiro quadro pode vir vazio, e às vezes demora a vir.
    for _ in 0..8 {
        c.capture_frame();
        if let Ok(Some(foto)) = chegou.recv_timeout(Duration::from_millis(40)) {
            return Some(foto);
        }
    }
    None
}

/// Cada ponto da miniatura é a média dos que ele cobre: pulando pontos, o texto viraria poeira.
fn encolher(dados: &[u8], passo: usize, (l, a): (i32, i32)) -> Option<Miniatura> {
    let (l, a) = (u32::try_from(l).ok()?, u32::try_from(a).ok()?);
    if l < 2 || a < 2 || dados.len() < passo * (a as usize - 1) + l as usize * 4 {
        return None;
    }
    let escala = (f64::from(MINIATURA.0) / f64::from(l)).min(f64::from(MINIATURA.1) / f64::from(a));
    let lado = |n: u32| ((f64::from(n) * escala.min(1.)) as u32).max(1);
    let (nl, na) = (lado(l), lado(a));
    let mut pontos = Vec::with_capacity((nl * na * 4) as usize);
    let faixa = |i: u32, novo: u32, todo: u32| {
        let de = i * todo / novo;
        de as usize..((i + 1) * todo / novo).max(de + 1) as usize
    };
    for y in 0..na {
        for x in 0..nl {
            let mut soma = [0u32; 3];
            let mut quantos = 0;
            for linha in faixa(y, na, a) {
                for coluna in faixa(x, nl, l) {
                    let ponto = &dados[linha * passo + coluna * 4..][..3];
                    for (s, &p) in soma.iter_mut().zip(ponto) {
                        *s += u32::from(p);
                    }
                    quantos += 1;
                }
            }
            pontos.extend(soma.map(|s| (s / quantos) as u8));
            pontos.push(255);
        }
    }
    Some(Miniatura {
        largura: nl,
        altura: na,
        pontos,
    })
}

/// Captura até `parar` virar verdade ou a fonte acabar (a janela fechou). Nos dois casos, ao
/// terminar, `parar` é verdade.
pub(crate) fn capturar(
    fonte: Fonte,
    qualidade: Qualidade,
    destino: NativeVideoSource,
    parar: Arc<AtomicBool>,
) -> std::io::Result<thread::JoinHandle<()>> {
    thread::Builder::new().name("tela".into()).spawn(move || {
        rodar(&fonte, qualidade, destino, &parar);
        parar.store(true, Ordering::Relaxed);
    })
}

fn rodar(fonte: &Fonte, qualidade: Qualidade, destino: NativeVideoSource, parar: &Arc<AtomicBool>) {
    let Some(mut c) = capturador(fonte.tipo) else {
        return;
    };
    let mut fontes = c.get_source_list().into_iter();
    let Some(escolhida) = fontes.find(|f| o_sistema_pergunta() || f.id() == fonte.id) else {
        return;
    };

    let acabou = parar.clone();
    let comeco = Instant::now();
    c.start_capture(Some(escolhida), move |resultado| match resultado {
        Ok(quadro) => mandar(&quadro, qualidade.tamanho(), &destino, comeco),
        // Um quadro perdido (a tela de bloqueio, a troca de resolução): o próximo vem.
        Err(CaptureError::Temporary) => {}
        Err(CaptureError::Permanent) => acabou.store(true, Ordering::Relaxed),
    });

    let passo = Duration::from_secs(1) / qualidade.quadros();
    let mut proximo = Instant::now();
    while !parar.load(Ordering::Relaxed) {
        c.capture_frame();
        proximo += passo;
        let agora = Instant::now();
        if proximo > agora {
            thread::sleep(proximo - agora);
        } else {
            // Atrasou: recomeça a conta daqui em vez de correr atrás com uma rajada.
            proximo = agora;
        }
    }
}

fn mandar(quadro: &DesktopFrame, teto: (u32, u32), destino: &NativeVideoSource, comeco: Instant) {
    let (Ok(l), Ok(a)) = (
        u32::try_from(quadro.width()),
        u32::try_from(quadro.height()),
    ) else {
        return;
    };
    // Janela minimizada vem com tamanho zero ou um.
    if l < 2 || a < 2 {
        return;
    }
    let mut imagem = I420Buffer::new(l, a);
    let (py, pu, pv) = imagem.strides();
    let (y, u, v) = imagem.data_mut();
    yuv_helper::argb_to_i420(
        quadro.data(),
        quadro.stride(),
        y,
        py,
        u,
        pu,
        v,
        pv,
        quadro.width(),
        quadro.height(),
    );
    let (nl, na) = caber((l, a), teto);
    if (nl, na) != (l, a) {
        imagem = imagem.scale(nl as i32, na as i32);
    }
    destino.capture_frame(&VideoFrame {
        rotation: VideoRotation::VideoRotation0,
        timestamp_us: i64::try_from(comeco.elapsed().as_micros()).unwrap_or_default(),
        frame_metadata: None,
        buffer: imagem,
    });
}

/// Captura a primeira tela de verdade e conta os quadros. Nenhuma imagem é guardada:
///   cargo test --release -p call -- --ignored --nocapture
#[cfg(test)]
mod testes {
    use super::*;
    use futures_util::StreamExt;
    use livekit::{
        prelude::LocalVideoTrack,
        webrtc::{prelude::RtcVideoSource, video_stream::native::NativeVideoStream},
    };

    #[test]
    fn a_miniatura_encolhe_pela_media() {
        // Duas colunas brancas e duas pretas, com sobra no fim de cada linha.
        let (l, a) = (640, 720);
        let passo = l * 4 + 16;
        let mut dados = vec![9; passo * a];
        for (i, ponto) in dados.iter_mut().enumerate() {
            let coluna = i % passo / 4;
            if coluna < l {
                *ponto = if coluna % 4 < 2 { 255 } else { 0 };
            }
        }
        let foto = encolher(&dados, passo, (l as i32, a as i32)).unwrap();
        assert_eq!((foto.largura, foto.altura), (160, 180));
        assert_eq!(foto.pontos.len(), 160 * 180 * 4);
        assert_eq!(foto.pontos[..4], [127, 127, 127, 255]);
        assert_eq!(encolher(&dados, passo, (1, 1)), None);
        assert_eq!(encolher(&dados[..passo], passo, (l as i32, a as i32)), None);
    }

    #[test]
    #[ignore = "captura a tela deste computador"]
    fn cada_fonte_tem_miniatura() {
        let todas = fontes();
        let comeco = Instant::now();
        let quantas = todas.iter().filter(|f| miniatura(f).is_some()).count();
        println!("{quantas} de {} em {:?}", todas.len(), comeco.elapsed());
        assert!(quantas > 0);
    }

    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "captura a tela deste computador"]
    async fn a_tela_chega_no_tamanho_e_no_passo_pedidos() {
        let todas = fontes();
        let telas = todas.iter().filter(|f| f.tipo == TipoDeFonte::Tela).count();
        println!("{telas} tela(s) e {} janela(s)", todas.len() - telas);
        let tela = todas.into_iter().next().expect("sem tela para capturar");

        for qualidade in Qualidade::TODAS {
            let (width, height) = qualidade.tamanho();
            let fonte = NativeVideoSource::new(VideoResolution { width, height }, true);
            let faixa =
                LocalVideoTrack::create_video_track("tela", RtcVideoSource::Native(fonte.clone()));
            let mut quadros = NativeVideoStream::new(faixa.rtc_track());
            let parar = Arc::new(AtomicBool::new(false));
            let fio = capturar(tela.clone(), qualidade, fonte, parar.clone()).unwrap();

            let mut tamanho = (0, 0);
            let mut contados = 0u32;
            quadros.next().await;
            let comeco = Instant::now();
            while comeco.elapsed() < Duration::from_secs(4) {
                let Ok(Some(q)) =
                    tokio::time::timeout(Duration::from_secs(1), quadros.next()).await
                else {
                    break;
                };
                tamanho = (q.buffer.width(), q.buffer.height());
                contados += 1;
            }
            let passo = f64::from(contados) / comeco.elapsed().as_secs_f64();
            parar.store(true, Ordering::Relaxed);
            fio.join().unwrap();
            println!(
                "{}: {}x{} a {passo:.1} quadros",
                qualidade.nome(),
                tamanho.0,
                tamanho.1
            );
            assert!(tamanho.0 <= width && tamanho.1 <= height && tamanho.0 > 0);
            // Sem otimizar, e num computador sem placa de vídeo, basta que os quadros venham.
            let minimo = if cfg!(debug_assertions) { 0.1 } else { 0.8 };
            assert!(
                passo > f64::from(qualidade.quadros()) * minimo,
                "devagar demais"
            );
        }
    }
}
