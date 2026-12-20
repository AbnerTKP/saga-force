//! Quem de fato conversa com o LiveKit. Um ator só: os comandos da janela e os eventos da sala
//! passam pela mesma fila, e depois de cada um o estado inteiro é lido de novo. Nada fica
//! guardado em dois lugares para depois discordar.

use crate::{
    Aparelhos, Cameras, Comando, Estado, Fonte, Medida, Pessoa, Quadro, Situacao, Vitrine,
    assistindo::Escolha,
    camera, conexao, diario,
    fala::Fala,
    microfone::{Microfone, Noticia},
    musica::{Musica, Tocador},
    som_do_pc,
    soundboard::Soundboard,
    tela::{self, TipoDeFonte},
};
use futures_util::StreamExt;
use livekit::{
    DisconnectReason,
    options::{AudioEncoding, DegradationPreference, VideoEncoding},
    prelude::*,
    webrtc::{
        audio_source::native::NativeAudioSource,
        audio_stream::native::NativeAudioStream,
        prelude::{
            AudioFrame, AudioSourceOptions, I420Buffer, RtcVideoSource, RtcVideoTrack, VideoBuffer,
            VideoFormatType, VideoResolution,
        },
        video_frame::native::VideoFrameBufferExt,
        video_source::native::NativeVideoSource,
        video_stream::native::NativeVideoStream,
    },
};
use nucleo::{
    audivel::{self, Som},
    conexao::Conexao,
    protocolo::{ASSISTINDO, FAIXA_DE_MUSICA, SURDO, TOCA_MUSICA},
    qualidade::Qualidade,
    som::Volumes,
};
use som::{CANAIS, Saida, TAXA};
use std::{
    collections::{HashMap, HashSet},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::{
    sync::{mpsc, watch},
    task::JoinHandle,
};

type Entrada = Result<(Room, mpsc::UnboundedReceiver<RoomEvent>), String>;

/// O assunto das mensagens que o servidor da Saga manda pela call.
const ASSUNTO: &str = "saga";

/// A tela ou a câmera indo para a call. Guardam-se as faixas, e não o número delas: quando a conexão cai
/// de vez, o SDK as publica de novo, e o número é outro.
struct Transmissao {
    parar: Arc<AtomicBool>,
    faixas: Vec<LocalTrack>,
    diario: Option<Tarefa>,
}

impl Transmissao {
    fn acabou(&self) -> bool {
        self.parar.load(Ordering::Relaxed)
    }
}

impl Drop for Transmissao {
    fn drop(&mut self) {
        self.parar.store(true, Ordering::Relaxed);
    }
}

/// Uma tarefa que acaba junto com quem a tem.
struct Tarefa(JoinHandle<()>);

impl Drop for Tarefa {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// O som de alguém chegando, já na mesa.
struct Ouvindo {
    fonte: Arc<som::Fonte>,
    /// Só a voz diz.
    falando: Arc<AtomicBool>,
    _tarefas: [Tarefa; 2],
}

/// A câmera de alguém chegando, e o tamanho em que pedi que viesse.
struct Vendo {
    vitrine: Arc<Vitrine>,
    pedido: (u32, u32),
    _tarefas: [Tarefa; 2],
}

struct SalaAberta {
    room: Room,
    voz: Option<LocalAudioTrack>,
    /// Como eu deixei a minha voz. Muda sem ter sido eu, foi um moderador.
    aberta: bool,
    _tom: Option<Tarefa>,
    tela: Option<Transmissao>,
    camera: Option<Transmissao>,
    soundboard: Option<Soundboard>,
    musica: Option<Musica>,
    ouvindo: HashMap<TrackSid, Ouvindo>,
    cameras: HashMap<TrackSid, Vendo>,
    assisto: Escolha,
    /// O que os outros já sabem de mim: a quem assisto e se estou sem fone.
    anunciado: Option<(Option<String>, bool)>,
    video: Option<(TrackSid, Vec<Tarefa>)>,
    /// Quem fala, pelo som que chega, e quem o servidor diz que fala.
    falando: HashSet<String>,
    dizem: HashSet<String>,
    conexao: Option<[Tarefa; 2]>,
}

/// Por onde a call conta o que se passa.
pub(crate) struct Contam {
    pub avisa: watch::Sender<Estado>,
    pub mede: watch::Sender<Option<Medida>>,
    pub le: watch::Sender<Conexao>,
}

pub(crate) struct Ator {
    /// `None` nos testes, que mandam um tom no lugar da voz.
    aparelho: Option<Microfone>,
    saida: Saida,
    avisa: watch::Sender<Estado>,
    le: watch::Sender<Conexao>,
    vitrine: Arc<Vitrine>,
    mostram: Cameras,
    noticias: mpsc::UnboundedReceiver<Noticia>,
    /// Vai junto com cada som solto, para ele dizer quando acabou.
    conta: mpsc::UnboundedSender<Noticia>,
    volumes: Volumes,
    sala: Option<SalaAberta>,
    situacao: Situacao,
    microfone: bool,
    sem_microfone: Option<String>,
    /// A minha voz está saindo agora.
    falo: bool,
    surdo: bool,
    aviso: Option<String>,
    caiu: bool,
    tentativas: u32,
    chamados: u32,
    /// Quantas entradas seguidas não deram certo.
    falhas: u32,
    /// Por que o som não sai, da última vez que se olhou.
    sem_som: Option<String>,
}

impl Ator {
    pub(crate) fn novo(
        aparelhos: Aparelhos,
        Contam { avisa, mede, le }: Contam,
        vitrine: Arc<Vitrine>,
        mostram: Cameras,
    ) -> Self {
        let (conta, noticias) = mpsc::unbounded_channel();
        let (aparelho, saida) = match aparelhos {
            Aparelhos::DoComputador(saida) => {
                let microfone = Microfone::novo(saida.clone(), conta.clone(), mede);
                (microfone.ok(), saida)
            }
            Aparelhos::DeMentira => (None, Saida::muda()),
        };
        Self {
            aparelho,
            saida,
            avisa,
            le,
            vitrine,
            mostram,
            noticias,
            conta,
            volumes: Volumes::default(),
            sala: None,
            situacao: Situacao::Fora,
            microfone: true,
            sem_microfone: None,
            falo: false,
            surdo: false,
            aviso: None,
            caiu: false,
            tentativas: 0,
            chamados: 0,
            falhas: 0,
            sem_som: None,
        }
    }

    pub(crate) async fn rodar(self, mut comandos: mpsc::UnboundedReceiver<Comando>) {
        let mut ator = self;
        let mut eventos: Option<mpsc::UnboundedReceiver<RoomEvent>> = None;
        let mut entrando: Option<JoinHandle<Entrada>> = None;
        // A captura acaba sozinha quando a janela transmitida fecha ou a câmera some, e o tamanho de um
        // quadro muda sem evento nenhum: quem percebe é este relógio.
        let mut relogio = tokio::time::interval(Duration::from_millis(500));

        loop {
            tokio::select! {
                comando = comandos.recv() => match comando {
                    None => break,
                    Some(Comando::Entrar { url, token }) => {
                        if let Some(antes) = entrando.take() { antes.abort(); }
                        eventos = None;
                        ator.fechar().await;
                        ator.situacao = Situacao::Entrando;
                        ator.aviso = None;
                        ator.caiu = false;
                        entrando = Some(tokio::spawn(conectar(url, token)));
                    }
                    Some(Comando::Sair) => {
                        if let Some(antes) = entrando.take() { antes.abort(); }
                        eventos = None;
                        ator.fechar().await;
                        ator.caiu = false;
                    }
                    Some(outro) => ator.obedecer(outro).await,
                },
                entrou = async { entrando.as_mut().expect("só com alguém entrando").await }, if entrando.is_some() => {
                    entrando = None;
                    ator.tentativas += 1;
                    match entrou.unwrap_or_else(|_| Err("erro interno".into())) {
                        Ok((room, recebidos)) => {
                            eventos = Some(recebidos);
                            ator.falhas = 0;
                            ator.abrir(room).await;
                        }
                        Err(erro) => {
                            ator.falhas += 1;
                            if diario::vale_anotar(ator.falhas) {
                                diario::anotar(format!("não entrou, vez {}: {erro}", ator.falhas));
                            }
                            ator.situacao = Situacao::Fora;
                            ator.aviso = Some(por_que_nao_entrou(&erro).into());
                        }
                    }
                },
                evento = async { eventos.as_mut().expect("só com a sala aberta").recv().await }, if eventos.is_some() => {
                    let acabou = match evento {
                        Some(evento) => ator.ouvir(evento),
                        None => Some(DisconnectReason::UnknownReason),
                    };
                    if let Some(motivo) = acabou {
                        diario::anotar(format!("a sala acabou: {motivo:?}"));
                        eventos = None;
                        ator.fechar().await;
                        ator.caiu = ninguem_pediu(motivo);
                        ator.aviso = por_que_acabou(motivo).map(Into::into);
                    }
                },
                Some(noticia) = ator.noticias.recv() => ator.saber(noticia).await,
                _ = relogio.tick(), if ator.sala.is_some() => {
                    ator.conferir_saida();
                    ator.conferir_transmissoes().await;
                }
            }
            ator.acertar();
            ator.contar();
            ator.anunciar().await;
        }
        if let Some(antes) = entrando {
            antes.abort();
        }
        ator.fechar().await;
        if let Some(microfone) = &ator.aparelho {
            microfone.encerrar();
        }
    }
}

/// O erro inteiro, em inglês e com endereço de rede no meio, fica no registro.
fn por_que_nao_entrou(erro: &str) -> &'static str {
    if erro.contains("401") {
        "Não consegui entrar na call: o servidor de voz não aceitou a entrada."
    } else {
        "Não consegui entrar na call: o servidor de voz não respondeu. Veja a sua internet."
    }
}

async fn conectar(url: String, token: String) -> Entrada {
    let mut opcoes = RoomOptions::default();
    // Cada faixa é pedida à mão: a live dos outros só vem para quem escolhe assistir.
    opcoes.auto_subscribe = false;
    opcoes.dynacast = true;
    // Cada vez espera até 15 segundos pela rede: com as três de sempre, seria um minuto em "entrando".
    opcoes.join_retries = 1;
    Room::connect(&url, &token, opcoes)
        .await
        .map_err(|e| e.to_string())
}

impl Ator {
    async fn abrir(&mut self, room: Room) {
        self.situacao = Situacao::Dentro;
        let voz = NativeAudioSource::new(som_cru(), TAXA, 1, 0);
        let tom = match &self.aparelho {
            Some(microfone) => {
                microfone.para(Some(voz.clone()));
                None
            }
            None => Some(Tarefa(tokio::spawn(tocar_tom(voz.clone())))),
        };
        let mut sala = SalaAberta {
            room,
            voz: None,
            aberta: self.aberta(),
            _tom: tom,
            tela: None,
            camera: None,
            soundboard: None,
            musica: None,
            ouvindo: HashMap::new(),
            cameras: HashMap::new(),
            assisto: Escolha::default(),
            anunciado: None,
            video: None,
            falando: HashSet::new(),
            dizem: HashSet::new(),
            conexao: None,
        };
        match sala.publicar_voz(voz).await {
            Ok(faixa) => {
                let eu = sala.room.local_participant();
                let diario = anotar_faixa("minha voz".into(), LocalTrack::Audio(faixa.clone()));
                let acompanha = conexao::acompanhar(faixa, eu, self.le.clone());
                sala.conexao = Some([Tarefa(tokio::spawn(acompanha)), diario]);
            }
            Err(erro) => {
                self.aviso = Some(format!("Você está na call, mas sem microfone: {erro}"));
            }
        }
        self.sala = Some(sala);
    }

    /// Se a minha voz deve estar saindo. Sem microfone, os outros veem o risco em vez de achar que
    /// estou calado.
    fn aberta(&self) -> bool {
        self.microfone && !self.surdo && self.sem_microfone.is_none()
    }

    async fn fechar(&mut self) {
        self.situacao = Situacao::Fora;
        if let Some(microfone) = &self.aparelho {
            microfone.para(None);
        }
        self.sem_microfone = None;
        // O resto da sala é largado aqui, antes da despedida: ninguém continua ouvindo nem sendo
        // visto por causa de uma rede que não responde.
        let Some(SalaAberta { room, .. }) = self.sala.take() else {
            return;
        };
        self.vitrine.esvaziar();
        self.mostram.esvaziar();
        self.le.send_replace(Conexao::default());
        // Sem rede, a despedida não chega: não dá para prender quem quer sair por causa dela.
        let _ = tokio::time::timeout(Duration::from_secs(3), room.close()).await;
    }

    /// O que os aparelhos contam por conta própria.
    async fn saber(&mut self, noticia: Noticia) {
        match noticia {
            Noticia::Abriu => self.sem_microfone = None,
            Noticia::NaoAbre(erro) => self.sem_microfone = Some(erro),
            Noticia::Falo(sim) => self.falo = sim,
            // Quem foi se lê ao acertar a sala, que é o que vem a seguir.
            Noticia::AlguemFalou => {}
            Noticia::SomAcabou(vez) => {
                if let Some(soundboard) = self.sala.as_mut().and_then(|s| s.soundboard.as_mut()) {
                    soundboard.acabou(vez);
                }
            }
            Noticia::MusicaComecou(vez) => {
                if let Some(musica) = self.musica() {
                    musica.comecou(vez);
                }
            }
            Noticia::MusicaAcabou { vez, erro } => {
                if let Some(musica) = self.musica() {
                    musica.acabou(vez, erro);
                }
            }
            Noticia::Camera { destino, abriu } => {
                let Some(sala) = &mut self.sala else { return };
                let Some(minha) = &mut sala.camera else {
                    return;
                };
                // A resposta de uma câmera que já desliguei não mexe na de agora.
                if !Arc::ptr_eq(&minha.parar, &destino.parar) {
                    return;
                }
                let publicou = match abriu {
                    Ok(()) => publicar_camera(&sala.room.local_participant(), destino.video).await,
                    Err(erro) => Err(erro),
                };
                match publicou {
                    Ok((faixa, diario)) => {
                        minha.faixas.push(faixa);
                        minha.diario = Some(diario);
                    }
                    Err(erro) => {
                        sala.camera = None;
                        self.aviso = Some(format!("Não consegui abrir a câmera: {erro}"));
                    }
                }
            }
        }
    }

    fn musica(&mut self) -> Option<&mut Musica> {
        self.sala.as_mut()?.musica.as_mut()
    }

    /// A faixa da música na call, que fica enquanto houver música ou alguém a esperando.
    async fn faixa_da_musica(&mut self) -> Option<&mut Musica> {
        let sala = self.sala.as_mut()?;
        if sala.musica.is_none() {
            match Musica::publicar(&sala.room.local_participant()).await {
                Ok(musica) => sala.musica = Some(musica),
                Err(erro) => self.aviso = Some(format!("Música: {erro}")),
            }
        }
        sala.musica.as_mut()
    }

    /// Sem onde tocar, a call fica muda, e quem está nela acha que os outros é que não falam.
    fn conferir_saida(&mut self) {
        let erro = self.saida.erro();
        if erro != self.sem_som {
            match &erro {
                Some(erro) => diario::anotar(format!("o som não sai: {erro}")),
                None => diario::anotar("o som voltou a sair"),
            }
            self.sem_som = erro;
        }
    }

    async fn conferir_transmissoes(&mut self) {
        let Some(sala) = &self.sala else { return };
        let acabou = |t: &Option<Transmissao>| t.as_ref().is_some_and(Transmissao::acabou);
        let (tela, camera) = (acabou(&sala.tela), acabou(&sala.camera));
        if tela {
            self.parar_de_transmitir().await;
            self.aviso = Some("A janela que você transmitia fechou.".into());
        }
        if camera {
            self.desligar_camera().await;
            self.aviso = Some("A câmera parou de responder.".into());
        }
    }

    async fn obedecer(&mut self, comando: Comando) {
        // Mexer numa régua não é responder ao que deu errado.
        if !matches!(
            comando,
            Comando::Volumes(_) | Comando::AjustarMicrofone(_) | Comando::MedirMicrofone(_)
        ) {
            self.aviso = None;
        }
        match comando {
            Comando::Microfone(aberto) => {
                self.microfone = aberto;
                // Abrir o microfone com o fone desligado liga os dois, como na Saga.
                self.surdo &= !aberto;
            }
            Comando::Surdo(surdo) => self.surdo = surdo,
            Comando::Assistir(quem) => {
                if let Some(sala) = &mut self.sala {
                    sala.assisto.escolher(quem);
                }
            }
            Comando::Transmitir {
                fonte,
                qualidade,
                som,
            } => {
                self.parar_de_transmitir().await;
                let Some(sala) = &mut self.sala else { return };
                self.aviso = sala.transmitir(fonte, qualidade, som).await.err();
            }
            Comando::PararDeTransmitir => self.parar_de_transmitir().await,
            Comando::Camera(qual) => {
                self.desligar_camera().await;
                let (Some(sala), Some(qual)) = (&mut self.sala, qual) else {
                    return;
                };
                let parar = Arc::new(AtomicBool::new(false));
                let espelho = self
                    .mostram
                    .de(sala.room.local_participant().identity().as_str());
                sala.camera = Some(Transmissao {
                    parar: parar.clone(),
                    faixas: Vec::new(),
                    diario: None,
                });
                camera::capturar(qual, espelho, parar, self.conta.clone());
            }
            Comando::AjustarMicrofone(ajustes) => {
                if let Some(microfone) = &self.aparelho {
                    microfone.ajustar(ajustes);
                }
            }
            Comando::MedirMicrofone(sim) => {
                if let Some(microfone) = &self.aparelho {
                    microfone.medir(sim);
                }
            }
            Comando::Volumes(volumes) => self.volumes = volumes,
            Comando::TocarSom(som) => {
                let Some(sala) = &mut self.sala else { return };
                if sala.soundboard.is_none() {
                    match Soundboard::publicar(&sala.room.local_participant()).await {
                        Ok(soundboard) => sala.soundboard = Some(soundboard),
                        Err(erro) => {
                            self.aviso = Some(format!("Som: {erro}"));
                            return;
                        }
                    }
                }
                if let Some(soundboard) = &mut sala.soundboard {
                    soundboard.tocar(som, &self.saida, self.conta.clone());
                }
            }
            Comando::PararSom => {
                if let Some(soundboard) = self.sala.as_mut().and_then(|s| s.soundboard.as_mut()) {
                    soundboard.parar();
                }
            }
            Comando::PrepararMusica => {
                self.faixa_da_musica().await;
            }
            Comando::TocarMusica(pedido) => {
                let (saida, conta) = (self.saida.clone(), self.conta.clone());
                if let Some(musica) = self.faixa_da_musica().await {
                    musica.tocar(pedido, &saida, conta);
                }
            }
            Comando::CalarMusica => {
                if let Some(musica) = self.musica() {
                    musica.parar();
                }
            }
            Comando::PararMusica => {
                if let Some(sala) = &mut self.sala
                    && let Some(musica) = sala.musica.take()
                {
                    musica.tirar(&sala.room.local_participant()).await;
                }
            }
            Comando::Entrar { .. } | Comando::Sair => {}
        }
    }

    async fn parar_de_transmitir(&mut self) {
        if let Some(sala) = &mut self.sala
            && let Some(tela) = sala.tela.take()
        {
            tirar_do_ar(&sala.room, tela).await;
        }
    }

    async fn desligar_camera(&mut self) {
        if let Some(sala) = &mut self.sala
            && let Some(camera) = sala.camera.take()
        {
            tirar_do_ar(&sala.room, camera).await;
        }
    }

    /// Conta aos outros o que o LiveKit não conta: a quem eu assisto e se estou sem fone.
    async fn anunciar(&mut self) {
        let Some(sala) = &mut self.sala else { return };
        let assisto = sala.assisto.quem().map(str::to_owned);
        let agora = (assisto.clone(), self.surdo);
        // Sem conexão, o anúncio se perderia depois de prender a call esperando a resposta.
        if sala.anunciado.as_ref() == Some(&agora) || !sala.conectada() {
            return;
        }
        sala.anunciado = Some(agora);
        let atributos = HashMap::from([
            (ASSISTINDO.to_owned(), assisto.unwrap_or_default()),
            (
                SURDO.to_owned(),
                if self.surdo {
                    "1".into()
                } else {
                    String::new()
                },
            ),
            // O servidor só passa a vez da música a quem diz que sabe tocar.
            (TOCA_MUSICA.to_owned(), "1".into()),
        ]);
        // Servidor que recusa o anúncio só perde as marcas; a call segue.
        let _ = sala
            .room
            .local_participant()
            .set_attributes(atributos)
            .await;
    }

    /// Devolve o motivo, quando a sala acabou.
    fn ouvir(&mut self, evento: RoomEvent) -> Option<DisconnectReason> {
        match evento {
            RoomEvent::ActiveSpeakersChanged { speakers } => {
                if let Some(sala) = &mut self.sala {
                    sala.dizem = speakers.iter().map(|p| p.identity().to_string()).collect();
                }
            }
            // Só o gatilho: uma mensagem forjada por alguém da call chega igual à do servidor, e por isso o
            // app pergunta a ele se há mesmo uma ordem.
            RoomEvent::DataReceived { topic, .. } if topic.as_deref() == Some(ASSUNTO) => {
                self.chamados = self.chamados.wrapping_add(1);
            }
            RoomEvent::Reconnecting => self.situacao = Situacao::Voltando,
            RoomEvent::Reconnected => {
                self.situacao = Situacao::Dentro;
                // Depois de uma queda inteira, a sala me recebe como quem acabou de chegar.
                if let Some(sala) = &mut self.sala {
                    sala.anunciado = None;
                }
            }
            // Parei enquanto a conexão voltava, e o SDK acaba de pôr a faixa no ar de novo.
            RoomEvent::LocalTrackRepublished {
                publication: faixa,
                participant: eu,
                ..
            } if self.sala.as_ref().is_some_and(|s| s.larguei(&faixa)) => {
                tokio::spawn(async move { drop(eu.unpublish_track(&faixa.sid()).await) });
            }
            RoomEvent::Disconnected { reason } => return Some(reason),
            _ => {}
        }
        None
    }

    /// Põe a sala de acordo com o que a pessoa escolheu: o que chega, o que toca, o microfone.
    fn acertar(&mut self) {
        let aberta = self.aberta();
        let Some(sala) = &mut self.sala else { return };

        if let Some(voz) = &sala.voz {
            if sala.aberta != aberta {
                sala.aberta = aberta;
                if aberta { voz.unmute() } else { voz.mute() }
            } else if aberta && voz.is_muted() {
                // Abrir de novo aqui desfaria a moderação. Quem abre é a pessoa, no botão dela.
                sala.aberta = false;
                self.microfone = false;
                self.aviso = Some("Um moderador desligou o seu microfone.".into());
            }
        }
        if let Some(microfone) = &self.aparelho {
            microfone.falar(self.microfone && !self.surdo);
        }
        let volume = |som, dono: &str| {
            if self.surdo {
                0.
            } else {
                self.volumes.de(som, dono)
            }
        };
        if let Some(soundboard) = &sala.soundboard {
            soundboard.volume(volume(Som::Soundboard, ""));
        }
        if let Some(musica) = &sala.musica {
            musica.volume(volume(Som::Musica, ""));
        }

        let eu = sala.room.local_participant().identity();
        let todos = sala.room.remote_participants();
        // Enquanto a conexão volta, a sala fica vazia: não dá para saber quem parou de transmitir.
        if sala.conectada() {
            let no_ar = |quem: &str| {
                let mut outros = todos.iter();
                (quem == eu.as_str() && sala.tela.is_some())
                    || outros.any(|(id, p)| id.as_str() == quem && transmitindo(p))
            };
            sala.assisto.conferir(no_ar, Instant::now());
        }
        let assisto = sala.assisto.quem();
        // A minha live não dá a volta pela internet para eu ver como ela está.
        let minha = sala.tela.as_ref().and_then(|t| t.faixas.first());
        let mut no_palco = match minha {
            Some(LocalTrack::Video(tela)) if assisto == Some(eu.as_str()) => {
                Some((tela.sid(), VideoTrack::Local(tela.clone())))
            }
            _ => None,
        };
        let mut falando = HashSet::new();
        let (mut ouvindo, mut vendo) = (HashSet::new(), HashSet::new());
        for (identidade, pessoa) in todos {
            let dono = identidade.as_str();
            for (sid, faixa) in pessoa.track_publications() {
                let som = que_som(&faixa);
                let camera = (faixa.source() == TrackSource::Camera && !faixa.is_muted())
                    .then(|| self.mostram.de(dono));
                let quero = match (&som, &camera) {
                    (Some(som), _) => audivel::recebe_som(*som, dono, assisto),
                    // Câmera fora da tela não gasta nem a banda.
                    (_, Some(vitrine)) => vitrine.a_vista(),
                    _ => {
                        faixa.source() == TrackSource::Screenshare
                            && audivel::recebe_tela(dono, assisto)
                    }
                };
                if faixa.is_desired() != quero {
                    faixa.set_subscribed(quero);
                }
                if !quero {
                    continue;
                }
                match (faixa.track(), som, camera) {
                    (Some(RemoteTrack::Audio(chega)), Some(som), _) => {
                        if chega.is_enabled() == self.surdo {
                            if self.surdo {
                                chega.disable()
                            } else {
                                chega.enable()
                            }
                        }
                        let volume = volume(som, dono);
                        let ouvida = sala.ouvindo.entry(sid.clone()).or_insert_with(|| {
                            let o_que = match som {
                                Som::Microfone => format!("a voz de {dono}"),
                                Som::Tela => format!("o som da live de {dono}"),
                                Som::Musica => "a música".into(),
                                Som::Soundboard => format!("um som de {dono}"),
                            };
                            let conta = (som == Som::Microfone).then(|| self.conta.clone());
                            ouvir_faixa(chega, self.saida.fonte(volume), o_que, conta)
                        });
                        ouvida.fonte.volume(volume);
                        if ouvida.falando.load(Ordering::Relaxed) {
                            falando.insert(dono.to_owned());
                        }
                        ouvindo.insert(sid);
                    }
                    (Some(RemoteTrack::Video(chega)), _, Some(vitrine)) => {
                        let vendo_esta = sala.cameras.entry(sid.clone()).or_insert_with(|| Vendo {
                            vitrine: vitrine.clone(),
                            pedido: (0, 0),
                            _tarefas: ver_faixa(chega, vitrine, format!("a câmera de {dono}")),
                        });
                        // Com camadas, o LiveKit manda a menor que enche este espaço.
                        let espaco = vendo_esta.vitrine.espaco();
                        if vendo_esta.pedido != espaco {
                            vendo_esta.pedido = espaco;
                            faixa.update_video_dimensions(TrackDimension(espaco.0, espaco.1));
                        }
                        vendo.insert(sid);
                    }
                    (Some(RemoteTrack::Video(chega)), ..) => {
                        no_palco = Some((sid, VideoTrack::Remote(chega)));
                    }
                    _ => {}
                }
            }
        }
        // Sem fone, o som nem chega para se medir, e vale o que o servidor diz.
        sala.falando = if self.surdo {
            sala.dizem.clone()
        } else {
            falando
        };
        sala.ouvindo.retain(|sid, _| ouvindo.contains(sid));
        sala.cameras.retain(|sid, vendo_esta| {
            let fica = vendo.contains(sid);
            if !fica {
                vendo_esta.vitrine.esvaziar();
            }
            fica
        });

        let atual = sala.video.as_ref().map(|(sid, _)| sid);
        if atual != no_palco.as_ref().map(|(sid, _)| sid) {
            if sala.video.take().is_some() {
                self.vitrine.esvaziar();
            }
            if let Some((sid, video)) = no_palco {
                let vitrine = self.vitrine.clone();
                let tarefas = match video {
                    VideoTrack::Remote(deles) => {
                        ver_faixa(deles, vitrine, "a live que vejo".into()).into()
                    }
                    VideoTrack::Local(minha) => {
                        vec![Tarefa(tokio::spawn(mostrar(minha.rtc_track(), vitrine)))]
                    }
                };
                sala.video = Some((sid, tarefas));
            }
        }
    }

    /// Lê a sala e conta à janela, se algo mudou.
    fn contar(&self) {
        let mut pessoas = Vec::new();
        if let Some(sala) = &self.sala {
            let eu = sala.room.local_participant();
            let identidade = eu.identity().to_string();
            let assisto = sala.assisto.quem().map(str::to_owned);
            let mudo = !self.aberta() || sala.voz.is_none();
            let falo = match &self.aparelho {
                Some(_) => self.falo,
                None => sala.dizem.contains(&identidade),
            };
            pessoas = sala
                .room
                .remote_participants()
                .into_iter()
                .map(|(id, p)| {
                    let identidade = id.to_string();
                    let mudo = microfone_mudo(&p);
                    Pessoa {
                        nome: p.name(),
                        eu: false,
                        mudo,
                        surdo: p.attributes().get(SURDO).is_some_and(|v| v == "1"),
                        falando: !mudo && sala.falando.contains(&identidade),
                        transmitindo: transmitindo(&p),
                        camera: com_camera(&p),
                        assistindo: p
                            .attributes()
                            .get(ASSISTINDO)
                            .filter(|quem| !quem.is_empty())
                            .cloned(),
                        identidade,
                    }
                })
                .collect();
            pessoas.sort_by_key(|p| (p.nome.to_lowercase(), p.identidade.clone()));
            pessoas.insert(
                0,
                Pessoa {
                    nome: eu.name(),
                    eu: true,
                    mudo,
                    surdo: self.surdo,
                    falando: !mudo && falo,
                    transmitindo: sala.tela.is_some(),
                    camera: sala.camera.is_some(),
                    assistindo: assisto,
                    identidade,
                },
            );
        }
        let estado = Estado {
            situacao: self.situacao.clone(),
            pessoas,
            microfone: self.microfone,
            surdo: self.surdo,
            transmitindo: self.sala.as_ref().is_some_and(|s| s.tela.is_some()),
            camera: self.sala.as_ref().is_some_and(|s| s.camera.is_some()),
            som_tocando: self
                .sala
                .as_ref()
                .and_then(|s| s.soundboard.as_ref())
                .is_some_and(Soundboard::tocando),
            musica: self
                .sala
                .as_ref()
                .and_then(|s| s.musica.as_ref())
                .map_or(Tocador::Parado, |m| m.estado.clone()),
            sem_microfone: self.sem_microfone.clone(),
            assistindo: self
                .sala
                .as_ref()
                .and_then(|s| s.assisto.quem().map(str::to_owned)),
            aviso: self.aviso.clone(),
            caiu: self.caiu,
            tentativas: self.tentativas,
            chamados: self.chamados,
        };
        self.avisa.send_if_modified(|antes| {
            let mudou = *antes != estado;
            for linha in diario::mudancas(antes, &estado) {
                diario::anotar(linha);
            }
            *antes = estado;
            mudou
        });
    }
}

impl SalaAberta {
    fn conectada(&self) -> bool {
        self.room.connection_state() == ConnectionState::Connected
    }

    /// Esta faixa é de algo que já parei de mandar.
    fn larguei(&self, faixa: &LocalTrackPublication) -> bool {
        match faixa.source() {
            TrackSource::Screenshare | TrackSource::ScreenshareAudio => self.tela.is_none(),
            TrackSource::Camera => self.camera.is_none(),
            _ => faixa.name() == FAIXA_DE_MUSICA && self.musica.is_none(),
        }
    }

    async fn publicar_voz(&mut self, voz: NativeAudioSource) -> Result<LocalAudioTrack, String> {
        let faixa = LocalAudioTrack::create_audio_track("microfone", RtcAudioSource::Native(voz));
        if !self.aberta {
            faixa.mute();
        }
        let opcoes = TrackPublishOptions {
            source: TrackSource::Microphone,
            // A 48 ou 64 kb/s, a compressão tira até 3 dB dos agudos da fala; a 80, nada.
            audio_encoding: Some(AudioEncoding {
                max_bitrate: 80_000,
            }),
            ..Default::default()
        };
        let publicada = self
            .room
            .local_participant()
            .publish_track(LocalTrack::Audio(faixa.clone()), opcoes)
            .await;
        publicada.map_err(|e| e.to_string())?;
        self.voz = Some(faixa.clone());
        Ok(faixa)
    }

    /// O erro é o que se mostra a quem transmite. Sem som, a tela vai mesmo assim.
    async fn transmitir(
        &mut self,
        fonte: Fonte,
        qualidade: Qualidade,
        som: bool,
    ) -> Result<(), String> {
        let eu = self.room.local_participant();
        let parar = Arc::new(AtomicBool::new(false));
        let (width, height) = qualidade.tamanho();
        let destino =
            NativeVideoSource::new(VideoResolution { width, height }, !qualidade.quer_fluidez());
        let imagem =
            LocalVideoTrack::create_video_track("tela", RtcVideoSource::Native(destino.clone()));
        let opcoes = TrackPublishOptions {
            source: TrackSource::Screenshare,
            video_encoding: Some(VideoEncoding {
                max_bitrate: qualidade.banda(),
                max_framerate: f64::from(qualidade.quadros()),
            }),
            // Com camadas menores, quem assiste numa janela pequena recebe a imagem borrada.
            simulcast: false,
            degradation_preference: Some(if qualidade.quer_fluidez() {
                DegradationPreference::MaintainFramerate
            } else {
                DegradationPreference::MaintainResolution
            }),
            ..Default::default()
        };
        eu.publish_track(LocalTrack::Video(imagem.clone()), opcoes)
            .await
            .map_err(|e| format!("Não consegui transmitir: {e}"))?;
        let o_que = match fonte.tipo {
            TipoDeFonte::Tela => "uma tela",
            TipoDeFonte::Janela => "uma janela",
        };
        let com = if som { "com" } else { "sem" };
        diario::anotar(format!(
            "live de {o_que} em {}, {com} som",
            qualidade.nome()
        ));
        let mut faixas = vec![LocalTrack::Video(imagem.clone())];
        if let Err(erro) = tela::capturar(fonte, qualidade, destino, parar.clone()) {
            let _ = eu.unpublish_track(&imagem.sid()).await;
            return Err(format!("Não consegui capturar a tela: {erro}"));
        }

        let mut sem_som = Ok(());
        if som {
            match self.publicar_som_do_pc(parar.clone()).await {
                Ok(som) => faixas.push(som),
                Err(erro) => {
                    sem_som = Err(format!("Transmitindo, mas sem o som do computador: {erro}"))
                }
            }
        }
        let diario = anotar_faixa("a minha live".into(), LocalTrack::Video(imagem));
        self.tela = Some(Transmissao {
            parar,
            faixas,
            diario: Some(diario),
        });
        sem_som
    }

    async fn publicar_som_do_pc(&self, parar: Arc<AtomicBool>) -> Result<LocalTrack, String> {
        let destino = NativeAudioSource::new(som_cru(), som_do_pc::TAXA, som_do_pc::CANAIS, 0);
        som_do_pc::capturar(destino.clone(), parar, tokio::runtime::Handle::current())?;
        let faixa =
            LocalAudioTrack::create_audio_track("som-da-tela", RtcAudioSource::Native(destino));
        let faixa = LocalTrack::Audio(faixa);
        let opcoes = TrackPublishOptions {
            source: TrackSource::ScreenshareAudio,
            audio_encoding: Some(AudioEncoding {
                max_bitrate: 128_000,
            }),
            dtx: false,
            red: false,
            ..Default::default()
        };
        let publicada = self
            .room
            .local_participant()
            .publish_track(faixa.clone(), opcoes)
            .await;
        publicada.map_err(|e| e.to_string())?;
        Ok(faixa)
    }
}

/// Sem os tratamentos do WebRTC: a voz já chega tratada, e num filme o ganho automático estouraria.
pub(crate) fn som_cru() -> AudioSourceOptions {
    AudioSourceOptions {
        echo_cancellation: false,
        noise_suppression: false,
        auto_gain_control: false,
    }
}

fn que_som(faixa: &RemoteTrackPublication) -> Option<Som> {
    Some(match faixa.source() {
        TrackSource::Microphone => Som::Microfone,
        TrackSource::ScreenshareAudio => Som::Tela,
        TrackSource::Unknown if faixa.kind() == TrackKind::Audio => {
            if faixa.name() == FAIXA_DE_MUSICA {
                Som::Musica
            } else {
                Som::Soundboard
            }
        }
        _ => return None,
    })
}

fn mandando(pessoa: &RemoteParticipant, o_que: TrackSource) -> bool {
    pessoa
        .track_publications()
        .values()
        .any(|f| f.source() == o_que && !f.is_muted())
}

fn transmitindo(pessoa: &RemoteParticipant) -> bool {
    mandando(pessoa, TrackSource::Screenshare)
}

fn com_camera(pessoa: &RemoteParticipant) -> bool {
    mandando(pessoa, TrackSource::Camera)
}

fn microfone_mudo(pessoa: &RemoteParticipant) -> bool {
    !mandando(pessoa, TrackSource::Microphone)
}

async fn tirar_do_ar(room: &Room, o_que: Transmissao) {
    o_que.parar.store(true, Ordering::Relaxed);
    for faixa in &o_que.faixas {
        let _ = room.local_participant().unpublish_track(&faixa.sid()).await;
    }
}

async fn publicar_camera(
    eu: &LocalParticipant,
    video: NativeVideoSource,
) -> Result<(LocalTrack, Tarefa), String> {
    let faixa = LocalVideoTrack::create_video_track("camera", RtcVideoSource::Native(video));
    let opcoes = TrackPublishOptions {
        source: TrackSource::Camera,
        video_encoding: Some(VideoEncoding {
            max_bitrate: 1_700_000,
            max_framerate: f64::from(camera::QUADROS),
        }),
        // Ao contrário da tela: um rosto num quadrinho não precisa vir em 720p.
        simulcast: true,
        ..Default::default()
    };
    let faixa = LocalTrack::Video(faixa);
    eu.publish_track(faixa.clone(), opcoes)
        .await
        .map_err(|e| e.to_string())?;
    let diario = anotar_faixa("a minha câmera".into(), faixa.clone());
    Ok((faixa, diario))
}

/// Põe no diário como vai uma faixa, enquanto se tiver a tarefa.
fn anotar_faixa(o_que: String, faixa: impl Into<Track>) -> Tarefa {
    let faixa = faixa.into();
    Tarefa(tokio::spawn(diario::acompanhar(o_que, move || {
        let faixa = faixa.clone();
        async move { faixa.get_stats().await }
    })))
}

fn ver_faixa(faixa: RemoteVideoTrack, vitrine: Arc<Vitrine>, o_que: String) -> [Tarefa; 2] {
    let diario = anotar_faixa(o_que, RemoteTrack::Video(faixa.clone()));
    let mostra = tokio::spawn(mostrar(faixa.rtc_track(), vitrine));
    [Tarefa(mostra), diario]
}

/// `conta` é quem quer saber quando esta voz começa e quando ela para.
fn ouvir_faixa(
    faixa: RemoteAudioTrack,
    fonte: som::Fonte,
    o_que: String,
    conta: Option<mpsc::UnboundedSender<Noticia>>,
) -> Ouvindo {
    let diario = anotar_faixa(o_que, RemoteTrack::Audio(faixa.clone()));
    let (fonte, falando) = (Arc::new(fonte), Arc::<AtomicBool>::default());
    let (entrega, diz) = (fonte.clone(), falando.clone());
    let tarefa = tokio::spawn(async move {
        let rtc = faixa.rtc_track();
        let mut chegando = NativeAudioStream::new(rtc, TAXA as i32, CANAIS as i32);
        let mut fala = Fala::default();
        while let Some(quadro) = chegando.next().await {
            entrega.chegou(&quadro.data);
            let Some(conta) = &conta else { continue };
            let som = quadro.data.iter().map(|a| f32::from(*a) / 32_768.);
            if let Some(agora) = fala.ouvir(som::nivel(&som.collect::<Vec<_>>())) {
                diz.store(agora, Ordering::Relaxed);
                let _ = conta.send(Noticia::AlguemFalou);
            }
        }
    });
    Ouvindo {
        fonte,
        falando,
        _tarefas: [Tarefa(tarefa), diario],
    }
}

async fn mostrar(video: RtcVideoTrack, vitrine: Arc<Vitrine>) {
    let mut quadros = NativeVideoStream::new(video);
    while let Some(quadro) = quadros.next().await {
        vitrine.por(converter_para(quadro.buffer.to_i420(), &vitrine));
    }
}

/// O quadro no formato da placa de vídeo e do tamanho em que vai aparecer.
pub(crate) fn converter_para(mut imagem: I420Buffer, vitrine: &Vitrine) -> Quadro {
    let original = (imagem.width(), imagem.height());
    let (largura, altura) = vitrine.medida(original);
    if (largura, altura) != original {
        imagem = imagem.scale(largura as i32, altura as i32);
    }
    let passo = largura * 4;
    let mut bgra = vec![0; (passo * altura) as usize];
    // "ARGB" é o nome do inteiro: na memória os bytes saem B, G, R, A.
    imagem.to_argb(
        VideoFormatType::ARGB,
        &mut bgra,
        passo,
        largura as i32,
        altura as i32,
    );
    Quadro {
        largura,
        altura,
        bgra,
    }
}

/// Um lá baixinho no lugar da voz, para os testes sem microfone.
async fn tocar_tom(destino: NativeAudioSource) {
    const AMOSTRAS: u32 = 480;
    let mut relogio = tokio::time::interval(Duration::from_millis(10));
    let mut n = 0u32;
    loop {
        relogio.tick().await;
        let onda: Vec<i16> = (0..AMOSTRAS)
            .map(|i| {
                let t = (n + i) as f32 / 48_000.;
                ((t * 440. * std::f32::consts::TAU).sin() * 6_000.) as i16
            })
            .collect();
        // 440 Hz fecha um ciclo inteiro a cada segundo: voltar ao zero aqui não estala.
        n = (n + AMOSTRAS) % 48_000;
        let quadro = AudioFrame {
            data: onda.into(),
            sample_rate: 48_000,
            num_channels: 1,
            samples_per_channel: AMOSTRAS,
        };
        let _ = destino.capture_frame(&quadro).await;
    }
}

/// Caiu, ou alguém escolheu? A call só volta sozinha no primeiro caso: voltar depois de um
/// moderador tirar a pessoa desfaria o que ele fez.
fn ninguem_pediu(motivo: DisconnectReason) -> bool {
    matches!(
        motivo,
        DisconnectReason::UnknownReason
            | DisconnectReason::ServerShutdown
            | DisconnectReason::StateMismatch
            | DisconnectReason::Migration
            | DisconnectReason::SignalClose
            | DisconnectReason::ConnectionTimeout
    )
}

/// O que dizer a quem usa. Da queda quem fala é a janela, que sabe se conseguiu voltar.
fn por_que_acabou(motivo: DisconnectReason) -> Option<&'static str> {
    Some(match motivo {
        DisconnectReason::DuplicateIdentity => "Sua conta entrou na call por outro lugar.",
        DisconnectReason::ParticipantRemoved => "Você foi tirado da call.",
        DisconnectReason::RoomDeleted | DisconnectReason::RoomClosed => "A sala foi fechada.",
        DisconnectReason::ClientInitiated => return None,
        _ if ninguem_pediu(motivo) => return None,
        _ => "Não consegui ficar na call. Entre de novo.",
    })
}
