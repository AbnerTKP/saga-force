//! A chama da abertura: uma fagulha acende a ponta da logo azul, o fogo sobe por ela, e a vermelha aparece em
//! brasa por trás. Depois o FORCE acende, letra por letra.
//!
//! É uma simulação (`fogo.rs`), e não um filme.

use crate::{
    fogo::{
        CASA, Fogo, Lenha, acende, brasa, de_0_a_1, em_bytes, em_faixas, mistura, nuvem, ponto, vai,
    },
    imagens::LOGO as VERMELHA,
};
use image::{GrayImage, RgbaImage, imageops};
use nucleo::tema;
use std::sync::LazyLock;

/// O tamanho do desenho, em pontos.
pub const LARGURA: f32 = 600.;
pub const ALTURA: f32 = 540.;
/// O meio da logo com o nome fica este tanto abaixo do meio do desenho, porque a chama precisa do alto.
pub const ABAIXO: f32 = 46.;
/// Quando a chama já acabou e sobra só a logo, em milissegundos.
pub const FIM: f32 = 3800.;

/// A logo e o nome, dentro do desenho.
const LOGO: f32 = 172.;
const LOGO_Y: f32 = 192.;
const NOME_Y: f32 = 400.;
/// O nome foi desenhado quatro vezes maior, em letra de 42 pontos.
const NOME_VEZES: f32 = 4.;
const SAGA: f32 = 470.74 / NOME_VEZES;
const ATE_O_FORCE: f32 = 510.05 / NOME_VEZES;
const NOME: f32 = 1067.64 / NOME_VEZES;

/// Quando o fogo pega na logo, e quanto leva para tomar a logo inteira.
const PEGA: f32 = 850.;
const TOMA: f32 = 1500.;
/// O mesmo para o FORCE.
const PEGA_NOME: f32 = 2250.;
const TOMA_NOME: f32 = 700.;

static FUNDO: LazyLock<[f32; 3]> = LazyLock::new(|| de_0_a_1(tema::FUNDO));
static CLARO: LazyLock<[f32; 3]> = LazyLock::new(|| de_0_a_1(tema::TEXTO_FORTE));
static ACENTO: LazyLock<[f32; 3]> = LazyLock::new(|| de_0_a_1(tema::ACENTO));

/// Em que instante o fogo chega a este ponto da logo. Começa na ponta do balão, embaixo à esquerda.
fn chega_na_logo(x: f32, y: f32) -> f32 {
    let (x, y) = (x / LOGO, y / LOGO);
    let longe = ((x - 0.11).powi(2) + (y - 0.92).powi(2)).sqrt() / 1.06;
    let torto = nuvem(x * 120. + 17., y * 120. + 5.) - 0.5;
    let fino = nuvem(x * 520. + 90., y * 520.) - 0.5;
    // Junto da ponta ele obedece: é ali que a fagulha cai.
    let solto = (longe * 5.).min(1.);
    let q = (longe + (0.34 * torto + 0.07 * fino) * solto).clamp(0., 1.2);
    PEGA + TOMA * q.powf(0.8)
}

/// O mesmo para o FORCE, da esquerda para a direita e um pouco de baixo para cima.
fn chega_no_force(x: f32, y: f32) -> f32 {
    let q = (x - ATE_O_FORCE) / (NOME - ATE_O_FORCE);
    let torto = nuvem(x * 2.2, y * 2.2 + 60.) - 0.5;
    PEGA_NOME + TOMA_NOME * (q * 0.86 + 0.14 * (1. - y / 50.) + 0.22 * torto)
}

pub struct Chama {
    escala: f32,
    azul: RgbaImage,
    vermelha: RgbaImage,
    nome: GrayImage,
    /// De cada ponto da tela, quando o fogo chega.
    quando_logo: Vec<f32>,
    quando_nome: Vec<f32>,
    fogo: Fogo,
}

