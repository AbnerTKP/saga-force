//! O que é da Saga inteira, e não de um servidor: relatar, o registro de erros e a administração.

use crate::{
    camadas::Camadas,
    campo::{self, Campo},
    comum::Comum,
    config::folha::{
        apertar, com_nome, da_lista, lado_a_lado, lista_e_detalhe, miudo, segmento, segmentos,
        vazio,
    },
    dados::{Aberto, Dados, Tipo},
    dialogos::miolo,
    icones::{self, icone},
    pecas::{
        FORTE, NEGRITO, Rosto, Tom, avatar, botao_de_icone, caixa, com_presenca, contagem,
        cor_do_cargo, explica, marcar, moldura, nome, pe_da_caixa, quadro_do_servidor, recado,
        rotulo, selo,
    },
    registro,
    relatos::Relatos,
};
use gpui::{
    AnyElement, App, ClipboardItem, Context, Div, Entity, Focusable, SharedString, Stateful,
    Subscription, Task, Window, div, prelude::*, px, rgb, rgba,
};
use nucleo::{
    busca,
    protocolo::{CargoDaSaga, ContaDaSaga, DetalheDoServidor, Membro, SalaDaSaga, ServidorDaSaga},
    tema, tempo,
};
use serde_json::json;
use std::{collections::BTreeMap, time::Duration};

// ---- relatar ----

struct Relato {
    comum: Comum,
    melhoria: bool,
    texto: Entity<Campo>,
    com_registro: bool,
    enviando: bool,
    erro: Option<String>,
    _ouve: Subscription,
}

const SISTEMA: &str = if cfg!(windows) {
    "Windows"
} else if cfg!(target_os = "macos") {
    "Mac"
} else {
    "Linux"
};

pub fn relatar(comum: &Comum, window: &mut Window, cx: &mut App) {
    let texto = cx.new(|cx| {
        let campo = Campo::novo("O que você estava fazendo, e o que aconteceu de errado", cx);
        campo.ate(4000).de_varias_linhas(160.)
    });
    let foco = texto.focus_handle(cx);
    let vista = cx.new(|cx| Relato {
        comum: comum.clone(),
        melhoria: false,
        com_registro: true,
        enviando: false,
        erro: None,
        _ouve: cx.subscribe(&texto, |_, _, _, cx| cx.notify()),
        texto,
    });
    comum.abrir_caixa(vista, window, cx);
    foco.focus(window, cx);
}

/// A tela em que se está, para quem ler saber onde procurar.
fn onde_estou(dados: &Dados) -> String {
    match dados.aberto {
        _ if dados.sessao.servidores.is_empty() => "tela inicial".into(),
        Aberto::Amigos | Aberto::Conversa(_) => "conversas".into(),
        Aberto::Sala(_) => dados
            .sala_aberta()
            .map_or("servidor".into(), |s| format!("sala {}", s.name)),
        Aberto::Nada => "servidor".into(),
    }
}

impl Relato {
    fn pode(&self, cx: &App) -> bool {
        !self.enviando && self.texto.read(cx).texto().trim().chars().count() >= 3
    }

    fn enviar(&mut self, window: &Window, cx: &mut Context<Self>) {
        if !self.pode(cx) {
            return;
        }
        self.enviando = true;
        self.erro = None;
        let dados = self.comum.dados.read(cx);
        let mut corpo = json!({
            "tipo": if self.melhoria { "melhoria" } else { "erro" },
            "texto": self.texto.read(cx).texto().trim(),
            "contexto": {
                "versao": format!("FORCE {}", crate::VERSAO),
                "sistema": SISTEMA,
                "servidor": dados.atual().map(|s| &s.nome),
                "tela": onde_estou(dados),
            },
        });
        let com_registro = !self.melhoria && self.com_registro;
        self.comum.clone().perguntar(
            move |s| {
                let registro = com_registro.then(registro::ler).filter(|r| !r.is_empty());
                corpo["registro"] = json!(registro);
                s.relatar(corpo)
            },
            |this: &mut Self, resposta, window, cx| {
                this.enviando = false;
                match resposta {
                    Ok(()) => {
                        let texto = "Recebido. O dono da Saga vai ler e decidir o que entra.";
                        this.comum.recado(Tipo::Sucesso, texto, cx);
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
}

impl Render for Relato {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (fecha, cancela) = (self.comum.clone(), self.comum.clone());
        let tipo = |texto: &'static str, melhoria: bool| {
            segmento(
                texto,
                texto,
                self.melhoria == melhoria,
                cx.listener(move |this, _, _, cx| {
                    this.melhoria = melhoria;
                    cx.notify();
                }),
            )
        };
        let pergunta = if self.melhoria {
            "O que você queria?"
        } else {
            "O que aconteceu?"
        };
        let focado = self.texto.focus_handle(cx).is_focused(window);
        let campo = div()
            .p(px(12.))
            .min_h(px(112.))
            .rounded(px(10.))
            .border_1()
            .border_color(rgb(if focado { tema::FOCO } else { tema::BORDA }))
            .bg(rgb(tema::FUNDO))
            .child(self.texto.clone());
        caixa("Relatar", 440., move |_, w, cx| fecha.fechar(w, cx)).child(
            miolo()
                .child(
                    segmentos("tipo")
                        .child(tipo("Algo deu errado", false))
                        .child(tipo("Ideia de melhoria", true)),
                )
                .child(com_nome(pergunta, campo))
                .when(!self.melhoria, |d| {
                    let texto = "Mandar junto o registro de erros (sem senhas)";
                    d.child(
                        marcar("registro", self.com_registro, texto).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.com_registro = !this.com_registro;
                                cx.notify();
                            },
                        )),
                    )
                })
                .child(
                    explica(format!(
                        "Vai junto: versão {}, {SISTEMA} e a tela em que você está.",
                        crate::VERSAO
                    ))
                    .text_size(px(12.)),
                )
                .children(self.erro.clone().map(recado))
                .child(
                    pe_da_caixa()
                        .child(apertar(
                            "cancelar",
                            Tom::Fantasma,
                            "Cancelar",
                            true,
                            move |_, w, cx| cancela.fechar(w, cx),
                        ))
                        .child(apertar(
                            "enviar",
                            Tom::Principal,
                            if self.enviando {
                                "Enviando…"
                            } else {
                                "Enviar"
                            },
                            self.pode(cx),
                            cx.listener(|this, _, window, cx| this.enviar(window, cx)),
                        )),
                ),
        )
    }
}

