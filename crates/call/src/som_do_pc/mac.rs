//! O som do computador pelo ScreenCaptureKit, que sabe deixar de fora o que este programa toca. A
//! permissão é a mesma de gravar a tela, e a live já a pediu.

use super::{CANAIS, TAXA};
use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::{
    AnyThread, DefinedClass, define_class, msg_send,
    rc::{Retained, autoreleasepool},
    runtime::{NSObject, NSObjectProtocol, ProtocolObject},
};
use objc2_core_audio_types::AudioBuffer;
use objc2_core_foundation::CFRetained;
use objc2_core_media::{CMSampleBuffer, CMTime};
use objc2_foundation::{NSArray, NSError};
use objc2_screen_capture_kit::{
    SCContentFilter, SCShareableContent, SCStream, SCStreamConfiguration, SCStreamOutput,
    SCStreamOutputType,
};
use std::{
    collections::VecDeque,
    ptr::{self, NonNull},
    slice,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    time::Duration,
};

/// Dez milissegundos, que é o pedaço que o WebRTC quer.
const PEDACO: usize = (TAXA / 100 * CANAIS) as usize;
/// O sistema responde na hora. Se não responder, a live segue sem som em vez de travar a call.
const PACIENCIA: Duration = Duration::from_secs(5);

define_class!(
    // SAFETY: o NSObject não exige nada de quem herda dele, e o Ouvinte não tem Drop.
    #[unsafe(super(NSObject))]
    #[name = "SagaForceOuvinte"]
    #[ivars = Sender<Vec<i16>>]
    struct Ouvinte;

    // SAFETY: não há nada a cumprir além do que o NSObject já cumpre.
    unsafe impl NSObjectProtocol for Ouvinte {}

    // SAFETY: a assinatura é a do protocolo.
    unsafe impl SCStreamOutput for Ouvinte {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        fn chegou(&self, _fluxo: &SCStream, som: &CMSampleBuffer, tipo: SCStreamOutputType) {
            if tipo == SCStreamOutputType::Audio
                && let Some(amostras) = ler(som)
            {
                let _ = self.ivars().send(amostras);
            }
        }
    }
);

impl Ouvinte {
    fn novo(manda: Sender<Vec<i16>>) -> Retained<Self> {
        let este = Self::alloc().set_ivars(manda);
        // SAFETY: é o `init` do NSObject, sobre o que acabou de ser alocado.
        unsafe { msg_send![super(este), init] }
    }
}

