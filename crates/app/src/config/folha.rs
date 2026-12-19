//! As peças das páginas de configuração: a página, a seção, a linha, a chave e o seletor.

use crate::{
    comum::Comum,
    icones::{self, icone},
    menu::{Fazer, Menu},
    pecas::{FORTE, NEGRITO, TENUE, Tom, botao, explica, rotulo},
};
use gpui::{
    App, Bounds, ClickEvent, Div, ElementId, IntoElement, Pixels, RenderOnce, SharedString,
    Stateful, Window, canvas, div, point, prelude::*, px, rgb, rgba,
};
use nucleo::tema::{self, Cor};
use std::rc::Rc;

/// O título da página, o que ela faz e as seções embaixo.
pub fn folha(titulo: &'static str, descricao: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .flex_col()
        .w_full()
        .max_w(px(720.))
        .child(
            div()
                .text_size(px(22.))
                .line_height(px(27.))
                .font_weight(NEGRITO)
                .text_color(rgb(tema::TEXTO_FORTE))
                .child(titulo),
        )
        .child(
            div()
                .mt(px(4.))
                .mb(px(24.))
                .text_size(px(14.))
                .line_height(px(20.))
                .text_color(rgb(tema::TEXTO_APAGADO))
                .child(descricao.into()),
        )
}

/// Um assunto da página. Entre um e outro vai um risco; a primeira usa [`primeira`].
pub fn secao(titulo: &str) -> Div {
    div()
        .flex()
        .flex_col()
        .py(px(20.))
        .border_t_1()
        .border_color(rgb(tema::REALCE))
        .when(!titulo.is_empty(), |d| {
            d.child(rotulo(titulo.to_uppercase()).mb(px(12.)))
        })
}

pub fn primeira(secao: Div) -> Div {
    secao.border_t_0().pt_0()
}