// ---- o registro de erros ----

struct Registro {
    camadas: Entity<Camadas>,
    /// `None` enquanto lê.
    texto: Option<SharedString>,
    _lendo: Task<()>,
}

pub fn registro(camadas: &Entity<Camadas>, window: &mut Window, cx: &mut App) {
    let vista = cx.new(|cx| {
        let leitura = cx.background_spawn(async { registro::ler() });
        Registro {
            camadas: camadas.clone(),
            texto: None,
            _lendo: cx.spawn(async move |this, cx| {
                let texto = leitura.await;
                let _ = this.update(cx, |this: &mut Registro, cx| {
                    this.texto = Some(texto.into());
                    cx.notify();
                });
            }),
        }
    });
    camadas.update(cx, |c, cx| c.abrir_caixa(vista, window, cx));
}

impl Render for Registro {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let fecha = self.camadas.clone();
        let camadas = self.camadas.clone();
        let texto = self.texto.clone().unwrap_or_default();
        let tem = !texto.is_empty();
        let copia = texto.clone();
        let botoes = div()
            .flex()
            .gap(px(8.))
            .child(apertar(
                "copiar",
                Tom::Comum,
                "Copiar tudo",
                tem,
                move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(copia.to_string()));
                    camadas.update(cx, |c, cx| {
                        c.recado(Tipo::Sucesso, "Registro copiado.", cx);
                    });
                },
            ))
            .child(apertar(
                "pasta",
                Tom::Comum,
                "Abrir a pasta",
                registro::caminho().is_some(),
                |_, _, cx| {
                    if let Some(caminho) = registro::caminho() {
                        cx.reveal_path(caminho);
                    }
                },
            ));
        let corpo = folha_do_registro(
            self.texto.as_deref(),
            "Nada registrado ainda — o que é uma boa notícia.",
        );
        caixa("Registro de erros", 640., move |_, w, cx| {
            fecha.update(cx, |c, cx| {
                c.fechar(w, cx);
            });
        })
        .child(
            miolo()
                .child(explica(
                    "Copie e mande para quem for ajudar. Senhas e crachás de sessão nunca são \
                     gravados, então dá para compartilhar sem medo. O mais novo vem em cima.",
                ))
                .child(botoes)
                .child(corpo),
        )
    }
}

/// O registro de erros, do mais novo para o mais velho. `None` enquanto ele vem.
pub fn folha_do_registro(texto: Option<&str>, nada: &'static str) -> Stateful<Div> {
    // O fim é o que interessa, e um texto enorme numa peça só pesaria a cada desenho.
    let linhas: Vec<SharedString> = texto
        .unwrap_or_default()
        .lines()
        .rev()
        .take(200)
        .map(|l| l.to_owned().into())
        .collect();
    div()
        .id("registro")
        .flex_1()
        .min_h(px(120.))
        .max_h(px(360.))
        .overflow_y_scroll()
        .p(px(12.))
        .rounded(px(8.))
        .bg(rgb(tema::FUNDO))
        .text_size(px(12.))
        .line_height(px(18.))
        .map(|d| match texto {
            None => d.child(explica("Lendo…")),
            Some(_) if linhas.is_empty() => d.child(explica(nada)),
            Some(_) => d.children(linhas),
        })
}

// ---- a administração ----

/// De quanto em quanto tempo a administração pergunta de novo.
const VOLTA: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Aba {
    Servidores,
    Contas,
    Relatos,
}

