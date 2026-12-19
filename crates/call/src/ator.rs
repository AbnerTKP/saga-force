//! Quem de fato conversa com o LiveKit. Um ator só: os comandos da janela e os eventos da sala
//! passam pela mesma fila, e depois de cada um o estado inteiro é lido de novo. Nada fica
//! guardado em dois lugares para depois discordar.

use crate::{
    Aparelhos, Comando, Estado, Fonte, Pessoa, Quadro, Situacao, Vitrine, som_do_pc, tela,
};
use futures_util::StreamExt;
use livekit::{
    DisconnectReason,
    options::{AudioEncoding, DegradationPreference, VideoEncoding},
    prelude::*,
    webrtc::{
        audio_source::native::NativeAudioSource,
        prelude::{
            AudioFrame, AudioSourceOptions, RtcVideoSource, VideoBuffer, VideoFormatType,
            VideoResolution,
        },
        video_frame::native::VideoFrameBufferExt,
        video_source::native::NativeVideoSource,
        video_stream::native::NativeVideoStream,
    },
};
use nucleo::{
    audivel::{self, Som},
    protocolo::{ASSISTINDO, SURDO, TOCA_MUSICA},
    qualidade::Qualidade,
};
use std::{
    collections::{HashMap, HashSet},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::{
    sync::{mpsc, watch},
    task::JoinHandle,
};

type Entrada = Result<(Room, mpsc::UnboundedReceiver<RoomEvent>), String>;

struct Transmissao {
    parar: Arc<AtomicBool>,
    faixas: Vec<TrackSid>,
}

struct SalaAberta {
    room: Room,
    /// O microfone e a saída do computador. Largar isto solta os aparelhos.
    _aparelhos: Option<PlatformAudio>,
    voz: Option<LocalTrackPublication>,
    tom: Option<JoinHandle<()>>,
    tela: Option<Transmissao>,
    assistindo: Option<String>,
    /// O que os outros já sabem de mim: a quem assisto e se estou sem fone.
    anunciado: Option<(Option<String>, bool)>,
    video: Option<(TrackSid, JoinHandle<()>)>,
    falando: HashSet<String>,
}

struct Ator {
    aparelhos: Aparelhos,
    avisa: watch::Sender<Estado>,
    vitrine: Arc<Vitrine>,
    sala: Option<SalaAberta>,
    situacao: Situacao,
    microfone: bool,
    surdo: bool,
    aviso: Option<String>,
    caiu: bool,
}

pub(crate) async fn rodar(
    aparelhos: Aparelhos,
    mut comandos: mpsc::UnboundedReceiver<Comando>,
    avisa: watch::Sender<Estado>,
    vitrine: Arc<Vitrine>,
) {
    let mut ator = Ator {
        aparelhos,
        avisa,
        vitrine,
        sala: None,
        situacao: Situacao::Fora,
        microfone: true,
        surdo: false,
        aviso: None,
        caiu: false,
    };
    let mut eventos: Option<mpsc::UnboundedReceiver<RoomEvent>> = None;
    let mut entrando: Option<JoinHandle<Entrada>> = None;
    // A captura acaba sozinha quando a janela transmitida fecha, e quem percebe é este relógio.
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
                match entrou.unwrap_or_else(|_| Err("erro interno".into())) {
                    Ok((room, recebidos)) => {
                        eventos = Some(recebidos);
                        ator.abrir(room).await;
                    }
                    Err(erro) => {
                        ator.situacao = Situacao::Fora;
                        ator.aviso = Some(format!("Não consegui entrar na call: {erro}"));
                    }
                }
            },
            evento = async { eventos.as_mut().expect("só com a sala aberta").recv().await }, if eventos.is_some() => {
                let acabou = match evento {
                    Some(evento) => ator.ouvir(evento),
                    None => Some(DisconnectReason::UnknownReason),
                };
                if let Some(motivo) = acabou {
                    eventos = None;
                    ator.fechar().await;
                    ator.caiu = ninguem_pediu(motivo);
                    ator.aviso = por_que_acabou(motivo).map(Into::into);
                }
            },
            _ = relogio.tick(), if ator.sala.as_ref().is_some_and(|s| s.tela.is_some()) => {
                let acabou = ator.sala.as_ref()
                    .and_then(|s| s.tela.as_ref())
                    .is_some_and(|t| t.parar.load(Ordering::Relaxed));
                if !acabou { continue; }
                ator.parar_de_transmitir().await;
                ator.aviso = Some("A janela que você transmitia fechou.".into());
            },
        }
        ator.acertar();
        ator.contar();
        ator.anunciar().await;
    }
    if let Some(antes) = entrando {
        antes.abort();
    }
    ator.fechar().await;
}