/// O nome de uma coisa, o que ela faz e, na direita, o controle.
pub fn linha(nome: impl IntoElement, texto: impl Into<SharedString>) -> Div {
    let texto = texto.into();
    div().flex().items_center().gap(px(16.)).py(px(12.)).child(
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(px(2.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .text_size(px(14.))
                    .font_weight(FORTE)
                    .text_color(rgb(tema::TEXTO_FORTE))
                    .child(nome),
            )
            .when(!texto.is_empty(), |d| d.child(explica(texto))),
    )
}

/// Várias linhas, com um risco entre elas.
pub fn linhas(quais: impl IntoIterator<Item = impl IntoElement>) -> Div {
    let quais = quais.into_iter().enumerate().map(|(i, linha)| {
        div()
            .when(i > 0, |d| d.border_t_1().border_color(rgb(tema::REALCE)))
            .child(linha)
    });
    div().flex().flex_col().children(quais)
}

/// Um campo com o nome em cima.
pub fn com_nome(nome: impl Into<SharedString>, campo: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .min_w_0()
        .child(
            div()
                .text_size(px(14.))
                .font_weight(FORTE)
                .text_color(rgb(tema::TEXTO_FORTE))
                .child(nome.into()),
        )
        .child(campo)
}

/// O campo e os botões dele, lado a lado.
pub fn lado_a_lado(campo: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(div().flex_1().min_w_0().child(campo))
}

/// O botão das páginas. Quem não pode apertar o vê apagado.
pub fn apertar(
    id: impl Into<ElementId>,
    tom: Tom,
    texto: impl Into<SharedString>,
    pode: bool,
    ao: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let b = botao(id, tom, None, texto)
        .h(px(36.))
        .px(px(16.))
        .rounded(px(8.))
        .font_weight(FORTE);
    if pode {
        b.on_click(ao)
    } else {
        b.opacity(0.45).cursor_default()
    }
}

/// O mesmo, do tamanho que cabe numa linha.
pub fn miudo(b: Stateful<Div>) -> Stateful<Div> {
    b.h(px(28.)).px(px(12.)).rounded(px(6.)).text_size(px(13.))
}

/// Liga e desliga.
pub fn chave(
    id: impl Into<ElementId>,
    ligada: bool,
    pode: bool,
    ao: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let (fundo, borda, bola) = if ligada {
        (tema::BOTAO, tema::BOTAO, 0xffffff)
    } else {
        (tema::REALCE, 0x5a4c4d, tema::TEXTO_APAGADO)
    };
    div()
        .id(id)
        .flex_none()
        .relative()
        .w(px(36.))
        .h(px(20.))
        .rounded(px(10.))
        .border_1()
        .border_color(rgb(borda))
        .bg(rgb(fundo))
        .child(
            div()
                .absolute()
                .top(px(2.))
                .left(px(if ligada { 18. } else { 2. }))
                .size(px(14.))
                .rounded_full()
                .bg(rgb(bola)),
        )
        .map(|d| {
            if pode {
                d.cursor_pointer()
                    .tab_index(0)
                    .focus_visible(|s| s.border_color(rgb(tema::FOCO)))
                    .on_click(move |_, window, cx| ao(!ligada, window, cx))
            } else {
                d.opacity(0.45)
            }
        })
}

type Opcoes = Rc<dyn Fn(&mut App) -> Vec<Fazer>>;

/// Uma escolha entre várias: mostra a de agora e abre as outras embaixo.
#[derive(IntoElement)]
pub struct Seletor {
    id: ElementId,
    comum: Comum,
    texto: SharedString,
    largura: Option<f32>,
    cor: Option<Cor>,
    parado: bool,
    opcoes: Opcoes,
}

impl Seletor {
    pub fn novo(
        id: impl Into<ElementId>,
        comum: &Comum,
        texto: impl Into<SharedString>,
        opcoes: impl Fn(&mut App) -> Vec<Fazer> + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            comum: comum.clone(),
            texto: texto.into(),
            largura: None,
            cor: None,
            parado: false,
            opcoes: Rc::new(opcoes),
        }
    }

    /// Sem isto, ele ocupa a largura que tiver.
    pub fn largura(mut self, largura: f32) -> Self {
        self.largura = Some(largura);
        self
    }

    pub fn na_cor(mut self, cor: Option<Cor>) -> Self {
        self.cor = cor;
        self
    }

    pub fn parado(mut self, parado: bool) -> Self {
        self.parado = parado;
        self
    }
}

impl RenderOnce for Seletor {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let area = window.use_keyed_state(self.id.clone(), cx, |_, _| Bounds::<Pixels>::default());
        let (comum, opcoes, mede) = (self.comum, self.opcoes, area.clone());
        div()
            .id(self.id)
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.))
            .h(px(36.))
            .pl(px(12.))
            .pr(px(8.))
            .rounded(px(8.))
            .border_1()
            .border_color(rgb(tema::BORDA))
            .bg(rgb(tema::FUNDO))
            .text_size(px(14.))
            .text_color(rgb(self.cor.unwrap_or(tema::TEXTO_FORTE)))
            .map(|d| match self.largura {
                Some(largura) => d.w(px(largura)),
                None => d.w_full(),
            })
            .child(
                canvas(
                    move |onde, _, cx| mede.update(cx, |area, _| *area = onde),
                    |_, (), _, _| (),
                )
                .absolute()
                .inset_0(),
            )
            .child(div().flex_1().min_w_0().truncate().child(self.texto))
            .child(icone(icones::SETA, 18.).text_color(rgb(tema::TEXTO_APAGADO)))
            .map(|d| {
                if self.parado {
                    return d.opacity(0.45);
                }
                d.cursor_pointer()
                    .tab_index(0)
                    .hover(|s| s.border_color(rgb(0x5a4c4d)))
                    .focus_visible(|s| s.border_color(rgb(tema::FOCO)))
                    .on_click(move |_, window, cx| {
                        let area = *area.read(cx);
                        let menu = Menu::novo(f32::from(area.size.width).max(180.));
                        let menu = opcoes(cx).into_iter().fold(menu, Menu::fazer);
                        let onde = point(area.left(), area.bottom() + px(4.));
                        comum.abrir_menu(onde, menu, window, cx);
                    })
            })
    }
}