struct Administracao {
    comum: Comum,
    aba: Aba,
    relatos: Entity<Relatos>,
    busca: Entity<Campo>,
    servidores: Option<Vec<ServidorDaSaga>>,
    escolhido: Option<i64>,
    detalhe: Option<DetalheDoServidor>,
    contas: Option<Vec<ContaDaSaga>>,
    busca_de_conta: Entity<Campo>,
    /// A conta para quem se está gerando um código, e a minha senha, que ele pede.
    pedindo: Option<i64>,
    senha: Entity<Campo>,
    erro_do_codigo: Option<String>,
    codigos: BTreeMap<i64, String>,
    ocupado: bool,
    erro: Option<String>,
    _de_novo: Task<()>,
    _ouve: [Subscription; 4],
}

impl Comum {
    pub fn administrar(&self, window: &mut Window, cx: &mut App) {
        let vista = cx.new(|cx| Administracao::nova(self.clone(), window, cx));
        self.abrir_caixa(vista, window, cx);
    }
}

fn plural(n: i64, um: &str, varios: &str) -> String {
    format!("{n} {}", if n == 1 { um } else { varios })
}

fn ha_quanto(quando: Option<i64>) -> String {
    quando.map_or("nunca".into(), |q| tempo::faz_quanto(q, tempo::agora()))
}

impl Administracao {
    fn nova(comum: Comum, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let busca = cx.new(|cx| Campo::novo("Procurar servidor ou quem criou", cx).de_busca());
        let busca_de_conta = cx.new(|cx| Campo::novo("Procurar apelido", cx).de_busca());
        let senha = cx.new(|cx| Campo::novo("Sua senha", cx).senha().de_pagina());
        let de_novo = cx.spawn_in(window, async move |this, cx| {
            while this
                .update_in(cx, |this, window, cx| this.ler(window, cx))
                .is_ok()
            {
                cx.background_executor().timer(VOLTA).await;
            }
        });
        let relatos = cx.new(|cx| Relatos::novos(comum.clone(), window, cx));
        Self {
            _ouve: [
                // A contagem dos por decidir fica na aba.
                cx.observe(&relatos, |_, _, cx| cx.notify()),
                cx.subscribe(&busca, |_, _, _, cx| cx.notify()),
                cx.subscribe(&busca_de_conta, |_, _, _, cx| cx.notify()),
                cx.subscribe_in(&senha, window, |this, _, e, window, cx| match e {
                    campo::Evento::Confirmou => this.gerar_codigo(window, cx),
                    _ => cx.notify(),
                }),
            ],
            escolhido: comum.dados.read(cx).servidor.grupo(),
            comum,
            aba: Aba::Servidores,
            relatos,
            busca,
            servidores: None,
            detalhe: None,
            contas: None,
            busca_de_conta,
            pedindo: None,
            senha,
            erro_do_codigo: None,
            codigos: BTreeMap::new(),
            ocupado: false,
            erro: None,
            _de_novo: de_novo,
        }
    }

    /// Pergunta o que a aba da vez mostra.
    fn ler(&mut self, window: &Window, cx: &mut Context<Self>) {
        let comum = self.comum.clone();
        match self.aba {
            Aba::Servidores => {}
            // Eles perguntam sozinhos, para a contagem aparecer em qualquer aba.
            Aba::Relatos => return,
            Aba::Contas => {
                return comum.perguntar(
                    |s| s.contas_da_saga(),
                    |this: &mut Self, resposta, _, cx| {
                        this.chegou(resposta, |this, contas| this.contas = Some(contas), cx);
                    },
                    window,
                    cx,
                );
            }
        }
        let escolhido = self.escolhido;
        comum.perguntar(
            move |s| {
                let lista = s.servidores_da_saga()?;
                let vale = escolhido.filter(|id| lista.iter().any(|s| s.id == *id));
                let id = vale.or_else(|| lista.first().map(|s| s.id));
                let detalhe = id.map(|id| s.servidor_da_saga(id)).transpose()?;
                Ok((lista, detalhe))
            },
            move |this: &mut Self, resposta, _, cx| {
                // Quem já escolheu outro enquanto isso não vê o de antes piscar.
                let mudou = this.escolhido != escolhido;
                this.chegou(
                    resposta,
                    |this, (lista, detalhe)| {
                        this.servidores = Some(lista);
                        if !mudou {
                            this.escolhido = detalhe.as_ref().map(|d| d.resumo.id);
                            this.detalhe = detalhe;
                        }
                    },
                    cx,
                );
            },
            window,
            cx,
        );
    }

    fn chegou<T>(
        &mut self,
        resposta: Result<T, servidor::Erro>,
        guarda: impl FnOnce(&mut Self, T),
        cx: &mut Context<Self>,
    ) {
        match resposta {
            Ok(valor) => {
                self.erro = None;
                guarda(self, valor);
            }
            Err(erro) => self.erro = Some(erro.texto),
        }
        cx.notify();
    }

