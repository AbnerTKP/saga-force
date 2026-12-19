//! O capturador do próprio WebRTC, que serve ao Linux. No Windows, dele vêm a lista e as miniaturas.

use super::{Fonte, Miniatura, TipoDeFonte, converter, encolher, mandar};
use crate::diario;
use livekit::webrtc::{
    desktop_capturer::{
        CaptureError, DesktopCaptureSourceType, DesktopCapturer, DesktopCapturerOptions,
    },
    video_source::native::NativeVideoSource,
};
use nucleo::qualidade::Qualidade;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

pub(super) type Preparo = ();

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

pub(super) fn fontes() -> Vec<Fonte> {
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

/// No Wayland, começar a capturar abre a pergunta do sistema, e por isso lá não há miniatura.
pub(super) fn miniatura(fonte: &Fonte, (): &mut Preparo) -> Option<Miniatura> {
    if o_sistema_pergunta() {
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

pub(super) fn rodar(
    fonte: &Fonte,
    qualidade: Qualidade,
    destino: NativeVideoSource,
    parar: &Arc<AtomicBool>,
) {
    let Some(mut c) = capturador(fonte.tipo) else {
        return diario::anotar("a captura da tela não abriu");
    };
    let mut fontes = c.get_source_list().into_iter();
    let Some(escolhida) = fontes.find(|f| o_sistema_pergunta() || f.id() == fonte.id) else {
        return diario::anotar("a tela ou a janela escolhida não está mais lá");
    };

    let acabou = parar.clone();
    let comeco = Instant::now();
    let teto = qualidade.tamanho();
    c.start_capture(Some(escolhida), move |resultado| match resultado {
        Ok(quadro) => {
            let tamanho = (quadro.width(), quadro.height());
            if let Some(imagem) = converter(quadro.data(), quadro.stride(), tamanho, teto) {
                mandar(&imagem, &destino, comeco.elapsed());
            }
        }
        // Um quadro perdido (a tela de bloqueio, a troca de resolução): o próximo vem.
        Err(CaptureError::Temporary) => {}
        Err(CaptureError::Permanent) => {
            diario::anotar("o sistema encerrou a captura da tela");
            acabou.store(true, Ordering::Relaxed);
        }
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
