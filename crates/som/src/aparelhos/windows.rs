//! O microfone no Windows, pedido cru. Sem pedir, o som já chega passado pelo redutor de ruído e
//! pelo cancelamento de eco do fabricante do computador; com os nossos por cima, a voz sai abafada.
//! É como o Chromium abre, e por isso a Saga nunca teve isso.

use super::PACIENCIA;
use std::{
    collections::VecDeque,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
};
use wasapi::{
    AudioCaptureClient, AudioClient, AudioClientProperties, Device, DeviceEnumerator,
    DeviceEventCallbacks, DeviceEventRegistration, DeviceState, Direction, Handle, Role,
    SampleType, StreamMode, StreamOption, WasapiError, WaveFormat,
};
use windows::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL,
};

/// Quanto o Windows guarda enquanto o processador está ocupado com o jogo. Não atrasa a voz: cada
/// pedaço é entregue assim que chega.
const GUARDA: i64 = 1_000_000;
/// O aparelho que sumiu não avisa: de quando em quando se pergunta por ele.
const PERGUNTA: u32 = 200;
const BYTES: usize = size_of::<f32>();

/// O microfone ligado. Largá-lo o desliga.
pub(super) struct Fluxo(Arc<AtomicBool>);

impl Drop for Fluxo {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

pub(super) struct Aberto {
    pub(super) fluxo: Fluxo,
    pub(super) nome: String,
    pub(super) cru: bool,
}

/// `montar` recebe a taxa e os canais do aparelho e devolve quem recebe o som dele.
pub(super) fn abrir<R: FnMut(&[f32])>(
    id: Option<&str>,
    montar: impl FnOnce(u32, usize) -> R + Send + 'static,
    caiu: impl Fn(String) + Send + 'static,
) -> Result<Aberto, String> {
    let id = id.map(str::to_owned);
    let parar = Arc::new(AtomicBool::new(false));
    let fluxo = Fluxo(parar.clone());
    let (abriu, resposta) = mpsc::channel();
    std::thread::Builder::new()
        .name("captura do microfone".into())
        .spawn(move || {
            // Já iniciado de outro jeito não atrapalha; falha de verdade aparece abaixo.
            let _ = wasapi::initialize_mta();
            let microfone = match Microfone::abrir(id.as_deref()) {
                Ok(microfone) => microfone,
                Err(erro) => {
                    let _ = abriu.send(Err(erro.to_string()));
                    return;
                }
            };
            let Microfone {
                escuta, nome, cru, ..
            } = &microfone;
            let _ = abriu.send(Ok((nome.clone(), *cru)));
            let recebe = montar(escuta.taxa, escuta.canais);
            if let Err(erro) = escuta.rodar(&parar, &microfone.trocou, recebe) {
                caiu(erro);
            }
        })
        .map_err(|e| e.to_string())?;
    let (nome, cru) = resposta
        .recv_timeout(PACIENCIA)
        .map_err(|_| "o microfone não respondeu")??;
    Ok(Aberto { fluxo, nome, cru })
}

struct Microfone {
    escuta: Escuta,
    nome: String,
    cru: bool,
    /// O microfone a usar passou a ser outro: o escolhido voltou, ou o do Windows mudou.
    trocou: Arc<AtomicBool>,
    _aviso: Option<DeviceEventRegistration>,
}

impl Microfone {
    fn abrir(id: Option<&str>) -> Result<Self, WasapiError> {
        let todos = DeviceEnumerator::new()?;
        let trocou = Arc::new(AtomicBool::new(false));
        // O `id` é o do cpal, que é quem faz a lista dos ajustes.
        let quero = id.and_then(|id| id.strip_prefix("wasapi:"));
        let ligado = || ligado(&todos, quero?);
        let (aparelho, aviso) = match ligado() {
            Some(aparelho) => (aparelho, None),
            None => {
                let mut avisos = DeviceEventCallbacks::new();
                if let Some(quero) = quero.map(str::to_owned) {
                    let avisado = trocou.clone();
                    avisos.set_device_state_callback(move |qual, estado| {
                        if voltou(&quero, &qual, &estado) {
                            avisado.store(true, Ordering::Relaxed);
                        }
                    });
                }
                let avisado = trocou.clone();
                avisos.set_default_device_callback(move |lado, papel, _| {
                    if lado == Direction::Capture && papel == Role::Console {
                        avisado.store(true, Ordering::Relaxed);
                    }
                });
                let aviso = todos.register_notification_callback(avisos).ok();
                // O fone que pisca pode ter voltado antes de haver quem avisasse.
                if ligado().is_some() {
                    trocou.store(true, Ordering::Relaxed);
                }
                (
                    todos.get_default_device_for_role(Direction::Capture, Role::Console)?,
                    aviso,
                )
            }
        };
        let (escuta, cru) = ligar(&aparelho)?;
        escuta.cliente.start_stream()?;
        Ok(Self {
            escuta,
            nome: aparelho
                .get_friendlyname()
                .unwrap_or_else(|_| "microfone".into()),
            cru,
            trocou,
            _aviso: aviso,
        })
    }
}

/// O aparelho, se estiver ligado.
fn ligado(todos: &DeviceEnumerator, id: &str) -> Option<Device> {
    let aparelho = todos.get_device(id).ok()?;
    matches!(aparelho.get_state(), Ok(DeviceState::Active)).then_some(aparelho)
}

/// O que o Windows conta de um aparelho é a volta do que se quer?
fn voltou(quero: &str, qual: &str, estado: &DeviceState) -> bool {
    matches!(estado, DeviceState::Active) && qual.eq_ignore_ascii_case(quero)
}

/// Cru, se o aparelho aceitar; nem todo driver aceita. Ainda não grava nada.
fn ligar(aparelho: &Device) -> Result<(Escuta, bool), WasapiError> {
    match preparar(aparelho, true) {
        Ok(escuta) => Ok((escuta, true)),
        Err(_) => Ok((preparar(aparelho, false)?, false)),
    }
}

fn preparar(aparelho: &Device, cru: bool) -> Result<Escuta, WasapiError> {
    let cliente = aparelho.get_iaudioclient()?;
    if cru {
        // Só isto: dizer também que é uma conversa faria o Windows baixar o volume do jogo.
        cliente.set_properties(AudioClientProperties::new().set_option(StreamOption::Raw))?;
    }
    // Cada aparelho fala no jeito dele, e o jeito pode mudar com o pedido acima.
    let dele = cliente.get_mixformat()?;
    let formato = WaveFormat::new(
        32,
        32,
        SampleType::Float,
        dele.get_samplespersec() as usize,
        usize::from(dele.get_nchannels()),
        Some(dele.get_dwchannelmask()),
    );
    Escuta::nova(cliente, &formato)
}

/// De onde vem o som: um microfone ou, no teste, o próprio programa.
struct Escuta {
    cliente: AudioClient,
    captura: AudioCaptureClient,
    chegou: Handle,
    taxa: u32,
    canais: usize,
}

impl Escuta {
    fn nova(mut cliente: AudioClient, formato: &WaveFormat) -> Result<Self, WasapiError> {
        let modo = StreamMode::EventsShared {
            autoconvert: false,
            buffer_duration_hns: GUARDA,
        };
        cliente.initialize_client(formato, Direction::Capture, modo, None)?;
        Ok(Self {
            chegou: cliente.set_get_eventhandle()?,
            captura: cliente.get_audiocaptureclient()?,
            cliente,
            taxa: formato.get_samplespersec(),
            canais: usize::from(formato.get_nchannels()),
        })
    }

