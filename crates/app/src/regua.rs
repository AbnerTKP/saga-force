//! A régua de volume: arrasta, clica e anda com as setas.

use gpui::{
    Bounds, Context, EventEmitter, FocusHandle, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Window, canvas, div, prelude::*, px, relative, rgb, rgba,
};
use nucleo::tema;

#[derive(Clone, Copy, PartialEq)]
enum Jeito {
    Comum,
    /// Sobre a live, o risco é branco.
    Claro,
    /// A bolinha é o corte, e a barra anda com o que o microfone ouve: de 0 a 100.
    Microfone {
        ouve: f32,
    },
}

/// O valor novo, entre o mínimo e o máximo da régua.
pub struct Mexeu(pub f32);

pub struct Regua {
    valor: f32,
    de: f32,
    ate: f32,
    passo: f32,
    jeito: Jeito,
    foco: FocusHandle,
    area: Option<Bounds<Pixels>>,
    arrastando: bool,
}

impl EventEmitter<Mexeu> for Regua {}

impl Regua {
    /// De 0 a 1, como todo volume.
    pub fn nova(valor: f32, cx: &mut Context<Self>) -> Self {
        Self::entre(valor, 0., 1., 0.05, cx)
    }

    pub fn entre(valor: f32, de: f32, ate: f32, passo: f32, cx: &mut Context<Self>) -> Self {
        Self {
            valor: valor.clamp(de, ate),
            de,
            ate,
            passo,
            jeito: Jeito::Comum,
            foco: cx.focus_handle().tab_stop(true),
            area: None,
            arrastando: false,
        }
    }

    pub fn clara(mut self) -> Self {
        self.jeito = Jeito::Claro;
        self
    }

    /// O corte do microfone, em porcento.
    pub fn do_microfone(corte: f32, cx: &mut Context<Self>) -> Self {
        Self {
            jeito: Jeito::Microfone { ouve: 0. },
            ..Self::entre(corte, 0., 100., 1., cx)
        }
    }

    /// O quanto o microfone ouve agora.
    pub fn ouvir(&mut self, ouve: f32, cx: &mut Context<Self>) {
        let novo = Jeito::Microfone {
            ouve: ouve.clamp(0., 100.),
        };
        if self.jeito != novo {
            self.jeito = novo;
            cx.notify();
        }
    }

    pub fn valor(&self) -> f32 {
        self.valor
    }

    /// Muda o desenho sem avisar ninguém: quem mandou já sabe.
    pub fn por(&mut self, valor: f32, cx: &mut Context<Self>) {
        let valor = valor.clamp(self.de, self.ate);
        if valor != self.valor {
            self.valor = valor;
            cx.notify();
        }
    }

    fn mexer(&mut self, valor: f32, cx: &mut Context<Self>) {
        let valor = valor.clamp(self.de, self.ate);
        if valor != self.valor {
            self.valor = valor;
            cx.emit(Mexeu(valor));
            cx.notify();
        }
    }

    fn para_o_mouse(&mut self, x: Pixels, cx: &mut Context<Self>) {
        if let Some(area) = self.area.filter(|a| a.size.width > px(0.)) {
            let fatia = ((x - area.left()) / area.size.width).clamp(0., 1.);
            self.mexer(self.de + (self.ate - self.de) * fatia, cx);
        }
    }
}

impl Render for Regua {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let fatia = (self.valor - self.de) / (self.ate - self.de);
        let pedaco = |de: f32, ate: f32, cor| {
            div()
                .absolute()
                .left(relative(de))
                .w(relative((ate - de).max(0.)))
                .h_full()
                .bg(cor)
        };
        let (altura, bolinha) = match self.jeito {
            Jeito::Microfone { .. } => (8., 14.),
            _ => (4., 12.),
        };
        let trilho = div()
            .absolute()
            .top(px((18. - altura) / 2.))
            .left_0()
            .w_full()
            .h(px(altura))
            .rounded(px(altura / 2.))
            .overflow_hidden();
        let trilho = match self.jeito {
            Jeito::Comum => trilho
                .bg(rgb(tema::BORDA))
                .child(pedaco(0., fatia, rgb(tema::ACENTO)).rounded(px(2.))),
            Jeito::Claro => trilho
                .bg(rgba(0xffffff47))
                .child(pedaco(0., fatia, rgb(0xffffff)).rounded(px(2.))),
            // Cinza até o corte, que é o que fica em casa; verde depois dele, que é o que sai.
            Jeito::Microfone { ouve } => {
                let ouve = ouve / 100.;
                trilho
                    .bg(rgb(tema::BORDA))
                    .child(pedaco(0., ouve.min(fatia), rgb(tema::TEXTO_APAGADO)))
                    .child(pedaco(fatia, ouve, rgb(tema::VERDE_TEXTO)))
            }
        };
        let este = cx.entity();
        let focada = self.foco.is_focused(window);
        div()
            .id("regua")
            .track_focus(&self.foco)
            .relative()
            .flex_1()
            .h(px(18.))
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &MouseDownEvent, _, cx| {
                    this.arrastando = true;
                    this.para_o_mouse(e.position.x, cx);
                    cx.stop_propagation();
                }),
            )
            .on_key_down(cx.listener(|this, e: &gpui::KeyDownEvent, _, cx| {
                let passo = match e.keystroke.key.as_str() {
                    "left" | "down" => -this.passo,
                    "right" | "up" => this.passo,
                    _ => return,
                };
                this.mexer(this.valor + passo, cx);
                cx.stop_propagation();
            }))
            .child(
                // A área de verdade, e o mouse que saiu dela ainda segurando a bolinha.
                canvas(
                    {
                        let este = este.clone();
                        move |area, _, cx| este.update(cx, |r, _| r.area = Some(area))
                    },
                    move |_, (), window, cx| {
                        if !este.read(cx).arrastando {
                            return;
                        }
                        let anda = este.clone();
                        window.on_mouse_event(move |e: &MouseMoveEvent, fase, _, cx| {
                            if fase.capture() {
                                anda.update(cx, |r, cx| r.para_o_mouse(e.position.x, cx));
                            }
                        });
                        let solta = este.clone();
                        window.on_mouse_event(move |_: &MouseUpEvent, fase, _, cx| {
                            if fase.capture() {
                                solta.update(cx, |r, cx| {
                                    r.arrastando = false;
                                    cx.notify();
                                });
                            }
                        });
                    },
                )
                .absolute()
                .size_full(),
            )
            .child(trilho)
            .child(
                div()
                    .absolute()
                    .top(px((18. - bolinha) / 2.))
                    .left(relative(fatia))
                    .ml(px(-bolinha / 2.))
                    .size(px(bolinha))
                    .rounded_full()
                    .bg(rgb(0xffffff))
                    .when(focada, |d| d.border_2().border_color(rgb(tema::ACENTO))),
            )
    }
}
