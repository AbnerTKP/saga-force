//! A caixa de escolher um GIF do Giphy.

use crate::{
    campo::{self, Campo},
    comum::Comum,
    imagens::{Como, Pedido},
    pecas::{caixa, dica, explica, recado},
};
use gpui::{
    App, Context, Entity, Focusable, ObjectFit, SharedString, StyledImage, Subscription, Task,
    Window, div, img, prelude::*, px, rgb,
};
use nucleo::{protocolo::Gif, tema};
use std::{rc::Rc, time::Duration};

/// Quanto se espera a pessoa parar de digitar.
const PAROU: Duration = Duration::from_millis(400);
const COLUNAS: usize = 5;
const LADO: f32 = 130.;

type ComOGif = Rc<dyn Fn(Gif, &mut App)>;

struct EscolherGif {
    comum: Comum,
    campo: Entity<Campo>,
    /// `None` enquanto se procura.
    gifs: Option<Vec<Gif>>,
    erro: Option<String>,
    escolhido: bool,
    escolher: ComOGif,
    _procura: Option<Task<()>>,
    _ouve: Subscription,
}

pub fn escolher(
    comum: &Comum,
    window: &mut Window,
    cx: &mut App,
    escolher: impl Fn(Gif, &mut App) + 'static,
) {
    let vista = cx.new(|cx| {
        let campo = cx.new(|cx| Campo::novo("Buscar no Giphy — vazio mostra os do momento", cx));
        let ouve = cx.subscribe(&campo, |this: &mut EscolherGif, _, e, cx| {
            if matches!(e, campo::Evento::Mudou) {
                this.procurar(PAROU, cx);
            }
        });
        let mut vista = EscolherGif {
            comum: comum.clone(),
            campo,
            gifs: None,
            erro: None,
            escolhido: false,
            escolher: Rc::new(escolher),
            _procura: None,
            _ouve: ouve,
        };
        vista.procurar(Duration::ZERO, cx);
        vista
    });
    comum.abrir_caixa(vista.clone(), window, cx);
    vista.read(cx).campo.focus_handle(cx).focus(window, cx);
}

impl EscolherGif {
    fn procurar(&mut self, espera: Duration, cx: &mut Context<Self>) {
        let busca = self.campo.read(cx).texto().trim().to_owned();
        let servidor = self.comum.dados.read(cx).servidor.clone();
        self._procura = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(espera).await;
            let resposta = cx
                .background_spawn(async move { servidor.gifs(&busca) })
                .await;
            let _ = this.update(cx, |this, cx| {
                match resposta {
                    Ok(gifs) => (this.gifs, this.erro) = (Some(gifs), None),
                    Err(erro) => (this.gifs, this.erro) = (Some(Vec::new()), Some(erro.texto)),
                }
                cx.notify();
            });
        }));
    }

    fn quadro(&self, i: usize, gif: &Gif, cx: &Context<Self>) -> impl IntoElement + use<> {
        let url = gif.previa.clone().unwrap_or_else(|| gif.arquivo.clone());
        let titulo = if gif.titulo.is_empty() {
            "GIF".to_owned()
        } else {
            gif.titulo.clone()
        };
        let gif = gif.clone();
        let lado = (LADO * 2.) as u32;
        div()
            .id(("gif", i))
            .size(px(LADO))
            .rounded(px(6.))
            .border_2()
            .border_color(rgb(tema::CAIXA))
            .bg(rgb(tema::FUNDO))
            .cursor_pointer()
            .hover(|s| s.border_color(rgb(tema::ACENTO)))
            .tooltip(dica(titulo))
            .child(
                img(Pedido {
                    url: SharedString::from(url),
                    como: Como::Encher(lado, lado, None),
                    anima: true,
                }
                .fonte())
                .id(("figura", i))
                .size_full()
                .rounded(px(5.))
                .object_fit(ObjectFit::Cover),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                if !std::mem::replace(&mut this.escolhido, true) {
                    (this.escolher.clone())(gif.clone(), cx);
                    this.comum.clone().fechar(window, cx);
                }
            }))
    }
}

impl Render for EscolherGif {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let fecha = self.comum.clone();
        let achados = self.gifs.as_deref().unwrap_or_default();
        let nada = self.gifs.is_some() && achados.is_empty() && self.erro.is_none();
        let quadros: Vec<_> = achados
            .iter()
            .enumerate()
            .map(|(i, g)| self.quadro(i, g, cx))
            .collect();
        let largura = COLUNAS as f32 * (LADO + 8.) - 8. + 42.;
        caixa("Escolher um GIF", largura, move |_, w, cx| {
            fecha.fechar(w, cx);
        })
        .h(px(560.))
        .child(
            div()
                .flex_none()
                .px(px(20.))
                .pt(px(12.))
                .child(self.campo.clone())
                .children(self.erro.clone().map(|e| recado(e).mt(px(10.)))),
        )
        .child(
            div()
                .id("gifs")
                .flex_1()
                .min_h_0()
                .p(px(20.))
                .overflow_y_scroll()
                .when(self.gifs.is_none(), |d| d.child(explica("Procurando…")))
                .when(nada, |d| d.child(explica("Nada encontrado.")))
                .child(div().flex().flex_wrap().gap(px(8.)).children(quadros)),
        )
    }
}
