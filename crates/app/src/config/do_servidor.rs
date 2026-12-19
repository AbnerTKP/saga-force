//! As páginas do servidor: o perfil dele, as pessoas, os convites e os banidos.

use super::{
    Folha, Pendente,
    folha::{
        Seletor, apertar, com_nome, etiqueta, folha, lado_a_lado, linha, linhas, miudo, ponte,
        primeira, secao, vazio,
    },
};
use crate::{
    campo::{self, Campo},
    comum::Comum,
    dados::{Dados, Tipo},
    icones,
    imagem::EscolherImagem,
    menu::fazer,
    pecas::{FORTE, Tom, avatar, botao_de_icone, cor_do_cargo, explica, nome, rotulo},
};
use gpui::{
    AnyElement, App, ClipboardItem, Context, Div, Entity, MouseButton, MouseDownEvent,
    Subscription, Window, div, prelude::*, px, rgb,
};
use nucleo::{
    busca,
    protocolo::{Convite, Membro, Permissao},
    tema, tempo,
};
use servidor::{Acao, Imagem};

// ---- o perfil do servidor ----

pub struct Perfil {
    comum: Comum,
    nome: Entity<Campo>,
    ocupado: bool,
    foto: Entity<EscolherImagem>,
    capa: Entity<EscolherImagem>,
    _ouve: [Subscription; 2],
}

impl Perfil {
    pub fn novo(comum: Comum, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let atual = nome_do_servidor(comum.dados.read(cx));
        let nome = cx.new(|cx| {
            Campo::novo("Nome do servidor", cx)
                .ate(40)
                .com(atual)
                .de_pagina()
        });
        let ouve = cx.subscribe_in(&nome, window, |this, _, e, window, cx| match e {
            campo::Evento::Confirmou => this.salvar(window, cx),
            _ => cx.notify(),
        });
        Self {
            nome,
            ocupado: false,
            foto: cx.new(|cx| EscolherImagem::nova(&comum, Imagem::FotoDoServidor, cx)),
            capa: cx.new(|cx| EscolherImagem::nova(&comum, Imagem::BannerDoServidor, cx)),
            _ouve: [ouve, cx.observe(&comum.dados, |_, _, cx| cx.notify())],
            comum,
        }
    }
}

fn nome_do_servidor(dados: &Dados) -> String {
    dados.atual().map(|s| s.nome.clone()).unwrap_or_default()
}

impl Folha for Perfil {
    fn pendente(&self, cx: &App) -> Option<Pendente> {
        let nome = self.nome.read(cx);
        let mudou = nome.texto().trim() != nome_do_servidor(self.comum.dados.read(cx));
        mudou.then(|| Pendente {
            pode: !nome.vazio(),
            ocupado: self.ocupado,
            ..Default::default()
        })
    }

    fn salvar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let nome = self.nome.read(cx).texto().trim().to_owned();
        let pode = self.pendente(cx).is_some_and(|p| p.pode && !p.ocupado);
        if !pode {
            return;
        }
        self.ocupado = true;
        self.comum.clone().perguntar(
            move |s| s.renomear_servidor(&nome),
            |this: &mut Self, resposta, _, cx| {
                this.ocupado = false;
                match resposta {
                    Ok(servidor) => {
                        this.nome
                            .update(cx, |c, cx| c.por(servidor.nome.clone(), cx));
                        this.comum
                            .dados
                            .update(cx, |d, cx| d.renomeado(servidor, cx));
                        let texto = "Nome do servidor salvo.";
                        this.comum.recado(Tipo::Sucesso, texto, cx);
                    }
                    Err(erro) => this.comum.recado(Tipo::Erro, erro.texto, cx),
                }
                cx.notify();
            },
            window,
            cx,
        );
        cx.notify();
    }

    fn desfazer(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let atual = nome_do_servidor(self.comum.dados.read(cx));
        self.nome.update(cx, |c, cx| c.por(atual, cx));
        cx.notify();
    }
}

impl Render for Perfil {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let nome = nome_do_servidor(self.comum.dados.read(cx));
        folha(
            "Perfil do servidor",
            format!(
                "Nome, foto e capa de {nome}. É o que aparece na trilha, no convite e no alto do \
                 menu do servidor."
            ),
        )
        .child(primeira(secao("")).child(com_nome("Nome", self.nome.clone())))
        .child(
            secao("Imagens")
                .child(self.foto.clone())
                .child(self.capa.clone())
                .child(explica(
                    "A foto aparece quadrada em todo lugar: na trilha, no alto da barra e aqui.",
                )),
        )
        .child(ponte(
            "O seu nome neste servidor fica em Configurações › Seu perfil — a engrenagem ao lado \
             do seu nome, embaixo.",
        ))
    }
}