async fn conectar(url: String, token: String) -> Entrada {
    let mut opcoes = RoomOptions::default();
    // Cada faixa é pedida à mão: a live dos outros só vem para quem escolhe assistir.
    opcoes.auto_subscribe = false;
    opcoes.dynacast = true;
    Room::connect(&url, &token, opcoes)
        .await
        .map_err(|e| e.to_string())
}

impl Ator {
    async fn abrir(&mut self, room: Room) {
        self.situacao = Situacao::Dentro;
        let mut sala = SalaAberta {
            room,
            _aparelhos: None,
            voz: None,
            tom: None,
            tela: None,
            assistindo: None,
            anunciado: None,
            video: None,
            falando: HashSet::new(),
        };
        if let Err(erro) = sala
            .abrir_microfone(self.aparelhos, self.microfone && !self.surdo)
            .await
        {
            self.aviso = Some(format!("Você está na call, mas sem microfone: {erro}"));
        }
        self.sala = Some(sala);
    }

    async fn fechar(&mut self) {
        self.situacao = Situacao::Fora;
        self.vitrine.esvaziar();
        let Some(mut sala) = self.sala.take() else {
            return;
        };
        if let Some(tela) = sala.tela.take() {
            tela.parar.store(true, Ordering::Relaxed);
        }
        if let Some((_, tarefa)) = sala.video.take() {
            tarefa.abort();
        }
        if let Some(tom) = sala.tom.take() {
            tom.abort();
        }
        // Sem rede, a despedida não chega: não dá para prender quem quer sair por causa dela.
        let _ = tokio::time::timeout(Duration::from_secs(3), sala.room.close()).await;
        self.vitrine.esvaziar();
    }

