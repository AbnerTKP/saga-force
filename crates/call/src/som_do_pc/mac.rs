//! O som do computador pelo ScreenCaptureKit, que sabe deixar de fora o que este programa toca.

use super::{CANAIS, TAXA};
use crate::mac::{Fluxo, conteudo};
use objc2::{AnyThread, rc::autoreleasepool};
use objc2_core_audio_types::AudioBuffer;
use objc2_core_foundation::CFRetained;
use objc2_core_media::{CMSampleBuffer, CMTime};
use objc2_foundation::NSArray;
use objc2_screen_capture_kit::{SCContentFilter, SCStreamConfiguration, SCStreamOutputType};
use std::{
    collections::VecDeque,
    ptr::{self, NonNull},
    slice,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
    time::Duration,
};

/// Dez milissegundos, que é o pedaço que o WebRTC quer.
const PEDACO: usize = (TAXA / 100 * CANAIS) as usize;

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

pub(crate) struct Escuta {
    chegou: Receiver<Vec<i16>>,
    _fluxo: Fluxo,
}

impl Escuta {
    pub(crate) fn sem_nos() -> Result<Self, String> {
        autoreleasepool(|_| Self::abrir(true))
    }

    fn abrir(sem_nos: bool) -> Result<Self, String> {
        let conteudo = conteudo()?;
        // SAFETY: todos os objetos estão vivos, e os valores são dos que o sistema aceita.
        let (filtro, ajuste) = unsafe {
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
            // A imagem da live vai por outro fluxo: a daqui é a menor e mais rara possível.
            ajuste.setWidth(2);
            ajuste.setHeight(2);
            ajuste.setMinimumFrameInterval(CMTime::new(1, 1));
            (filtro, ajuste)
        };
        let (manda, chegou) = mpsc::channel();
        let ouvir = move |som: &CMSampleBuffer| {
            if let Some(amostras) = ler(som) {
                let _ = manda.send(amostras);
            }
        };
        let tipo = SCStreamOutputType::Audio;
        Ok(Self {
            chegou,
            _fluxo: Fluxo::abrir(&filtro, &ajuste, tipo, Arc::default(), ouvir)?,
        })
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
