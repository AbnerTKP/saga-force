//! O cartão de escolher o que transmitir: a tela ou janela, a qualidade e o som.

use crate::{
    computador,
    comum::Comum,
    icones::{self, icone},
    pecas::{FORTE, Tom, botao, caixa, explica, marcar, pe_da_caixa, rotulo},
};
use call::{Fonte, Fotografo, TipoDeFonte, fontes};
use gpui::{
    AnyElement, App, Context, Div, ElementId, ObjectFit, RenderImage, Stateful, StyledImage, Task,
    Window, div, img, prelude::*, px, rgb,
};
use image::{Frame, RgbaImage};
use nucleo::{qualidade::Qualidade, tema};
use std::{collections::HashMap, sync::Arc};

const LARGURA: f32 = 640.;

/// Como a fonte está agora e, sendo uma janela, o ícone do programa.
#[derive(Default)]
struct Retrato {
    foto: Option<Arc<RenderImage>>,
    icone: Option<Arc<RenderImage>>,
}

impl Retrato {
    fn de(fonte: &Fonte, fotografo: &mut Fotografo) -> Self {
        let pronta = |bgra| Arc::new(RenderImage::new(vec![Frame::new(bgra)]));
        let foto = fotografo
            .foto(fonte)
            .and_then(|m| RgbaImage::from_raw(m.largura, m.altura, m.pontos));
        let icone = (fonte.tipo == TipoDeFonte::Janela)
            .then(|| computador::icone_da_janela(fonte.id as isize))
            .flatten()
            .map(|mut icone| {
                for ponto in icone.pixels_mut() {
                    ponto.0.swap(0, 2);
                }
                icone
            });
        Self {
            foto: foto.map(pronta),
            icone: icone.map(pronta),
        }
    }
}

struct Escolha {
    comum: Comum,
    berserk: bool,
    /// `None` enquanto se procura.
    fontes: Option<Vec<Fonte>>,
    /// Chegam uma a uma, na ordem da lista.
    retratos: HashMap<usize, Retrato>,
    escolhida: usize,
    qualidade: Qualidade,
    som: bool,
    /// No Mac, não achar tela nenhuma é falta de licença.
    no_mac: bool,
    _procura: Option<Task<()>>,
}

impl Comum {
    pub fn transmitir_ou_parar(&self, window: &mut Window, cx: &mut App) {
        let chamada = self.chamada.read(cx);
        if chamada.estado.transmitindo {
            return chamada.call.parar_de_transmitir();
        }
        if !chamada.dentro() {
            return;
        }
        let vista = cx.new(|cx| {
            let achadas = cx.background_spawn(async { fontes() });
            let procura = cx.spawn(async move |this, cx| {
                let achadas = achadas.await;
                let mostra = this.update(cx, |this: &mut Escolha, cx| {
                    this.fontes = Some(achadas.clone());
                    cx.notify();
                });
                if mostra.is_err() {
                    return;
                }
                let mut fotografo = Fotografo::default();
                for (i, fonte) in achadas.into_iter().enumerate() {
                    let tirar = cx.background_spawn(async move {
                        (Retrato::de(&fonte, &mut fotografo), fotografo)
                    });
                    let retrato;
                    (retrato, fotografo) = tirar.await;
                    let mostra = this.update(cx, |this, cx| {
                        this.retratos.insert(i, retrato);
                        cx.notify();
                    });
                    // Fecharam o cartão: não há para quem fotografar o resto.
                    if mostra.is_err() {
                        return;
                    }
                }
            });
            Escolha::nova(self.clone(), Some(procura), cx)
        });
        self.abrir_caixa(vista, window, cx);
    }

    #[cfg(feature = "foto")]
    pub fn escolher_sem_licenca(&self, window: &mut Window, cx: &mut App) {
        let vista = cx.new(|cx| Escolha {
            fontes: Some(Vec::new()),
            no_mac: true,
            ..Escolha::nova(self.clone(), None, cx)
        });
        self.abrir_caixa(vista, window, cx);
    }

