//! A segunda coluna: as salas com quem está nelas, ou as conversas; embaixo, a call e eu.

use crate::{
    chamada::Chamada,
    comum::Comum,
    conexao,
    dados::{Aberto, Dados},
    icones::{self, icone},
    musica::avatar_do_bot,
    pecas::{
        FORTE, NEGRITO, PRETO, TENUE, avatar, botao_de_icone, cabecalho, com_presenca, como_se_le,
        contagem, dica, explica, nome, quadro_do_servidor, som_da_live,
    },
    regua::{Mexeu, Regua},
    viva::viva,
};
use call::Situacao;
use gpui::{
    AnyElement, App, ClickEvent, Context, Div, DragMoveEvent, Entity, MouseButton, MouseDownEvent,
    Pixels, Point, Render, SharedString, Task, Window, anchored, deferred, div, point, prelude::*,
    px, rgb, rgba,
};
use nucleo::{
    musica::nome_da_musica,
    pessoas::{NaLive, Pessoa, ocupantes, plateia_em_texto},
    protocolo::{Categoria, Conversa, Permissao, Sala, conta_da_identidade},
    tema,
};
use std::time::Duration;

const LARGURA: f32 = 240.;

/// Uma sala que se arrasta para outra posição.
struct SalaNaMao(i64);

/// Uma pessoa que se arrasta para outra sala de voz.
#[derive(Clone)]
struct PessoaNaMao {
    conta: i64,
    nome: String,
    sala: i64,
}

/// O que vai grudado no mouse enquanto se arrasta.
struct NaMao(SharedString);

impl Render for NaMao {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .font_family("Figtree")
            .px(px(12.))
            .py(px(7.))
            .rounded(px(8.))
            .bg(rgb(tema::REALCE))
            .border_1()
            .border_color(rgb(tema::ACENTO))
            .text_size(px(14.))
            .text_color(rgb(tema::TEXTO_FORTE))
            .child(self.0.clone())
    }
}

/// Quem aparece embaixo de uma sala de voz.
struct Ocupante {
    pessoa: Pessoa,
    falando: bool,
    mudo: bool,
    surdo: bool,
    camera: bool,
    live: bool,
    /// Fui eu que o movi, e ele ainda não chegou.
    chegando: bool,
}

struct CartaoDaLive {
    dono: String,
    sala: i64,
    onde: Point<Pixels>,
    regua: Entity<Regua>,
}

pub struct Lateral {
    comum: Comum,
    /// Onde a sala arrastada cairia: a categoria e antes de qual sala.
    alvo: Option<(Option<i64>, usize)>,
    cartao: Option<CartaoDaLive>,
    relogio: Option<Task<()>>,
}

impl Lateral {
    pub fn nova(comum: Comum, cx: &mut Context<Self>) -> Self {
        cx.observe(&comum.dados, |_, _, cx| cx.notify()).detach();
        cx.observe(&comum.musica, |_, _, cx| cx.notify()).detach();
        cx.observe(&comum.chamada, |_, _, cx| cx.notify()).detach();
        Self {
            comum,
            alvo: None,
            cartao: None,
            relogio: None,
        }
    }

    // ---- as salas ----

    fn gente(&self, sala: &Sala, cx: &App) -> Vec<Ocupante> {
        let dados = self.comum.dados.read(cx);
        let mut gente = self.gente_de_agora(sala, cx);
        gente.retain(|o| {
            let vai = dados.indo_para(&o.pessoa.identidade);
            vai.is_none_or(|vai| vai == sala.id)
        });
        for (quem, nome) in dados.chegando(sala.id) {
            if gente.iter().any(|o| o.pessoa.identidade == quem) {
                continue;
            }
            gente.push(Ocupante {
                pessoa: dados.pessoa(quem).unwrap_or_else(|| Pessoa {
                    identidade: quem.into(),
                    conta: conta_da_identidade(quem),
                    nome: nome.into(),
                    ..Default::default()
                }),
                falando: false,
                mudo: false,
                surdo: false,
                camera: false,
                live: false,
                chegando: true,
            });
        }
        gente
    }

    fn gente_de_agora(&self, sala: &Sala, cx: &App) -> Vec<Ocupante> {
        let dados = self.comum.dados.read(cx);
        let chamada = self.comum.chamada.read(cx);
        if chamada.na_sala(sala.id) && !chamada.estado.pessoas.is_empty() {
            // Da sala em que estou, quem sabe primeiro é a call.
            let pessoas = chamada.estado.pessoas.iter();
            return pessoas
                .map(|p| Ocupante {
                    pessoa: dados.pessoa(&p.identidade).unwrap_or_else(|| Pessoa {
                        identidade: p.identidade.clone(),
                        conta: conta_da_identidade(&p.identidade),
                        nome: p.nome.clone(),
                        ..Default::default()
                    }),
                    falando: p.falando,
                    mudo: p.mudo,
                    surdo: p.surdo,
                    camera: p.camera,
                    live: p.transmitindo,
                    chegando: false,
                })
                .collect();
        }
        ocupantes(sala, dados.minha_conta())
            .map(|p| Ocupante {
                pessoa: dados.pessoa(&p.identity).unwrap_or_else(|| p.into()),
                falando: false,
                mudo: p.muted,
                surdo: p.surdo,
                camera: p.camera,
                live: p.screen,
                chegando: false,
            })
            .collect()
    }