// ---- as pessoas ----

pub struct Pessoas {
    comum: Comum,
    busca: Entity<Campo>,
    so_de_castigo: bool,
    _ouve: [Subscription; 2],
}

pub fn de_castigo(m: &Membro) -> bool {
    m.castigo_ate.is_some_and(|ate| ate > tempo::agora())
}

impl Pessoas {
    pub fn nova(comum: Comum, cx: &mut Context<Self>) -> Self {
        let busca = cx.new(|cx| Campo::novo("Buscar pessoa", cx).de_busca());
        Self {
            _ouve: [
                cx.subscribe(&busca, |_, _, _, cx| cx.notify()),
                cx.observe(&comum.dados, |_, _, cx| cx.notify()),
            ],
            comum,
            busca,
            so_de_castigo: false,
        }
    }

    fn linha(&self, m: &Membro, cx: &Context<Self>) -> AnyElement {
        let dados = self.comum.dados.read(cx);
        let id = m.id as u64;
        let cargo = m.cargo.as_ref();
        let sou_eu = m.id == dados.minha_conta();
        let posso = |p| dados.posso_sobre(p, m.id, cargo);
        let tem_acoes = dados.sessao.eu.dono_da_saga
            || [
                Permissao::Mutar,
                Permissao::Desconectar,
                Permissao::Timeout,
                Permissao::Expulsar,
                Permissao::Banir,
            ]
            .into_iter()
            .any(posso);
        let do_cargo = cargo.map(|c| c.nome.clone()).unwrap_or_default();
        let cor = cargo.and_then(|c| cor_do_cargo(c.cor.as_deref()));
        let seletor = if posso(Permissao::DefinirCargo) {
            let (comum, conta, quem) = (self.comum.clone(), m.id, m.nome.clone());
            let atual = cargo.map(|c| c.id);
            Seletor::novo(("cargo", id), &self.comum, do_cargo, move |cx| {
                comum
                    .cargos_que_dou(cx)
                    .into_iter()
                    .map(|c| {
                        let (comum, quem, nome) = (comum.clone(), quem.clone(), c.nome.clone());
                        fazer(c.nome, move |_, cx| {
                            let feito = format!("{quem} agora é {nome}.");
                            let cargo = c.id;
                            comum.fazer(move |s| s.moderar(conta, &Acao::Cargo(cargo)), feito, cx);
                        })
                        .escolhido(atual == Some(c.id))
                    })
                    .collect()
            })
            .na_cor(cor)
            .into_any_element()
        } else {
            let dono = cargo.is_some_and(|c| c.dono);
            let texto = if dono {
                "Criou o servidor".into()
            } else {
                do_cargo
            };
            explica(texto)
                .text_size(px(12.))
                .when_some(cor.filter(|_| !dono), |d, cor| d.text_color(rgb(cor)))
                .into_any_element()
        };
        let estado = match (m.castigo_ate.filter(|_| de_castigo(m)), &m.id_exibido) {
            (Some(ate), _) => {
                explica(format!("castigo até {}", tempo::hora(ate))).text_color(rgb(tema::AMBAR))
            }
            (None, Some(id)) => explica(format!("identificador {id}")),
            _ => explica(""),
        };
        let abrir = self.comum.clone();
        let quem: nucleo::pessoas::Pessoa = m.into();
        let outro = (abrir.clone(), quem.clone());
        div()
            .id(("pessoa", id))
            .flex()
            .items_center()
            .gap(px(12.))
            .min_h(px(52.))
            .px(px(8.))
            .rounded(px(8.))
            .hover(|s| s.bg(rgb(tema::REALCE)))
            .when(tem_acoes, |d| {
                d.on_mouse_down(MouseButton::Right, move |e: &MouseDownEvent, window, cx| {
                    let (comum, quem) = outro.clone();
                    comum.menu_da_pessoa(quem, e.position, window, cx);
                })
            })
            .child(quem_e(m, format!("@{}", m.apelido), sou_eu, cx).flex_1())
            .child(div().flex_none().w(px(160.)).child(seletor))
            .child(
                div()
                    .flex_none()
                    .w(px(150.))
                    .child(estado.text_size(px(12.)).truncate()),
            )
            .child(div().flex_none().w(px(32.)).when(tem_acoes, |d| {
                d.child(
                    botao_de_icone(("acoes", id), icones::PONTOS, 32., "Mais ações").on_click(
                        move |e, window, cx| {
                            abrir.menu_da_pessoa(quem.clone(), e.position(), window, cx);
                        },
                    ),
                )
            }))
            .into_any_element()
    }
}

