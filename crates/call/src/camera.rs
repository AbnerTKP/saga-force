//! A câmera: escolhe o formato, converte para o que o WebRTC quer e entrega. Mora numa thread só
//! dela, que abre e fecha o aparelho.

use crate::{Quadro, Vitrine, ator::converter_para, microfone::Noticia};
use livekit::webrtc::{
    prelude::{I420Buffer, VideoFrame, VideoResolution, VideoRotation},
    video_source::native::NativeVideoSource,
};
use nokhwa::{
    Buffer, Camera,
    utils::{
        ApiBackend, CameraFormat, CameraIndex, CameraInfo, FrameFormat, RequestedFormat,
        RequestedFormatType,
    },
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::sync::mpsc;

pub(crate) const LARGURA: u32 = 1280;
pub(crate) const ALTURA: u32 = 720;
pub(crate) const QUADROS: u32 = 30;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AparelhoDeCamera {
    pub id: String,
    pub nome: String,
}

/// As câmeras ligadas. Só pergunta quais são; nenhuma é aberta.
pub fn cameras() -> Vec<AparelhoDeCamera> {
    todas()
        .into_iter()
        .map(|c| AparelhoDeCamera {
            id: id_de(&c),
            nome: c.human_name(),
        })
        .collect()
}

fn todas() -> Vec<CameraInfo> {
    nokhwa::query(ApiBackend::Auto).unwrap_or_default()
}

/// O endereço dela no sistema, que não muda quando se liga outra. Sem ele, o nome.
fn id_de(camera: &CameraInfo) -> String {
    let endereco = camera.misc();
    if endereco.is_empty() {
        camera.human_name()
    } else {
        endereco
    }
}

/// O mais perto do que se pede. Fluidez antes de tamanho: câmera a dez quadros parece travada.
fn melhor(formatos: &[CameraFormat]) -> Option<CameraFormat> {
    let conhecidos = [FrameFormat::NV12, FrameFormat::YUYV, FrameFormat::MJPEG];
    formatos
        .iter()
        .filter(|f| conhecidos.contains(&f.format()))
        .min_by_key(|f| {
            let (largura, altura) = (f.resolution().width(), f.resolution().height());
            let falta_fluidez = QUADROS.saturating_sub(f.frame_rate()).saturating_sub(5);
            let sobra = largura > LARGURA || altura > ALTURA;
            let longe = (largura * altura).abs_diff(LARGURA * ALTURA);
            let jeito = conhecidos.iter().position(|c| *c == f.format());
            (
                falta_fluidez,
                sobra,
                longe,
                f.frame_rate().abs_diff(QUADROS),
                jeito,
            )
        })
        .copied()
}

fn abrir(escolhida: Option<&str>) -> Result<Camera, String> {
    #[cfg(target_os = "macos")]
    crate::licenca::pedir(crate::licenca::Aparelho::Camera)?;
    let todas = todas();
    let qual = escolhida
        .and_then(|id| todas.iter().find(|c| id_de(c) == id))
        .or(todas.first())
        .ok_or("nenhuma câmera encontrada")?;
    let qualquer = [FrameFormat::NV12, FrameFormat::YUYV, FrameFormat::MJPEG];
    let indice: CameraIndex = qual.index().clone();
    let abriu = Camera::new(
        indice,
        RequestedFormat::with_formats(RequestedFormatType::None, &qualquer),
    );
    let mut camera = abriu.map_err(|e| e.to_string())?;
    let formatos = camera
        .compatible_camera_formats()
        .map_err(|e| e.to_string())?;
    let formato = melhor(&formatos).ok_or("a câmera fala um formato que não conheço")?;
    camera
        .set_camera_requset(RequestedFormat::with_formats(
            RequestedFormatType::Exact(formato),
            &[formato.format()],
        ))
        .map_err(|e| e.to_string())?;
    camera.open_stream().map_err(|e| e.to_string())?;
    Ok(camera)
}

/// Por onde a imagem vai para a call, e o botão que a desliga.
pub(crate) struct Destino {
    pub(crate) video: NativeVideoSource,
    pub(crate) parar: Arc<AtomicBool>,
}

/// Liga a câmera noutra thread, porque abrir leva um segundo ou dois, e conta quando abriu.
pub(crate) fn capturar(
    escolhida: Option<String>,
    espelho: Arc<Vitrine>,
    parar: Arc<AtomicBool>,
    noticias: mpsc::UnboundedSender<Noticia>,
) {
    let tamanho = VideoResolution {
        width: LARGURA,
        height: ALTURA,
    };
    let video = NativeVideoSource::new(tamanho, false);
    let contar = move |abriu, video: &NativeVideoSource, parar: &Arc<AtomicBool>| {
        let destino = Destino {
            video: video.clone(),
            parar: parar.clone(),
        };
        let _ = noticias.send(Noticia::Camera { destino, abriu });
    };
    let (conta, reserva) = (contar.clone(), (video.clone(), parar.clone()));
    let nasceu = std::thread::Builder::new()
        .name("câmera".into())
        .spawn(move || {
            let mut camera = match abrir(escolhida.as_deref()) {
                Ok(camera) => camera,
                Err(erro) => return contar(Err(erro), &video, &parar),
            };
            contar(Ok(()), &video, &parar);
            let mut erros = 0;
            while !parar.load(Ordering::Relaxed) && erros < 30 {
                let quadro = camera.frame().map_err(|e| e.to_string());
                let Ok(imagem) = quadro.and_then(|q| converter(&q)) else {
                    // Um quadro estragado acontece; trinta seguidos são a câmera que sumiu.
                    erros += 1;
                    std::thread::sleep(Duration::from_millis(20));
                    continue;
                };
                erros = 0;
                let quadro = VideoFrame::new(VideoRotation::VideoRotation0, imagem);
                video.capture_frame(&quadro);
                if espelho.a_vista() {
                    espelho.por(espelhar(converter_para(quadro.buffer, &espelho)));
                }
            }
            parar.store(true, Ordering::Relaxed);
            let _ = camera.stop_stream();
        });
    if let Err(erro) = nasceu {
        conta(Err(erro.to_string()), &reserva.0, &reserva.1);
    }
}

/// A gente se conhece pelo espelho. Só aqui: para os outros vai do lado certo.
fn espelhar(mut quadro: Quadro) -> Quadro {
    for linha in quadro.bgra.chunks_exact_mut(quadro.largura as usize * 4) {
        let (pontos, _) = linha.as_chunks_mut::<4>();
        pontos.reverse();
    }
    quadro
}

fn converter(quadro: &Buffer) -> Result<I420Buffer, String> {
    let (largura, altura) = (quadro.resolution().width(), quadro.resolution().height());
    de_bytes(
        quadro.source_frame_format(),
        largura,
        altura,
        quadro.buffer(),
    )
}

fn de_bytes(
    formato: FrameFormat,
    largura: u32,
    altura: u32,
    bytes: &[u8],
) -> Result<I420Buffer, String> {
    let (l, a) = (largura as usize, altura as usize);
    match formato {
        // Um ponto tem Y só dele; U e V são de dois pontos vizinhos.
        FrameFormat::YUYV if bytes.len() >= l * a * 2 => Ok(montar(largura, altura, |x, y| {
            let i = (y * l + x) * 2;
            let par = (y * l + (x & !1)) * 2;
            [bytes[i], bytes[par + 1], bytes[par + 3]]
        })),
        FrameFormat::NV12 if bytes.len() >= l * a * 3 / 2 => Ok(montar(largura, altura, |x, y| {
            let cor = l * a + y / 2 * l + (x & !1);
            [bytes[y * l + x], bytes[cor], bytes[cor + 1]]
        })),
        FrameFormat::MJPEG => {
            use zune_jpeg::{
                JpegDecoder,
                zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions},
            };
            let opcoes = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::YCbCr);
            let mut jpeg = JpegDecoder::new_with_options(ZCursor::new(bytes), opcoes);
            let pontos = jpeg.decode().map_err(|e| e.to_string())?;
            let (l, a) = jpeg.dimensions().ok_or("imagem sem tamanho")?;
            if pontos.len() < l * a * 3 {
                return Err("imagem pela metade".into());
            }
            Ok(montar(l as u32, a as u32, |x, y| {
                let i = (y * l + x) * 3;
                [pontos[i], pontos[i + 1], pontos[i + 2]]
            }))
        }
        _ => Err("quadro pela metade".into()),
    }
}

