//! O desenho de um jogo: a capa e o ícone, do Steam ou os que vieram de outro computador.

use crate::{
    icones::{self, icone},
    imagens::{Acervo, Como, Pedido},
};
use gpui::{AnyElement, App, Div, ObjectFit, StyledImage, div, img, prelude::*, px, rgb};
use nucleo::{protocolo::Atividade, tema};

const STEAM: &str = "https://cdn.cloudflare.steamstatic.com";

fn do_icone(a: &Atividade, cx: &App) -> Option<String> {
    if let (Some(steam), Some(icone)) = (a.steam, &a.icone) {
        let caminho = "steamcommunity/public/images/apps";
        return Some(format!("{STEAM}/{caminho}/{steam}/{icone}.jpg"));
    }
    a.imagem
        .as_deref()
        .map(|nome| Acervo::url(nome, cx).to_string())
}

fn quadro(url: Option<String>, (largura, altura): (f32, f32), raio: f32) -> Div {
    let sem = move || -> AnyElement {
        div()
            .flex()
            .items_center()
            .justify_center()
            .w(px(largura))
            .h(px(altura))
            .rounded(px(raio))
            .bg(rgb(tema::BORDA))
            .child(
                icone(icones::CONTROLE, largura.min(altura) * 0.6)
                    .text_color(rgb(tema::TEXTO_APAGADO)),
            )
            .into_any_element()
    };
    div()
        .flex_none()
        .w(px(largura))
        .h(px(altura))
        .child(match url {
            Some(url) => img(Pedido {
                url: url.into(),
                como: Como::Encher((largura * 2.) as u32, (altura * 2.) as u32, None),
                anima: false,
            }
            .fonte())
            .w(px(largura))
            .h(px(altura))
            .rounded(px(raio))
            .object_fit(ObjectFit::Fill)
            .with_fallback(sem)
            .into_any_element(),
            None => sem(),
        })
}

pub fn icone_do_jogo(a: &Atividade, tamanho: f32, cx: &App) -> Div {
    quadro(do_icone(a, cx), (tamanho, tamanho), tamanho * 0.2)
}

/// A capa em pé, que só o Steam tem. Dos outros, o ícone no lugar dela.
pub fn capa_do_jogo(a: &Atividade, cx: &App) -> Div {
    let capa = a
        .steam
        .map(|id| format!("{STEAM}/steam/apps/{id}/library_600x900.jpg"));
    let url = capa.or_else(|| do_icone(a, cx));
    quadro(url, (54., 80.), 6.)
}
