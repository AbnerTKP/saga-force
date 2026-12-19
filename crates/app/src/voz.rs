//! O palco da sala de voz: quem está nela, as lives e os controles da call.

use crate::{
    chamada::Cheia,
    comum::Comum,
    icones::{self, icone},
    musica::{avatar_do_bot, selo_do_bot},
    palco::Palco,
    pecas::{
        FORTE, NEGRITO, TENUE, Tom, avatar, botao, botao_de_icone, botao_miudo, dica, explica,
        selo_ao_vivo, som_da_live,
    },
    regua::{Mexeu, Regua},
    sobreposta,
};
use call::Pessoa as NaCall;
use gpui::{
    AnyElement, App, ClickEvent, Context, CursorStyle, Div, Entity, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, SharedString, Stateful, Subscription, Task,
    Window, canvas, div, linear_color_stop, linear_gradient, prelude::*, px, rgb, rgba,
};
use nucleo::{
    flutuante::{Area, Caixa, altura_de},
    musica::nome_da_musica,
    pessoas::Pessoa,
    sobreposta::Quina,
    tema,
};
use std::{collections::BTreeMap, time::Duration};

/// Quanto os controles da live ficam à vista sem ninguém mexer o mouse.
const A_VISTA: Duration = Duration::from_millis(2500);

pub struct Voz {
    comum: Comum,
    /// Os controles por cima da imagem.
    a_vista: bool,
    segurando: bool,
    some: Option<Task<()>>,
    /// O volume da live que está no palco, e de quem ela é.
    volume: Option<(String, Entity<Regua>, Subscription)>,
    /// O espaço em que a live flutua, e a mão que a arrasta ou estica.
    area: Area,
    mao: Option<Mao>,
    /// As câmeras que estão na tela, pela identidade de quem aparece.
    cameras: BTreeMap<String, Entity<Palco>>,
    /// A câmera que cliquei para ver grande.
    foco: Option<String>,
}

/// A live flutuante sendo arrastada, ou puxada por uma quina.
struct Mao {
    quina: Option<Quina>,
    inicio: Caixa,
    mouse: Point<Pixels>,
    agora: Caixa,
}

/// Abaixo desta largura, a barra do quadro que flutua só tem os botões.
const CABE_A_REGUA: f32 = 300.;

impl Voz {
    pub fn nova(comum: Comum, cx: &mut Context<Self>) -> Self {
        cx.observe(&comum.dados, |this, _, cx| {
            // O volume também muda de fora daqui: pelo cartão da lista e por cima do jogo.
            if let Some((dono, regua, _)) = &this.volume {
                let volume = this.comum.volume_da_live(dono, cx);
                regua.update(cx, |r, cx| r.por(volume, cx));
            }
            cx.notify();
        })
        .detach();
        cx.observe(&comum.musica, |_, _, cx| cx.notify()).detach();
        cx.observe(&comum.chamada, |this, _, cx| {
            this.acertar_volume(cx);
            cx.notify();
        })
        .detach();
        Self {
            comum,
            a_vista: false,
            segurando: false,
            some: None,
            volume: None,
            area: Area::default(),
            mao: None,
            cameras: BTreeMap::new(),
            foco: None,
        }
    }

    fn acertar_volume(&mut self, cx: &mut Context<Self>) {
        let dono = self.comum.chamada.read(cx).estado.assistindo.clone();
        if self.volume.as_ref().map(|v| &v.0) == dono.as_ref() {
            return;
        }
        self.volume = dono.map(|dono| {
            let volume = self.comum.volume_da_live(&dono, cx);
            let regua = cx.new(|cx| Regua::nova(volume, cx).clara());
            let quem = dono.clone();
            let ouve = cx.subscribe(&regua, move |this, _, Mexeu(v), cx| {
                this.comum.mudar_volume_da_live(&quem, *v, cx);
            });
            (dono, regua, ouve)
        });
    }

    /// Uma vista para cada câmera ligada, e nenhuma para as que se desligaram.
    fn acertar_cameras(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chamada = self.comum.chamada.read(cx);
        let preencher = self.comum.dados.read(cx).ajustes().preencher_a_live;
        // Com algo na tela inteira, só a câmera que estiver nela aparece.
        let pessoas = chamada.estado.pessoas.iter().filter(|p| p.camera);
        let ligadas = pessoas.filter(|p| match &chamada.tela_cheia {
            None => true,
            Some(Cheia::Live) => false,
            Some(Cheia::Camera(quem)) => p.identidade == *quem,
        });
        let mut ficam = BTreeMap::new();
        let mut novas = Vec::new();
        for p in ligadas {
            match self.cameras.remove(&p.identidade) {
                Some(camera) => {
                    ficam.insert(p.identidade.clone(), camera);
                }
                None => novas.push((p.identidade.clone(), chamada.call.camera(&p.identidade))),
            }
        }
        self.largar_cameras(window, cx);
        for (quem, vitrine) in novas {
            let camera = cx.new(|cx| Palco::novo(vitrine, window, cx).de_camera(preencher));
            ficam.insert(quem, camera);
        }
        for camera in ficam.values() {
            camera.update(cx, |p, cx| p.preencher(preencher, cx));
        }
        self.cameras = ficam;
        let pessoas = &self.comum.chamada.read(cx).estado.pessoas;
        self.foco.take_if(|quem| {
            let mut ligadas = pessoas.iter().filter(|p| p.camera);
            !ligadas.any(|p| p.identidade == *quem)
        });
    }

    /// O palco saiu da tela: câmera que ninguém vê não gasta nem a internet.
    pub fn largar_cameras(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for camera in std::mem::take(&mut self.cameras).into_values() {
            camera.update(cx, |p, cx| p.esvaziar(window, cx));
        }
    }