/// Monta a imagem do WebRTC, que guarda a cor com metade do tamanho em cada direção.
fn montar(largura: u32, altura: u32, ponto: impl Fn(usize, usize) -> [u8; 3]) -> I420Buffer {
    let mut imagem = I420Buffer::new(largura, altura);
    let (passo_y, passo_u, passo_v) = imagem.strides();
    let (l, a) = (largura as usize, altura as usize);
    let (luz, azul, vermelho) = imagem.data_mut();
    for y in 0..a {
        for x in 0..l {
            let [claro, u, v] = ponto(x, y);
            luz[y * passo_y as usize + x] = claro;
            if x % 2 == 0 && y % 2 == 0 {
                azul[y / 2 * passo_u as usize + x / 2] = u;
                vermelho[y / 2 * passo_v as usize + x / 2] = v;
            }
        }
    }
    imagem
}

#[cfg(test)]
mod testes {
    use super::*;
    use nokhwa::utils::Resolution;

    fn formato(l: u32, a: u32, jeito: FrameFormat, quadros: u32) -> CameraFormat {
        CameraFormat::new(Resolution::new(l, a), jeito, quadros)
    }

    #[test]
    fn uma_webcam_comum_abre_em_720p_fluido() {
        use FrameFormat::{MJPEG, NV12, YUYV};
        // Sem compressão, o cabo USB 2 só dá 720p a dez quadros.
        let webcam = [
            formato(640, 480, YUYV, 30),
            formato(1280, 720, YUYV, 10),
            formato(1920, 1080, MJPEG, 30),
            formato(1280, 720, MJPEG, 30),
        ];
        assert_eq!(melhor(&webcam), Some(webcam[3]));
        let boa = [formato(1280, 720, MJPEG, 30), formato(1280, 720, NV12, 30)];
        assert_eq!(melhor(&boa), Some(boa[1]));
        assert_eq!(melhor(&[formato(640, 480, FrameFormat::GRAY, 30)]), None);
    }

