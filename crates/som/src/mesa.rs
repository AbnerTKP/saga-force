//! A mesa de som: junta tudo o que toca agora, cada coisa no seu volume.

use crate::{CANAIS, Som, TAXA};
use std::collections::{BTreeMap, VecDeque};

const fn ms(quantos: usize) -> usize {
    TAXA as usize / 1000 * quantos * CANAIS
}

/// Quanto juntar antes de começar, para um atraso pequeno da rede não virar um buraco.
const ENCHER: usize = ms(40);
/// Fora desta faixa a corrente corre um nada mais depressa ou mais devagar, até voltar a ela: o
/// relógio da placa de som nunca é igual ao de quem manda.
const POUCO: usize = ms(20);
const MUITO: usize = ms(70);
/// Daqui para cima é atraso acumulado, e o velho se joga fora.
const DEMAIS: usize = ms(200);
/// Três milésimos não se percebem nem em música.
const PRESSA: f64 = 0.003;

pub(crate) type Id = u64;

enum Conteudo {
    /// Chega aos poucos, de alguém ou de um arquivo longo.
    Corrente(Corrente),
    /// Está inteiro na memória.
    Inteiro { som: Som, onde: usize },
}

#[derive(Default)]
struct Corrente {
    fila: VecDeque<f32>,
    tocando: bool,
    fracao: f64,
}

struct Canal {
    conteudo: Conteudo,
    volume: f32,
    /// O volume que está valendo. Vai até o pedido aos poucos, para não estalar.
    agora: f32,
}

#[derive(Default)]
pub(crate) struct Mesa {
    canais: BTreeMap<Id, Canal>,
    proximo: Id,
}

impl Mesa {
    pub(crate) fn corrente(&mut self, volume: f32) -> Id {
        self.por_canal(Conteudo::Corrente(Corrente::default()), volume)
    }

    pub(crate) fn tocar(&mut self, som: Som, volume: f32) -> Id {
        self.por_canal(Conteudo::Inteiro { som, onde: 0 }, volume)
    }

    fn por_canal(&mut self, conteudo: Conteudo, volume: f32) -> Id {
        self.proximo += 1;
        let canal = Canal {
            conteudo,
            volume,
            agora: volume,
        };
        self.canais.insert(self.proximo, canal);
        self.proximo
    }

    pub(crate) fn tirar(&mut self, id: Id) {
        self.canais.remove(&id);
    }

    pub(crate) fn tem(&self, id: Id) -> bool {
        self.canais.contains_key(&id)
    }

    pub(crate) fn vazia(&self) -> bool {
        self.canais.is_empty()
    }

    pub(crate) fn volume(&mut self, id: Id, volume: f32) {
        if let Some(canal) = self.canais.get_mut(&id) {
            canal.volume = volume;
        }
    }

    /// Chegou mais som de uma corrente.
    pub(crate) fn chegou(&mut self, id: Id, som: impl Iterator<Item = f32>) {
        let Some(Canal {
            conteudo: Conteudo::Corrente(corrente),
            ..
        }) = self.canais.get_mut(&id)
        else {
            return;
        };
        corrente.fila.extend(som);
        if corrente.fila.len() > DEMAIS {
            let velho = corrente.fila.len() - ENCHER;
            corrente.fila.drain(..velho / CANAIS * CANAIS);
        }
    }

    /// Enche `saida` com a soma de tudo. O que acabou sai da mesa.
    pub(crate) fn misturar(&mut self, saida: &mut [f32]) {
        saida.fill(0.);
        self.canais.retain(|_, canal| canal.somar_em(saida));
        for amostra in saida {
            *amostra = amostra.clamp(-1., 1.);
        }
    }
}

impl Canal {
    /// Devolve `false` quando não tem mais nada a tocar.
    fn somar_em(&mut self, saida: &mut [f32]) -> bool {
        // O volume leva uns 10 ms para chegar ao pedido, seja qual for o tamanho do pedaço.
        let passo = 1. / (TAXA as f32 / 100.);
        let (agora, pedido) = (&mut self.agora, self.volume);
        let mut somar = |para: &mut [f32; CANAIS], som: [f32; CANAIS]| {
            *agora += (pedido - *agora).clamp(-passo, passo);
            for (para, de) in para.iter_mut().zip(som) {
                *para += de * *agora;
            }
        };
        match &mut self.conteudo {
            Conteudo::Inteiro { som, onde } => {
                let resto = &som.amostras()[*onde..];
                let (para, _) = saida.as_chunks_mut();
                for (para, som) in para.iter_mut().zip(resto.as_chunks().0) {
                    somar(para, *som);
                }
                *onde = (*onde + saida.len()).min(som.amostras().len());
                *onde < som.amostras().len()
            }
            Conteudo::Corrente(corrente) => {
                for para in saida.as_chunks_mut().0 {
                    let Some(som) = corrente.proximo() else { break };
                    somar(para, som);
                }
                true
            }
        }
    }
}

