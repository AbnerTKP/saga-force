//! A call em que se está: em que sala, com quem, e a volta sozinha quando a rede cai.

use crate::palco::Palco;
use call::{Call, Estado, Pessoa, Situacao};
use gpui::{Context, Entity, EventEmitter, Task, Window, prelude::*};
use servidor::{Erro, Servidor};
use std::time::{Duration, Instant};

/// Por quanto tempo se tenta voltar, e de quanto em quanto.
const INSISTE: Duration = Duration::from_secs(30);
const ENTRE_TENTATIVAS: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SalaDaVoz {
    pub id: i64,
    pub nome: String,
    pub servidor: i64,
    pub nome_do_servidor: String,
}

pub enum NaCall {
    Entrei,
    Sai,
    Recado(String),
    Erro(Erro),
}

pub struct Chamada {
    pub call: Call,
    pub estado: Estado,
    /// A sala em que estou ou estou entrando.
    pub sala: Option<SalaDaVoz>,
    pub palco: Entity<Palco>,
    /// A live ocupa a tela inteira do computador.
    pub tela_cheia: bool,
    /// Quem pede o crachá. É do servidor da sala, que pode não ser o que está na tela.
    servidor: Option<Servidor>,
    /// Quem assistir assim que entrar.
    assistir: Option<String>,
    entrando: Option<Task<()>>,
    _ouve: Task<()>,
}

impl EventEmitter<NaCall> for Chamada {}

impl Chamada {
    pub fn nova(call: Call, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let palco = cx.new(|cx| Palco::novo(call.vitrine(), window, cx));
        let mut estado = call.estado();
        let agora = estado.borrow().clone();
        let ouve = cx.spawn_in(window, async move |this, cx| {
            while estado.changed().await.is_ok() {
                let novo = estado.borrow_and_update().clone();
                let seguiu = this.update_in(cx, |this, window, cx| this.mudou(novo, window, cx));
                if seguiu.is_err() {
                    break;
                }
            }
        });
        Self {
            call,
            estado: agora,
            sala: None,
            palco,
            tela_cheia: false,
            servidor: None,
            assistir: None,
            entrando: None,
            _ouve: ouve,
        }
    }

    pub fn na_sala(&self, id: i64) -> bool {
        self.sala.as_ref().is_some_and(|s| s.id == id)
    }

    pub fn dentro(&self) -> bool {
        self.estado.situacao == Situacao::Dentro
    }

    pub fn pessoa(&self, identidade: &str) -> Option<&Pessoa> {
        let todas = &self.estado.pessoas;
        todas.iter().find(|p| p.identidade == identidade)
    }

    /// Quem assiste à live de alguém, pelo nome.
    pub fn plateia(&self, dono: &str) -> Vec<String> {
        self.estado
            .pessoas
            .iter()
            .filter(|p| p.assistindo.as_deref() == Some(dono) && p.identidade != dono)
            .map(|p| p.nome.clone())
            .collect()
    }

    pub fn entrar(
        &mut self,
        sala: SalaDaVoz,
        servidor: Servidor,
        assistir: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if self.na_sala(sala.id) {
            if assistir.is_some() {
                self.call.assistir(assistir);
            }
            return;
        }
        let antes = self.sala.replace(sala);
        self.servidor = Some(servidor);
        self.assistir = assistir;
        self.pedir_cracha(antes, None, cx);
    }

    /// `ate` é até quando insistir: só a queda insiste.
    fn pedir_cracha(
        &mut self,
        antes: Option<SalaDaVoz>,
        ate: Option<Instant>,
        cx: &mut Context<Self>,
    ) {
        let (Some(sala), Some(servidor)) = (&self.sala, &self.servidor) else {
            return;
        };
        let (id, mut servidor) = (sala.id, servidor.clone());
        servidor.no_servidor(Some(sala.servidor));
        self.entrando = Some(cx.spawn(async move |this, cx| {
            let resposta = loop {
                let pede = servidor.clone();
                let resposta = cx.background_spawn(async move { pede.cracha(id) }).await;
                // Só a falta de rede vale insistir: um "não pode" continua sendo "não pode".
                let sem_rede = matches!(&resposta, Err(e) if e.codigo.is_none());
                if sem_rede && ate.is_some_and(|ate| Instant::now() < ate) {
                    cx.background_executor().timer(ENTRE_TENTATIVAS).await;
                    continue;
                }
                break resposta;
            };
            let _ = this.update(cx, |this, cx| {
                match resposta {
                    Ok(cracha) => this.call.entrar(&cracha.url, &cracha.token),
                    Err(erro) => {
                        // Recusado numa sala, continuo na outra em que já estava.
                        this.sala = antes.filter(|_| this.estado.situacao != Situacao::Fora);
                        cx.emit(NaCall::Erro(erro));
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub fn sair(&mut self, cx: &mut Context<Self>) {
        self.entrando = None;
        self.assistir = None;
        if self.sala.take().is_some() {
            cx.emit(NaCall::Sai);
        }
        self.call.sair();
        cx.notify();
    }

    fn mudou(&mut self, novo: Estado, window: &mut Window, cx: &mut Context<Self>) {
        let antes = std::mem::replace(&mut self.estado, novo);
        let agora = &self.estado;
        if agora.assistindo.is_none() && std::mem::take(&mut self.tela_cheia) {
            window.toggle_fullscreen();
        }
        if agora.assistindo != antes.assistindo {
            self.palco.update(cx, |p, cx| p.esvaziar(window, cx));
        }
        if agora.situacao == Situacao::Dentro && antes.situacao == Situacao::Entrando {
            cx.emit(NaCall::Entrei);
        }
        if let Some(aviso) = agora.aviso.clone().filter(|_| agora.aviso != antes.aviso) {
            cx.emit(NaCall::Recado(aviso));
        }
        // Quem eu ia assistir só aparece um instante depois de eu entrar.
        let no_ar = |quem: &mut String| {
            let mut pessoas = agora.pessoas.iter();
            pessoas.any(|p| p.identidade == *quem && p.transmitindo)
        };
        if let Some(quem) = self.assistir.take_if(no_ar) {
            self.call.assistir(Some(quem));
        }
        if agora.situacao == Situacao::Fora && antes.situacao != Situacao::Fora {
            if agora.caiu && self.sala.is_some() {
                self.assistir = antes.assistindo;
                self.pedir_cracha(None, Some(Instant::now() + INSISTE), cx);
            } else if self.sala.take().is_some() {
                cx.emit(NaCall::Sai);
            }
        }
        cx.notify();
    }

    /// Sai da sala antes de a janela acabar, para ninguém ficar vendo um fantasma na call.
    pub fn encerrar(&mut self) {
        self.call.encerrar();
    }
}
