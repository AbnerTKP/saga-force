//! Se o que toca aqui volta pelo microfone. De fone não volta, e então o cancelamento de eco só
//! atrapalha: com duas pessoas falando juntas, ele toma a voz de uma pelo eco da outra e a engole.

use som::{BLOCO, CANAIS, PISO, nivel};
use std::collections::VecDeque;

/// Quantos blocos de dez milissegundos se juntam em cada medida.
const MEDIDA: usize = 10;
/// Quantas medidas seguidas o som precisa durar: o eco chega até uns 300 ms depois do que tocou.
const SEGUIDAS: usize = 4;
/// A partir daqui, o que toca é alto o bastante para se ouvir de volta, se houver caixa de som.
const TOCANDO: f32 = -40.;
/// Abaixo daqui, nada toca, e o microfone só ouve a sala e a própria pessoa.
const CALADO: f32 = -55.;
/// Quanto a medida da sala varia sozinha.
const FOLGA: f32 = 3.;
/// Numa sala mais barulhenta que isto não dá para saber, e o cancelamento fica.
const SALA: f32 = -50.;
/// A sala sobe devagar na conta, para a própria fala não passar por ela: meio decibel por segundo.
const SOBE: f32 = 0.05;
/// Cinco segundos ouvindo a sala antes de confiar nela.
const CONHECE: u32 = 50;
/// Meio segundo com som tocando e o microfone quieto: é fone.
const QUIETO: u32 = 5;
/// Vinte segundos com som tocando e o microfone nunca quieto: na dúvida, o cancelamento volta.
const NUNCA_QUIETO: u32 = 200;
/// Em quantos blocos se procura o eco, e até quantos blocos ele demora: três segundos, e 400 ms.
const JANELA: usize = 300;
const DEMORA: usize = 40;
/// O quanto o microfone sobe e desce junto com o que toca. Duas falas ao mesmo tempo não chegam ao
/// primeiro, e só de fone se fica abaixo do segundo: entre os dois, nada muda.
const PARECIDO: f32 = 0.75;
const DIFERENTE: f32 = 0.5;

/// Na dúvida, há eco: só o microfone quieto enquanto alguém fala prova o contrário.
#[derive(Default)]
pub(crate) struct Eco {
    blocos: usize,
    tocou: f32,
    /// De cada bloco, o volume do que tocou e o do que o microfone ouviu.
    passado: VecDeque<(f32, f32)>,
    ultimas: [Option<f32>; SEGUIDAS],
    sala: Option<f32>,
    conhece: u32,
    quieto: u32,
    nunca_quieto: u32,
    sem_eco: bool,
}

impl Eco {
    pub(crate) fn existe(&self) -> bool {
        !self.sem_eco
    }

    /// O que saiu nos alto-falantes, dos dois lados.
    pub(crate) fn tocou(&mut self, som: &[f32]) {
        self.tocou += som.iter().map(|a| a * a).sum::<f32>();
    }

    /// O bloco do microfone, antes de qualquer tratamento.
    pub(crate) fn ouviu(&mut self, voz: &[f32; BLOCO]) {
        let tocou = (10. * (self.tocou / (BLOCO * CANAIS) as f32).log10()).max(PISO);
        self.tocou = 0.;
        self.passado.push_back((tocou, nivel(voz)));
        if self.passado.len() > JANELA + DEMORA {
            self.passado.pop_front();
        }
        self.blocos += 1;
        if self.blocos.is_multiple_of(MEDIDA) {
            let junta = |qual: fn(&(f32, f32)) -> f32| {
                let ultimos = self.passado.iter().rev().take(MEDIDA);
                let soma: f32 = ultimos.map(|b| 10f32.powf(qual(b) / 10.)).sum();
                10. * (soma / MEDIDA as f32).log10()
            };
            self.medir(junta(|b| b.0), junta(|b| b.1));
        }
        if self.sem_eco && self.blocos.is_multiple_of(5 * MEDIDA) && self.parecido() > PARECIDO {
            (self.sem_eco, self.quieto) = (false, 0);
        }
    }

    /// De 0 a 1, o quanto o volume do microfone acompanha o do que tocou, no melhor atraso.
    fn parecido(&self) -> f32 {
        if self.passado.len() < JANELA + DEMORA {
            return 0.;
        }
        // O silêncio digital fica longe demais da fala, e pesaria mais que ela.
        let tocou: Vec<f32> = self.passado.iter().map(|b| b.0.max(-60.)).collect();
        let ouviu: Vec<f32> = self.passado.iter().map(|b| b.1.max(-80.)).collect();
        (0..=DEMORA)
            .map(|d| juntos(&tocou[DEMORA - d..][..JANELA], &ouviu[DEMORA..]))
            .fold(0., f32::max)
    }

