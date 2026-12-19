//! As páginas da minha conta: o perfil, a senha e o e-mail, e como o app abre.

use super::{
    Folha, Pendente,
    folha::{apertar, aviso, chave, com_nome, folha, linha, ponte, primeira, secao},
};
use crate::{
    campo::{self, Campo},
    comum::Comum,
    dados::{Dados, Tipo},
    imagem::EscolherImagem,
    pecas::{Tom, elo, explica},
    sistema,
};
use gpui::{App, Context, Entity, Focusable, Subscription, Window, div, prelude::*, px};
use nucleo::{
    codigo::{self, parece_email},
    protocolo::EstadoDoEmail,
    tema,
};
use servidor::{Erro, Imagem, Servidor};

// ---- o perfil ----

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
        let atual = comum.dados.read(cx).eu().nome.clone();
        let nome = cx.new(|cx| {
            Campo::novo("Seu nome aqui", cx)
                .ate(32)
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
            foto: cx.new(|cx| EscolherImagem::nova(&comum, Imagem::MinhaFoto, cx)),
            capa: cx.new(|cx| EscolherImagem::nova(&comum, Imagem::MeuBanner, cx)),
            _ouve: [ouve, cx.observe(&comum.dados, |_, _, cx| cx.notify())],
            comum,
        }
    }
}

impl Folha for Perfil {
    fn pendente(&self, cx: &App) -> Option<Pendente> {
        let (nome, dados) = (self.nome.read(cx), self.comum.dados.read(cx));
        dados.atual()?;
        (nome.texto().trim() != dados.eu().nome).then(|| Pendente {
            pode: !nome.vazio(),
            ocupado: self.ocupado,
            ..Default::default()
        })
    }

