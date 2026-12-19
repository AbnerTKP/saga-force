//! A coluna da direita: quem é do servidor, por cargo.

use crate::{
    atividade::icone_do_jogo,
    comum::Comum,
    icones::{self, icone},
    pecas::{FORTE, PRETO, avatar, cabecalho, com_presenca, cor_do_cargo, dica, nome},
    viva::viva,
};
use gpui::{Context, MouseButton, MouseDownEvent, Window, div, prelude::*, px, rgb};
use nucleo::{
    pessoas::{Pessoa, agrupar},
    protocolo::Membro,
    tema,
};

pub struct Membros {
    comum: Comum,
}

impl Membros {
    pub fn novo(comum: Comum, cx: &mut Context<Self>) -> Self {
        cx.observe(&comum.dados, |_, _, cx| cx.notify()).detach();
        Self { comum }
    }

    fn linha(&self, m: &Membro, eu: bool, cx: &Context<Self>) -> impl IntoElement + use<> {
        let status = m.status.as_deref();
        let offline = status == Some("offline");
        let cor = m
            .cargo
            .as_ref()
            .and_then(|c| cor_do_cargo(c.cor.as_deref()));
        let cargo = m.cargo.as_ref().map_or("Sem cargo", |c| &c.nome);
        let jogo = m.atividade.as_ref();
        let mut sobre = format!("{} — {cargo}", m.nome);
        if self.comum.na_voz(&Pessoa::from(m).identidade, cx) {
            sobre += " · na voz agora";
        }
        if let Some(jogo) = jogo {
            sobre += &format!(" · jogando {}", jogo.nome);
        }
        let pessoa = Pessoa::from(m);
        let alvo = pessoa.clone();
        let linha = div()
            .id(("membro", m.id as u64))
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(8.))
            .py(px(7.))
            .rounded(px(8.))
            .cursor_pointer()
            .text_size(px(15.))
            .font_weight(FORTE)
            .text_color(rgb(tema::TEXTO_APAGADO))
            .hover(|s| s.bg(rgb(tema::REALCE)).text_color(rgb(tema::TEXTO)))
            .when(offline, |d| d.opacity(0.45))
            .tooltip(dica(sobre))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.comum.ver_perfil(pessoa.clone(), window, cx);
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    this.comum
                        .menu_da_pessoa(alvo.clone(), e.position, window, cx);
                }),
            )
            .child(com_presenca(avatar(m, 34., cx), status, tema::LATERAL))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(nome(&m.nome, m.id_exibido.as_deref(), m.turbo, cor))
                    .children(jogo.map(|jogo| {
                        div()
                            .truncate()
                            .text_size(px(12.))
                            .text_color(rgb(tema::TEXTO_APAGADO))
                            .child(format!("Jogando {}", jogo.nome))
                    })),
            )
            .when(m.turbo, |d| {
                d.child(icone(icones::BERSERK, 13.).text_color(rgb(tema::ROXO)))
            })
            .children(jogo.map(|jogo| icone_do_jogo(jogo, 20., cx)))
            .when(eu, |d| {
                d.child(
                    div()
                        .flex_none()
                        .text_size(px(12.))
                        .text_color(rgb(tema::TEXTO_APAGADO))
                        .child("você"),
                )
            });
        viva(("vivo", m.id as u64), linha)
    }
}

impl Render for Membros {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dados = self.comum.dados.read(cx);
        let eu = dados.minha_conta();
        let presentes = dados.grupo.membros.iter().filter(|m| !m.banido).count();
        let grupos = agrupar(&dados.grupo.membros, &dados.grupo.cargos);
        let corpo: Vec<_> = grupos
            .iter()
            .enumerate()
            .map(|(i, g)| {
                div()
                    .child(
                        div()
                            .px(px(8.))
                            .pt(px(if i == 0 { 4. } else { 16. }))
                            .pb(px(4.))
                            .truncate()
                            .text_size(px(11.))
                            .font_weight(PRETO)
                            .text_color(rgb(cor_do_cargo(g.cor).unwrap_or(tema::TEXTO_APAGADO)))
                            .child(format!("{} — {}", g.titulo.to_uppercase(), g.gente.len())),
                    )
                    .children(g.gente.iter().map(|m| self.linha(m, m.id == eu, cx)))
            })
            .collect();
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(220.))
            .h_full()
            .bg(rgb(tema::LATERAL))
            .border_l_1()
            .border_color(rgb(tema::REALCE))
            .child(
                cabecalho().child("Pessoas").child(
                    div()
                        .text_size(px(13.))
                        .text_color(rgb(tema::TEXTO_APAGADO))
                        .child(presentes.to_string()),
                ),
            )
            .child(
                div()
                    .id("membros")
                    .flex_1()
                    .min_h_0()
                    .px(px(6.))
                    .py(px(10.))
                    .overflow_y_scroll()
                    .children(corpo),
            )
    }
}