    fn na_live(&self, dono: &str, sala: i64, cx: &App) -> NaLive {
        let chamada = self.comum.chamada.read(cx);
        NaLive::de(
            dono,
            &self.comum.dados.read(cx).minha_identidade(),
            sala,
            chamada.sala.as_ref().map(|s| s.id),
            chamada.estado.assistindo.as_deref(),
        )
    }

    fn agir_na_live(&mut self, dono: &str, sala: i64, cx: &mut Context<Self>) {
        self.cartao = None;
        match self.na_live(dono, sala, cx) {
            NaLive::Minha => {}
            NaLive::Assistindo => self.comum.abrir_o_palco(cx),
            NaLive::Assistir | NaLive::EntrarEAssistir => {
                self.comum.assistir_da_lista(sala, dono, cx);
            }
        }
        cx.notify();
    }

    fn sala(
        &self,
        s: &Sala,
        indice: usize,
        gere: bool,
        dados: &Dados,
        cx: &Context<Self>,
    ) -> AnyElement {
        let id = s.id;
        let categoria = s.categoria_id;
        let na_voz = self.comum.chamada.read(cx).na_sala(id);
        let aberta = dados.aberto == Aberto::Sala(id);
        let nova = s.nao_lidas > 0;
        let gente = self.gente(s, cx);
        let desenho = if s.das_notas() {
            icones::BERSERK
        } else if s.de_voz() {
            icones::ALTO_FALANTE
        } else {
            icones::TEXTO
        };
        let (letra, cor_do_icone) = if na_voz || s.das_notas() {
            (tema::TEXTO_FORTE, tema::ACENTO_TEXTO)
        } else if aberta || nova {
            (tema::TEXTO_FORTE, tema::TEXTO)
        } else {
            (tema::TEXTO_APAGADO, tema::TEXTO_APAGADO)
        };
        let letra = if s.das_notas() && !nova && !aberta {
            tema::TEXTO_APAGADO
        } else {
            letra
        };
        let quantos = gente.len();
        let (de_voz, privada, novas) = (s.de_voz(), s.privada, s.nao_lidas);
        let para_o_menu = s.clone();
        let titulo = SharedString::from(s.name.clone());
        let linha = div()
            .id(("sala", id as u64))
            .relative()
            .flex()
            .items_center()
            .gap(px(8.))
            .min_h(px(34.))
            .px(px(8.))
            .rounded(px(6.))
            .border_2()
            .border_color(rgba(0))
            .cursor_pointer()
            .tab_index(0)
            .text_size(px(15.))
            .text_color(rgb(letra))
            .when(na_voz || nova, |d| d.font_weight(FORTE))
            .when(na_voz, |d| d.bg(rgba(TENUE)))
            .when(aberta && !na_voz, |d| d.bg(rgb(tema::REALCE)))
            .when(!na_voz, |d| {
                d.hover(|s| s.bg(rgb(tema::REALCE)).text_color(rgb(tema::TEXTO)))
            })
            .focus_visible(|s| s.border_color(rgb(tema::FOCO)))
            .children((na_voz || nova).then(|| marca(na_voz)))
            .child(icone(desenho, 19.).text_color(rgb(cor_do_icone)))
            .child(div().flex_1().min_w_0().truncate().child(titulo.clone()))
            .when(privada, |d| {
                d.child(icone(icones::CADEADO, 13.).text_color(rgb(tema::TEXTO_APAGADO)))
            })
            .when(nova, |d| d.child(contagem(novas, false)))
            .when(quantos > 0, |d| {
                d.child(
                    div()
                        .flex_none()
                        .text_size(px(12.))
                        .font_weight(FORTE)
                        .text_color(rgb(tema::TEXTO_APAGADO))
                        .child(quantos.to_string()),
                )
            })
            .on_click(cx.listener(move |this, _, _, cx| this.comum.clicar_na_sala(id, cx)))
            .when(gere, |d| {
                d.on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        this.comum
                            .menu_da_sala(para_o_menu.clone(), e.position, window, cx);
                    }),
                )
            })
            // A sala de notas é da Saga: não sai do lugar.
            .when(gere && !s.das_notas(), |d| {
                let este = cx.entity();
                d.on_drag(SalaNaMao(id), move |_, _, _, cx| {
                    este.update(cx, |l, _| l.alvo = None);
                    cx.new(|_| NaMao(titulo.clone()))
                })
            })
            .when(de_voz, |d| {
                d.drag_over::<PessoaNaMao>(|s, _, _, _| {
                    s.bg(rgba(TENUE)).border_color(rgb(tema::ACENTO))
                })
                .on_drop(cx.listener(move |this, quem: &PessoaNaMao, _, cx| {
                    if quem.sala == id {
                        return;
                    }
                    if quem.conta == this.comum.dados.read(cx).minha_conta() {
                        this.comum.clicar_na_sala(id, cx);
                    } else {
                        this.comum.mover(quem.conta, quem.nome.clone(), id, cx);
                    }
                }))
            });
        let ocupantes: Vec<_> = gente
            .iter()
            .map(|p| self.ocupante(p, id, dados, cx))
            .chain(self.linha_do_bot(id, cx))
            .collect();
        div()
            .pb(px(1.))
            .when(
                self.alvo == Some((categoria, indice)) && cx.has_active_drag(),
                |d| d.child(risco()),
            )
            .child(linha)
            .when(!ocupantes.is_empty(), |d| {
                d.child(
                    div()
                        .mt(px(2.))
                        .mb(px(8.))
                        .ml(px(19.))
                        .pl(px(12.))
                        .border_l_2()
                        .border_color(rgb(tema::REALCE))
                        .children(ocupantes),
                )
            })
            .when(s.das_notas(), |d| {
                d.child(
                    div()
                        .h(px(1.))
                        .mx(px(10.))
                        .mt(px(8.))
                        .mb(px(6.))
                        .bg(rgb(tema::REALCE)),
                )
            })
            .on_drag_move(
                cx.listener(move |this, e: &DragMoveEvent<SalaNaMao>, _, cx| {
                    if !e.bounds.contains(&e.event.position) {
                        return;
                    }
                    let embaixo = e.event.position.y > e.bounds.center().y;
                    let alvo = Some((categoria, indice + usize::from(embaixo)));
                    if this.alvo != alvo {
                        this.alvo = alvo;
                        cx.notify();
                    }
                }),
            )
            .into_any_element()
    }

    fn ocupante(&self, o: &Ocupante, sala: i64, dados: &Dados, cx: &Context<Self>) -> AnyElement {
        let p = &o.pessoa;
        let (perfil, menu) = (p.clone(), p.clone());
        // Arrastar a si mesmo é só trocar de sala.
        let pode_mover = p.conta.filter(|c| {
            *c == dados.minha_conta()
                || dados.posso_sobre(Permissao::MoverPessoas, *c, p.cargo.as_ref())
        });
        let id = SharedString::from(format!("{sala}:{}", p.identidade));
        let live = o.live;
        let dono = p.identidade.clone();
        let apagado = |desenho| icone(desenho, 14.).text_color(rgb(tema::TEXTO_APAGADO));
        let linha = div()
            .id(id.clone())
            .flex()
            .items_center()
            .gap(px(9.))
            .px(px(6.))
            .py(px(5.))
            .rounded(px(6.))
            .cursor_pointer()
            .text_size(px(14.5))
            .text_color(rgb(if o.falando {
                tema::TEXTO_FORTE
            } else {
                tema::TEXTO_APAGADO
            }))
            .hover(|s| s.bg(rgb(tema::REALCE)).text_color(rgb(tema::TEXTO)))
            .when(o.chegando, |d| d.opacity(0.5))
            .when(!live, |d| {
                d.tooltip(dica(format!(
                    "{} — clique para o perfil, botão direito para as opções",
                    p.nome
                )))
            })
            .when(live, |d| {
                d.on_hover(cx.listener(move |this, dentro: &bool, window, cx| {
                    if *dentro {
                        let altura = window.mouse_position().y;
                        this.apontar_live(dono.clone(), sala, altura, cx);
                    } else {
                        this.largar_live(cx);
                    }
                }))
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                this.cartao = None;
                this.comum.ver_perfil(perfil.clone(), window, cx);
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.cartao = None;
                    this.comum
                        .menu_da_pessoa(menu.clone(), e.position, window, cx);
                }),
            )
            .when_some(pode_mover, |d, conta| {
                let nome = p.nome.clone();
                let na_mao = PessoaNaMao { conta, nome, sala };
                let este = cx.entity();
                d.on_drag(na_mao, move |p, _, _, cx| {
                    // Uma sala largada fora da lista deixa o risco de onde ela ia cair.
                    este.update(cx, |l, _| l.alvo = None);
                    cx.new(|_| NaMao(p.nome.clone().into()))
                })
            })
            .child({
                let rosto = avatar(p, 26., cx);
                let rosto = if o.falando {
                    div()
                        .rounded_full()
                        .border_2()
                        .border_color(rgb(tema::VERDE_TEXTO))
                        .child(avatar(p, 22., cx))
                } else {
                    rosto
                };
                if p.status.is_some() {
                    com_presenca(rosto, p.status.as_deref(), tema::LATERAL)
                } else {
                    rosto
                }
            })
            .child(div().flex_1().min_w_0().child(nome(
                &p.nome,
                p.id_exibido.as_deref(),
                p.turbo,
                None,
            )))
            .when(live, |d| d.child(self.selo_da_live(p, sala, cx)))
            .when(o.camera, |d| d.child(apagado(icones::CAMERA)))
            .when(o.surdo, |d| d.child(apagado(icones::FONE_DESLIGADO)))
            .when(o.mudo && !o.surdo, |d| {
                d.child(apagado(icones::MICROFONE_MUDO))
            });
        viva(SharedString::from(format!("vivo {id}")), linha).into_any_element()
    }

    /// O bot, que aparece no fim da lista como mais um dentro da sala.
    fn linha_do_bot(&self, sala: i64, cx: &Context<Self>) -> Option<AnyElement> {
        let item = self.comum.musica.read(cx).tocando(sala, cx)?;
        let diz = format!(
            "Tocando: {} — pediu {}",
            nome_da_musica(item),
            item.pediu.nome
        );
        Some(
            div()
                .id(("bot-de-musica", sala as u64))
                .flex()
                .items_center()
                .gap(px(8.))
                .px(px(6.))
                .py(px(3.))
                .rounded(px(6.))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(tema::REALCE)))
                .tooltip(dica(diz))
                .child(avatar_do_bot(26.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(14.5))
                                .line_height(px(18.))
                                .text_color(rgb(tema::TEXTO_APAGADO))
                                .child("Música"),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_size(px(12.))
                                .line_height(px(15.))
                                .text_color(rgb(tema::VERDE_TEXTO))
                                .child(item.titulo.clone()),
                        ),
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
                )
                .into_any_element(),
        )
    }

    fn selo_da_live(&self, p: &Pessoa, sala: i64, cx: &Context<Self>) -> impl IntoElement + use<> {
        let na_live = self.na_live(&p.identidade, sala, cx);
        let (texto, cor) = if na_live == NaLive::Assistindo {
            ("ASSISTINDO", tema::VERDE_TEXTO)
        } else {
            ("AO VIVO", tema::ACENTO_TEXTO)
        };
        let dono = p.identidade.clone();
        div()
            .id("selo")
            .flex_none()
            .px(px(6.))
            .py(px(2.))
            .rounded(px(10.))
            .bg(rgba(if na_live == NaLive::Assistindo {
                0x2ea36a29
            } else {
                TENUE
            }))
            .text_size(px(9.5))
            .font_weight(PRETO)
            .text_color(rgb(cor))
            .child(texto)
            .when(na_live != NaLive::Minha, |d| {
                d.on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.agir_na_live(&dono, sala, cx);
                }))
            })
    }

    // ---- o cartão da live ----

    fn depois(
        &mut self,
        ms: u64,
        cx: &mut Context<Self>,
        faz: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
    ) {
        self.relogio = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(ms))
                .await;
            let _ = this.update(cx, faz);
        }));
    }

    fn apontar_live(&mut self, dono: String, sala: i64, altura: Pixels, cx: &mut Context<Self>) {
        // Já com um cartão aberto, o próximo não espera.
        let espera = if self.cartao.is_some() { 0 } else { 60 };
        self.depois(espera, cx, move |this, cx| {
            let volume = this.comum.volume_da_live(&dono, cx);
            let regua = cx.new(|cx| Regua::nova(volume, cx));
            let quem = dono.clone();
            cx.subscribe(&regua, move |this, _, Mexeu(v), cx| {
                this.comum.mudar_volume_da_live(&quem, *v, cx);
            })
            .detach();
            this.cartao = Some(CartaoDaLive {
                dono,
                sala,
                onde: point(px(60. + LARGURA + 6.), altura - px(60.)),
                regua,
            });
            cx.notify();
        });
    }

    fn largar_live(&mut self, cx: &mut Context<Self>) {
        self.depois(200, cx, |this, cx| {
            this.cartao = None;
            cx.notify();
        });
    }

    fn desenhar_cartao(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let c = self.cartao.as_ref()?;
        let sala = self.comum.dados.read(cx).sala(c.sala)?;
        let gente = self.gente(sala, cx);
        let dono = gente
            .iter()
            .find(|o| o.pessoa.identidade == c.dono && o.live)?;
        let plateia = if self.comum.chamada.read(cx).na_sala(c.sala) {
            self.comum.chamada.read(cx).plateia(&c.dono)
        } else {
            let todos = sala.participants.iter();
            todos
                .filter(|p| p.assistindo.as_deref() == Some(&c.dono))
                .map(|p| p.name.clone())
                .collect()
        };
        let na_live = self.na_live(&c.dono, c.sala, cx);
        let (identidade, onde) = (c.dono.clone(), c.sala);
        let mudo = self.comum.volume_da_live(&c.dono, cx) <= 0.;
        let dono_do_som = c.dono.clone();
        let cartao =
            div()
                .id("cartao-da-live")
                .occlude()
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
                .on_hover(cx.listener(|this, dentro: &bool, _, cx| {
                    if *dentro {
                        this.relogio = None;
                    } else {
                        this.largar_live(cx);
                    }
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(11.))
                        .child(avatar(&dono.pessoa, 46., cx))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w_0()
                                .items_start()
                                .gap(px(3.))
                                .child(crate::pecas::selo_ao_vivo())
                                .child(
                                    div()
                                        .w_full()
                                        .truncate()
                                        .text_size(px(14.))
                                        .font_weight(NEGRITO)
                                        .text_color(rgb(tema::TEXTO_FORTE))
                                        .child(dono.pessoa.nome.clone()),
                                )
                                .child(
                                    div()
                                        .id("plateia-do-cartao")
                                        .child(
                                            explica(plateia_em_texto(plateia.len()))
                                                .text_size(px(12.)),
                                        )
                                        .when(!plateia.is_empty(), |d| {
                                            d.tooltip(dica(format!(
                                                "Assistindo: {}",
                                                plateia.join(", ")
                                            )))
                                        }),
                                ),
                        ),
                )
                .map(|d| match na_live {
                    NaLive::Minha => d.child(explica(na_live.rotulo())),
                    NaLive::Assistindo => d
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(som_da_live("som-do-cartao", mudo, 28.).on_click(
                                    cx.listener(move |this, _, _, cx| {
                                        this.comum.alternar_som_da_live(&dono_do_som, cx);
                                    }),
                                ))
                                .child(c.regua.clone()),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(8.))
                                .child(
                                    no_cartao("abrir-no-palco", "Abrir no palco", false).on_click(
                                        cx.listener(|this, _, _, cx| {
                                            this.cartao = None;
                                            this.comum.abrir_o_palco(cx);
                                        }),
                                    ),
                                )
                                .child(no_cartao("sair-da-live", "Sair", true).on_click(
                                    cx.listener(|this, _, _, cx| {
                                        this.cartao = None;
                                        this.comum.chamada.read(cx).call.assistir(None);
                                        cx.notify();
                                    }),
                                )),
                        ),
                    NaLive::Assistir | NaLive::EntrarEAssistir => d.child(
                        no_cartao("assistir", na_live.rotulo(), true).on_click(cx.listener(
                            move |this, _, _, cx| this.agir_na_live(&identidade, onde, cx),
                        )),
                    ),
                });
        Some(
            deferred(
                anchored()
                    .position(c.onde)
                    .snap_to_window_with_margin(px(8.))
                    .child(cartao),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }

    // ---- as listas ----

    fn categoria(
        &self,
        c: &Categoria,
        gere: bool,
        fechada: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let id = c.id;
        let para_o_menu = c.clone();
        div()
            .id(("categoria", id as u64))
            .flex()
            .items_center()
            .gap(px(5.))
            .px(px(8.))
            .pt(px(16.))
            .pb(px(4.))
            .cursor_pointer()
            .text_size(px(11.))
            .font_weight(PRETO)
            .text_color(rgb(tema::TEXTO_APAGADO))
            .hover(|s| s.text_color(rgb(tema::TEXTO)))
            .child(
                icone(
                    if fechada {
                        icones::SETA_DIREITA
                    } else {
                        icones::SETA
                    },
                    12.,
                )
                .text_color(rgb(tema::TEXTO_APAGADO)),
            )
            .child(div().truncate().child(c.nome.to_uppercase()))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.comum
                    .dados
                    .update(cx, |d, cx| d.fechar_ou_abrir(id, cx));
            }))
            .when(gere, |d| {
                d.on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        this.comum
                            .menu_de_salas(Some(para_o_menu.clone()), e.position, window, cx);
                    }),
                )
                .on_drag_move(cx.listener(
                    move |this, e: &DragMoveEvent<SalaNaMao>, _, cx| {
                        let alvo = Some((Some(id), 0));
                        if e.bounds.contains(&e.event.position) && this.alvo != alvo {
                            this.alvo = alvo;
                            cx.notify();
                        }
                    },
                ))
            })
            .into_any_element()
    }

    fn lista_de_salas(&self, dados: &Dados, cx: &Context<Self>) -> Vec<AnyElement> {
        let gere = dados.posso(Permissao::GerirSalas);
        let mut linhas = Vec::new();
        let soltas = std::iter::once(None);
        for categoria in soltas.chain(dados.categorias.iter().map(Some)) {
            let id = categoria.map(|c| c.id);
            let fechada = id.is_some_and(|id| dados.fechada(id));
            linhas.extend(categoria.map(|c| self.categoria(c, gere, fechada, cx)));
            let daqui: Vec<&Sala> = dados
                .salas
                .iter()
                .filter(|s| s.categoria_id == id)
                .collect();
            if !fechada {
                let desenhadas = daqui.iter().enumerate();
                linhas.extend(desenhadas.map(|(i, s)| self.sala(s, i, gere, dados, cx)));
            }
            let no_fim = self.alvo == Some((id, daqui.len())) && cx.has_active_drag();
            if no_fim {
                linhas.push(risco().into_any_element());
            }
        }
        if dados.carregou && dados.salas.is_empty() {
            let mut texto = "Nenhuma sala configurada no servidor.".to_owned();
            if gere {
                texto += " Clique com o botão direito aqui para criar uma.";
            }
            linhas.push(explica(texto).p(px(8.)).into_any_element());
        }
        linhas
    }

    fn soltar_sala(&mut self, id: i64, cx: &mut Context<Self>) {
        let Some((categoria, indice)) = self.alvo.take() else {
            return;
        };
        self.comum.mover_sala(id, categoria, indice, cx);
        cx.notify();
    }

    fn conversa(&self, c: &Conversa, aberta: bool, cx: &Context<Self>) -> AnyElement {
        let id = c.id;
        let linha = div()
            .id(("conversa", id as u64))
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(8.))
            .py(px(7.))
            .rounded(px(8.))
            .cursor_pointer()
            .tab_index(0)
            .text_color(rgb(if aberta {
                tema::TEXTO_FORTE
            } else {
                tema::TEXTO_APAGADO
            }))
            .when(aberta, |d| d.bg(rgba(TENUE)))
            .when(!aberta, |d| {
                d.hover(|s| s.bg(rgb(tema::REALCE)).text_color(rgb(tema::TEXTO)))
            })
            .focus_visible(|s| s.bg(rgb(tema::REALCE)))
            .child(com_presenca(
                avatar(&c.com, 34., cx),
                c.com.status.as_deref(),
                tema::LATERAL,
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(14.5))
                            .font_weight(FORTE)
                            .child(c.com.nome.clone()),
                    )
                    .child(
                        explica(c.previa.clone().unwrap_or_default())
                            .text_size(px(12.))
                            .truncate(),
                    ),
            )
            .when(c.nao_lidas > 0, |d| d.child(contagem(c.nao_lidas, true)))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.comum
                    .dados
                    .update(cx, |d, cx| d.abrir(Aberto::Conversa(id), cx));
            }));
        viva(("viva", id as u64), linha).into_any_element()
    }

    fn lista_de_conversas(&self, dados: &Dados, cx: &Context<Self>) -> Vec<AnyElement> {
        let em_amigos = dados.aberto == Aberto::Amigos;
        let pedidos = dados.resumo.pedidos;
        let mut linhas = vec![
            div()
                .id("linha-amigos")
                .flex()
                .items_center()
                .gap(px(8.))
                .min_h(px(38.))
                .px(px(8.))
                .rounded(px(8.))
                .cursor_pointer()
                .tab_index(0)
                .text_size(px(15.))
                .font_weight(FORTE)
                .text_color(rgb(if em_amigos {
                    tema::TEXTO_FORTE
                } else {
                    tema::TEXTO_APAGADO
                }))
                .when(em_amigos, |d| d.bg(rgba(TENUE)))
                .when(!em_amigos, |d| {
                    d.hover(|s| s.bg(rgb(tema::REALCE)).text_color(rgb(tema::TEXTO)))
                })
                .focus_visible(|s| s.bg(rgb(tema::REALCE)))
                .tooltip(dica("Seus amigos, e onde se adiciona alguém"))
                .child(icone(icones::PESSOAS, 19.).text_color(rgb(tema::TEXTO_APAGADO)))
                .child(div().flex_1().child("Amigos"))
                .when(pedidos > 0, |d| d.child(contagem(pedidos, true)))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.comum
                        .dados
                        .update(cx, |d, cx| d.abrir(Aberto::Amigos, cx));
                }))
                .into_any_element(),
        ];
        if dados.conversas.is_empty() {
            linhas.push(
                explica("Nenhuma conversa ainda. Em Amigos, adicione alguém pelo apelido.")
                    .p(px(8.))
                    .into_any_element(),
            );
            return linhas;
        }
        linhas.push(
            crate::pecas::rotulo("CONVERSAS")
                .px(px(8.))
                .pt(px(16.))
                .pb(px(4.))
                .into_any_element(),
        );
        linhas.extend(
            dados
                .conversas
                .iter()
                .map(|c| self.conversa(c, dados.aberto == Aberto::Conversa(c.id), cx)),
        );
        linhas
    }

    // ---- o alto ----

    fn cabeca(&self, dados: &Dados, cx: &Context<Self>) -> AnyElement {
        let sem_rede = dados.erro_da_rede.clone().map(|erro| {
            div()
                .id("sem-rede")
                .flex_none()
                .size(px(9.))
                .rounded_full()
                .bg(rgb(tema::AMBAR))
                .tooltip(dica(erro))
        });
        if dados.em_conversas() {
            return cabecalho()
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .size(px(34.))
                        .rounded(px(8.))
                        .bg(rgb(tema::REALCE))
                        .child(icone(icones::TEXTO, 18.).text_color(rgb(tema::ACENTO_TEXTO))),
                )
                .child(div().flex_1().child("Conversas"))
                .children(sem_rede)
                .into_any_element();
        }
        let Some(servidor) = dados.atual() else {
            return cabecalho().child("SAGA FORCE").into_any_element();
        };
        let configura = crate::config::paginas_do_servidor(dados.eu().cargo.as_ref());
        let primeira = configura.first().copied();
        cabecalho()
            .gap(px(4.))
            .px(px(8.))
            .child(
                div()
                    .id("cabeca-do-servidor")
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(px(9.))
                    .px(px(6.))
                    .py(px(5.))
                    .rounded(px(8.))
                    .cursor_pointer()
                    .tab_index(0)
                    .hover(|s| s.bg(rgb(tema::REALCE)))
                    .focus_visible(|s| s.bg(rgb(tema::REALCE)))
                    .tooltip(dica(format!(
                        "{} — convidar, configurar, sair",
                        servidor.nome
                    )))
                    .child(quadro_do_servidor(servidor, 34., 8., cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(servidor.nome.clone()),
                    )
                    .child(icone(icones::SETA, 16.).text_color(rgb(tema::TEXTO_APAGADO)))
                    .on_click(cx.listener(|this, e: &gpui::ClickEvent, window, cx| {
                        this.comum.menu_do_servidor(e.position(), window, cx);
                    })),
            )
            .children(primeira.map(|pagina| {
                botao_de_icone(
                    "configurar",
                    icones::ENGRENAGEM,
                    32.,
                    "Configurações do servidor",
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.comum.abrir_config(pagina, window, cx);
                }))
            }))
            .children(sem_rede)
            .into_any_element()
    }

    // ---- o pé ----

    fn painel_da_call(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let chamada = self.comum.chamada.read(cx);
        let sala = chamada.sala.as_ref()?;
        let (texto, cor) = match chamada.estado.situacao {
            Situacao::Dentro => ("Voz conectada", tema::VERDE_TEXTO),
            Situacao::Voltando => ("Reconectando…", tema::AMBAR),
            _ if chamada.voltando.is_some() => ("Reconectando…", tema::AMBAR),
            _ => ("Conectando…", tema::AMBAR),
        };
        let mut onde = sala.nome.clone();
        if self.comum.dados.read(cx).servidor.grupo() != Some(sala.servidor) {
            onde += &format!(" · em {}", sala.nome_do_servidor);
        }
        let transmitindo = chamada.estado.transmitindo;
        Some(
            div()
                .flex_none()
                .px(px(12.))
                .pt(px(12.))
                .pb(px(8.))
                .border_t_1()
                .border_color(rgb(tema::REALCE))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .mb(px(8.))
                        .child(
                            div()
                                .id("voltar-para-a-call")
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .mx(px(-6.))
                                .flex_1()
                                .min_w_0()
                                .px(px(6.))
                                .py(px(4.))
                                .rounded(px(6.))
                                .cursor_pointer()
                                .tab_index(0)
                                .hover(|s| s.bg(rgb(tema::REALCE)))
                                .focus_visible(|s| s.bg(rgb(tema::REALCE)))
                                .tooltip(dica("Voltar para a call"))
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.comum.abrir_o_palco(cx)),
                                )
                                .child(div().flex_none().size(px(8.)).rounded_full().bg(rgb(cor)))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .text_size(px(14.))
                                                .font_weight(FORTE)
                                                .text_color(rgb(tema::TEXTO_FORTE))
                                                .child(texto),
                                        )
                                        .child(explica(onde).text_size(px(12.5)).truncate()),
                                ),
                        )
                        .child(self.sinal(chamada)),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(6.))
                        .child(
                            da_call("camera", icones::CAMERA, "Câmera", chamada.estado.camera)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.comum.alternar_camera(cx);
                                })),
                        )
                        .child(
                            da_call(
                                "tela",
                                icones::TELA,
                                if transmitindo {
                                    "Parar de compartilhar"
                                } else {
                                    "Compartilhar tela"
                                },
                                transmitindo,
                            )
                            .on_click(cx.listener(
                                |this, _, window, cx| {
                                    this.comum.transmitir_ou_parar(window, cx);
                                },
                            )),
                        )
                        .child(
                            da_call("sons", icones::ALTO_FALANTE, "Soundboard", false).on_click(
                                cx.listener(|this, _, window, cx| {
                                    this.comum.abrir_soundboard(window, cx);
                                }),
                            ),
                        )
                        .child(
                            da_call("desligar", icones::DESLIGAR, "Desconectar", true).on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.comum.chamada.update(cx, |c, cx| c.sair(cx));
                                }),
                            ),
                        ),
                )
                .into_any_element(),
        )
    }

    /// As barrinhas da conexão. Com o mouse nelas, o porquê.
    fn sinal(&self, chamada: &Chamada) -> impl IntoElement + use<> {
        let estado = chamada.conexao.estado();
        let comum = self.comum.clone();
        div()
            .id("sinal")
            .flex_none()
            .p(px(6.))
            .child(conexao::barrinhas(estado.barras(), estado.cor()))
            .hoverable_tooltip(move |_, cx| conexao::cartao(&comum, cx).into())
    }

    fn quem_sou_eu(&self, dados: &Dados, cx: &Context<Self>) -> impl IntoElement + use<> {
        let eu = dados.eu();
        let status = dados.status_de_verdade();
        let chamada = self.comum.chamada.read(cx);
        let na_call = chamada.sala.is_some();
        let (microfone, surdo) = (chamada.estado.microfone, chamada.estado.surdo);
        let mudo = na_call && (!microfone || surdo);
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.))
            .min_h(px(58.))
            .px(px(8.))
            .bg(rgb(tema::FUNDO))
            .border_t_1()
            .border_color(rgb(tema::REALCE))
            .child(
                div()
                    .id("meu-status")
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(px(9.))
                    .px(px(4.))
                    .py(px(4.))
                    .rounded(px(8.))
                    .cursor_pointer()
                    .tab_index(0)
                    .hover(|s| s.bg(rgb(tema::REALCE)))
                    .focus_visible(|s| s.bg(rgb(tema::REALCE)))
                    .tooltip(dica("Mudar seu status"))
                    .on_click(cx.listener(|this, e: &gpui::ClickEvent, window, cx| {
                        this.comum.menu_do_status(e.position(), window, cx);
                    }))
                    .child(com_presenca(avatar(eu, 34., cx), Some(status), tema::FUNDO))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                nome(&eu.nome, None, eu.turbo, None)
                                    .text_size(px(14.))
                                    .font_weight(NEGRITO)
                                    .text_color(rgb(tema::TEXTO_FORTE)),
                            )
                            .child(explica(como_se_le(Some(status))).text_size(px(12.))),
                    ),
            )
            .child(
                botao_de_icone(
                    "microfone",
                    if mudo {
                        icones::MICROFONE_MUDO
                    } else {
                        icones::MICROFONE
                    },
                    30.,
                    "Mutar microfone — botão direito: ruído e sensibilidade",
                )
                .text_color(rgb(if mudo {
                    tema::ACENTO_TEXTO
                } else {
                    tema::TEXTO
                }))
                .when(!na_call || surdo, |d| d.opacity(0.45))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if na_call && !surdo {
                        this.comum.alternar_microfone(cx);
                    }
                }))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|this, e: &MouseDownEvent, window, cx| {
                        this.comum.ajustar_microfone(e.position, window, cx);
                    }),
                ),
            )
            .child(
                botao_de_icone(
                    "fone",
                    if surdo {
                        icones::FONE_DESLIGADO
                    } else {
                        icones::FONE
                    },
                    30.,
                    if surdo {
                        "Voltar a ouvir"
                    } else {
                        "Ensurdecer"
                    },
                )
                .text_color(rgb(if surdo {
                    tema::ACENTO_TEXTO
                } else {
                    tema::TEXTO
                }))
                .on_click(cx.listener(|this, _, _, cx| this.comum.alternar_fone(cx))),
            )
            .child(
                botao_de_icone(
                    "minha-conta",
                    icones::ENGRENAGEM,
                    30.,
                    "Sua conta: perfil, microfone e câmera",
                )
                .text_color(rgb(tema::TEXTO))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.comum.abrir_minha_conta(window, cx);
                })),
            )
    }
}

