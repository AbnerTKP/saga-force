//! A imagem da live. É uma vista à parte porque muda dezenas de vezes por segundo, e o resto da
//! janela não.

use call::{Onde, Quadro, Vitrine};
use gpui::{
    Context, ObjectFit, Pixels, RenderImage, Task, Window, canvas, div, img, prelude::*, px, rgb,
};
use nucleo::tema;
use std::sync::Arc;

pub struct Palco {
    vitrine: Arc<Vitrine>,
    quadro: Option<Arc<RenderImage>>,
    preencher: bool,
    /// O que dizer enquanto nenhum quadro chegou, e o canto do quadro.
    espera: &'static str,
    raio: f32,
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
            espera: "Carregando a transmissão…",
            raio: 0.,
            _chegada: chegada,
        }
    }

    /// A câmera de alguém, dentro de um quadro de canto redondo.
    pub fn de_camera(mut self, preencher: bool) -> Self {
        self.espera = "";
        self.raio = 8.;
        self.preencher = preencher;
        self
    }

    pub fn preencher(&mut self, preencher: bool, cx: &mut Context<Self>) {
        if self.preencher != preencher {
            self.preencher = preencher;
            cx.notify();
        }
    }

    /// O quadro na tela agora, para outra janela mostrar o mesmo.
    pub fn quadro(&self) -> Option<Arc<RenderImage>> {
        self.quadro.clone()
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

/// Fora da tela, a câmera de alguém nem precisa vir.
impl Drop for Palco {
    fn drop(&mut self) {
        self.vitrine.sumiu(Onde::NoApp);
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
            .rounded(px(self.raio))
            .bg(rgb(0x000000))
            .text_color(rgb(tema::TEXTO_APAGADO))
            .child(
                canvas(
                    move |area, window, _| {
                        let pontos = |p: Pixels| (f32::from(p) * window.scale_factor()) as u32;
                        let (largura, altura) = (area.size.width, area.size.height);
                        vitrine.cabe_em(Onde::NoApp, pontos(largura), pontos(altura));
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
                        .rounded(px(self.raio))
                        .object_fit(if self.preencher {
                            ObjectFit::Cover
                        } else {
                            ObjectFit::Contain
                        }),
                ),
                None => d.child(self.espera),
            })
    }
}
