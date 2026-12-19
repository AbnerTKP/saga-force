//! O PulseAudio, e o PipeWire falando como ele, deixam gravar o que um programa só está tocando. Então
//! gravam-se todos os outros e soma-se aqui: gravar a saída inteira traria junto a voz da call.
//!
//! Pelos programas `pactl` e `parec`, que vêm com o sistema de som nas distribuições de mesa.

use super::{CANAIS, TAXA};
use std::{
    collections::{HashMap, VecDeque},
    io::Read,
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

/// Dez milissegundos, que é o pedaço que o WebRTC quer.
const PEDACO: usize = (TAXA / 100 * CANAIS) as usize;
const DEZ_MS: Duration = Duration::from_millis(10);
/// Um programa só entra na soma com esta folga, para um atraso do sistema não picotar o som.
const COMECA: usize = PEDACO * 3;
/// Mais que isto é atraso acumulado, e o som deixaria de combinar com a imagem.
const DEMAIS: usize = PEDACO * 12;

type Fila = Arc<Mutex<VecDeque<i16>>>;
type Programas = Mutex<HashMap<u32, Programa>>;

fn trancar<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// O que um programa está tocando. Largá-lo para de gravar.
struct Programa {
    gravador: Child,
    fila: Fila,
    entrou: bool,
}

impl Programa {
    fn gravar(id: u32) -> std::io::Result<Self> {
        let mut gravador = Command::new("parec")
            .args(["--raw", "--format=s16le", "--latency-msec=20"])
            .arg(format!("--rate={TAXA}"))
            .arg(format!("--channels={CANAIS}"))
            .arg(format!("--monitor-stream={id}"))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let mut sai = gravador.stdout.take().expect("a saída foi pedida acima");
        let fila = Fila::default();
        let dela = fila.clone();
        thread::spawn(move || {
            let mut bytes = [0; PEDACO * 2];
            while sai.read_exact(&mut bytes).is_ok() {
                let mut fila = trancar(&dela);
                fila.extend(
                    bytes
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|b| i16::from_le_bytes(*b)),
                );
                let sobra = fila.len().saturating_sub(DEMAIS);
                fila.drain(..sobra);
            }
        });
        Ok(Self {
            gravador,
            fila,
            entrou: false,
        })
    }

    fn somar(&mut self, pedaco: &mut [i32; PEDACO]) {
        let mut fila = trancar(&self.fila);
        self.entrou = fila.len() >= if self.entrou { PEDACO } else { COMECA };
        if self.entrou {
            for (soma, amostra) in pedaco.iter_mut().zip(fila.drain(..PEDACO)) {
                *soma += i32::from(amostra);
            }
        }
    }
}

impl Drop for Programa {
    fn drop(&mut self) {
        let _ = self.gravador.kill();
        let _ = self.gravador.wait();
    }
}

/// O número de cada som tocando, e o processo de quem toca.
fn tocando() -> Result<Vec<(u32, Option<u32>)>, String> {
    let saida = Command::new("pactl")
        .args(["list", "sink-inputs"])
        // Em português, os nomes que se procuram seriam outros.
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("falta o pactl, do pacote pulseaudio-utils ({e})"))?;
    if !saida.status.success() {
        let erro = String::from_utf8_lossy(&saida.stderr);
        return Err(format!("o sistema de som não respondeu: {}", erro.trim()));
    }
    Ok(ler(&String::from_utf8_lossy(&saida.stdout)))
}

fn ler(texto: &str) -> Vec<(u32, Option<u32>)> {
    let mut todos = Vec::new();
    for linha in texto.lines() {
        if let Some(id) = linha.strip_prefix("Sink Input #") {
            todos.extend(id.trim().parse().ok().map(|id| (id, None)));
        } else if let Some(processo) = linha.trim().strip_prefix("application.process.id = ")
            && let Some((_, dono)) = todos.last_mut()
        {
            *dono = processo.trim_matches('"').parse().ok();
        }
    }
    todos
}

pub(crate) struct Escuta(());

impl Escuta {
    pub(crate) fn sem_nos() -> Result<Self, String> {
        tocando().map(|_| Self(()))
    }

    pub(crate) fn rodar(&self, parar: &AtomicBool, mut entregar: impl FnMut(Vec<i16>)) {
        let programas = Programas::default();
        thread::scope(|s| {
            s.spawn(|| procurar(&programas, parar));
            let mut proximo = Instant::now();
            while !parar.load(Ordering::Relaxed) {
                let mut soma = [0; PEDACO];
                for programa in trancar(&programas).values_mut() {
                    programa.somar(&mut soma);
                }
                let cabe = |a: i32| a.clamp(i16::MIN.into(), i16::MAX.into()) as i16;
                entregar(soma.map(cabe).into());
                proximo += DEZ_MS;
                match proximo.checked_duration_since(Instant::now()) {
                    Some(falta) => thread::sleep(falta),
                    // O computador dormiu ou engasgou: segue daqui, sem correr atrás.
                    None if proximo.elapsed() > DEZ_MS * 20 => proximo = Instant::now(),
                    None => {}
                }
            }
        });
    }
}