impl Chama {
    pub fn nova(escala: f32) -> Self {
        let abrir = |png: &[u8], l: f32| {
            let lado = (l * escala).round() as u32;
            let img = image::load_from_memory(png)
                .expect("a logo abre")
                .to_rgba8();
            imageops::resize(&img, lado, lado, imageops::FilterType::CatmullRom)
        };
        let azul = abrir(include_bytes!("../recursos/logo-azul-256.png"), LOGO);
        let vermelha = abrir(VERMELHA, LOGO);
        // Figtree ExtraBold, branca no preto: aqui o nome precisa ser um desenho, para pegar fogo.
        let grande = image::load_from_memory(include_bytes!("../recursos/nome.png"))
            .expect("o nome abre")
            .to_luma8();
        let nome = imageops::resize(
            &grande,
            (grande.width() as f32 / NOME_VEZES * escala).round() as u32,
            (grande.height() as f32 / NOME_VEZES * escala).round() as u32,
            imageops::FilterType::CatmullRom,
        );
        let quando = |(l, a): (u32, u32), f: fn(f32, f32) -> f32| {
            (0..a)
                .flat_map(|y| (0..l).map(move |x| f(x as f32 / escala, y as f32 / escala)))
                .collect::<Vec<f32>>()
        };
        let quando_logo = quando(azul.dimensions(), chega_na_logo);
        let quando_nome = quando(nome.dimensions(), chega_no_force);

        let mut lenha = Vec::new();
        let (ox, oy) = ((LARGURA - LOGO) / 2., LOGO_Y);
        let nx = (LARGURA - NOME) / 2.;
        for gy in 0..(ALTURA / CASA) as usize {
            for gx in 0..(LARGURA / CASA) as usize {
                let casa = (gx, gy);
                let (px, py) = (gx as f32 * CASA, gy as f32 * CASA);
                let (x, y) = (((px - ox) * escala) as i32, ((py - oy) * escala) as i32);
                if x >= 0 && y >= 0 && (x as u32) < azul.width() && (y as u32) < azul.height() {
                    let i = y as usize * azul.width() as usize + x as usize;
                    if azul.get_pixel(x as u32, y as u32).0[3] > 100 {
                        lenha.push(Lenha {
                            casa,
                            quando: quando_logo[i],
                            forca: 1.,
                        });
                    }
                }
                let (x, y) = (((px - nx) * escala) as i32, ((py - NOME_Y) * escala) as i32);
                if px - nx > SAGA + 4.
                    && y >= 0
                    && (x as u32) < nome.width()
                    && (y as u32) < nome.height()
                {
                    let i = y as usize * nome.width() as usize + x as usize;
                    if nome.get_pixel(x as u32, y as u32).0[0] > 90 {
                        lenha.push(Lenha {
                            casa,
                            quando: quando_nome[i],
                            forca: 0.62,
                        });
                    }
                }
            }
        }
        Self {
            escala,
            azul,
            vermelha,
            nome,
            quando_logo,
            quando_nome,
            fogo: Fogo::novo((LARGURA, ALTURA), 70., 1., lenha),
        }
    }

    /// O desenho deste instante, com as cores na ordem do GPUI: azul, verde, vermelho.
    pub fn quadro(&mut self, ms: f32) -> RgbaImage {
        self.fogo.ate(ms);
        let tamanho = (
            (LARGURA * self.escala).round() as u32,
            (ALTURA * self.escala).round() as u32,
        );
        let mut sai = em_faixas(tamanho, |y, linha| self.linha(y, ms, linha));
        self.fogo.pintar_fagulhas(ms, &mut sai, self.escala);
        self.a_primeira_fagulha(ms, &mut sai);
        sai
    }

