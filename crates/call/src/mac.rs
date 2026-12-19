//! O ScreenCaptureKit, por onde o macOS entrega a tela e o som do computador. A permissão é uma só, a de
//! gravar a tela.

use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::{
    AnyThread, DefinedClass, define_class, msg_send,
    rc::Retained,
    runtime::{NSObject, NSObjectProtocol, ProtocolObject},
};
use objc2_core_media::CMSampleBuffer;
use objc2_foundation::NSError;
use objc2_screen_capture_kit::{
    SCContentFilter, SCShareableContent, SCStream, SCStreamConfiguration, SCStreamDelegate,
    SCStreamOutput, SCStreamOutputType,
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
    time::Duration,
};

/// O sistema responde na hora. Se não responder, desiste-se em vez de travar a call.
const PACIENCIA: Duration = Duration::from_secs(5);

struct Ouve {
    tipo: SCStreamOutputType,
    chegou: Box<dyn Fn(&CMSampleBuffer) + Send + Sync>,
    acabou: Arc<AtomicBool>,
}

define_class!(
    // SAFETY: o NSObject não exige nada de quem herda dele, e o Ouvinte não tem Drop.
    #[unsafe(super(NSObject))]
    #[name = "SagaForceOuvinte"]
    #[ivars = Ouve]
    struct Ouvinte;

    // SAFETY: não há nada a cumprir além do que o NSObject já cumpre.
    unsafe impl NSObjectProtocol for Ouvinte {}

    // SAFETY: a assinatura é a do protocolo.
    unsafe impl SCStreamOutput for Ouvinte {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        fn chegou(&self, _fluxo: &SCStream, amostra: &CMSampleBuffer, tipo: SCStreamOutputType) {
            if tipo == self.ivars().tipo {
                (self.ivars().chegou)(amostra);
            }
        }
    }

    // SAFETY: a assinatura é a do protocolo.
    unsafe impl SCStreamDelegate for Ouvinte {
        #[unsafe(method(stream:didStopWithError:))]
        fn parou(&self, _fluxo: &SCStream, _erro: &NSError) {
            self.ivars().acabou.store(true, Ordering::Relaxed);
        }
    }
);

impl Ouvinte {
    fn novo(ouve: Ouve) -> Retained<Self> {
        let este = Self::alloc().set_ivars(ouve);
        // SAFETY: é o `init` do NSObject, sobre o que acabou de ser alocado.
        unsafe { msg_send![super(este), init] }
    }
}

/// O motivo, nas palavras do macOS.
fn motivo(erro: *mut NSError) -> String {
    // SAFETY: ou é nulo, ou é um erro que o sistema mantém vivo durante a resposta.
    let erro = unsafe { erro.as_ref() };
    erro.map_or("o macOS não disse por quê".into(), |e| {
        e.localizedDescription().to_string()
    })
}

fn esperar<T>(resposta: &Receiver<Result<T, String>>) -> Result<T, String> {
    let veio = resposta.recv_timeout(PACIENCIA);
    veio.unwrap_or_else(|_| Err("o macOS não respondeu".into()))
}

/// As telas e as janelas que se podem gravar. Sem a permissão, é aqui que o macOS pergunta, e a
/// resposta já vem negada.
pub(crate) fn conteudo() -> Result<Retained<SCShareableContent>, String> {
    let (manda, resposta) = mpsc::channel();
    let responder = RcBlock::new(
        move |conteudo: *mut SCShareableContent, erro: *mut NSError| {
            // SAFETY: ou é nulo, ou é um objeto do sistema, que retemos para depois daqui.
            let conteudo = unsafe { Retained::retain(conteudo) };
            let _ = manda.send(conteudo.ok_or_else(|| motivo(erro)));
        },
    );
    // SAFETY: a assinatura do bloco é a que o sistema pede, e ele guarda o bloco até responder.
    unsafe {
        SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(
            true, true, &responder,
        );
    }
    esperar(&resposta)
}

/// Uma gravação em curso. Largá-la para de gravar.
pub(crate) struct Fluxo {
    fluxo: Retained<SCStream>,
    _ouvinte: Retained<Ouvinte>,
}

impl Fluxo {
    /// `chegou` recebe cada amostra do `tipo`, numa fila do sistema. Se a gravação acabar sozinha (a
    /// janela fechou, a permissão caiu), `acabou` vira verdade.
    pub(crate) fn abrir(
        filtro: &SCContentFilter,
        ajuste: &SCStreamConfiguration,
        tipo: SCStreamOutputType,
        acabou: Arc<AtomicBool>,
        chegou: impl Fn(&CMSampleBuffer) + Send + Sync + 'static,
    ) -> Result<Self, String> {
        let ouvinte = Ouvinte::novo(Ouve {
            tipo,
            chegou: Box::new(chegou),
            acabou,
        });
        let fila = DispatchQueue::new("saga-force.gravar", None);
        // SAFETY: todos os objetos estão vivos, e o ouvinte vive tanto quanto o fluxo.
        let fluxo = unsafe {
            let fluxo = SCStream::initWithFilter_configuration_delegate(
                SCStream::alloc(),
                filtro,
                ajuste,
                Some(ProtocolObject::from_ref(&*ouvinte)),
            );
            fluxo
                .addStreamOutput_type_sampleHandlerQueue_error(
                    ProtocolObject::from_ref(&*ouvinte),
                    tipo,
                    Some(&fila),
                )
                .map_err(|e| e.localizedDescription().to_string())?;
            fluxo
        };
        let (manda, resposta) = mpsc::channel();
        let comecou = RcBlock::new(move |erro: *mut NSError| {
            let _ = manda.send(if erro.is_null() {
                Ok(())
            } else {
                Err(motivo(erro))
            });
        });
        // SAFETY: o sistema guarda o bloco até responder.
        unsafe { fluxo.startCaptureWithCompletionHandler(Some(&comecou)) };
        let aberto = Self {
            fluxo,
            _ouvinte: ouvinte,
        };
        esperar(&resposta).map(|()| aberto)
    }
}

impl Drop for Fluxo {
    fn drop(&mut self) {
        // SAFETY: parar o que já parou só devolve um erro, e ninguém espera a resposta.
        unsafe { self.fluxo.stopCaptureWithCompletionHandler(None) };
    }
}
