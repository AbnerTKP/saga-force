//! A coluna da esquerda: as conversas, os servidores e a porta de entrar em outro.

use crate::{
    comum::Comum,
    dialogos,
    icones::{self, icone},
    pecas::{NEGRITO, contagem, dica, quadro_do_servidor},
    viva::viva,
};
use gpui::{
    ClickEvent, Context, Div, ElementId, MouseButton, MouseDownEvent, Pixels, Point, Stateful,
    Window, div, prelude::*, px, rgb,
};
use nucleo::{protocolo::Servidor, tema};

const QUADRO: f32 = 42.;

pub struct Trilha {
    comum: Comum,
    /// O menu de um servidor que ainda está chegando, e onde abri-lo. O que se pode fazer lá é o cargo
    /// de lá que diz.
    espera: Option<(i64, Point<Pixels>)>,
}

impl Trilha {
    pub fn nova(comum: Comum, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe_in(&comum.dados, window, |this, _, window, cx| {
            this.abrir_o_menu(window, cx);
            cx.notify();
        })
        .detach();
        cx.observe(&comum.chamada, |_, _, cx| cx.notify()).detach();
        Self {
            comum,
            espera: None,
        }
    }

    fn abrir_o_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dados = self.comum.dados.read(cx);
        let (aberto, chegou) = (dados.servidor.grupo(), dados.grupo.servidor.id);
        // Outro servidor no meio da espera: o menu pedido já não é o de ninguém.
        self.espera.take_if(|(id, _)| aberto != Some(*id));
        if let Some((_, onde)) = self.espera.take_if(|(id, _)| chegou == *id) {
            self.comum.menu_do_servidor(onde, window, cx);
        }
    }

    fn servidor(
        &self,
        s: &Servidor,
        atual: bool,
        com_voz: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let id = s.id;
        let linha = quadrado(("servidor", id as u64))
            .hover(|s| s)
            .tooltip(dica(format!(
                "{} — botão direito para o menu e as configurações",
                s.nome
            )))
            .when(atual, |d| d.child(marca_do_atual()))
            .child(quadro_do_servidor(
                s,
                QUADRO,
                if atual { 12. } else { 8. },
                cx,
            ))
            .when(com_voz, |d| d.child(voz_aqui()))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.comum
                    .dados
                    .update(cx, |d, cx| d.trocar_servidor(id, cx));
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    this.comum
                        .dados
                        .update(cx, |d, cx| d.trocar_servidor(id, cx));
                    this.espera = Some((id, e.position));
                    this.abrir_o_menu(window, cx);
                }),
            );
        viva(("vivo", id as u64), linha)
    }
}

fn quadrado(id: impl Into<ElementId>) -> Stateful<Div> {
    div()
        .id(id)
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(QUADRO))
        .cursor_pointer()
        .tab_index(0)
        .focus_visible(|s| s.opacity(0.7))
}

fn marca_do_atual() -> Div {
    div()
        .absolute()
        .left(px(-9.))
        .top(px(7.))
        .w(px(3.))
        .h(px(28.))
        .rounded_r(px(3.))
        .bg(rgb(tema::ACENTO_TEXTO))
}

fn voz_aqui() -> Div {
    div()
        .absolute()
        .left(px(-4.))
        .bottom(px(-4.))
        .flex()
        .items_center()
        .justify_center()
        .size(px(18.))
        .rounded_full()
        .border_2()
        .border_color(rgb(tema::FUNDO))
        .bg(rgb(tema::BOTAO))
        .child(icone(icones::ALTO_FALANTE, 9.).text_color(rgb(0xffffff)))
}

/// Os quadrados que fazem alguma coisa em vez de abrir um servidor.
fn acao(id: &'static str, diz: &'static str) -> Stateful<Div> {
    quadrado(id)
        .rounded(px(8.))
        .border_1()
        .border_dashed()
        .border_color(rgb(tema::BORDA))
        .text_color(rgb(tema::TEXTO_APAGADO))
        .text_size(px(20.))
        .font_weight(NEGRITO)
        .hover(|s| {
            s.border_color(rgb(tema::ACENTO))
                .text_color(rgb(tema::ACENTO_TEXTO))
        })
        .tooltip(dica(diz))
}

impl Render for Trilha {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dados = self.comum.dados.read(cx);
        let em_conversas = dados.em_conversas();
        let atual = dados.servidor.grupo();
        let da_voz = self.comum.chamada.read(cx).sala.as_ref();
        let da_voz = da_voz.map(|s| s.servidor);
        let novas: i64 = dados.conversas.iter().map(|c| c.nao_lidas).sum();
        let aviso = novas + dados.resumo.pedidos;
        let administra = dados.sessao.eu.dono_da_saga;
        let servidores: Vec<_> = dados
            .sessao
            .servidores
            .iter()
            .map(|s| {
                let aberto = !em_conversas && atual == Some(s.id);
                self.servidor(s, aberto, da_voz == Some(s.id), cx)
                    .into_any_element()
            })
            .collect();
        div()
            .id("trilha")
            .flex()
            .flex_col()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .w(px(60.))
            .h_full()
            .py(px(10.))
            .bg(rgb(tema::FUNDO))
            .border_r_1()
            .border_color(rgb(tema::REALCE))
            .overflow_y_scroll()
            .child(
                quadrado("conversas")
                    .rounded(px(12.))
                    .bg(rgb(tema::REALCE))
                    .hover(|s| s.bg(rgb(tema::BORDA)))
                    .when(em_conversas, |d| {
                        d.bg(rgb(tema::ERRO_FUNDO)).child(marca_do_atual())
                    })
                    .tooltip(dica("Suas conversas e seus amigos"))
                    .child(icone(icones::TEXTO, 22.).text_color(rgb(tema::ACENTO_TEXTO)))
                    .when(!em_conversas && aviso > 0, |d| {
                        d.child(contagem(aviso, true).absolute().top(px(-4.)).right(px(-4.)))
                    })
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.comum.dados.update(cx, |d, cx| d.abrir_conversas(cx));
                    })),
            )
            .child(
                div()
                    .flex_none()
                    .w(px(22.))
                    .h(px(2.))
                    .my(px(3.))
                    .rounded(px(1.))
                    .bg(rgb(tema::BORDA)),
            )
            .children(servidores)
            .child(
                acao("outro", "Entrar com um convite ou criar um servidor")
                    .child("+")
                    .on_click(cx.listener(|this, _, window, cx| {
                        dialogos::novo_servidor(&this.comum, false, window, cx);
                    })),
            )
            .when(administra, |d| {
                d.child(
                    acao(
                        "administrar",
                        "Administração da Saga: servidores, contas e relatos",
                    )
                    .child(icone(icones::GRADE, 18.).text_color(rgb(tema::TEXTO_APAGADO)))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.comum.administrar(window, cx);
                    })),
                )
            })
    }
}
