//! As caixas pequenas que abrem no meio da tela para pedir, mostrar ou confirmar uma coisa.

use crate::{
    campo::{self, Campo},
    comum::Comum,
    imagens::{Como, Pedido},
    pecas::{
        Tom, avatar, botao, caixa, cor_do_cargo, elo, explica, marcar, nome, pe_da_caixa, recado,
        rotulo,
    },
};
use gpui::{
    App, ClickEvent, ClipboardItem, Context, Entity, Focusable, MouseButton, ObjectFit,
    SharedString, StyledImage, Subscription, Window, div, img, prelude::*, px, rgb,
};
use nucleo::{
    protocolo::{Cargo, Mensagem, Sala},
    tema, tempo,
};
use std::{collections::BTreeSet, rc::Rc};

const PEQUENA: f32 = 440.;

/// O miolo de uma caixa, com o espaçamento de sempre.
pub fn miolo() -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .px(px(20.))
        .pt(px(8.))
        .pb(px(20.))
}

// ---- dar um nome ----

pub struct PedirNome {
    pub titulo: &'static str,
    pub rotulo: &'static str,
    pub exemplo: &'static str,
    pub atual: String,
    pub confirmar: &'static str,
}

type ComONumero = Rc<dyn Fn(i64, &mut App)>;
type ComONome = Rc<dyn Fn(&Comum, String, &mut App)>;

struct UmNome {
    comum: Comum,
    pedido: PedirNome,
    campo: Entity<Campo>,
    depois: ComONome,
    _ouve: Subscription,
}

impl PedirNome {
    pub fn abrir(
        self,
        comum: &Comum,
        window: &mut Window,
        cx: &mut App,
        depois: impl Fn(&Comum, String, &mut App) + 'static,
    ) {
        self.abrir_ate(32, comum, window, cx, depois);
    }

    pub fn abrir_ate(
        self,
        letras: usize,
        comum: &Comum,
        window: &mut Window,
        cx: &mut App,
        depois: impl Fn(&Comum, String, &mut App) + 'static,
    ) {
        let campo = cx.new(|cx| {
            Campo::novo(self.exemplo, cx)
                .ate(letras)
                .com(self.atual.clone())
        });
        let vista = cx.new(|cx| {
            let ouve = cx.subscribe_in(
                &campo,
                window,
                |this: &mut UmNome, _, e, window, cx| match e {
                    campo::Evento::Confirmou => this.confirmar(window, cx),
                    _ => cx.notify(),
                },
            );
            UmNome {
                comum: comum.clone(),
                pedido: self,
                campo: campo.clone(),
                depois: Rc::new(depois),
                _ouve: ouve,
            }
        });
        comum.abrir_caixa(vista, window, cx);
        campo.focus_handle(cx).focus(window, cx);
    }
}

impl UmNome {
    fn confirmar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let nome = self.campo.read(cx).texto().trim().to_owned();
        if nome.is_empty() {
            return;
        }
        self.comum.fechar(window, cx);
        if nome != self.pedido.atual {
            (self.depois.clone())(&self.comum, nome, cx);
        }
    }
}

impl Render for UmNome {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let vazio = self.campo.read(cx).texto().trim().is_empty();
        let (fecha, cancela) = (self.comum.clone(), self.comum.clone());
        caixa(self.pedido.titulo, PEQUENA, move |_, w, cx| {
            fecha.fechar(w, cx);
        })
        .child(
            miolo()
                .child(rotulo(self.pedido.rotulo.to_uppercase()))
                .child(self.campo.clone())
                .child(
                    pe_da_caixa()
                        .child(
                            botao("cancelar", Tom::Comum, None, "Cancelar")
                                .on_click(move |_, w, cx| cancela.fechar(w, cx)),
                        )
                        .child(
                            botao("confirmar", Tom::Principal, None, self.pedido.confirmar)
                                .when(vazio, |d| d.opacity(0.5))
                                .on_click(cx.listener(|this, _, w, cx| this.confirmar(w, cx))),
                        ),
                ),
        )
    }
}

// ---- criar sala e categoria ----

#[derive(Clone, Copy)]
pub enum Nova {
    SalaDeVoz,
    SalaDeTexto,
    Categoria,
}

