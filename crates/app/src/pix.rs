//! O cartão "ajude a manter a Saga no ar": aparece toda vez que se entra na conta, se o servidor tem
//! Pix. O código vem pronto de lá, e o QR é desenhado aqui: buscar a imagem num site seria pedir a
//! um estranho o caminho do dinheiro.

use crate::{
    comum::Comum,
    icones::{self, icone},
    pecas::{FORTE, NEGRITO, Tom, botao_de_icone, botao_miudo},
};
use gpui::{
    App, Bounds, ClipboardItem, Context, Window, canvas, div, fill, point, prelude::*, px, rgb,
};
use nucleo::tema;
use qrcodegen::{QrCode, QrCodeEcc};

/// A câmera do celular lê isto da tela a um palmo de distância.
const LADO: f32 = 128.;
/// A câmera precisa de um contorno branco para achar o QR.
const MARGEM: i32 = 3;

struct Cartao {
    comum: Comum,
    codigo: String,
    qr: Qr,
    copiado: bool,
}

/// Os pedaços escuros de cada linha, em módulos: a coluna, a linha e quantos vêm seguidos.
#[derive(Clone)]
struct Qr {
    lado: i32,
    escuros: Vec<(i32, i32, i32)>,
}

impl Qr {
    fn de(codigo: &str) -> Option<Self> {
        let qr = QrCode::encode_text(codigo, QrCodeEcc::Medium).ok()?;
        let lado = qr.size();
        let mut escuros: Vec<(i32, i32, i32)> = Vec::new();
        for y in 0..lado {
            for x in (0..lado).filter(|x| qr.get_module(*x, y)) {
                match escuros.last_mut() {
                    Some((desde, linha, quantos)) if *linha == y && *desde + *quantos == x => {
                        *quantos += 1;
                    }
                    _ => escuros.push((x, y, 1)),
                }
            }
        }
        Some(Self { lado, escuros })
    }

    fn desenho(&self) -> impl IntoElement + use<> {
        let qr = self.clone();
        canvas(
            |_, _, _| (),
            move |area, (), window, _| {
                let caixa = (qr.lado + 2 * MARGEM) as f32;
                let escala = window.scale_factor();
                // Na beirada de um ponto da tela: borda borrada atrapalha a câmera.
                let ate = |modulo: i32| {
                    let ponto = (modulo + MARGEM) as f32 * LADO * escala / caixa;
                    px(ponto.round() / escala)
                };
                for (x, y, quantos) in &qr.escuros {
                    let de = area.origin + point(ate(*x), ate(*y));
                    let fim = area.origin + point(ate(x + quantos), ate(y + 1));
                    window.paint_quad(fill(Bounds::from_corners(de, fim), rgb(0x000000)));
                }
            },
        )
        .size_full()
    }
}

/// Pergunta se há Pix e, havendo, põe o cartão no canto. Sem rede, fica para a próxima vez.
pub fn perguntar(comum: &Comum, cx: &mut App) {
    let (comum, servidor) = (comum.clone(), comum.dados.read(cx).servidor.clone());
    cx.spawn(async move |cx| {
        let pergunta = cx.background_spawn(async move { servidor.pix() });
        if let Ok(Some(codigo)) = pergunta.await {
            cx.update(|cx| mostrar(&comum, codigo, cx));
        }
    })
    .detach();
}

pub fn mostrar(comum: &Comum, codigo: String, cx: &mut App) {
    let Some(qr) = Qr::de(&codigo) else { return };
    let cartao = cx.new(|_| Cartao {
        comum: comum.clone(),
        codigo,
        qr,
        copiado: false,
    });
    let cartao = Some(cartao.into());
    comum.camadas.update(cx, |c, cx| c.por_cartao(cartao, cx));
}

impl Cartao {
    fn fechar(&self, cx: &mut Context<Self>) {
        self.comum
            .camadas
            .update(cx, |c, cx| c.por_cartao(None, cx));
    }
}

impl Render for Cartao {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let copiar = if self.copiado {
            "Copiado"
        } else {
            "Copiar código"
        };
        div()
            .id("cartao-do-pix")
            .occlude()
            .flex()
            .w(px(420.))
            .gap(px(12.))
            .p(px(14.))
            .rounded(px(12.))
            .border_1()
            .border_color(rgb(tema::BORDA))
            .bg(rgb(tema::LATERAL))
            .shadow_lg()
            .child(
                div()
                    .flex_none()
                    .size(px(LADO))
                    .rounded(px(8.))
                    .bg(rgb(0xffffff))
                    .child(self.qr.desenho()),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(4.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .text_size(px(11.))
                            .font_weight(NEGRITO)
                            .text_color(rgb(tema::TEXTO_APAGADO))
                            .child(icone(icones::CORACAO, 14.).text_color(rgb(tema::TEXTO_APAGADO)))
                            .child("SAGA · PIX")
                            .child(div().flex_1())
                            .child(
                                botao_de_icone("fechar-o-pix", icones::FECHAR, 22., "Fechar")
                                    .on_click(cx.listener(|this, _, _, cx| this.fechar(cx))),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(15.))
                            .line_height(px(20.))
                            .font_weight(FORTE)
                            .text_color(rgb(tema::TEXTO_FORTE))
                            .child("Ajude a manter a Saga no ar"),
                    )
                    .child(
                        div()
                            .text_size(px(12.5))
                            .line_height(px(17.))
                            .text_color(rgb(tema::TEXTO))
                            .child("Aponte a câmera do app do banco, ou copie o código."),
                    )
                    .child(div().flex_1())
                    .child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .child(
                                // Copiar não fecha: se o banco recusar o colar, o QR ainda serve.
                                botao_miudo("copiar-o-pix", Tom::Principal, copiar).on_click(
                                    cx.listener(|this, _, _, cx| {
                                        let codigo = this.codigo.clone();
                                        cx.write_to_clipboard(ClipboardItem::new_string(codigo));
                                        this.copiado = true;
                                        cx.notify();
                                    }),
                                ),
                            )
                            .child(
                                botao_miudo("agora-nao", Tom::Comum, "Agora não")
                                    .on_click(cx.listener(|this, _, _, cx| this.fechar(cx))),
                            ),
                    ),
            )
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_qr_tem_os_tres_olhos_nos_cantos() {
        let codigo = "00020126360014br.gov.bcb.pix0114112223330001815204000053039865802BR\
                      5910Saga Teste6008Campinas62070503***6304ABCD";
        let qr = Qr::de(codigo).unwrap();
        assert!(qr.lado >= 21 && (qr.lado - 17) % 4 == 0);
        let escuro = |x, y| {
            let mut pedacos = qr.escuros.iter();
            pedacos.any(|(de, linha, n)| *linha == y && (*de..de + n).contains(&x))
        };
        let longe = qr.lado - 7;
        for (x0, y0) in [(0, 0), (longe, 0), (0, longe)] {
            for (x, y) in (0..7).flat_map(|x| (0..7).map(move |y| (x, y))) {
                let borda = x == 0 || y == 0 || x == 6 || y == 6;
                let miolo = (2..=4).contains(&x) && (2..=4).contains(&y);
                assert_eq!(escuro(x0 + x, y0 + y), borda || miolo, "{x0},{y0}: {x},{y}");
            }
        }
    }
}
