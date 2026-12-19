//! A tela dos amigos: pedir, aceitar, recusar e desfazer.

use crate::{
    campo::{self, Campo},
    comum::Comum,
    dados::Tipo,
    icones::{self, icone},
    pecas::{
        FORTE, Tom, avatar, botao, botao_miudo, cabecalho, com_presenca, como_se_le, explica,
        recado, rotulo,
    },
};
use gpui::{
    AnyElement, Context, Entity, Focusable, Subscription, Task, Window, div, prelude::*, px, rgb,
};
use nucleo::{protocolo::Conta, tema};
use servidor::{Erro, Quem, Servidor};
use std::time::Duration;

const DE_NOVO: Duration = Duration::from_secs(10);
/// Por quanto tempo o "Desfazer mesmo?" espera o segundo clique.
const ARMADO: Duration = Duration::from_secs(4);

pub struct TelaDeAmigos {
    comum: Comum,
    campo: Entity<Campo>,
    /// O servidor está vendo se o apelido existe; e por que o pedido não foi.
    pedindo: bool,
    erro: Option<String>,
    armado: Option<i64>,
    desarma: Option<Task<()>>,
    _pergunta: Task<()>,
    _ouve: Subscription,
}

impl TelaDeAmigos {
    pub fn nova(comum: Comum, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&comum.dados, |_, _, cx| cx.notify()).detach();
        let campo = cx.new(|cx| Campo::novo("Apelido de quem você quer adicionar", cx).ate(24));
        let ouve = cx.subscribe_in(&campo, window, |this, _, e, window, cx| match e {
            campo::Evento::Confirmou => this.enviar(window, cx),
            _ => cx.notify(),
        });
        campo.focus_handle(cx).focus(window, cx);
        let pergunta = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(DE_NOVO).await;
                let seguiu = this.update(cx, |this: &mut Self, cx| this.atualizar(cx));
                if seguiu.is_err() {
                    break;
                }
            }
        });
        Self {
            comum,
            campo,
            pedindo: false,
            erro: None,
            armado: None,
            desarma: None,
            _pergunta: pergunta,
            _ouve: ouve,
        }
    }

    fn atualizar(&self, cx: &mut Context<Self>) {
        self.comum
            .dados
            .update(cx, |d, cx| d.atualizar_amizades(cx));
    }

    fn enviar(&mut self, window: &Window, cx: &mut Context<Self>) {
        let apelido = self.campo.read(cx).texto().trim().to_owned();
        if apelido.is_empty() || self.pedindo {
            return;
        }
        self.pedindo = true;
        self.erro = None;
        self.comum.clone().perguntar(
            move |s| s.pedir_amizade(&Quem::Apelido(apelido)),
            |this: &mut Self, resposta, _, cx| {
                this.pedindo = false;
                match resposta {
                    Ok((amigo, ja_e)) => {
                        this.campo.update(cx, |c, cx| c.por("", cx));
                        this.comum.pediu_amizade(&amigo.nome, ja_e, cx);
                    }
                    // O apelido fica no campo, para se consertar a letra que faltou.
                    Err(erro) => this.erro = Some(erro.texto),
                }
                cx.notify();
            },
            window,
            cx,
        );
        cx.notify();
    }

    fn agir(
        &mut self,
        pedido: impl FnOnce(Servidor) -> Result<(), Erro> + Send + 'static,
        recado: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.armado = None;
        self.comum.pedir(
            pedido,
            move |comum, (), cx| {
                if let Some(recado) = recado {
                    comum.recado(Tipo::Sucesso, recado, cx);
                }
                comum.dados.update(cx, |d, cx| {
                    d.atualizar_amizades(cx);
                    d.atualizar_salas(cx);
                });
            },
            cx,
        );
    }

    fn armar(&mut self, conta: i64, cx: &mut Context<Self>) {
        self.armado = Some(conta);
        self.desarma = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(ARMADO).await;
            let _ = this.update(cx, |this, cx| {
                this.armado = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn linha(
        &self,
        c: &Conta,
        diz: String,
        botoes: Vec<AnyElement>,
        cx: &Context<Self>,
    ) -> AnyElement {
        div()
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(8.))
            .py(px(9.))
            .border_t_1()
            .border_color(rgb(tema::REALCE))
            .child(com_presenca(
                avatar(c, 34., cx),
                c.status.as_deref(),
                tema::FUNDO,
            ))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_baseline()
                    .gap(px(7.))
                    .child(
                        div()
                            .truncate()
                            .text_size(px(14.5))
                            .font_weight(FORTE)
                            .text_color(rgb(tema::TEXTO_FORTE))
                            .child(c.nome.clone()),
                    )
                    .child(explica(diz).flex_none().text_size(px(12.5))),
            )
            .child(div().flex().flex_none().gap(px(6.)).children(botoes))
            .into_any_element()
    }

    fn amigo(&self, c: &Conta, cx: &Context<Self>) -> AnyElement {
        let id = c.id;
        let armado = self.armado == Some(id);
        let diz = match &c.atividade {
            Some(jogo) => format!("Jogando {}", jogo.nome),
            None => como_se_le(c.status.as_deref()).into(),
        };
        let conversar = botao_miudo(("falar", id as u64), Tom::Principal, "Mandar mensagem")
            .on_click(cx.listener(move |this, _, _, cx| {
                this.comum
                    .dados
                    .update(cx, |d, cx| d.abrir_conversa_com(id, cx));
            }));
        let (tom, texto) = if armado {
            (Tom::Principal, "Desfazer mesmo?")
        } else {
            (Tom::Desligado, "Desfazer")
        };
        let desfazer = botao_miudo(("desfazer", id as u64), tom, texto).on_click(cx.listener(
            move |this, _, _, cx| {
                if this.armado == Some(id) {
                    let recado = Some("Vocês não são mais amigos.".into());
                    this.agir(move |s| s.desfazer_amizade(id), recado, cx);
                } else {
                    this.armar(id, cx);
                }
            },
        ));
        self.linha(
            c,
            diz,
            vec![conversar.into_any_element(), desfazer.into_any_element()],
            cx,
        )
    }

    fn recebido(&self, c: &Conta, cx: &Context<Self>) -> AnyElement {
        let (id, nome) = (c.id, c.nome.clone());
        let aceitar = botao_miudo(("aceitar", id as u64), Tom::Principal, "Aceitar").on_click(
            cx.listener(move |this, _, _, cx| {
                let recado = Some(format!("{nome} agora é seu amigo."));
                this.agir(move |s| s.responder_amizade(id, true), recado, cx);
            }),
        );
        let recusar = botao_miudo(("recusar", id as u64), Tom::Desligado, "Recusar").on_click(
            cx.listener(move |this, _, _, cx| {
                this.agir(move |s| s.responder_amizade(id, false), None, cx);
            }),
        );
        self.linha(
            c,
            "quer ser seu amigo".into(),
            vec![aceitar.into_any_element(), recusar.into_any_element()],
            cx,
        )
    }

    fn enviado(&self, c: &Conta, cx: &Context<Self>) -> AnyElement {
        let id = c.id;
        let cancelar = botao_miudo(("cancelar", id as u64), Tom::Comum, "Cancelar").on_click(
            cx.listener(move |this, _, _, cx| {
                this.agir(move |s| s.desfazer_amizade(id), None, cx);
            }),
        );
        self.linha(
            c,
            "você mandou um pedido".into(),
            vec![cancelar.into_any_element()],
            cx,
        )
    }
}

