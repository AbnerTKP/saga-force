//! O sinal da conexão da voz: três barrinhas, e o cartão que explica por que elas baixaram.

use crate::{
    comum::Comum,
    pecas::{FORTE, NEGRITO, explica},
};
use gpui::{
    Bounds, Context, Div, Entity, MouseMoveEvent, PathBuilder, Pixels, Subscription, Task, Window,
    canvas, div, fill, point, prelude::*, px, rgb, size,
};
use nucleo::{
    conexao::{AMOSTRAS, INTERVALO, porcento, topo_do_grafico},
    tema,
};
use std::time::{Duration, Instant};

const LARGURA: f32 = 238.;
const ALTURA: f32 = 56.;
/// De quanto em quanto se pergunta ao servidor da Saga, com o cartão aberto.
const ENTRE_PINGS: Duration = Duration::from_secs(4);

/// As três barrinhas, na cor de como vai a conexão.
pub fn barrinhas(acesas: usize, cor: tema::Cor) -> Div {
    let barras = (0..3).map(move |i| {
        let acesa = i < acesas;
        div()
            .w(px(3.))
            .h(px(5. + 4. * i as f32))
            .rounded(px(1.))
            .bg(rgb(if acesa { cor } else { tema::BORDA }))
    });
    div()
        .flex()
        .flex_none()
        .items_end()
        .gap(px(2.))
        .h(px(13.))
        .children(barras)
}

pub struct Cartao {
    comum: Comum,
    /// Quanto o servidor da Saga, que não é o da voz, demorou a responder.
    servidor: Option<u32>,
    /// Em que leitura do gráfico o mouse está.
    mira: Option<usize>,
    area: Bounds<Pixels>,
    _pergunta: Task<()>,
    _ouve: Subscription,
}

impl Cartao {
    pub fn novo(comum: Comum, cx: &mut Context<Self>) -> Self {
        let servidor = comum.dados.read(cx).servidor.clone();
        let pergunta = cx.spawn(async move |this, cx| {
            loop {
                let servidor = servidor.clone();
                let mede = cx.background_spawn(async move {
                    let comeco = Instant::now();
                    let respondeu = servidor.respira();
                    respondeu.then(|| comeco.elapsed().as_millis() as u32)
                });
                let demora = mede.await;
                let segue = this.update(cx, |this, cx| {
                    this.servidor = demora;
                    cx.notify();
                });
                if segue.is_err() {
                    break;
                }
                cx.background_executor().timer(ENTRE_PINGS).await;
            }
        });
        Self {
            servidor: None,
            mira: None,
            area: Bounds::default(),
            _pergunta: pergunta,
            _ouve: cx.observe(&comum.chamada, |_, _, cx| cx.notify()),
            comum,
        }
    }

    /// Onde fica cada leitura: a mais nova encosta na direita.
    fn x_de(i: usize, quantas: usize) -> f32 {
        (AMOSTRAS - quantas + i) as f32 * LARGURA / (AMOSTRAS - 1) as f32
    }

