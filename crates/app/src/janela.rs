//! A janela do esqueleto: a faixa do alto e a marca no meio.

use gpui::{
    Context, FontWeight, Image, ImageFormat, IntoElement, Render, Window, WindowControlArea, div,
    img, prelude::*, px, rgb,
};
use nucleo::tema;
use std::sync::Arc;

/// A altura da faixa da Saga, para quem vier dela não estranhar.
const FAIXA: f32 = 34.;

pub struct Janela {
    logo: Arc<Image>,
}

impl Janela {
    pub fn nova() -> Self {
        let logo = include_bytes!("../recursos/logo-256.png").to_vec();
        Self {
            logo: Arc::new(Image::from_bytes(ImageFormat::Png, logo)),
        }
    }

    /// Se o que a janela mostra já foi carregado.
    #[cfg(feature = "foto")]
    pub fn pronta(&self, window: &mut Window, cx: &mut gpui::App) -> bool {
        self.logo.clone().get_render_image(window, cx).is_some()
    }

    fn faixa(&self, window: &Window) -> impl IntoElement {
        div()
            .flex()
            .flex_none()
            .h(px(FAIXA))
            .w_full()
            .bg(rgb(tema::CAIXA))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .items_center()
                    .gap(px(9.))
                    .pl(px(12.))
                    .window_control_area(WindowControlArea::Drag)
                    .child(img(self.logo.clone()).size(px(18.)))
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(tema::TEXTO_FORTE))
                            .child("SAGA FORCE"),
                    ),
            )
            .child(botao("minimizar", "\u{e921}", WindowControlArea::Min))
            .child(botao(
                "maximizar",
                if window.is_maximized() {
                    "\u{e923}"
                } else {
                    "\u{e922}"
                },
                WindowControlArea::Max,
            ))
            .child(botao("fechar", "\u{e8bb}", WindowControlArea::Close))
    }
}

/// Um botão da janela. Quem minimiza, maximiza e fecha é o Windows, pela área declarada.
fn botao(id: &'static str, icone: &'static str, area: WindowControlArea) -> impl IntoElement {
    let fecha = matches!(area, WindowControlArea::Close);
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .w(px(46.))
        .h_full()
        .font_family("Segoe MDL2 Assets")
        .text_size(px(10.))
        .text_color(rgb(tema::TEXTO))
        .hover(move |s| {
            s.bg(rgb(if fecha { tema::BOTAO } else { tema::REALCE }))
                .text_color(rgb(tema::TEXTO_FORTE))
        })
        .window_control_area(area)
        .child(icone)
}

impl Render for Janela {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .size_full()
            .font_family("Figtree")
            .bg(rgb(tema::FUNDO))
            .text_color(rgb(tema::TEXTO))
            .when(cfg!(windows), |d| d.child(self.faixa(window)))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .child(img(self.logo.clone()).size(px(112.)))
                    .child(
                        div()
                            .mt(px(18.))
                            .text_size(px(30.))
                            .font_weight(FontWeight::EXTRA_BOLD)
                            .text_color(rgb(tema::TEXTO_FORTE))
                            .child("SAGA FORCE"),
                    )
                    .child(
                        div()
                            .mt(px(10.))
                            .w(px(96.))
                            .h(px(3.))
                            .rounded_full()
                            .bg(rgb(tema::ACENTO)),
                    )
                    .child(
                        div()
                            .mt(px(14.))
                            .text_size(px(15.))
                            .text_color(rgb(tema::TEXTO_APAGADO))
                            .child(concat!(
                                "Versão ",
                                env!("CARGO_PKG_VERSION"),
                                " · ainda sem call"
                            )),
                    ),
            )
    }
}