    #[cfg(feature = "foto")]
    pub fn escolher_de_mentira(&self, window: &mut Window, cx: &mut App) {
        let fonte = |tipo, id, titulo: &str| Fonte {
            tipo,
            id,
            titulo: titulo.into(),
        };
        // A segunda janela fica sem foto, como uma minimizada.
        let retrato = |i: usize, (l, a): (u32, u32)| {
            let cor = [40 + 40 * i as u8, 60, 190 - 30 * i as u8];
            let foto = RgbaImage::from_fn(l, a, |x, y| {
                let luz = if (x / 20 + y / 20) % 2 == 0 { 1 } else { 2 };
                image::Rgba([cor[0] / luz, cor[1] / luz, cor[2] / luz, 255])
            });
            let pronta = |i| Some(Arc::new(RenderImage::new(vec![Frame::new(i)])));
            let icone = RgbaImage::from_pixel(16, 16, image::Rgba([80, 200, 255, 255]));
            let retrato = Retrato {
                foto: pronta(foto),
                icone: (i > 1).then(|| pronta(icone)).flatten(),
            };
            (i, retrato)
        };
        let vista = cx.new(|cx| Escolha {
            retratos: HashMap::from([
                retrato(0, (320, 180)),
                retrato(1, (120, 180)),
                retrato(2, (240, 180)),
                retrato(4, (320, 100)),
            ]),
            fontes: Some(vec![
                fonte(TipoDeFonte::Tela, 0, "Tela 1"),
                fonte(TipoDeFonte::Tela, 1, "Tela 2"),
                fonte(TipoDeFonte::Janela, 2, "Um jogo"),
                fonte(
                    TipoDeFonte::Janela,
                    3,
                    "Um navegador com um título que não acaba nunca, como todo título de navegador",
                ),
                fonte(TipoDeFonte::Janela, 4, "Um editor"),
            ]),
            ..Escolha::nova(self.clone(), None, cx)
        });
        self.abrir_caixa(vista, window, cx);
    }
}

impl Escolha {
    fn nova(comum: Comum, procura: Option<Task<()>>, cx: &mut Context<Self>) -> Self {
        let berserk = comum.dados.read(cx).eu().turbo;
        let ajustes = comum.dados.read(cx).ajustes();
        let guardada = ajustes.qualidade.filter(|q| {
            let mut pode = Qualidade::disponiveis(berserk).iter();
            pode.any(|p| p == q)
        });
        let som = !ajustes.live_sem_som;
        Self {
            comum,
            berserk,
            fontes: None,
            retratos: HashMap::new(),
            escolhida: 0,
            qualidade: guardada.unwrap_or(if berserk {
                Qualidade::P1080Q30
            } else {
                Qualidade::P720Q30
            }),
            som,
            no_mac: cfg!(target_os = "macos"),
            _procura: procura,
        }
    }

    fn transmitir(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut achadas = self.fontes.take().into_iter().flatten();
        if let Some(fonte) = achadas.nth(self.escolhida) {
            let (qualidade, som) = (self.qualidade, self.som);
            self.comum.dados.update(cx, |d, cx| {
                let ajustes = d.ajustar(cx);
                ajustes.qualidade = Some(qualidade);
                ajustes.live_sem_som = !som;
            });
            let call = &self.comum.chamada.read(cx).call;
            call.transmitir(fonte, qualidade, som);
        }
        self.comum.clone().fechar(window, cx);
    }