    fn linha(&self, y: i32, ms: f32, linha: &mut [u8]) {
        let e = self.escala;
        let entra = vai(ms, 60., 520.);
        let py = y as f32 / e;
        let (ox, oy) = (
            ((LARGURA - LOGO) / 2. * e).round() as i32,
            (LOGO_Y * e).round() as i32,
        );
        // O SAGA começa no meio, e vai para o lado abrir lugar para o FORCE.
        let abre = vai(ms, 1750., 2250.);
        let centro = mistura(SAGA, NOME, abre);
        let nx = ((LARGURA - centro) / 2. * e).round() as i32;
        let ny = (NOME_Y * e).round() as i32;
        let t = ms / 1000.;
        for (x, ponto) in linha.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let x = x as i32;
            let px = x as f32 / e;
            let mut cor = *FUNDO;
            let luz = self.fogo.luz(px, py);

            let (lx, ly) = (x - ox, y - oy);
            let na_logo = lx >= 0
                && ly >= 0
                && (lx as u32) < self.azul.width()
                && (ly as u32) < self.azul.height();
            if na_logo {
                self.logo(lx as u32, ly as u32, ms, entra, luz, &mut cor);
            }
            let (tx, ty) = (x - nx, y - ny);
            if tx >= 0
                && ty >= 0
                && (tx as u32) < self.nome.width()
                && (ty as u32) < self.nome.height()
            {
                self.letra(tx as u32, ty as u32, ms, entra, luz, &mut cor);
            }
            // No fim fica um calor atrás da logo, que respira.
            let fica = vai(ms, 2100., 3100.) * (0.13 + 0.025 * (t * 3.4).sin());
            let longe =
                ((px - LARGURA / 2.).powi(2) + (py - LOGO_Y - LOGO * 0.5).powi(2)) / 150f32.powi(2);
            if !na_logo || self.azul.get_pixel(lx as u32, ly as u32).0[3] < 250 {
                let perto = self.fogo.longe_da_borda(px, py);
                let forca = fica * (-longe * 1.6).exp() * perto;
                acende(&mut cor, [1., 0.2, 0.1], forca);
            }
            self.fogo.por_cima(&mut cor, (px, py), luz, ms);
            *ponto = em_bytes(cor);
        }
    }

    fn logo(&self, x: u32, y: u32, ms: f32, entra: f32, luz: f32, cor: &mut [f32; 3]) {
        let i = (y * self.azul.width() + x) as usize;
        let ha = ms - self.quando_logo[i];
        let de = if ha < 0. { &self.azul } else { &self.vermelha };
        let p = de.get_pixel(x, y).0;
        let alfa = f32::from(p[3]) / 255. * entra;
        if alfa <= 0. {
            return;
        }
        let mut c = [0, 1, 2].map(|k| f32::from(p[k]) / 255.);
        let (px, py) = (x as f32 / self.escala, y as f32 / self.escala);
        if ha < 0. {
            // Antes do fogo chegar, o azul torra, e por baixo do carvão correm veios de brasa.
            let torra = vai(ha, -330., -40.) * vai(ms, PEGA, PEGA + 260.);
            for (c, carvao) in c.iter_mut().zip([0.055, 0.035, 0.03]) {
                *c = mistura(*c, carvao, torra);
            }
            let veio = 1. - ((nuvem(px * 3.1 + 31., py * 3.1 + 8.) - 0.5).abs() * 15.).min(1.);
            acende(&mut c, [1., 0.34, 0.06], veio * torra * torra * 0.9);
            acende(&mut c, [1., 0.45, 0.2], luz * 0.5 * (1. - torra));
        } else {
            // A vermelha nasce incandescente e esfria até a cor dela.
            let quente = (-ha / 260.).exp();
            let pulsa = 0.8 + 0.4 * nuvem(px * 2.2, py * 2.2 - ms * 0.05);
            acende(&mut c, [1., 0.52, 0.16], quente * 0.95 * pulsa);
            acende(&mut c, [1., 0.9, 0.6], (-ha / 70.).exp() * 0.9);
        }
        let beira = (-(ha / 38.).powi(2)).exp();
        acende(&mut c, [1., 0.82, 0.42], beira);
        for (b, c) in cor.iter_mut().zip(c) {
            *b = mistura(*b, c, alfa);
        }
    }

    fn letra(&self, x: u32, y: u32, ms: f32, entra: f32, luz: f32, cor: &mut [f32; 3]) {
        let alfa = f32::from(self.nome.get_pixel(x, y).0[0]) / 255.;
        if alfa <= 0. {
            return;
        }
        let px = x as f32 / self.escala;
        if px < SAGA + 3. {
            let mut c = *CLARO;
            for (c, quente) in c.iter_mut().zip([1., 0.86, 0.74]) {
                *c *= mistura(1., quente, (luz * 3.).min(1.));
            }
            for (b, c) in cor.iter_mut().zip(c) {
                *b = mistura(*b, c, alfa * entra);
            }
            return;
        }
        let ha = ms - self.quando_nome[(y * self.nome.width() + x) as usize];
        let nasce = vai(ha, -30., 25.);
        if nasce <= 0. {
            return;
        }
        let mut c = *ACENTO;
        acende(&mut c, [1., 0.62, 0.2], (-ha.max(0.) / 330.).exp());
        acende(&mut c, [1., 0.93, 0.7], (-ha.max(0.) / 110.).exp());
        for (b, c) in cor.iter_mut().zip(c) {
            *b = mistura(*b, c, alfa * nasce);
        }
    }

    /// A fagulha que começa tudo: vem de longe e cai na ponta do balão.
    fn a_primeira_fagulha(&self, ms: f32, sai: &mut RgbaImage) {
        let vem = ((ms - 330.) / (PEGA - 330.)).clamp(0., 1.2);
        if vem > 0. && vem < 1.1 {
            let ponta = ((LARGURA - LOGO) / 2. + LOGO * 0.11, LOGO_Y + LOGO * 0.92);
            let em = |t: f32| {
                let t = t.clamp(0., 1.);
                let (a, b) = (
                    (ponta.0 - 190., ponta.1 - 60.),
                    (ponta.0 - 90., ponta.1 - 165.),
                );
                let k = 1. - t;
                (
                    k * k * a.0 + 2. * k * t * b.0 + t * t * ponta.0,
                    k * k * a.1 + 2. * k * t * b.1 + t * t * ponta.1,
                )
            };
            let vida = vai(vem, 0., 0.25) * (1. - vai(vem, 1., 1.1));
            for k in 0..22 {
                let atras = k as f32 / 22.;
                let calor = 1.2 - 0.75 * atras;
                let forca = vida * (1. - atras).powi(2);
                let onde = em(vem.powf(1.25) - atras * 0.16);
                ponto(
                    sai,
                    self.escala,
                    onde,
                    2.3 - 1.5 * atras,
                    brasa(calor),
                    forca,
                );
            }
            ponto(
                sai,
                self.escala,
                em(vem.powf(1.25)),
                11.,
                [1., 0.4, 0.12],
                0.4 * vida,
            );
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    /// A cor média de um pedaço do desenho, em pontos: vermelho, verde e azul.
    fn media(q: &RgbaImage, (x, y): (f32, f32), (l, a): (f32, f32)) -> [f32; 3] {
        let mut soma = [0.; 3];
        for j in 0..a as u32 {
            for i in 0..l as u32 {
                let p = q.get_pixel(x as u32 + i, y as u32 + j).0;
                for (s, c) in soma.iter_mut().zip([p[2], p[1], p[0]]) {
                    *s += f32::from(c) / (l * a);
                }
            }
        }
        soma
    }

    #[test]
    fn a_azul_queima_a_vermelha_fica_e_o_force_acende() {
        let mut chama = Chama::nova(1.);
        let logo = ((LARGURA - LOGO) / 2., LOGO_Y);
        // O fim da palavra, porque no começo o SAGA está no meio, onde depois fica o FO.
        let force = ((LARGURA + NOME) / 2. - 60., NOME_Y);
        let no_force = (60., 48.);

        let antes = chama.quadro(700.);
        let [r, _, b] = media(&antes, logo, (LOGO, LOGO));
        assert!(b > r * 1.5, "azul: {r} {b}");
        let queimando = chama.quadro(2000.);
        let acima = ((LARGURA - LOGO) / 2., LOGO_Y - 70.);
        let [fogo, ..] = media(&queimando, acima, (LOGO, 60.));
        assert!(fogo > 60., "a chama sobe além da logo: {fogo}");
        let [vazio, ..] = media(&antes, force, no_force);
        let depois = chama.quadro(FIM);
        let [r, _, b] = media(&depois, logo, (LOGO, LOGO));
        assert!(r > b * 1.5, "vermelha: {r} {b}");
        let [cheio, ..] = media(&depois, force, no_force);
        assert!(cheio > vazio + 60., "o FORCE: {vazio} {cheio}");
    }

    /// O desenho fica solto na tela: se acendesse a borda, apareceria um quadrado.
    #[test]
    fn a_borda_e_sempre_do_fundo() {
        let mut chama = Chama::nova(1.);
        let fundo = FUNDO.map(|c| (c * 255. + 0.5) as u8);
        for ms in [900., 1800., 2400., 3000.] {
            let q = chama.quadro(ms);
            let (l, a) = q.dimensions();
            let borda = (0..l).flat_map(|x| [(x, 0), (x, a - 1)]);
            for (x, y) in borda.chain((0..a).flat_map(|y| [(0, y), (l - 1, y)])) {
                let p = q.get_pixel(x, y).0;
                assert_eq!([p[2], p[1], p[0]], fundo, "{ms} em {x},{y}");
            }
        }
    }
}
