//! As barras da introdução. A azul é o que a Saga gastava, e queima da direita para a esquerda até sobrar a
//! vermelha, que é o que o FORCE gasta.

use crate::fogo::{CASA, Fogo, Lenha, acende, de_0_a_1, em_bytes, em_faixas, mistura, nuvem, vai};
use image::RgbaImage;
use nucleo::tema;

/// O tamanho do desenho, em pontos: a caixa inteira de lado a lado, com espaço em cima para a chama.
pub const LARGURA: f32 = 538.;
pub const TOPO: f32 = 40.;
/// De uma barra até a outra, com o texto dela em cima.
pub const LINHA: f32 = 58.;
/// Dos lados, até onde começa a barra.
pub const LADO: f32 = 27.;
const BARRA: f32 = 14.;
const ATE_A_BARRA: f32 = 32.;
const COMPRIDA: f32 = LARGURA - 2. * LADO;

/// O azul da Saga. Passa no contraste e no daltonismo ao lado do vermelho, sobre o fundo da caixa.
pub const SAGA: u32 = 0x4f8ff0;
/// O que sobra da barra azul depois de queimar.
const CINZA: u32 = 0x22304d;

/// Quando a primeira pega fogo, quanto depois pega a seguinte, e quanto cada uma leva, em milissegundos.
const PEGA: f32 = 450.;
const DEPOIS: f32 = 260.;
const TOMA: f32 = 1500.;
const APAGA: f32 = 1200.;

pub struct Barras {
    escala: f32,
    /// De 0 a 1, quanto sobra de cada uma.
    sobras: Vec<f32>,
    fogo: Fogo,
}

/// Em que instante a barra `i` queima em `x`, de 0 a 1. O que sobra fica livre do azul no fim.
fn queima(i: usize, sobra: f32, x: f32) -> f32 {
    let caminho = ((1. - x) / (1. - sobra)).clamp(0., 1.);
    PEGA + DEPOIS * i as f32 + TOMA * caminho
}

impl Barras {
    pub fn novas(sobras: Vec<f32>, escala: f32) -> Self {
        let mut lenha = Vec::new();
        for (i, sobra) in sobras.iter().enumerate() {
            let alto = Self::alto(i);
            for gy in (alto / CASA) as usize..((alto + BARRA) / CASA) as usize {
                let de = LADO + COMPRIDA * sobra;
                for gx in (de / CASA) as usize..((LADO + COMPRIDA) / CASA) as usize {
                    let x = (gx as f32 * CASA - LADO) / COMPRIDA;
                    let torto = nuvem(gx as f32 * 3., gy as f32 * 9.) - 0.5;
                    lenha.push(Lenha {
                        casa: (gx, gy),
                        quando: queima(i, *sobra, x) + 60. * torto,
                        forca: 0.8,
                    });
                }
            }
        }
        let altura = Self::altura(sobras.len());
        Self {
            escala,
            sobras,
            fogo: Fogo::novo((LARGURA, altura), 22., 2.1, lenha),
        }
    }

    pub fn altura(quantas: usize) -> f32 {
        TOPO + LINHA * quantas as f32
    }

    /// Quando não há mais nada queimando.
    pub fn fim(quantas: usize) -> f32 {
        PEGA + DEPOIS * quantas.saturating_sub(1) as f32 + TOMA + APAGA
    }

    fn alto(i: usize) -> f32 {
        TOPO + LINHA * i as f32 + ATE_A_BARRA
    }

    /// Quanto ainda resta da barra `i` neste instante, de 0 a 1.
    pub fn resta(i: usize, sobra: f32, ms: f32) -> f32 {
        let foi = ((ms - PEGA - DEPOIS * i as f32) / TOMA).clamp(0., 1.);
        mistura(1., sobra, foi)
    }

    /// O desenho deste instante, com as cores na ordem do GPUI.
    pub fn quadro(&mut self, ms: f32) -> RgbaImage {
        self.fogo.ate(ms);
        let tamanho = (
            (LARGURA * self.escala).round() as u32,
            (Self::altura(self.sobras.len()) * self.escala).round() as u32,
        );
        let mut sai = em_faixas(tamanho, |y, linha| self.linha(y, ms, linha));
        self.fogo.pintar_fagulhas(ms, &mut sai, self.escala);
        sai
    }