fn marca(inteira: bool) -> Div {
    let (altura, cor) = if inteira {
        (20., tema::ACENTO_TEXTO)
    } else {
        (8., 0xffffff)
    };
    div()
        .absolute()
        .left(px(-10.))
        .top(px((30. - altura) / 2.))
        .w(px(3.))
        .h(px(altura))
        .rounded_r(px(3.))
        .bg(rgb(cor))
}

/// Onde a sala arrastada vai cair.
fn risco() -> Div {
    div()
        .h(px(2.))
        .mx(px(6.))
        .my(px(1.))
        .rounded(px(2.))
        .bg(rgb(tema::ACENTO))
}

fn no_cartao(id: &'static str, texto: &'static str, cheio: bool) -> gpui::Stateful<Div> {
    let tom = if cheio {
        crate::pecas::Tom::Principal
    } else {
        crate::pecas::Tom::Comum
    };
    crate::pecas::botao_miudo(id, tom, texto).flex_1()
}

fn da_call(
    id: &'static str,
    desenho: &'static str,
    diz: &'static str,
    ligado: bool,
) -> gpui::Stateful<Div> {
    let (fundo, sobre, cor) = if ligado {
        (tema::BOTAO, tema::BOTAO_HOVER, 0xffffff)
    } else {
        (tema::REALCE, tema::BORDA, tema::TEXTO)
    };
    div()
        .id(id)
        .flex()
        .flex_1()
        .items_center()
        .justify_center()
        .h(px(36.))
        .rounded(px(8.))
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

impl Render for Lateral {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dados = self.comum.dados.read(cx);
        let conversas = dados.em_conversas();
        let gere = dados.posso(Permissao::GerirSalas);
        let linhas = if conversas {
            self.lista_de_conversas(dados, cx)
        } else {
            self.lista_de_salas(dados, cx)
        };
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(LARGURA))
            .h_full()
            .bg(rgb(tema::LATERAL))
            .border_r_1()
            .border_color(rgb(tema::REALCE))
            .child(self.cabeca(dados, cx))
            .child(
                div()
                    .id(if conversas { "conversas" } else { "salas" })
                    .flex_1()
                    .min_h_0()
                    .px(px(8.))
                    .pt(px(12.))
                    .pb(px(20.))
                    .overflow_y_scroll()
                    .children(linhas)
                    .when(!conversas && gere, |d| {
                        d.on_mouse_down(
                            MouseButton::Right,
                            cx.listener(|this, e: &MouseDownEvent, window, cx| {
                                this.comum.menu_de_salas(None, e.position, window, cx);
                            }),
                        )
                        .on_drop(cx.listener(
                            |this, na_mao: &SalaNaMao, _, cx| {
                                this.soltar_sala(na_mao.0, cx);
                            },
                        ))
                    }),
            )
            .children(self.painel_da_call(cx))
            .child(self.quem_sou_eu(dados, cx))
            .children(self.desenhar_cartao(cx))
    }
}