pub fn criar(comum: &Comum, nova: Nova, window: &mut Window, cx: &mut App) {
    let (titulo, rotulo, exemplo) = match nova {
        Nova::SalaDeVoz => ("Criar sala de voz", "Nome da sala", "Geral"),
        Nova::SalaDeTexto => ("Criar sala de texto", "Nome da sala", "conversa"),
        Nova::Categoria => ("Criar categoria", "Nome da categoria", "Jogos"),
    };
    let pedido = PedirNome {
        titulo,
        rotulo,
        exemplo,
        atual: String::new(),
        confirmar: "Criar",
    };
    pedido.abrir(comum, window, cx, move |comum, nome, cx| {
        comum.mudar(
            move |s| match nova {
                Nova::Categoria => s.criar_categoria(&nome).map(drop),
                Nova::SalaDeVoz => s.criar_sala(&nome, true).map(drop),
                Nova::SalaDeTexto => s.criar_sala(&nome, false).map(drop),
            },
            cx,
        );
    });
}

// ---- convidar ----

struct Convidar {
    comum: Comum,
    servidor: String,
    codigo: Option<String>,
    erro: Option<String>,
    gerando: bool,
    copiado: bool,
}

pub fn convidar(comum: &Comum, window: &mut Window, cx: &mut App) {
    let Some(servidor) = comum.dados.read(cx).atual().map(|s| s.nome.clone()) else {
        return;
    };
    let vista = cx.new(|cx| {
        let mut convidar = Convidar {
            comum: comum.clone(),
            servidor,
            codigo: None,
            erro: None,
            gerando: false,
            copiado: false,
        };
        convidar.gerar(window, cx);
        convidar
    });
    comum.abrir_caixa(vista, window, cx);
}

impl Convidar {
    fn gerar(&mut self, window: &Window, cx: &mut Context<Self>) {
        (self.gerando, self.copiado, self.erro) = (true, false, None);
        self.comum.clone().perguntar(
            |s| s.criar_convite(None),
            |this: &mut Self, resposta, _, cx| {
                this.gerando = false;
                match resposta {
                    Ok(convite) => this.codigo = Some(convite.codigo),
                    Err(erro) => this.erro = Some(erro.texto),
                }
                cx.notify();
            },
            window,
            cx,
        );
        cx.notify();
    }

    #[cfg(feature = "foto")]
    pub fn de_mentira(comum: &Comum) -> Self {
        Self {
            comum: comum.clone(),
            servidor: "Cardume".into(),
            codigo: Some("K7QW2MXA".into()),
            erro: None,
            gerando: false,
            copiado: false,
        }
    }
}

#[cfg(feature = "foto")]
pub fn convidar_de_mentira(comum: &Comum, window: &mut Window, cx: &mut App) {
    let vista = cx.new(|_| Convidar::de_mentira(comum));
    comum.abrir_caixa(vista, window, cx);
}

impl Render for Convidar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let fecha = self.comum.clone();
        let codigo = self.codigo.clone();
        let (texto, pronto) = match (&codigo, self.gerando) {
            (Some(_), _) if self.copiado => ("Copiado", true),
            (Some(_), _) => ("Copiar", true),
            (None, true) => ("Gerando…", false),
            (None, false) => ("Tentar de novo", false),
        };
        caixa("Convidar gente", PEQUENA, move |_, w, cx| {
            fecha.fechar(w, cx);
        })
        .child(
            miolo()
                .children(self.erro.clone().map(recado))
                .child(explica(format!(
                    "Mande este código para quem você quer trazer para {}. Vale por uma semana; \
                     quem entrar cai no cargo mais baixo.",
                    self.servidor
                )))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            div()
                                .flex()
                                .flex_1()
                                .items_center()
                                .justify_center()
                                .h(px(44.))
                                .rounded(px(10.))
                                .bg(rgb(tema::FUNDO))
                                .border_1()
                                .border_color(rgb(tema::BORDA))
                                .text_size(px(20.))
                                .font_weight(crate::pecas::PRETO)
                                .text_color(rgb(tema::TEXTO_FORTE))
                                .child(codigo.clone().unwrap_or_else(|| "…".into())),
                        )
                        .child(
                            botao("copiar", Tom::Principal, None, texto)
                                .h(px(44.))
                                .w(px(132.))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    if !pronto {
                                        if !this.gerando {
                                            this.gerar(window, cx);
                                        }
                                        return;
                                    }
                                    let codigo = this.codigo.clone().unwrap_or_default();
                                    cx.write_to_clipboard(ClipboardItem::new_string(codigo));
                                    this.copiado = true;
                                    cx.notify();
                                })),
                        ),
                )
                .when(pronto, |d| {
                    d.child(div().flex().justify_end().child(
                        elo("outro", "gerar outro código").on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| {
                                if !this.gerando {
                                    this.gerar(window, cx);
                                }
                            },
                        )),
                    ))
                }),
        )
    }
}

// ---- entrar num servidor, ou criar o seu ----