fn grupo(titulo: &str, linhas: Vec<AnyElement>) -> gpui::Div {
    div()
        .max_w(px(880.))
        .mb(px(20.))
        .child(
            rotulo(format!("{titulo} — {}", linhas.len()))
                .px(px(8.))
                .pb(px(6.)),
        )
        .children(linhas)
}

impl Render for TelaDeAmigos {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let amizades = &self.comum.dados.read(cx).amizades;
        let a = amizades.clone().unwrap_or_default();
        let recebidos: Vec<_> = a.recebidos.iter().map(|c| self.recebido(c, cx)).collect();
        let enviados: Vec<_> = a.enviados.iter().map(|c| self.enviado(c, cx)).collect();
        let amigos: Vec<_> = a.amigos.iter().map(|c| self.amigo(c, cx)).collect();
        let nenhum = amigos.is_empty().then_some(match amizades {
            Some(_) => "Ninguém ainda. Adicione alguém pelo apelido aqui em cima.",
            None => "Carregando seus amigos…",
        });
        let vazio = self.campo.read(cx).vazio();
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(
                cabecalho()
                    .child(icone(icones::PESSOAS, 20.).text_color(rgb(tema::TEXTO)))
                    .child("Amigos")
                    .child(explica(amigos.len().to_string())),
            )
            .child(
                div()
                    .id("amigos")
                    .flex_1()
                    .min_h_0()
                    .px(px(20.))
                    .pt(px(16.))
                    .pb(px(20.))
                    .overflow_y_scroll()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(7.))
                            .max_w(px(620.))
                            .mb(px(24.))
                            .child(rotulo("ADICIONAR AMIGO"))
                            .child(
                                div()
                                    .flex()
                                    .gap(px(8.))
                                    .child(div().flex_1().child(self.campo.clone()))
                                    .child(
                                        botao("pedir", Tom::Principal, None, "Enviar pedido")
                                            .h(px(42.))
                                            .when(vazio || self.pedindo, |d| d.opacity(0.5))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.enviar(window, cx);
                                            })),
                                    ),
                            )
                            .children(self.erro.clone().map(recado))
                            .child(explica(
                                "Precisa ser o apelido exato. Quem decide se aceita é ele.",
                            )),
                    )
                    .when(!recebidos.is_empty(), |d| {
                        d.child(grupo("PEDIDOS", recebidos))
                    })
                    .when(!enviados.is_empty(), |d| {
                        d.child(grupo("ESPERANDO RESPOSTA", enviados))
                    })
                    .child(
                        grupo("AMIGOS", amigos)
                            .children(nenhum.map(|texto| explica(texto).px(px(8.)))),
                    ),
            )
    }
}
