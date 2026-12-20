//! A chama da abertura: uma fagulha acende a ponta da logo azul, o fogo sobe por ela, e a vermelha aparece em
//! brasa por trás. Depois o FORCE acende, letra por letra.
//!
//! É uma simulação, e não um filme: o calor sobe por uma grade, com vento e turbulência, e esfria. O mesmo
//! instante dá sempre o mesmo desenho, porque a sorte aqui é contada.

use crate::imagens::LOGO as VERMELHA;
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

/// Cada casa da grade do calor tem dois pontos.
const CASA: f32 = 2.;
const GL: usize = (LARGURA / CASA) as usize;
const GA: usize = (ALTURA / CASA) as usize;
/// Passos da simulação por segundo.
const PASSOS: f32 = 60.;
/// A grade do clarão, que é o calor bem borrado.
const CLARAO: usize = 5;
const CL: usize = GL / CLARAO + 1;
const CA: usize = GA / CLARAO + 1;

/// Com o fogo mais longo que isto para trás, o que queimava já se apagou: não é preciso refazer tudo.
const MEMORIA: u32 = 90;

static FUNDO: LazyLock<[f32; 3]> = LazyLock::new(|| de_0_a_1(tema::FUNDO));
static CLARO: LazyLock<[f32; 3]> = LazyLock::new(|| de_0_a_1(tema::TEXTO_FORTE));
static ACENTO: LazyLock<[f32; 3]> = LazyLock::new(|| de_0_a_1(tema::ACENTO));

fn de_0_a_1(cor: u32) -> [f32; 3] {
    [16, 8, 0].map(|b| (cor >> b & 255) as f32 / 255.)
}

/// Uma nuvem que se repete a cada 256 casas, de 0 a 1.
static NUVEM: LazyLock<Vec<f32>> = LazyLock::new(|| {
    let mut sorte = Sorte(0x9e37_79b9);
    let mut soma = vec![0f32; 256 * 256];
    let mut peso = 1.;
    for lado in [8usize, 16, 32, 64] {
        let pontos: Vec<f32> = (0..lado * lado).map(|_| sorte.um()).collect();
        for y in 0..256 {
            for x in 0..256 {
                let (fx, fy) = (x as f32 * lado as f32 / 256., y as f32 * lado as f32 / 256.);
                let (i, j) = (fx as usize, fy as usize);
                let (u, v) = (macio(fx.fract()), macio(fy.fract()));
                let p = |a: usize, b: usize| pontos[(b % lado) * lado + a % lado];
                let cima = mistura(p(i, j), p(i + 1, j), u);
                let baixo = mistura(p(i, j + 1), p(i + 1, j + 1), u);
                soma[y * 256 + x] += peso * (mistura(cima, baixo, v) - 0.5);
            }
        }
        peso *= 0.55;
    }
    soma.iter()
        .map(|s| (s * 1.05 + 0.5).clamp(0., 1.))
        .collect()
});

struct Sorte(u32);

impl Sorte {
    /// De 0 a 1.
    fn um(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / 16_777_216.
    }
}

fn macio(t: f32) -> f32 {
    t * t * (3. - 2. * t)
}