    fn escolher(&mut self, id: i64, window: &Window, cx: &mut Context<Self>) {
        if self.escolhido != Some(id) {
            self.escolhido = Some(id);
            self.detalhe = None;
            self.ler(window, cx);
            cx.notify();
        }
    }

    // ---- as contas ----

    fn trocar_conta(&mut self, nova: ContaDaSaga) {
        let contas = self.contas.iter_mut().flatten();
        if let Some(c) = contas.into_iter().find(|c| c.id == nova.id) {
            *c = nova;
        }
    }

    fn alternar_berserk(&mut self, c: &ContaDaSaga, window: &Window, cx: &mut Context<Self>) {
        let (conta, berserk) = (c.id, !c.berserk);
        self.ocupado = true;
        self.comum.clone().perguntar(
            move |s| s.definir_berserk(conta, berserk),
            |this: &mut Self, resposta, _, cx| {
                this.ocupado = false;
                this.chegou(resposta, Self::trocar_conta, cx);
            },
            window,
            cx,
        );
        cx.notify();
    }

    fn pedir_codigo(&mut self, conta: Option<i64>, window: &mut Window, cx: &mut Context<Self>) {
        self.pedindo = conta;
        self.erro_do_codigo = None;
        self.senha.update(cx, |c, cx| c.por("", cx));
        if conta.is_some() {
            self.senha.focus_handle(cx).focus(window, cx);
        }
        cx.notify();
    }

    fn gerar_codigo(&mut self, window: &Window, cx: &mut Context<Self>) {
        let senha = self.senha.read(cx).texto().to_owned();
        let Some(conta) = self.pedindo.filter(|_| !self.ocupado && !senha.is_empty()) else {
            return;
        };
        self.ocupado = true;
        self.erro_do_codigo = None;
        self.comum.clone().perguntar(
            move |s| s.emitir_recuperacao(conta, &senha),
            move |this: &mut Self, resposta, window, cx| {
                this.ocupado = false;
                this.senha.update(cx, |c, cx| c.por("", cx));
                match resposta {
                    Ok(codigo) => {
                        this.codigos.insert(conta, codigo);
                        this.pedindo = None;
                        this.ler(window, cx);
                    }
                    Err(erro) => this.erro_do_codigo = Some(erro.texto),
                }
                cx.notify();
            },
            window,
            cx,
        );
        cx.notify();
    }

