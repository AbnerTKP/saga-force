//! O que aparece para os outros enquanto se joga.

use super::{Folha, folha::*};
use crate::{
    atividade::icone_do_jogo,
    campo::{self, Campo},
    computador,
    comum::Comum,
    pecas::{FORTE, Tom, explica},
};
use gpui::{
    AnyElement, ClickEvent, Context, Entity, Focusable, HighlightStyle, SharedString, StyledText,
    Subscription, Window, div, prelude::*, px, rgb, rgba,
};
use nucleo::{
    jogo::{Janela, Visto, para_apontar},
    protocolo, tema, tempo,
};

/// O que o nome de um jogo pode ter.
const NOME: usize = 80;

pub struct Atividade {
    comum: Comum,
    /// As janelas abertas, depois de "Escolher".
    janelas: Option<Vec<Janela>>,
    procurando: bool,
    escolhido: Option<Janela>,
    nome: Entity<Campo>,
    _ouve: [Subscription; 3],
}

impl Atividade {
    pub fn nova(comum: Comum, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let nome = cx.new(|cx| Campo::novo("", cx).ate(NOME));
        let ouve = [
            cx.subscribe_in(
                &nome,
                window,
                |this, _, e: &campo::Evento, window, cx| match e {
                    campo::Evento::Confirmou => this.adicionar(window, cx),
                    _ => cx.notify(),
                },
            ),
            cx.observe(&comum.jogando, |_, _, cx| cx.notify()),
            cx.observe(&comum.dados, |_, _, cx| cx.notify()),
        ];
        Self {
            comum,
            janelas: None,
            procurando: false,
            escolhido: None,
            nome,
            _ouve: ouve,
        }
    }

