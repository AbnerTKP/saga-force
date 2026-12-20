//! A introdução de quem vem da Saga, uma vez só: o que mudou de nome, quanto ele gasta a menos, e o Rust.
//! Não se pula: passa-se pelas três telas, e a do consumo só anda depois de queimar.

use crate::{
    barras::{Barras, LADO, LARGURA as LARGURA_DAS_BARRAS, LINHA, SAGA, TOPO},
    camadas::Segura,
    comum::Comum,
    imagens,
    pecas::{FORTE, NEGRITO, PRETO, Tom, botao, moldura},
};
use gpui::{
    App, BoxShadow, Context, Div, Entity, Render, RenderImage, Window, div, img, point, prelude::*,
    px, rgb, rgba,
};
use image::Frame;
use nucleo::tema;
use std::{cell::Cell, rc::Rc, sync::Arc, time::Instant};

const LARGURA: f32 = 540.;
/// A parte das telas e o pé, que juntos dão a altura da caixa: igual nas três, para os botões não andarem.
const MIOLO: f32 = 404.;
const PE: f32 = 72.;
/// Onde começa a primeira linha do gráfico.
const GRAFICO: f32 = 116.;
const QUANTAS: usize = 3;

/// O que a Saga gastava e o que o FORCE gasta.
struct Medida {
    nome: &'static str,
    antes: &'static str,
    agora: &'static str,
    sobra: f32,
}

/// O consumo foi medido em 19/12/2026 no Windows do dono, um minuto de cada na mesma call: 6,47 e 3,28% do
/// computador, 385 e 79 MB, 511 e 59 MB de vídeo. O download é o do instalador de cada um.
const MEDIDAS: [Medida; 4] = [
    Medida {
        nome: "Memória",
        antes: "385 MB",
        agora: "79 MB",
        sobra: 0.21,
    },
    Medida {
        nome: "Memória de vídeo",
        antes: "511 MB",
        agora: "59 MB",
        sobra: 0.12,
    },
    Medida {
        nome: "Processador",
        antes: "6,5%",
        agora: "3,3%",
        sobra: 0.51,
    },
    Medida {
        nome: "Tamanho do download",
        antes: "99 MB",
        agora: "20 MB",
        sobra: 0.20,
    },
];

pub struct Introducao {
    comum: Comum,
    tela: usize,
    /// Só os botões fecham: um clique apressado fora da caixa a perderia para sempre.
    pode_fechar: Rc<Cell<bool>>,
    barras: Option<Barras>,
    quadro: Option<Arc<RenderImage>>,
    comecou: Option<Instant>,
    /// As barras já queimaram até o fim uma vez.
    queimou: bool,
    /// Numa foto, o instante que se quer ver.
    parada: Option<f32>,
}

#[cfg(feature = "foto")]
pub fn de_mentira(comum: &Comum, tela: usize, ms: f32, window: &mut Window, cx: &mut App) {
    abrir(comum, window, cx).update(cx, |i, _| {
        i.tela = tela.min(QUANTAS - 1);
        i.parada = Some(ms);
    });
}

pub fn abrir(comum: &Comum, window: &mut Window, cx: &mut App) -> Entity<Introducao> {
    let pode_fechar = Rc::new(Cell::new(false));
    let pode = pode_fechar.clone();
    let segura: Segura = Rc::new(move |_| !pode.get());
    let vista = cx.new(|_| Introducao {
        comum: comum.clone(),
        tela: 0,
        pode_fechar,
        barras: None,
        quadro: None,
        comecou: None,
        queimou: false,
        parada: None,
    });
    let caixa = vista.clone();
    comum.camadas.update(cx, |c, cx| {
        c.abrir_caixa_que_segura(caixa, Some(segura), window, cx);
    });
    vista
}

impl Introducao {
    fn ir(&mut self, tela: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.tela = tela;
        // Quem volta ao gráfico vê queimar de novo.
        (self.barras, self.comecou) = (None, None);
        self.largar(None, window, cx);
        cx.notify();
    }

