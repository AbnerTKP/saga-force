//! A tela de entrar: entrar na conta, criar uma, ou trocar a senha que se esqueceu.

use crate::{
    camadas::Camadas,
    campo::{Campo, Evento},
    config::folha::{com_nome, segmento, segmentos},
    pecas::{NEGRITO, PRETO, Tom, botao, elo, explica, recado},
    saga,
};
use gpui::{
    Context, Div, Entity, EventEmitter, Focusable, Image, SharedString, Stateful, Subscription,
    Task, Window, div, img, prelude::*, px, rgb,
};
use nucleo::{
    codigo::{self, parece_email},
    protocolo::Sessao,
    tema,
};
use servidor::{Erro, Servidor};
use std::sync::Arc;

pub struct Entrou {
    pub servidor: Servidor,
    pub sessao: Sessao,
}

#[derive(Clone, Copy, PartialEq)]
enum Modo {
    Entrar,
    Criar,
    /// Pedir que o código vá para o e-mail da conta.
    PedirCodigo,
    /// Digitar o código e a senha nova.
    Trocar {
        por_email: bool,
    },
}

pub struct TelaDeEntrar {
    logo: Arc<Image>,
    camadas: Entity<Camadas>,
    servidor: Servidor,
    modo: Modo,
    /// Se este servidor sabe mandar e-mail. Enquanto não se sabe, vale que não.
    manda_email: bool,
    apelido: Entity<Campo>,
    email: Entity<Campo>,
    codigo: Entity<Campo>,
    senha: Entity<Campo>,
    repetida: Entity<Campo>,
    erro: Option<String>,
    esperando: Option<Task<()>>,
    _pergunta: Task<()>,
    _ouve: Vec<Subscription>,
}

impl EventEmitter<Entrou> for TelaDeEntrar {}

impl TelaDeEntrar {
    pub fn nova(
        (logo, camadas): (Arc<Image>, Entity<Camadas>),
        servidor: Servidor,
        quem: &str,
        erro: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let apelido = cx.new(|cx| Campo::novo("seu apelido", cx).ate(254));
        let email = cx.new(|cx| Campo::novo("voce@exemplo.com", cx).ate(254));
        let codigo = cx.new(|cx| Campo::novo("XXXX-XXXX", cx).com_filtro(codigo::formatar));
        let senha = cx.new(|cx| Campo::novo("sua senha", cx).senha());
        let repetida = cx.new(|cx| Campo::novo("a mesma, de novo", cx).senha());
        let ouve = [&apelido, &email, &codigo, &senha, &repetida].map(|campo| {
            let este = campo.clone();
            cx.subscribe_in(campo, window, move |this, _, e, window, cx| match e {
                Evento::Confirmou => this.seguir(&este, window, cx),
                _ => cx.notify(),
            })
        });
        apelido.focus_handle(cx).focus(window, cx);
        if !quem.is_empty() {
            apelido.update(cx, |c, cx| c.por(quem, cx));
            senha.focus_handle(cx).focus(window, cx);
        }
        let pergunta = servidor.clone();
        let manda = cx.background_spawn(async move { pergunta.manda_email() });
        Self {
            logo,
            camadas,
            servidor,
            modo: Modo::Entrar,
            manda_email: false,
            apelido,
            email,
            codigo,
            senha,
            repetida,
            erro,
            esperando: None,
            _pergunta: cx.spawn(async move |this, cx| {
                let manda = manda.await;
                let _ = this.update(cx, |this, cx| {
                    this.manda_email = manda;
                    cx.notify();
                });
            }),
            _ouve: ouve.into(),
        }
    }

    /// Campos preenchidos para a foto.
    #[cfg(feature = "foto")]
    pub fn preencher(
        &mut self,
        apelido: &'static str,
        senha: &'static str,
        cx: &mut Context<Self>,
    ) {
        self.apelido.update(cx, |c, cx| c.por(apelido, cx));
        self.senha.update(cx, |c, cx| c.por(senha, cx));
    }

    #[cfg(feature = "foto")]
    pub fn mostrar(&mut self, qual: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.trocar(
            match qual {
                "criar-conta" => Modo::Criar,
                _ => Modo::Trocar { por_email: false },
            },
            window,
            cx,
        );
    }

    /// Os campos da vez, na ordem em que aparecem.
    fn campos(&self) -> Vec<(&'static str, &Entity<Campo>)> {
        let (apelido, senha, repetida) = (&self.apelido, &self.senha, &self.repetida);
        match self.modo {
            Modo::Entrar => vec![("Apelido", apelido), ("Senha", senha)],
            Modo::Criar => {
                let mut campos = vec![("Apelido", apelido)];
                if self.manda_email {
                    campos.push(("E-mail", &self.email));
                }
                campos.extend([("Senha", senha), ("Repita a senha", repetida)]);
                campos
            }
            Modo::PedirCodigo => vec![("Apelido ou e-mail", apelido)],
            Modo::Trocar { por_email } => {
                let mut campos = vec![
                    ("Código", &self.codigo),
                    ("Senha nova", senha),
                    ("Repita a senha nova", repetida),
                ];
                if !por_email {
                    campos.insert(0, ("Apelido", apelido));
                }
                campos
            }
        }
    }