    fn linha(&self, y: i32, ms: f32, linha: &mut [u8]) {
        let (fundo, saga) = (de_0_a_1(tema::CAIXA), de_0_a_1(SAGA));
        let (cinza, force) = (de_0_a_1(CINZA), de_0_a_1(tema::ACENTO));
        let py = (y as f32 + 0.5) / self.escala;
        let qual = (0..self.sobras.len())
            .find(|i| (Self::alto(*i) - 1. ..Self::alto(*i) + BARRA + 1.).contains(&py));
        for (x, ponto) in linha.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let px = (x as f32 + 0.5) / self.escala;
            let mut cor = fundo;
            if let Some(i) = qual {
                let sobra = self.sobras[i];
                let onde = (px - LADO, py - Self::alto(i));
                let quando = queima(i, sobra, onde.0 / COMPRIDA);
                // A beirada do azul acompanha a da lenha, que é torta.
                let torto = nuvem((px / CASA).floor() * 3., (py / CASA).floor() * 9.) - 0.5;
                let ha = ms - quando - 60. * torto;
                let mut c = saga;
                if ha < 0. {
                    let torra = vai(ha, -110., 0.);
                    for (c, carvao) in c.iter_mut().zip([0.06, 0.04, 0.04]) {
                        *c = mistura(*c, carvao, torra);
                    }
                } else {
                    c = cinza;
                    acende(&mut c, [1., 0.36, 0.08], (-ha / 240.).exp() * 0.9);
                }
                let dentro = self.cobre(onde, COMPRIDA);
                // O fogo chega na ponta da vermelha e a deixa em brasa por um instante.
                let mut v = force;
                let chegou = ms - queima(i, sobra, sobra);
                let ponta = (-(sobra * COMPRIDA - onde.0).max(0.) / 26.).exp();
                if chegou > -90. {
                    let quente = (-chegou.max(0.) / 420.).exp() * ponta;
                    acende(&mut v, [1., 0.7, 0.3], quente * vai(chegou, -90., 0.));
                }
                let da_vermelha = self.cobre(onde, COMPRIDA * sobra);
                for (k, b) in cor.iter_mut().enumerate() {
                    *b = mistura(*b, c[k], dentro);
                    *b = mistura(*b, v[k], da_vermelha);
                }
            }
            let luz = self.fogo.luz(px, py);
            self.fogo.por_cima(&mut cor, (px, py), luz, ms);
            *ponto = em_bytes(cor);
        }
    }

    /// Quanto deste ponto cai dentro de uma barra deste comprimento, com os cantos redondos.
    fn cobre(&self, (x, y): (f32, f32), comprida: f32) -> f32 {
        const RAIO: f32 = 4.;
        let fora = |v: f32, lado: f32| (v - lado / 2.).abs() - lado / 2. + RAIO;
        let (dx, dy) = (fora(x, comprida), fora(y, BARRA));
        let longe = (dx.max(0.).powi(2) + dy.max(0.).powi(2)).sqrt() + dx.max(dy).min(0.) - RAIO;
        (0.5 - longe * self.escala).clamp(0., 1.)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn queima_ate_sobrar_so_a_vermelha() {
        let mut barras = Barras::novas(vec![0.25, 0.5], 1.);
        let cor = |q: &RgbaImage, i: usize, x: f32| {
            let y = Barras::alto(i) + BARRA / 2.;
            let p = q.get_pixel((LADO + COMPRIDA * x) as u32, y as u32).0;
            (i32::from(p[2]), i32::from(p[0]))
        };
        let antes = barras.quadro(0.);
        let depois = barras.quadro(Barras::fim(2));
        for (i, sobra) in [0.25, 0.5].into_iter().enumerate() {
            for x in [sobra + 0.05, 0.97] {
                let (r, b) = cor(&antes, i, x);
                assert!(b > 200 && b > r * 2, "azul em {x}: {r} {b}");
                let (r, b) = cor(&depois, i, x);
                assert!(b < 100 && r < 80, "cinza em {x}: {r} {b}");
            }
            for q in [&antes, &depois] {
                let (r, b) = cor(q, i, sobra - 0.05);
                assert!(r > 200 && r > b * 2, "vermelha: {r} {b}");
            }
            assert!((Barras::resta(i, sobra, 0.) - 1.).abs() < 0.001);
            assert!((Barras::resta(i, sobra, Barras::fim(2)) - sobra).abs() < 0.001);
        }
    }

    /// O desenho encosta na caixa: uma borda acesa mostraria onde ele acaba.
    #[test]
    fn a_borda_e_sempre_do_fundo() {
        let mut barras = Barras::novas(vec![0.2, 0.1, 0.5, 0.2], 1.);
        let fundo = em_bytes(de_0_a_1(tema::CAIXA));
        for ms in [600., 1200., 2000., 2600.] {
            let q = barras.quadro(ms);
            let (l, a) = q.dimensions();
            let borda = (0..l).flat_map(|x| [(x, 0), (x, a - 1)]);
            for (x, y) in borda.chain((0..a).flat_map(|y| [(0, y), (l - 1, y)])) {
                assert_eq!(q.get_pixel(x, y).0, fundo, "{ms} em {x},{y}");
            }
        }
    }
}
