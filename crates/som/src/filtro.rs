//! O filtro Forte: tira o que não é voz (ventilador, chiado, zumbido). É o mesmo RNNoise da Saga.

use crate::BLOCO;
use nnnoiseless::DenoiseState;

/// O filtro trabalha com números do tamanho de 16 bits.
const ESCALA: f32 = 32_768.;

pub struct Filtro {
    rede: Box<DenoiseState<'static>>,
    entra: [f32; BLOCO],
    sai: [f32; BLOCO],
}

impl Default for Filtro {
    fn default() -> Self {
        Self {
            rede: DenoiseState::new(),
            entra: [0.; BLOCO],
            sai: [0.; BLOCO],
        }
    }
}

impl Filtro {
    /// Dez milissegundos de um canal só.
    pub fn passar(&mut self, voz: &mut [f32; BLOCO]) {
        for (para, de) in self.entra.iter_mut().zip(voz.iter()) {
            *para = de * ESCALA;
        }
        self.rede.process_frame(&mut self.sai, &self.entra);
        for (para, de) in voz.iter_mut().zip(&self.sai) {
            *para = de / ESCALA;
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::nivel;

    /// Quantos decibéis o filtro tira de um barulho sempre igual, depois de se acostumar.
    fn quanto_tira(grave: f32, volume: f32) -> f32 {
        let mut filtro = Filtro::default();
        let (mut semente, mut abafado) = (7u32, 0f32);
        let mut barulho = || {
            semente = semente.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let chiado = (semente >> 16) as f32 / 32_768. - 1.;
            abafado += (chiado - abafado) * grave;
            abafado * volume
        };
        let (mut antes, mut depois) = (0., 0.);
        for n in 0..1_000 {
            let mut bloco: [f32; BLOCO] = std::array::from_fn(|_| barulho());
            let cru = nivel(&bloco);
            filtro.passar(&mut bloco);
            if n >= 900 {
                antes += cru / 100.;
                depois += nivel(&bloco) / 100.;
            }
        }
        antes - depois
    }

    #[test]
    fn o_barulho_constante_some() {
        assert!(quanto_tira(0.02, 0.3) > 40., "ventilador");
        assert!(quanto_tira(1., 0.02) > 20., "chiado baixo");
    }
}
