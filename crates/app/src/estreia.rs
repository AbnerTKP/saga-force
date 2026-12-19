//! A primeira vez que o app abre: a logo azul da Saga vira a vermelha, e o nome ganha o FORCE. Por baixo, o
//! app já vai entrando na conta, e aparece quando ela acaba.

use crate::{
    pecas::{PRETO, explica},
    sistema,
};
use gpui::{
    App, BoxShadow, Context, Corners, EventEmitter, Image, ImageFormat, MouseButton, Render,
    RenderImage, SharedString, TextRun, Window, canvas, div, font, point, prelude::*, px, quad,
    rgb, size,
};
use nucleo::tema;
use std::{
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

/// Marca, na pasta do app, que ela já passou neste computador.
const MARCA: &str = "estreia";
/// O lado da logo, e o tamanho do nome.
const LOGO: f32 = 148.;
const NOME: f32 = 34.;
/// Quando a tela começa a sair, e quando já saiu.
const SAI: f32 = 3900.;
const FIM: f32 = 4350.;

/// Como está cada coisa num instante. Tudo de 0 a 1, menos o tamanho.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Momento {
    /// A tela inteira: 1 enquanto cobre o app.
    cobre: f32,
    /// O cartão, que some antes do fundo: os dois juntos misturariam o nome com as mensagens.
    cartao: f32,
    entrou: f32,
    tamanho: f32,
    /// Quanto do azul o vermelho já tomou.
    vermelho: f32,
    onda: f32,
    force: f32,
    frase: f32,
}

/// De 0 a 1 entre dois instantes, começando rápido e chegando devagar.
fn anda(ms: f32, de: f32, ate: f32) -> f32 {
    let t = ((ms - de) / (ate - de)).clamp(0., 1.);
    1. - (1. - t).powi(3)
}

