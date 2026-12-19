//! Trocar uma foto ou uma capa: do computador ou do Giphy, e que pedaço dela aparece.

use crate::{
    comum::Comum,
    config::folha::{apertar, com_nome, miudo},
    dados::{Dados, Tipo},
    dialogos::miolo,
    gifs,
    imagens::{Acervo, Carregar, Como, Pedido},
    pecas::{Tom, caixa, elo, explica, figura, pe_da_caixa, recado},
    regua::{Mexeu, Regua},
};
use gpui::{
    App, Context, Div, Entity, MouseButton, MouseMoveEvent, ObjectFit, PathPromptOptions, Pixels,
    Point, SharedString, StyledImage, Subscription, Window, div, img, prelude::*, px, rgb, rgba,
};
use nucleo::{
    conversa::tipo_de_imagem,
    enquadramento::ZOOM_MAXIMO,
    protocolo::{Enquadramento, Enquadramentos},
    tema,
};
use servidor::{Erro, Imagem, Servidor};

/// Como cada uma aparece: o nome, o tamanho da prévia e o canto.
struct Jeito {
    rotulo: &'static str,
    tamanho: (f32, f32),
    raio: f32,
}

fn jeito(qual: Imagem) -> Jeito {
    let (rotulo, tamanho, raio) = match qual {
        Imagem::MinhaFoto => ("Sua foto", (84., 84.), 42.),
        Imagem::MeuBanner => ("Sua capa", (210., 84.), 8.),
        Imagem::FotoDoServidor => ("Foto do servidor", (84., 84.), 20.),
        Imagem::BannerDoServidor => ("Capa do servidor", (210., 84.), 8.),
    };
    Jeito {
        rotulo,
        tamanho,
        raio,
    }
}

fn e_foto(qual: Imagem) -> bool {
    matches!(qual, Imagem::MinhaFoto | Imagem::FotoDoServidor)
}

/// A imagem que está valendo e o enquadramento dela.
fn de_agora(qual: Imagem, dados: &Dados) -> Option<(String, Option<Enquadramento>)> {
    let eu = dados.eu();
    let (nome, quadros): (_, Enquadramentos) = match qual {
        Imagem::MinhaFoto => (&eu.foto, eu.enquadramento),
        Imagem::MeuBanner => (&eu.banner, eu.enquadramento),
        Imagem::FotoDoServidor => {
            let s = dados.atual()?;
            (&s.foto, s.enquadramento)
        }
        Imagem::BannerDoServidor => {
            let s = dados.atual()?;
            (&s.banner, s.enquadramento)
        }
    };
    let quadro = if e_foto(qual) {
        quadros.foto
    } else {
        quadros.banner
    };
    Some((nome.clone()?, quadro))
}

pub struct EscolherImagem {
    comum: Comum,
    qual: Imagem,
    ocupado: bool,
    _ouve: Subscription,
}

impl EscolherImagem {
    pub fn nova(comum: &Comum, qual: Imagem, cx: &mut Context<Self>) -> Self {
        Self {
            comum: comum.clone(),
            qual,
            ocupado: false,
            _ouve: cx.observe(&comum.dados, |_, _, cx| cx.notify()),
        }
    }

    fn mudar(
        &mut self,
        pedido: impl FnOnce(Servidor) -> Result<(), Erro> + Send + 'static,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if std::mem::replace(&mut self.ocupado, true) {
            return;
        }
        self.comum.clone().perguntar(
            pedido,
            |this: &mut Self, resposta, _, cx| {
                this.ocupado = false;
                match resposta {
                    Ok(()) => this.comum.dados.update(cx, Dados::recarregar_sessao),
                    Err(erro) => this.comum.recado(Tipo::Erro, erro.texto, cx),
                }
                cx.notify();
            },
            window,
            cx,
        );
        cx.notify();
    }

    fn do_computador(&mut self, window: &Window, cx: &mut Context<Self>) {
        let escolha = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Escolher".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(caminhos))) = escolha.await else {
                return;
            };
            let Some(caminho) = caminhos.into_iter().next() else {
                return;
            };
            let bytes = cx
                .background_spawn(async move { std::fs::read(caminho) })
                .await
                .ok()
                .filter(|b| tipo_de_imagem(b).is_some());
            let _ = this.update_in(cx, |this, window, cx| match bytes {
                Some(bytes) => {
                    let qual = this.qual;
                    this.mudar(move |s| s.trocar_imagem(qual, bytes), window, cx);
                }
                None => {
                    let texto = "Esse arquivo não é uma imagem PNG, JPEG, GIF ou WebP.";
                    this.comum.recado(Tipo::Erro, texto, cx);
                }
            });
        })
        .detach();
    }

    fn do_giphy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (este, qual, comum) = (cx.weak_entity(), self.qual, self.comum.clone());
        let aqui = window.window_handle();
        window.defer(cx, move |window, cx| {
            gifs::escolher(&comum, window, cx, move |gif, cx| {
                let este = este.clone();
                let _ = aqui.update(cx, |_, window, cx| {
                    let _ = este.update(cx, |this, cx| {
                        this.mudar(move |s| s.usar_gif(qual, &gif.arquivo), window, cx);
                    });
                });
            });
        });
    }
}

