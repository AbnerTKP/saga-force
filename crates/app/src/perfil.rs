//! O cartão grande de uma pessoa, que abre no clique esquerdo.

use crate::{
    atividade::capa_do_jogo,
    comum::Comum,
    dialogos::ver_imagem,
    icones::{self, icone},
    imagens::Acervo,
    pecas::{
        FORTE, NEGRITO, Tom, avatar, botao, botao_de_icone, cor_do_cargo, explica, figura, moldura,
        nome, rotulo, selo,
    },
    regua::Regua,
    viva::sempre_viva,
};
use gpui::{
    App, ClickEvent, Context, Entity, SharedString, Window, div, linear_color_stop,
    linear_gradient, prelude::*, px, rgb,
};
use nucleo::{
    pessoas::{Amizade, Pessoa},
    protocolo::Atividade,
    tema, tempo,
};

const LARGURA: f32 = 480.;
const CAPA: f32 = 168.;
const FOTO: f32 = 128.;

struct Perfil {
    comum: Comum,
    pessoa: Pessoa,
    regua: Entity<Regua>,
}

impl Comum {
    pub fn ver_perfil(&self, pessoa: Pessoa, window: &mut Window, cx: &mut App) {
        let regua = self.regua_de_volume(&pessoa.identidade, cx);
        let vista = cx.new(|cx| {
            cx.observe(&regua, |_, _, cx| cx.notify()).detach();
            Perfil {
                comum: self.clone(),
                pessoa,
                regua,
            }
        });
        self.abrir_caixa(vista, window, cx);
    }
}

impl Perfil {
    /// Clicar na capa ou na foto mostra ela inteira.
    fn abre(&self, arquivo: Option<&str>, cx: &Context<Self>) -> Option<(SharedString, Comum)> {
        Some((Acervo::url(arquivo?, cx), self.comum.clone()))
    }

    fn capa(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let p = &self.pessoa;
        let vazia = {
            let turbo = p.turbo;
            move || {
                // O GPUI só mistura duas cores por vez: o arco-íris é uma fila delas.
                let cores: &[tema::Cor] = if turbo {
                    &tema::ARCO
                } else {
                    &[tema::BORDA, tema::REALCE]
                };
                let ultima = cores.len() - 2;
                div()
                    .flex()
                    .size_full()
                    .children(cores.windows(2).enumerate().map(|(i, par)| {
                        div()
                            .flex_1()
                            .when(i == 0, |d| d.rounded_tl(px(13.)))
                            .when(i == ultima, |d| d.rounded_tr(px(13.)))
                            .bg(linear_gradient(
                                90.,
                                linear_color_stop(rgb(par[0]), 0.),
                                linear_color_stop(rgb(par[1]), 1.),
                            ))
                    }))
                    .into_any_element()
            }
        };
        let abre = self.abre(p.banner.as_deref(), cx);
        div()
            .id("capa")
            .flex_none()
            .h(px(CAPA))
            .child(match &p.banner {
                Some(banner) => figura(
                    Acervo::url(banner, cx),
                    (LARGURA - 2., CAPA),
                    p.enquadramento.banner,
                    vazia,
                )
                .rounded_t(px(13.))
                .into_any_element(),
                None => vazia(),
            })
            .when_some(abre, |d, (url, comum)| {
                d.cursor_pointer()
                    .on_click(move |_: &ClickEvent, w, cx| ver_imagem(&comum, url.clone(), w, cx))
            })
    }

    fn foto(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let p = &self.pessoa;
        let abre = self.abre(p.foto.as_deref(), cx);
        div()
            .id("foto")
            .flex_none()
            .size(px(FOTO))
            .mt(px(-64.))
            .p(px(6.))
            .rounded_full()
            .bg(rgb(if p.turbo { tema::ROXO } else { tema::CAIXA }))
            .child(avatar(p, FOTO - 12., cx))
            .when_some(abre, |d, (url, comum)| {
                d.cursor_pointer()
                    .on_click(move |_: &ClickEvent, w, cx| ver_imagem(&comum, url.clone(), w, cx))
            })
    }