    /// O Enter anda de campo em campo e, no último, manda.
    fn seguir(&mut self, este: &Entity<Campo>, window: &mut Window, cx: &mut Context<Self>) {
        let campos = self.campos();
        let onde = campos.iter().position(|(_, c)| *c == este);
        match onde.and_then(|i| campos.get(i + 1)) {
            Some((_, proximo)) => proximo.focus_handle(cx).focus(window, cx),
            None => self.mandar(window, cx),
        }
    }

    fn trocar(&mut self, modo: Modo, window: &mut Window, cx: &mut Context<Self>) {
        self.modo = modo;
        self.erro = None;
        self.esperando = None;
        for campo in [&self.senha, &self.repetida, &self.codigo] {
            campo.update(cx, |c, cx| c.por("", cx));
        }
        // O cursor vai para o primeiro que falta preencher.
        let vazio = self.campos().into_iter().find(|(_, c)| c.read(cx).vazio());
        if let Some((_, campo)) = vazio {
            campo.focus_handle(cx).focus(window, cx);
        }
        cx.notify();
    }

    fn falta(&self, cx: &Context<Self>) -> bool {
        let vazio = self.campos().iter().any(|(_, c)| c.read(cx).vazio());
        vazio
            || match self.modo {
                Modo::Criar => self.manda_email && !parece_email(self.email.read(cx).texto()),
                Modo::Trocar { .. } => !codigo::completo(self.codigo.read(cx).texto()),
                Modo::Entrar | Modo::PedirCodigo => false,
            }
    }

