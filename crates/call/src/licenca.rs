//! A licença do macOS para a câmera e o microfone, pedida antes de abrir. Sem ela, o microfone abre e só
//! entrega silêncio, e a biblioteca da câmera segue adiante sem câmera nenhuma.

use block2::RcBlock;
use objc2::runtime::Bool;
use objc2_av_foundation::{AVCaptureDevice, AVMediaTypeAudio, AVMediaTypeVideo};
use std::sync::mpsc;

#[derive(Debug, Clone, Copy)]
pub(crate) enum Aparelho {
    Camera,
    Microfone,
}

/// Na primeira vez o macOS pergunta, e aqui se espera a resposta. Depois, ele responde sozinho.
pub(crate) fn pedir(aparelho: Aparelho) -> Result<(), String> {
    // SAFETY: são constantes do sistema.
    let (tipo, nome) = unsafe {
        match aparelho {
            Aparelho::Camera => (AVMediaTypeVideo, "Câmera"),
            Aparelho::Microfone => (AVMediaTypeAudio, "Microfone"),
        }
    };
    let tipo = tipo.ok_or("o macOS não sabe o que é isto")?;
    let (manda, resposta) = mpsc::channel();
    let responder = RcBlock::new(move |deixou: Bool| {
        let _ = manda.send(deixou.as_bool());
    });
    // SAFETY: o tipo é um dos dois que o sistema aceita, e ele guarda o bloco até responder.
    unsafe { AVCaptureDevice::requestAccessForMediaType_completionHandler(tipo, &responder) };
    if resposta.recv().unwrap_or(false) {
        Ok(())
    } else {
        Err(format!(
            "o macOS não deixou. Libere em Ajustes do Sistema › Privacidade e Segurança › {nome}."
        ))
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use objc2_av_foundation::AVAuthorizationStatus;
    use std::{thread, time::Duration};

    /// Só onde a resposta já está dada, como no Mac do GitHub: sem ela, abriria a pergunta.
    #[test]
    #[ignore = "pergunta ao macOS"]
    fn o_macos_responde_se_deixa() {
        for aparelho in [Aparelho::Camera, Aparelho::Microfone] {
            // SAFETY: são constantes do sistema.
            let status = unsafe {
                let tipo = match aparelho {
                    Aparelho::Camera => AVMediaTypeVideo,
                    Aparelho::Microfone => AVMediaTypeAudio,
                };
                AVCaptureDevice::authorizationStatusForMediaType(tipo.unwrap())
            };
            if status == AVAuthorizationStatus::NotDetermined {
                println!("{aparelho:?}: ninguém respondeu ainda");
                continue;
            }
            let (manda, resposta) = mpsc::channel();
            thread::spawn(move || manda.send(pedir(aparelho)));
            let veio = resposta.recv_timeout(Duration::from_secs(10)).unwrap();
            println!("{aparelho:?}: {veio:?}");
            assert_eq!(veio.is_ok(), status == AVAuthorizationStatus::Authorized);
        }
    }
}
