//! O corte do microfone: abaixo de certo volume, nada sai. A mesma régua da Saga
//! (`sensibilidade.ts`), com a mesma folga e a mesma demora, porque a pessoa já a ajustou lá.

/// O fim da régua, em decibéis. Abaixo disto é silêncio.
pub const PISO: f32 = -100.;
/// Depois de aberto, só fecha este tanto abaixo do corte: sem folga, a voz picotaria em cima dele.
const FOLGA: f32 = 4.;
/// Quanto tempo abaixo do corte até fechar. Menos que isto come o fim das palavras.
const SEGURA_MS: f32 = 300.;
/// A queda do medidor é suave; a subida, na hora, para não comer o começo.
const QUEDA_MS: f32 = 60.;
const SUBIR_MS: f32 = 4.;
const DESCER_MS: f32 = 60.;

/// O volume de um bloco, em decibéis.
pub fn nivel(amostras: &[f32]) -> f32 {
    let soma: f32 = amostras.iter().map(|a| a * a).sum();
    if soma <= 0. {
        return PISO;
    }
    (10. * (soma / amostras.len() as f32).log10()).max(PISO)
}

pub fn porcento_do_db(db: f32) -> f32 {
    ((db - PISO) / -PISO * 100.).clamp(0., 100.)
}

pub fn db_do_porcento(porcento: f32) -> f32 {
    PISO + porcento.clamp(0., 100.) / 100. * -PISO
}

#[derive(Debug, Clone)]
pub struct Portao {
    pub corte: f32,
    aberto: bool,
    nivel: f32,
    abaixo_ha: f32,
    ganho: f32,
}

impl Portao {
    pub fn novo(corte: f32) -> Self {
        Self {
            corte,
            aberto: false,
            nivel: PISO,
            abaixo_ha: 0.,
            ganho: 0.,
        }
    }

    pub fn aberto(&self) -> bool {
        self.aberto
    }

    /// O volume que o medidor mostra.
    pub fn nivel(&self) -> f32 {
        self.nivel
    }

    /// Um pedaço de voz, de um canal só, a 48 kHz.
    pub fn passar(&mut self, voz: &mut [f32]) {
        // Pedaços pequenos, para o começo da palavra não esperar o bloco inteiro.
        for pedaco in voz.chunks_mut(120) {
            let ms = pedaco.len() as f32 / (crate::TAXA as f32 / 1000.);
            self.medir(nivel(pedaco), ms);
            let (alvo, passo) = if self.aberto {
                (1., ms / SUBIR_MS / pedaco.len() as f32)
            } else {
                (0., ms / DESCER_MS / pedaco.len() as f32)
            };
            for amostra in pedaco {
                self.ganho += (alvo - self.ganho).clamp(-passo, passo);
                *amostra *= self.ganho;
            }
        }
    }

    fn medir(&mut self, agora: f32, ms: f32) {
        self.nivel = if agora > self.nivel {
            agora
        } else {
            self.nivel + (agora - self.nivel) * (ms / QUEDA_MS).min(1.)
        };
        if self.nivel > self.corte {
            self.aberto = true;
            self.abaixo_ha = 0.;
        } else if self.nivel < self.corte - FOLGA {
            self.abaixo_ha += ms;
            self.aberto &= self.abaixo_ha < SEGURA_MS;
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::BLOCO;

    /// `ms` de um tom no volume pedido, medido como o medidor mede.
    fn tom(db: f32, ms: usize) -> Vec<f32> {
        let pico = 10f32.powf(db / 20.) * std::f32::consts::SQRT_2;
        let onda = |n| (n as f32 / 48_000. * 400. * std::f32::consts::TAU).sin() * pico;
        (0..ms * 48).map(onda).collect()
    }

    fn passar(portao: &mut Portao, mut voz: Vec<f32>) -> Vec<f32> {
        voz.chunks_mut(BLOCO).for_each(|b| portao.passar(b));
        voz
    }

    #[test]
    fn a_regua_vai_e_volta() {
        assert_eq!(porcento_do_db(PISO), 0.);
        assert_eq!(porcento_do_db(0.), 100.);
        assert_eq!(db_do_porcento(50.), -50.);
        assert_eq!(nivel(&[0.; 480]), PISO);
        assert!((nivel(&tom(-20., 100)) + 20.).abs() < 0.1);
    }

    #[test]
    fn a_voz_passa_inteira_e_o_barulho_da_casa_nao() {
        let mut portao = Portao::novo(-50.);
        let barulho = passar(&mut portao, tom(-60., 500));
        assert!(barulho.iter().all(|a| *a == 0.));
        let voz = passar(&mut portao, tom(-20., 500));
        assert!(
            (nivel(&voz[480..]) + 20.).abs() < 0.2,
            "a voz chega no volume dela"
        );
    }

    #[test]
    fn a_pausa_entre_palavras_nao_fecha_e_o_silencio_fecha() {
        let mut portao = Portao::novo(-50.);
        passar(&mut portao, tom(-20., 300));
        passar(&mut portao, tom(-70., 200));
        assert!(portao.aberto(), "200 ms ainda é a mesma frase");
        passar(&mut portao, tom(-70., 1_000));
        assert!(!portao.aberto());
    }

    /// Foi o que fez a Saga tirar o corte automático: depois de um grito, a fala normal não pode
    /// ficar de fora.
    #[test]
    fn um_grito_nao_muda_o_corte() {
        let mut portao = Portao::novo(-50.);
        passar(&mut portao, tom(-3., 2_000));
        passar(&mut portao, tom(-80., 1_000));
        let voz = passar(&mut portao, tom(-35., 500));
        assert!((nivel(&voz[480..]) + 35.).abs() < 0.3);
    }
}