    fn mandar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.esperando.is_some() || self.falta(cx) {
            return;
        }
        self.erro = None;
        let texto = |c: &Entity<Campo>| c.read(cx).texto().to_owned();
        let apelido = texto(&self.apelido).trim().to_owned();
        let (senha, repetida) = (texto(&self.senha), texto(&self.repetida));
        let codigo = texto(&self.codigo);
        let email = self.manda_email.then(|| texto(&self.email));
        let (modo, mut servidor) = (self.modo, self.servidor.clone());
        let pedido = cx.background_spawn(async move {
            let sessao = match modo {
                Modo::Entrar => servidor.entrar(&apelido, &senha)?,
                Modo::Criar => {
                    let email = email.as_deref().map(str::trim);
                    servidor.cadastrar(&apelido, &senha, &repetida, email)?
                }
                Modo::Trocar { .. } => servidor.recuperar(&apelido, &codigo, &senha, &repetida)?,
                Modo::PedirCodigo => {
                    servidor.esqueci_a_senha(&apelido)?;
                    return Ok(None);
                }
            };
            Ok::<_, Erro>(Some(Entrou { servidor, sessao }))
        });
        self.esperando = Some(cx.spawn_in(window, async move |this, cx| {
            let resposta = pedido.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.esperando = None;
                match resposta {
                    Ok(Some(entrou)) => cx.emit(entrou),
                    Ok(None) => this.trocar(Modo::Trocar { por_email: true }, window, cx),
                    Err(erro) => {
                        this.erro = Some(erro.texto);
                        if this.modo == Modo::Entrar {
                            this.senha.update(cx, |c, cx| c.por("", cx));
                        }
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// O título e a explicação de quem está recuperando a senha.
    fn recuperando(&self) -> Option<&'static str> {
        Some(match self.modo {
            Modo::Entrar | Modo::Criar => return None,
            Modo::PedirCodigo => {
                "Mando um código para o e-mail da conta. Ele vale uma hora e serve uma vez só."
            }
            Modo::Trocar { por_email: true } => {
                "Se essa conta tiver e-mail, o código foi para lá. Ele vale uma hora e serve uma \
                 vez só. Não chegou? Olhe o spam."
            }
            Modo::Trocar { por_email: false } => {
                "Peça um código ao dono da Saga. Ele vale uma hora e serve uma vez só."
            }
        })
    }

    fn ajuda(&self, campo: &'static str, cx: &Context<Self>) -> Option<String> {
        match (campo, self.modo) {
            ("Apelido", Modo::Criar) => Some(
                "De 3 a 24 caracteres, sem espaços. Não dá para mudar depois — mas o nome que os \
                 outros veem, sim."
                    .into(),
            ),
            ("E-mail", _) => {
                Some("Serve para recuperar a senha. Chega um código para confirmar.".into())
            }
            ("Código", Modo::Trocar { por_email }) => {
                codigo::aviso(self.codigo.read(cx).texto(), por_email)
            }
            _ => None,
        }
    }

    fn elos(&self, cx: &Context<Self>) -> Vec<gpui::Stateful<gpui::Div>> {
        let vai = |id: &'static str, texto: &'static str, modo: Modo| {
            elo(id, texto)
                .on_click(cx.listener(move |this, _, window, cx| this.trocar(modo, window, cx)))
        };
        let pelo_dono = Modo::Trocar { por_email: false };
        match self.modo {
            Modo::Entrar => {
                let modo = if self.manda_email {
                    Modo::PedirCodigo
                } else {
                    pelo_dono
                };
                vec![vai("esqueci", "esqueci a senha", modo)]
            }
            Modo::Criar => Vec::new(),
            Modo::PedirCodigo => vec![vai(
                "pelo-dono",
                "sem e-mail na conta? peça o código ao dono",
                pelo_dono,
            )],
            Modo::Trocar { .. } if !self.manda_email => Vec::new(),
            Modo::Trocar { por_email } => {
                let texto = if por_email {
                    "não chegou? pedir outro código"
                } else {
                    "receber o código por e-mail"
                };
                vec![vai("por-email", texto, Modo::PedirCodigo)]
            }
        }
    }
}

impl Render for TelaDeEntrar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let esperando = self.esperando.is_some();
        let manda = match (self.modo, esperando) {
            (Modo::Entrar, true) => "Entrando…",
            (Modo::Entrar, false) => "Entrar",
            (Modo::Criar, true) => "Criando…",
            (Modo::Criar, false) => "Criar conta",
            (Modo::PedirCodigo, true) => "Mandando…",
            (Modo::PedirCodigo, false) => "Mandar código",
            (Modo::Trocar { .. }, true) => "Trocando…",
            (Modo::Trocar { .. }, false) => "Trocar e entrar",
        };
        let parado = esperando || self.falta(cx);
        let campos: Vec<_> = self
            .campos()
            .into_iter()
            .map(|(nome, campo)| {
                com_nome(nome, campo.clone()).children(self.ajuda(nome, cx).map(explica))
            })
            .collect();
        let aba = |texto: &'static str, modo: Modo| {
            segmento(
                texto,
                texto,
                self.modo == modo,
                cx.listener(move |this, _, window, cx| this.trocar(modo, window, cx)),
            )
        };
        let recuperando = self.recuperando();
        let elos = self.elos(cx).into_iter();
        cartao(&self.logo, "entrar", |d| {
            d.child(
                segmentos("modo")
                    .child(aba("Entrar", Modo::Entrar))
                    .child(aba("Criar conta", Modo::Criar)),
            )
            .children(recuperando.map(|texto| explicado("Recuperar a senha", texto)))
            .children(campos)
            .children(self.erro.clone().map(recado))
            .child(
                botao("mandar", Tom::Principal, None, manda)
                    .w_full()
                    .when(parado, |b| b.opacity(0.45))
                    .when(!parado, |b| {
                        b.on_click(cx.listener(|this, _, window, cx| this.mandar(window, cx)))
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_center()
                    .gap_x(px(18.))
                    .gap_y(px(8.))
                    .children(elos)
                    .child(do_registro(&self.camadas)),
            )
        })
    }
}

/// O cartão do meio da janela, com a logo no alto. Rola quando a janela é baixa.
pub fn cartao(
    logo: &Arc<Image>,
    id: &'static str,
    dentro: impl FnOnce(Div) -> Div,
) -> Stateful<Div> {
    let cabeca = div()
        .flex()
        .items_center()
        .gap(px(14.))
        .child(img(logo.clone()).size(px(52.)))
        .child(
            div()
                .child(
                    div()
                        .text_size(px(24.))
                        .line_height(px(28.))
                        .font_weight(PRETO)
                        .text_color(rgb(tema::TEXTO_FORTE))
                        .child("SAGA FORCE"),
                )
                .child(explica("Entre com a sua conta da Saga.").text_size(px(14.))),
        );
    let cartao = div()
        .flex()
        .flex_col()
        .flex_none()
        .gap(px(16.))
        .w(px(380.))
        .my_auto()
        .p(px(28.))
        .rounded(px(14.))
        .bg(rgb(tema::CAIXA))
        .border_1()
        .border_color(rgb(tema::REALCE))
        .child(cabeca);
    div()
        .id(id)
        .flex()
        .flex_col()
        .flex_1()
        .items_center()
        .overflow_y_scroll()
        .child(dentro(cartao))
}

/// O que se está fazendo, quando não é só entrar.
pub fn explicado(titulo: &'static str, texto: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(
            div()
                .text_size(px(16.))
                .font_weight(NEGRITO)
                .text_color(rgb(tema::TEXTO_FORTE))
                .child(titulo),
        )
        .child(explica(texto))
}

/// Sem conta não dá para relatar: o registro é o que resta a quem não consegue entrar.
pub fn do_registro(camadas: &Entity<Camadas>) -> Stateful<Div> {
    let camadas = camadas.clone();
    elo("registro", "deu erro? ver o registro").on_click(move |_, window, cx| {
        saga::registro(&camadas, window, cx);
    })
}