    fn conta(&self, c: &ContaDaSaga, cx: &Context<Self>) -> Div {
        let id = c.id as u64;
        let sou_eu = c.id == self.comum.dados.read(cx).minha_conta();
        let gerado = self.codigos.get(&c.id).cloned();
        let pendente = c.recuperacao_ate.filter(|ate| *ate > tempo::agora());
        let tem_codigo = gerado.is_some() || pendente.is_some();
        let mut sobre = plural(c.servidores, "servidor", "servidores");
        if let Some(ate) = pendente.filter(|_| gerado.is_none()) {
            sobre += &format!(" · código pendente até {}", tempo::hora(ate));
        }
        let da_lista = c.clone();
        let quem = div()
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .text_size(px(14.))
                    .font_weight(FORTE)
                    .text_color(rgb(tema::TEXTO_FORTE))
                    .child(nome(&c.apelido, None, c.berserk, None))
                    .when(sou_eu, |d| {
                        d.child(selo("você", tema::TEXTO, tema::REALCE << 8 | 0xff))
                    })
                    .when(c.dono, |d| {
                        d.child(selo("DONO", tema::ROXO_TEXTO, tema::ROXO_FUNDO << 8 | 0xff))
                    }),
            )
            .child(explica(sobre).text_size(px(12.)));
        let conta = c.id;
        let linha = div()
            .flex()
            .items_center()
            .gap(px(12.))
            .py(px(10.))
            .child(avatar(sem_quadro(&c.apelido, c.foto.as_deref()), 36., cx))
            .child(quem)
            .when(!sou_eu && !c.dono, |d| {
                let texto = if tem_codigo {
                    "Novo código"
                } else {
                    "Código de senha"
                };
                d.child(miudo(apertar(
                    ("codigo", id),
                    Tom::Comum,
                    texto,
                    !self.ocupado && self.pedindo != Some(conta),
                    cx.listener(move |this: &mut Self, _, window, cx| {
                        this.pedir_codigo(Some(conta), window, cx);
                    }),
                )))
            })
            .child(miudo(apertar(
                ("berserk", id),
                Tom::Comum,
                if c.berserk {
                    "Tirar o Berserk"
                } else {
                    "Dar o Berserk"
                },
                !self.ocupado,
                cx.listener(move |this: &mut Self, _, window, cx| {
                    this.alternar_berserk(&da_lista, window, cx);
                }),
            )));
        let embaixo = if self.pedindo == Some(conta) {
            Some(self.pede_a_senha(&c.apelido, tem_codigo, cx))
        } else {
            gerado.map(|codigo| self.mostra_o_codigo(&c.apelido, codigo))
        };
        div().child(linha).children(embaixo)
    }

    fn pede_a_senha(&self, apelido: &str, tem_codigo: bool, cx: &Context<Self>) -> Div {
        let anterior = if tem_codigo {
            " O código anterior deixa de valer."
        } else {
            ""
        };
        let pode = !self.ocupado && !self.senha.read(cx).texto().is_empty();
        cartao()
            .child(explica(format!(
                "Para gerar o código de {apelido}, confirme a sua senha: com ele se entra na \
                 conta de {apelido}.{anterior}"
            )))
            .child(
                lado_a_lado(self.senha.clone())
                    .child(apertar(
                        "gerar",
                        Tom::Principal,
                        if self.ocupado {
                            "Gerando…"
                        } else {
                            "Gerar código"
                        },
                        pode,
                        cx.listener(|this: &mut Self, _, window, cx| this.gerar_codigo(window, cx)),
                    ))
                    .child(apertar(
                        "desistir",
                        Tom::Fantasma,
                        "Cancelar",
                        !self.ocupado,
                        cx.listener(|this: &mut Self, _, window, cx| {
                            this.pedir_codigo(None, window, cx);
                        }),
                    )),
            )
            .children(self.erro_do_codigo.clone().map(recado))
    }

    fn mostra_o_codigo(&self, apelido: &str, codigo: String) -> Div {
        let (comum, copia) = (self.comum.clone(), codigo.clone());
        cartao()
            .child(
                lado_a_lado(
                    div()
                        .text_size(px(20.))
                        .font_weight(NEGRITO)
                        .text_color(rgb(tema::TEXTO_FORTE))
                        .child(codigo),
                )
                .child(apertar(
                    "copiar",
                    Tom::Comum,
                    "Copiar",
                    true,
                    move |_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(copia.clone()));
                        comum.recado(Tipo::Sucesso, "Código copiado.", cx);
                    },
                )),
            )
            .child(explica(format!(
                "Mande para {apelido} por fora — WhatsApp, por exemplo. Vale uma hora e serve uma \
                 vez só. Ele não aparece de novo: gerar outro invalida este."
            )))
    }

    fn contas(&self, cx: &Context<Self>) -> Div {
        let procura = self.busca_de_conta.read(cx).texto().trim().to_owned();
        let todas = self.contas.as_deref().unwrap_or_default();
        let com = todas.iter().filter(|c| c.berserk).count();
        let achadas: Vec<Div> = todas
            .iter()
            .filter(|c| procura.is_empty() || busca::tem(&c.apelido, &procura))
            .map(|c| self.conta(c, cx))
            .collect();
        let contagem = if todas.is_empty() {
            String::new()
        } else {
            format!(
                " Com Berserk: {com} de {}.",
                plural(todas.len() as i64, "conta", "contas")
            )
        };
        div()
            .max_w(px(720.))
            .child(explica(format!(
                "O Berserk vale em toda a Saga, não num servidor: quem tem, tem em todo canto. A \
                 senha também é da conta — quem esqueceu a dele pede a você um código para \
                 escolher outra.{contagem}"
            )))
            .child(div().my(px(12.)).child(self.busca_de_conta.clone()))
            .map(|d| match &self.contas {
                None => d.child(vazio("Carregando…")),
                Some(_) if achadas.is_empty() => d.child(vazio("Ninguém com esse apelido.")),
                Some(_) => d.children(achadas),
            })
            .child(explica(
                "Cada servidor tem o cargo mais alto dele, e esse cargo manda naquele servidor: \
                 salas, cargos, moderação. Isto aqui é o que vale acima deles. Uma coisa não dá a \
                 outra.",
            )
            .mt(px(20.)))
    }

    // ---- os servidores ----

    fn lista(&self, cx: &Context<Self>) -> Div {
        let procura = self.busca.read(cx).texto().trim().to_owned();
        let Some(todos) = &self.servidores else {
            return div().child(vazio("Carregando…"));
        };
        let mut achados: Vec<&ServidorDaSaga> = todos
            .iter()
            .filter(|s| {
                let criador = s.criador.as_ref().map_or("", |c| &c.apelido);
                procura.is_empty() || busca::tem(&s.nome, &procura) || busca::tem(criador, &procura)
            })
            .collect();
        achados.sort_by_key(|s| (s.nome.to_lowercase(), s.id));
        let nada = achados.is_empty();
        div()
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(div().mb(px(8.)).child(self.busca.clone()))
            .children(achados.into_iter().map(|s| {
                let id = s.id;
                da_lista(("servidor", id as u64), self.escolhido == Some(id))
                    .py(px(6.))
                    .child(quadro_do_servidor(&s.como_servidor(), 34., 9., cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().truncate().child(s.nome.clone()))
                            .child(
                                explica(format!(
                                    "{} · {} online",
                                    plural(s.pessoas, "pessoa", "pessoas"),
                                    s.online
                                ))
                                .text_size(px(12.)),
                            ),
                    )
                    .when(s.em_call > 0, |d| {
                        d.child(selo(
                            format!("{} em call", s.em_call),
                            tema::VERDE_TEXTO,
                            tema::VERDE << 8 | 0x29,
                        ))
                    })
                    .on_click(cx.listener(move |this, _, window, cx| this.escolher(id, window, cx)))
            }))
            .when(nada, |d| {
                d.child(vazio(
                    "Nenhum servidor com esse nome, nem criado por esse apelido.",
                ))
            })
    }

    fn detalhe(&self, cx: &Context<Self>) -> Div {
        let Some(d) = &self.detalhe else {
            return vazio("Carregando…");
        };
        let s = &d.resumo;
        let criador = match &s.criador {
            Some(c) => format!("criado por {}", c.apelido),
            None => "nasceu sem dono".into(),
        };
        let (id, comum) = (s.id, self.comum.clone());
        let topo = div()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(quadro_do_servidor(&s.como_servidor(), 52., 13., cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(18.))
                            .font_weight(NEGRITO)
                            .text_color(rgb(tema::TEXTO_FORTE))
                            .child(s.nome.clone()),
                    )
                    .child(explica(format!(
                        "#{} · {criador} · {}",
                        s.id,
                        tempo::data(s.criado_em)
                    ))),
            )
            .when(s.sou_membro, |d| {
                d.child(miudo(apertar(
                    "abrir",
                    Tom::Comum,
                    "Abrir",
                    true,
                    move |_, window, cx| {
                        comum.fechar(window, cx);
                        comum.dados.update(cx, |d, cx| d.trocar_servidor(id, cx));
                    },
                )))
            });
        let vozes = d.salas.iter().filter(|s| s.de_voz()).count();
        let privadas = d.salas.iter().filter(|s| s.privada).count() as i64;
        let numeros = [
            ("Pessoas", s.pessoas.to_string(), String::new()),
            ("Online agora", s.online.to_string(), String::new()),
            ("Em call", s.em_call.to_string(), String::new()),
            (
                "Salas",
                format!("{vozes} voz · {} texto", d.salas.len() - vozes),
                plural(privadas, "privada", "privadas"),
            ),
            (
                "Mensagens em 7 dias",
                s.mensagens.na_semana.to_string(),
                format!("{} no total", s.mensagens.total),
            ),
            (
                "Última atividade",
                ha_quanto(s.mensagens.ultima_em),
                String::new(),
            ),
        ];
        div()
            .flex()
            .flex_col()
            .gap(px(20.))
            .child(topo)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .children(numeros.map(|(nome, valor, extra)| numero(nome, valor, extra))),
            )
            .child(self.em_call(d, cx))
            .child(pessoas(d, self.comum.dados.read(cx).minha_conta(), cx))
            .child(salas(d))
            .child(bloco("Cargos", d.cargos.len()).children(do_mais_alto(&d.cargos).map(cargo)))
            .child(explica(format!(
                "Convites ativos: {} · Sons no soundboard: {}. O que se escreve nas salas não \
                 aparece aqui: a administração mostra como o servidor está montado, não a \
                 conversa.",
                s.convites_ativos, s.sons
            )))
    }

    fn em_call(&self, d: &DetalheDoServidor, cx: &App) -> Div {
        let com_gente = d.salas.iter().filter(|s| !s.na_call.is_empty());
        let salas: Vec<Div> = com_gente
            .map(|s| {
                let gente = s.na_call.iter().map(|p| {
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_size(px(13.))
                        .child(avatar(sem_quadro(&p.name, p.foto.as_deref()), 22., cx))
                        .child(nome(&p.name, p.id_exibido.as_deref(), p.turbo, None))
                        .when(p.screen, |d| {
                            let tela = icone(icones::TELA, 14.);
                            d.child(tela.text_color(rgb(tema::ACENTO_TEXTO)))
                        })
                });
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(12.))
                    .child(icone(icones::ALTO_FALANTE, 15.).text_color(rgb(tema::TEXTO_APAGADO)))
                    .child(div().font_weight(FORTE).child(s.nome.clone()))
                    .children(gente)
            })
            .collect();
        let nada = salas.is_empty();
        bloco("Em call agora", 0)
            .children(salas)
            .when(nada, |d| d.child(explica("Ninguém em call.")))
    }
}