    fn linhas(&self, tipo: TipoDeFonte, cx: &Context<Self>) -> Vec<AnyElement> {
        self.fontes
            .iter()
            .flatten()
            .enumerate()
            .filter(|(_, f)| f.tipo == tipo)
            .map(|(i, f)| {
                let retrato = self.retratos.get(&i);
                let foto = retrato.and_then(|r| r.foto.clone());
                let icone_dela = retrato.and_then(|r| r.icone.clone());
                let generico = || icone(icones::TELA, 14.).text_color(rgb(tema::TEXTO_APAGADO));
                opcao(("fonte", i), self.escolhida == i)
                    .flex_col()
                    .items_start()
                    .gap(px(6.))
                    .h_auto()
                    .p(px(6.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .w_full()
                            .h(px(104.))
                            .rounded(px(5.))
                            .overflow_hidden()
                            .bg(rgb(tema::FUNDO))
                            .child(match foto {
                                Some(foto) => img(foto)
                                    .size_full()
                                    .rounded(px(5.))
                                    .object_fit(ObjectFit::Contain)
                                    .into_any_element(),
                                None => icone(icones::TELA, 26.)
                                    .text_color(rgb(tema::BORDA))
                                    .into_any_element(),
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .w_full()
                            .px(px(2.))
                            .text_size(px(12.5))
                            .child(match icone_dela {
                                Some(dela) => img(dela).size(px(16.)).into_any_element(),
                                None => generico().into_any_element(),
                            })
                            .child(div().flex_1().min_w_0().truncate().child(f.titulo.clone())),
                    )
                    .on_click(cx.listener(move |this, e: &gpui::ClickEvent, window, cx| {
                        this.escolhida = i;
                        if e.click_count() == 2 {
                            this.transmitir(window, cx);
                        }
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect()
    }
}

impl Render for Escolha {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let telas = self.linhas(TipoDeFonte::Tela, cx);
        let janelas = self.linhas(TipoDeFonte::Janela, cx);
        let achou = !telas.is_empty() || !janelas.is_empty();
        let procurando = self.fontes.is_none();
        let (fecha, cancela) = (self.comum.clone(), self.comum.clone());
        let disponiveis = Qualidade::disponiveis(self.berserk).iter().enumerate();
        caixa("O que você quer mostrar?", LARGURA, move |_, w, cx| {
            fecha.fechar(w, cx);
        })
        .max_h(px(620.))
        .child(
            div()
                .flex()
                .flex_col()
                .min_h_0()
                .px(px(20.))
                .pt(px(12.))
                .pb(px(20.))
                .child(
                    div()
                        .id("fontes")
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h(px(120.))
                        .gap(px(4.))
                        .overflow_y_scroll()
                        .when(procurando, |d| {
                            d.child(explica("Procurando telas e janelas…"))
                        })
                        .when(!procurando && !achou, |d| {
                            d.child(if self.no_mac {
                                sem_licenca()
                            } else {
                                explica("Não achei nenhuma tela para transmitir.")
                            })
                        })
                        .when(!telas.is_empty(), |d| {
                            d.child(rotulo("TELAS").pb(px(4.))).child(grade(telas))
                        })
                        .when(!janelas.is_empty(), |d| {
                            d.child(rotulo("JANELAS").pt(px(10.)).pb(px(4.)))
                                .child(grade(janelas))
                        }),
                )
                .child(rotulo("QUALIDADE").flex_none().mt(px(16.)).mb(px(8.)))
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .gap(px(6.))
                        .children(disponiveis.map(|(i, &q)| {
                            opcao(("qualidade", i), self.qualidade == q)
                                .flex_1()
                                .justify_center()
                                .child(q.nome())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.qualidade = q;
                                    cx.notify();
                                }))
                        })),
                )
                .child(
                    marcar("com-som", self.som, "Mandar também o som do computador")
                        .flex_none()
                        .mt(px(10.))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.som = !this.som;
                            cx.notify();
                        })),
                )
                .child(
                    pe_da_caixa()
                        .child(
                            botao("cancelar", Tom::Comum, None, "Cancelar")
                                .on_click(move |_, w, cx| cancela.fechar(w, cx)),
                        )
                        .when(achou, |d| {
                            d.child(
                                botao(
                                    "transmitir",
                                    Tom::Principal,
                                    Some(icones::TELA),
                                    "Transmitir",
                                )
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.transmitir(window, cx)),
                                ),
                            )
                        }),
                ),
        )
    }
}

/// A linha velha da lista do macOS guarda a assinatura da versão anterior, e continua negando mesmo ligada.
fn sem_licenca() -> Div {
    let passos = [
        "Abra Ajustes do Sistema › Privacidade e Segurança › Gravação do Áudio do Sistema e da Tela.",
        "Ache o SAGA FORCE na lista e tire-o pelo botão −. Só desligar e ligar a chave costuma não \
         bastar.",
        "Feche este cartão e peça para transmitir de novo: aí o macOS pergunta se pode.",
        "Saia do app por completo, com ⌘Q, e abra de novo.",
    ];
    let abre = "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture";
    let passos = passos.into_iter().enumerate().map(|(i, passo)| {
        div()
            .flex()
            .gap(px(8.))
            .text_size(px(14.))
            .line_height(px(20.))
            .child(div().flex_none().child(format!("{}.", i + 1)))
            .child(div().flex_1().min_w_0().child(passo))
    });
    div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(explica(
            "O macOS não está deixando o SAGA FORCE ver as telas.",
        ))
        .children(passos)
        .child(
            div().flex().child(
                botao("ajustes-do-mac", Tom::Principal, None, "Abrir Ajustes")
                    .on_click(move |_, _, cx| cx.open_url(abre)),
            ),
        )
}

/// Três por linha.
fn grade(casas: Vec<AnyElement>) -> Div {
    div()
        .grid()
        .grid_cols(3)
        .flex_none()
        .gap(px(10.))
        .children(casas)
}

fn opcao(id: impl Into<ElementId>, escolhida: bool) -> Stateful<Div> {
    let (borda, fundo, cor) = if escolhida {
        (tema::ACENTO, tema::REALCE, tema::TEXTO_FORTE)
    } else {
        (tema::REALCE, tema::CAIXA, tema::TEXTO)
    };
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(10.))
        .h(px(40.))
        .px(px(12.))
        .rounded(px(8.))
        .border_2()
        .border_color(rgb(borda))
        .bg(rgb(fundo))
        .text_size(px(14.))
        .font_weight(FORTE)
        .text_color(rgb(cor))
        .cursor_pointer()
        .tab_index(0)
        .hover(|s| s.bg(rgb(tema::REALCE)))
        .focus_visible(|s| s.border_color(rgb(tema::FOCO)))
}
