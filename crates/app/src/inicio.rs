//! A tela de quem ainda não está em nenhum servidor.

use crate::{
    comum::Comum,
    dados::Aconteceu,
    dialogos::novo_servidor,
    icones,
    pecas::{NEGRITO, Tom, avatar, botao, botao_de_icone, elo, explica, nome},
};
use gpui::{Context, Image, Window, div, img, prelude::*, px, rgb};
use nucleo::tema;
use std::sync::Arc;

pub struct Inicio {
    comum: Comum,
    logo: Arc<Image>,
}

impl Inicio {
    pub fn novo(comum: Comum, logo: Arc<Image>, cx: &mut Context<Self>) -> Self {
        cx.observe(&comum.dados, |_, _, cx| cx.notify()).detach();
        Self { comum, logo }
    }
}

impl Render for Inicio {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let sessao = &self.comum.dados.read(cx).sessao;
        let eu = &sessao.eu;
        let texto = match &sessao.impedimento {
            Some(motivo) => div()
                .px(px(16.))
                .py(px(12.))
                .rounded(px(10.))
                .bg(gpui::rgba(0xe0a2331a))
                .border_1()
                .border_color(gpui::rgba(0xe0a23352))
                .text_color(rgb(tema::AMBAR))
                .text_size(px(14.))
                .child(motivo.clone()),
            None => explica(
                "Você ainda não está em nenhum servidor. Peça o código de convite a quem já está \
                 dentro — ou crie o seu, com uma sala de voz e uma de texto para começar.",
            )
            .text_size(px(14.5))
            .line_height(px(22.)),
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap(px(12.))
                    .p(px(24.))
                    .text_center()
                    .child(img(self.logo.clone()).size(px(76.)).rounded(px(22.)))
                    .child(
                        div()
                            .mt(px(8.))
                            .text_size(px(27.))
                            .font_weight(NEGRITO)
                            .text_color(rgb(tema::TEXTO_FORTE))
                            .child("Sua Saga começa aqui"),
                    )
                    .child(div().max_w(px(540.)).child(texto))
                    .child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .mt(px(12.))
                            .child(
                                botao("entrar", Tom::Principal, None, "Entrar com um convite")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        novo_servidor(&this.comum, false, window, cx);
                                    })),
                            )
                            .child(
                                botao("criar", Tom::Comum, None, "Criar um servidor").on_click(
                                    cx.listener(|this, _, window, cx| {
                                        novo_servidor(&this.comum, true, window, cx);
                                    }),
                                ),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(12.))
                    .px(px(16.))
                    .py(px(12.))
                    .bg(rgb(tema::FUNDO))
                    .border_t_1()
                    .border_color(rgb(tema::REALCE))
                    .child(avatar(eu, 34., cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(nome(&eu.nome, None, eu.turbo, None).font_weight(NEGRITO))
                            .child(explica(format!("@{}", eu.apelido)).text_size(px(12.5))),
                    )
                    .child(
                        botao_de_icone(
                            "conta",
                            icones::ENGRENAGEM,
                            32.,
                            "Sua conta: perfil, microfone e câmera",
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.comum.abrir_minha_conta(window, cx);
                        })),
                    )
                    .child(
                        elo("sair", "sair da conta").on_click(cx.listener(|this, _, _, cx| {
                            this.comum
                                .dados
                                .update(cx, |_, cx| cx.emit(Aconteceu::QueroSair));
                        })),
                    ),
            )
    }
}
