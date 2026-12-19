//! O atalho que vale com o jogo na frente.

use super::{Folha, folha::*};
use crate::{comum::Comum, pecas::explica};
use gpui::{
    Context, Div, FocusHandle, KeystrokeEvent, Subscription, Window, div, prelude::*, px, rgb,
};
use nucleo::{
    sobreposta::{Apoio, atalho, como_se_le},
    tema,
};

pub struct Atalhos {
    comum: Comum,
    foco: FocusHandle,
    /// Existe enquanto o campo espera as teclas, e fica com todas elas.
    ouvindo: Option<[Subscription; 2]>,
    /// O que se apertou e já é de outro programa.
    recusado: Option<String>,
    _ouve: Subscription,
}

impl Atalhos {
    pub fn nova(comum: Comum, cx: &mut Context<Self>) -> Self {
        Self {
            _ouve: cx.observe(&comum.dados, |_, _, cx| cx.notify()),
            comum,
            foco: cx.focus_handle().tab_stop(true),
            ouvindo: None,
            recusado: None,
        }
    }

    fn ouvir(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.recusado = None;
        self.foco.focus(window, cx);
        let (este, foco) = (cx.weak_entity(), self.foco.clone());
        let ouve = cx.intercept_keystrokes(move |e, window, cx| {
            if foco.is_focused(window) {
                cx.stop_propagation();
                let _ = este.update(cx, |this, cx| this.teclou(e, cx));
            }
        });
        let saiu = cx.on_blur(&self.foco, window, |this, _, cx| this.parar(cx));
        self.ouvindo = Some([ouve, saiu]);
        cx.notify();
    }

    fn parar(&mut self, cx: &mut Context<Self>) {
        self.ouvindo = None;
        cx.notify();
    }

    fn teclou(&mut self, e: &KeystrokeEvent, cx: &mut Context<Self>) {
        let (tecla, apoio) = (&e.keystroke.key, &e.keystroke.modifiers);
        if tecla == "escape" {
            return self.parar(cx);
        }
        let apoio = Apoio {
            control: apoio.control,
            alt: apoio.alt,
            shift: apoio.shift,
            sistema: apoio.platform,
        };
        // Ainda falta tecla: continua ouvindo.
        let Some(novo) = atalho(apoio, tecla) else {
            return;
        };
        let comum = self.comum.clone();
        let sobreposta = comum.sobreposta.clone();
        let valeu = sobreposta.update(cx, |s, cx| s.trocar_atalho(&comum, &novo, cx));
        self.recusado = (!valeu).then_some(novo);
        self.parar(cx);
    }

    fn campo(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let ouvindo = self.ouvindo.is_some();
        let vale = &self.comum.dados.read(cx).ajustes().atalho_da_live;
        let (borda, cor) = if ouvindo {
            (tema::ACENTO, tema::ACENTO_TEXTO)
        } else {
            (tema::BORDA, tema::TEXTO_FORTE)
        };
        div()
            .id("atalho-da-live")
            .track_focus(&self.foco)
            .w_full()
            .max_w(px(420.))
            .px(px(12.))
            .py(px(10.))
            .rounded(px(8.))
            .border_1()
            .border_color(rgb(borda))
            .bg(rgb(tema::FUNDO))
            .text_size(px(14.))
            .text_color(rgb(cor))
            .cursor_pointer()
            .when(!ouvindo, |d| {
                d.hover(|s| s.border_color(rgb(tema::TEXTO_APAGADO)))
                    .focus_visible(|s| s.border_color(rgb(tema::FOCO)))
            })
            .child(if ouvindo {
                "aperte a combinação…".to_owned()
            } else {
                como_se_le(vale)
            })
            .on_click(cx.listener(|this, _, window, cx| this.ouvir(window, cx)))
    }
}

impl Folha for Atalhos {}

impl Render for Atalhos {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let recusado = self.recusado.as_ref().map(|r| {
            format!(
                "{} já é de outro programa — continua valendo o de cima.",
                como_se_le(r)
            )
        });
        folha(
            "Atalhos",
            "Atalhos do sistema inteiro: funcionam com o jogo na frente.",
        )
        .child(
            primeira(secao("A live por cima do jogo")).child(div().flex().flex_col().gap(px(16.))
                .child(paragrafo(
                    "Assistindo a uma transmissão, o botão do quadrado com a seta manda a imagem \
                     para fora da Saga, numa janela que fica acima de tudo: dá para jogar e \
                     assistir na mesma tela. O som continua saindo pela Saga.",
                ))
                .child(com_nome("Atalho para travar e destravar", self.campo(cx)))
                .children(recusado.map(|r| aviso(r, tema::AMBAR).mb_0()))
                .child(paragrafo(
                    "Travada, a janela é só de olhar: o clique, a mira e o teclado vão todos para \
                     o jogo. Destravada, dá para arrastá-la, esticá-la pelas quinas e mexer no som \
                     dela. O atalho é do sistema inteiro, então funciona com o jogo na frente.",
                ))),
        )
    }
}

fn paragrafo(texto: &'static str) -> Div {
    explica(texto).line_height(px(19.))
}