fn mistura(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// De 0 a 1 entre dois instantes, devagar nas duas pontas.
fn vai(ms: f32, de: f32, ate: f32) -> f32 {
    macio(((ms - de) / (ate - de)).clamp(0., 1.))
}

fn nuvem(x: f32, y: f32) -> f32 {
    let (x, y) = (x.rem_euclid(256.), y.rem_euclid(256.));
    let (i, j) = (x as usize & 255, y as usize & 255);
    let (u, v) = (x - x.floor(), y - y.floor());
    let n = &*NUVEM;
    let (k, b) = ((i + 1) & 255, (j + 1) & 255);
    let cima = mistura(n[j * 256 + i], n[j * 256 + k], u);
    let baixo = mistura(n[b * 256 + i], n[b * 256 + k], u);
    mistura(cima, baixo, v)
}

/// A cor de cada calor: do vermelho escuro ao quase branco.
static BRASA: LazyLock<Vec<[f32; 3]>> = LazyLock::new(|| {
    (0..=512)
        .map(|i| {
            let h = i as f32 / 512. * 1.3;
            let h = (h - 0.06).max(0.);
            [
                1. - (-5.2 * h.powf(1.25)).exp(),
                1. - (-2.1 * h.powf(2.1)).exp(),
                1. - (-0.95 * h.powf(4.2)).exp(),
            ]
        })
        .collect()
});

fn brasa(calor: f32) -> [f32; 3] {
    BRASA[((calor / 1.3 * 512.) as usize).min(512)]
}

/// Soma de luz que nunca estoura.
fn acende(base: &mut [f32; 3], luz: [f32; 3], quanto: f32) {
    for (b, l) in base.iter_mut().zip(luz) {
        *b = 1. - (1. - *b) * (1. - (l * quanto).clamp(0., 1.));
    }
}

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

/// Perto das bordas a luz some, para o desenho não acabar num corte.
fn longe_da_borda(x: f32, y: f32) -> f32 {
    let d = x.min(LARGURA - x).min(y).min(ALTURA - y);
    macio((d / 70.).clamp(0., 1.))
}

struct Fagulha {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    vida: f32,
    dura: f32,
    tamanho: f32,
}

pub struct Chama {
    escala: f32,
    azul: RgbaImage,
    vermelha: RgbaImage,
    nome: GrayImage,
    /// De cada ponto da tela, quando o fogo chega.
    quando_logo: Vec<f32>,
    quando_nome: Vec<f32>,
    /// O que pega fogo em cada casa da grade: onde fica, quando, e com que força.
    lenha: Vec<(usize, f32, f32)>,
    calor: Vec<f32>,
    outro: Vec<f32>,
    clarao: Vec<f32>,
    fagulhas: Vec<Fagulha>,
    sorte: Sorte,
    passo: u32,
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
        for gy in 0..GA {
            for gx in 0..GL {
                let (px, py) = (gx as f32 * CASA, gy as f32 * CASA);
                let (x, y) = (((px - ox) * escala) as i32, ((py - oy) * escala) as i32);
                if x >= 0 && y >= 0 && (x as u32) < azul.width() && (y as u32) < azul.height() {
                    let i = y as usize * azul.width() as usize + x as usize;
                    if azul.get_pixel(x as u32, y as u32).0[3] > 100 {
                        lenha.push((gy * GL + gx, quando_logo[i], 1.));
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
                        lenha.push((gy * GL + gx, quando_nome[i], 0.62));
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
            lenha,
            calor: vec![0.; GL * GA],
            outro: vec![0.; GL * GA],
            clarao: vec![0.; CL * CA],
            fagulhas: Vec::new(),
            sorte: Sorte(0x51a6_a0f1),
            passo: 0,
        }
    }

    /// O desenho deste instante, com as cores na ordem do GPUI: azul, verde, vermelho.
    pub fn quadro(&mut self, ms: f32) -> RgbaImage {
        let ate = (ms * PASSOS / 1000.) as u32;
        self.passo = self.passo.max(ate.saturating_sub(MEMORIA));
        while self.passo < ate {
            self.passo += 1;
            self.andar();
        }
        self.clarear();
        self.pintar(ms)
    }

    fn andar(&mut self) {
        let ms = self.passo as f32 * 1000. / PASSOS;
        let n = self.passo as f32;
        // O calor sobe e se torce. Cada casa busca o dela de onde ele estava.
        for y in 0..GA {
            let alto = y as f32;
            for x in 0..GL {
                let i = y * GL + x;
                // Longe do fogo não há o que mover.
                let perto = y + 4 < GA
                    && x > 4
                    && x + 4 < GL
                    && (self.calor[i] > 0.
                        || self.calor[i + 3 * GL] > 0.
                        || self.calor[i + 2 * GL - 3] > 0.
                        || self.calor[i + 2 * GL + 3] > 0.);
                if !perto {
                    self.outro[i] = 0.;
                    continue;
                }
                let fx = x as f32;
                let vento = (nuvem(fx * 1.1 + 40., alto * 0.7 + n * 1.6) - 0.5) * 2.6
                    + (nuvem(fx * 3.1, alto * 2.2 + n * 4.2) - 0.5) * 2.0;
                let sobe = 1.7 + 1.9 * nuvem(fx * 2.3 + 130., alto * 0.6 + n * 1.4);
                // De um lado para o outro muda depressa, e é isso que separa a chama em línguas.
                let esfria = 0.011 + 0.09 * nuvem(fx * 3.4 + 77., alto * 0.9 + n * 2.4).powi(2);
                let (ax, ay) = (fx - vento, alto + sobe);
                let (i0, j0) = (ax.floor(), ay.floor());
                let (u, v) = (ax - i0, ay - j0);
                let j = (j0.max(0.) as usize).min(GA - 2) * GL + (i0.max(0.) as usize).min(GL - 2);
                let c = &self.calor;
                let h = mistura(
                    mistura(c[j], c[j + 1], u),
                    mistura(c[j + GL], c[j + GL + 1], u),
                    v,
                );
                self.outro[i] = (h - esfria).max(0.);
            }
        }
        std::mem::swap(&mut self.calor, &mut self.outro);

        let mut acesas = Vec::new();
        for (onde, quando, forca) in &self.lenha {
            let ha = ms - quando;
            if !(0. ..620.).contains(&ha) {
                continue;
            }
            let (x, y) = ((onde % GL) as f32, (onde / GL) as f32);
            // Na frente do fogo tudo queima; atrás dela, sobram labaredas aqui e ali.
            let labareda = nuvem(x * 2.4 + n * 0.7, y * 2.4 + n * 2.1);
            let h = if ha < 90. {
                0.85 + 0.35 * labareda
            } else {
                let resto = 1. - (ha - 90.) / 530.;
                ((labareda - 0.5 + 0.22 * resto) * 4.).clamp(0., 1.) * (0.35 + 0.65 * resto)
            };
            let h = h * forca;
            if h > self.calor[*onde] {
                self.calor[*onde] = h;
            }
            if ha < 130. {
                acesas.push(*onde);
            }
        }
        // Umas fagulhas a cada passo, saindo de onde está pegando fogo.
        if !acesas.is_empty() {
            let quantas = (acesas.len() as f32 / 130.).min(2.4) + 0.25;
            let quantas = quantas as u32 + u32::from(self.sorte.um() < quantas.fract());
            for _ in 0..quantas {
                let onde = acesas[(self.sorte.um() * acesas.len() as f32) as usize % acesas.len()];
                let s = &mut self.sorte;
                let dura = 0.5 + 1.1 * s.um();
                self.fagulhas.push(Fagulha {
                    x: (onde % GL) as f32 * CASA,
                    y: (onde / GL) as f32 * CASA,
                    vx: (s.um() - 0.5) * 90.,
                    vy: -60. - 150. * s.um(),
                    vida: dura,
                    dura,
                    tamanho: 0.7 + 1.1 * s.um() * s.um(),
                });
            }
        }
        let dt = 1. / PASSOS;
        for f in &mut self.fagulhas {
            let vento = nuvem(f.x * 0.7 + 20., f.y * 0.7 + n * 1.1) - 0.5;
            f.vx += (vento * 620. - f.vx * 1.4) * dt;
            f.vy += (-120. - f.vy) * 1.1 * dt;
            f.x += f.vx * dt;
            f.y += f.vy * dt;
            f.vida -= dt;
        }
        self.fagulhas.retain(|f| f.vida > 0.);
    }

    /// O calor, borrado até virar luz no ar em volta.
    fn clarear(&mut self) {
        let mut grade = vec![0f32; CL * CA];
        for (i, h) in self.calor.iter().enumerate().filter(|(_, h)| **h > 0.) {
            grade[i / GL / CLARAO * CL + i % GL / CLARAO] += h;
        }
        for _ in 0..3 {
            grade = borrar(&grade, 1, CL, CA);
            grade = borrar(&grade, CL, CL, CA);
        }
        let casas = (CLARAO * CLARAO) as f32;
        for (c, g) in self.clarao.iter_mut().zip(grade) {
            *c = g / casas;
        }
    }

    fn pintar(&self, ms: f32) -> RgbaImage {
        let (l, a) = (
            (LARGURA * self.escala).round() as u32,
            (ALTURA * self.escala).round() as u32,
        );
        let mut sai = RgbaImage::new(l, a);
        let faixas = std::thread::available_parallelism().map_or(1, |n| n.get().min(4));
        let linhas = (a as usize).div_ceil(faixas);
        let deste = l as usize * 4;
        std::thread::scope(|s| {
            for (i, pedaco) in sai
                .as_flat_samples_mut()
                .samples
                .chunks_mut(linhas * deste)
                .enumerate()
            {
                s.spawn(move || {
                    for (j, linha) in pedaco.chunks_exact_mut(deste).enumerate() {
                        self.linha((i * linhas + j) as i32, ms, linha);
                    }
                });
            }
        });
        self.pintar_fagulhas(ms, &mut sai);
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
        let gy = (py / CASA).min(GA as f32 - 1.001);
        let cy = (gy / CLARAO as f32 - 0.5).clamp(0., CA as f32 - 1.001);
        let t = ms / 1000.;
        for (x, ponto) in linha.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let x = x as i32;
            let px = x as f32 / e;
            let mut cor = *FUNDO;
            let gx = (px / CASA).min(GL as f32 - 1.001);
            let perto = longe_da_borda(px, py);
            let luz = bilinear(
                &self.clarao,
                CL,
                (gx / CLARAO as f32 - 0.5).clamp(0., CL as f32 - 1.001),
                cy,
            );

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
                acende(
                    &mut cor,
                    [1., 0.2, 0.1],
                    fica * (-longe * 1.6).exp() * perto,
                );
            }
            if luz > 0.002 {
                acende(&mut cor, [1., 0.30, 0.09], luz * 0.85 * perto);
                let h = bilinear(&self.calor, GL, gx, gy);
                if h > 0.02 {
                    // O detalhe fino que a grade não tem: fiapos subindo mais depressa que a chama.
                    let fiapo = nuvem(px * 1.9 + 13., py * 1.1 + t * 210.);
                    let h = h * (0.62 + 0.76 * fiapo);
                    acende(&mut cor, brasa(h), perto);
                }
            }
            let em_8 = |c: f32| (c * 255. + 0.5) as u8;
            *ponto = [em_8(cor[2]), em_8(cor[1]), em_8(cor[0]), 255];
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

    fn pintar_fagulhas(&self, ms: f32, sai: &mut RgbaImage) {
        for f in &self.fagulhas {
            let idade = f.vida / f.dura;
            let pisca = 0.75 + 0.25 * (ms * 0.05 + f.x).sin();
            let forca = (idade * 1.8).min(1.) * pisca * longe_da_borda(f.x, f.y);
            let cor = [1., 0.22 + 0.42 * idade, 0.05 + 0.2 * idade * idade];
            for k in 0..4 {
                let atras = k as f32 * 0.007;
                let onde = (f.x - f.vx * atras, f.y - f.vy * atras);
                self.ponto(sai, onde, f.tamanho, cor, forca * (1. - k as f32 * 0.25));
            }
        }
        // A fagulha que começa tudo: vem de longe e cai na ponta do balão.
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
                self.ponto(sai, onde, 2.3 - 1.5 * atras, brasa(calor), forca);
            }
            self.ponto(sai, em(vem.powf(1.25)), 11., [1., 0.4, 0.12], 0.4 * vida);
        }
    }

    fn ponto(&self, sai: &mut RgbaImage, (x, y): (f32, f32), raio: f32, cor: [f32; 3], forca: f32) {
        let (cx, cy, r) = (x * self.escala, y * self.escala, raio * self.escala);
        let longe = (r * 2.2).ceil() as i32;
        for j in -longe..=longe {
            for i in -longe..=longe {
                let (px, py) = (cx as i32 + i, cy as i32 + j);
                if px < 0 || py < 0 || px as u32 >= sai.width() || py as u32 >= sai.height() {
                    continue;
                }
                let d = ((px as f32 - cx).powi(2) + (py as f32 - cy).powi(2)) / (r * r);
                let f = (-d * 1.4).exp() * forca;
                if f < 0.01 {
                    continue;
                }
                let p = &mut sai.get_pixel_mut(px as u32, py as u32).0;
                let mut c = [p[2], p[1], p[0]].map(|v| f32::from(v) / 255.);
                acende(&mut c, cor, f);
                *p = [c[2], c[1], c[0], 1.].map(|v| (v * 255. + 0.5) as u8);
            }
        }
    }
}

fn bilinear(grade: &[f32], l: usize, x: f32, y: f32) -> f32 {
    let (i, j) = (x as usize, y as usize);
    let (u, v) = (x - i as f32, y - j as f32);
    let k = j * l + i;
    mistura(
        mistura(grade[k], grade[k + 1], u),
        mistura(grade[k + l], grade[k + l + 1], u),
        v,
    )
}

/// A média de sete casas seguidas, no sentido que `passo` diz.
fn borrar(grade: &[f32], passo: usize, l: usize, a: usize) -> Vec<f32> {
    let (dentro, fora) = if passo == 1 { (l, a) } else { (a, l) };
    let pula = if passo == 1 { l } else { 1 };
    let mut sai = vec![0.; grade.len()];
    for f in 0..fora {
        for d in 0..dentro {
            let soma: f32 = (d.saturating_sub(3)..=(d + 3).min(dentro - 1))
                .map(|k| grade[f * pula + k * passo])
                .sum();
            sai[f * pula + d * passo] = soma / 7.;
        }
    }
    sai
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