/// Um rosto de quem não se sabe o enquadramento.
pub fn sem_quadro<'a>(nome: &'a str, foto: Option<&'a str>) -> Rosto<'a> {
    Rosto {
        foto,
        ..Rosto::so_nome(nome)
    }
}

fn cartao() -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .mb(px(8.))
        .p(px(12.))
        .rounded(px(10.))
        .bg(rgb(tema::LATERAL))
        .border_1()
        .border_color(rgb(tema::BORDA))
}

fn bloco(titulo: &str, quantos: usize) -> Div {
    let quantos = if quantos > 0 {
        format!(" · {quantos}")
    } else {
        String::new()
    };
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .text_size(px(14.))
        .child(rotulo(format!("{}{quantos}", titulo.to_uppercase())).mb(px(4.)))
}

pub fn numero(nome: &'static str, valor: String, extra: String) -> Div {
    div()
        .flex_1()
        .min_w(px(130.))
        .p(px(12.))
        .rounded(px(10.))
        .bg(rgb(tema::LATERAL))
        .child(explica(nome).text_size(px(12.)))
        .child(
            div()
                .text_size(px(16.))
                .font_weight(NEGRITO)
                .text_color(rgb(tema::TEXTO_FORTE))
                .child(valor),
        )
        .when(!extra.is_empty(), |d| {
            d.child(explica(extra).text_size(px(12.)))
        })
}