struct NovoServidor {
    comum: Comum,
    criando: bool,
    campo: Entity<Campo>,
    ocupado: bool,
    erro: Option<String>,
    _ouve: Subscription,
}

pub fn novo_servidor(comum: &Comum, criando: bool, window: &mut Window, cx: &mut App) {
    let campo = cx.new(|cx| Campo::novo("", cx));
    let vista = cx.new(|cx| {
        let ouve = cx.subscribe_in(
            &campo,
            window,
            |this: &mut NovoServidor, _, e, window, cx| match e {
                campo::Evento::Confirmou => this.enviar(window, cx),
                _ => cx.notify(),
            },
        );
        let mut novo = NovoServidor {
            comum: comum.clone(),
            criando,
            campo: campo.clone(),
            ocupado: false,
            erro: None,
            _ouve: ouve,
        };
        novo.mudar_de_aba(criando, cx);
        novo
    });
    comum.abrir_caixa(vista, window, cx);
    campo.focus_handle(cx).focus(window, cx);
}

/// O código tem oito letras e números; o resto do que se colar, cai fora.
fn so_do_convite(texto: &str) -> String {
    texto
        .to_uppercase()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect()
}

impl NovoServidor {
    fn mudar_de_aba(&mut self, criando: bool, cx: &mut Context<Self>) {
        self.criando = criando;
        self.erro = None;
        self.campo.update(cx, |c, cx| {
            let (dica, letras, filtro): (_, _, fn(&str) -> String) = if criando {
                ("Cardume dos Jogos", 40, |t| t.to_owned())
            } else {
                ("ABCD2345", 8, so_do_convite)
            };
            c.por("", cx);
            c.dizer(dica, cx);
            c.limites(letras, filtro);
        });
        cx.notify();
    }

    fn enviar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let texto = self.campo.read(cx).texto().trim().to_owned();
        if texto.is_empty() || self.ocupado {
            return;
        }
        (self.ocupado, self.erro) = (true, None);
        let criando = self.criando;
        self.comum.clone().perguntar(
            move |s| {
                if criando {
                    s.criar_servidor(&texto)
                } else {
                    s.entrar_com_convite(&texto)
                }
            },
            |this: &mut Self, resposta, window, cx| {
                this.ocupado = false;
                match resposta {
                    Ok(servidor) => {
                        this.comum.fechar(window, cx);
                        this.comum
                            .dados
                            .update(cx, |d, cx| d.trocar_servidor(servidor.id, cx));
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
}

impl Render for NovoServidor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let fecha = self.comum.clone();
        let criando = self.criando;
        let vazio = self.campo.read(cx).texto().trim().is_empty();
        let aba = |id: &'static str, texto: &'static str, qual: bool| {
            let tom = if qual == criando {
                Tom::Principal
            } else {
                Tom::Comum
            };
            botao(id, tom, None, texto)
                .flex_1()
                .h(px(36.))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.mudar_de_aba(qual, cx);
                    this.campo.focus_handle(cx).focus(window, cx);
                }))
        };
        caixa("Servidores", PEQUENA, move |_, w, cx| fecha.fechar(w, cx)).child(
            miolo()
                .child(
                    div()
                        .flex()
                        .gap(px(6.))
                        .child(aba("entrar", "Entrar com convite", false))
                        .child(aba("criar", "Criar um", true)),
                )
                .child(rotulo(if criando {
                    "NOME DO SERVIDOR"
                } else {
                    "CÓDIGO DO CONVITE"
                }))
                .child(self.campo.clone())
                .child(explica(if criando {
                    "Você vira dono dele, com uma sala de voz e uma de texto para começar."
                } else {
                    "Peça a quem já está dentro. O código vale por uma semana."
                }))
                .children(self.erro.clone().map(recado))
                .child(
                    botao(
                        "enviar",
                        Tom::Principal,
                        None,
                        match (self.ocupado, criando) {
                            (true, _) => "Um instante…",
                            (_, true) => "Criar servidor",
                            (_, false) => "Entrar",
                        },
                    )
                    .when(vazio || self.ocupado, |d| d.opacity(0.5))
                    .on_click(cx.listener(|this, _, window, cx| this.enviar(window, cx))),
                ),
        )
    }
}

// ---- quem pode ver a sala ----

struct QuemPodeVer {
    comum: Comum,
    sala: i64,
    nome: String,
    privada: bool,
    escolhidos: BTreeSet<i64>,
    ocupado: bool,
    erro: Option<String>,
}

