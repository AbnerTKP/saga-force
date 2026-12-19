//! A página de voz e vídeo.

use super::{
    Folha,
    folha::{Seletor, aviso, folha, linha, ponte, primeira, secao, segmento, segmentos},
};
use crate::{
    ajustes::Ajustes,
    comum::Comum,
    menu::fazer,
    microfone::{Medidor, OPCOES},
    pecas::{FORTE, explica},
    regua::{Mexeu, Regua},
};
use call::AparelhoDeCamera;
use gpui::{AnyElement, Context, Entity, Subscription, Task, Window, div, prelude::*, px, rgb};
use nucleo::{qualidade::Qualidade, tema};
use som::Aparelho;
use std::time::Duration;

/// De quanto em quanto se olha de novo: o fone que a pessoa acabou de ligar aparece sozinho na lista.
const DE_NOVO: Duration = Duration::from_secs(3);

/// Os aparelhos de um tipo: o id e o nome de cada um.
#[derive(Clone, Default, PartialEq)]
struct Lista {
    todos: Vec<(String, String)>,
    /// O nome do que o sistema usa quando ninguém escolhe.
    do_sistema: Option<String>,
}

impl From<Vec<Aparelho>> for Lista {
    fn from(todos: Vec<Aparelho>) -> Self {
        let padrao = todos.iter().find(|a| a.padrao);
        Self {
            do_sistema: padrao.map(|a| a.nome.clone()),
            todos: todos.into_iter().map(|a| (a.id, a.nome)).collect(),
        }
    }
}

/// O que está ligado neste computador agora.
#[derive(Default, PartialEq)]
struct Ligados {
    microfones: Lista,
    saidas: Lista,
    cameras: Lista,
}

impl Ligados {
    /// Pergunta ao sistema, o que demora: nunca na janela.
    fn procurar() -> Self {
        let de_video = |a: AparelhoDeCamera| (a.id, a.nome);
        Self {
            microfones: som::entradas().into(),
            saidas: som::saidas().into(),
            cameras: Lista {
                todos: call::cameras().into_iter().map(de_video).collect(),
                do_sistema: None,
            },
        }
    }
}

pub struct Voz {
    comum: Comum,
    ligados: Option<Ligados>,
    medidor: Entity<Medidor>,
    dos_sons: Entity<Regua>,
    da_musica: Entity<Regua>,
    _procura: Task<()>,
    _ouve: [Subscription; 4],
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
        let procura = cx.spawn(async move |this, cx| {
            loop {
                let achados = cx.background_spawn(async { Ligados::procurar() }).await;
                let seguiu = this.update(cx, |this, cx| {
                    if this.ligados.as_ref() != Some(&achados) {
                        this.ligados = Some(achados);
                        cx.notify();
                    }
                });
                if seguiu.is_err() {
                    break;
                }
                cx.background_executor().timer(DE_NOVO).await;
            }
        });
        Self {
            medidor: cx.new(|cx| Medidor::novo(&comum, false, cx)),
            ligados: None,
            _procura: procura,
            _ouve: [
                um,
                outro,
                cx.observe(&comum.dados, |_, _, cx| cx.notify()),
                cx.observe(&comum.chamada, |_, _, cx| cx.notify()),
            ],
            comum,
            dos_sons,
            da_musica,
        }
    }

    /// Que aparelho usar. O escolhido que se desligou continua escolhido: ele volta.
    fn aparelho(
        &self,
        id: &'static str,
        nome: &'static str,
        texto: &'static str,
        lista: fn(&Ligados) -> &Lista,
        qual: fn(&mut Ajustes) -> &mut Option<String>,
        cx: &Context<Self>,
    ) -> AnyElement {
        let escolhido = qual(&mut self.comum.dados.read(cx).ajustes().clone()).clone();
        let procurando = self.ligados.is_none();
        let achados = self.ligados.as_ref().map(lista).cloned();
        let Lista { todos, do_sistema } = achados.unwrap_or_default();
        let do_sistema = match do_sistema {
            Some(nome) => format!("O do sistema: {nome}"),
            None => "O do sistema".into(),
        };
        let diz = match &escolhido {
            _ if procurando => "Procurando…".to_owned(),
            None => do_sistema.clone(),
            Some(id) => todos
                .iter()
                .find(|(este, _)| este == id)
                .map_or("Desligado — usando o do sistema".into(), |a| a.1.clone()),
        };
        let comum = self.comum.clone();
        let seletor = Seletor::novo(id, &self.comum, diz, move |_| {
            let do_sistema = (None, do_sistema.clone());
            let achados = todos.iter().cloned().map(|(id, nome)| (Some(id), nome));
            std::iter::once(do_sistema)
                .chain(achados)
                .map(|(id, nome)| {
                    let (comum, este) = (comum.clone(), id == escolhido);
                    fazer(nome, move |_, cx| {
                        comum.dados.update(cx, |d, cx| {
                            *qual(d.ajustar(cx)) = id.clone();
                            cx.notify();
                        });
                    })
                    .escolhido(este)
                })
                .collect()
        })
        .largura(300.)
        .parado(procurando);
        linha(nome, texto).child(seletor).into_any_element()
    }

    fn supressao(&self, cx: &Context<Self>) -> AnyElement {
        let atual = self.comum.dados.read(cx).ajustes().microfone.supressao;
        let longa = OPCOES.iter().find(|o| o.qual == atual).map(|o| o.longa);
        let opcoes = OPCOES.iter().map(|o| {
            let (qual, comum) = (o.qual, self.comum.clone());
            segmento(o.nome, o.nome, qual == atual, move |_, _, cx| {
                comum.mudar_microfone(|m| m.supressao = qual, cx);
            })
        });
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .text_size(px(14.))
                    .font_weight(FORTE)
                    .text_color(rgb(tema::TEXTO_FORTE))
                    .child("Supressão de ruído"),
            )
            .child(segmentos("supressao").children(opcoes))
            .children(longa.map(explica))
            .into_any_element()
    }

    fn microfone(&self, cx: &Context<Self>) -> AnyElement {
        let nao_abre = self.comum.chamada.read(cx).estado.sem_microfone.clone();
        primeira(secao("Seu microfone"))
            .child(self.aparelho(
                "escolher-microfone",
                "Microfone",
                "Se ele sumir no meio da call, o do sistema assume até ele voltar.",
                |l| &l.microfones,
                |a| &mut a.microfone.aparelho,
                cx,
            ))
            .children(
                nao_abre.map(|erro| aviso(format!("O microfone não abriu: {erro}"), tema::AMBAR)),
            )
            .child(self.supressao(cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .pt(px(16.))
                    .child(self.medidor.clone())
                    .child(explica(
                        "A barra anda com o seu microfone, e o que fica à esquerda do corte não \
                         sai para a call. Arraste a bolinha para logo acima do barulho de casa, \
                         falando normalmente. Vale só para o SEU microfone: para você não ouvir a \
                         casa de alguém, é ele quem precisa disto ligado.",
                    )),
            )
            .into_any_element()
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
        .child(self.microfone(cx))
        .child(secao("O que você ouve").child(self.aparelho(
            "escolher-saida",
            "Saída de som",
            "A call, a live e os avisos da Saga. O resto do computador não muda.",
            |l| &l.saidas,
            |a| &mut a.saida,
            cx,
        )))
        .child(secao("Câmera").child(self.aparelho(
            "escolher-camera",
            "Câmera",
            "Vale a partir da próxima vez que você a ligar.",
            |l| &l.cameras,
            |a| &mut a.camera,
            cx,
        )))
        .child(secao("Compartilhar tela").child(self.qualidade(cx)))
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