    fn medir(&mut self, tocou: f32, ouviu: f32) {
        self.ultimas.rotate_left(1);
        self.ultimas[SEGUIDAS - 1] = Some(tocou);
        let todas = |vale: fn(f32) -> bool| self.ultimas.iter().all(|u| u.is_some_and(vale));
        if todas(|u| u < CALADO) {
            self.sala = Some(self.sala.map_or(ouviu, |s| (s + SOBE).min(ouviu)));
            self.conhece += 1;
        } else if todas(|u| u > TOCANDO) {
            let sala = self.sala.filter(|s| *s < SALA && self.conhece >= CONHECE);
            if sala.is_some_and(|s| ouviu <= s + FOLGA) {
                self.nunca_quieto = 0;
                self.quieto += 1;
                // Uma caixa baixinha também deixa o microfone quieto de vez em quando.
                if !self.sem_eco && self.quieto >= QUIETO {
                    self.sem_eco = self.parecido() < DIFERENTE;
                }
            } else {
                self.nunca_quieto += 1;
                if self.nunca_quieto >= NUNCA_QUIETO {
                    (self.sem_eco, self.quieto) = (false, 0);
                }
            }
        }
    }
}

/// A correlação entre os dois, de -1 a 1. O que não varia não se parece com nada.
fn juntos(a: &[f32], b: &[f32]) -> f32 {
    let n = a.len().min(b.len()) as f32;
    let (ma, mb) = (a.iter().sum::<f32>() / n, b.iter().sum::<f32>() / n);
    let (mut ab, mut aa, mut bb) = (0., 0., 0.);
    for (a, b) in a.iter().zip(b) {
        let (a, b) = (a - ma, b - mb);
        ab += a * b;
        aa += a * a;
        bb += b * b;
    }
    // Três decibéis de variação, dos dois lados, é menos do que qualquer fala faz.
    if aa.min(bb) < 9. * n {
        return 0.;
    }
    ab / (aa * bb).sqrt()
}

#[cfg(test)]
mod testes {
    use super::*;

    const VOZ: f32 = -25.;
    const QUARTO: f32 = -65.;

    /// Depois de tantos segundos com isto tocando e isto no microfone.
    fn segundos(eco: &mut Eco, quantos: usize, tocou: f32, ouviu: f32) -> bool {
        (0..quantos * 10).for_each(|_| eco.medir(tocou, ouviu));
        eco.existe()
    }

    #[test]
    fn de_fone_o_microfone_fica_quieto_enquanto_o_outro_fala() {
        let mut eco = Eco::default();
        assert!(segundos(&mut eco, 6, PISO, QUARTO), "na dúvida, há eco");
        assert!(!segundos(&mut eco, 1, VOZ, QUARTO));
        assert!(!segundos(&mut eco, 2, VOZ, VOZ), "falar junto não é eco");
        assert!(!segundos(&mut eco, 60, PISO, VOZ));
    }

    #[test]
    fn na_caixa_de_som_o_cancelamento_fica() {
        let mut eco = Eco::default();
        segundos(&mut eco, 6, PISO, QUARTO);
        assert!(segundos(&mut eco, 60, VOZ, QUARTO + 10.));
    }

    #[test]
    fn quem_tira_o_fone_ganha_o_cancelamento_de_volta() {
        let mut eco = Eco::default();
        // Uma fala tocando, e o que dela volta: nada, ou a mesma coisa 120 ms depois e mais baixa.
        let mut passar = |volta: f32, segundos: usize| {
            for n in 0..segundos * 100 {
                let fala = |n: usize| 0.2 * ((n / 13 * 7) % 10) as f32 / 10.;
                let toca = if eco.conhece < 60 { 0. } else { fala(n) };
                eco.tocou(&[toca; BLOCO * CANAIS]);
                eco.ouviu(&[0.0005 + volta * fala(n.saturating_sub(12)); BLOCO]);
            }
            eco.existe()
        };
        assert!(!passar(0., 10));
        assert!(!passar(0., 10));
        assert!(passar(0.1, 4));
    }

    /// O que toca sem parar, como música, seria tomado pelo barulho da sala.
    #[test]
    fn sem_conhecer_a_sala_nao_se_decide() {
        let mut eco = Eco::default();
        assert!(segundos(&mut eco, 60, VOZ, QUARTO), "nunca houve silêncio");
        let mut eco = Eco::default();
        segundos(&mut eco, 2, PISO, -30.);
        assert!(segundos(&mut eco, 60, VOZ, -32.), "era a fala dela");
        let mut eco = Eco::default();
        segundos(&mut eco, 20, PISO, -45.);
        assert!(segundos(&mut eco, 60, VOZ, -45.), "a sala é barulhenta");
    }
}
