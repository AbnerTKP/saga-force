//! O cartão de escolher o que transmitir: a tela ou janela, a qualidade e o som.

use crate::{
    casa::Casa,
    icones::{self, icone},
    pecas::{Tom, botao, rotulo},
};
use call::{Fonte, TipoDeFonte};
use gpui::{
    AnyElement, Context, Div, ElementId, FocusHandle, FontWeight, KeyDownEvent, Stateful, Task,
    div, prelude::*, px, rgb, rgba,
};
use nucleo::{qualidade::Qualidade, tema};

pub struct Escolha {
    /// `None` enquanto se procura.
    pub fontes: Option<Vec<Fonte>>,
    escolhida: usize,
    qualidade: Qualidade,
    som: bool,
    foco: FocusHandle,
    _procura: Option<Task<()>>,
}

impl Escolha {
    pub fn nova(berserk: bool, foco: FocusHandle, procura: Option<Task<()>>) -> Self {
        Self {
            fontes: None,
            escolhida: 0,
            qualidade: if berserk {
                Qualidade::P1080Q30
            } else {
                Qualidade::P720Q30
            },
            som: true,
            foco,
            _procura: procura,
        }
    }

    pub fn desenhar(&self, berserk: bool, cx: &Context<Casa>) -> impl IntoElement {
        let telas = self.linhas(TipoDeFonte::Tela, cx);
        let janelas = self.linhas(TipoDeFonte::Janela, cx);
        let achou = !telas.is_empty() || !janelas.is_empty();
        let procurando = self.fontes.is_none();

        div()
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x000000a6))
            .child(
                div()
                    .track_focus(&self.foco)
                    .on_key_down(cx.listener(|casa, e: &KeyDownEvent, _, cx| {
                        if e.keystroke.key == "escape" {
                            fechar(casa, cx);
                        }
                    }))
                    .flex()
                    .flex_col()
                    .w(px(520.))
                    .max_h(px(560.))
                    .p(px(24.))
                    .rounded(px(14.))
                    .bg(rgb(tema::CAIXA))
                    .border_1()
                    .border_color(rgb(tema::BORDA))
                    .child(
                        div()
                            .flex_none()
                            .text_size(px(20.))
                            .font_weight(FontWeight::EXTRA_BOLD)
                            .text_color(rgb(tema::TEXTO_FORTE))
                            .child("O que você quer mostrar?"),
                    )
                    .child(
                        div()
                            .id("fontes")
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_h(px(120.))
                            .mt(px(16.))
                            .gap(px(4.))
                            .overflow_y_scroll()
                            .when(procurando, |d| d.child("Procurando telas e janelas…"))
                            .when(!procurando && !achou, |d| {
                                d.child("Não achei nenhuma tela para transmitir.")
                            })
                            .when(!telas.is_empty(), |d| {
                                d.child(rotulo("TELAS").pb(px(4.))).children(telas)
                            })
                            .when(!janelas.is_empty(), |d| {
                                d.child(rotulo("JANELAS").pt(px(10.)).pb(px(4.)))
                                    .children(janelas)
                            }),
                    )
                    .child(rotulo("QUALIDADE").flex_none().mt(px(18.)).mb(px(8.)))
                    .child(self.qualidades(berserk, cx))
                    .child(
                        opcao("com-som", false)
                            .mt(px(10.))
                            .child(caixinha(self.som))
                            .child("Mandar também o som do computador")
                            .on_click(mudar(cx, |e| e.som = !e.som)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .justify_end()
                            .gap(px(10.))
                            .mt(px(20.))
                            .child(
                                botao("cancelar", Tom::Comum, None, "Cancelar")
                                    .on_click(cx.listener(|casa, _, _, cx| fechar(casa, cx))),
                            )
                            .when(achou, |d| {
                                d.child(
                                    botao(
                                        "transmitir",
                                        Tom::Principal,
                                        Some(icones::TELA),
                                        "Transmitir",
                                    )
                                    .on_click(cx.listener(|casa, _, _, cx| transmitir(casa, cx))),
                                )
                            }),
                    ),
            )
    }

    fn linhas(&self, tipo: TipoDeFonte, cx: &Context<Casa>) -> Vec<AnyElement> {
        self.fontes
            .iter()
            .flatten()
            .enumerate()
            .filter(|(_, f)| f.tipo == tipo)
            .map(|(i, f)| {
                opcao(("fonte", i), self.escolhida == i)
                    .w_full()
                    .child(icone(icones::TELA, 16.).text_color(rgb(tema::TEXTO_APAGADO)))
                    .child(div().flex_1().truncate().child(f.titulo.clone()))
                    .on_click(mudar(cx, move |e| e.escolhida = i))
                    .into_any_element()
            })
            .collect()
    }

    fn qualidades(&self, berserk: bool, cx: &Context<Casa>) -> impl IntoElement {
        let disponiveis = Qualidade::disponiveis(berserk).iter().enumerate();
        div()
            .flex()
            .flex_none()
            .gap(px(6.))
            .children(disponiveis.map(|(i, &q)| {
                opcao(("qualidade", i), self.qualidade == q)
                    .flex_1()
                    .justify_center()
                    .child(q.nome())
                    .on_click(mudar(cx, move |e| e.qualidade = q))
            }))
    }

    #[cfg(feature = "foto")]
    pub fn de_mentira(cx: &Context<Casa>) -> Self {
        let fonte = |tipo, id, titulo: &str| Fonte {
            tipo,
            id,
            titulo: titulo.into(),
        };
        Self {
            fontes: Some(vec![
                fonte(TipoDeFonte::Tela, 0, "Tela 1"),
                fonte(TipoDeFonte::Tela, 1, "Tela 2"),
                fonte(TipoDeFonte::Janela, 2, "Um jogo"),
                fonte(
                    TipoDeFonte::Janela,
                    3,
                    "Um navegador com um título que não acaba nunca, como todo título de navegador",
                ),
                fonte(TipoDeFonte::Janela, 4, "Um editor"),
            ]),
            ..Self::nova(true, cx.focus_handle(), None)
        }
    }
}