    fn procurar(&mut self, cx: &mut Context<Self>) {
        self.procurando = true;
        self.escolhido = None;
        cx.spawn(async move |this, cx| {
            let olha = cx.background_spawn(async { para_apontar(&computador::janelas()) });
            let janelas = olha.await;
            let _ = this.update(cx, |this, cx| {
                this.procurando = false;
                this.janelas = Some(janelas);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn escolher(&mut self, janela: Janela, window: &mut Window, cx: &mut Context<Self>) {
        let titulo: String = janela.titulo.chars().take(NOME).collect();
        self.nome.update(cx, |c, cx| {
            c.por(&titulo, cx);
        });
        self.nome.focus_handle(cx).focus(window, cx);
        self.escolhido = Some(janela);
        cx.notify();
    }

    fn adicionar(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let nome = self.nome.read(cx).texto().trim().to_owned();
        let Some(janela) = self.escolhido.take_if(|_| !nome.is_empty()) else {
            return;
        };
        self.janelas = None;
        self.comum
            .jogando
            .update(cx, |j, cx| j.mudar(|a| a.apontar(&janela.exe, &nome), cx));
        cx.notify();
    }

    fn do_jogo(&self, v: &Visto, cx: &Context<Self>) -> AnyElement {
        let ajustes = self.comum.dados.read(cx).ajustes();
        let aberto = self.comum.jogando.read(cx).agora.as_ref();
        let desde = aberto.filter(|(j, _)| j.chave == v.jogo.chave);
        let escondido = ajustes.jogo.escondidos.contains(&v.jogo.chave);
        let agora = tempo::agora();
        let quando = match desde {
            Some((_, desde)) => tempo::ha_quanto_tempo(*desde, agora),
            None => tempo::faz_quanto(v.visto_em, agora),
        };
        let desenho = protocolo::Atividade {
            steam: v.jogo.steam,
            icone: v.jogo.icone.clone(),
            imagem: ajustes.icones_de_jogos.get(&v.jogo.chave).cloned(),
            ..Default::default()
        };
        let chave = v.jogo.chave.clone();
        let muda = cx.listener(move |this, _: &ClickEvent, _, cx| {
            let mudanca = |a: &mut nucleo::jogo::AjustesDoJogo| a.esconder_ou_mostrar(&chave);
            this.comum.jogando.update(cx, |j, cx| j.mudar(mudanca, cx));
        });
        let nome = div()
            .flex()
            .min_w_0()
            .items_center()
            .gap(px(6.))
            .child(div().min_w_0().truncate().child(v.jogo.nome.clone()))
            .when(desde.is_some(), |d| {
                d.child(
                    etiqueta("jogando agora")
                        .bg(rgba(0x2ea3_6a29))
                        .text_color(rgb(tema::VERDE_TEXTO)),
                )
            })
            .when(escondido, |d| d.child(etiqueta("escondido")));
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(icone_do_jogo(&desenho, 32., cx).when(escondido, |d| d.opacity(0.5)))
            .child(
                linha(nome, format!("{} · {quando}", v.jogo.origem.diz()))
                    .flex_1()
                    .min_w_0()
                    .child(miudo(apertar(
                        SharedString::from(format!("esconder-{}", v.jogo.chave)),
                        Tom::Fantasma,
                        if escondido {
                            "Mostrar de novo"
                        } else {
                            "Não mostrar"
                        },
                        true,
                        muda,
                    ))),
            )
            .into_any_element()
    }

    fn das_janelas(&self, janelas: &[Janela], cx: &Context<Self>) -> AnyElement {
        if janelas.is_empty() {
            return nada("Nenhum programa com janela aberta. Abra o jogo e procure de novo.")
                .into_any_element();
        }
        let cada = janelas.iter().map(|j| {
            let escolhida = j.clone();
            div()
                .id(SharedString::from(format!("janela-{}", j.exe)))
                .flex()
                .items_center()
                .gap(px(12.))
                .px(px(12.))
                .py(px(8.))
                .rounded(px(6.))
                .text_size(px(13.5))
                .cursor_pointer()
                .tab_index(0)
                .hover(|s| s.bg(rgb(tema::REALCE)))
                .focus_visible(|s| s.bg(rgb(tema::REALCE)))
                .child(div().flex_1().min_w_0().truncate().child(j.titulo.clone()))
                .child(
                    div()
                        .flex_none()
                        .text_size(px(12.))
                        .text_color(rgb(tema::TEXTO_APAGADO))
                        .child(j.exe.clone()),
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.escolher(escolhida.clone(), window, cx);
                }))
        });
        div()
            .id("janelas")
            .flex()
            .flex_col()
            .max_h(px(260.))
            .overflow_y_scroll()
            .p(px(4.))
            .rounded(px(8.))
            .bg(rgb(tema::LATERAL))
            .children(cada)
            .into_any_element()
    }

    /// Dar nome ao programa escolhido.
    fn dar_nome(&self, janela: &Janela, cx: &Context<Self>) -> impl IntoElement + use<> {
        let nome = self.nome.read(cx).texto().trim().to_owned();
        let pode = !nome.is_empty();
        let aparece = if pode { nome } else { "…".into() };
        let (antes, depois) = (
            "Quando ",
            format!(" estiver aberto, aparece “Jogando {aparece}”."),
        );
        let frase = format!("{antes}{}{depois}", janela.exe);
        let forte = HighlightStyle {
            font_weight: Some(FORTE),
            color: Some(rgb(tema::TEXTO).into()),
            ..Default::default()
        };
        let onde = antes.len()..antes.len() + janela.exe.len();
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .py(px(12.))
            .child(com_nome(
                "Como aparece para os outros",
                explica("").child(StyledText::new(frase).with_highlights([(onde, forte)])),
            ))
            .child(
                lado_a_lado(self.nome.clone())
                    .child(apertar(
                        "adicionar-o-jogo",
                        Tom::Principal,
                        "Adicionar",
                        pode,
                        cx.listener(|this, _, window, cx| this.adicionar(window, cx)),
                    ))
                    .child(apertar(
                        "voltar-as-janelas",
                        Tom::Fantasma,
                        "Voltar",
                        true,
                        cx.listener(|this, _, _, cx| {
                            this.escolhido = None;
                            cx.notify();
                        }),
                    )),
            )
    }
}

impl Folha for Atividade {}

impl Render for Atividade {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ajustes = self.comum.dados.read(cx).ajustes();
        let este = cx.weak_entity();
        let vistos: Vec<_> = ajustes
            .jogos_vistos
            .iter()
            .map(|v| self.do_jogo(v, cx))
            .collect();
        let meus = ajustes.jogo.meus.iter().map(|m| {
            let exe = m.exe.clone();
            linha(m.nome.clone(), format!("Você apontou: {exe}")).child(miudo(apertar(
                SharedString::from(format!("tirar-{exe}")),
                Tom::Fantasma,
                "Tirar",
                true,
                cx.listener(move |this, _, _, cx| {
                    this.comum.jogando.update(cx, |j, cx| {
                        j.mudar(|a| a.meus.retain(|m| m.exe != exe), cx);
                    });
                }),
            )))
        });
        let procurar = match () {
            () if self.procurando => "Procurando…",
            () if self.janelas.is_some() => "Procurar de novo",
            () => "Escolher",
        };
        folha(
            "Atividade",
            "O jogo aberto neste computador aparece para o pessoal, como no Discord.",
        )
        .child(
            primeira(secao("")).child(
                linha(
                    "Mostrar o que estou jogando",
                    "Quem está nos seus servidores e os seus amigos veem o nome do jogo na lista \
                     de pessoas e no seu perfil. Vai só o nome do jogo, nada da sua tela.",
                )
                .child(chave(
                    "mostrar-o-jogo",
                    ajustes.jogo.mostrar,
                    true,
                    move |liga, _, cx| {
                        let _ = este.update(cx, |this, cx| {
                            let muda = |a: &mut nucleo::jogo::AjustesDoJogo| a.mostrar = liga;
                            this.comum.jogando.update(cx, |j, cx| j.mudar(muda, cx));
                        });
                    },
                )),
            ),
        )
        .child(secao("Jogos que a Saga achou neste computador").map(|d| {
            if vistos.is_empty() {
                d.child(nada(
                    "Nenhum ainda. Abra um jogo e ele aparece aqui em até um minuto.",
                ))
            } else {
                d.child(linhas(vistos))
            }
        }))
        .child(
            secao("A Saga não achou o seu jogo?")
                .child(
                    linha(
                        "Adicionar um programa aberto",
                        "Abra o jogo, volte aqui e escolha ele na lista. Dá para dar o nome que \
                         aparece para os outros.",
                    )
                    .child(apertar(
                        "escolher-o-programa",
                        Tom::Principal,
                        procurar,
                        !self.procurando,
                        cx.listener(|this, _, _, cx| this.procurar(cx)),
                    )),
                )
                .map(|d| match (&self.escolhido, &self.janelas) {
                    (Some(janela), _) => d.child(self.dar_nome(janela, cx)),
                    (None, Some(janelas)) => d.child(self.das_janelas(janelas, cx)),
                    (None, None) => d,
                })
                .children(meus),
        )
    }
}

fn nada(texto: &'static str) -> gpui::Div {
    explica(texto).py(px(8.))
}