    fn acabar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.largar(None, window, cx);
        self.pode_fechar.set(true);
        self.comum
            .dados
            .update(cx, |d, cx| d.ajustar(cx).apresentado = true);
        self.comum.fechar(window, cx);
    }

    /// Troca o desenho das barras. O de antes sai da memória da placa de vídeo, ou cada quadro ficaria lá.
    fn largar(
        &mut self,
        novo: Option<Arc<RenderImage>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(velho) = std::mem::replace(&mut self.quadro, novo) {
            cx.drop_image(velho, Some(window));
        }
    }

    fn instante(&mut self, window: &Window, cx: &Context<Self>) -> f32 {
        let fim = Barras::fim(MEDIDAS.len());
        if let Some(parada) = self.parada {
            return parada;
        }
        if cx.reduce_motion() {
            return fim;
        }
        let comecou = *self.comecou.get_or_insert_with(Instant::now);
        let ms = comecou.elapsed().as_secs_f32() * 1000.;
        if ms < fim {
            window.request_animation_frame();
        }
        ms.min(fim)
    }

    fn ola() -> Div {
        div()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .h(px(MIOLO))
            .px(px(LADO))
            .pt(px(16.))
            .child(
                div()
                    .rounded_full()
                    .shadow(vec![BoxShadow {
                        color: rgba(tema::ACENTO << 8 | 0x40).into(),
                        offset: point(px(0.), px(0.)),
                        blur_radius: px(60.),
                        spread_radius: px(-6.),
                        inset: false,
                    }])
                    .child(imagens::logo(124.)),
            )
            .child(
                titulo()
                    .flex()
                    .gap(px(8.))
                    .mt(px(22.))
                    .text_size(px(28.))
                    .line_height(px(34.))
                    .child("A Saga agora é o SAGA")
                    .child(div().text_color(rgb(tema::ACENTO)).child("FORCE")),
            )
            .child(
                div()
                    .mt(px(10.))
                    .max_w(px(410.))
                    .text_center()
                    .text_size(px(15.))
                    .line_height(px(22.))
                    .child(
                        "Refizemos o app do zero, em Rust. Sua conta, seus servidores e suas conversas \
                         continuam aqui. Só os jogos não vieram.",
                    ),
            )
    }

    fn consumo(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let ms = self.instante(window, cx);
        self.queimou |= ms >= Barras::fim(MEDIDAS.len());
        let acabou = ms >= Barras::fim(MEDIDAS.len()) && self.parada.is_none();
        // Depois de apagar, o último desenho fica.
        if !acabou || self.quadro.is_none() || self.barras.is_some() {
            let escala = window.scale_factor().min(2.);
            let barras = self.barras.get_or_insert_with(|| {
                Barras::novas(MEDIDAS.iter().map(|m| m.sobra).collect(), escala)
            });
            let desenho = barras.quadro(ms);
            let quadro = Arc::new(RenderImage::new([Frame::new(desenho)]));
            self.largar(Some(quadro), window, cx);
            if acabou {
                self.barras = None;
            }
        }
        let cor_de = |cor: u32, texto: &'static str| {
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(div().size(px(10.)).rounded(px(3.)).bg(rgb(cor)))
                .child(texto)
        };
        let linhas = MEDIDAS.iter().enumerate().map(|(i, m)| {
            let resta = Barras::resta(i, m.sobra, ms);
            div()
                .absolute()
                .top(px(GRAFICO + LINHA * i as f32))
                .left(px(LADO))
                .right(px(LADO))
                .h(px(26.))
                .flex()
                .items_end()
                .gap(px(8.))
                .child(
                    div()
                        .font_weight(FORTE)
                        .text_color(rgb(tema::TEXTO_FORTE))
                        .child(m.nome),
                )
                .child(
                    div()
                        .flex_1()
                        .text_size(px(12.))
                        .text_color(rgb(tema::TEXTO_APAGADO))
                        .child(format!("{} → {}", m.antes, m.agora)),
                )
                .child(
                    titulo()
                        .text_size(px(22.))
                        .line_height(px(24.))
                        .child(format!("{:.0}%", resta * 100.)),
                )
        });
        let altura = Barras::altura(MEDIDAS.len());
        div()
            .relative()
            .h(px(MIOLO))
            .children(self.quadro.clone().map(|q| {
                img(q)
                    .absolute()
                    .left_0()
                    .top(px(GRAFICO - TOPO))
                    .w(px(LARGURA_DAS_BARRAS))
                    .h(px(altura))
            }))
            .child(
                div()
                    .absolute()
                    .top(px(26.))
                    .left(px(LADO))
                    .right(px(LADO))
                    .child(titulo().child("Ele gasta bem menos"))
                    .child(texto("Quanto o FORCE usa de cada 100% que a Saga usava."))
                    .child(
                        div()
                            .flex()
                            .gap(px(16.))
                            .mt(px(10.))
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .text_color(rgb(tema::TEXTO_APAGADO))
                            .child(cor_de(tema::ACENTO, "SAGA FORCE"))
                            .child(cor_de(SAGA, "Saga antiga, sempre 100%")),
                    ),
            )
            .children(linhas)
            .child(
                div()
                    .absolute()
                    .top(px(GRAFICO + LINHA * MEDIDAS.len() as f32 + 6.))
                    .left(px(LADO))
                    .right(px(LADO))
                    .text_size(px(12.))
                    .line_height(px(17.))
                    .text_color(rgb(tema::TEXTO_APAGADO))
                    .child("Memória e processador medidos no mesmo PC, com os dois na mesma call."),
            )
    }

    fn rust() -> Div {
        let pilha = |nome: &'static str| {
            div()
                .flex()
                .flex_col()
                .justify_end()
                .flex_1()
                .gap(px(6.))
                .child(
                    div()
                        .font_weight(NEGRITO)
                        .text_color(rgb(tema::TEXTO_FORTE))
                        .child(nome),
                )
        };
        let andar = |altura: f32, borda: u32, texto: &'static str| {
            div()
                .flex()
                .items_center()
                .justify_center()
                .h(px(altura))
                .rounded(px(8.))
                .border_1()
                .border_color(rgb(borda))
                .text_size(px(13.))
                .font_weight(FORTE)
                .child(texto)
        };
        let do_app = |cor: u32, texto| andar(44., cor, texto).bg(rgb(tema::REALCE));
        let computador = || andar(44., tema::BORDA, "Seu computador");
        div()
            .flex()
            .flex_col()
            .h(px(MIOLO))
            .px(px(LADO))
            .pt(px(26.))
            .pb(px(8.))
            .child(titulo().child("Agora ele é em Rust"))
            .child(texto(
                "A Saga antiga carregava um navegador inteiro por dentro só para abrir a tela. O FORCE é \
                 escrito em Rust e fala direto com o seu computador. É daí que vem a economia.",
            ))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .gap(px(20.))
                    .child(
                        pilha("Saga antiga")
                            .child(do_app(SAGA, "Saga"))
                            .child(
                                andar(130., tema::BORDA, "Um navegador inteiro")
                                    .bg(rgb(tema::REALCE))
                                    .text_color(rgb(tema::TEXTO_APAGADO)),
                            )
                            .child(computador()),
                    )
                    .child(
                        pilha("SAGA FORCE")
                            .child(do_app(tema::ACENTO, "SAGA FORCE, em Rust"))
                            .child(computador()),
                    ),
            )
    }
}

