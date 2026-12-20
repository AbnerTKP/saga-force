//! Toda vez que o app abre, até o dono pedir para parar: a logo azul da Saga queima, a vermelha aparece em
//! brasa, e o nome ganha o FORCE. Por baixo, o app já vai entrando na conta, e aparece quando ela acaba. Um
//! clique pula, menos na primeira vez.

use crate::{
    chama::{ABAIXO, ALTURA, Chama, FIM as SAI, LARGURA},
    sistema,
};
use gpui::{
    Context, EventEmitter, MouseButton, Render, RenderImage, Window, div, img, prelude::*, px, rgb,
};
use image::Frame;
use nucleo::tema;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

/// A logo some primeiro, e o fundo logo depois: os dois juntos misturariam o nome com as mensagens.
const LOGO_SOME: f32 = 220.;
const FUNDO_SOME: f32 = 170.;
const FIM: f32 = SAI + 450.;

/// Terminou, ou a pessoa clicou para pular.
pub struct Passou;

pub struct Estreia {
    chama: Option<Chama>,
    quadro: Option<Arc<RenderImage>>,
    comecou: Option<Instant>,
    /// Um clique a pula.
    pula: bool,
    /// Numa foto, o instante que se quer ver.
    parada: Option<f32>,
}

impl EventEmitter<Passou> for Estreia {}

impl Estreia {
    pub fn nova(parada: Option<f32>, pula: bool) -> Self {
        Self {
            chama: None,
            quadro: None,
            comecou: None,
            pula,
            parada,
        }
    }

    #[cfg(feature = "foto")]
    pub fn desenhou(&self) -> bool {
        self.quadro.is_some()
    }

    /// Que instante desenhar agora. Antes de a janela aparecer, é o começo.
    fn instante(&mut self, window: &Window, cx: &mut Context<Self>) -> f32 {
        if let Some(parada) = self.parada {
            return parada;
        }
        if self.comecou.is_none() && self.chama.is_some() && !sistema::esta_encolhido(window) {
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

/// De 1 a 0 entre dois instantes.
fn some(ms: f32, de: f32, ate: f32) -> f32 {
    1. - ((ms - de) / (ate - de)).clamp(0., 1.)
}

impl Render for Estreia {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ms = self.instante(window, cx);
        // Numa tela de pontos muito miúdos, o desenho inteiro não caberia no tempo de um quadro.
        let escala = window.scale_factor().min(1.5);
        let chama = self.chama.get_or_insert_with(|| Chama::nova(escala));
        let desenho = (ms < FIM).then(|| chama.quadro(ms));
        let quadro = desenho.map(|d| Arc::new(RenderImage::new([Frame::new(d)])));
        // Sem isto, cada quadro ficaria para sempre na memória da placa de vídeo.
        if let Some(velho) = std::mem::replace(&mut self.quadro, quadro.clone()) {
            cx.drop_image(velho, Some(window));
        }
        div()
            .id("estreia")
            .absolute()
            .inset_0()
            .occlude()
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgb(tema::FUNDO))
            .opacity(some(ms, SAI + FUNDO_SOME, FIM))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    // Quem tem pressa clica, e ela sai do mesmo jeito que sairia.
                    let ja = Duration::from_secs_f32(SAI / 1000.);
                    let sai = Instant::now().checked_sub(ja);
                    let anda = this.comecou.is_some_and(|c| c.elapsed() < ja);
                    if this.pula && anda && sai.is_some() {
                        this.comecou = sai;
                        cx.notify();
                    }
                }),
            )
            .children(quadro.map(|q| {
                img(q)
                    .relative()
                    .top(px(-ABAIXO))
                    .flex_none()
                    .w(px(LARGURA))
                    .h(px(ALTURA))
                    .opacity(some(ms, SAI, SAI + LOGO_SOME))
            }))
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[gpui::test]
    fn anda_sozinha_e_da_lugar_ao_app(cx: &mut gpui::TestAppContext) {
        let janela = cx.add_window(|_, _| Estreia::nova(None, true));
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
            panic!("ela não começou");
        };
        pular_para(1500);
        pular_para(SAI as u64);
        assert!(!acabou.get());
        pular_para(FIM as u64);
        assert!(acabou.get());
    }

    #[gpui::test]
    fn um_clique_pula_menos_na_primeira_vez(cx: &mut gpui::TestAppContext) {
        for pula in [true, false] {
            let (estreia, cx) = cx.add_window_view(|_, _| Estreia::nova(None, pula));
            cx.run_until_parked();
            estreia.update(cx, |e, cx| {
                e.comecou = Some(Instant::now());
                cx.notify();
            });
            cx.run_until_parked();
            cx.simulate_click(gpui::point(px(40.), px(40.)), gpui::Modifiers::default());
            let passou = estreia.read_with(cx, |e, _| e.comecou.unwrap().elapsed());
            assert_eq!(passou.as_secs_f32() * 1000. >= SAI, pula);
        }
    }
}
