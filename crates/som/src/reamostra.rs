//! De qualquer taxa e número de canais para a 48 kHz estéreo.

use crate::{CANAIS, TAXA};

/// Interpolação cúbica (Hermite) entre quatro amostras. Para voz, efeito e música de fundo não se
/// distingue de um filtro longo, e custa quase nada.
pub(crate) struct Reamostra {
    passo: f64,
    /// Onde estou entre `antes[1]` e `antes[2]`.
    fracao: f64,
    antes: [[f32; CANAIS]; 4],
}

impl Reamostra {
    pub(crate) fn de(taxa: u32) -> Self {
        Self {
            passo: f64::from(taxa.max(1)) / f64::from(TAXA),
            fracao: 0.,
            antes: [[0.; CANAIS]; 4],
        }
    }

    /// `entrada` tem `canais` por quadro. Mono vai para os dois lados; de mais de dois, ficam os
    /// dois primeiros, que são a esquerda e a direita em todo formato.
    pub(crate) fn passar(&mut self, entrada: &[f32], canais: usize, saida: &mut Vec<f32>) {
        for quadro in entrada.chunks_exact(canais.max(1)) {
            let lados = [quadro[0], quadro[usize::from(canais > 1)]];
            if self.passo == 1. {
                saida.extend(lados);
                continue;
            }
            self.antes.rotate_left(1);
            self.antes[3] = lados;
            while self.fracao < 1. {
                for lado in 0..CANAIS {
                    saida.push(hermite(self.antes.map(|a| a[lado]), self.fracao as f32));
                }
                self.fracao += self.passo;
            }
            self.fracao -= 1.;
        }
    }
}

fn hermite([a, b, c, d]: [f32; 4], t: f32) -> f32 {
    let um = (c - a) * 0.5;
    let dois = a - 2.5 * b + 2. * c - 0.5 * d;
    let tres = (d - a) * 0.5 + (b - c) * 1.5;
    ((tres * t + dois) * t + um) * t + b
}

#[cfg(test)]
mod testes {
    use super::*;

    fn tom(taxa: u32, segundos: f32) -> Vec<f32> {
        let quantas = (taxa as f32 * segundos) as usize;
        let onda = |n| (n as f32 / taxa as f32 * 440. * std::f32::consts::TAU).sin();
        (0..quantas).map(onda).collect()
    }

    /// Quantas vezes o lado esquerdo cruza o zero subindo: os ciclos que passaram.
    fn ciclos(som: &[f32]) -> usize {
        let lado: Vec<f32> = som.iter().step_by(CANAIS).copied().collect();
        lado.windows(2).filter(|p| p[0] < 0. && p[1] >= 0.).count()
    }

    #[test]
    fn o_tom_continua_no_tom_venha_de_que_taxa_vier() {
        for taxa in [8_000, 22_050, 44_100, 48_000, 96_000] {
            let mut saida = Vec::new();
            Reamostra::de(taxa).passar(&tom(taxa, 1.), 1, &mut saida);
            let quadros = saida.len() / CANAIS;
            assert!(quadros.abs_diff(TAXA as usize) < 4, "{taxa}: {quadros}");
            assert!(ciclos(&saida).abs_diff(440) <= 1, "{taxa}");
            let pico = saida.iter().fold(0f32, |p, a| p.max(a.abs()));
            assert!((0.97..1.03).contains(&pico), "{taxa}: {pico}");
        }
    }

    #[test]
    fn em_pedacos_da_o_mesmo_que_de_uma_vez() {
        let onda = tom(44_100, 0.2);
        let (mut inteiro, mut picado) = (Vec::new(), Vec::new());
        Reamostra::de(44_100).passar(&onda, 1, &mut inteiro);
        let mut aos_poucos = Reamostra::de(44_100);
        for pedaco in onda.chunks(137) {
            aos_poucos.passar(pedaco, 1, &mut picado);
        }
        assert_eq!(inteiro, picado);
    }

    #[test]
    fn mono_vai_para_os_dois_lados_e_o_surround_fica_com_a_frente() {
        let mut saida = Vec::new();
        Reamostra::de(TAXA).passar(&[0.1, 0.2], 1, &mut saida);
        Reamostra::de(TAXA).passar(&[0.3, 0.4, 0.9, 0.9, 0.9, 0.9], 6, &mut saida);
        assert_eq!(saida, [0.1, 0.1, 0.2, 0.2, 0.3, 0.4]);
    }
}