    /// Entrega o som até mandarem parar. Sai antes só se o aparelho acabar, e diz por quê.
    fn rodar(
        &self,
        parar: &AtomicBool,
        trocou: &AtomicBool,
        mut recebe: impl FnMut(&[f32]),
    ) -> Result<(), String> {
        // Com um jogo pesado aberto, a voz não pode esperar a vez dela.
        let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL) };
        let (mut bytes, mut som) = (VecDeque::new(), Vec::new());
        while !parar.load(Ordering::Relaxed) {
            if trocou.load(Ordering::Relaxed) {
                return Err("o microfone a usar mudou".into());
            }
            let _ = self.chegou.wait_for_event(PERGUNTA);
            self.esvaziar(&mut bytes).map_err(|e| e.to_string())?;
            som.clear();
            let (amostras, _) = bytes.make_contiguous().as_chunks::<BYTES>();
            som.extend(amostras.iter().map(|b| f32::from_le_bytes(*b)));
            bytes.clear();
            if !som.is_empty() {
                recebe(&som);
            }
        }
        let _ = self.cliente.stop_stream();
        Ok(())
    }

    fn esvaziar(&self, para: &mut VecDeque<u8>) -> Result<(), WasapiError> {
        while let Some(1..) = self.captura.get_next_packet_size()? {
            self.captura.read_from_device_to_deque(para)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::{f32::consts::TAU, time::Duration};
    use windows::Win32::Media::Audio::{AUDIO_EFFECT, AUDIO_EFFECT_STATE_ON};

    #[test]
    fn so_a_volta_do_escolhido_troca_de_microfone() {
        let fone = "{0.0.1.00000000}.{aaaa}";
        assert!(voltou(
            fone,
            "{0.0.1.00000000}.{AAAA}",
            &DeviceState::Active
        ));
        assert!(!voltou(fone, fone, &DeviceState::Unplugged));
        assert!(!voltou(
            fone,
            "{0.0.1.00000000}.{bbbb}",
            &DeviceState::Active
        ));
    }

    /// Só pergunta: o microfone é preparado e nunca começa a gravar.
    #[test]
    #[ignore = "precisa de um microfone"]
    fn nenhum_filtro_do_fabricante_fica_no_caminho() {
        wasapi::initialize_mta().ok().unwrap();
        let todos = DeviceEnumerator::new().unwrap();
        let microfones = todos.get_device_collection(Direction::Capture).unwrap();
        for aparelho in &microfones {
            let aparelho = aparelho.unwrap();
            let ligados = |escuta: &Escuta| {
                let efeitos = escuta.cliente.get_audio_effects_manager().unwrap();
                let efeitos = efeitos.get_audio_effects().unwrap().unwrap_or_default();
                let ligado = |e: &&AUDIO_EFFECT| e.state == AUDIO_EFFECT_STATE_ON;
                efeitos.iter().filter(ligado).count()
            };
            let antes = ligados(&preparar(&aparelho, false).unwrap());
            let (escuta, cru) = ligar(&aparelho).unwrap();
            let depois = ligados(&escuta);
            println!(
                "{}: cru {cru}, {} Hz, {} canais; filtros de {antes} para {depois}",
                aparelho.get_friendlyname().unwrap(),
                escuta.taxa,
                escuta.canais
            );
            assert!(!cru || depois == 0);
        }
    }

    /// Um tom que ninguém ouve (19,5 kHz, a -66 dB do máximo), tocado por nós e escutado só de nós.
    #[test]
    #[ignore = "precisa de uma saída de som"]
    fn o_som_chega_inteiro() {
        const TOM: f32 = 19_500.;
        const VOLUME: f32 = 0.0005;
        wasapi::initialize_mta().ok().unwrap();
        let mut n = 0u32;
        let tocar = move |saida: &mut [f32]| {
            for lados in saida.as_chunks_mut::<2>().0 {
                *lados = [(n as f32 / 48_000. * TOM * TAU).sin() * VOLUME; 2];
                n = (n + 1) % 48_000;
            }
        };
        let _toca = crate::aparelhos::abrir_saida(None, tocar, || {}).unwrap();
        let cliente =
            AudioClient::new_application_loopback_client(std::process::id(), true).unwrap();
        let formato = WaveFormat::new(32, 32, SampleType::Float, 48_000, 2, None);
        let escuta = Escuta::nova(cliente, &formato).unwrap();
        escuta.cliente.start_stream().unwrap();
        let parar = Arc::new(AtomicBool::new(false));
        let relogio = parar.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(2));
            relogio.store(true, Ordering::Relaxed);
        });
        let mut ouvido: Vec<f32> = Vec::new();
        let nunca = AtomicBool::new(false);
        escuta
            .rodar(&parar, &nunca, |som| ouvido.extend(som.iter().step_by(2)))
            .unwrap();
        let util = &ouvido[ouvido.len() / 4..];
        let (mut a, mut b) = (0f64, 0f64);
        for (n, x) in util.iter().enumerate() {
            let onde = n as f64 / 48_000. * f64::from(TOM) * std::f64::consts::TAU;
            a += f64::from(*x) * onde.sin();
            b += f64::from(*x) * onde.cos();
        }
        let altura = 2. * a.hypot(b) / util.len() as f64;
        println!("{} amostras, tom a {altura:.6}", ouvido.len());
        assert!((80_000..110_000).contains(&ouvido.len()));
        assert!(altura > f64::from(VOLUME) / 4., "o tom chegou quebrado");
        escuta
            .rodar(&nunca, &AtomicBool::new(true), |_| {})
            .expect_err("trocar de microfone não derrubou a captura");
    }
}