/// De 0 a 1, devagar nas duas pontas.
fn vai(ms: f32, de: f32, ate: f32) -> f32 {
    let t = ((ms - de) / (ate - de)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

impl Momento {
    fn em(ms: f32) -> Self {
        // Chega, se encolhe para tomar impulso, cresce com o vermelho e assenta.
        let tamanho = 0.86 + 0.14 * anda(ms, 0., 450.) - 0.1 * vai(ms, 1000., 1260.)
            + 0.18 * anda(ms, 1260., 1700.)
            - 0.08 * vai(ms, 1700., 2150.);
        Self {
            cobre: 1. - vai(ms, SAI + 170., FIM),
            cartao: anda(ms, 0., 450.) * (1. - vai(ms, SAI, SAI + 220.)),
            entrou: anda(ms, 0., 450.),
            tamanho,
            vermelho: vai(ms, 1230., 1780.),
            onda: anda(ms, 1300., 2200.),
            force: anda(ms, 1700., 2250.),
            frase: vai(ms, 2300., 2700.),
        }
    }
}

/// Terminou, ou a pessoa clicou para pular.
pub struct Passou;

pub struct Estreia {
    azul: Arc<Image>,
    vermelha: Arc<Image>,
    comecou: Option<Instant>,
    /// Numa foto, o instante que se quer ver.
    parada: Option<f32>,
}

impl EventEmitter<Passou> for Estreia {}

impl Estreia {
    /// `None` se ela já passou aqui. Sem pasta não dá para saber, e aí também não passa.
    pub fn da_primeira_vez(pasta: Option<&Path>, vermelha: Arc<Image>) -> Option<Self> {
        let marca = pasta?.join(MARCA);
        if marca.exists() {
            return None;
        }
        // Marca-se no começo: se algo der errado no meio, ela não volta a cada abertura.
        std::fs::create_dir_all(pasta?).ok()?;
        std::fs::write(marca, crate::VERSAO).ok()?;
        Some(Self::nova(vermelha, None))
    }

    pub fn nova(vermelha: Arc<Image>, parada: Option<f32>) -> Self {
        let azul = include_bytes!("../recursos/logo-azul-256.png").to_vec();
        Self {
            azul: Arc::new(Image::from_bytes(ImageFormat::Png, azul)),
            vermelha,
            comecou: None,
            parada,
        }
    }

    /// Que instante desenhar agora. Antes de a janela aparecer e de as logos abrirem, é o começo.
    fn instante(&mut self, pronta: bool, window: &Window, cx: &mut Context<Self>) -> f32 {
        if let Some(parada) = self.parada {
            return parada;
        }
        if self.comecou.is_none() && pronta && !sistema::esta_encolhido(window) {
            self.comecou = Some(Instant::now());
        }
        let passou = self.comecou.map_or(Duration::ZERO, |c| c.elapsed());
        let ms = passou.as_secs_f32() * 1000.;
        if ms >= FIM {
            cx.emit(Passou);
        } else {
            window.request_animation_frame();
        }
        // Quem pediu ao sistema menos movimento vê o resultado, e não o caminho até ele.
        if cx.reduce_motion() && ms < SAI {
            return SAI;
        }
        ms
    }
}

/// O azul, e o vermelho por cima dele dentro de um círculo que cresce do meio do S.
fn logo(azul: Arc<RenderImage>, vermelha: Arc<RenderImage>, m: Momento) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |area, (), window, _| {
            let meio = area.center();
            let em_volta = |raio: f32| gpui::Bounds {
                origin: point(meio.x - px(raio), meio.y - px(raio)),
                size: size(px(raio * 2.), px(raio * 2.)),
            };
            let lado = LOGO * m.tamanho;
            let onde = em_volta(lado / 2.);
            // Onde o círculo já cobre tudo, o azul de baixo só deixaria um fio na borda.
            if m.vermelho < 1. {
                let _ = window.paint_image(onde, onde, Corners::default(), azul, 0, false);
            }
            if m.vermelho > 0. {
                let raio = lado * 0.72 * m.vermelho;
                let cantos = if m.vermelho < 1. { px(raio) } else { px(0.) };
                let circulo = if m.vermelho < 1. {
                    em_volta(raio)
                } else {
                    onde
                };
                let _ = window.paint_image(circulo, onde, Corners::all(cantos), vermelha, 0, false);
            }
            if m.onda > 0. && m.onda < 1. {
                let raio = LOGO * (0.3 + 0.85 * m.onda);
                let cor = gpui::Hsla::from(rgb(tema::ACENTO)).opacity(0.7 * (1. - m.onda));
                window.paint_quad(quad(
                    em_volta(raio),
                    px(raio),
                    gpui::transparent_black(),
                    px(1. + 5. * (1. - m.onda)),
                    cor,
                    gpui::BorderStyle::Solid,
                ));
            }
        },
    )
    .size(px(LOGO))
}

