//! A tela de entrar: a mesma conta da Saga.

use crate::{
    campo::{Campo, Evento},
    pecas::{Tom, botao, recado},
};
use gpui::{
    Context, Entity, EventEmitter, Focusable, FontWeight, Image, Subscription, Task, Window, div,
    img, prelude::*, px, rgb,
};
use nucleo::{protocolo::Sessao, tema};
use servidor::Servidor;
use std::sync::Arc;

pub struct Entrou {
    pub servidor: Servidor,
    pub sessao: Sessao,
}

pub struct TelaDeEntrar {
    logo: Arc<Image>,
    servidor: Servidor,
    apelido: Entity<Campo>,
    senha: Entity<Campo>,
    erro: Option<String>,
    entrando: Option<Task<()>>,
    _ouve: [Subscription; 2],
}

impl EventEmitter<Entrou> for TelaDeEntrar {}

impl TelaDeEntrar {
    pub fn nova(
        logo: Arc<Image>,
        servidor: Servidor,
        erro: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let apelido = cx.new(|cx| Campo::novo("seu apelido", cx));
        let senha = cx.new(|cx| Campo::novo("sua senha", cx).senha());
        let ouve = [
            cx.subscribe_in(&apelido, window, |this, _, e, window, cx| {
                if matches!(e, Evento::Confirmou) {
                    this.senha.focus_handle(cx).focus(window, cx);
                }
            }),
            cx.subscribe_in(&senha, window, |this, _, e, _, cx| {
                if matches!(e, Evento::Confirmou) {
                    this.entrar(cx);
                }
            }),
        ];
        apelido.focus_handle(cx).focus(window, cx);
        Self {
            logo,
            servidor,
            apelido,
            senha,
            erro,
            entrando: None,
            _ouve: ouve,
        }
    }

    /// Campos preenchidos para a foto.
    #[cfg(feature = "foto")]
    pub fn preencher(
        &mut self,
        apelido: &'static str,
        senha: &'static str,
        cx: &mut Context<Self>,
    ) {
        self.apelido.update(cx, |c, cx| c.por(apelido, cx));
        self.senha.update(cx, |c, cx| c.por(senha, cx));
    }

    fn entrar(&mut self, cx: &mut Context<Self>) {
        if self.entrando.is_some() {
            return;
        }
        let apelido = self.apelido.read(cx).texto().trim().to_owned();
        let senha = self.senha.read(cx).texto().to_owned();
        if apelido.is_empty() || senha.is_empty() {
            self.erro = Some("Escreva o apelido e a senha.".into());
            cx.notify();
            return;
        }
        self.erro = None;
        let mut servidor = self.servidor.clone();
        let pedido = cx.background_spawn(async move {
            let sessao = servidor.entrar(&apelido, &senha)?;
            Ok::<_, servidor::Erro>(Entrou { servidor, sessao })
        });
        self.entrando = Some(cx.spawn(async move |this, cx| {
            let resposta = pedido.await;
            let _ = this.update(cx, |this, cx| {
                this.entrando = None;
                match resposta {
                    Ok(entrou) => cx.emit(entrou),
                    Err(erro) => {
                        this.erro = Some(erro.texto);
                        this.senha.update(cx, |c, cx| c.por("", cx));
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
}

impl Render for TelaDeEntrar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rotulo = |texto: &'static str| {
            div()
                .mt(px(16.))
                .mb(px(6.))
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(tema::TEXTO))
                .child(texto)
        };
        div().flex().flex_1().items_center().justify_center().child(
            div()
                .flex()
                .flex_col()
                .w(px(380.))
                .p(px(28.))
                .rounded(px(14.))
                .bg(rgb(tema::CAIXA))
                .border_1()
                .border_color(rgb(tema::REALCE))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(14.))
                        .child(img(self.logo.clone()).size(px(52.)))
                        .child(
                            div()
                                .child(
                                    div()
                                        .text_size(px(24.))
                                        .line_height(px(28.))
                                        .font_weight(FontWeight::EXTRA_BOLD)
                                        .text_color(rgb(tema::TEXTO_FORTE))
                                        .child("SAGA FORCE"),
                                )
                                .child(
                                    div()
                                        .text_size(px(14.))
                                        .text_color(rgb(tema::TEXTO_APAGADO))
                                        .child("Entre com a sua conta da Saga."),
                                ),
                        ),
                )
                .child(rotulo("Apelido").mt(px(24.)))
                .child(self.apelido.clone())
                .child(rotulo("Senha"))
                .child(self.senha.clone())
                .children(self.erro.clone().map(|e| recado(e).mt(px(16.))))
                .child(
                    botao(
                        "entrar",
                        Tom::Principal,
                        None,
                        if self.entrando.is_some() {
                            "Entrando…"
                        } else {
                            "Entrar"
                        },
                    )
                    .w_full()
                    .mt(px(20.))
                    .on_click(cx.listener(|this, _, _, cx| this.entrar(cx))),
                ),
        )
    }
}
