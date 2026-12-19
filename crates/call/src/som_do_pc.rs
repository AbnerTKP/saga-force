//! O som do computador para a live, sem o que o próprio FORCE toca. É o que impede quem está na
//! call de se ouvir de volta: no Windows, a captura por processo deixa de fora a nossa árvore; no Linux,
//! grava-se cada um dos outros programas. No Mac, por enquanto, a live vai sem som.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as este;
#[cfg(windows)]
use windows as este;

use livekit::webrtc::audio_source::native::NativeAudioSource;
use std::{
    sync::{Arc, atomic::AtomicBool},
    thread,
};

pub(crate) const TAXA: u32 = 48_000;
pub(crate) const CANAIS: u32 = 2;

#[cfg(any(windows, target_os = "linux"))]
pub(crate) fn capturar(
    destino: NativeAudioSource,
    parar: Arc<AtomicBool>,
    runtime: tokio::runtime::Handle,
) -> Result<thread::JoinHandle<()>, String> {
    // A placa pode recusar: espera a abertura para poder dizer isso a quem está transmitindo.
    let (abriu, resposta) = std::sync::mpsc::channel();
    let fio = thread::Builder::new()
        .name("som do pc".into())
        .spawn(move || match este::Escuta::sem_nos() {
            Ok(escuta) => {
                let _ = abriu.send(Ok(()));
                escuta.rodar(&parar, |pedaco| {
                    let quadro = livekit::webrtc::audio_frame::AudioFrame {
                        data: pedaco.into(),
                        sample_rate: TAXA,
                        num_channels: CANAIS,
                        samples_per_channel: TAXA / 100,
                    };
                    let _ = runtime.block_on(destino.capture_frame(&quadro));
                });
            }
            Err(erro) => {
                let _ = abriu.send(Err(erro));
            }
        })
        .map_err(|e| e.to_string())?;
    match resposta.recv() {
        Ok(Ok(())) => Ok(fio),
        Ok(Err(erro)) => Err(erro),
        Err(_) => Err("a captura do som acabou antes de começar".into()),
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
pub(crate) fn capturar(
    _destino: NativeAudioSource,
    _parar: Arc<AtomicBool>,
    _runtime: tokio::runtime::Handle,
) -> Result<thread::JoinHandle<()>, String> {
    Err("no Mac, o som do computador ainda não vai junto".into())
}

#[cfg(windows)]
pub(crate) mod windows {
    use super::{CANAIS, TAXA};
    use std::{
        collections::VecDeque,
        sync::atomic::{AtomicBool, Ordering},
    };
    use wasapi::{
        AudioCaptureClient, AudioClient, Direction, Handle, SampleType, StreamMode, WaveFormat,
    };

    const BYTES_POR_QUADRO: usize = 2 * CANAIS as usize;
    /// Dez milissegundos, que é o pedaço que o WebRTC quer.
    const PEDACO: usize = (TAXA / 100) as usize * BYTES_POR_QUADRO;

    pub(crate) struct Escuta {
        cliente: AudioClient,
        captura: AudioCaptureClient,
        chegou: Handle,
    }

    impl Escuta {
        /// O som do computador inteiro, menos o deste processo e dos filhos dele.
        pub(crate) fn sem_nos() -> Result<Self, String> {
            Self::abrir(std::process::id(), false).map_err(|e| e.to_string())
        }

        pub(crate) fn abrir(processo: u32, so_ele: bool) -> Result<Self, wasapi::WasapiError> {
            // Já iniciado de outro jeito nesta thread não atrapalha; falha de verdade aparece abaixo.
            let _ = wasapi::initialize_mta();
            let mut cliente = AudioClient::new_application_loopback_client(processo, so_ele)?;
            let formato = WaveFormat::new(
                16,
                16,
                SampleType::Int,
                TAXA as usize,
                CANAIS as usize,
                None,
            );
            cliente.initialize_client(
                &formato,
                Direction::Capture,
                StreamMode::EventsShared {
                    autoconvert: true,
                    buffer_duration_hns: 0,
                },
                None,
            )?;
            let chegou = cliente.set_get_eventhandle()?;
            let captura = cliente.get_audiocaptureclient()?;
            cliente.start_stream()?;
            Ok(Self {
                cliente,
                captura,
                chegou,
            })
        }

        pub(crate) fn rodar(&self, parar: &AtomicBool, mut entregar: impl FnMut(Vec<i16>)) {
            let mut fila = VecDeque::new();
            while !parar.load(Ordering::Relaxed) {
                // Com o computador calado não chega nada, e isso não é erro: é só olhar o `parar`.
                if self.chegou.wait_for_event(200).is_err() {
                    continue;
                }
                while let Ok(Some(1..)) = self.captura.get_next_packet_size() {
                    if self.captura.read_from_device_to_deque(&mut fila).is_err() {
                        break;
                    }
                }
                while fila.len() >= PEDACO {
                    let bytes: Vec<u8> = fila.drain(..PEDACO).collect();
                    entregar(
                        bytes
                            .as_chunks::<2>()
                            .0
                            .iter()
                            .map(|b| i16::from_le_bytes(*b))
                            .collect(),
                    );
                }
            }
            let _ = self.cliente.stop_stream();
        }
    }
}

/// A altura de um tom no que foi escutado, pela conta de Goertzel.
#[cfg(all(test, any(windows, target_os = "linux")))]
fn altura_do_tom(amostras: &[f32], tom: f32) -> f32 {
    let passo = 2. * f64::from(tom / TAXA as f32 * std::f32::consts::TAU).cos();
    let (mut a, mut b) = (0f64, 0f64);
    for x in amostras {
        (a, b) = (f64::from(*x) + passo * a - b, a);
    }
    let potencia = a * a + b * b - passo * a * b;
    (potencia.max(0.).sqrt() * 2. / amostras.len() as f64) as f32
}

/// Toca um tom que ninguém ouve (19,5 kHz, a -66 dB do máximo) e confere quem o escuta. Precisa
/// de uma saída de som: `cargo test -p call -- --ignored`.
#[cfg(all(test, windows))]
mod testes {
    use super::{TAXA, altura_do_tom, windows::Escuta};
    use std::{
        f32::consts::TAU,
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
        thread,
        time::Duration,
    };
    use wasapi::{DeviceEnumerator, Direction, SampleType, StreamMode, WaveFormat};

    const TOM: f32 = 19_500.;
    const VOLUME: f32 = 16.;

    fn tocar(parar: &AtomicBool) {
        wasapi::initialize_mta().ok().unwrap();
        let saida = DeviceEnumerator::new()
            .and_then(|d| d.get_default_device(Direction::Render))
            .expect("este teste precisa de uma saída de som");
        let mut cliente = saida.get_iaudioclient().unwrap();
        let formato = WaveFormat::new(16, 16, SampleType::Int, TAXA as usize, 2, None);
        let modo = StreamMode::PollingShared {
            autoconvert: true,
            buffer_duration_hns: 1_000_000,
        };
        cliente
            .initialize_client(&formato, Direction::Render, modo, None)
            .unwrap();
        let escrita = cliente.get_audiorenderclient().unwrap();
        cliente.start_stream().unwrap();
        let mut n = 0u32;
        while !parar.load(Ordering::Relaxed) {
            let cabem = cliente.get_available_space_in_frames().unwrap() as usize;
            let mut bytes = Vec::with_capacity(cabem * 4);
            for _ in 0..cabem {
                let amostra = ((n as f32 / TAXA as f32 * TOM * TAU).sin() * VOLUME) as i16;
                bytes.extend([amostra.to_le_bytes(); 2].concat());
                n = (n + 1) % TAXA;
            }
            escrita.write_to_device(&bytes, None).unwrap();
            thread::sleep(Duration::from_millis(10));
        }
        cliente.stop_stream().unwrap();
    }

    /// Escuta por dois segundos e devolve a altura do tom e quantos segundos de som vieram.
    fn escutar(so_nos: bool) -> (f32, f32) {
        let escuta = Escuta::abrir(std::process::id(), so_nos).unwrap();
        let parar = Arc::new(AtomicBool::new(false));
        let relogio = parar.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_secs(2));
            relogio.store(true, Ordering::Relaxed);
        });
        let mut ouvido = Vec::new();
        escuta.rodar(&parar, |pedaco| {
            ouvido.extend(pedaco.iter().step_by(2).map(|a| f32::from(*a)));
        });
        let segundos = ouvido.len() as f32 / TAXA as f32;
        // O começo ainda pode não ter o tom.
        let util = &ouvido[(ouvido.len() / 4)..];
        (
            if util.is_empty() {
                0.
            } else {
                altura_do_tom(util, TOM)
            },
            segundos,
        )
    }

    #[test]
    #[ignore = "precisa de uma saída de som"]
    fn o_que_o_force_toca_fica_de_fora() {
        let parar = Arc::new(AtomicBool::new(false));
        let para = parar.clone();
        let toca = thread::spawn(move || tocar(&para));
        thread::sleep(Duration::from_millis(300));
        let nos = thread::spawn(|| escutar(true));
        let (fora, segundos_de_fora) = escutar(false);
        let (dentro, segundos_de_dentro) = nos.join().unwrap();
        parar.store(true, Ordering::Relaxed);
        toca.join().unwrap();
        println!(
            "só o FORCE: tom {dentro:.3} em {segundos_de_dentro:.1} s; sem o FORCE: tom {fora:.3} em {segundos_de_fora:.1} s"
        );
        assert!(
            dentro > VOLUME / 4.,
            "o tom nem tocou: o teste não provou nada"
        );
        assert!(fora < dentro / 30., "o FORCE se ouviu de volta");
    }
}