type Clique = Box<dyn Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App)>;

fn mudar(cx: &Context<Casa>, muda: impl Fn(&mut Escolha) + 'static) -> Clique {
    Box::new(cx.listener(move |casa, _, _, cx| {
        if let Some(escolha) = &mut casa.escolha {
            muda(escolha);
        }
        cx.notify();
    }))
}

fn fechar(casa: &mut Casa, cx: &mut Context<Casa>) {
    casa.escolha = None;
    cx.notify();
}

fn transmitir(casa: &mut Casa, cx: &mut Context<Casa>) {
    if let Some(e) = casa.escolha.take()
        && let Some(fonte) = e.fontes.into_iter().flatten().nth(e.escolhida)
    {
        casa.call.transmitir(fonte, e.qualidade, e.som);
    }
    cx.notify();
}

fn opcao(id: impl Into<ElementId>, escolhida: bool) -> Stateful<Div> {
    let (borda, fundo, cor) = if escolhida {
        (tema::ACENTO, tema::REALCE, tema::TEXTO_FORTE)
    } else {
        (tema::REALCE, tema::CAIXA, tema::TEXTO)
    };
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(10.))
        .h(px(40.))
        .px(px(12.))
        .rounded(px(8.))
        .border_2()
        .border_color(rgb(borda))
        .bg(rgb(fundo))
        .text_size(px(14.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(cor))
        .cursor_pointer()
        .tab_index(0)
        .hover(|s| s.bg(rgb(tema::REALCE)))
        .focus_visible(|s| s.border_color(rgb(tema::FOCO)))
}

fn caixinha(marcada: bool) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(18.))
        .rounded(px(5.))
        .border_2()
        .border_color(rgb(if marcada {
            tema::BOTAO
        } else {
            tema::TEXTO_APAGADO
        }))
        .when(marcada, |d| {
            d.bg(rgb(tema::BOTAO))
                .child(icone(icones::CERTO, 12.).text_color(rgb(0xffffff)))
        })
}