    #[test]
    fn a_minha_camera_aparece_como_num_espelho() {
        let quadro = Quadro {
            largura: 2,
            altura: 1,
            bgra: vec![1, 2, 3, 4, 5, 6, 7, 8],
        };
        assert_eq!(espelhar(quadro).bgra, [5, 6, 7, 8, 1, 2, 3, 4]);
    }

    #[test]
    fn as_cores_chegam_no_lugar() {
        // Dois por dois: em cima claro, embaixo escuro, tudo da mesma cor.
        let yuyv = [200, 90, 201, 160, 20, 90, 21, 160];
        let nv12 = [200, 201, 20, 21, 90, 160];
        for (jeito, bytes) in [
            (FrameFormat::YUYV, &yuyv[..]),
            (FrameFormat::NV12, &nv12[..]),
        ] {
            let imagem = de_bytes(jeito, 2, 2, bytes).unwrap();
            let passo = imagem.strides().0 as usize;
            let (luz, azul, vermelho) = imagem.data();
            assert_eq!(
                [luz[0], luz[1], luz[passo], luz[passo + 1]],
                [200, 201, 20, 21]
            );
            assert_eq!((azul[0], vermelho[0]), (90, 160));
        }
        assert!(de_bytes(FrameFormat::YUYV, 4, 4, &yuyv).is_err());
    }
}