/// Duas ou três escolhas lado a lado.
pub fn segmentos(id: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .gap(px(2.))
        .p(px(3.))
        .rounded(px(10.))
        .bg(rgb(tema::FUNDO))
}

pub fn segmento(
    id: impl Into<ElementId>,
    texto: &'static str,
    escolhido: bool,
    ao: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_1()
        .items_center()
        .justify_center()
        .h(px(30.))
        .px(px(14.))
        .rounded(px(7.))
        .border_2()
        .border_color(rgba(0))
        .text_size(px(13.))
        .font_weight(FORTE)
        .whitespace_nowrap()
        .cursor_pointer()
        .tab_index(0)
        .text_color(rgb(if escolhido {
            tema::TEXTO_FORTE
        } else {
            tema::TEXTO_APAGADO
        }))
        .when(escolhido, |d| d.bg(rgb(tema::REALCE)))
        .focus_visible(|s| s.border_color(rgb(tema::FOCO)))
        .hover(|s| s.text_color(rgb(tema::TEXTO_FORTE)))
        .on_click(ao)
        .child(texto)
}

/// Uma marca cinza: "você", "neste computador".
pub fn etiqueta(texto: &'static str) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .h(px(18.))
        .px(px(6.))
        .rounded(px(4.))
        .bg(rgb(tema::BORDA))
        .text_color(rgb(tema::TEXTO))
        .text_size(px(10.5))
        .font_weight(NEGRITO)
        .child(texto)
}

/// Um aviso dentro da página. `cor` tinge o cartão inteiro.
pub fn aviso(texto: impl Into<SharedString>, cor: Cor) -> Div {
    div()
        .px(px(12.))
        .py(px(8.))
        .mb(px(12.))
        .rounded(px(8.))
        .border_1()
        .border_color(rgba(cor << 8 | 0x52))
        .bg(rgba(cor << 8 | 0x1a))
        .text_size(px(13.))
        .line_height(px(19.))
        .child(texto.into())
}

/// Onde fica uma coisa que alguém viria procurar aqui.
pub fn ponte(texto: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .mt(px(16.))
        .px(px(12.))
        .py(px(8.))
        .rounded(px(8.))
        .border_1()
        .border_dashed()
        .border_color(rgb(tema::BORDA))
        .child(icone(icones::INFO, 16.).text_color(rgb(tema::TEXTO_APAGADO)))
        .child(explica(texto).flex_1().min_w_0())
}

/// Nada aqui ainda.
pub fn vazio(texto: impl Into<SharedString>) -> Div {
    explica(texto).py(px(16.))
}

/// A lista na esquerda e o que se escolheu nela na direita.
pub fn lista_e_detalhe(largura: f32, lista: impl IntoElement, detalhe: impl IntoElement) -> Div {
    div()
        .flex()
        .items_start()
        .gap(px(24.))
        .child(div().flex_none().w(px(largura)).child(lista))
        .child(div().flex_1().min_w_0().child(detalhe))
}

/// Uma linha da lista da esquerda.
pub fn da_lista(id: impl Into<ElementId>, escolhida: bool) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(8.))
        .w_full()
        .min_h(px(34.))
        .px(px(8.))
        .rounded(px(8.))
        .text_size(px(14.))
        .cursor_pointer()
        .tab_index(0)
        .focus_visible(|s| s.bg(rgb(tema::REALCE)))
        .map(|d| {
            if escolhida {
                d.bg(rgba(TENUE))
                    .text_color(rgb(tema::TEXTO_FORTE))
                    .font_weight(FORTE)
            } else {
                d.hover(|s| s.bg(rgb(tema::REALCE)))
            }
        })
}