    fn mostrar_controles(&mut self, cx: &mut Context<Self>) {
        if !self.a_vista {
            self.a_vista = true;
            cx.notify();
        }
        self.some = (!self.segurando).then(|| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(A_VISTA).await;
                let _ = this.update(cx, |this, cx| {
                    this.a_vista = false;
                    cx.notify();
                });
            })
        });
    }

    fn segurar(&mut self, sim: bool, cx: &mut Context<Self>) {
        self.segurando = sim;
        self.mostrar_controles(cx);
    }

    /// O que se sabe de alguém que está na call, mesmo que seja só o nome.
    fn pessoa(&self, p: &NaCall, cx: &App) -> Pessoa {
        let achada = self.comum.dados.read(cx).pessoa(&p.identidade);
        achada.unwrap_or_else(|| Pessoa {
            identidade: p.identidade.clone(),
            conta: nucleo::protocolo::conta_da_identidade(&p.identidade),
            nome: p.nome.clone(),
            ..Default::default()
        })
    }

    /// Esquerdo abre o perfil; direito, as ações. Vale para todo rosto do palco.
    fn clicavel(&self, quem: &Pessoa, d: Stateful<Div>, cx: &Context<Self>) -> Stateful<Div> {
        let (perfil, menu) = (quem.clone(), quem.clone());
        d.cursor_pointer()
            .tooltip(dica(format!(
                "{} — clique para o perfil, botão direito para as opções",
                quem.nome
            )))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.comum.ver_perfil(perfil.clone(), window, cx);
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    this.comum
                        .menu_da_pessoa(menu.clone(), e.position, window, cx);
                }),
            )
    }

    fn rostos(&self, pessoas: &[NaCall], cx: &Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .flex_1()
            .items_center()
            .justify_center()
            .gap(px(16.))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_center()
                    .gap(px(20.))
                    .children(pessoas.iter().map(|p| {
                        let quem = self.pessoa(p, cx);
                        let rosto = div()
                            .id(SharedString::from(p.identidade.clone()))
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(8.))
                            .w(px(112.))
                            .child(
                                div()
                                    .p(px(3.))
                                    .rounded_full()
                                    .border_3()
                                    .border_color(if p.falando {
                                        rgb(tema::VERDE_TEXTO)
                                    } else {
                                        rgba(0)
                                    })
                                    .child(avatar(&quem, 80., cx)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .max_w_full()
                                    .items_center()
                                    .gap(px(5.))
                                    .text_size(px(13.5))
                                    .font_weight(FORTE)
                                    .child(div().min_w_0().truncate().child(quem.nome.clone()))
                                    .children(marcas(p)),
                            );
                        self.clicavel(&quem, rosto, cx)
                    }))
                    .children(self.rosto_do_bot(cx)),
            )
            .child(explica(
                "Só voz por enquanto. Ligue a câmera ou compartilhe a tela.",
            ))
            .into_any_element()
    }

    /// O bot fica na roda como mais um, enquanto toca.
    fn rosto_do_bot(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let sala = self.comum.chamada.read(cx).sala.as_ref()?.id;
        let item = self.comum.musica.read(cx).tocando(sala, cx)?;
        let diz = format!(
            "Música — tocando {}. Clique para o volume e as opções.",
            nome_da_musica(item)
        );
        Some(
            div()
                .id("bot-de-musica")
                .flex()
                .flex_col()
                .items_center()
                .gap(px(8.))
                .w(px(112.))
                .cursor_pointer()
                .tooltip(dica(diz))
                .child(
                    div()
                        .p(px(3.))
                        .rounded_full()
                        .border_3()
                        .border_color(rgba(0))
                        .child(avatar_do_bot(80.)),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(5.))
                        .text_size(px(13.5))
                        .font_weight(FORTE)
                        .child("Música")
                        .child(selo_do_bot()),
                )
                .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                    this.comum.menu_do_bot(sala, e.position(), window, cx);
                }))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        this.comum.menu_do_bot(sala, e.position, window, cx);
                    }),
                ),
        )
    }

    fn escolher_live(&self, no_ar: &[&NaCall], cx: &Context<Self>) -> AnyElement {
        let titulo = match no_ar {
            [uma] => format!("{} está transmitindo", uma.nome),
            varias => format!("{} pessoas estão transmitindo", varias.len()),
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .items_center()
            .justify_center()
            .gap(px(18.))
            .child(
                div()
                    .text_size(px(15.))
                    .font_weight(FORTE)
                    .text_color(rgb(tema::TEXTO_FORTE))
                    .child(titulo),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_center()
                    .gap(px(16.))
                    .children(no_ar.iter().map(|p| {
                        let quem = self.pessoa(p, cx);
                        let dono = p.identidade.clone();
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(10.))
                            .w(px(300.))
                            .px(px(20.))
                            .pt(px(24.))
                            .pb(px(20.))
                            .rounded(px(12.))
                            .bg(rgb(tema::LATERAL))
                            .border_1()
                            .border_color(rgb(tema::REALCE))
                            .child(avatar(&quem, 80., cx))
                            .child(selo_ao_vivo())
                            .child(
                                div()
                                    .max_w_full()
                                    .truncate()
                                    .text_size(px(16.))
                                    .font_weight(NEGRITO)
                                    .text_color(rgb(tema::TEXTO_FORTE))
                                    .child(quem.nome.clone()),
                            )
                            .child(self.quem_assiste(&p.identidade, 2, true, cx))
                            .child(
                                botao(
                                    SharedString::from(format!("assistir {dono}")),
                                    Tom::Principal,
                                    Some(icones::TELA),
                                    "Assistir",
                                )
                                .mt(px(6.))
                                .on_click(cx.listener(
                                    move |this, _, _, cx| this.assistir(Some(dono.clone()), cx),
                                )),
                            )
                    })),
            )
            .into_any_element()
    }

    fn assistir(&self, dono: Option<String>, cx: &App) {
        self.comum.chamada.read(cx).call.assistir(dono);
    }

    /// O olho com quem assiste: os primeiros `nomes`, ou só o número.
    fn quem_assiste(&self, dono: &str, nomes: usize, vazio: bool, cx: &App) -> AnyElement {
        let quem = self.comum.chamada.read(cx).plateia(dono);
        if quem.is_empty() && !vazio {
            return div().into_any_element();
        }
        let sobra = quem.len().saturating_sub(nomes);
        let texto = if quem.is_empty() {
            "ninguém ainda".to_owned()
        } else if nomes == 0 {
            quem.len().to_string()
        } else if sobra > 0 {
            format!("{} +{sobra}", quem[..nomes].join(", "))
        } else {
            quem.join(", ")
        };
        let todos = if quem.is_empty() {
            "Ninguém está assistindo".to_owned()
        } else {
            format!("Assistindo: {}", quem.join(", "))
        };
        div()
            .id(SharedString::from(format!("plateia {dono}")))
            .flex()
            .flex_none()
            .max_w_full()
            .items_center()
            .gap(px(5.))
            .text_size(px(12.))
            .font_weight(FORTE)
            .child(icone(icones::OLHO, 13.).text_color(rgb(tema::TEXTO_APAGADO)))
            .child(div().min_w_0().truncate().child(texto))
            .tooltip(dica(todos))
            .into_any_element()
    }

    // ---- a live no palco ----

    /// A imagem com os controles por cima, que somem sozinhos.
    fn no_palco(&self, dono: &NaCall, cx: &Context<Self>) -> Stateful<Div> {
        let chamada = self.comum.chamada.read(cx);
        let cheia = chamada.tela_cheia.is_some();
        div()
            .id("palco")
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .rounded(px(if cheia { 0. } else { 10. }))
            .child(chamada.palco.clone())
            .on_mouse_move(cx.listener(|this, _, _, cx| this.mostrar_controles(cx)))
            .on_hover(cx.listener(|this, dentro: &bool, _, cx| {
                if !dentro {
                    this.some = None;
                    this.segurando = false;
                    this.a_vista = false;
                    cx.notify();
                }
            }))
            .on_click(cx.listener(|this, e: &ClickEvent, window, cx| {
                if e.click_count() == 2 {
                    this.comum.alternar_tela_cheia(Cheia::Live, window, cx);
                }
            }))
            .when(self.a_vista, |d| {
                d.child(self.controles_de_cima(dono, cx))
                    .child(self.controles_de_baixo(dono, cheia, cx))
            })
    }

    fn controles_de_cima(&self, dono: &NaCall, cx: &Context<Self>) -> impl IntoElement + use<> {
        let quem = self.pessoa(dono, cx);
        let (nome, sair) = if dono.eu {
            (format!("{} (você)", quem.nome), "Fechar a prévia")
        } else {
            (quem.nome.clone(), "Sair da live")
        };
        barra_da_live("de-cima", 180.)
            .top_0()
            .pb(px(28.))
            .on_hover(cx.listener(|this, dentro: &bool, _, cx| this.segurar(*dentro, cx)))
            .child(avatar(&quem, 26., cx))
            .child(
                div()
                    .max_w(px(240.))
                    .truncate()
                    .text_size(px(14.))
                    .font_weight(FORTE)
                    .child(nome),
            )
            .child(selo_ao_vivo().bg(rgba(0x00000073)))
            .child(self.quem_assiste(&dono.identidade, 0, dono.eu, cx))
            .child(div().flex_1())
            .child(
                div()
                    .id("sair-da-live")
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .px(px(12.))
                    .py(px(6.))
                    .rounded(px(8.))
                    .bg(rgba(0x00000099))
                    .hover(|s| s.bg(rgb(tema::BOTAO)))
                    .cursor_pointer()
                    .text_size(px(13.))
                    .font_weight(FORTE)
                    .child(icone(icones::FECHAR, 14.).text_color(rgb(0xffffff)))
                    .child(sair)
                    .on_click(cx.listener(|this, _, window, cx| {
                        cx.stop_propagation();
                        if this.comum.chamada.read(cx).tela_cheia.is_some() {
                            this.comum.alternar_tela_cheia(Cheia::Live, window, cx);
                        }
                        this.assistir(None, cx);
                    })),
            )
    }

    /// O que diz o botão da live por cima do jogo, e se ela está lá.
    fn por_cima(&self, cx: &Context<Self>) -> (&'static str, bool) {
        if self.comum.sobreposta.read(cx).aberta() {
            ("Tirar a live de cima do jogo", true)
        } else {
            ("Pôr a live por cima do jogo", false)
        }
    }

    fn controles_de_baixo(
        &self,
        dono: &NaCall,
        cheia: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let preencher = self.comum.dados.read(cx).ajustes().preencher_a_live;
        let regua = self.volume.as_ref().filter(|_| !dono.eu);
        let por_cima = self.por_cima(cx);
        barra_da_live("de-baixo", 0.)
            .bottom_0()
            .pt(px(28.))
            .on_hover(cx.listener(|this, dentro: &bool, _, cx| this.segurar(*dentro, cx)))
            .children(regua.map(|(quem, regua, _)| {
                let quanto = (regua.read(cx).valor() * 100.).round();
                let quem = quem.clone();
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_size(px(12.))
                    .child(
                        som_da_live("som-do-palco", quanto == 0., 34.)
                            .text_color(rgb(0xffffff))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.comum.alternar_som_da_live(&quem, cx);
                            })),
                    )
                    .child(div().w(px(110.)).child(regua.clone()))
                    .child(format!("{quanto}%"))
            }))
            .child(div().flex_1())
            .child(
                da_live(
                    "preencher",
                    icones::ASPECTO,
                    if preencher {
                        "Mostrar a imagem inteira"
                    } else {
                        "Preencher o quadro, cortando as bordas"
                    },
                    preencher,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.comum.alternar_preencher(cx);
                })),
            )
            .when(!dono.eu && sobreposta::DA, |d| {
                d.child(
                    da_live(
                        "por-cima-do-jogo",
                        icones::PARA_FORA,
                        por_cima.0,
                        por_cima.1,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.comum.alternar_sobreposta(cx);
                    })),
                )
            })
            .child(
                da_live(
                    "tela-cheia",
                    icones::EXPANDIR,
                    "Tela cheia (dois cliques também)",
                    cheia,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    cx.stop_propagation();
                    this.comum.alternar_tela_cheia(Cheia::Live, window, cx);
                })),
            )
    }

    /// A câmera de alguém. Clicar a põe grande, ou a devolve ao lugar.
    fn quadro_da_camera(&self, p: &NaCall, cx: &Context<Self>) -> Stateful<Div> {
        let quem = self.pessoa(p, cx);
        let (dono, menu) = (p.identidade.clone(), quem.clone());
        let nome = if p.eu {
            format!("{} (você)", quem.nome)
        } else {
            quem.nome
        };
        quadro(&format!("camera {}", p.identidade), p.falando)
            .cursor_pointer()
            .children(self.cameras.get(&p.identidade).cloned())
            .child(etiqueta(p, &nome))
            .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                // O segundo clique desfaz o que o primeiro fez com o tamanho dela.
                this.foco = (this.foco.as_ref() != Some(&dono)).then(|| dono.clone());
                if e.click_count() == 2 {
                    let cheia = Cheia::Camera(dono.clone());
                    this.comum.alternar_tela_cheia(cheia, window, cx);
                }
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    this.comum
                        .menu_da_pessoa(menu.clone(), e.position, window, cx);
                }),
            )
    }

    fn quadro_de_voz(&self, p: &NaCall, rosto: f32, cx: &Context<Self>) -> Stateful<Div> {
        let quem = self.pessoa(p, cx);
        let quadro = quadro(&p.identidade, p.falando)
            .child(avatar(&quem, rosto, cx))
            .child(etiqueta(p, &quem.nome));
        self.clicavel(&quem, quadro, cx)
    }

    /// Câmeras ligadas e nenhuma live: todo mundo do mesmo tamanho.
    fn grade(&self, pessoas: &[NaCall], cx: &Context<Self>) -> impl IntoElement + use<> {
        let colunas = match pessoas.len() {
            1 => 1,
            2..=4 => 2,
            5..=9 => 3,
            _ => 4,
        };
        let linhas = pessoas.len().div_ceil(colunas);
        let quadros: Vec<_> = pessoas
            .iter()
            .map(|p| {
                if p.camera {
                    self.quadro_da_camera(p, cx)
                } else {
                    self.quadro_de_voz(p, 80., cx)
                }
            })
            .collect();
        div()
            .grid()
            .grid_cols(colunas as u16)
            .grid_rows(linhas as u16)
            .flex_1()
            .min_h_0()
            .gap(px(8.))
            .children(quadros)
    }

    /// Quem está na call, embaixo do que está grande.
    fn fita(&self, pessoas: &[NaCall], cx: &Context<Self>) -> impl IntoElement + use<> {
        let assistindo = self.comum.chamada.read(cx).estado.assistindo.clone();
        let quadros: Vec<_> = pessoas
            .iter()
            .flat_map(|p| {
                let live = p.transmitindo.then(|| {
                    self.quadro_da_live(p, assistindo.as_deref() == Some(&p.identidade), cx)
                });
                let grande = assistindo.is_none() && self.foco.as_ref() == Some(&p.identidade);
                let pessoa = if p.camera && !grande {
                    Some(self.quadro_da_camera(p, cx))
                } else if live.is_none() && !grande {
                    Some(self.quadro_de_voz(p, 34., cx))
                } else {
                    None
                };
                let pessoa = pessoa.map(|q| q.w(px(180.)).into_any_element());
                live.into_iter().chain(pessoa)
            })
            .collect();
        div()
            .id("fita")
            .flex()
            .flex_none()
            .gap(px(8.))
            .h(px(110.))
            .overflow_x_scroll()
            .children(quadros)
    }

    fn quadro_da_live(&self, p: &NaCall, vendo: bool, cx: &Context<Self>) -> AnyElement {
        let quem = self.pessoa(p, cx);
        let dono = p.identidade.clone();
        quadro(&p.identidade, false)
            .justify_start()
            .w(px(220.))
            .gap(px(11.))
            .px(px(12.))
            .border_color(rgb(if vendo { tema::ACENTO } else { tema::BORDA }))
            .when(vendo, |d| {
                d.bg(rgba(TENUE))
                    .tooltip(dica("Esta é a live que está no palco"))
            })
            .child(avatar(&quem, 46., cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .items_start()
                    .gap(px(4.))
                    .child(if vendo {
                        crate::pecas::selo("ASSISTINDO", tema::VERDE_TEXTO, 0x2ea36a29)
                            .text_size(px(9.5))
                    } else {
                        selo_ao_vivo()
                    })
                    .child(
                        div()
                            .w_full()
                            .truncate()
                            .text_size(px(14.))
                            .font_weight(NEGRITO)
                            .text_color(rgb(tema::TEXTO_FORTE))
                            .child(quem.nome),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .when(!vendo, |d| {
                                d.child(
                                    div()
                                        .text_size(px(12.))
                                        .font_weight(FORTE)
                                        .text_color(rgb(tema::ACENTO_TEXTO))
                                        .child("Assistir"),
                                )
                            })
                            .child(self.quem_assiste(&dono, 0, p.eu && vendo, cx)),
                    ),
            )
            .when(!vendo, |d| {
                d.cursor_pointer()
                    .hover(|s| s.bg(rgb(tema::REALCE)).border_color(rgb(tema::ACENTO)))
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.assistir(Some(dono.clone()), cx)),
                    )
            })
            .into_any_element()
    }

    // ---- as peças que aparecem sobre o chat ----

    /// A linha no alto do chat que lembra que a call continua noutra sala.
    pub fn faixa(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let chamada = self.comum.chamada.read(cx);
        let sala = chamada.sala.as_ref()?;
        let pessoas = &chamada.estado.pessoas;
        let todos: Vec<_> = pessoas.iter().map(|p| p.nome.as_str()).collect();
        let sobra = pessoas.len().saturating_sub(4);
        let no_ar = pessoas.iter().filter(|p| p.transmitindo).count();
        let assistindo = chamada.estado.assistindo.as_deref();
        let assistindo = assistindo.and_then(|id| chamada.pessoa(id));
        let diz = match (assistindo, no_ar) {
            (Some(p), _) => Some(format!("assistindo {}", p.nome)),
            (None, 0) => None,
            (None, n) => Some(format!("{n} compartilhando")),
        };
        let fora = self.comum.dados.read(cx).servidor.grupo() != Some(sala.servidor);
        let tocando = self.comum.musica.read(cx).tocando(sala.id, cx);
        let tocando = tocando.map(nome_da_musica);
        let rostos: Vec<_> = pessoas
            .iter()
            .take(4)
            .enumerate()
            .map(|(i, p)| {
                div()
                    .when(i > 0, |d| d.ml(px(-6.)))
                    .p(px(2.))
                    .rounded_full()
                    .bg(rgb(tema::LATERAL))
                    .child(avatar(&self.pessoa(p, cx), 22., cx))
            })
            .collect();
        Some(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(8.))
                .mx(px(16.))
                .mt(px(8.))
                .p(px(8.))
                .pl(px(12.))
                .rounded(px(10.))
                .bg(rgb(tema::LATERAL))
                .border_1()
                .border_color(rgb(tema::REALCE))
                .child(icone(icones::ALTO_FALANTE, 15.).text_color(rgb(tema::ACENTO_TEXTO)))
                .child(
                    div()
                        .flex_none()
                        .max_w(px(160.))
                        .truncate()
                        .text_size(px(14.))
                        .font_weight(NEGRITO)
                        .text_color(rgb(tema::TEXTO_FORTE))
                        .child(sala.nome.clone()),
                )
                .when(fora, |d| {
                    d.child(explica(format!("· {}", sala.nome_do_servidor)))
                })
                .child(
                    div()
                        .id("rostos")
                        .flex()
                        .flex_none()
                        .items_center()
                        .children(rostos)
                        .when(sobra > 0, |d| {
                            d.child(explica(format!("+{sobra}")).ml(px(4.)).text_size(px(11.)))
                        })
                        .tooltip(dica(todos.join(", "))),
                )
                .children(tocando.map(|musica| {
                    div()
                        .id("musica-da-call")
                        .flex()
                        .min_w_0()
                        .max_w(px(340.))
                        .items_center()
                        .gap(px(6.))
                        .px(px(10.))
                        .py(px(4.))
                        .rounded(px(12.))
                        .bg(rgba(0x2ea36a29))
                        .text_size(px(13.))
                        .font_weight(FORTE)
                        .text_color(rgb(tema::VERDE_TEXTO))
                        .tooltip(dica(format!("Tocando: {musica}")))
                        .child(icone(icones::NOTA, 13.).text_color(rgb(tema::VERDE_TEXTO)))
                        .child(div().min_w_0().truncate().child(musica))
                }))
                .children(diz.map(|diz| {
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(5.))
                        .text_size(px(12.))
                        .font_weight(FORTE)
                        .text_color(rgb(tema::ACENTO_TEXTO))
                        .child(icone(icones::TELA, 14.).text_color(rgb(tema::ACENTO_TEXTO)))
                        .child(diz)
                }))
                .child(div().flex_1())
                .child(
                    botao_miudo("abrir-o-palco", Tom::Desligado, "Abrir palco")
                        .on_click(cx.listener(|this, _, _, cx| this.comum.abrir_o_palco(cx))),
                )
                .into_any_element(),
        )
    }

    /// A live num quadro pequeno por cima do chat: arrasta-se pela barra e estica-se pelas quinas.
    pub fn flutuante(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let chamada = self.comum.chamada.read(cx);
        let dono = chamada.pessoa(chamada.estado.assistindo.as_deref()?)?;
        let por_cima = self.por_cima(cx);
        let sair = if dono.eu {
            "Fechar a prévia"
        } else {
            "Sair da live"
        };
        let pouso = self.comum.dados.read(cx).ajustes().pouso_da_live;
        let caixa = self.caixa(cx);
        let regua = self.volume.as_ref().filter(|_| !dono.eu);
        let botoes = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.))
            // Quem aperta um botão não está pegando a barra.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .children(regua.map(|(quem, _, _)| {
                let mudo = self.comum.volume_da_live(quem, cx) <= 0.;
                let quem = quem.clone();
                som_da_live("som-da-flutuante", mudo, 28.).on_click(
                    cx.listener(move |this, _, _, cx| this.comum.alternar_som_da_live(&quem, cx)),
                )
            }))
            .children(
                regua
                    .filter(|_| caixa.largura >= CABE_A_REGUA)
                    .map(|v| div().w(px(64.)).child(v.1.clone())),
            )
            .when(!dono.eu && sobreposta::DA, |d| {
                d.child(
                    botao_de_icone("por-cima-do-jogo", icones::PARA_FORA, 28., por_cima.0)
                        .when(por_cima.1, |d| d.bg(rgb(tema::REALCE)))
                        .on_click(cx.listener(|this, _, _, cx| this.comum.alternar_sobreposta(cx))),
                )
            })
            .child(
                botao_de_icone("voltar-ao-palco", icones::EXPANDIR, 28., "Voltar ao palco")
                    .on_click(cx.listener(|this, _, _, cx| this.comum.abrir_o_palco(cx))),
            )
            .child(
                botao_de_icone("sair-da-flutuante", icones::FECHAR, 28., sair)
                    .on_click(cx.listener(|this, _, _, cx| this.assistir(None, cx))),
            );
        let barra = div()
            .id("barra-da-flutuante")
            .flex()
            .items_center()
            .gap(px(6.))
            .h(px(44.))
            .px(px(10.))
            .cursor(if self.mao.is_some() {
                CursorStyle::ClosedHand
            } else {
                CursorStyle::OpenHand
            })
            .on_mouse_down(MouseButton::Left, self.pegar(None, cx))
            .child(
                div()
                    .flex_none()
                    .size(px(6.))
                    .rounded_full()
                    .bg(rgb(tema::ACENTO)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(13.))
                    .font_weight(FORTE)
                    .text_color(rgb(tema::TEXTO_FORTE))
                    .child(dono.nome.clone()),
            )
            .child(botoes);
        let (direita, baixo) = (
            self.area.largura - caixa.x - caixa.largura,
            self.area.altura - caixa.y - altura_de(caixa.largura),
        );
        let medida = self.area.largura > 0.;
        Some(
            div()
                .id("live-flutuante")
                .absolute()
                // Contado do canto em que ela pousou, acompanha a janela que muda de tamanho.
                .map(|d| match (medida, pouso.de_direita) {
                    (true, true) => d.right(px(direita)),
                    (true, false) => d.left(px(caixa.x)),
                    (false, true) => d.right(px(pouso.dx)),
                    (false, false) => d.left(px(pouso.dx)),
                })
                .map(|d| match (medida, pouso.de_baixo) {
                    (true, true) => d.bottom(px(baixo)),
                    (true, false) => d.top(px(caixa.y)),
                    (false, true) => d.bottom(px(pouso.dy)),
                    (false, false) => d.top(px(pouso.dy)),
                })
                .occlude()
                .w(px(caixa.largura))
                .rounded(px(10.))
                .overflow_hidden()
                .bg(rgb(tema::LATERAL))
                .border_1()
                .border_color(rgb(tema::REALCE))
                .shadow_lg()
                .child(
                    div()
                        .id("imagem-da-flutuante")
                        .h(px(altura_de(caixa.largura) - 46.))
                        .child(chamada.palco.clone())
                        .on_click(cx.listener(|this, e: &ClickEvent, window, cx| {
                            if e.click_count() == 2 {
                                this.comum.alternar_tela_cheia(Cheia::Live, window, cx);
                            }
                        })),
                )
                .child(barra)
                .children(Quina::TODAS.map(|q| self.quina(q, cx)))
                .into_any_element(),
        )
    }

    fn quina(&self, quina: Quina, cx: &Context<Self>) -> impl IntoElement + use<> {
        let cursor = if quina.direita() == quina.embaixo() {
            CursorStyle::ResizeUpLeftDownRight
        } else {
            CursorStyle::ResizeUpRightDownLeft
        };
        div()
            .id(("quina-da-flutuante", quina as u64))
            .absolute()
            .occlude()
            .size(px(14.))
            .map(|d| {
                if quina.direita() {
                    d.right_0()
                } else {
                    d.left_0()
                }
            })
            .map(|d| {
                if quina.embaixo() {
                    d.bottom_0()
                } else {
                    d.top_0()
                }
            })
            .cursor(cursor)
            .on_mouse_down(MouseButton::Left, self.pegar(Some(quina), cx))
    }

    /// Onde a live flutua agora.
    fn caixa(&self, cx: &App) -> Caixa {
        let pouso = self.comum.dados.read(cx).ajustes().pouso_da_live;
        let mao = self.mao.as_ref().map(|m| m.agora);
        mao.unwrap_or_else(|| pouso.na_tela(self.area))
    }

    /// Até que altura ela ocupa o canto de baixo à direita, que é o dos recados.
    pub fn canto_ocupado(&self, cx: &App) -> Option<Pixels> {
        let pouso = match &self.mao {
            // Esticada, ela não sai do canto, e o recado taparia o volume.
            Some(mao) if mao.quina.is_some() => mao.agora.pousar(self.area),
            Some(_) => return None,
            None => self.comum.dados.read(cx).ajustes().pouso_da_live,
        };
        let no_canto = pouso.de_direita && pouso.de_baixo;
        no_canto.then(|| px(altura_de(self.caixa(cx).largura) + pouso.dy + 12.))
    }

    fn pegar(
        &self,
        quina: Option<Quina>,
        cx: &Context<Self>,
    ) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static + use<> {
        let este = cx.entity();
        move |e, _, cx| {
            cx.stop_propagation();
            este.update(cx, |this, cx| {
                let inicio = this.caixa(cx);
                this.mao = Some(Mao {
                    quina,
                    inicio,
                    mouse: e.position,
                    agora: inicio,
                });
                cx.notify();
            });
        }
    }

    fn mexer(&mut self, onde: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(mao) = &mut self.mao else { return };
        let andou = onde - mao.mouse;
        let (dx, dy) = (andou.x.as_f32(), andou.y.as_f32());
        mao.agora = match mao.quina {
            Some(quina) => mao.inicio.esticada(quina, (dx, dy), self.area),
            None => Caixa {
                x: mao.inicio.x + dx,
                y: mao.inicio.y + dy,
                ..mao.inicio
            }
            .presa(self.area),
        };
        cx.notify();
    }

    fn soltar(&mut self, cx: &mut Context<Self>) {
        if let Some(mao) = self.mao.take() {
            let pouso = mao.agora.pousar(self.area);
            self.comum.dados.update(cx, |d, cx| {
                d.ajustar(cx).pouso_da_live = pouso;
            });
            cx.notify();
        }
    }

    /// Quem arrasta é a barra, mas quem sabe onde a live cabe é a área do chat inteira.
    pub fn arrastavel(&self, d: Div, cx: &Context<Self>) -> Div {
        let (este, mede) = (cx.entity(), cx.entity());
        d.child(
            canvas(
                move |area, window, cx| {
                    let nova = Area {
                        largura: area.size.width.as_f32(),
                        altura: area.size.height.as_f32(),
                    };
                    mede.update(cx, |v, cx| {
                        if v.area != nova {
                            v.area = nova;
                            // Durante o desenho, o aviso de que algo mudou se perderia.
                            cx.on_next_frame(window, |_, _, cx| cx.notify());
                        }
                    });
                },
                move |_, (), window, cx| {
                    if este.read(cx).mao.is_none() {
                        return;
                    }
                    let anda = este.clone();
                    window.on_mouse_event(move |e: &MouseMoveEvent, fase, _, cx| {
                        if fase.capture() {
                            anda.update(cx, |v, cx| v.mexer(e.position, cx));
                        }
                    });
                    let solta = este.clone();
                    window.on_mouse_event(move |_: &MouseUpEvent, fase, _, cx| {
                        if fase.capture() {
                            solta.update(cx, Self::soltar);
                        }
                    });
                },
            )
            .absolute()
            .size_full(),
        )
    }

    // ---- os controles da call ----

    fn barra(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let estado = &self.comum.chamada.read(cx).estado;
        let (mudo, surdo) = (!estado.microfone || estado.surdo, estado.surdo);
        let transmitindo = estado.transmitindo;
        let camera = estado.camera;
        let divisor = || div().w(px(1.)).h(px(24.)).mx(px(4.)).bg(rgb(tema::BORDA));
        div().flex().flex_none().justify_center().pb(px(12.)).child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .p(px(6.))
                .rounded(px(14.))
                .bg(rgb(tema::LATERAL))
                .border_1()
                .border_color(rgb(tema::REALCE))
                .child(
                    controle(
                        "palco-microfone",
                        if mudo {
                            icones::MICROFONE_MUDO
                        } else {
                            icones::MICROFONE
                        },
                        if mudo {
                            "Desmutar microfone"
                        } else {
                            "Mutar microfone"
                        },
                        if mudo { Jeito::Fora } else { Jeito::Comum },
                    )
                    .when(surdo, |d| d.opacity(0.45))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !surdo {
                            this.comum.alternar_microfone(cx);
                        }
                    })),
                )
                .child(
                    controle(
                        "palco-fone",
                        if surdo {
                            icones::FONE_DESLIGADO
                        } else {
                            icones::FONE
                        },
                        if surdo {
                            "Voltar a ouvir"
                        } else {
                            "Ensurdecer"
                        },
                        if surdo { Jeito::Fora } else { Jeito::Comum },
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.comum.alternar_fone(cx))),
                )
                .child(divisor())
                .child(
                    controle(
                        "palco-camera",
                        icones::CAMERA,
                        if camera {
                            "Desligar a câmera"
                        } else {
                            "Câmera"
                        },
                        if camera { Jeito::Ligado } else { Jeito::Comum },
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.comum.alternar_camera(cx))),
                )
                .child(
                    controle(
                        "palco-tela",
                        icones::TELA,
                        if transmitindo {
                            "Parar de compartilhar"
                        } else {
                            "Compartilhar tela"
                        },
                        if transmitindo {
                            Jeito::Ligado
                        } else {
                            Jeito::Comum
                        },
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.comum.transmitir_ou_parar(window, cx);
                    })),
                )
                .child(
                    controle(
                        "palco-sons",
                        icones::ALTO_FALANTE,
                        "Soundboard",
                        Jeito::Comum,
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.comum.abrir_soundboard(window, cx);
                    })),
                )
                .child(divisor())
                .child(
                    controle(
                        "palco-desligar",
                        icones::DESLIGAR,
                        "Desconectar",
                        Jeito::Perigo,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.comum.chamada.update(cx, |c, cx| c.sair(cx));
                    })),
                ),
        )
    }
}

