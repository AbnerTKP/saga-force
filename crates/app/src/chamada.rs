//! A call em que se está: em que sala, com quem, e a volta sozinha quando a rede cai.

use crate::{
    ajustes::Ajustes,
    palco::Palco,
    sistema,
    sons::{Aviso, Sons},
};
use call::{Call, Estado, Pessoa, Situacao};
use gpui::{Context, Entity, EventEmitter, Task, Window, prelude::*};
use nucleo::{
    conexao::Conexao,
    som::{AjustesDoMicrofone, Volumes},
};
use servidor::{Erro, Servidor};
use som::{Saida, Som};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

/// Por quanto tempo se tenta voltar, e de quanto em quanto.
const INSISTE: Duration = Duration::from_secs(30);
const ENTRE_TENTATIVAS: Duration = Duration::from_secs(3);
/// Quantos sons se soltam por entrada na sala sem o Berserk.
pub const SONS_POR_ENTRADA: u32 = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SalaDaVoz {
    pub id: i64,
    pub nome: String,
    pub servidor: i64,
    pub nome_do_servidor: String,
}

/// O que ocupa a tela inteira do computador.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cheia {
    Live,
    /// De quem é a câmera.
    Camera(String),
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
    pub tela_cheia: Option<Cheia>,
    /// O volume de cada live antes de alguém tirar o som dela.
    pub antes_do_mudo: HashMap<String, f32>,
    /// O arquivo do som do soundboard que eu soltei, enquanto ele toca.
    pub som: Option<String>,
    soltos: u32,
    /// O nome do arquivo é o resumo do conteúdo: um som guardado aqui nunca fica velho.
    baixados: HashMap<String, Som>,
    sons: Sons,
    pub conexao: Conexao,
    /// Quantos medidores estão na tela.
    medindo: usize,
    /// O que a call já sabe dos ajustes.
    ajustes: Option<(Volumes, AjustesDoMicrofone, Option<String>)>,
    /// Quem pede o crachá. É do servidor da sala, que pode não ser o que está na tela.
    servidor: Option<Servidor>,
    /// Quem assistir assim que entrar.
    assistir: Option<String>,
    entrando: Option<Task<()>>,
    _ouve: Task<()>,
    _acompanha: Task<()>,
}

impl EventEmitter<NaCall> for Chamada {}

impl Chamada {
    pub fn nova(call: Call, saida: Saida, window: &mut Window, cx: &mut Context<Self>) -> Self {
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
        let mut conexao = call.conexao();
        let acompanha = cx.spawn(async move |this, cx| {
            while conexao.changed().await.is_ok() {
                let nova = conexao.borrow_and_update().clone();
                let seguiu = this.update(cx, |this, cx| {
                    // De novo a cada leitura: o sistema pode ter tirado a call da frente.
                    sistema::por_a_voz_na_frente(this.dentro());
                    this.conexao = nova;
                    cx.notify();
                });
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
            tela_cheia: None,
            antes_do_mudo: HashMap::new(),
            som: None,
            soltos: 0,
            baixados: HashMap::new(),
            sons: Sons::novos(saida),
            conexao: Conexao::default(),
            medindo: 0,
            ajustes: None,
            servidor: None,
            assistir: None,
            entrando: None,
            _ouve: ouve,
            _acompanha: acompanha,
        }
    }

    /// Passa à call o que mudou nos ajustes.
    pub fn ajustar(&mut self, ajustes: &Ajustes) {
        let microfone = ajustes.microfone.clone();
        let agora = (ajustes.volumes_da_call(), microfone, ajustes.saida.clone());
        let antes = self.ajustes.as_ref();
        if antes.map(|a| &a.0) != Some(&agora.0) {
            self.call.volumes(agora.0.clone());
        }
        if antes.map(|a| &a.1) != Some(&agora.1) {
            self.call.ajustar_microfone(agora.1.clone());
        }
        if antes.map(|a| &a.2) != Some(&agora.2) {
            self.sons.saida().escolher(agora.2.clone());
        }
        self.ajustes = Some(agora);
    }

    /// Toca um aviso da Saga. Sem fone, nada toca.
    pub fn avisar(&mut self, aviso: Aviso) {
        if !self.estado.surdo {
            self.sons.tocar(aviso);
        }
    }

    /// O microfone fica aberto enquanto houver um medidor na tela.
    pub fn medir(&mut self, sim: bool) {
        self.medindo = if sim {
            self.medindo + 1
        } else {
            self.medindo.saturating_sub(1)
        };
        self.call.medir_microfone(self.medindo > 0);
    }

    /// Quantos sons ainda dá para soltar nesta entrada. `None` é à vontade.
    pub fn sons_que_faltam(&self, berserk: bool) -> Option<u32> {
        (!berserk).then(|| SONS_POR_ENTRADA.saturating_sub(self.soltos))
    }

    /// Solta um som para a call inteira, baixando-o antes se for a primeira vez.
    pub fn soltar_som(
        &mut self,
        arquivo: String,
        url: String,
        servidor: Servidor,
        cx: &mut Context<Self>,
    ) {
        self.som = Some(arquivo.clone());
        self.soltos += 1;
        cx.notify();
        if let Some(som) = self.baixados.get(&arquivo) {
            return self.call.tocar_som(som.clone());
        }
        cx.spawn(async move |this, cx| {
            let baixa = cx.background_spawn(async move {
                let bytes = servidor.baixar(&url).map_err(|e| e.to_string())?;
                Som::de_arquivo(bytes).map_err(|e| e.to_string())
            });
            let baixado = baixa.await;
            let _ = this.update(cx, |this, cx| {
                // Enquanto baixava, dava para sair da sala ou desistir.
                let ainda = this.som.as_ref() == Some(&arquivo) && this.dentro();
                match baixado {
                    Ok(som) => {
                        this.baixados.insert(arquivo, som.clone());
                        if ainda {
                            this.call.tocar_som(som);
                        }
                    }
                    Err(erro) => {
                        this.soltos = this.soltos.saturating_sub(1);
                        if ainda {
                            this.som = None;
                        }
                        cx.emit(NaCall::Recado(format!("Som: {erro}")));
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    pub fn parar_som(&mut self, cx: &mut Context<Self>) {
        self.som = None;
        self.call.parar_som();
        cx.notify();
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
        self.sons.na_call(&antes, agora);
        // Acabou sozinho, não deu para tocar, ou a call acabou antes dele.
        let parou = antes.som_tocando && !agora.som_tocando;
        let nao_deu = agora.aviso.is_some() && !agora.som_tocando;
        if parou || nao_deu || agora.situacao == Situacao::Fora {
            self.som = None;
        }
        if agora.situacao == Situacao::Dentro
            && agora.sem_microfone != antes.sem_microfone
            && let Some(erro) = &agora.sem_microfone
        {
            let texto = format!("Você está na call, mas sem microfone: {erro}");
            cx.emit(NaCall::Recado(texto));
        }
        let acabou = match &self.tela_cheia {
            None => false,
            Some(Cheia::Live) => agora.assistindo.is_none(),
            Some(Cheia::Camera(quem)) => {
                let mut pessoas = agora.pessoas.iter();
                !pessoas.any(|p| p.identidade == *quem && p.camera)
            }
        };
        if acabou {
            self.tela_cheia = None;
            window.toggle_fullscreen();
        }
        if agora.assistindo != antes.assistindo {
            self.palco.update(cx, |p, cx| p.esvaziar(window, cx));
        }
        if agora.situacao == Situacao::Dentro && antes.situacao == Situacao::Entrando {
            self.soltos = 0;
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
