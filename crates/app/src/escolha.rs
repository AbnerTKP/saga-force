//! O cartão de escolher o que transmitir: a tela ou janela, a qualidade e o som.

use crate::{
    comum::Comum,
    icones::{self, icone},
    pecas::{FORTE, Tom, botao, caixa, explica, marcar, pe_da_caixa, rotulo},
};
use call::{Fonte, TipoDeFonte, fontes};
use gpui::{
    AnyElement, App, Context, Div, ElementId, Stateful, Task, Window, div, prelude::*, px, rgb,
};
use nucleo::{qualidade::Qualidade, tema};

struct Escolha {
    comum: Comum,
    berserk: bool,
    /// `None` enquanto se procura.
    fontes: Option<Vec<Fonte>>,
    escolhida: usize,
    qualidade: Qualidade,
    som: bool,
    _procura: Option<Task<()>>,
}

impl Comum {
    pub fn transmitir_ou_parar(&self, window: &mut Window, cx: &mut App) {
        let chamada = self.chamada.read(cx);
        if chamada.estado.transmitindo {
            return chamada.call.parar_de_transmitir();
        }
        if !chamada.dentro() {
            return;
        }
        let vista = cx.new(|cx| {
            let achadas = cx.background_spawn(async { fontes() });
            let procura = cx.spawn(async move |this, cx| {
                let achadas = achadas.await;
                let _ = this.update(cx, |this: &mut Escolha, cx| {
                    this.fontes = Some(achadas);
                    cx.notify();
                });
            });
            Escolha::nova(self.clone(), Some(procura), cx)
        });
        self.abrir_caixa(vista, window, cx);
    }

    #[cfg(feature = "foto")]
    pub fn escolher_de_mentira(&self, window: &mut Window, cx: &mut App) {
        let fonte = |tipo, id, titulo: &str| Fonte {
            tipo,
            id,
            titulo: titulo.into(),
        };
        let vista = cx.new(|cx| Escolha {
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
            ..Escolha::nova(self.clone(), None, cx)
        });
        self.abrir_caixa(vista, window, cx);
    }
}

impl Escolha {
    fn nova(comum: Comum, procura: Option<Task<()>>, cx: &mut Context<Self>) -> Self {
        let berserk = comum.dados.read(cx).eu().turbo;
        let ajustes = comum.dados.read(cx).ajustes();
        let guardada = ajustes.qualidade.filter(|q| {
            let mut pode = Qualidade::disponiveis(berserk).iter();
            pode.any(|p| p == q)
        });
        let som = !ajustes.live_sem_som;
        Self {
            comum,
            berserk,
            fontes: None,
            escolhida: 0,
            qualidade: guardada.unwrap_or(if berserk {
                Qualidade::P1080Q30
            } else {
                Qualidade::P720Q30
            }),
            som,
            _procura: procura,
        }
    }

    fn transmitir(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut achadas = self.fontes.take().into_iter().flatten();
        if let Some(fonte) = achadas.nth(self.escolhida) {
            let (qualidade, som) = (self.qualidade, self.som);
            self.comum.dados.update(cx, |d, cx| {
                let ajustes = d.ajustar(cx);
                ajustes.qualidade = Some(qualidade);
                ajustes.live_sem_som = !som;
            });
            let call = &self.comum.chamada.read(cx).call;
            call.transmitir(fonte, qualidade, som);
        }
        self.comum.clone().fechar(window, cx);
    }

    fn linhas(&self, tipo: TipoDeFonte, cx: &Context<Self>) -> Vec<AnyElement> {
        self.fontes
            .iter()
            .flatten()
            .enumerate()
            .filter(|(_, f)| f.tipo == tipo)
            .map(|(i, f)| {
                opcao(("fonte", i), self.escolhida == i)
                    .w_full()
                    .child(icone(icones::TELA, 16.).text_color(rgb(tema::TEXTO_APAGADO)))
                    .child(div().flex_1().min_w_0().truncate().child(f.titulo.clone()))
                    .on_click(cx.listener(move |this, e: &gpui::ClickEvent, window, cx| {
                        this.escolhida = i;
                        if e.click_count() == 2 {
                            this.transmitir(window, cx);
                        }
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect()
    }
}

impl Render for Escolha {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let telas = self.linhas(TipoDeFonte::Tela, cx);
        let janelas = self.linhas(TipoDeFonte::Janela, cx);
        let achou = !telas.is_empty() || !janelas.is_empty();
        let procurando = self.fontes.is_none();
        let (fecha, cancela) = (self.comum.clone(), self.comum.clone());
        let disponiveis = Qualidade::disponiveis(self.berserk).iter().enumerate();
        caixa("O que você quer mostrar?", 520., move |_, w, cx| {
            fecha.fechar(w, cx);
        })
        .max_h(px(580.))
        .child(
            div()
                .flex()
                .flex_col()
                .min_h_0()
                .px(px(20.))
                .pt(px(12.))
                .pb(px(20.))
                .child(
                    div()
                        .id("fontes")
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h(px(120.))
                        .gap(px(4.))
                        .overflow_y_scroll()
                        .when(procurando, |d| {
                            d.child(explica("Procurando telas e janelas…"))
                        })
                        .when(!procurando && !achou, |d| {
                            d.child(explica("Não achei nenhuma tela para transmitir."))
                        })
                        .when(!telas.is_empty(), |d| {
                            d.child(rotulo("TELAS").pb(px(4.))).children(telas)
                        })
                        .when(!janelas.is_empty(), |d| {
                            d.child(rotulo("JANELAS").pt(px(10.)).pb(px(4.)))
                                .children(janelas)
                        }),
                )
                .child(rotulo("QUALIDADE").flex_none().mt(px(16.)).mb(px(8.)))
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .gap(px(6.))
                        .children(disponiveis.map(|(i, &q)| {
                            opcao(("qualidade", i), self.qualidade == q)
                                .flex_1()
                                .justify_center()
                                .child(q.nome())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.qualidade = q;
                                    cx.notify();
                                }))
                        })),
                )
                .child(
                    marcar("com-som", self.som, "Mandar também o som do computador")
                        .flex_none()
                        .mt(px(10.))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.som = !this.som;
                            cx.notify();
                        })),
                )
                .child(
                    pe_da_caixa()
                        .child(
                            botao("cancelar", Tom::Comum, None, "Cancelar")
                                .on_click(move |_, w, cx| cancela.fechar(w, cx)),
                        )
                        .when(achou, |d| {
                            d.child(
                                botao(
                                    "transmitir",
                                    Tom::Principal,
                                    Some(icones::TELA),
                                    "Transmitir",
                                )
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.transmitir(window, cx)),
                                ),
                            )
                        }),
                ),
        )
    }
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
        .font_weight(FORTE)
        .text_color(rgb(cor))
        .cursor_pointer()
        .tab_index(0)
        .hover(|s| s.bg(rgb(tema::REALCE)))
        .focus_visible(|s| s.border_color(rgb(tema::FOCO)))
}