fn marcas(p: &NaCall) -> Option<gpui::Svg> {
    let desenho = if p.surdo {
        icones::FONE_DESLIGADO
    } else if p.mudo {
        icones::MICROFONE_MUDO
    } else {
        return None;
    };
    Some(icone(desenho, 14.).text_color(rgb(tema::TEXTO_APAGADO)))
}

fn quadro(identidade: &str, falando: bool) -> Stateful<Div> {
    div()
        .id(SharedString::from(format!("quadro {identidade}")))
        .relative()
        .flex()
        .flex_none()
        .h_full()
        .items_center()
        .justify_center()
        .rounded(px(10.))
        .bg(rgb(tema::LATERAL))
        .border_2()
        .border_color(rgb(if falando {
            tema::VERDE_TEXTO
        } else {
            tema::LATERAL
        }))
}

fn etiqueta(p: &NaCall, nome: &str) -> Div {
    div()
        .absolute()
        .left(px(8.))
        .bottom(px(8.))
        .max_w(px(160.))
        .flex()
        .items_center()
        .gap(px(5.))
        .px(px(9.))
        .py(px(4.))
        .rounded(px(6.))
        .bg(rgba(0x000000a8))
        .text_size(px(12.))
        .font_weight(FORTE)
        .text_color(rgb(0xffffff))
        .child(div().min_w_0().truncate().child(nome.to_owned()))
        .children(marcas(p))
}