/// O rosto, o nome e uma linha menor embaixo.
fn quem_e(m: &Membro, embaixo: String, sou_eu: bool, cx: &App) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(12.))
        .min_w_0()
        .child(avatar(m, 34., cx))
        .child(
            div()
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_size(px(14.))
                        .font_weight(FORTE)
                        .text_color(rgb(tema::TEXTO_FORTE))
                        .child(nome(&m.nome, m.id_exibido.as_deref(), m.turbo, None))
                        .when(sou_eu, |d| d.child(etiqueta("você"))),
                )
                .child(explica(embaixo).text_size(px(12.)).truncate()),
        )
}

impl Folha for Pessoas {}

impl Render for Pessoas {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let procura = self.busca.read(cx).texto().trim().to_owned();
        let membros = &self.comum.dados.read(cx).grupo.membros;
        let presentes = || membros.iter().filter(|m| !m.banido);
        let castigados = presentes().filter(|m| de_castigo(m)).count();
        let so_de_castigo = self.so_de_castigo && castigados > 0;
        let achadas: Vec<AnyElement> = presentes()
            .filter(|m| !so_de_castigo || de_castigo(m))
            .filter(|m| {
                procura.is_empty()
                    || busca::tem(&m.nome, &procura)
                    || busca::tem(&m.apelido, &procura)
            })
            .map(|m| self.linha(m, cx))
            .collect();
        let titulo = |texto: &str| rotulo(texto.to_uppercase());
        folha(
            "Pessoas",
            "Quem está neste servidor. O “…” de cada linha é o mesmo menu do botão direito sobre \
             a pessoa.",
        )
        .max_w(px(880.))
        .child(
            lado_a_lado(self.busca.clone())
                .mb(px(12.))
                .when(castigados > 0, |d| {
                    let tom = if so_de_castigo {
                        Tom::Principal
                    } else {
                        Tom::Comum
                    };
                    let texto = format!("Em castigo · {castigados}");
                    let alterna = cx.listener(|this: &mut Self, _, _, cx| {
                        this.so_de_castigo = !this.so_de_castigo;
                        cx.notify();
                    });
                    d.child(apertar("de-castigo", tom, texto, true, alterna))
                }),
        )
        .child(
            div()
                .flex()
                .gap(px(12.))
                .px(px(8.))
                .pb(px(8.))
                .mb(px(4.))
                .border_b_1()
                .border_color(rgb(tema::REALCE))
                .child(titulo("Pessoa").flex_1())
                .child(titulo("Cargo").w(px(160.)))
                .child(titulo("Estado").w(px(194.))),
        )
        .when(achadas.is_empty(), |d| {
            d.child(vazio(format!("Ninguém com “{procura}”.")))
        })
        .children(achadas)
    }
}

// ---- os convites ----

pub struct Convites {
    comum: Comum,
    novo: Option<Convite>,
    gerando: bool,
    /// `None` enquanto não chegam, ou para quem não pode ver a lista.
    vivos: Option<Vec<Convite>>,
}

impl Convites {
    pub fn nova(comum: Comum, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut convites = Self {
            comum,
            novo: None,
            gerando: false,
            vivos: None,
        };
        convites.ler(window, cx);
        convites
    }

    fn ler(&mut self, window: &Window, cx: &mut Context<Self>) {
        if !self.comum.dados.read(cx).posso(Permissao::GerirServidor) {
            return;
        }
        self.comum.clone().perguntar(
            |s| s.convites(),
            |this: &mut Self, resposta, _, cx| {
                this.vivos = resposta.ok();
                cx.notify();
            },
            window,
            cx,
        );
    }

    fn gerar(&mut self, window: &Window, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.gerando, true) {
            return;
        }
        self.comum.clone().perguntar(
            |s| s.criar_convite(None),
            |this: &mut Self, resposta, window, cx| {
                this.gerando = false;
                match resposta {
                    Ok(convite) => {
                        this.novo = Some(convite);
                        this.ler(window, cx);
                    }
                    Err(erro) => this.comum.recado(Tipo::Erro, erro.texto, cx),
                }
                cx.notify();
            },
            window,
            cx,
        );
        cx.notify();
    }
}

impl Folha for Convites {}

