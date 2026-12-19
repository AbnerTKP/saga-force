//! A saída de som do app: uma só, aberta enquanto houver o que tocar.

use crate::{
    Som,
    aparelhos::{self, SaidaAberta},
    mesa::{Id, Mesa},
};
use std::{
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        mpsc::{self, RecvTimeoutError},
    },
    time::Duration,
};

/// Sem nada tocando, a saída ainda fica aberta este tanto: abrir de novo a cada aviso atrasaria o som.
const FECHA_DEPOIS: u32 = 5;
const VOLTA: Duration = Duration::from_secs(1);

enum Ordem {
    Acorda,
    Aparelho(Option<String>),
    Caiu,
}

type Ouvinte = Box<dyn FnMut(&[f32]) + Send>;

/// O que a placa de som usa. Não tem o canal das ordens, para a thread saber quando ninguém mais
/// tem a saída.
#[derive(Default)]
struct Tocador {
    mesa: Mutex<Mesa>,
    ouvinte: Mutex<Option<Ouvinte>>,
    erro: Mutex<Option<String>>,
}

impl Tocador {
    fn mesa(&self) -> MutexGuard<'_, Mesa> {
        self.mesa.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn encher(&self, saida: &mut [f32]) {
        self.mesa().misturar(saida);
        let mut ouvinte = self.ouvinte.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(ouvinte) = ouvinte.as_mut() {
            ouvinte(saida);
        }
    }
}

struct Dentro {
    tocador: Arc<Tocador>,
    ordens: mpsc::Sender<Ordem>,
}

/// A saída de som. Copiar é barato, e todas as cópias tocam na mesma.
#[derive(Clone)]
pub struct Saida(Arc<Dentro>);

impl Saida {
    /// Não abre nada: o aparelho só é aberto quando algo toca.
    pub fn nova() -> Self {
        let (ordens, recebidas) = mpsc::channel();
        let tocador = Arc::<Tocador>::default();
        let dele = tocador.clone();
        let dentro = Arc::new(Dentro { tocador, ordens });
        // Fraca: com uma alça de verdade lá dentro, a thread nunca saberia que ninguém mais ouve.
        let de_quem = Arc::downgrade(&dentro);
        let fio = std::thread::Builder::new().name("saída de som".into());
        let _ = fio.spawn(move || {
            cuidar(&dele, &recebidas, move || {
                if let Some(dentro) = de_quem.upgrade() {
                    let _ = dentro.ordens.send(Ordem::Caiu);
                }
            });
        });
        Self(dentro)
    }

    /// Uma saída que não toca em lugar nenhum. Para testes.
    pub fn muda() -> Self {
        let (ordens, _) = mpsc::channel();
        Self(Arc::new(Dentro {
            tocador: Arc::default(),
            ordens,
        }))
    }

    /// Uma corrente de som, que chega aos poucos. Toca enquanto a alça existir.
    pub fn fonte(&self, volume: f32) -> Fonte {
        let id = self.0.tocador.mesa().corrente(volume);
        self.mandar(Ordem::Acorda);
        Fonte {
            saida: self.clone(),
            id,
        }
    }

    /// Toca do começo ao fim, mesmo que a alça se perca.
    pub fn tocar(&self, som: &Som, volume: f32) -> Tocando {
        let id = self.0.tocador.mesa().tocar(som.clone(), volume);
        self.mandar(Ordem::Acorda);
        Tocando {
            saida: self.clone(),
            id,
        }
    }

    /// `None` é seguir o sistema, inclusive quando ele troca.
    pub fn escolher(&self, aparelho: Option<String>) {
        self.mandar(Ordem::Aparelho(aparelho));
    }

    /// Quem recebe uma cópia do que sai nos alto-falantes, para o microfone descontar.
    pub fn escutar(&self, ouvinte: Option<Ouvinte>) {
        let dele = &self.0.tocador.ouvinte;
        *dele.lock().unwrap_or_else(PoisonError::into_inner) = ouvinte;
    }

    /// Por que não há som, se não há.
    pub fn erro(&self) -> Option<String> {
        let dele = &self.0.tocador.erro;
        dele.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn mandar(&self, ordem: Ordem) {
        let _ = self.0.ordens.send(ordem);
    }
}

/// Uma corrente de som na mesa. Largá-la a tira.
pub struct Fonte {
    saida: Saida,
    id: Id,
}

impl Fonte {
    /// Estéreo, 48 kHz, em 16 bits: como o WebRTC entrega.
    pub fn chegou(&self, som: &[i16]) {
        let amostras = som.iter().map(|a| f32::from(*a) / 32_768.);
        self.saida.0.tocador.mesa().chegou(self.id, amostras);
    }

    pub fn volume(&self, volume: f32) {
        self.saida.0.tocador.mesa().volume(self.id, volume);
    }
}

impl Drop for Fonte {
    fn drop(&mut self) {
        self.saida.0.tocador.mesa().tirar(self.id);
    }
}

/// Um som tocando do começo ao fim.
pub struct Tocando {
    saida: Saida,
    id: Id,
}

impl Tocando {
    pub fn parar(&self) {
        self.saida.0.tocador.mesa().tirar(self.id);
    }