impl Corrente {
    fn proximo(&mut self) -> Option<[f32; CANAIS]> {
        if !self.tocando {
            self.tocando = self.fila.len() >= ENCHER;
            self.fracao = 0.;
        }
        if !self.tocando {
            return None;
        }
        // Dois quadros: entre eles é que cai a fração.
        if self.fila.len() < 2 * CANAIS {
            self.tocando = false;
            return None;
        }
        let t = self.fracao as f32;
        let som = std::array::from_fn(|lado| {
            let (a, b) = (self.fila[lado], self.fila[lado + CANAIS]);
            a + (b - a) * t
        });
        self.fracao += match self.fila.len() {
            n if n < POUCO => 1. - PRESSA,
            n if n > MUITO => 1. + PRESSA,
            // No meio da faixa, anda inteiro e a fração some sem ninguém ouvir.
            _ => 1.,
        };
        while self.fracao >= 1. && self.fila.len() >= CANAIS {
            self.fila.drain(..CANAIS);
            self.fracao -= 1.;
        }
        Some(som)
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::BLOCO;

    const PEDACO: usize = BLOCO * CANAIS;

    fn pico(som: &[f32]) -> f32 {
        som.iter().fold(0., |p, a| p.max(a.abs()))
    }

    fn misturar(mesa: &mut Mesa, blocos: usize) -> Vec<f32> {
        let mut saida = vec![9.; PEDACO * blocos];
        for bloco in saida.chunks_mut(PEDACO) {
            mesa.misturar(bloco);
        }
        saida
    }

    #[test]
    fn cada_um_no_seu_volume_e_a_soma_nao_estoura() {
        let mut mesa = Mesa::default();
        let som = Som::de_amostras(vec![0.5; PEDACO * 4]);
        mesa.tocar(som.clone(), 1.);
        mesa.tocar(som.clone(), 0.5);
        assert!((pico(&misturar(&mut mesa, 1)) - 0.75).abs() < 1e-6);
        mesa.tocar(som, 1.);
        assert_eq!(pico(&misturar(&mut mesa, 1)), 1.);
    }

    #[test]
    fn o_que_acaba_sai_da_mesa() {
        let mut mesa = Mesa::default();
        let id = mesa.tocar(Som::de_amostras(vec![0.5; PEDACO + 10]), 1.);
        misturar(&mut mesa, 1);
        assert!(mesa.tem(id));
        let resto = misturar(&mut mesa, 1);
        assert_eq!(resto.iter().filter(|a| **a != 0.).count(), 10);
        assert!(mesa.vazia());
        assert_eq!(pico(&misturar(&mut mesa, 1)), 0.);
    }

    #[test]
    fn a_corrente_espera_juntar_um_pouco_antes_de_comecar() {
        let mut mesa = Mesa::default();
        let id = mesa.corrente(1.);
        mesa.chegou(id, [0.5; PEDACO].into_iter());
        assert_eq!(pico(&misturar(&mut mesa, 1)), 0.);
        for _ in 0..3 {
            mesa.chegou(id, [0.5; PEDACO].into_iter());
        }
        assert_eq!(pico(&misturar(&mut mesa, 1)), 0.5);
    }

    /// O relógio de quem manda nunca é igual ao da placa. Um por mil de diferença, por dez
    /// minutos, não pode nem esvaziar a fila nem atrasar a voz.
    #[test]
    fn relogios_diferentes_nao_fazem_buraco_nem_atraso() {
        for diferenca in [-0.001, 0.001] {
            let mut mesa = Mesa::default();
            let id = mesa.corrente(1.);
            mesa.chegou(id, [0.5; PEDACO * 5].into_iter());
            let mut devendo = 0.;
            for n in 0..60_000 {
                devendo += BLOCO as f64 * (1. + diferenca);
                let quantos = devendo as usize;
                devendo -= quantos as f64;
                mesa.chegou(id, std::iter::repeat_n(0.5, quantos * CANAIS));
                let som = misturar(&mut mesa, 1);
                let buracos = som.iter().filter(|a| **a == 0.).count();
                assert_eq!(buracos, 0, "bloco {n}, relógio {diferenca}");
            }
            let Conteudo::Corrente(corrente) = &mesa.canais[&id].conteudo else {
                unreachable!()
            };
            assert!(corrente.fila.len() < ms(100), "{}", corrente.fila.len());
        }
    }

    #[test]
    fn o_atraso_acumulado_se_joga_fora() {
        let mut mesa = Mesa::default();
        let id = mesa.corrente(1.);
        for n in 0..100 {
            mesa.chegou(id, std::iter::repeat_n(n as f32 / 100., PEDACO));
        }
        let primeiro = misturar(&mut mesa, 1)[0];
        assert!(primeiro > 0.75, "começou do velho: {primeiro}");
    }

    #[test]
    fn mudar_o_volume_nao_da_um_salto() {
        let mut mesa = Mesa::default();
        let id = mesa.tocar(Som::de_amostras(vec![1.; PEDACO * 4]), 1.);
        misturar(&mut mesa, 1);
        mesa.volume(id, 0.);
        let descendo = misturar(&mut mesa, 2);
        let salto = descendo.chunks(CANAIS).map(|q| q[0]).collect::<Vec<_>>();
        assert!(salto.windows(2).all(|p| (p[0] - p[1]).abs() < 0.01));
        assert_eq!(*descendo.last().unwrap(), 0.);
    }
}
