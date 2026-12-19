//! As peças que se repetem nas telas.

use crate::icones::icone;
use gpui::{Div, ElementId, FontWeight, SharedString, Stateful, div, prelude::*, px, rgb};
use nucleo::tema::{self, Cor};

/// O que o botão é, e não a cor que ele tem.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tom {
    Principal,
    Comum,
    /// Uma coisa desligada que costuma estar ligada: o microfone mudo, o fone tirado.
    Desligado,
}

pub fn botao(
    id: impl Into<ElementId>,
    tom: Tom,
    desenho: Option<&'static str>,
    texto: impl Into<SharedString>,
) -> Stateful<Div> {
    let (fundo, sobre, cor): (Cor, Cor, Cor) = match tom {
        Tom::Principal => (tema::BOTAO, tema::BOTAO_HOVER, 0xffffff),
        Tom::Comum => (tema::REALCE, tema::BORDA, tema::TEXTO_FORTE),
        Tom::Desligado => (tema::REALCE, tema::BORDA, tema::ACENTO_TEXTO),
    };
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .h(px(44.))
        .px(px(18.))
        .rounded(px(10.))
        .border_2()
        .border_color(rgb(fundo))
        .bg(rgb(fundo))
        .text_color(rgb(cor))
        .text_size(px(14.))
        .font_weight(FontWeight::BOLD)
        .whitespace_nowrap()
        .cursor_pointer()
        .tab_index(0)
        .hover(move |s| s.bg(rgb(sobre)).border_color(rgb(sobre)))
        .focus_visible(|s| s.border_color(rgb(tema::FOCO)))
        .children(desenho.map(|d| icone(d, 18.).text_color(rgb(cor))))
        .child(texto.into())
}

/// O círculo com a inicial. As fotos entram na fase do dia a dia.
pub fn inicial(nome: &str, tamanho: f32, fundo: Cor) -> Div {
    let letra = nome
        .chars()
        .next()
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_default();
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(tamanho))
        .rounded_full()
        .bg(rgb(fundo))
        .text_color(rgb(0xffffff))
        .text_size(px(tamanho * 0.38))
        .font_weight(FontWeight::EXTRA_BOLD)
        .child(letra)
}

/// Um recado na tela: o cartão inteiro tingido, para não depender só da cor da letra.
pub fn recado(texto: impl Into<SharedString>) -> Div {
    div()
        .px(px(14.))
        .py(px(10.))
        .rounded(px(10.))
        .bg(rgb(0x3a1715))
        .border_1()
        .border_color(rgb(0x6b2420))
        .text_color(rgb(tema::TEXTO_FORTE))
        .text_size(px(14.))
        .child(texto.into())
}

pub fn rotulo(texto: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(11.))
        .font_weight(FontWeight::EXTRA_BOLD)
        .text_color(rgb(tema::TEXTO_APAGADO))
        .child(texto.into())
}