/// O sistema entrega em ponto flutuante, com um canal depois do outro.
fn ler(som: &CMSampleBuffer) -> Option<Vec<i16>> {
    /// Uma `AudioBufferList` com lugar para os nossos canais: a do sistema só declara o primeiro.
    #[repr(C)]
    struct Lista {
        quantos: u32,
        canais: [AudioBuffer; CANAIS as usize],
    }
    const VAZIO: AudioBuffer = AudioBuffer {
        mNumberChannels: 0,
        mDataByteSize: 0,
        mData: ptr::null_mut(),
    };
    let mut lista = Lista {
        quantos: 0,
        canais: [VAZIO; CANAIS as usize],
    };
    let mut dono = ptr::null_mut();
    // SAFETY: a lista tem o tamanho que se diz, e os dois ponteiros valem durante a chamada.
    let resposta = unsafe {
        som.audio_buffer_list_with_retained_block_buffer(
            ptr::null_mut(),
            (&raw mut lista).cast(),
            size_of::<Lista>(),
            None,
            None,
            0,
            &raw mut dono,
        )
    };
    // SAFETY: o que volta já vem retido para nós; é ele que segura as amostras até o fim daqui.
    let _dono = NonNull::new(dono).map(|d| unsafe { CFRetained::from_raw(d) });
    if resposta != 0 || lista.quantos != CANAIS {
        return None;
    }
    let [esquerdo, direito] = lista.canais.map(|canal| {
        if canal.mData.is_null() {
            return &[][..];
        }
        // SAFETY: o sistema diz quantos bytes há ali, e o dono acima ainda os segura.
        unsafe {
            slice::from_raw_parts(canal.mData.cast::<f32>(), canal.mDataByteSize as usize / 4)
        }
    });
    let inteiro = |a: &f32| (a.clamp(-1., 1.) * f32::from(i16::MAX)) as i16;
    let pares = esquerdo.iter().zip(direito);
    Some(pares.flat_map(|(e, d)| [inteiro(e), inteiro(d)]).collect())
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

pub(crate) struct Escuta {
    fluxo: Retained<SCStream>,
    _ouvinte: Retained<Ouvinte>,
    chegou: Receiver<Vec<i16>>,
}

impl Escuta {
    pub(crate) fn sem_nos() -> Result<Self, String> {
        autoreleasepool(|_| Self::abrir(true))
    }

    fn abrir(sem_nos: bool) -> Result<Self, String> {
        let (manda, resposta) = mpsc::channel();
        let responder = RcBlock::new(
            move |conteudo: *mut SCShareableContent, erro: *mut NSError| {
                // SAFETY: ou é nulo, ou é um objeto do sistema, que retemos para depois daqui.
                let conteudo = unsafe { Retained::retain(conteudo) };
                let _ = manda.send(conteudo.ok_or_else(|| motivo(erro)));
            },
        );
        // SAFETY: a assinatura do bloco é a que o sistema pede, e ele guarda o bloco até responder.
        unsafe { SCShareableContent::getShareableContentWithCompletionHandler(&responder) };
        let conteudo = esperar(&resposta)?;

        let (manda, chegou) = mpsc::channel();
        let ouvinte = Ouvinte::novo(manda);
        // SAFETY: todos os objetos estão vivos, e os valores são dos que o sistema aceita.
        let fluxo = unsafe {
            let telas = conteudo.displays();
            let tela = telas
                .firstObject()
                .ok_or("o macOS não mostrou tela nenhuma")?;
            let filtro = SCContentFilter::initWithDisplay_excludingWindows(
                SCContentFilter::alloc(),
                &tela,
                &NSArray::new(),
            );
            let ajuste = SCStreamConfiguration::new();
            ajuste.setCapturesAudio(true);
            ajuste.setExcludesCurrentProcessAudio(sem_nos);
            ajuste.setSampleRate(TAXA as isize);
            ajuste.setChannelCount(CANAIS as isize);
            // A imagem da live vai por outro caminho: a daqui é a menor e mais rara possível.
            ajuste.setWidth(2);
            ajuste.setHeight(2);
            ajuste.setMinimumFrameInterval(CMTime::new(1, 1));
            SCStream::initWithFilter_configuration_delegate(
                SCStream::alloc(),
                &filtro,
                &ajuste,
                None,
            )
        };
        let fila = DispatchQueue::new("som do pc", None);
        // SAFETY: o ouvinte vive tanto quanto o fluxo, e só manda o que ouviu por um canal.
        unsafe {
            fluxo.addStreamOutput_type_sampleHandlerQueue_error(
                ProtocolObject::from_ref(&*ouvinte),
                SCStreamOutputType::Audio,
                Some(&fila),
            )
        }
        .map_err(|e| e.localizedDescription().to_string())?;

        let (manda, resposta) = mpsc::channel();
        let comecou = RcBlock::new(move |erro: *mut NSError| {
            let _ = manda.send(if erro.is_null() {
                Ok(())
            } else {
                Err(motivo(erro))
            });
        });
        // SAFETY: como acima, o sistema guarda o bloco até responder.
        unsafe { fluxo.startCaptureWithCompletionHandler(Some(&comecou)) };
        let escuta = Self {
            fluxo,
            _ouvinte: ouvinte,
            chegou,
        };
        esperar(&resposta).map(|()| escuta)
    }

    pub(crate) fn rodar(&self, parar: &AtomicBool, mut entregar: impl FnMut(Vec<i16>)) {
        let mut fila = VecDeque::new();
        while !parar.load(Ordering::Relaxed) {
            // Sem nada chegando, é só olhar o `parar` de novo.
            let Ok(amostras) = self.chegou.recv_timeout(Duration::from_millis(200)) else {
                continue;
            };
            fila.extend(amostras);
            while fila.len() >= PEDACO {
                entregar(fila.drain(..PEDACO).collect());
            }
        }
    }
}

impl Drop for Escuta {
    fn drop(&mut self) {
        // SAFETY: parar o que já parou só devolve um erro, e ninguém espera a resposta.
        unsafe { self.fluxo.stopCaptureWithCompletionHandler(None) };
    }
}

#[cfg(test)]
mod testes {
    use super::{
        super::{altura_do_tom, tom},
        *,
    };
    use som::{Saida, Som};
    use std::{fs, process::Command, thread};

    /// Um WAV de ponto flutuante, que é o que o `afplay` lê sem conversa.
    fn wav(amostras: &[f32]) -> Vec<u8> {
        let tamanho = amostras.len() as u32 * 4;
        let por_quadro = CANAIS * 4;
        let mut bytes = Vec::new();
        bytes.extend(b"RIFF");
        bytes.extend((36 + tamanho).to_le_bytes());
        bytes.extend(b"WAVEfmt ");
        bytes.extend(16u32.to_le_bytes());
        bytes.extend(3u16.to_le_bytes());
        bytes.extend((CANAIS as u16).to_le_bytes());
        bytes.extend(TAXA.to_le_bytes());
        bytes.extend((TAXA * por_quadro).to_le_bytes());
        bytes.extend((por_quadro as u16).to_le_bytes());
        bytes.extend(32u16.to_le_bytes());
        bytes.extend(b"data");
        bytes.extend(tamanho.to_le_bytes());
        bytes.extend(amostras.iter().flat_map(|a| a.to_le_bytes()));
        bytes
    }

    /// Três segundos do computador; devolve a altura do nosso tom e a do deles.
    fn escutar(sem_nos: bool) -> [f32; 2] {
        let parar = AtomicBool::new(false);
        let mut ouvido = Vec::new();
        let escuta = autoreleasepool(|_| Escuta::abrir(sem_nos)).unwrap();
        escuta.rodar(&parar, |pedaco| {
            ouvido.extend(pedaco.iter().step_by(2).map(|a| f32::from(*a)));
            parar.store(ouvido.len() >= TAXA as usize * 3, Ordering::Relaxed);
        });
        [1000., 440.].map(|a| altura_do_tom(&ouvido[TAXA as usize..], a))
    }

    /// O FORCE toca um tom e outro programa toca outro: só o dele pode aparecer.
    #[test]
    #[ignore = "precisa de uma saída de som e da permissão de gravar a tela"]
    fn o_que_o_force_toca_fica_de_fora() {
        let arquivo = std::env::temp_dir().join(format!("saga-force-{}.wav", std::process::id()));
        fs::write(&arquivo, wav(&tom(440.))).unwrap();
        let saida = Saida::nova();
        let _nosso = saida.tocar(&Som::de_amostras(tom(1000.)), 1.);
        let mut dele = Command::new("/usr/bin/afplay")
            .arg(&arquivo)
            .spawn()
            .unwrap();
        thread::sleep(Duration::from_secs(1));
        assert_eq!(saida.erro(), None);

        let com_nos = thread::spawn(|| escutar(false));
        let [nosso, deles] = escutar(true);
        let [nosso_junto, deles_junto] = com_nos.join().unwrap();
        let _ = dele.kill();
        let _ = dele.wait();
        let _ = fs::remove_file(&arquivo);
        println!(
            "sem o FORCE: o nosso {nosso:.1}, o deles {deles:.1}; com ele: {nosso_junto:.1} e {deles_junto:.1}"
        );
        let esperado = 0.3 * f32::from(i16::MAX);
        assert!(
            nosso_junto > esperado / 10.,
            "o nosso tom nem tocou: o teste não provou nada"
        );
        assert!(deles > esperado / 10., "faltou o som do outro programa");
        assert!(
            nosso < nosso_junto / 30.,
            "o FORCE se ouviu de volta: {nosso}"
        );
    }
}