    pub fn volume(&self, volume: f32) {
        self.saida.0.tocador.mesa().volume(self.id, volume);
    }

    pub fn acabou(&self) -> bool {
        !self.saida.0.tocador.mesa().tem(self.id)
    }
}

/// Quantas vezes se tenta a saída escolhida antes de tocar na do sistema. Ligada e sem abrir, ela
/// costuma estar presa por outro programa.
const INSISTE: u32 = 2;

/// A thread que abre, fecha e troca o aparelho. Parada, não gasta nada.
fn cuidar(
    tocador: &Arc<Tocador>,
    ordens: &mpsc::Receiver<Ordem>,
    caiu: impl Fn() + Clone + Send + 'static,
) {
    let mut escolhido: Option<String> = None;
    let mut aberta: Option<SaidaAberta> = None;
    let (mut parada, mut falhas) = (0, 0);
    loop {
        let querendo = !tocador.mesa().vazia();
        let ordem = if aberta.is_some() || querendo {
            ordens.recv_timeout(VOLTA)
        } else {
            ordens.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        match ordem {
            Ok(Ordem::Acorda) => parada = 0,
            Ok(Ordem::Aparelho(id)) => {
                if escolhido != id {
                    escolhido = id;
                    aberta = None;
                    falhas = 0;
                }
            }
            Ok(Ordem::Caiu) => aberta = None,
            Err(RecvTimeoutError::Timeout) => {
                parada = if querendo { 0 } else { parada + 1 };
                let de_reserva = aberta.as_ref().is_some_and(|a| a.de_reserva);
                let voltou =
                    || de_reserva && escolhido.as_deref().is_some_and(aparelhos::esta_ligado);
                if parada >= FECHA_DEPOIS || voltou() {
                    aberta = None;
                }
            }
            Err(RecvTimeoutError::Disconnected) => return,
        }
        // Sem sucesso, a próxima volta tenta de novo: o fone pode estar só trocando de modo.
        if aberta.is_none() && !tocador.mesa().vazia() {
            let toca = tocador.clone();
            let abriu = aparelhos::abrir_saida(
                escolhido.as_deref().filter(|_| falhas < INSISTE),
                move |saida| toca.encher(saida),
                caiu.clone(),
            );
            let erro = match abriu {
                Ok(fluxo) => {
                    aberta = Some(fluxo);
                    falhas = 0;
                    None
                }
                Err(erro) => {
                    falhas += 1;
                    Some(erro)
                }
            };
            let dele = &tocador.erro;
            *dele.lock().unwrap_or_else(PoisonError::into_inner) = erro;
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn largar_a_fonte_esvazia_a_mesa() {
        let saida = Saida::muda();
        let fonte = saida.fonte(1.);
        let som = saida.tocar(&Som::de_amostras(vec![0.; 100]), 1.);
        assert!(!som.acabou());
        som.parar();
        assert!(som.acabou());
        assert!(!saida.0.tocador.mesa().vazia());
        drop(fonte);
        assert!(saida.0.tocador.mesa().vazia());
    }

    /// Abre a saída de verdade e toca silêncio. Precisa de uma placa de som.
    #[test]
    #[ignore = "abre a placa de som"]
    fn a_saida_de_verdade_abre_toca_e_fecha() {
        let saida = Saida::nova();
        let (manda, ouvidas) = mpsc::channel();
        saida.escutar(Some(Box::new(move |som| {
            let _ = manda.send(som.len());
        })));
        let som = saida.tocar(&Som::de_amostras(vec![0.; 48_000]), 1.);
        std::thread::sleep(Duration::from_millis(1_200));
        assert_eq!(saida.erro(), None);
        assert!(som.acabou());
        let quantas: usize = ouvidas.try_iter().sum();
        assert!(quantas > 80_000, "{quantas}");
    }

    /// Perguntar pela escolhida a cada segundo não pode interromper o que toca na de reserva.
    #[test]
    #[ignore = "abre a placa de som"]
    fn sem_a_escolhida_toca_na_do_sistema() {
        let saida = Saida::nova();
        saida.escolher(Some("wasapi:{0.0.0.00000000}.{nenhuma}".into()));
        let (manda, ouvidas) = mpsc::channel();
        saida.escutar(Some(Box::new(move |som| {
            let _ = manda.send(som.len());
        })));
        let _som = saida.tocar(&Som::de_amostras(vec![0.; 4 * 96_000]), 1.);
        // Abrir demora o que o computador quiser; o que se conta é daí em diante.
        std::thread::sleep(Duration::from_millis(1_200));
        let _ = ouvidas.try_iter().count();
        std::thread::sleep(Duration::from_secs(2));
        assert_eq!(saida.erro(), None);
        let quantas: usize = ouvidas.try_iter().sum();
        assert!(quantas > 180_000, "{quantas}");
    }
}
