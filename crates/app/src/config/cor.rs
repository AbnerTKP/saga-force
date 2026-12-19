//! O cartão de escolher uma cor qualquer: o quadro da saturação e do brilho, e a faixa do matiz.

use gpui::{
    Bounds, Context, Div, EventEmitter, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    Pixels, Point, Stateful, Window, canvas, div, linear_color_stop, linear_gradient, prelude::*,
    px, relative, rgb, rgba,
};
use nucleo::{cor::Cor, tema};

pub struct Escolheu(pub String);

#[derive(Clone, Copy, PartialEq)]
enum Parte {
    Quadro,
    Faixa,
}

pub struct EscolheCor {
    cor: Cor,
    areas: [Option<Bounds<Pixels>>; 2],
    mexendo: Option<Parte>,
}

impl EventEmitter<Escolheu> for EscolheCor {}

impl EscolheCor {
    pub fn nova(rgb: u32) -> Self {
        Self {
            cor: Cor::de_rgb(rgb),
            areas: [None; 2],
            mexendo: None,
        }
    }

    fn ir(&mut self, onde: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(parte) = self.mexendo else { return };
        let Some(area) = self.areas[parte as usize] else {
            return;
        };
        let x = ((onde.x - area.left()) / area.size.width).clamp(0., 1.);
        let y = ((onde.y - area.top()) / area.size.height).clamp(0., 1.);
        match parte {
            Parte::Quadro => (self.cor.saturacao, self.cor.brilho) = (x, 1. - y),
            Parte::Faixa => self.cor.matiz = x,
        }
        cx.emit(Escolheu(self.cor.texto()));
        cx.notify();
    }

    /// Onde se aperta e arrasta, mesmo que o mouse saia de cima.
    fn pegavel(parte: Parte, d: Stateful<Div>, cx: &Context<Self>) -> Stateful<Div> {
        let (mede, este) = (cx.entity(), cx.entity());
        d.relative()
            .cursor_crosshair()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.mexendo = Some(parte);
                    this.ir(e.position, cx);
                }),
            )
            .child(
                canvas(
                    move |area, _, cx| {
                        mede.update(cx, |c, _| c.areas[parte as usize] = Some(area));
                    },
                    move |_, (), window, cx| {
                        if este.read(cx).mexendo != Some(parte) {
                            return;
                        }
                        let anda = este.clone();
                        window.on_mouse_event(move |e: &MouseMoveEvent, fase, _, cx| {
                            if fase.capture() {
                                anda.update(cx, |c, cx| c.ir(e.position, cx));
                            }
                        });
                        let solta = este.clone();
                        window.on_mouse_event(move |_: &MouseUpEvent, fase, _, cx| {
                            if fase.capture() {
                                solta.update(cx, |c, cx| {
                                    c.mexendo = None;
                                    cx.notify();
                                });
                            }
                        });
                    },
                )
                .absolute()
                .size_full(),
            )
    }
}

fn bolinha(cor: u32) -> Div {
    div()
        .absolute()
        .size(px(14.))
        .ml(px(-7.))
        .mt(px(-7.))
        .rounded_full()
        .border_2()
        .border_color(rgb(0xffffff))
        .bg(rgb(cor))
        .shadow_sm()
}

impl Render for EscolheCor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let cor = self.cor;
        let camada = |angulo, de, ate| {
            let (de, ate) = (
                linear_color_stop(rgba(de), 0.),
                linear_color_stop(rgba(ate), 1.),
            );
            div()
                .absolute()
                .inset_0()
                .rounded(px(6.))
                .bg(linear_gradient(angulo, de, ate))
        };
        let quadro = div()
            .id("tom")
            .h(px(150.))
            .rounded(px(6.))
            .bg(rgb(cor.pura()))
            .child(camada(90., 0xffffffff, 0xffffff00))
            .child(camada(0., 0x000000ff, 0x00000000));
        let pedacos = (0..6).map(|i| {
            let de = |i: f32| {
                let matiz = i / 6.;
                rgb(Cor { matiz, ..cor }.pura())
            };
            let i = i as f32;
            div().flex_1().h_full().bg(linear_gradient(
                90.,
                linear_color_stop(de(i), 0.),
                linear_color_stop(de(i + 1.), 1.),
            ))
        });
        let faixa = div().id("matiz").h(px(14.)).child(
            div()
                .flex()
                .size_full()
                .rounded(px(4.))
                .overflow_hidden()
                .children(pedacos),
        );
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .w(px(232.))
            .p(px(12.))
            .rounded(px(10.))
            .bg(rgb(tema::CAIXA))
            .border_1()
            .border_color(rgb(tema::BORDA))
            .shadow_lg()
            .child(
                Self::pegavel(Parte::Quadro, quadro, cx).child(
                    bolinha(cor.rgb())
                        .left(relative(cor.saturacao))
                        .top(relative(1. - cor.brilho)),
                ),
            )
            .child(
                Self::pegavel(Parte::Faixa, faixa, cx).child(
                    bolinha(cor.pura())
                        .left(relative(cor.matiz))
                        .top(relative(0.5)),
                ),
            )
    }
}