    fn selos(&self, eu: bool, cx: &Context<Self>) -> impl IntoElement + use<> {
        let p = &self.pessoa;
        let na_call = self.comum.na_voz(&p.identidade, cx);
        let fundo = u32::from_be_bytes([0x3a, 0x30, 0x31, 0xff]);
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.))
            .children(p.cargo.as_ref().map(|c| {
                let cor = cor_do_cargo(c.cor.as_deref()).unwrap_or(tema::TEXTO);
                div()
                    .text_size(px(13.))
                    .font_weight(FORTE)
                    .text_color(rgb(cor))
                    .child(c.nome.clone())
            }))
            .when(eu, |d| d.child(selo("VOCÊ", tema::TEXTO, fundo)))
            .when(p.turbo, |d| {
                d.child(
                    selo("", tema::ROXO_TEXTO, (tema::ROXO_FUNDO << 8) | 0xff)
                        .child(icone(icones::BERSERK, 12.).text_color(rgb(tema::ROXO_TEXTO)))
                        .child("BERSERK"),
                )
            })
            .when(na_call, |d| {
                d.child(
                    selo("", tema::VERDE_TEXTO, 0x2ea36a29)
                        .child(icone(icones::ALTO_FALANTE, 12.).text_color(rgb(tema::VERDE_TEXTO)))
                        .child("NA CALL"),
                )
            })
    }

    fn sobre(&self, cx: &Context<Self>) -> Option<gpui::Div> {
        let p = &self.pessoa;
        let servidor = self.comum.dados.read(cx).atual();
        let servidor = servidor.map_or("servidor", |s| s.nome.as_str());
        let mut linhas: Vec<(String, String)> = Vec::new();
        if let Some(quando) = p.entrou_em {
            linhas.push((format!("EM {servidor} DESDE"), tempo::por_extenso(quando)));
        }
        if let Some(id) = &p.id_exibido {
            linhas.push(("IDENTIFICADOR".into(), id.clone()));
        }
        if let Some(cargo) = &p.cargo {
            linhas.push((format!("CARGO EM {servidor}"), cargo.nome.clone()));
        }
        (!linhas.is_empty()).then(|| {
            quadro().children(linhas.into_iter().map(|(titulo, valor)| {
                div()
                    .child(rotulo(titulo.to_uppercase()))
                    .child(div().text_size(px(14.)).child(valor))
            }))
        })
    }

    fn amizade(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let amizade = self.comum.dados.read(cx).amizade_com(self.pessoa.conta?)?;
        let rotulo = amizade.rotulo()?;
        let (tom, desenho) = if amizade == Amizade::Conversar {
            (Tom::Principal, icones::TEXTO)
        } else {
            (Tom::Comum, icones::PESSOAS)
        };
        let parado = amizade == Amizade::Esperando;
        Some(
            botao("amizade", tom, Some(desenho), rotulo)
                .when(parado, |d| d.opacity(0.5))
                .on_click(cx.listener(move |this, _, window, cx| {
                    if !parado {
                        this.comum.fechar(window, cx);
                        this.comum.agir_na_amizade(amizade, &this.pessoa, cx);
                    }
                })),
        )
    }
}

fn quadro() -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .flex_none()
        .gap(px(10.))
        .px(px(14.))
        .py(px(12.))
        .rounded(px(10.))
        .bg(rgb(tema::FUNDO))
}

fn jogando(a: &Atividade, cx: &App) -> impl IntoElement + use<> {
    quadro().child(rotulo("JOGANDO AGORA")).child(
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(capa_do_jogo(a, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(15.))
                            .font_weight(NEGRITO)
                            .text_color(rgb(tema::TEXTO_FORTE))
                            .child(a.nome.clone()),
                    )
                    .child(explica(tempo::ha_quanto_tempo(a.desde, tempo::agora())))
                    .when(a.steam.is_some(), |d| d.child(explica("pelo Steam"))),
            ),
    )
}

impl Render for Perfil {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let eu = self.pessoa.conta == Some(self.comum.dados.read(cx).minha_conta());
        // O que se sabe dela muda enquanto o cartão está aberto.
        if let Some(agora) = self.comum.dados.read(cx).pessoa(&self.pessoa.identidade) {
            self.pessoa = agora;
        }
        let fecha = self.comum.clone();
        let quanto = (self.regua.read(cx).valor() * 100.).round();
        let p = &self.pessoa;
        moldura(LARGURA)
            .relative()
            .child(
                div()
                    .id("perfil")
                    .flex()
                    .flex_col()
                    .overflow_y_scroll()
                    .child(sempre_viva("capa-viva", self.capa(cx)))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(10.))
                            .px(px(20.))
                            .pb(px(20.))
                            .child(sempre_viva("foto-viva", self.foto(cx)))
                            .child(
                                nome(&p.nome, p.id_exibido.as_deref(), p.turbo, None)
                                    .text_size(px(26.))
                                    .font_weight(NEGRITO)
                                    .text_color(rgb(tema::TEXTO_FORTE)),
                            )
                            .child(self.selos(eu, cx))
                            .children(p.atividade.as_ref().map(|a| jogando(a, cx)))
                            .children(self.sobre(cx))
                            .children(self.amizade(cx))
                            .when(!eu, |d| {
                                d.child(
                                    quadro()
                                        .gap(px(6.))
                                        .child(explica(format!("Volume · {quanto}%")))
                                        .child(div().flex().child(self.regua.clone()))
                                        .child(explica("Só para você. Ninguém mais é afetado.")),
                                )
                            }),
                    ),
            )
            .child(
                botao_de_icone("fechar", icones::FECHAR, 30., "Fechar")
                    .absolute()
                    .top(px(10.))
                    .right(px(10.))
                    // Está em cima da capa: sem isto, o clique que fecha o perfil também abria a capa.
                    .occlude()
                    .rounded_full()
                    .bg(gpui::rgba(0x00000073))
                    .text_color(rgb(0xffffff))
                    .on_click(move |_, w, cx| fecha.fechar(w, cx)),
            )
    }
}