    async fn obedecer(&mut self, comando: Comando) {
        self.aviso = None;
        match comando {
            Comando::Microfone(aberto) => {
                self.microfone = aberto;
                // Abrir o microfone com o fone desligado liga os dois, como na Saga.
                self.surdo &= !aberto;
            }
            Comando::Surdo(surdo) => self.surdo = surdo,
            Comando::Assistir(quem) => {
                if let Some(sala) = &mut self.sala {
                    sala.assistindo = quem;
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
            Comando::Entrar { .. } | Comando::Sair => {}
        }
    }

    async fn parar_de_transmitir(&mut self) {
        let Some(sala) = &mut self.sala else { return };
        let Some(tela) = sala.tela.take() else { return };
        tela.parar.store(true, Ordering::Relaxed);
        for faixa in &tela.faixas {
            let _ = sala.room.local_participant().unpublish_track(faixa).await;
        }
    }

    /// Conta aos outros o que o LiveKit não conta: a quem eu assisto e se estou sem fone.
    async fn anunciar(&mut self) {
        let Some(sala) = &mut self.sala else { return };
        let agora = (sala.assistindo.clone(), self.surdo);
        if sala.anunciado.as_ref() == Some(&agora) {
            return;
        }
        sala.anunciado = Some(agora);
        let atributos = HashMap::from([
            (
                ASSISTINDO.to_owned(),
                sala.assistindo.clone().unwrap_or_default(),
            ),
            (
                SURDO.to_owned(),
                if self.surdo {
                    "1".into()
                } else {
                    String::new()
                },
            ),
            // O bot de música ainda não toca aqui: sem dizer isso, a vez cairia neste app.
            (TOCA_MUSICA.to_owned(), String::new()),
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
                    sala.falando = speakers.iter().map(|p| p.identity().to_string()).collect();
                }
            }
            RoomEvent::Reconnecting => self.situacao = Situacao::Voltando,
            RoomEvent::Reconnected => self.situacao = Situacao::Dentro,
            RoomEvent::Disconnected { reason } => return Some(reason),
            _ => {}
        }
        None
    }

    /// Põe a sala de acordo com o que a pessoa escolheu: o que chega, o que toca, o microfone.
    fn acertar(&mut self) {
        let Some(sala) = &mut self.sala else { return };

        if let Some(voz) = &sala.voz {
            let aberto = self.microfone && !self.surdo;
            if voz.is_muted() == aberto {
                if aberto { voz.unmute() } else { voz.mute() }
            }
        }

        let mut no_palco = None;
        for (identidade, pessoa) in sala.room.remote_participants() {
            let dono = identidade.as_str();
            for (sid, faixa) in pessoa.track_publications() {
                let quero = match faixa.source() {
                    TrackSource::Microphone => {
                        audivel::recebe_som(Som::Microfone, dono, sala.assistindo.as_deref())
                    }
                    TrackSource::ScreenshareAudio => {
                        audivel::recebe_som(Som::Tela, dono, sala.assistindo.as_deref())
                    }
                    TrackSource::Unknown => {
                        faixa.kind() == TrackKind::Audio
                            && audivel::recebe_som(Som::Avulso, dono, sala.assistindo.as_deref())
                    }
                    TrackSource::Screenshare => {
                        audivel::recebe_tela(dono, sala.assistindo.as_deref())
                    }
                    // A câmera entra na fase da live inteira. Até lá, nem banda ela gasta.
                    TrackSource::Camera => false,
                };
                if faixa.is_desired() != quero {
                    faixa.set_subscribed(quero);
                }
                match faixa.track() {
                    Some(RemoteTrack::Audio(som)) if som.is_enabled() == self.surdo => {
                        if self.surdo {
                            som.disable()
                        } else {
                            som.enable()
                        }
                    }
                    Some(RemoteTrack::Video(video)) if quero => no_palco = Some((sid, video)),
                    _ => {}
                }
            }
        }

        // Quem eu assistia parou de transmitir ou saiu: o palco fecha sozinho.
        let continua = sala.assistindo.as_deref().is_some_and(|quem| {
            sala.room
                .remote_participants()
                .iter()
                .any(|(id, p)| id.as_str() == quem && transmitindo(p))
        });
        if sala.assistindo.is_some() && !continua {
            sala.assistindo = None;
            no_palco = None;
        }

        let atual = sala.video.as_ref().map(|(sid, _)| sid);
        if atual != no_palco.as_ref().map(|(sid, _)| sid) {
            if let Some((_, tarefa)) = sala.video.take() {
                tarefa.abort();
                self.vitrine.esvaziar();
            }
            if let Some((sid, video)) = no_palco {
                sala.video = Some((sid, tokio::spawn(mostrar(video, self.vitrine.clone()))));
            }
        }
    }

    /// Lê a sala e conta à janela, se algo mudou.
    fn contar(&self) {
        let mut pessoas = Vec::new();
        if let Some(sala) = &self.sala {
            let eu = sala.room.local_participant();
            let identidade = eu.identity().to_string();
            pessoas = sala
                .room
                .remote_participants()
                .into_iter()
                .map(|(id, p)| {
                    let identidade = id.to_string();
                    Pessoa {
                        nome: p.name(),
                        eu: false,
                        mudo: microfone_mudo(&p),
                        surdo: p.attributes().get(SURDO).is_some_and(|v| v == "1"),
                        falando: sala.falando.contains(&identidade),
                        transmitindo: transmitindo(&p),
                        camera: false,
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
                    mudo: !self.microfone || self.surdo || sala.voz.is_none(),
                    surdo: self.surdo,
                    falando: sala.falando.contains(&identidade),
                    transmitindo: sala.tela.is_some(),
                    camera: false,
                    assistindo: sala.assistindo.clone(),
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
            camera: false,
            assistindo: self.sala.as_ref().and_then(|s| s.assistindo.clone()),
            aviso: self.aviso.clone(),
            caiu: self.caiu,
        };
        self.avisa.send_if_modified(|antes| {
            let mudou = *antes != estado;
            *antes = estado;
            mudou
        });
    }
}

impl SalaAberta {
    async fn abrir_microfone(&mut self, aparelhos: Aparelhos, aberto: bool) -> Result<(), String> {
        let fonte = match aparelhos {
            Aparelhos::DoComputador => {
                let pc = PlatformAudio::new().map_err(|e| e.to_string())?;
                let fonte = pc.rtc_source();
                let tem_microfone = pc.recording_devices().next().is_some();
                // Guardado antes de desistir: sem microfone ainda se ouve os outros.
                self._aparelhos = Some(pc);
                if !tem_microfone {
                    return Err("nenhum microfone encontrado".into());
                }
                fonte
            }
            Aparelhos::DeMentira => {
                let fonte = NativeAudioSource::new(AudioSourceOptions::default(), 48_000, 1, 0);
                self.tom = Some(tokio::spawn(tocar_tom(fonte.clone())));
                RtcAudioSource::Native(fonte)
            }
        };
        let faixa = LocalAudioTrack::create_audio_track("microfone", fonte);
        if !aberto {
            faixa.mute();
        }
        let opcoes = TrackPublishOptions {
            source: TrackSource::Microphone,
            ..Default::default()
        };
        let voz = self
            .room
            .local_participant()
            .publish_track(LocalTrack::Audio(faixa), opcoes)
            .await;
        self.voz = Some(voz.map_err(|e| e.to_string())?);
        Ok(())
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
        let publicada = eu
            .publish_track(LocalTrack::Video(imagem), opcoes)
            .await
            .map_err(|e| format!("Não consegui transmitir: {e}"))?;
        let mut faixas = vec![publicada.sid()];
        if let Err(erro) = tela::capturar(fonte, qualidade, destino, parar.clone()) {
            let _ = eu.unpublish_track(&faixas[0]).await;
            return Err(format!("Não consegui capturar a tela: {erro}"));
        }

        let mut sem_som = Ok(());
        if som {
            match self.publicar_som_do_pc(parar.clone()).await {
                Ok(sid) => faixas.push(sid),
                Err(erro) => {
                    sem_som = Err(format!("Transmitindo, mas sem o som do computador: {erro}"))
                }
            }
        }
        self.tela = Some(Transmissao { parar, faixas });
        sem_som
    }

    async fn publicar_som_do_pc(&self, parar: Arc<AtomicBool>) -> Result<TrackSid, String> {
        // Som de verdade, sem os tratamentos de voz: o ganho automático estouraria um filme.
        let cru = AudioSourceOptions {
            echo_cancellation: false,
            noise_suppression: false,
            auto_gain_control: false,
        };
        let destino = NativeAudioSource::new(cru, som_do_pc::TAXA, som_do_pc::CANAIS, 0);
        som_do_pc::capturar(destino.clone(), parar, tokio::runtime::Handle::current())?;
        let faixa =
            LocalAudioTrack::create_audio_track("som-da-tela", RtcAudioSource::Native(destino));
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
            .publish_track(LocalTrack::Audio(faixa), opcoes)
            .await;
        publicada.map(|p| p.sid()).map_err(|e| e.to_string())
    }
}

fn transmitindo(pessoa: &RemoteParticipant) -> bool {
    pessoa
        .track_publications()
        .values()
        .any(|f| f.source() == TrackSource::Screenshare && !f.is_muted())
}

fn microfone_mudo(pessoa: &RemoteParticipant) -> bool {
    !pessoa
        .track_publications()
        .values()
        .any(|f| f.source() == TrackSource::Microphone && !f.is_muted())
}

async fn mostrar(video: RemoteVideoTrack, vitrine: Arc<Vitrine>) {
    let mut quadros = NativeVideoStream::new(video.rtc_track());
    while let Some(quadro) = quadros.next().await {
        let mut imagem = quadro.buffer.to_i420();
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
        vitrine.por(Quadro {
            largura,
            altura,
            bgra,
        });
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