fn titulo() -> Div {
    div()
        .text_size(px(22.))
        .line_height(px(28.))
        .font_weight(PRETO)
        .text_color(rgb(tema::TEXTO_FORTE))
}

fn texto(diz: &'static str) -> Div {
    div().mt(px(6.)).line_height(px(20.)).child(diz)
}

impl Render for Introducao {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tela = self.tela;
        let miolo = match tela {
            0 => Self::ola(),
            1 => self.consumo(window, cx),
            _ => Self::rust(),
        };
        let pontos = (0..QUANTAS).map(|i| {
            let aqui = i == tela;
            let cor = if aqui { tema::ACENTO } else { tema::BORDA };
            div()
                .h(px(7.))
                .w(px(if aqui { 20. } else { 7. }))
                .rounded(px(4.))
                .bg(rgb(cor))
        });
        let ultima = tela + 1 == QUANTAS;
        let espera = tela == 1 && !self.queimou;
        moldura(LARGURA)
            .overflow_hidden()
            .text_size(px(14.))
            .child(
                div()
                    .id("tela-da-introducao")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(miolo),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(10.))
                    .h(px(PE))
                    .px(px(LADO))
                    .child(div().flex().flex_1().gap(px(6.)).children(pontos))
                    .children(tela.checked_sub(1).map(|antes| {
                        botao("voltar", Tom::Comum, None, "Voltar").on_click(
                            cx.listener(move |this, _, window, cx| this.ir(antes, window, cx)),
                        )
                    }))
                    .child(
                        botao(
                            "continuar",
                            Tom::Principal,
                            None,
                            if ultima { "Começar" } else { "Continuar" },
                        )
                        .when(espera, |b| b.opacity(0.4).cursor_default())
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                if espera {
                                    return;
                                }
                                if ultima {
                                    this.acabar(window, cx);
                                } else {
                                    this.ir(tela + 1, window, cx);
                                }
                            },
                        )),
                    ),
            )
    }
}
