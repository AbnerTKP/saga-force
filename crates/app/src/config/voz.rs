//! A página de voz e vídeo.

use super::{
    Folha,
    folha::{Seletor, folha, linha, ponte, primeira, secao},
};
use crate::{
    ajustes::Ajustes,
    comum::Comum,
    menu::fazer,
    regua::{Mexeu, Regua},
};
use gpui::{AnyElement, Context, Entity, Subscription, Window, div, prelude::*, px};
use nucleo::qualidade::Qualidade;

pub struct Voz {
    comum: Comum,
    dos_sons: Entity<Regua>,
    da_musica: Entity<Regua>,
    _ouve: [Subscription; 3],
}

/// Uma régua presa num volume dos ajustes.
fn volume(
    comum: &Comum,
    qual: fn(&mut Ajustes) -> &mut f32,
    cx: &mut Context<Voz>,
) -> (Entity<Regua>, Subscription) {
    let mut ajustes = comum.dados.read(cx).ajustes().clone();
    let regua = cx.new(|cx| Regua::nova(*qual(&mut ajustes), cx));
    let ouve = cx.subscribe(&regua, move |this, _, Mexeu(v), cx| {
        this.comum.dados.update(cx, |d, cx| {
            *qual(d.ajustar(cx)) = *v;
            cx.notify();
        });
    });
    (regua, ouve)
}

impl Voz {
    pub fn nova(comum: Comum, _: &mut Window, cx: &mut Context<Self>) -> Self {
        let (dos_sons, um) = volume(&comum, |a| &mut a.volume_dos_sons, cx);
        let (da_musica, outro) = volume(&comum, |a| &mut a.volume_da_musica, cx);
        Self {
            _ouve: [um, outro, cx.observe(&comum.dados, |_, _, cx| cx.notify())],
            comum,
            dos_sons,
            da_musica,
        }
    }

    fn qualidade(&self, cx: &Context<Self>) -> AnyElement {
        let dados = self.comum.dados.read(cx);
        let berserk = dados.sessao.eu.turbo;
        let posso = Qualidade::disponiveis(berserk);
        let atual = dados.ajustes().qualidade.filter(|q| posso.contains(q));
        let atual = atual.unwrap_or(posso[0]);
        let comum = self.comum.clone();
        let seletor = Seletor::novo("qualidade", &self.comum, atual.nome(), move |_| {
            let todas = Qualidade::disponiveis(true).iter();
            todas
                .map(|&q| {
                    let pode = posso.contains(&q);
                    let sobra = if pode { "" } else { " — Berserk" };
                    let comum = comum.clone();
                    fazer(format!("{}{sobra}", q.nome()), move |_, cx| {
                        comum.dados.update(cx, |d, cx| {
                            d.ajustar(cx).qualidade = Some(q);
                            cx.notify();
                        });
                    })
                    .escolhido(q == atual)
                    .parado(!pode)
                })
                .collect()
        })
        .largura(200.);
        let do_berserk = if berserk {
            ""
        } else {
            " 1080p e 60 quadros são do Berserk."
        };
        linha(
            "Qualidade da sua tela",
            format!(
                "Vale a partir da próxima vez que você compartilhar. A 30 quadros a imagem fica \
                 nítida e os quadros é que caem; a 60, os quadros seguem e a imagem perde \
                 nitidez.{do_berserk}"
            ),
        )
        .child(seletor)
        .into_any_element()
    }
}

fn com_regua(nome: &str, texto: &'static str, regua: &Entity<Regua>, cx: &gpui::App) -> AnyElement {
    let por_cento = (regua.read(cx).valor() * 100.).round();
    div()
        .flex()
        .flex_col()
        .child(linha(format!("{nome} · {por_cento}%"), texto).pb(px(8.)))
        .child(div().flex().child(regua.clone()))
        .into_any_element()
}

impl Folha for Voz {}

impl Render for Voz {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dono = self.comum.dados.read(cx).sessao.eu.dono_da_saga;
        folha(
            "Voz e vídeo",
            "Fica guardado neste computador. Em outro, você ajusta de novo.",
        )
        .child(primeira(secao("Compartilhar tela")).child(self.qualidade(cx)))
        .when(dono, |d| {
            d.child(secao("Soundboard").child(com_regua(
                "Volume dos sons",
                "Vale para os sons que você OUVE — os seus e os dos outros — e já na hora. Não \
                 muda o volume com que eles chegam para os outros.",
                &self.dos_sons,
                cx,
            )))
        })
        .child(secao("Bot de música").child(com_regua(
            "Volume da música",
            "Vale para a música que você OUVE na call, e já na hora. Não muda o volume dela para \
             os outros.",
            &self.da_musica,
            cx,
        )))
        .child(ponte(
            "O volume de cada pessoa fica nela mesma: clique ou botão direito sobre o nome.",
        ))
    }
}