impl Render for EscolherImagem {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let qual = self.qual;
        let Jeito {
            rotulo,
            tamanho,
            raio,
        } = jeito(qual);
        let agora = de_agora(qual, self.comum.dados.read(cx));
        let livre = !self.ocupado;
        let sem = move || {
            div()
                .flex()
                .items_center()
                .justify_center()
                .w(px(tamanho.0))
                .h(px(tamanho.1))
                .rounded(px(raio))
                .bg(rgb(tema::FUNDO))
                .border_1()
                .border_dashed()
                .border_color(rgb(tema::BORDA))
                .child(explica("sem imagem").text_size(px(12.)))
                .into_any_element()
        };
        let previa = match &agora {
            Some((nome, quadro)) => figura(Acervo::url(nome, cx), tamanho, *quadro, sem)
                .rounded(px(raio))
                .into_any_element(),
            None => sem(),
        };
        let trocar = match () {
            () if self.ocupado => "Enviando…",
            () if agora.is_some() => "Trocar",
            () => "Escolher",
        };
        let botoes = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.))
            .child(miudo(apertar(
                "trocar",
                Tom::Comum,
                trocar,
                livre,
                cx.listener(|this, _, window, cx| this.do_computador(window, cx)),
            )))
            .child(miudo(apertar(
                "gif",
                Tom::Comum,
                "GIF",
                livre,
                cx.listener(|this, _, window, cx| this.do_giphy(window, cx)),
            )))
            .children(agora.map(|(nome, quadro)| {
                let comum = self.comum.clone();
                miudo(apertar(
                    "enquadrar",
                    Tom::Comum,
                    "Enquadrar",
                    livre,
                    move |_, window, cx| {
                        let url = Acervo::url(&nome, cx);
                        enquadrar(&comum, qual, url, quadro, window, cx);
                    },
                ))
            }))
            .when(de_agora(qual, self.comum.dados.read(cx)).is_some(), |d| {
                d.child(elo("remover", "remover").ml(px(4.)).on_click(cx.listener(
                    move |this, _, window, cx| {
                        this.mudar(move |s| s.trocar_imagem(qual, Vec::new()), window, cx);
                    },
                )))
            });
        div()
            .id(rotulo)
            .flex()
            .items_center()
            .gap(px(16.))
            .py(px(8.))
            .child(div().flex_none().child(previa))
            .child(com_nome(rotulo, botoes).gap(px(8.)).flex_1())
    }
}

// ---- que pedaço aparece ----

struct Enquadrar {
    comum: Comum,
    qual: Imagem,
    url: SharedString,
    valor: Enquadramento,
    zoom: Entity<Regua>,
    segurando: Option<Point<Pixels>>,
    salvando: bool,
    erro: Option<String>,
    _ouve: Subscription,
}

fn enquadrar(
    comum: &Comum,
    qual: Imagem,
    url: SharedString,
    valor: Option<Enquadramento>,
    window: &mut Window,
    cx: &mut App,
) {
    let valor = valor.unwrap_or_default().limpo();
    let vista = cx.new(|cx| {
        let zoom = cx.new(|cx| Regua::entre(valor.zoom, 1., ZOOM_MAXIMO, 0.05, cx));
        let ouve = cx.subscribe(&zoom, |this: &mut Enquadrar, _, Mexeu(zoom), cx| {
            this.valor.zoom = *zoom;
            cx.notify();
        });
        Enquadrar {
            comum: comum.clone(),
            qual,
            url,
            valor,
            zoom,
            segurando: None,
            salvando: false,
            erro: None,
            _ouve: ouve,
        }
    });
    comum.abrir_caixa(vista, window, cx);
}