fn barra_da_live(id: &'static str, angulo: f32) -> Stateful<Div> {
    div()
        .id(id)
        .absolute()
        .left_0()
        .right_0()
        .flex()
        .items_center()
        .gap(px(10.))
        .p(px(12.))
        .text_color(rgb(0xffffff))
        .bg(linear_gradient(
            angulo,
            linear_color_stop(rgba(0x000000c4), 0.),
            linear_color_stop(rgba(0x00000000), 1.),
        ))
        .on_click(|_, _, cx| cx.stop_propagation())
}

fn da_live(
    id: &'static str,
    desenho: &'static str,
    diz: &'static str,
    ligado: bool,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(34.))
        .rounded(px(8.))
        .cursor_pointer()
        .when(ligado, |d| d.bg(rgba(0xffffff38)))
        .hover(|s| s.bg(rgba(0xffffff24)))
        .tooltip(dica(diz))
        .child(icone(desenho, 20.).text_color(rgb(0xffffff)))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Jeito {
    Comum,
    Ligado,
    /// Desligado quando costuma estar ligado: mudo, sem fone.
    Fora,
    Perigo,
}

fn controle(
    id: &'static str,
    desenho: &'static str,
    diz: &'static str,
    jeito: Jeito,
) -> Stateful<Div> {
    let (fundo, sobre, cor) = match jeito {
        Jeito::Comum => (tema::REALCE, tema::BORDA, tema::TEXTO_FORTE),
        Jeito::Fora => (tema::REALCE, tema::BORDA, tema::ACENTO_TEXTO),
        Jeito::Ligado | Jeito::Perigo => (tema::BOTAO, tema::BOTAO_HOVER, 0xffffff),
    };
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .w(px(44.))
        .h(px(40.))
        .rounded(px(10.))
        .border_2()
        .border_color(rgb(fundo))
        .bg(rgb(fundo))
        .cursor_pointer()
        .tab_index(0)
        .hover(move |s| s.bg(rgb(sobre)).border_color(rgb(sobre)))
        .focus_visible(|s| s.border_color(rgb(tema::FOCO)))
        .tooltip(dica(diz))
        .child(icone(desenho, 20.).text_color(rgb(cor)))
}

