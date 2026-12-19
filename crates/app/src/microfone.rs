//! O microfone visto por quem usa: o medidor com o corte, e o cartão que abre no botão direito.

use crate::{
    comum::Comum,
    config::Pagina,
    pecas::{FORTE, PRETO, explica},
    regua::{Mexeu, Regua},
};
use call::Medida;
use gpui::{
    App, Context, Entity, Pixels, Point, SharedString, Subscription, Task, Window, div, prelude::*,
    px, rgb, rgba,
};
use nucleo::{
    som::{AjustesDoMicrofone, Supressao},
    tema,
};
use som::{db_do_porcento, porcento_do_db};

pub struct Opcao {
    pub qual: Supressao,
    pub nome: &'static str,
    pub curta: &'static str,
    pub longa: &'static str,
}

/// Da mais leve à mais forte.
pub const OPCOES: [Opcao; 3] = [
    Opcao {
        qual: Supressao::Desligada,
        nome: "Desligada",
        curta: "Como o microfone captou",
        longa: "O som sai como o microfone captou.",
    },
    Opcao {
        qual: Supressao::Padrao,
        nome: "Padrão",
        curta: "Só chiado constante",
        longa: "Tira chiado constante, mas deixa passar TV e conversa ao fundo.",
    },
    Opcao {
        qual: Supressao::Forte,
        nome: "Forte",
        curta: "Filtra ventilador, chiado e zumbido",
        longa: "Filtra o que não é voz — ventilador, chiado, zumbido. Teclado e TV ao fundo quase \
                não mudam com ela: quem os tira é a sensibilidade, nas suas pausas. Gasta um pouco \
                mais do computador.",
    },
];

impl Comum {
    /// Muda um ajuste do microfone, que já vale na call.
    pub fn mudar_microfone(&self, muda: impl FnOnce(&mut AjustesDoMicrofone), cx: &mut App) {
        self.dados.update(cx, |d, cx| {
            muda(&mut d.ajustar(cx).microfone);
            cx.notify();
        });
    }

    /// O cartão de ruído e sensibilidade, onde o mouse está.
    pub fn ajustar_microfone(&self, onde: Point<Pixels>, window: &mut Window, cx: &mut App) {
        let cartao = cx.new(|cx| Cartao::novo(self.clone(), cx));
        self.camadas
            .update(cx, |c, cx| c.abrir_cartao(onde, cartao, window, cx));
    }
}

/// O quanto o microfone ouve agora, com a bolinha do corte por cima. Enquanto existe, o microfone
/// fica ligado, mesmo fora da call.
pub struct Medidor {
    compacto: bool,
    regua: Entity<Regua>,
    medida: Option<Medida>,
    _ouve: Subscription,
    _chega: Task<()>,
}

impl Medidor {
    pub fn novo(comum: &Comum, compacto: bool, cx: &mut Context<Self>) -> Self {
        let corte = comum.dados.read(cx).ajustes().microfone.corte;
        let regua = cx.new(|cx| Regua::do_microfone(porcento_do_db(corte), cx));
        let muda = comum.clone();
        let ouve = cx.subscribe(&regua, move |_, _, Mexeu(v), cx| {
            let corte = db_do_porcento(*v);
            muda.mudar_microfone(|m| m.corte = corte, cx);
        });
        let mut medida = comum.chamada.read(cx).call.medida();
        comum.chamada.update(cx, |c, _| c.medir(true));
        let solta = comum.chamada.clone();
        cx.on_release(move |_, cx| solta.update(cx, |c, _| c.medir(false)))
            .detach();
        let chega = cx.spawn(async move |this, cx| {
            while medida.changed().await.is_ok() {
                let nova = *medida.borrow_and_update();
                if this.update(cx, |this, cx| this.chegou(nova, cx)).is_err() {
                    break;
                }
            }
        });
        Self {
            compacto,
            regua,
            medida: None,
            _ouve: ouve,
            _chega: chega,
        }
    }

    pub fn chegou(&mut self, medida: Option<Medida>, cx: &mut Context<Self>) {
        let passando = |m: &Option<Medida>| m.map(|m| m.passando);
        if passando(&self.medida) != passando(&medida) {
            cx.notify();
        }
        self.medida = medida;
        let nivel = medida.map_or(0., |m| porcento_do_db(m.nivel));
        self.regua.update(cx, |r, cx| r.ouvir(nivel, cx));
    }
}

