//! A régua de volume: arrasta, clica e anda com as setas.

use gpui::{
    Bounds, Context, EventEmitter, FocusHandle, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Window, canvas, div, prelude::*, px, relative, rgb, rgba,
};
use nucleo::tema;

/// O valor novo, entre o mínimo e o máximo da régua.
pub struct Mexeu(pub f32);

pub struct Regua {
    valor: f32,
    de: f32,
    ate: f32,
    passo: f32,
    /// Sobre a live, o risco é branco.
    claro: bool,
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
            claro: false,
            foco: cx.focus_handle().tab_stop(true),
            area: None,
            arrastando: false,
        }
    }

    pub fn clara(mut self) -> Self {
        self.claro = true;
        self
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
        let (cheio, vazio) = if self.claro {
            (rgb(0xffffff), rgba(0xffffff47))
        } else {
            (rgb(tema::ACENTO), rgb(tema::BORDA))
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
            .child(
                div()
                    .absolute()
                    .top(px(7.))
                    .left_0()
                    .w_full()
                    .h(px(4.))
                    .rounded(px(2.))
                    .bg(vazio)
                    .child(div().h_full().w(relative(fatia)).rounded(px(2.)).bg(cheio)),
            )
            .child(
                div()
                    .absolute()
                    .top(px(3.))
                    .left(relative(fatia))
                    .ml(px(-6.))
                    .size(px(12.))
                    .rounded_full()
                    .bg(rgb(0xffffff))
                    .when(focada, |d| d.border_2().border_color(rgb(tema::ACENTO))),
            )
    }
}
