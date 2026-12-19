//! O passo entre entrar na conta e o app, para quem ainda não tem e-mail confirmado. Só aparece quando o
//! servidor manda e-mail, e trava: as saídas são sair da conta ou, sendo a falha nossa, entrar sem ele.

use crate::{
    camadas::Camadas,
    campo::{self, Campo},
    config::folha::com_nome,
    entrar::{cartao, do_registro, explicado},
    pecas::{Tom, botao, elo, explica, recado},
};
use gpui::{
    Context, Entity, EventEmitter, Focusable, Image, Subscription, Task, Window, div, prelude::*,
    px, rgb,
};
use nucleo::{
    codigo::{self, parece_email},
    protocolo::{EstadoDoEmail, Sessao},
    tema,
};
use servidor::{Erro, Servidor};
use std::sync::Arc;

pub enum Resolveu {
    Segue(Servidor, Box<Sessao>),
    Sair(Servidor),
}

#[derive(Clone, Copy, PartialEq)]
enum Pedido {
    Codigo,
    OutroCodigo,
    Confirmar,
}

pub struct FaltaEmail {
    logo: Arc<Image>,
    camadas: Entity<Camadas>,
    servidor: Servidor,
    sessao: Sessao,
    /// Já se mandou um código, e se espera que o digitem.
    no_codigo: bool,
    endereco: Entity<Campo>,
    codigo: Entity<Campo>,
    erro: Option<String>,
    /// A falha é do servidor ou de quem manda os e-mails, e não de quem digitou.
    falha_nossa: bool,
    mandou_outro: bool,
    esperando: Option<Task<()>>,
    _ouve: [Subscription; 2],
}

impl EventEmitter<Resolveu> for FaltaEmail {}

impl FaltaEmail {
    pub fn nova(
        logo: Arc<Image>,
        camadas: Entity<Camadas>,
        servidor: Servidor,
        sessao: Sessao,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let pendente = sessao.email.email_pendente.clone();
        // O código do cadastro não saiu: o endereço já tinha passado, então a falha foi nossa.
        let erro = sessao.email_erro.clone();
        let no_codigo = pendente.is_some();
        let endereco = cx.new(|cx| {
            let campo = Campo::novo("voce@exemplo.com", cx).ate(254);
            campo.com(pendente.unwrap_or_default())
        });
        let codigo = cx.new(|cx| Campo::novo("XXXX-XXXX", cx).com_filtro(codigo::formatar));
        let vez = if no_codigo { &codigo } else { &endereco };
        vez.focus_handle(cx).focus(window, cx);
        Self {
            _ouve: [&endereco, &codigo].map(|campo| {
                cx.subscribe_in(campo, window, |this, _, e, window, cx| match e {
                    campo::Evento::Confirmou => this.mandar(window, cx),
                    _ => cx.notify(),
                })
            }),
            logo,
            camadas,
            servidor,
            sessao,
            no_codigo,
            endereco,
            codigo,
            falha_nossa: erro.is_some(),
            erro,
            mandou_outro: false,
            esperando: None,
        }
    }

    fn pronto(&self, cx: &Context<Self>) -> bool {
        self.esperando.is_none()
            && if self.no_codigo {
                codigo::completo(self.codigo.read(cx).texto())
            } else {
                parece_email(self.endereco.read(cx).texto())
            }
    }

    fn mandar(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.pronto(cx) {
            let pedido = if self.no_codigo {
                Pedido::Confirmar
            } else {
                Pedido::Codigo
            };
            self.pedir(pedido, window, cx);
        }
    }