/// A largura do FORCE com o espaço antes dele: o SAGA anda para o lado o tanto que ele ocupa.
fn largura_do_force(window: &Window) -> f32 {
    let texto = SharedString::from(" FORCE");
    let mut letra = font("Figtree");
    letra.weight = PRETO;
    let corrida = TextRun {
        len: texto.len(),
        font: letra,
        color: gpui::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let linha = window
        .text_system()
        .shape_line(texto, px(NOME), &[corrida], None);
    linha.width.as_f32().ceil()
}

impl Render for Estreia {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let app: &mut App = cx;
        let azul = self.azul.clone().use_render_image(window, app);
        let vermelha = self.vermelha.clone().use_render_image(window, app);
        let logos = azul.zip(vermelha);
        let m = Momento::em(self.instante(logos.is_some(), window, cx));
        let brilho = |cor: u32, quanto: f32| BoxShadow {
            color: gpui::Hsla::from(rgb(cor)).opacity(quanto),
            offset: point(px(0.), px(0.)),
            blur_radius: px(70.),
            spread_radius: px(-6.),
            inset: false,
        };
        let nome = div()
            .flex()
            .justify_center()
            .whitespace_nowrap()
            .text_size(px(NOME))
            .line_height(px(42.))
            .font_weight(PRETO)
            .text_color(rgb(tema::TEXTO_FORTE))
            .child("SAGA")
            .child(
                div()
                    .w(px(largura_do_force(window) * m.force))
                    .overflow_hidden()
                    .opacity(m.force)
                    .text_color(rgb(tema::ACENTO))
                    .child("\u{a0}FORCE"),
            );
        let caixa = div()
            .relative()
            .top(px(14. * (1. - m.entrou)))
            .opacity(m.cartao)
            .flex()
            .flex_col()
            .items_center()
            .w(px(440.))
            .pt(px(52.))
            .pb(px(40.))
            .rounded(px(20.))
            .bg(rgb(tema::CAIXA))
            .border_1()
            .border_color(rgb(tema::BORDA))
            .child(
                div()
                    .relative()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(LOGO))
                    .child(
                        div()
                            .absolute()
                            .size(px(LOGO * 0.7))
                            .rounded_full()
                            .shadow(vec![
                                brilho(0x5b9dfb, 0.35 * (1. - m.vermelho)),
                                brilho(tema::ACENTO, 0.45 * m.vermelho),
                            ]),
                    )
                    .children(logos.map(|(azul, vermelha)| {
                        div().absolute().inset_0().child(logo(azul, vermelha, m))
                    })),
            )
            .child(nome.mt(px(34.)))
            .child(
                explica("A Saga está de cara nova.")
                    .mt(px(6.))
                    .text_size(px(15.))
                    .opacity(m.frase),
            );
        div()
            .id("estreia")
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgb(tema::FUNDO))
            .opacity(m.cobre)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    // Quem tem pressa clica, e ela sai do mesmo jeito que sairia.
                    let ja = Duration::from_secs_f32(SAI / 1000.);
                    let sai = Instant::now().checked_sub(ja);
                    if this.comecou.is_some_and(|c| c.elapsed() < ja) && sai.is_some() {
                        this.comecou = sai;
                        cx.notify();
                    }
                }),
            )
            .child(caixa)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn comeca_azul_termina_vermelha_e_sai() {
        let antes = Momento::em(900.);
        assert_eq!((antes.cobre, antes.vermelho, antes.force), (1., 0., 0.));
        let depois = Momento::em(SAI);
        assert_eq!(
            (depois.cobre, depois.vermelho, depois.force, depois.frase),
            (1., 1., 1., 1.)
        );
        assert!((depois.tamanho - 1.).abs() < 1e-4, "{}", depois.tamanho);
        assert_eq!(Momento::em(FIM).cobre, 0.);
        // Nada some nem pula de um quadro para o outro.
        for ms in 0..FIM as u32 {
            let (a, b) = (Momento::em(ms as f32), Momento::em(ms as f32 + 16.));
            assert!((a.tamanho - b.tamanho).abs() < 0.03, "{ms}");
            assert!(b.vermelho >= a.vermelho && b.vermelho - a.vermelho < 0.06);
        }
    }

    #[gpui::test]
    fn anda_sozinha_e_da_lugar_ao_app(cx: &mut gpui::TestAppContext) {
        let logo = include_bytes!("../recursos/logo-256.png").to_vec();
        let logo = Arc::new(Image::from_bytes(ImageFormat::Png, logo));
        let janela = cx.add_window(|_, _| Estreia::nova(logo, None));
        let acabou = std::rc::Rc::new(std::cell::Cell::new(false));
        let (avisa, estreia) = (acabou.clone(), janela.root(cx).unwrap());
        let _ouve = cx.update(|cx| cx.subscribe(&estreia, move |_, _: &Passou, _| avisa.set(true)));
        let mut pular_para = |ms: u64| {
            for _ in 0..3 {
                let feito = janela.update(cx, |e, _, cx| {
                    e.comecou = e
                        .comecou
                        .map(|_| Instant::now() - Duration::from_millis(ms));
                    cx.notify();
                    e.comecou.is_some()
                });
                cx.run_until_parked();
                if feito.unwrap() {
                    return;
                }
            }
            panic!("as logos não abriram");
        };
        pular_para(1500);
        pular_para(SAI as u64);
        assert!(!acabou.get());
        pular_para(FIM as u64);
        assert!(acabou.get());
    }

    #[test]
    fn so_na_primeira_vez() {
        let pasta = std::env::temp_dir().join(format!("saga-force-estreia-{}", std::process::id()));
        let logo = Arc::new(Image::from_bytes(ImageFormat::Png, Vec::new()));
        let vem = |pasta| Estreia::da_primeira_vez(pasta, logo.clone()).is_some();
        assert!(vem(Some(&pasta)));
        assert!(!vem(Some(&pasta)));
        assert!(!vem(None));
        std::fs::remove_dir_all(pasta).unwrap();
    }
}