impl Render for Medidor {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let compacto = self.compacto;
        let selo = self.medida.map(|m| {
            let (cor, bolinha, diz) = match (m.passando, compacto) {
                (true, true) => (tema::VERDE_TEXTO, tema::VERDE_TEXTO, "passando"),
                (true, false) => (
                    tema::VERDE_TEXTO,
                    tema::VERDE_TEXTO,
                    "sua voz está passando",
                ),
                (false, true) => (tema::TEXTO_APAGADO, tema::BORDA, "em silêncio"),
                (false, false) => (tema::TEXTO_APAGADO, tema::BORDA, "em silêncio para a call"),
            };
            div()
                .flex()
                .items_center()
                .gap(px(5.))
                .text_size(px(11.5))
                .font_weight(FORTE)
                .text_color(rgb(cor))
                .child(div().size(px(7.)).rounded_full().bg(rgb(bolinha)))
                .child(diz)
        });
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .w_full()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.))
                    .child(if compacto {
                        rotulo_do_cartao("Sensibilidade")
                    } else {
                        div()
                            .text_size(px(14.))
                            .font_weight(FORTE)
                            .text_color(rgb(tema::TEXTO_FORTE))
                            .child("Sensibilidade")
                    })
                    .children(selo),
            )
            .child(div().flex().child(self.regua.clone()))
    }
}

fn rotulo_do_cartao(texto: &'static str) -> gpui::Div {
    div()
        .text_size(px(11.))
        .font_weight(PRETO)
        .text_color(rgb(tema::TEXTO_APAGADO))
        .child(texto.to_uppercase())
}

struct Cartao {
    comum: Comum,
    medidor: Entity<Medidor>,
    _ouve: Subscription,
}

impl Cartao {
    fn novo(comum: Comum, cx: &mut Context<Self>) -> Self {
        Self {
            medidor: cx.new(|cx| Medidor::novo(&comum, true, cx)),
            _ouve: cx.observe(&comum.dados, |_, _, cx| cx.notify()),
            comum,
        }
    }
}

impl Render for Cartao {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let atual = self.comum.dados.read(cx).ajustes().microfone.supressao;
        let risco = || div().h(px(1.)).mx(px(4.)).my(px(4.)).bg(rgb(tema::BORDA));
        let opcoes = OPCOES.iter().rev().map(|o| {
            let (qual, escolhida) = (o.qual, o.qual == atual);
            div()
                .id(SharedString::from(o.nome))
                .flex()
                .gap(px(10.))
                .px(px(10.))
                .py(px(7.))
                .rounded(px(6.))
                .cursor_pointer()
                .tab_index(0)
                .hover(|s| s.bg(rgb(tema::REALCE)))
                .focus_visible(|s| s.bg(rgb(tema::REALCE)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.comum.mudar_microfone(|m| m.supressao = qual, cx);
                }))
                .child(
                    div()
                        .flex_none()
                        .size(px(14.))
                        .mt(px(3.))
                        .rounded_full()
                        .map(|d| {
                            if escolhida {
                                d.border_4()
                                    .border_color(rgb(tema::ACENTO))
                                    .bg(rgb(0xffffff))
                            } else {
                                d.border_2().border_color(rgb(tema::BORDA))
                            }
                        }),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(14.))
                                .font_weight(FORTE)
                                .text_color(rgb(tema::TEXTO_FORTE))
                                .child(o.nome),
                        )
                        .child(explica(o.curta).text_size(px(12.5))),
                )
        });
        div()
            .flex()
            .flex_col()
            .w(px(280.))
            .p(px(6.))
            .rounded(px(10.))
            .bg(rgb(tema::CAIXA))
            .border_1()
            .border_color(rgb(tema::BORDA))
            .shadow_lg()
            .child(
                div()
                    .px(px(10.))
                    .pt(px(6.))
                    .pb(px(2.))
                    .child(rotulo_do_cartao("Supressão de ruído")),
            )
            .children(opcoes)
            .child(risco())
            .child(
                div()
                    .px(px(10.))
                    .pt(px(6.))
                    .pb(px(8.))
                    .child(self.medidor.clone()),
            )
            .child(risco())
            .child(
                div()
                    .id("mais-ajustes")
                    .px(px(10.))
                    .py(px(8.))
                    .rounded(px(6.))
                    .text_size(px(13.))
                    .text_color(rgb(tema::TEXTO_APAGADO))
                    .cursor_pointer()
                    .tab_index(0)
                    .hover(|s| s.bg(rgba(0xffffff0d)).text_color(rgb(tema::TEXTO)))
                    .on_click(cx.listener(|this, _, window, cx| {
                        let comum = this.comum.clone();
                        window.defer(cx, move |window, cx| {
                            comum.fechar(window, cx);
                            comum.abrir_config(Pagina::Voz, window, cx);
                        });
                    }))
                    .child("Mais ajustes em Sua conta"),
            )
    }
}