    fn pedir(&mut self, pedido: Pedido, window: &Window, cx: &mut Context<Self>) {
        self.erro = None;
        self.mandou_outro = false;
        let servidor = self.servidor.clone();
        let endereco = self.endereco.read(cx).texto().trim().to_owned();
        let codigo = self.codigo.read(cx).texto().to_owned();
        let resposta = cx.background_spawn(async move {
            if pedido == Pedido::Confirmar {
                servidor.confirmar_email(&codigo).map(Some)
            } else {
                servidor.pedir_codigo_do_email(&endereco).map(|()| None)
            }
        });
        self.esperando = Some(cx.spawn_in(window, async move |this, cx| {
            let resposta = resposta.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.respondeu(pedido, resposta, window, cx);
            });
        }));
        cx.notify();
    }

    fn respondeu(
        &mut self,
        pedido: Pedido,
        resposta: Result<Option<EstadoDoEmail>, Erro>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.esperando = None;
        match resposta {
            Ok(Some(estado)) => {
                self.sessao.email = estado;
                self.seguir(cx);
            }
            Ok(None) => {
                self.no_codigo = true;
                self.mandou_outro = pedido == Pedido::OutroCodigo;
                self.codigo.update(cx, |c, cx| c.por("", cx));
                self.codigo.focus_handle(cx).focus(window, cx);
            }
            Err(erro) => {
                self.falha_nossa = erro.passa();
                self.erro = Some(erro.texto);
            }
        }
        cx.notify();
    }

    fn seguir(&self, cx: &mut Context<Self>) {
        let sessao = Box::new(self.sessao.clone());
        cx.emit(Resolveu::Segue(self.servidor.clone(), sessao));
    }

    /// Desiste no servidor também, senão a próxima abertura voltaria ao código do endereço errado. Não
    /// conseguindo, o pedido do endereço novo toma o lugar do velho de qualquer jeito.
    fn trocar_endereco(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let servidor = self.servidor.clone();
        cx.background_spawn(async move { drop(servidor.desistir_do_email()) })
            .detach();
        self.no_codigo = false;
        self.erro = None;
        self.mandou_outro = false;
        self.esperando = None;
        self.codigo.update(cx, |c, cx| c.por("", cx));
        self.endereco.focus_handle(cx).focus(window, cx);
        cx.notify();
    }
}

impl Render for FaltaEmail {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pronto = self.pronto(cx);
        let manda = match (self.no_codigo, self.esperando.is_some()) {
            (false, false) => "Mandar código",
            (false, true) => "Mandando…",
            (true, false) => "Confirmar e entrar",
            (true, true) => "Confirmando…",
        };
        let (pede, campo, pe) = if self.no_codigo {
            let endereco = self.endereco.read(cx).texto();
            let aviso = codigo::aviso(self.codigo.read(cx).texto(), true);
            let outro = cx.listener(|this, _, window, cx| {
                if this.esperando.is_none() {
                    this.pedir(Pedido::OutroCodigo, window, cx);
                }
            });
            let troca = cx.listener(|this, _, window, cx| this.trocar_endereco(window, cx));
            (
                explicado(
                    "Confirme o e-mail",
                    format!(
                        "Mandei um código para {endereco}. Ele vale uma hora. Não chegou? Olhe o \
                         spam."
                    ),
                ),
                com_nome("Código", self.codigo.clone()).children(aviso.map(explica)),
                div()
                    .child(elo("outro-codigo", "mandar outro código").on_click(outro))
                    .child(elo("trocar-email", "trocar o e-mail").on_click(troca)),
            )
        } else {
            let sai = cx.listener(|this, _, _, cx| {
                cx.emit(Resolveu::Sair(this.servidor.clone()));
            });
            (
                explicado(
                    "Falta o seu e-mail",
                    "Cada conta guarda um e-mail: é por ele que você recupera a senha sozinho, sem \
                     depender de ninguém. Só se pede uma vez.",
                ),
                com_nome("E-mail", self.endereco.clone()),
                div()
                    .child(elo("sair", "sair da conta").on_click(sai))
                    .child(do_registro(&self.camadas)),
            )
        };
        let sem_ele = (self.falha_nossa && self.erro.is_some()).then(|| {
            let segue = cx.listener(|this, _, _, cx| this.seguir(cx));
            let elo = elo("sem-email", "entrar sem e-mail por agora").on_click(segue);
            div().flex().justify_center().child(elo)
        });
        cartao(&self.logo, "falta-email", |d| {
            d.child(pede)
                .child(campo)
                .children(self.erro.clone().map(recado))
                .children(sem_ele)
                .when(self.mandou_outro, |d| {
                    d.child(
                        explica("Mandei outro código. O anterior deixou de valer.")
                            .text_color(rgb(tema::VERDE_TEXTO)),
                    )
                })
                .child(
                    botao("mandar", Tom::Principal, None, manda)
                        .w_full()
                        .when(!pronto, |b| b.opacity(0.45))
                        .when(pronto, |b| {
                            b.on_click(cx.listener(|this, _, window, cx| this.mandar(window, cx)))
                        }),
                )
                .child(pe.flex().justify_center().gap(px(18.)))
        })
    }
}
