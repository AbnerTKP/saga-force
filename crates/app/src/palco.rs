//! A imagem da live. É uma vista à parte porque muda dezenas de vezes por segundo, e o resto da
//! janela não.

use call::{Quadro, Vitrine};
use gpui::{
    Context, ObjectFit, Pixels, RenderImage, Task, Window, canvas, div, img, prelude::*, rgb,
};
use nucleo::tema;
use std::sync::Arc;

pub struct Palco {
    vitrine: Arc<Vitrine>,
    quadro: Option<Arc<RenderImage>>,
    preencher: bool,
    _chegada: Task<()>,
}

impl Palco {
    pub fn novo(vitrine: Arc<Vitrine>, window: &Window, cx: &mut Context<Self>) -> Self {
        let recebe = vitrine.clone();
        let chegada = cx.spawn_in(window, async move |this, cx| {
            loop {
                let quadro = recebe.proximo().await;
                let seguiu = this.update_in(cx, |this, window, cx| this.trocar(quadro, window, cx));
                if seguiu.is_err() {
                    break;
                }
            }
        });
        Self {
            vitrine,
            quadro: None,
            preencher: false,
            _chegada: chegada,
        }
    }

    pub fn preencher(&mut self, preencher: bool, cx: &mut Context<Self>) {
        self.preencher = preencher;
        cx.notify();
    }

    pub fn trocar(&mut self, quadro: Quadro, window: &mut Window, cx: &mut Context<Self>) {
        let Some(imagem) = image::RgbaImage::from_raw(quadro.largura, quadro.altura, quadro.bgra)
        else {
            return;
        };
        let nova = Arc::new(RenderImage::new(vec![image::Frame::new(imagem)]));
        // Sem isto, cada quadro da live ficaria para sempre na memória da placa de vídeo.
        if let Some(velha) = self.quadro.replace(nova) {
            cx.drop_image(velha, Some(window));
        }
        cx.notify();
    }

    pub fn esvaziar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(velha) = self.quadro.take() {
            cx.drop_image(velha, Some(window));
            cx.notify();
        }
    }
}

impl Render for Palco {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let vitrine = self.vitrine.clone();
        div()
            .relative()
            .flex()
            .size_full()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .bg(rgb(0x000000))
            .text_color(rgb(tema::TEXTO_APAGADO))
            .child(
                canvas(
                    move |area, window, _| {
                        let pontos = |p: Pixels| (f32::from(p) * window.scale_factor()) as u32;
                        vitrine.cabe_em(pontos(area.size.width), pontos(area.size.height));
                    },
                    |_, (), _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .map(|d| match &self.quadro {
                Some(quadro) => d.child(
                    // Fora do fluxo: dentro dele, a proporção da imagem alargaria a janela toda.
                    img(quadro.clone())
                        .absolute()
                        .inset_0()
                        .size_full()
                        .object_fit(if self.preencher {
                            ObjectFit::Cover
                        } else {
                            ObjectFit::Contain
                        }),
                ),
                None => d.child("Carregando a transmissão…"),
            })
    }
}