    fn salvar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let nome = self.nome.read(cx).texto().trim().to_owned();
        if !self.pendente(cx).is_some_and(|p| p.pode && !p.ocupado) {
            return;
        }
        self.ocupado = true;
        self.comum.clone().perguntar(
            move |s| s.mudar_meu_nome(&nome),
            |this: &mut Self, resposta, _, cx| {
                this.ocupado = false;
                match resposta {
                    Ok(eu) => {
                        this.nome.update(cx, |c, cx| c.por(eu.nome.clone(), cx));
                        this.comum.dados.update(cx, |d, cx| d.mudei(eu, cx));
                        this.comum.recado(Tipo::Sucesso, "Nome salvo.", cx);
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
        let atual = self.comum.dados.read(cx).eu().nome.clone();
        self.nome.update(cx, |c, cx| c.por(atual, cx));
        cx.notify();
    }
}

impl Render for Perfil {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dados = self.comum.dados.read(cx);
        let (eu, aqui) = (dados.eu(), dados.atual().map(|s| &s.nome));
        let animada = if eu.turbo {
            "Foto e capa animadas (GIF) valem: você tem o Berserk."
        } else {
            "Imagem animada é do Berserk; parada, todo mundo pode."
        };
        folha(
            "Seu perfil",
            "A foto e a capa são da sua conta e vão com você para todos os servidores.",
        )
        .child(
            primeira(secao("Imagens"))
                .child(self.foto.clone())
                .child(self.capa.clone())
                .child(explica(animada)),
        )
        .child(match aqui {
            Some(servidor) => secao(&format!("Seu nome em {servidor}"))
                .child(self.nome.clone())
                .child(
                    explica(format!(
                        "O nome que aparece é de cada servidor: este vale só em {servidor}. O \
                         apelido de entrada, @{}, não muda.",
                        eu.apelido
                    ))
                    .mt(px(8.)),
                ),
            None => explica(
                "O nome que aparece é de cada servidor. Entre num servidor para escolher o seu \
                 nele.",
            ),
        })
        .child(ponte("A senha e o e-mail ficam em Conta e segurança."))
    }
}

// ---- a conta ----

pub struct Conta {
    comum: Comum,
    atual: Entity<Campo>,
    nova: Entity<Campo>,
    repetida: Entity<Campo>,
    trocando: bool,
    erro: Option<String>,
    email: Entity<Email>,
    _ouve: Vec<Subscription>,
}

impl Conta {
    pub fn nova(comum: Comum, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let [atual, nova, repetida] =
            [(); 3].map(|()| cx.new(|cx| Campo::novo("", cx).senha().de_pagina()));
        let ouve = [&atual, &nova, &repetida].map(|campo| {
            let este = campo.clone();
            cx.subscribe_in(campo, window, move |this, _, e, window, cx| match e {
                campo::Evento::Confirmou => {
                    let proximo = match &este {
                        c if *c == this.atual => Some(this.nova.clone()),
                        c if *c == this.nova => Some(this.repetida.clone()),
                        _ => None,
                    };
                    match proximo {
                        Some(campo) => campo.focus_handle(cx).focus(window, cx),
                        None => this.trocar(window, cx),
                    }
                }
                _ => cx.notify(),
            })
        });
        Self {
            email: cx.new(|cx| Email::novo(comum.clone(), window, cx)),
            comum,
            atual,
            nova,
            repetida,
            trocando: false,
            erro: None,
            _ouve: ouve.into(),
        }
    }

    fn campos(&self) -> [&Entity<Campo>; 3] {
        [&self.atual, &self.nova, &self.repetida]
    }

    fn pode(&self, cx: &App) -> bool {
        !self.trocando && self.campos().iter().all(|c| !c.read(cx).vazio())
    }

    fn trocar(&mut self, window: &Window, cx: &mut Context<Self>) {
        if !self.pode(cx) {
            return;
        }
        self.trocando = true;
        self.erro = None;
        let [atual, nova, repetida] = self.campos().map(|c| c.read(cx).texto().to_owned());
        self.comum.clone().perguntar(
            move |s| s.trocar_senha(&atual, &nova, &repetida),
            |this: &mut Self, resposta, _, cx| {
                this.trocando = false;
                match resposta {
                    Ok(encerradas) => {
                        for campo in this.campos() {
                            campo.update(cx, |c, cx| c.por("", cx));
                        }
                        let texto = if encerradas > 0 {
                            "Senha trocada. Onde mais a conta estava aberta, vai ser preciso \
                             entrar de novo."
                        } else {
                            "Senha trocada."
                        };
                        this.comum.recado(Tipo::Sucesso, texto, cx);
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

impl Folha for Conta {}

impl Render for Conta {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let sessao = &self.comum.dados.read(cx).sessao;
        let tem_email = sessao.email.email_ligado || sessao.email.email.is_some();
        let nomes = ["Senha atual", "Senha nova", "Repita a senha nova"];
        let campos = nomes.into_iter().zip(self.campos());
        let troca = cx.listener(|this: &mut Self, _, window, cx| this.trocar(window, cx));
        let texto = if self.trocando {
            "Trocando…"
        } else {
            "Trocar senha"
        };
        folha(
            "Conta e segurança",
            "O que protege a sua conta. Vale em qualquer computador.",
        )
        .child(primeira(secao("Apelido de entrada")).child(linha(
            format!("@{}", sessao.eu.apelido),
            "É com ele que você entra. Não muda — o nome que aparece em cada servidor, sim \
                 (em Seu perfil).",
        )))
        .when(tem_email, |d| d.child(self.email.clone()))
        .child(
            secao("Senha")
                .gap(px(12.))
                .max_w(px(420.))
                .children(campos.map(|(nome, campo)| com_nome(nome, campo.clone())))
                .child(explica(
                    "Trocar a senha tira a sua conta dos outros computadores em que ela estava \
                     aberta. Neste você continua.",
                ))
                .children(self.erro.clone().map(|e| aviso(e, tema::ACENTO).mb_0()))
                .child(div().flex().child(apertar(
                    "trocar-senha",
                    Tom::Principal,
                    texto,
                    self.pode(cx),
                    troca,
                ))),
        )
    }
}

// ---- o e-mail ----

#[derive(Clone, Copy, PartialEq)]
enum Passo {
    Fechado,
    Endereco,
    Codigo,
}

/// Pôr ou trocar o e-mail: diz o endereço, e confirma com o código que chegou nele.
struct Email {
    comum: Comum,
    passo: Passo,
    endereco: Entity<Campo>,
    codigo: Entity<Campo>,
    ocupado: bool,
    erro: Option<String>,
    _ouve: [Subscription; 2],
}

impl Email {
    fn novo(comum: Comum, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let pendente = comum.dados.read(cx).sessao.email.email_pendente.clone();
        let passo = if pendente.is_some() {
            Passo::Codigo
        } else {
            Passo::Fechado
        };
        let endereco = cx.new(|cx| {
            let campo = Campo::novo("voce@exemplo.com", cx).ate(254).de_pagina();
            campo.com(pendente.unwrap_or_default())
        });
        let codigo = cx.new(|cx| {
            let campo = Campo::novo("XXXX-XXXX", cx).de_pagina();
            campo.com_filtro(codigo::formatar)
        });
        Self {
            _ouve: [&endereco, &codigo].map(|campo| {
                cx.subscribe_in(campo, window, |this, _, e, window, cx| match e {
                    campo::Evento::Confirmou => this.seguir(window, cx),
                    _ => cx.notify(),
                })
            }),
            comum,
            passo,
            endereco,
            codigo,
            ocupado: false,
            erro: None,
        }
    }

    fn pronto(&self, cx: &App) -> bool {
        !self.ocupado
            && match self.passo {
                Passo::Fechado => true,
                Passo::Endereco => parece_email(self.endereco.read(cx).texto()),
                Passo::Codigo => codigo::completo(self.codigo.read(cx).texto()),
            }
    }

    fn ir(&mut self, passo: Passo, window: &mut Window, cx: &mut Context<Self>) {
        self.passo = passo;
        self.erro = None;
        self.codigo.update(cx, |c, cx| c.por("", cx));
        let campo = match passo {
            Passo::Fechado => None,
            Passo::Endereco => Some(&self.endereco),
            Passo::Codigo => Some(&self.codigo),
        };
        if let Some(campo) = campo {
            campo.focus_handle(cx).focus(window, cx);
        }
        cx.notify();
    }

    fn pedir(
        &mut self,
        pedido: impl FnOnce(Servidor) -> Result<EstadoDoEmail, Erro> + Send + 'static,
        depois: Passo,
        feito: Option<&'static str>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.ocupado = true;
        self.erro = None;
        self.comum.clone().perguntar(
            pedido,
            move |this: &mut Self, resposta, window, cx| {
                this.ocupado = false;
                match resposta {
                    Ok(estado) => {
                        this.comum.dados.update(cx, |d, cx| {
                            d.sessao.email = estado;
                            cx.notify();
                        });
                        if let Some(feito) = feito {
                            this.comum.recado(Tipo::Sucesso, feito, cx);
                        }
                        this.ir(depois, window, cx);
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

    fn seguir(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.pronto(cx) {
            return;
        }
        match self.passo {
            Passo::Fechado => self.ir(Passo::Endereco, window, cx),
            Passo::Endereco => {
                let endereco = self.endereco.read(cx).texto().trim().to_owned();
                let mut estado = self.comum.dados.read(cx).sessao.email.clone();
                estado.email_pendente = Some(endereco.clone());
                let pedido = move |s: Servidor| s.pedir_codigo_do_email(&endereco).map(|()| estado);
                self.pedir(pedido, Passo::Codigo, None, window, cx);
            }
            Passo::Codigo => {
                let codigo = self.codigo.read(cx).texto().to_owned();
                let pedido = move |s: Servidor| s.confirmar_email(&codigo);
                let feito = Some("E-mail confirmado.");
                self.pedir(pedido, Passo::Fechado, feito, window, cx);
            }
        }
    }

    fn desistir(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.passo == Passo::Codigo {
            let pedido = |s: Servidor| s.desistir_do_email();
            self.pedir(pedido, Passo::Fechado, None, window, cx);
        }
        self.ir(Passo::Fechado, window, cx);
    }
}

impl Render for Email {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let estado = &self.comum.dados.read(cx).sessao.email;
        let endereco = self.endereco.read(cx).texto();
        let tem = estado.email.is_some();
        let situacao = match &estado.email {
            Some(email) => format!(
                "Confirmado: {email}. É por ele que você recupera a senha sozinho. Ninguém mais o \
                 vê."
            ),
            None => "A conta ainda não tem e-mail. Sem ele, quem esquece a senha depende do dono \
                     da Saga."
                .into(),
        };
        let botao = match (self.passo, self.ocupado) {
            (Passo::Fechado, _) if tem => "Trocar o e-mail",
            (Passo::Fechado, _) => "Pôr um e-mail",
            (Passo::Endereco, false) => "Mandar código",
            (Passo::Endereco, true) => "Mandando…",
            (Passo::Codigo, false) => "Confirmar",
            (Passo::Codigo, true) => "Confirmando…",
        };
        let segue = cx.listener(|this: &mut Self, _, window, cx| this.seguir(window, cx));
        let ligado = estado.email_ligado;
        secao("E-mail")
            .gap(px(12.))
            .max_w(px(420.))
            .child(explica(situacao))
            .when(self.passo == Passo::Endereco, |d| {
                let nome = if tem { "E-mail novo" } else { "E-mail" };
                d.child(com_nome(nome, self.endereco.clone()))
            })
            .when(self.passo == Passo::Codigo, |d| {
                let continua = if tem {
                    " Até confirmar, continua valendo o de cima."
                } else {
                    ""
                };
                let texto = self.codigo.read(cx).texto();
                d.child(explica(format!(
                    "Mandei um código para {endereco}. Ele vale uma hora.{continua}"
                )))
                .child(
                    com_nome("Código", self.codigo.clone())
                        .children(codigo::aviso(texto, true).map(explica)),
                )
            })
            .children(self.erro.clone().map(|e| aviso(e, tema::ACENTO).mb_0()))
            .when(self.passo != Passo::Fechado || ligado, |d| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(apertar(
                            "email",
                            Tom::Principal,
                            botao,
                            self.pronto(cx),
                            segue,
                        ))
                        .when(self.passo != Passo::Fechado, |d| {
                            d.child(elo("desistir", "cancelar").on_click(
                                cx.listener(|this, _, window, cx| this.desistir(window, cx)),
                            ))
                        }),
                )
            })
    }
}

// ---- como o app abre ----

pub struct Inicializacao {
    comum: Comum,
    /// `None` quando não se sabe, ou quando aqui não dá.
    liga_sozinho: Option<bool>,
}

impl Inicializacao {
    pub fn nova(comum: Comum, _: &mut Context<Self>) -> Self {
        Self {
            comum,
            liga_sozinho: sistema::abre_com_o_sistema(),
        }
    }
}

impl Folha for Inicializacao {}

impl Render for Inicializacao {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (nome, onde) = if cfg!(windows) {
            ("o Windows", " na barra de tarefas")
        } else if cfg!(target_os = "macos") {
            ("o macOS", " no Dock")
        } else {
            ("o sistema", "")
        };
        let sem = if self.liga_sozinho.is_none() {
            " Só vale no app instalado."
        } else {
            ""
        };
        let este = cx.weak_entity();
        let muda = move |liga: bool, _: &mut Window, cx: &mut App| {
            let _ = este.update(cx, |this, cx| {
                if let Err(erro) = sistema::abrir_com_o_sistema(liga) {
                    let texto = format!("Não consegui mudar isso: {erro}");
                    this.comum.recado(Tipo::Erro, texto, cx);
                }
                this.liga_sozinho = sistema::abre_com_o_sistema();
                cx.notify();
            });
        };
        folha("Inicialização", "Como o SAGA FORCE abre neste computador.")
            .child(
                primeira(secao("")).child(
                    linha(
                        format!("Abrir o SAGA FORCE junto com {nome}"),
                        format!(
                            "Aberto pelo sistema, ele vem encolhido{onde} — você já entra online \
                             para o pessoal sem uma janela na cara.{sem}"
                        ),
                    )
                    .child(chave(
                        "abrir-junto",
                        self.liga_sozinho == Some(true),
                        self.liga_sozinho.is_some(),
                        muda,
                    )),
                ),
            )
            .child(secao("Versão").child(linha(
                format!("SAGA FORCE v{}", crate::VERSAO),
                "A atualização é sozinha: quando sai uma versão nova, um aviso aparece no canto.",
            )))
    }
}

impl Dados {
    /// O que o servidor devolveu de mim depois de uma mudança.
    fn mudei(&mut self, eu: nucleo::protocolo::Membro, cx: &mut Context<Self>) {
        if let Some(m) = self.grupo.membros.iter_mut().find(|m| m.id == eu.id) {
            m.nome.clone_from(&eu.nome);
        }
        self.sessao.eu = eu;
        cx.notify();
    }
}