fn do_mais_alto(cargos: &[CargoDaSaga]) -> impl Iterator<Item = &CargoDaSaga> {
    let mut ordem: Vec<&CargoDaSaga> = cargos.iter().collect();
    ordem.sort_by_key(|c| (-c.nivel, c.id));
    ordem.into_iter()
}

fn cargo(c: &CargoDaSaga) -> Div {
    let cor = cor_do_cargo(c.cor.as_deref()).unwrap_or(tema::TEXTO_APAGADO);
    let dado = |texto: String| explica(texto).flex_none().w(px(100.));
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .child(div().size(px(10.)).rounded_full().bg(rgb(cor)))
        .child(div().flex_1().min_w_0().truncate().child(c.nome.clone()))
        .child(dado(format!("nível {}", c.nivel)))
        .child(dado(plural(c.pessoas, "pessoa", "pessoas")))
        .child(dado(plural(
            c.permissoes.len() as i64,
            "permissão",
            "permissões",
        )))
}

fn pessoas(d: &DetalheDoServidor, eu: i64, cx: &App) -> Div {
    let em_call = |conta: i64| {
        let mut salas = d.salas.iter();
        let onde = salas.find(|s| s.na_call.iter().any(|p| p.usuario_id == Some(conta)));
        onde.map(|s| s.nome.clone())
    };
    let linha = |m: &Membro| {
        let dono = m.cargo.as_ref().is_some_and(|c| c.dono);
        let castigo = m.castigo_ate.is_some_and(|ate| ate > tempo::agora());
        let cinza = tema::REALCE << 8 | 0xff;
        let sobre = if m.banido {
            let quando = m.banido_em.map(|t| format!(" em {}", tempo::data(t)));
            format!(
                "@{} · banido por {}{}",
                m.apelido,
                m.banido_por.as_deref().unwrap_or("alguém"),
                quando.unwrap_or_default()
            )
        } else if m.id == eu {
            format!("@{} · você", m.apelido)
        } else {
            format!("@{}", m.apelido)
        };
        let sala = em_call(m.id).map(|s| format!("em call · {s}"));
        div()
            .flex()
            .items_center()
            .gap(px(10.))
            .py(px(4.))
            .child(com_presenca(
                avatar(m, 32., cx),
                m.status.as_deref(),
                tema::CAIXA,
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().flex().font_weight(FORTE).child(nome(
                        &m.nome,
                        m.id_exibido.as_deref(),
                        m.turbo,
                        None,
                    )))
                    .child(explica(sobre).text_size(px(12.))),
            )
            .when(dono, |d| {
                d.child(selo("criou o servidor", tema::TEXTO, cinza))
            })
            .when(m.dono_da_saga, |d| {
                d.child(selo("dono da Saga", tema::TEXTO, cinza))
            })
            .when(castigo, |d| {
                d.child(selo("de castigo", tema::AMBAR, tema::AMBAR << 8 | 0x29))
            })
            .children(sala.map(|s| selo(s, tema::VERDE_TEXTO, tema::VERDE << 8 | 0x29)))
    };
    let do_cargo = |cargo: Option<&CargoDaSaga>| {
        let conhecido = |id| d.cargos.iter().any(|c| c.id == id);
        let daqui: Vec<Div> = d
            .membros
            .iter()
            .filter(|m| !m.banido)
            .filter(|m| {
                let id = m.cargo.as_ref().map(|c| c.id).filter(|id| conhecido(*id));
                id == cargo.map(|c| c.id)
            })
            .map(linha)
            .collect();
        if daqui.is_empty() {
            return None;
        }
        let (nome, cor) = match cargo {
            Some(c) => (c.nome.as_str(), cor_do_cargo(c.cor.as_deref())),
            None => ("Sem cargo", None),
        };
        let titulo = format!("{} — {}", nome.to_uppercase(), daqui.len());
        let titulo = rotulo(titulo)
            .mt(px(6.))
            .when_some(cor, |d, cor| d.text_color(rgb(cor)));
        Some(div().child(titulo).children(daqui))
    };
    let grupos: Vec<Div> = do_mais_alto(&d.cargos)
        .map(Some)
        .chain([None])
        .filter_map(do_cargo)
        .collect();
    let banidos: Vec<Div> = d.membros.iter().filter(|m| m.banido).map(linha).collect();
    let presentes = d.membros.len() - banidos.len();
    div()
        .flex()
        .flex_col()
        .gap(px(20.))
        .child(bloco("Pessoas", presentes).children(grupos))
        .when(!banidos.is_empty(), |d| {
            d.child(bloco("Banidos", banidos.len()).children(banidos))
        })
}

