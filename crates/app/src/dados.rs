//! O que o servidor disse por último, e de quanto em quanto se pergunta de novo.

use crate::ajustes::{Ajustes, DaConta};
use gpui::{AppContext, AsyncApp, Context, EventEmitter, Task, WeakEntity};
use nucleo::{
    permissoes,
    pessoas::{Amizade, Pessoa, com_novidade},
    protocolo::{
        Amizades, Atividade, Cargo, Categoria, Conta, Conversa, ConversaAberta, DadosDoServidor,
        Membro, Movimento, Onde, Permissao, ResumoDosAmigos, Sala, Salas, Servidor as Grupo,
        Sessao, conta_da_identidade, identidade,
    },
    salas::{Posicao, marcar_lido},
};
use servidor::{Erro, Servidor};
use std::{
    collections::HashMap,
    path::PathBuf,
    time::{Duration, Instant},
};

/// O mesmo passo da Saga.
const DAS_SALAS: Duration = Duration::from_secs(4);
const DO_SERVIDOR: Duration = Duration::from_secs(10);
const DA_PRESENCA: Duration = Duration::from_secs(30);
/// Uma mudança de volume são dezenas de números; só o último interessa ao disco.
const PARA_GRAVAR: Duration = Duration::from_millis(600);

/// O que está no meio da tela.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Aberto {
    #[default]
    Nada,
    Sala(i64),
    Amigos,
    Conversa(i64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tipo {
    Erro,
    Aviso,
    Sucesso,
    Berserk,
    Info,
}

pub enum Aconteceu {
    SessaoCaiu(String),
    Recado(Tipo, String),
    /// Um moderador me levou para outra sala.
    Movido(Movimento),
    /// Chegou mensagem numa conversa que não está aberta.
    Chamaram(Box<Conversa>),
    /// Outra sala, conversa ou servidor no meio da tela.
    Abriu,
    /// Chegaram as salas, com a hora do servidor.
    SoubeDasSalas(i64),
    QueroSair,
}

pub struct Dados {
    pub servidor: Servidor,
    pub sessao: Sessao,
    pub salas: Vec<Sala>,
    pub categorias: Vec<Categoria>,
    pub conversas: Vec<Conversa>,
    pub resumo: ResumoDosAmigos,
    pub grupo: DadosDoServidor,
    /// `None` até o servidor dizer quem são: ninguém é diferente de não saber.
    pub amizades: Option<Amizades>,
    pub aberto: Aberto,
    /// A conversa que está aberta, com quem é e se ainda se pode escrever.
    pub conversa: Option<ConversaAberta>,
    /// A sala e o lugar das conversas em que eu estava, para voltar a eles.
    sala_de_antes: Option<i64>,
    conversas_de_antes: Option<Aberto>,
    /// Gente dos outros servidores por onde passei. Quem está na call comigo continua tendo rosto enquanto
    /// olho outro lugar.
    de_fora: HashMap<i64, Pessoa>,
    pub erro_da_rede: Option<String>,
    /// Falso até as salas deste servidor chegarem.
    pub carregou: bool,
    pub status: &'static str,
    ausente: bool,
    pub atividade: Option<Atividade>,
    /// Quem acabei de mover, até aparecer na sala nova.
    a_caminho: HashMap<String, ACaminho>,
    ajustes: Ajustes,
    caminho: Option<PathBuf>,
    /// A última mensagem de cada conversa, para saber o que é novidade.
    vistas: Option<HashMap<i64, i64>>,
    olhando: bool,
    da_sessao: Option<Task<()>>,
    das_salas: Option<Task<()>>,
    do_grupo: Option<Task<()>>,
    da_presenca: Option<Task<()>>,
    gravando: Option<Task<()>>,
}

/// O app de quem foi movido leva uns segundos para trocar de sala.
struct ACaminho {
    sala: i64,
    nome: String,
    ate: Instant,
}

impl EventEmitter<Aconteceu> for Dados {}

impl Dados {
    /// Parado, sem rede. [`Self::ligar`] começa a perguntar.
    pub fn novo(mut servidor: Servidor, sessao: Sessao, caminho: Option<PathBuf>) -> Self {
        servidor.no_servidor(sessao.servidor.as_ref().map(|s| s.id));
        let ajustes = caminho.as_ref().map(Ajustes::ler).unwrap_or_default();
        Self {
            servidor,
            sessao,
            salas: Vec::new(),
            categorias: Vec::new(),
            conversas: Vec::new(),
            resumo: ResumoDosAmigos::default(),
            grupo: DadosDoServidor::default(),
            amizades: None,
            aberto: Aberto::Nada,
            conversa: None,
            sala_de_antes: None,
            conversas_de_antes: None,
            de_fora: HashMap::new(),
            erro_da_rede: None,
            carregou: false,
            status: ["ausente", "ocupado"]
                .into_iter()
                .find(|s| *s == ajustes.status)
                .unwrap_or("online"),
            ausente: false,
            atividade: None,
            a_caminho: HashMap::new(),
            ajustes,
            caminho,
            vistas: None,
            olhando: true,
            da_sessao: None,
            das_salas: None,
            do_grupo: None,
            da_presenca: None,
            gravando: None,
        }
    }

    pub fn ligar(&mut self, cx: &mut Context<Self>) {
        // Volta no último servidor em que se estava, se ele ainda for meu.
        let atual = self.servidor.grupo();
        let guardado = self.da_conta().and_then(|c| c.servidor);
        let meu = |g: &i64| self.sessao.servidores.iter().any(|s| s.id == *g);
        match guardado.filter(|g| Some(*g) != atual && meu(g)) {
            Some(outro) => self.trocar_servidor(outro, cx),
            None => {
                self.atualizar_salas(cx);
                self.atualizar_grupo(cx);
            }
        }
        self.atualizar_amizades(cx);
        self.avisar_presenca(cx);
    }

    // ---- quem sou e quem é cada um ----

    pub fn minha_conta(&self) -> i64 {
        self.sessao.eu.id
    }

    pub fn minha_identidade(&self) -> String {
        identidade(self.minha_conta())
    }

    /// Eu neste servidor, com o cargo e o nome que valem agora.
    pub fn eu(&self) -> &Membro {
        self.membro(self.minha_conta()).unwrap_or(&self.sessao.eu)
    }

    pub fn membro(&self, conta: i64) -> Option<&Membro> {
        self.grupo.membros.iter().find(|m| m.id == conta)
    }

    pub fn posso(&self, p: Permissao) -> bool {
        permissoes::pode(self.eu().cargo.as_ref(), p)
    }

    pub fn posso_sobre(&self, p: Permissao, alvo: i64, cargo: Option<&Cargo>) -> bool {
        permissoes::pode_sobre(self.eu(), p, alvo, cargo)
    }

    /// O servidor em que estou, com a foto e o nome mais novos que se conhece.
    pub fn atual(&self) -> Option<&Grupo> {
        let id = self.servidor.grupo()?;
        if self.grupo.servidor.id == id {
            return Some(&self.grupo.servidor);
        }
        self.sessao.servidores.iter().find(|s| s.id == id)
    }

    /// Tudo o que se sabe de alguém, por onde quer que tenha aparecido.
    pub fn pessoa(&self, identidade: &str) -> Option<Pessoa> {
        let conta = conta_da_identidade(identidade);
        if let Some(membro) = conta.and_then(|c| self.membro(c)) {
            return Some(membro.into());
        }
        if conta == Some(self.minha_conta()) {
            return Some((&self.sessao.eu).into());
        }
        let na_sala = self
            .salas
            .iter()
            .flat_map(|s| &s.participants)
            .find(|p| p.identity == identidade);
        match na_sala {
            Some(p) => Some(p.into()),
            None => self
                .conhecido(conta?)
                .map(de_conta)
                .or_else(|| self.de_fora.get(&conta?).cloned()),
        }
    }

    /// Amigo, pedido ou conversa: gente que pode não ser deste servidor.
    fn conhecido(&self, conta: i64) -> Option<&Conta> {
        let a = self.amizades.iter();
        a.flat_map(|a| a.amigos.iter().chain(&a.recebidos).chain(&a.enviados))
            .chain(self.conversas.iter().map(|c| &c.com))
            .chain(self.conversa.iter().map(|c| &c.com))
            .find(|c| c.id == conta)
    }

    pub fn amizade_com(&self, conta: i64) -> Option<Amizade> {
        let ids = |quais: fn(&Amizades) -> &Vec<Conta>| {
            let contas = self.amizades.iter().flat_map(quais);
            contas.map(|c| c.id).collect::<Vec<_>>()
        };
        let mut amigos = ids(|a| &a.amigos);
        amigos.extend(&self.resumo.ids);
        Amizade::com(
            conta,
            self.minha_conta(),
            &amigos,
            &ids(|a| &a.enviados),
            &ids(|a| &a.recebidos),
        )
    }

    pub fn status_de_verdade(&self) -> &'static str {
        if self.ausente && self.status == "online" {
            "ausente"
        } else {
            self.status
        }
    }

    // ---- o que está aberto ----

    pub fn sala(&self, id: i64) -> Option<&Sala> {
        self.salas.iter().find(|s| s.id == id)
    }

    /// Está em alguma sala de voz deste servidor.
    pub fn na_voz(&self, identidade: &str) -> bool {
        let mut todos = self.salas.iter().flat_map(|s| &s.participants);
        todos.any(|p| p.identity == identidade)
    }

    /// Movi alguém: já aparece na sala nova, e se pergunta mais vezes até ele chegar de verdade.
    pub fn mandei_para(&mut self, quem: String, nome: String, sala: i64, cx: &mut Context<Self>) {
        let ate = Instant::now() + Duration::from_secs(15);
        self.a_caminho.insert(quem, ACaminho { sala, nome, ate });
        cx.notify();
        cx.spawn(async move |this, cx| {
            for espera in [0, 1500, 1500, 2000, 3000] {
                let espera = Duration::from_millis(espera);
                cx.background_executor().timer(espera).await;
                let _ = this.update(cx, |this, cx| this.atualizar_salas(cx));
            }
        })
        .detach();
    }

    /// Para que sala alguém está indo, se fui eu que o movi agora.
    pub fn indo_para(&self, identidade: &str) -> Option<i64> {
        self.a_caminho.get(identidade).map(|vai| vai.sala)
    }

    /// Quem está a caminho desta sala: a identidade e o nome.
    pub fn chegando(&self, sala: i64) -> impl Iterator<Item = (&str, &str)> {
        let todos = self
            .a_caminho
            .iter()
            .filter(move |(_, vai)| vai.sala == sala);
        todos.map(|(quem, vai)| (quem.as_str(), vai.nome.as_str()))
    }

    pub fn sala_aberta(&self) -> Option<&Sala> {
        match self.aberto {
            Aberto::Sala(id) => self.sala(id),
            _ => None,
        }
    }

    /// Onde se está lendo e escrevendo.
    pub fn lugar(&self) -> Option<Onde> {
        match self.aberto {
            Aberto::Sala(id) => self.de_texto(id).then_some(Onde::Sala(id)),
            Aberto::Conversa(id) => Some(Onde::Conversa(id)),
            _ => None,
        }
    }

    fn de_texto(&self, id: i64) -> bool {
        self.sala(id).is_some_and(|s| !s.de_voz())
    }

    pub fn em_conversas(&self) -> bool {
        matches!(self.aberto, Aberto::Amigos | Aberto::Conversa(_))
    }

    pub fn abrir(&mut self, aberto: Aberto, cx: &mut Context<Self>) {
        if self.aberto == aberto {
            return;
        }
        let nas_conversas = matches!(aberto, Aberto::Amigos | Aberto::Conversa(_));
        if let Aberto::Sala(id) = self.aberto {
            self.sala_de_antes = nas_conversas.then_some(id);
        }
        if nas_conversas {
            self.conversas_de_antes = Some(aberto);
        }
        self.aberto = aberto;
        self.conversa = match aberto {
            Aberto::Conversa(id) => {
                self.conversas
                    .iter()
                    .find(|c| c.id == id)
                    .map(|c| ConversaAberta {
                        id,
                        com: c.com.clone(),
                        pode_escrever: true,
                    })
            }
            _ => None,
        };
        if let (Aberto::Sala(id), Some(grupo)) = (aberto, self.servidor.grupo())
            && self.de_texto(id)
        {
            self.da_conta_mut(cx).ultima_sala.insert(grupo, id);
        }
        if aberto == Aberto::Amigos {
            self.atualizar_amizades(cx);
        }
        cx.emit(Aconteceu::Abriu);
        cx.notify();
    }

    pub fn abrir_conversa_com(&mut self, conta: i64, cx: &mut Context<Self>) {
        self.pedir(
            move |s| s.abrir_conversa(conta),
            |this, conversa, cx| {
                let id = conversa.id;
                this.abrir(Aberto::Conversa(id), cx);
                this.conversa = Some(conversa);
                cx.notify();
            },
            cx,
        );
    }

    /// O quadrado das conversas: a que tem novidade, ou onde eu estava nelas.
    pub fn abrir_conversas(&mut self, cx: &mut Context<Self>) {
        if self.em_conversas() {
            return;
        }
        let nova = self.conversas.iter().find(|c| c.nao_lidas > 0);
        let nova = nova.map(|c| Aberto::Conversa(c.id));
        let ainda_ha = |aberto: &Aberto| match aberto {
            Aberto::Conversa(id) => self.conversas.iter().any(|c| c.id == *id),
            _ => true,
        };
        let antes = self.conversas_de_antes.filter(ainda_ha);
        self.abrir(nova.or(antes).unwrap_or(Aberto::Amigos), cx);
    }

    /// A ordem nova aparece já, e o servidor fica sabendo.
    pub fn ordenar_salas(&mut self, ordem: Vec<Posicao>, cx: &mut Context<Self>) {
        let lugar = |id: i64| ordem.iter().position(|p| p.0 == id).unwrap_or(usize::MAX);
        for sala in &mut self.salas {
            if let Some(&(_, categoria)) = ordem.iter().find(|p| p.0 == sala.id) {
                sala.categoria_id = categoria;
            }
        }
        self.salas.sort_by_key(|s| lugar(s.id));
        self.pedir(
            move |s| s.ordenar_salas(&ordem),
            |this, (), cx| this.atualizar_salas(cx),
            cx,
        );
        cx.notify();
    }

    /// Volta das conversas para a sala em que se estava, ou abre a última de texto que se leu.
    pub fn abrir_salas(&mut self, cx: &mut Context<Self>) {
        let antes = self.sala_de_antes.take();
        let guardada = self
            .servidor
            .grupo()
            .and_then(|g| self.da_conta()?.ultima_sala.get(&g).copied());
        let id = antes
            .filter(|id| self.sala(*id).is_some())
            .or_else(|| guardada.filter(|id| self.de_texto(*id)))
            .or_else(|| self.salas.iter().find(|s| !s.de_voz()).map(|s| s.id));
        self.abrir(id.map_or(Aberto::Nada, Aberto::Sala), cx);
    }

    pub fn trocar_servidor(&mut self, id: i64, cx: &mut Context<Self>) {
        if self.servidor.grupo() == Some(id) && self.carregou {
            if !matches!(self.aberto, Aberto::Sala(_)) {
                self.abrir_salas(cx);
            }
            return;
        }
        self.servidor.no_servidor(Some(id));
        self.esvaziar();
        self.da_conta_mut(cx).servidor = Some(id);
        // As salas não esperam a sessão, e insistem sozinhas quando a rede falha.
        self.atualizar_salas(cx);
        self.atualizar_grupo(cx);
        self.recarregar_sessao(cx);
        cx.emit(Aconteceu::Abriu);
        cx.notify();
    }

    /// Esquece tudo o que era do servidor de antes.
    pub fn esvaziar(&mut self) {
        self.salas.clear();
        self.categorias.clear();
        let antes = std::mem::take(&mut self.grupo);
        let gente = antes.membros.iter().map(|m| (m.id, m.into()));
        self.de_fora.extend(gente);
        // O cargo que eu tinha lá não vale aqui.
        self.sessao.eu.cargo = None;
        self.carregou = false;
        self.das_salas = None;
        self.do_grupo = None;
        self.aberto = Aberto::Nada;
        self.conversa = None;
        self.sala_de_antes = None;
    }

    /// Pergunta de novo quem eu sou e de quais servidores faço parte.
    pub fn recarregar_sessao(&mut self, cx: &mut Context<Self>) {
        let servidor = self.servidor.clone();
        self.da_sessao = Some(cx.spawn(async move |this, cx| {
            loop {
                let pergunta = servidor.clone();
                let resposta = cx.background_spawn(async move { pergunta.eu() }).await;
                let insiste = this.update(cx, |this, cx| match resposta {
                    Ok(sessao) => {
                        this.chegou_a_sessao(sessao, cx);
                        false
                    }
                    // Com as salas paradas, desistir deixaria o app vazio até alguém o reabrir.
                    Err(erro) if erro.passa() && this.das_salas.is_none() => {
                        this.erro_da_rede = Some(erro.texto);
                        cx.notify();
                        true
                    }
                    // As salas já perguntam sozinhas, e são elas que contam que a rede caiu.
                    Err(erro) if erro.passa() => false,
                    Err(erro) => {
                        this.deu_errado(erro, cx);
                        false
                    }
                });
                if !insiste.unwrap_or(false) {
                    break;
                }
                cx.background_executor().timer(DAS_SALAS).await;
            }
        }));
    }

    pub fn chegou_a_sessao(&mut self, sessao: Sessao, cx: &mut Context<Self>) {
        let grupo = sessao.servidor.as_ref().map(|s| s.id);
        let outro = self.servidor.grupo() != grupo || self.das_salas.is_none();
        self.servidor.no_servidor(grupo);
        self.sessao = sessao;
        if outro {
            self.atualizar_salas(cx);
        }
        self.atualizar_grupo(cx);
        cx.notify();
    }

    // ---- leituras e ajustes ----

    fn da_conta(&self) -> Option<&DaConta> {
        self.ajustes.da_conta(self.minha_conta())
    }

    fn da_conta_mut(&mut self, cx: &mut Context<Self>) -> &mut DaConta {
        let conta = self.minha_conta();
        self.ajustar(cx).da_conta_mut(conta)
    }

    pub fn fechada(&self, categoria: i64) -> bool {
        self.da_conta()
            .is_some_and(|c| c.categorias_fechadas.contains(&categoria))
    }

    pub fn fechar_ou_abrir(&mut self, categoria: i64, cx: &mut Context<Self>) {
        let fechadas = &mut self.da_conta_mut(cx).categorias_fechadas;
        if !fechadas.remove(&categoria) {
            fechadas.insert(categoria);
        }
        cx.notify();
    }

    pub fn ajustes(&self) -> &Ajustes {
        &self.ajustes
    }

    /// Para mudar um ajuste. O que mudar vai para o disco daqui a pouco.
    pub fn ajustar(&mut self, cx: &mut Context<Self>) -> &mut Ajustes {
        if let Some(caminho) = self.caminho.clone() {
            self.gravando = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(PARA_GRAVAR).await;
                let Some(ajustes) = ler(&this, cx, |this| this.ajustes.clone()) else {
                    return;
                };
                // Sem disco, o app continua: só não lembra da próxima vez.
                cx.background_spawn(async move { drop(ajustes.gravar(&caminho)) })
                    .await;
            }));
        }
        &mut self.ajustes
    }

    /// O app vai fechar: o que faltava gravar vai agora.
    pub fn gravar_ja(&mut self) {
        if let (Some(_), Some(caminho)) = (self.gravando.take(), &self.caminho) {
            let _ = self.ajustes.gravar(caminho);
        }
    }

    pub fn volume(&self, identidade: &str) -> f32 {
        self.ajustes.volumes.get(identidade).copied().unwrap_or(1.)
    }

    pub fn li(&mut self, lugar: Onde, mensagem: i64, cx: &mut Context<Self>) {
        let novas = match lugar {
            Onde::Sala(id) => {
                let sala = self.salas.iter_mut().find(|s| s.id == id);
                sala.map(|s| &mut s.nao_lidas)
            }
            Onde::Conversa(id) => {
                let conversa = self.conversas.iter_mut().find(|c| c.id == id);
                conversa.map(|c| &mut c.nao_lidas)
            }
        };
        let tinha = novas.is_some_and(|n| std::mem::take(n) > 0);
        let lida = self.da_conta().and_then(|c| match lugar {
            Onde::Sala(id) => c.lidas.get(&id),
            Onde::Conversa(id) => c.lidas_de_conversa.get(&id),
        });
        // Pergunta-se a cada notícia do servidor, e cada ajuste mexido é uma ida ao disco.
        let mudou = lida.is_none_or(|lida| mensagem > *lida);
        if mudou {
            let conta = self.da_conta_mut(cx);
            match lugar {
                Onde::Sala(id) => marcar_lido(&mut conta.lidas, id, mensagem),
                Onde::Conversa(id) => marcar_lido(&mut conta.lidas_de_conversa, id, mensagem),
            };
        }
        if tinha || mudou {
            cx.notify();
        }
    }

    // ---- perguntar ao servidor ----

    /// Pede uma coisa e cuida do que der errado: o recado aparece no canto, e a sessão que caiu
    /// volta para a tela de entrar.
    pub fn pedir<T: Send + 'static>(
        &mut self,
        pedido: impl FnOnce(Servidor) -> Result<T, Erro> + Send + 'static,
        depois: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let servidor = self.servidor.clone();
        cx.spawn(async move |this, cx| {
            let resposta = cx.background_spawn(async move { pedido(servidor) }).await;
            let _ = this.update(cx, |this, cx| match resposta {
                Ok(certo) => depois(this, certo, cx),
                Err(erro) => this.deu_errado(erro, cx),
            });
        })
        .detach();
    }

    pub fn deu_errado(&mut self, erro: Erro, cx: &mut Context<Self>) {
        if erro.sessao_caiu() {
            cx.emit(Aconteceu::SessaoCaiu(erro.texto));
        } else {
            crate::registro::anotar("servidor", &erro.texto);
            cx.emit(Aconteceu::Recado(Tipo::Erro, erro.texto));
        }
    }

    /// Pergunta já, e daí em diante no passo de sempre.
    pub fn atualizar_salas(&mut self, cx: &mut Context<Self>) {
        self.das_salas = Some(cx.spawn(async move |this, cx| {
            let mut falhas = 0;
            while let Some((servidor, lidas, de_conversa)) = ler(&this, cx, |this| {
                let c = this.da_conta().cloned().unwrap_or_default();
                (this.servidor.clone(), c.lidas, c.lidas_de_conversa)
            }) {
                let pedidas = servidor.grupo();
                let resposta = cx
                    .background_spawn(async move {
                        let salas = servidor.salas(&lidas, &de_conversa)?;
                        Ok((salas, servidor.movimento().ok().flatten()))
                    })
                    .await;
                let seguiu = this.update(cx, |this, cx| match resposta {
                    Ok((salas, movimento)) => {
                        falhas = 0;
                        if this.erro_da_rede.take().is_some() {
                            cx.notify();
                        }
                        this.chegaram_salas(salas, pedidas, cx);
                        if let Some(movimento) = movimento {
                            cx.emit(Aconteceu::Movido(movimento));
                        }
                    }
                    Err(erro) => {
                        falhas += 1;
                        this.falhou(erro, falhas, cx);
                    }
                });
                if seguiu.is_err() {
                    break;
                }
                cx.background_executor().timer(DAS_SALAS).await;
            }
        }));
    }

    fn falhou(&mut self, erro: Erro, falhas: u32, cx: &mut Context<Self>) {
        if erro.sessao_caiu() {
            cx.emit(Aconteceu::SessaoCaiu(erro.texto));
        } else if matches!(erro.codigo, Some(403 | 404)) {
            self.fui_tirado(cx);
        } else if falhas > 1 {
            // Uma falha solta é a rede piscando; o que já está na tela serve.
            self.erro_da_rede = Some(erro.texto);
            cx.notify();
        }
    }

    fn fui_tirado(&mut self, cx: &mut Context<Self>) {
        let Some(servidor) = self.atual() else {
            return;
        };
        let recado = format!("Você não faz mais parte de {}.", servidor.nome);
        cx.emit(Aconteceu::Recado(Tipo::Aviso, recado));
        self.servidor.no_servidor(None);
        self.esvaziar();
        self.recarregar_sessao(cx);
        cx.notify();
    }

    pub fn chegaram_salas(&mut self, novas: Salas, pedidas: Option<i64>, cx: &mut Context<Self>) {
        if pedidas.is_some() && novas.servidor_id.is_some() && novas.servidor_id != pedidas {
            return self.fui_tirado(cx);
        }
        let mut mudou = !self.carregou;
        mudou |= trocar(&mut self.salas, novas.rooms);
        let (salas, agora) = (&self.salas, Instant::now());
        self.a_caminho.retain(|quem, vai| {
            let destino = salas.iter().find(|s| s.id == vai.sala);
            let chegou =
                destino.is_some_and(|s| s.participants.iter().any(|p| p.identity == *quem));
            let espera = !chegou && agora < vai.ate;
            mudou |= !espera;
            espera
        });
        mudou |= trocar(&mut self.categorias, novas.categorias);
        mudou |= trocar(&mut self.resumo, novas.amigos);
        let aberta = match self.aberto {
            Aberto::Conversa(id) if self.olhando => Some(id),
            _ => None,
        };
        for conversa in com_novidade(self.vistas.as_ref(), &novas.conversas, aberta) {
            cx.emit(Aconteceu::Chamaram(Box::new(conversa.clone())));
        }
        let vistas = novas.conversas.iter().map(|c| (c.id, c.ultima_id));
        self.vistas = Some(vistas.collect());
        mudou |= trocar(&mut self.conversas, novas.conversas);
        let primeira = !std::mem::replace(&mut self.carregou, true);
        let sumiu = matches!(self.aberto, Aberto::Sala(id) if self.sala(id).is_none());
        if sumiu || (primeira && self.aberto == Aberto::Nada) {
            self.abrir_salas(cx);
        }
        cx.emit(Aconteceu::SoubeDasSalas(novas.agora));
        if mudou {
            cx.notify();
        }
    }

    pub fn atualizar_grupo(&mut self, cx: &mut Context<Self>) {
        self.do_grupo = Some(cx.spawn(async move |this, cx| {
            while let Some(servidor) = ler(&this, cx, |this| this.servidor.clone()) {
                if servidor.grupo().is_none() {
                    break;
                }
                let resposta = cx
                    .background_spawn(async move { servidor.dados_do_servidor() })
                    .await;
                // Quem dá a notícia ruim é o `/rooms`, que pergunta mais vezes.
                let espera = if resposta.is_ok() {
                    DO_SERVIDOR
                } else {
                    DAS_SALAS
                };
                if let Ok(grupo) = resposta
                    && this
                        .update(cx, |this, cx| this.chegou_o_grupo(grupo, cx))
                        .is_err()
                {
                    break;
                }
                cx.background_executor().timer(espera).await;
            }
        }));
    }

    pub fn chegou_o_grupo(&mut self, grupo: DadosDoServidor, cx: &mut Context<Self>) {
        if trocar(&mut self.grupo, grupo) {
            if !self.grupo.servidores.is_empty() {
                self.sessao.servidores = self.grupo.servidores.clone();
            }
            cx.notify();
        }
    }

    /// O servidor mudou de nome: aparece já, sem esperar a próxima pergunta.
    pub fn renomeado(&mut self, servidor: Grupo, cx: &mut Context<Self>) {
        let outro = self.sessao.servidores.iter_mut();
        if let Some(s) = outro.into_iter().find(|s| s.id == servidor.id) {
            s.nome.clone_from(&servidor.nome);
        }
        if self.grupo.servidor.id == servidor.id {
            self.grupo.servidor.nome = servidor.nome;
        }
        cx.notify();
    }

    pub fn atualizar_amizades(&mut self, cx: &mut Context<Self>) {
        self.pedir(
            |s| match s.amigos() {
                // Pergunta-se de novo daqui a pouco, e um recado a cada vez encheria a tela.
                Err(erro) if erro.passa() => Ok(None),
                resposta => resposta.map(Some),
            },
            |this, amizades, cx| {
                if amizades.is_some() && trocar(&mut this.amizades, amizades) {
                    cx.notify();
                }
            },
            cx,
        );
    }

    // ---- presença ----

    pub fn escolher_status(&mut self, status: &'static str, cx: &mut Context<Self>) {
        self.status = status;
        self.ajustar(cx).status = status.into();
        self.avisar_presenca(cx);
        cx.notify();
    }

    /// Cinco minutos longe do teclado: aparece ausente, sem mexer no que a pessoa escolheu.
    pub fn ficou_longe(&mut self, longe: bool, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.ausente, longe) != longe {
            self.avisar_presenca(cx);
            cx.notify();
        }
    }

    /// O jogo aberto mudou: os outros ficam sabendo já.
    pub fn mudar_atividade(&mut self, atividade: Option<Atividade>, cx: &mut Context<Self>) {
        if trocar(&mut self.atividade, atividade) {
            self.avisar_presenca(cx);
        }
    }

    /// A janela está na frente? Só então uma conversa aberta conta como lida.
    pub fn olhar(&mut self, olhando: bool, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.olhando, olhando) != olhando {
            cx.notify();
        }
    }

    pub fn olhando(&self) -> bool {
        self.olhando
    }

    pub fn avisar_presenca(&mut self, cx: &mut Context<Self>) {
        self.da_presenca = Some(cx.spawn(async move |this, cx| {
            let mut primeira = true;
            while let Some((servidor, status, atividade)) = ler(&this, cx, |this| {
                let status = this.status_de_verdade();
                (this.servidor.clone(), status, this.atividade.clone())
            }) {
                // Falhou? Daqui a pouco vai de novo, e quem está na tela não precisa saber.
                cx.background_spawn(async move {
                    drop(servidor.presenca(Some(status), Some(atividade.as_ref())));
                })
                .await;
                // Quem acabou de chegar, ou de trocar o estado, se vê já assim na lista.
                if std::mem::take(&mut primeira) {
                    let _ = this.update(cx, |this, cx| this.atualizar_grupo(cx));
                }
                cx.background_executor().timer(DA_PRESENCA).await;
            }
        }));
    }
}

fn ler<T>(dados: &WeakEntity<Dados>, cx: &AsyncApp, f: impl FnOnce(&Dados) -> T) -> Option<T> {
    dados.read_with(cx, |d, _| f(d)).ok()
}

/// Troca o valor e diz se era diferente: igual, ninguém redesenha.
fn trocar<T: PartialEq>(velho: &mut T, novo: T) -> bool {
    let mudou = *velho != novo;
    if mudou {
        *velho = novo;
    }
    mudou
}

pub fn de_conta(c: &Conta) -> Pessoa {
    Pessoa {
        identidade: identidade(c.id),
        conta: Some(c.id),
        nome: c.nome.clone(),
        foto: c.foto.clone(),
        enquadramento: c.enquadramento,
        turbo: c.turbo,
        status: c.status.clone(),
        atividade: c.atividade.clone(),
        ..Default::default()
    }
}