impl Enquadrar {
    fn caixa(&self) -> (f32, f32) {
        if e_foto(self.qual) {
            (240., 240.)
        } else {
            (400., 160.)
        }
    }

    fn arrastou(&mut self, e: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(antes) = self.segurando else { return };
        if e.pressed_button != Some(MouseButton::Left) {
            self.segurando = None;
            return;
        }
        let andou = e.position - antes;
        self.valor = self
            .valor
            .arrastado((andou.x.into(), andou.y.into()), self.caixa());
        self.segurando = Some(e.position);
        cx.notify();
    }

    fn salvar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.salvando, true) {
            return;
        }
        self.erro = None;
        let (qual, valor) = (self.qual, self.valor);
        self.comum.clone().perguntar(
            move |s| s.enquadrar(qual, Some(valor)),
            |this: &mut Self, resposta, window, cx| {
                this.salvando = false;
                match resposta {
                    Ok(()) => {
                        this.comum.dados.update(cx, Dados::recarregar_sessao);
                        this.comum.fechar(window, cx);
                    }
                    Err(erro) => this.erro = Some(erro.texto),
                }
                cx.notify();
            },
            window,
            cx,
        );
        cx.notify();
    }

    fn quadro(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let (largura, altura) = self.caixa();
        let pedido = Pedido {
            url: self.url.clone(),
            como: Como::Caber(1200, 1200),
            anima: false,
        };
        let imagem = window.use_asset::<Carregar>(&pedido, cx);
        let dentro = match imagem {
            Some(Ok(imagem)) => {
                let medida = imagem.size(0);
                let medida = (
                    i32::from(medida.width) as f32,
                    i32::from(medida.height) as f32,
                );
                let (canto, tamanho) = self.valor.na_caixa(medida, (largura, altura));
                img(imagem)
                    .absolute()
                    .left(px(canto.0))
                    .top(px(canto.1))
                    .w(px(tamanho.0))
                    .h(px(tamanho.1))
                    .object_fit(ObjectFit::Fill)
                    .into_any_element()
            }
            Some(Err(_)) => explica("Não consegui abrir a imagem.").into_any_element(),
            None => explica("Abrindo…").into_any_element(),
        };
        // Um anel grosso em volta do círculo escurece os cantos que não aparecem.
        let anel = 60.;
        div()
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .w(px(largura))
            .h(px(altura))
            .overflow_hidden()
            .bg(rgb(tema::FUNDO))
            .cursor_grab()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &gpui::MouseDownEvent, _, _| {
                    this.segurando = Some(e.position);
                }),
            )
            .child(dentro)
            .when(self.qual == Imagem::MinhaFoto, |d| {
                d.child(
                    div()
                        .absolute()
                        .left(px(-anel))
                        .top(px(-anel))
                        .size(px(largura + anel * 2.))
                        .rounded_full()
                        .border(px(anel))
                        .border_color(rgba(0x110d0dcc)),
                )
            })
    }
}

impl Render for Enquadrar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let fecha = self.comum.clone();
        let titulo = if e_foto(self.qual) {
            "Enquadrar a foto"
        } else {
            "Enquadrar a capa"
        };
        let quadro = self.quadro(window, cx);
        caixa(titulo, 440., move |_, w, cx| fecha.fechar(w, cx))
            .on_mouse_move(cx.listener(Self::arrastou))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.segurando = None),
            )
            .child(
                miolo()
                    .child(div().flex().justify_center().child(quadro))
                    .child(com_nome(
                        "Aproximação",
                        div().flex().child(self.zoom.clone()),
                    ))
                    .child(explica(
                        "Arraste a imagem para escolher o que aparece. Ela não é cortada: o \
                         arquivo fica como veio, e um GIF continua animado.",
                    ))
                    .children(self.erro.clone().map(recado))
                    .child(
                        pe_da_caixa()
                            .child(apertar(
                                "normal",
                                Tom::Fantasma,
                                "Voltar ao normal",
                                true,
                                cx.listener(|this, _, _, cx| {
                                    this.valor = Enquadramento::default();
                                    this.zoom.update(cx, |z, cx| z.por(1., cx));
                                    cx.notify();
                                }),
                            ))
                            .child(apertar(
                                "salvar",
                                Tom::Principal,
                                if self.salvando {
                                    "Salvando…"
                                } else {
                                    "Salvar"
                                },
                                !self.salvando,
                                cx.listener(|this, _, window, cx| this.salvar(window, cx)),
                            )),
                    ),
            )
    }
}