impl Render for Voz {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.acertar_cameras(window, cx);
        let chamada = self.comum.chamada.read(cx);
        let pessoas = chamada.estado.pessoas.clone();
        let assistindo = chamada.estado.assistindo.clone();
        let dono = assistindo.and_then(|id| pessoas.iter().find(|p| p.identidade == id).cloned());
        let na_tela_toda = match &chamada.tela_cheia {
            None => None,
            Some(Cheia::Live) => dono.as_ref().map(|d| self.no_palco(d, cx)),
            Some(Cheia::Camera(quem)) => pessoas
                .iter()
                .find(|p| p.identidade == *quem)
                .map(|p| self.quadro_da_camera(p, cx).flex_1().rounded_none()),
        };
        if let Some(inteira) = na_tela_toda {
            return div().flex().size_full().bg(rgb(0)).child(inteira);
        }
        let moldura = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .m(px(12.))
            .p(px(12.))
            .gap(px(8.))
            .rounded(px(8.));
        if chamada.sala.is_none() {
            return div().flex().size_full().child(
                moldura
                    .items_center()
                    .justify_center()
                    .child(explica("Clique numa sala à esquerda para entrar na voz.")),
            );
        }
        let no_ar: Vec<_> = pessoas.iter().filter(|p| p.transmitindo).collect();
        let grande = pessoas
            .iter()
            .find(|p| self.foco.as_ref() == Some(&p.identidade));
        let corpo = match &dono {
            Some(dono) => moldura
                .child(self.no_palco(dono, cx))
                .child(self.fita(&pessoas, cx)),
            None if grande.is_some() => moldura
                .children(grande.map(|p| self.quadro_da_camera(p, cx).flex_1().min_h_0()))
                .child(self.fita(&pessoas, cx)),
            None if no_ar.is_empty() && self.cameras.is_empty() => {
                moldura.child(self.rostos(&pessoas, cx))
            }
            None if no_ar.is_empty() => moldura.child(self.grade(&pessoas, cx)),
            None => {
                // As lives já estão grandes ali em cima, esperando a escolha.
                let outros: Vec<_> = pessoas
                    .iter()
                    .filter(|p| !p.transmitindo || p.camera)
                    .map(|p| NaCall {
                        transmitindo: false,
                        ..p.clone()
                    })
                    .collect();
                moldura
                    .child(self.escolher_live(&no_ar, cx))
                    .when(!outros.is_empty(), |d| d.child(self.fita(&outros, cx)))
            }
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(corpo)
            .child(self.barra(cx))
    }
}