    fn grafico(&self, pings: Vec<u32>, cx: &Context<Self>) -> impl IntoElement + use<> {
        let topo = topo_do_grafico(&pings) as f32;
        let y = move |ms: u32| ALTURA - ms as f32 / topo * ALTURA;
        let quantas = pings.len();
        let mira = self.mira.filter(|i| *i < quantas);
        let (este, pontos) = (cx.entity(), pings.clone());
        let linha = canvas(
            move |area, _, cx| este.update(cx, |c, _| c.area = area),
            move |area, (), window, _| {
                let em = |x: f32, y: f32| area.origin + point(px(x), px(y));
                let risco = |x, y, l, a| Bounds::new(em(x, y), size(px(l), px(a)));
                window.paint_quad(fill(risco(0., ALTURA - 1., LARGURA, 1.), rgb(tema::BORDA)));
                for i in 0..(LARGURA / 6.) as usize {
                    let traco = risco(i as f32 * 6., y(100), 3., 1.);
                    window.paint_quad(fill(traco, rgb(tema::BORDA)));
                }
                let mut traco = PathBuilder::stroke(px(2.));
                for (i, ms) in pontos.iter().enumerate() {
                    let ponto = em(Self::x_de(i, quantas), y(*ms));
                    if i == 0 {
                        traco.move_to(ponto);
                    } else {
                        traco.line_to(ponto);
                    }
                }
                if let Ok(traco) = traco.build() {
                    window.paint_path(traco, rgb(tema::ACENTO));
                }
                if let Some(i) = mira {
                    let x = Self::x_de(i, quantas);
                    window.paint_quad(fill(risco(x, 0., 1., ALTURA), rgb(tema::TEXTO_APAGADO)));
                }
            },
        );
        let legenda = mira.map(|i| {
            let ha = (quantas - 1 - i) as u64 * INTERVALO.as_secs();
            let quando = if ha == 0 {
                "agora".to_owned()
            } else {
                format!("há {ha} s")
            };
            let x = Self::x_de(i, quantas);
            let na_esquerda = x < LARGURA / 2.;
            div()
                .absolute()
                .top_0()
                .map(|d| {
                    if na_esquerda {
                        d.left(px(x + 5.))
                    } else {
                        d.right(px(LARGURA - x + 5.))
                    }
                })
                .text_size(px(10.))
                .font_weight(FORTE)
                .child(format!("{} ms · {quando}", pings[i]))
        });
        div()
            .id("grafico")
            .relative()
            .w(px(LARGURA))
            .h(px(ALTURA))
            .child(linha.size_full())
            .children(legenda)
            .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, _, cx| {
                let x = f32::from(e.position.x - this.area.left());
                let passo = LARGURA / (AMOSTRAS - 1) as f32;
                let i = (x / passo).round() as i32 - (AMOSTRAS - quantas) as i32;
                let nova = usize::try_from(i).ok().filter(|i| *i < quantas);
                if this.mira != nova {
                    this.mira = nova;
                    cx.notify();
                }
            }))
            .on_hover(cx.listener(|this, dentro: &bool, _, cx| {
                if !dentro && this.mira.take().is_some() {
                    cx.notify();
                }
            }))
    }
}

/// A vista do cartão, para abrir por cima das barrinhas.
pub fn cartao(comum: &Comum, cx: &mut gpui::App) -> Entity<Cartao> {
    cx.new(|cx| Cartao::novo(comum.clone(), cx))
}

impl Render for Cartao {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let conexao = self.comum.chamada.read(cx).conexao.clone();
        let ms = |n: Option<u32>| n.map_or("—".to_owned(), |n| format!("{n} ms"));
        let estado = conexao.estado();
        let numero = |nome: &'static str, valor: String| {
            div()
                .w(px(LARGURA / 2. - 6.))
                .child(div().text_color(rgb(tema::TEXTO_APAGADO)).child(nome))
                .child(div().font_weight(FORTE).child(valor))
        };
        let pings = conexao.pings();
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .w(px(264.))
            .p(px(12.))
            .rounded(px(10.))
            .bg(rgb(tema::CAIXA))
            .border_1()
            .border_color(rgb(tema::BORDA))
            .shadow_lg()
            .text_size(px(12.))
            .text_color(rgb(tema::TEXTO))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_weight(FORTE)
                            .text_color(rgb(tema::TEXTO_FORTE))
                            .child("Conexão de voz"),
                    )
                    // Palavra e bolinha: só a cor não diz nada a quem não a distingue.
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(div().size(px(7.)).rounded_full().bg(rgb(estado.cor())))
                            .child(estado.nome()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(px(30.))
                            .line_height(px(30.))
                            .font_weight(NEGRITO)
                            .text_color(rgb(tema::TEXTO_FORTE))
                            .child(ms(conexao.agora())),
                    )
                    .child(explica(if conexao.agora().is_some() {
                        "ping da voz, agora"
                    } else {
                        "medindo…"
                    })),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .map(|d| {
                        if pings.len() >= 2 {
                            return d.child(self.grafico(pings, cx));
                        }
                        d.child(
                            div()
                                .flex()
                                .items_center()
                                .justify_center()
                                .h(px(ALTURA))
                                .border_b_1()
                                .border_color(rgb(tema::BORDA))
                                .text_color(rgb(tema::TEXTO_APAGADO))
                                .child("o gráfico aparece em alguns segundos"),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .text_size(px(11.))
                            .text_color(rgb(tema::TEXTO_APAGADO))
                            .child("1 min atrás")
                            .child("agora"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(numero("Média", ms(conexao.media())))
                    .child(numero("Pior", ms(conexao.pior())))
                    .child(numero(
                        "Pacotes perdidos",
                        conexao.perda().map_or("—".into(), porcento),
                    ))
                    .child(numero("Servidor", ms(self.servidor))),
            )
            .children(conexao.conselho(self.servidor).map(|diz| {
                div()
                    .px(px(9.))
                    .py(px(8.))
                    .rounded(px(7.))
                    .bg(rgb(tema::REALCE))
                    .line_height(px(16.))
                    .child(diz)
            }))
    }
}