/// Segue quem começa e quem para de tocar, até `parar`.
fn procurar(programas: &Programas, parar: &AtomicBool) {
    let eu = std::process::id();
    while !parar.load(Ordering::Relaxed) {
        if let Ok(agora) = tocando() {
            let mut programas = trancar(programas);
            programas.retain(|id, programa| {
                let vivo = matches!(programa.gravador.try_wait(), Ok(None));
                vivo && agora.iter().any(|(a, _)| a == id)
            });
            for (id, dono) in agora {
                if dono != Some(eu) && !programas.contains_key(&id) {
                    programas.extend(Programa::gravar(id).ok().map(|p| (id, p)));
                }
            }
        }
        for _ in 0..5 {
            if !parar.load(Ordering::Relaxed) {
                thread::sleep(Duration::from_millis(100));
            }
        }
    }
}

#[cfg(test)]
mod testes {
    use super::{super::altura_do_tom, *};
    use som::{Saida, Som};
    use std::{f32::consts::TAU, io::Write};

    #[test]
    fn le_quem_esta_tocando() {
        let texto = "Sink Input #12\n\tDriver: PipeWire\n\tProperties:\n\t\tapplication.name = \"Firefox\"\n\t\t\
                     application.process.id = \"4321\"\n\nSink Input #15\n\tDriver: x\n\n";
        assert_eq!(ler(texto), [(12, Some(4321)), (15, None)]);
        assert_eq!(ler(""), []);
    }

    fn tom(altura: f32) -> Vec<f32> {
        let passo = altura * TAU / TAXA as f32;
        (0..TAXA * 6 * CANAIS)
            .map(|n| ((n / CANAIS) as f32 * passo).sin() * 0.3)
            .collect()
    }

    /// O FORCE toca um tom e outros dois programas tocam outros: só os deles podem aparecer.
    #[test]
    #[ignore = "precisa de um PulseAudio ou PipeWire no ar"]
    fn o_que_o_force_toca_fica_de_fora() {
        let saida = Saida::nova();
        let _nosso = saida.tocar(&Som::de_amostras(tom(1000.)), 1.);
        let mut deles: Vec<Child> = [440., 660.]
            .map(|altura| {
                let mut pacat = Command::new("pacat")
                    .args([
                        "--raw",
                        "--format=float32le",
                        "--rate=48000",
                        "--channels=2",
                    ])
                    .stdin(Stdio::piped())
                    .spawn()
                    .unwrap();
                let mut entra = pacat.stdin.take().unwrap();
                let bytes: Vec<u8> = tom(altura).into_iter().flat_map(f32::to_le_bytes).collect();
                thread::spawn(move || entra.write_all(&bytes));
                pacat
            })
            .into();
        thread::sleep(Duration::from_secs(1));
        assert_eq!(saida.erro(), None);
        let quantos = tocando().unwrap();
        assert_eq!(quantos.len(), 3, "{quantos:?}");
        assert!(
            quantos
                .iter()
                .any(|(_, dono)| *dono == Some(std::process::id()))
        );

        let parar = AtomicBool::new(false);
        let mut ouvido = Vec::new();
        Escuta::sem_nos().unwrap().rodar(&parar, |pedaco| {
            ouvido.extend(pedaco.iter().step_by(2).map(|a| f32::from(*a)));
            parar.store(ouvido.len() >= TAXA as usize * 3, Ordering::Relaxed);
        });
        for filho in &mut deles {
            let _ = filho.kill();
            let _ = filho.wait();
        }
        let util = &ouvido[TAXA as usize..];
        let [nosso, um, outro] = [1000., 440., 660.].map(|a| altura_do_tom(util, a));
        let mudas = util
            .windows(48)
            .filter(|w| w.iter().all(|a| *a == 0.))
            .count();
        println!("o nosso {nosso:.1}, os deles {um:.1} e {outro:.1}; {mudas} amostras mudas");
        let esperado = 0.3 * f32::from(i16::MAX);
        assert!(
            um > esperado * 0.8 && outro > esperado * 0.8,
            "faltou som: {um} e {outro}"
        );
        assert!(
            nosso < esperado / 100.,
            "o FORCE se ouviu de volta: {nosso}"
        );
        assert_eq!(mudas, 0, "o som picotou");
    }
}
