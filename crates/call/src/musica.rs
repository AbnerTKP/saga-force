//! A música do bot, quando é este app que toca: vai numa faixa própria, inteira, e cada um ouve no
//! volume que quiser.

use crate::{ator::som_cru, microfone::Noticia};
use livekit::{
    options::{AudioEncoding, TrackPublishOptions},
    prelude::*,
    webrtc::{
        audio_frame::AudioFrame, audio_source::native::NativeAudioSource, prelude::RtcAudioSource,
    },
};
use nucleo::protocolo::FAIXA_DE_MUSICA;
use som::{BLOCO, CANAIS, Fonte, Leitor, Saida, TAXA};
use std::{path::PathBuf, sync::Arc, time::Duration};
use tokio::{sync::mpsc, task::JoinHandle};

/// Quanto fica na fila do WebRTC, que é quem dita o passo.
const FILA_MS: u32 = 100;

/// O que a música deste app está fazendo.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum Tocador {
    #[default]
    Parado,
    Abrindo,
    Tocando(String),
    /// Chegou ao fim, ou o arquivo não tocou.
    Acabou {
        uid: String,
        erro: bool,
    },
}

#[derive(Debug)]
pub(crate) struct Pedido {
    pub arquivo: PathBuf,
    pub uid: String,
    pub de: Duration,
}

pub(crate) struct Musica {
    destino: NativeAudioSource,
    faixa: LocalAudioTrack,
    vez: u32,
    uid: String,
    tocando: Option<(JoinHandle<()>, Arc<Fonte>)>,
    pub estado: Tocador,
}

impl Musica {
    pub(crate) async fn publicar(eu: &LocalParticipant) -> Result<Self, String> {
        let destino = NativeAudioSource::new(som_cru(), TAXA, CANAIS as u32, FILA_MS);
        let faixa = LocalAudioTrack::create_audio_track(
            FAIXA_DE_MUSICA,
            RtcAudioSource::Native(destino.clone()),
        );
        let opcoes = TrackPublishOptions {
            source: TrackSource::Unknown,
            audio_encoding: Some(AudioEncoding {
                max_bitrate: 128_000,
            }),
            // Os dois foram feitos para fala.
            dtx: false,
            red: false,
            ..Default::default()
        };
        eu.publish_track(LocalTrack::Audio(faixa.clone()), opcoes)
            .await
            .map_err(|e| e.to_string())?;
        Ok(Self {
            destino,
            faixa,
            vez: 0,
            uid: String::new(),
            tocando: None,
            estado: Tocador::Parado,
        })
    }

    pub(crate) async fn tirar(mut self, eu: &LocalParticipant) {
        self.parar();
        let _ = eu.unpublish_track(&self.faixa.sid()).await;
    }

    pub(crate) fn tocar(
        &mut self,
        pedido: Pedido,
        saida: &Saida,
        noticias: mpsc::UnboundedSender<Noticia>,
    ) {
        self.parar();
        self.vez += 1;
        self.uid = pedido.uid.clone();
        self.estado = Tocador::Abrindo;
        // Nasce calada: quem sabe o volume é quem acerta a sala, logo depois.
        let aqui = Arc::new(saida.fonte(0.));
        let (destino, vez, fonte) = (self.destino.clone(), self.vez, aqui.clone());
        let tarefa = tokio::spawn(async move {
            let comecou = || {
                let _ = noticias.send(Noticia::MusicaComecou(vez));
            };
            let erro = match tocar(pedido, destino, &fonte, comecou).await {
                Ok(()) => false,
                Err(erro) => {
                    crate::diario::anotar(format!("a música não tocou: {erro}"));
                    true
                }
            };
            let _ = noticias.send(Noticia::MusicaAcabou { vez, erro });
        });
        self.tocando = Some((tarefa, aqui));
    }

    pub(crate) fn volume(&self, volume: f32) {
        if let Some((_, aqui)) = &self.tocando {
            aqui.volume(volume);
        }
    }

    pub(crate) fn comecou(&mut self, vez: u32) {
        if vez == self.vez && self.tocando.is_some() {
            self.estado = Tocador::Tocando(self.uid.clone());
        }
    }

    pub(crate) fn acabou(&mut self, vez: u32, erro: bool) {
        if vez == self.vez && self.tocando.take().is_some() {
            let uid = self.uid.clone();
            self.estado = Tocador::Acabou { uid, erro };
        }
    }

    pub(crate) fn parar(&mut self) {
        self.estado = Tocador::Parado;
        if let Some((tarefa, _)) = self.tocando.take() {
            tarefa.abort();
            self.destino.clear_buffer();
        }
    }
}

impl Drop for Musica {
    fn drop(&mut self) {
        self.parar();
    }
}

async fn tocar(
    pedido: Pedido,
    destino: NativeAudioSource,
    aqui: &Fonte,
    comecou: impl FnOnce(),
) -> Result<(), String> {
    let Pedido { arquivo, de, .. } = pedido;
    // Achar o ponto numa música de duas horas lê o arquivo quase inteiro.
    let abrir = move || {
        let arquivo = std::fs::File::open(arquivo).map_err(|e| e.to_string())?;
        let mut leitor = Leitor::novo(arquivo).map_err(|e| e.to_string())?;
        leitor.avancar(de).map_err(|e| e.to_string())?;
        Ok::<_, String>(leitor)
    };
    let aberto = tokio::task::spawn_blocking(abrir).await;
    let mut leitor = aberto.map_err(|e| e.to_string())??;
    let mut junta: Vec<i16> = Vec::new();
    let mut comecou = Some(comecou);
    while let Some(pedaco) = leitor.proximo().map_err(|e| e.to_string())? {
        let pedaco = pedaco.iter();
        junta.extend(pedaco.map(|a| (a.clamp(-1., 1.) * 32_767.) as i16));
        let inteiros = junta.len() - junta.len() % (BLOCO * CANAIS);
        for bloco in junta.drain(..inteiros).as_slice().as_chunks().0 {
            let bloco: &[i16; BLOCO * CANAIS] = bloco;
            let quadro = AudioFrame {
                data: bloco.into(),
                sample_rate: TAXA,
                num_channels: CANAIS as u32,
                samples_per_channel: BLOCO as u32,
            };
            let foi = destino.capture_frame(&quadro).await;
            foi.map_err(|e| e.to_string())?;
            aqui.chegou(bloco);
            if let Some(comecou) = comecou.take() {
                comecou();
            }
        }
    }
    if comecou.is_some() {
        return Err("o arquivo não tinha som".into());
    }
    // O que ainda está na fila.
    tokio::time::sleep(Duration::from_millis(u64::from(FILA_MS))).await;
    Ok(())
}