pub fn quem_pode_ver(comum: &Comum, sala: &Sala, window: &mut Window, cx: &mut App) {
    let vista = cx.new(|_| QuemPodeVer {
        comum: comum.clone(),
        sala: sala.id,
        nome: sala.name.clone(),
        privada: sala.privada,
        escolhidos: sala.cargos.iter().copied().collect(),
        ocupado: false,
        erro: None,
    });
    comum.abrir_caixa(vista, window, cx);
}

impl QuemPodeVer {
    fn salvar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.ocupado {
            return;
        }
        (self.ocupado, self.erro) = (true, None);
        let (id, privada) = (self.sala, self.privada);
        let cargos: Vec<i64> = if privada {
            self.escolhidos.iter().copied().collect()
        } else {
            Vec::new()
        };
        self.comum.clone().perguntar(
            move |s| s.trancar_sala(id, privada, &cargos),
            |this: &mut Self, resposta, window, cx| {
                this.ocupado = false;
                match resposta {
                    Ok(()) => {
                        this.comum.fechar(window, cx);
                        this.comum.atualizar(cx);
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

    fn linha_do_cargo(&self, c: &Cargo, cx: &Context<Self>) -> impl IntoElement + use<> {
        let id = c.id;
        let cor = cor_do_cargo(c.cor.as_deref());
        marcar(
            ("cargo", id as u64),
            self.escolhidos.contains(&id),
            c.nome.clone(),
        )
        .when_some(cor, |d, cor| d.text_color(rgb(cor)))
        .child(explica(format!("nível {}", c.nivel)))
        .on_click(cx.listener(move |this, _, _, cx| {
            if !this.escolhidos.remove(&id) {
                this.escolhidos.insert(id);
            }
            cx.notify();
        }))
    }
}

impl Render for QuemPodeVer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let fecha = self.comum.clone();
        let dados = self.comum.dados.read(cx);
        let meu = dados.eu().cargo.as_ref();
        let dono = meu.is_some_and(|c| c.dono);
        let fico_fora =
            self.privada && !dono && meu.is_none_or(|c| !self.escolhidos.contains(&c.id));
        let mut cargos: Vec<&Cargo> = dados.grupo.cargos.iter().collect();
        cargos.sort_by_key(|c| std::cmp::Reverse(c.nivel));
        let linhas: Vec<_> = cargos
            .iter()
            .map(|c| self.linha_do_cargo(c, cx).into_any_element())
            .collect();
        caixa(
            format!("Quem pode ver #{}", self.nome),
            PEQUENA,
            move |_, w, cx| fecha.fechar(w, cx),
        )
        .child(
            miolo()
                .child(
                    marcar("privada", self.privada, "Só quem eu escolher").on_click(cx.listener(
                        |this, _, _, cx| {
                            this.privada = !this.privada;
                            cx.notify();
                        },
                    )),
                )
                .child(explica(if self.privada {
                    "Para quem não estiver na lista, a sala não aparece — nem na barra, nem no \
                     chat, nem na voz."
                } else {
                    "Todo mundo do servidor vê esta sala."
                }))
                .when(self.privada, |d| {
                    d.child(
                        div()
                            .id("cargos")
                            .flex()
                            .flex_col()
                            .max_h(px(260.))
                            .overflow_y_scroll()
                            .children(linhas),
                    )
                    .child(explica("Quem criou o servidor vê todas as salas, sempre."))
                })
                .when(fico_fora, |d| {
                    d.child(recado(
                        "Do jeito que está, você deixa de ver esta sala: o seu cargo não está na \
                         lista. Quem criou o servidor pode devolver o acesso.",
                    ))
                })
                .children(self.erro.clone().map(recado))
                .child(
                    botao(
                        "salvar",
                        Tom::Principal,
                        None,
                        if self.ocupado {
                            "Salvando…"
                        } else {
                            "Salvar"
                        },
                    )
                    .on_click(cx.listener(|this, _, window, cx| this.salvar(window, cx))),
                ),
        )
    }
}

// ---- apagar uma mensagem ----

struct ApagarMensagem {
    comum: Comum,
    mensagem: Mensagem,
    minha: bool,
    ocupado: bool,
    erro: Option<String>,
    depois: ComONumero,
}

pub fn apagar_mensagem(
    comum: &Comum,
    mensagem: Mensagem,
    window: &mut Window,
    cx: &mut App,
    depois: impl Fn(i64, &mut App) + 'static,
) {
    let minha = mensagem.autor_id == Some(comum.dados.read(cx).minha_conta());
    let vista = cx.new(|_| ApagarMensagem {
        comum: comum.clone(),
        mensagem,
        minha,
        ocupado: false,
        erro: None,
        depois: Rc::new(depois),
    });
    comum.abrir_caixa(vista, window, cx);
}

impl ApagarMensagem {
    fn apagar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.ocupado {
            return;
        }
        (self.ocupado, self.erro) = (true, None);
        let id = self.mensagem.id;
        self.comum.clone().perguntar(
            move |s| s.apagar_mensagem(id),
            move |this: &mut Self, resposta, window, cx| {
                this.ocupado = false;
                match resposta {
                    Ok(()) => {
                        this.comum.fechar(window, cx);
                        (this.depois.clone())(id, cx);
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
}

/// O que dizer de uma mensagem numa linha só.
pub fn resumo(m: &Mensagem) -> String {
    let texto = m.texto.trim();
    if !texto.is_empty() {
        return texto.replace('\n', " ");
    }
    if m.imagem.is_some() {
        return "Imagem".into();
    }
    m.arquivo
        .as_ref()
        .map(|a| a.nome.clone())
        .unwrap_or_default()
}

impl Render for ApagarMensagem {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (fecha, cancela) = (self.comum.clone(), self.comum.clone());
        let m = &self.mensagem;
        let rosto = crate::pecas::Rosto {
            nome: &m.nome,
            foto: m.foto.as_deref(),
            quadro: m.enquadramento.foto,
        };
        let hoje = tempo::dia(tempo::agora());
        let quando = format!(
            "{} às {}",
            tempo::rotulo_do_dia(tempo::dia(m.criado_em), hoje),
            tempo::hora(m.criado_em)
        );
        caixa("Apagar mensagem", PEQUENA, move |_, w, cx| {
            fecha.fechar(w, cx);
        })
        .child(
            miolo()
                .child(explica(if self.minha {
                    "Ela some para todo mundo, e não tem volta.".to_owned()
                } else {
                    format!(
                        "A mensagem de {} some para todo mundo, e não tem volta.",
                        m.nome
                    )
                }))
                .child(
                    div()
                        .flex()
                        .gap(px(12.))
                        .p(px(12.))
                        .rounded(px(10.))
                        .bg(rgb(tema::FUNDO))
                        .child(avatar(rosto, 34., cx))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .flex()
                                        .items_baseline()
                                        .gap(px(8.))
                                        .child(
                                            nome(&m.nome, m.id_exibido.as_deref(), m.turbo, None)
                                                .font_weight(crate::pecas::NEGRITO)
                                                .text_color(rgb(tema::TEXTO_FORTE)),
                                        )
                                        .child(explica(quando).text_size(px(11.))),
                                )
                                .child(div().line_clamp(6).text_size(px(14.)).child(resumo(m))),
                        ),
                )
                .children(self.erro.clone().map(recado))
                .child(
                    pe_da_caixa()
                        .child(
                            botao("cancelar", Tom::Comum, None, "Cancelar")
                                .on_click(move |_, w, cx| cancela.fechar(w, cx)),
                        )
                        .child(
                            botao(
                                "apagar",
                                Tom::Principal,
                                None,
                                if self.ocupado {
                                    "Apagando…"
                                } else {
                                    "Apagar"
                                },
                            )
                            .on_click(cx.listener(|this, _, w, cx| this.apagar(w, cx))),
                        ),
                ),
        )
    }
}

// ---- uma imagem em tamanho grande ----

struct VerImagem {
    comum: Comum,
    url: SharedString,
}

pub fn ver_imagem(comum: &Comum, url: SharedString, window: &mut Window, cx: &mut App) {
    let vista = cx.new(|_| VerImagem {
        comum: comum.clone(),
        url,
    });
    comum.abrir_caixa(vista, window, cx);
}

impl Render for VerImagem {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let tela = window.viewport_size();
        let (largura, altura) = (tela.width * 0.92, tela.height * 0.88);
        let pontos = |p: gpui::Pixels| (f32::from(p) * window.scale_factor()) as u32;
        let pedido = Pedido {
            url: self.url.clone(),
            como: Como::Caber(pontos(largura), pontos(altura)),
            anima: true,
        };
        let comum = self.comum.clone();
        div()
            .id("ver-imagem")
            .flex()
            .items_center()
            .justify_center()
            .w(largura)
            .h(altura)
            .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                cx.stop_propagation();
                comum.fechar(w, cx);
            })
            .child(
                img(pedido.fonte())
                    .id("imagem-grande")
                    .max_w_full()
                    .max_h_full()
                    .object_fit(ObjectFit::ScaleDown)
                    .rounded(px(8.)),
            )
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_codigo_colado_perde_o_que_nao_e_dele() {
        assert_eq!(so_do_convite(" abcd-2345 \n"), "ABCD2345");
    }
}