impl Render for Convites {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let servidor = nome_do_servidor(self.comum.dados.read(cx));
        let codigo = self.novo.as_ref().map(|c| c.codigo.clone());
        let cor = if codigo.is_some() {
            tema::TEXTO_FORTE
        } else {
            tema::TEXTO_APAGADO
        };
        let quadro = div()
            .flex()
            .items_center()
            .justify_center()
            .h(px(36.))
            .rounded(px(8.))
            .bg(rgb(tema::FUNDO))
            .border_1()
            .border_color(rgb(tema::BORDA))
            .text_size(px(16.))
            .font_weight(FORTE)
            .text_color(rgb(cor))
            .child(codigo.clone().unwrap_or_else(|| "Gere um código".into()));
        let gerar = match (&codigo, self.gerando) {
            (_, true) => "Gerando…",
            (Some(_), _) => "Gerar outro",
            (None, _) => "Gerar",
        };
        folha(
            "Convites",
            format!(
                "Quem tem o código entra em {servidor}. Ele vale por uma semana, e quem entra cai \
                 no cargo mais baixo."
            ),
        )
        .child(
            primeira(secao("")).child(
                lado_a_lado(quadro)
                    .child(apertar(
                        "gerar",
                        Tom::Principal,
                        gerar,
                        !self.gerando,
                        cx.listener(|this, _, window, cx| this.gerar(window, cx)),
                    ))
                    .children(codigo.map(|codigo| {
                        let copiar = cx.listener(move |this, _, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(codigo.clone()));
                            this.comum.recado(Tipo::Sucesso, "Código copiado.", cx);
                        });
                        apertar("copiar", Tom::Comum, "Copiar", true, copiar)
                    })),
            ),
        )
        .children(self.vivos.as_ref().map(|vivos| {
            secao(&format!("Convites vivos · {}", vivos.len())).child(if vivos.is_empty() {
                vazio("Nenhum convite vivo agora.")
            } else {
                linhas(
                    vivos
                        .iter()
                        .map(|c| linha(c.codigo.clone(), sobre_o_convite(c))),
                )
            })
        }))
    }
}

fn sobre_o_convite(c: &Convite) -> String {
    let de = c.max_usos.map(|n| format!(" de {n}")).unwrap_or_default();
    let s = if c.usos == 1 { "" } else { "s" };
    let vence = match c.expira_em {
        Some(ate) => format!("vence {} às {}", tempo::data(ate), tempo::hora(ate)),
        None => "não vence".into(),
    };
    format!("{} uso{s}{de} · {vence}", c.usos)
}

// ---- os banidos ----

pub struct Banidos {
    comum: Comum,
    _ouve: Subscription,
}

impl Banidos {
    pub fn nova(comum: Comum, cx: &mut Context<Self>) -> Self {
        Self {
            _ouve: cx.observe(&comum.dados, |_, _, cx| cx.notify()),
            comum,
        }
    }

    fn linha(&self, m: &Membro, cx: &App) -> Div {
        let dados = self.comum.dados.read(cx);
        let por = m.banido_por.as_deref().unwrap_or("alguém");
        let quando = m
            .banido_em
            .map(|t| format!(" em {} às {}", tempo::data(t), tempo::hora(t)))
            .unwrap_or_default();
        let posso = dados.posso_sobre(Permissao::Banir, m.id, m.cargo.as_ref());
        let sobre = format!("@{} · banido por {por}{quando}", m.apelido);
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .py(px(12.))
            .child(quem_e(m, sobre, false, cx).flex_1())
            .when(posso, |d| {
                let (comum, conta, nome) = (self.comum.clone(), m.id, m.nome.clone());
                let desbane = move |_: &_, _: &mut Window, cx: &mut App| {
                    let feito = format!("{nome} não está mais banido.");
                    comum.fazer(move |s| s.moderar(conta, &Acao::Desbanir), feito, cx);
                };
                d.child(miudo(apertar(
                    ("desbanir", m.id as u64),
                    Tom::Comum,
                    "Desbanir",
                    true,
                    desbane,
                )))
            })
    }
}

impl Folha for Banidos {}

impl Render for Banidos {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let membros = &self.comum.dados.read(cx).grupo.membros;
        let banidos: Vec<Div> = membros
            .iter()
            .filter(|m| m.banido)
            .map(|m| self.linha(m, cx))
            .collect();
        folha(
            "Banidos",
            "Quem foi banido não aparece na lista de pessoas e não entra nem com convite. \
             Desbanir devolve a chance de entrar com um convite novo.",
        )
        .child(if banidos.is_empty() {
            vazio("Ninguém banido deste servidor.")
        } else {
            linhas(banidos)
        })
    }
}