fn salas(d: &DetalheDoServidor) -> Div {
    let linha = |s: &SalaDaSaga| {
        let desenho = if s.de_voz() {
            icones::ALTO_FALANTE
        } else {
            icones::TEXTO
        };
        let veem: Vec<&str> = do_mais_alto(&d.cargos)
            .filter(|c| s.cargos.contains(&c.id))
            .map(|c| c.nome.as_str())
            .collect();
        let mut sobre = Vec::new();
        if s.privada {
            sobre.push(if veem.is_empty() {
                "vê: nenhum cargo — só quem criou".into()
            } else {
                format!("vê: {}", veem.join(", "))
            });
        }
        if s.papel.is_some() {
            sobre.push("notas da Saga".into());
        } else if !s.de_voz() {
            sobre.push(match s.mensagens.total {
                0 => "nenhuma mensagem".into(),
                n => format!(
                    "{} · última {}",
                    plural(n, "mensagem", "mensagens"),
                    ha_quanto(s.mensagens.ultima_em)
                ),
            });
        }
        div()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(icone(desenho, 15.).text_color(rgb(tema::TEXTO_APAGADO)))
            .child(div().child(s.nome.clone()))
            .when(s.privada, |d| {
                d.child(icone(icones::CADEADO, 13.).text_color(rgb(tema::TEXTO_APAGADO)))
            })
            .child(
                explica(sobre.join(" · "))
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(12.)),
            )
    };
    let da_categoria = |id: Option<i64>| d.salas.iter().filter(move |s| s.categoria_id == id);
    bloco("Salas", d.salas.len())
        .children(da_categoria(None).map(linha))
        .children(d.categorias.iter().flat_map(|c| {
            let mut daqui = da_categoria(Some(c.id)).map(linha).peekable();
            let titulo = daqui
                .peek()
                .is_some()
                .then(|| rotulo(c.nome.to_uppercase()));
            titulo.map(|t| t.mt(px(6.))).into_iter().chain(daqui)
        }))
}

impl Render for Administracao {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let fecha = self.comum.clone();
        let aba = |texto: &'static str, qual: Aba| {
            segmento(
                texto,
                texto,
                self.aba == qual,
                cx.listener(move |this, _, window, cx| {
                    this.aba = qual;
                    // O erro era da outra aba.
                    this.erro = None;
                    this.ler(window, cx);
                    cx.notify();
                }),
            )
        };
        let por_decidir = self.relatos.read(cx).por_decidir() as i64;
        let corpo: AnyElement = match self.aba {
            Aba::Contas => self.contas(cx).into_any_element(),
            Aba::Relatos => self.relatos.clone().into_any_element(),
            Aba::Servidores => {
                lista_e_detalhe(260., self.lista(cx), self.detalhe(cx)).into_any_element()
            }
        };
        moldura(1000.)
            .h_full()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(16.))
                    .h(px(56.))
                    .pl(px(24.))
                    .pr(px(12.))
                    .border_b_1()
                    .border_color(rgb(tema::REALCE))
                    .child(
                        div()
                            .text_size(px(16.))
                            .font_weight(NEGRITO)
                            .text_color(rgb(tema::TEXTO_FORTE))
                            .child("Administração da Saga"),
                    )
                    .child(
                        segmentos("aba")
                            .child(aba("Servidores", Aba::Servidores))
                            .child(aba("Contas", Aba::Contas))
                            .child(
                                aba("Relatos", Aba::Relatos)
                                    .gap(px(6.))
                                    .when(por_decidir > 0, |d| {
                                        d.child(contagem(por_decidir, true))
                                    }),
                            ),
                    )
                    .child(div().flex_1())
                    .child(
                        botao_de_icone("fechar", icones::FECHAR, 32., "Fechar (Esc)")
                            .on_click(move |_, w, cx| fecha.fechar(w, cx)),
                    ),
            )
            .child(
                div()
                    .id(("corpo", self.aba as u64))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p(px(24.))
                    .children(self.erro.clone().map(|erro| {
                        div()
                            .mb(px(16.))
                            .p(px(12.))
                            .rounded(px(10.))
                            .bg(rgba(tema::AMBAR << 8 | 0x1a))
                            .text_size(px(13.))
                            .child(format!("Não consegui atualizar agora. {erro}"))
                    }))
                    .child(corpo),
            )
    }
}
