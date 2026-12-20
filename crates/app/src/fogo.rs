//! O fogo desenhado no processador: o calor sobe por uma grade, com vento e turbulência, e esfria. O GPUI não
//! deixa escrever programas para a placa de vídeo. O mesmo instante dá sempre o mesmo desenho, porque a
//! sorte aqui é contada.

use image::RgbaImage;
use std::sync::LazyLock;

/// Cada casa da grade do calor tem dois pontos.
pub const CASA: f32 = 2.;
/// Passos da simulação por segundo.
const PASSOS: f32 = 60.;
/// Quantas casas do calor cabem numa do clarão, que é o calor bem borrado.
const CLARAO: usize = 5;

/// Com o fogo mais longo que isto para trás, o que queimava já se apagou: não é preciso refazer tudo.
const MEMORIA: u32 = 90;

pub fn de_0_a_1(cor: u32) -> [f32; 3] {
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

pub fn macio(t: f32) -> f32 {
    t * t * (3. - 2. * t)
}

pub fn mistura(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// De 0 a 1 entre dois instantes, devagar nas duas pontas.
pub fn vai(ms: f32, de: f32, ate: f32) -> f32 {
    macio(((ms - de) / (ate - de)).clamp(0., 1.))
}

pub fn nuvem(x: f32, y: f32) -> f32 {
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

pub fn brasa(calor: f32) -> [f32; 3] {
    BRASA[((calor / 1.3 * 512.) as usize).min(512)]
}

/// Soma de luz que nunca estoura.
pub fn acende(base: &mut [f32; 3], luz: [f32; 3], quanto: f32) {
    for (b, l) in base.iter_mut().zip(luz) {
        *b = 1. - (1. - *b) * (1. - (l * quanto).clamp(0., 1.));
    }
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

/// Um lugar que pega fogo: a casa da grade, o instante, e com que força.
pub struct Lenha {
    pub casa: (usize, usize),
    pub quando: f32,
    pub forca: f32,
}

pub struct Fogo {
    /// O tamanho do desenho, em pontos.
    tamanho: (f32, f32),
    /// Em quantos pontos, junto da borda, a luz some, para o desenho não acabar num corte.
    borda: f32,
    /// Quanto o calor esfria subindo: com 1 a chama fica alta, como na abertura.
    frieza: f32,
    gl: usize,
    ga: usize,
    cl: usize,
    ca: usize,
    lenha: Vec<(usize, f32, f32)>,
    calor: Vec<f32>,
    outro: Vec<f32>,
    clarao: Vec<f32>,
    fagulhas: Vec<Fagulha>,
    sorte: Sorte,
    passo: u32,
}

impl Fogo {
    pub fn novo(tamanho: (f32, f32), borda: f32, frieza: f32, lenha: Vec<Lenha>) -> Self {
        let (gl, ga) = ((tamanho.0 / CASA) as usize, (tamanho.1 / CASA) as usize);
        let (cl, ca) = (gl / CLARAO + 1, ga / CLARAO + 1);
        let lenha = lenha.into_iter();
        Self {
            tamanho,
            borda,
            frieza,
            gl,
            ga,
            cl,
            ca,
            lenha: lenha
                .map(|l| (l.casa.1 * gl + l.casa.0, l.quando, l.forca))
                .collect(),
            calor: vec![0.; gl * ga],
            outro: vec![0.; gl * ga],
            clarao: vec![0.; cl * ca],
            fagulhas: Vec::new(),
            sorte: Sorte(0x51a6_a0f1),
            passo: 0,
        }
    }

    /// Queima até este instante.
    pub fn ate(&mut self, ms: f32) {
        let ate = (ms * PASSOS / 1000.) as u32;
        self.passo = self.passo.max(ate.saturating_sub(MEMORIA));
        while self.passo < ate {
            self.passo += 1;
            self.andar();
        }
        self.clarear();
    }

    fn andar(&mut self) {
        let ms = self.passo as f32 * 1000. / PASSOS;
        let n = self.passo as f32;
        let (gl, ga) = (self.gl, self.ga);
        // O calor sobe e se torce. Cada casa busca o dela de onde ele estava.
        for y in 0..ga {
            let alto = y as f32;
            for x in 0..gl {
                let i = y * gl + x;
                // Longe do fogo não há o que mover.
                let perto = y + 4 < ga
                    && x > 4
                    && x + 4 < gl
                    && (self.calor[i] > 0.
                        || self.calor[i + 3 * gl] > 0.
                        || self.calor[i + 2 * gl - 3] > 0.
                        || self.calor[i + 2 * gl + 3] > 0.);
                if !perto {
                    self.outro[i] = 0.;
                    continue;
                }
                let fx = x as f32;
                let vento = (nuvem(fx * 1.1 + 40., alto * 0.7 + n * 1.6) - 0.5) * 2.6
                    + (nuvem(fx * 3.1, alto * 2.2 + n * 4.2) - 0.5) * 2.0;
                let sobe = 1.7 + 1.9 * nuvem(fx * 2.3 + 130., alto * 0.6 + n * 1.4);
                // De um lado para o outro muda depressa, e é isso que separa a chama em línguas.
                let frio = 0.011 + 0.09 * nuvem(fx * 3.4 + 77., alto * 0.9 + n * 2.4).powi(2);
                let (ax, ay) = (fx - vento, alto + sobe);
                let (i0, j0) = (ax.floor(), ay.floor());
                let (u, v) = (ax - i0, ay - j0);
                let j = (j0.max(0.) as usize).min(ga - 2) * gl + (i0.max(0.) as usize).min(gl - 2);
                let c = &self.calor;
                let h = mistura(
                    mistura(c[j], c[j + 1], u),
                    mistura(c[j + gl], c[j + gl + 1], u),
                    v,
                );
                self.outro[i] = (h - frio * self.frieza).max(0.);
            }
        }
        std::mem::swap(&mut self.calor, &mut self.outro);

        let mut acesas = Vec::new();
        for (onde, quando, forca) in &self.lenha {
            let ha = ms - quando;
            if !(0. ..620.).contains(&ha) {
                continue;
            }
            let (x, y) = ((onde % gl) as f32, (onde / gl) as f32);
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
                    x: (onde % gl) as f32 * CASA,
                    y: (onde / gl) as f32 * CASA,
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
        let (gl, cl, ca) = (self.gl, self.cl, self.ca);
        let mut grade = vec![0f32; cl * ca];
        for (i, h) in self.calor.iter().enumerate().filter(|(_, h)| **h > 0.) {
            grade[i / gl / CLARAO * cl + i % gl / CLARAO] += h;
        }
        for _ in 0..3 {
            grade = borrar(&grade, 1, cl, ca);
            grade = borrar(&grade, cl, cl, ca);
        }
        let casas = (CLARAO * CLARAO) as f32;
        for (c, g) in self.clarao.iter_mut().zip(grade) {
            *c = g / casas;
        }
    }

    pub fn longe_da_borda(&self, x: f32, y: f32) -> f32 {
        let (l, a) = self.tamanho;
        let d = x.min(l - x).min(y).min(a - y);
        macio((d / self.borda).clamp(0., 1.))
    }

    /// A luz que o fogo joga neste ponto.
    pub fn luz(&self, x: f32, y: f32) -> f32 {
        let gx = (x / CASA).min(self.gl as f32 - 1.001);
        let gy = (y / CASA).min(self.ga as f32 - 1.001);
        bilinear(
            &self.clarao,
            self.cl,
            (gx / CLARAO as f32 - 0.5).clamp(0., self.cl as f32 - 1.001),
            (gy / CLARAO as f32 - 0.5).clamp(0., self.ca as f32 - 1.001),
        )
    }

    /// Põe a chama e o clarão dela por cima da cor que já está neste ponto.
    pub fn por_cima(&self, cor: &mut [f32; 3], (x, y): (f32, f32), luz: f32, ms: f32) {
        if luz <= 0.002 {
            return;
        }
        let perto = self.longe_da_borda(x, y);
        acende(cor, [1., 0.30, 0.09], luz * 0.85 * perto);
        let gx = (x / CASA).min(self.gl as f32 - 1.001);
        let gy = (y / CASA).min(self.ga as f32 - 1.001);
        let h = bilinear(&self.calor, self.gl, gx, gy);
        if h > 0.02 {
            // O detalhe fino que a grade não tem: fiapos subindo mais depressa que a chama.
            let fiapo = nuvem(x * 1.9 + 13., y * 1.1 + ms / 1000. * 210.);
            acende(cor, brasa(h * (0.62 + 0.76 * fiapo)), perto);
        }
    }

    pub fn pintar_fagulhas(&self, ms: f32, sai: &mut RgbaImage, escala: f32) {
        for f in &self.fagulhas {
            let idade = f.vida / f.dura;
            let pisca = 0.75 + 0.25 * (ms * 0.05 + f.x).sin();
            let forca = (idade * 1.8).min(1.) * pisca * self.longe_da_borda(f.x, f.y);
            let cor = [1., 0.22 + 0.42 * idade, 0.05 + 0.2 * idade * idade];
            for k in 0..4 {
                let atras = k as f32 * 0.007;
                let onde = (f.x - f.vx * atras, f.y - f.vy * atras);
                let forca = forca * (1. - k as f32 * 0.25);
                ponto(sai, escala, onde, f.tamanho, cor, forca);
            }
        }
    }
}

/// Uma cor de 0 a 1 nos bytes que o GPUI quer: azul, verde, vermelho.
pub fn em_bytes(cor: [f32; 3]) -> [u8; 4] {
    let em_8 = |c: f32| (c * 255. + 0.5) as u8;
    [em_8(cor[2]), em_8(cor[1]), em_8(cor[0]), 255]
}

/// Desenha linha por linha, dividindo entre os núcleos do processador.
pub fn em_faixas((l, a): (u32, u32), linha: impl Fn(i32, &mut [u8]) + Sync) -> RgbaImage {
    let mut sai = RgbaImage::new(l, a);
    let faixas = std::thread::available_parallelism().map_or(1, |n| n.get().min(4));
    let linhas = (a as usize).div_ceil(faixas);
    let deste = l as usize * 4;
    let pontos = sai.as_flat_samples_mut().samples;
    std::thread::scope(|s| {
        for (i, pedaco) in pontos.chunks_mut(linhas * deste).enumerate() {
            let linha = &linha;
            s.spawn(move || {
                for (j, uma) in pedaco.chunks_exact_mut(deste).enumerate() {
                    linha((i * linhas + j) as i32, uma);
                }
            });
        }
    });
    sai
}

/// Um ponto de luz macio.
pub fn ponto(
    sai: &mut RgbaImage,
    escala: f32,
    (x, y): (f32, f32),
    raio: f32,
    cor: [f32; 3],
    forca: f32,
) {
    let (cx, cy, r) = (x * escala, y * escala, raio * escala);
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
