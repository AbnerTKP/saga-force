//! O som que se solta na call para todo mundo ouvir. Vai numa faixa própria: tocar não depende de
//! microfone ligado, e mutar alguém não muta os sons dele.

use crate::{ator::som_cru, microfone::Noticia};
use livekit::{
    options::TrackPublishOptions,
    prelude::*,
    webrtc::{
        audio_frame::AudioFrame, audio_source::native::NativeAudioSource, prelude::RtcAudioSource,
    },
};
use som::{BLOCO, CANAIS, Saida, Som, TAXA, Tocando};
use tokio::{sync::mpsc, task::JoinHandle};

/// O nome que a faixa tem na Saga.
const FAIXA: &str = "soundboard";
/// Quanto fica na fila do WebRTC, que é quem dita o passo.
const FILA_MS: u32 = 100;

pub(crate) struct Soundboard {
    destino: NativeAudioSource,
    vez: u32,
    tocando: Option<(JoinHandle<()>, Tocando)>,
}

impl Soundboard {
    pub(crate) async fn publicar(eu: &LocalParticipant) -> Result<Self, String> {
        let destino = NativeAudioSource::new(som_cru(), TAXA, CANAIS as u32, FILA_MS);
        let faixa =
            LocalAudioTrack::create_audio_track(FAIXA, RtcAudioSource::Native(destino.clone()));
        let opcoes = TrackPublishOptions {
            source: TrackSource::Unknown,
            // Com ele, o silêncio é cortado, e com o silêncio vai o comecinho de cada som.
            dtx: false,
            ..Default::default()
        };
        eu.publish_track(LocalTrack::Audio(faixa), opcoes)
            .await
            .map_err(|e| e.to_string())?;
        Ok(Self {
            destino,
            vez: 0,
            tocando: None,
        })
    }

    pub(crate) fn tocando(&self) -> bool {
        self.tocando.is_some()
    }

    /// Para a sala vai inteiro; o volume é de quem ouve, e o meu só mexe no que sai aqui.
    pub(crate) fn tocar(
        &mut self,
        som: Som,
        saida: &Saida,
        noticias: mpsc::UnboundedSender<Noticia>,
    ) {
        self.parar();
        self.vez += 1;
        // Nasce calado: quem sabe o volume é quem acerta a sala, logo depois.
        let aqui = saida.tocar(&som, 0.);
        let (destino, vez) = (self.destino.clone(), self.vez);
        let tarefa = tokio::spawn(async move {
            let (quadros, _) = som.amostras().as_chunks::<{ BLOCO * CANAIS }>();
            for pedaco in quadros {
                let quadro = AudioFrame {
                    data: pedaco
                        .iter()
                        .map(|a| (a.clamp(-1., 1.) * 32_767.) as i16)
                        .collect::<Vec<_>>()
                        .into(),
                    sample_rate: TAXA,
                    num_channels: CANAIS as u32,
                    samples_per_channel: BLOCO as u32,
                };
                if destino.capture_frame(&quadro).await.is_err() {
                    break;
                }
            }
            let _ = noticias.send(Noticia::SomAcabou(vez));
        });
        self.tocando = Some((tarefa, aqui));
    }

    pub(crate) fn volume(&self, volume: f32) {
        if let Some((_, aqui)) = &self.tocando {
            aqui.volume(volume);
        }
    }

    pub(crate) fn acabou(&mut self, vez: u32) {
        if vez == self.vez {
            self.tocando = None;
        }
    }

    pub(crate) fn parar(&mut self) {
        if let Some((tarefa, aqui)) = self.tocando.take() {
            tarefa.abort();
            aqui.parar();
            self.destino.clear_buffer();
        }
    }
}

impl Drop for Soundboard {
    fn drop(&mut self) {
        self.parar();
    }
}
