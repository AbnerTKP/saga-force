//! A captura da tela, numa thread só dela: pelo sistema, no Windows e no Mac, e pelo capturador do
//! WebRTC no Linux.

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
use mac as este;
#[cfg(not(target_os = "macos"))]
mod webrtc;
#[cfg(target_os = "linux")]
use webrtc as este;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as este;

use livekit::webrtc::{native::yuv_helper, prelude::*, video_source::native::NativeVideoSource};
use nucleo::qualidade::{Qualidade, caber};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TipoDeFonte {
    Tela,
    Janela,
}

/// Uma tela ou janela que dá para transmitir.
#[derive(Debug, Clone, PartialEq)]
pub struct Fonte {
    pub tipo: TipoDeFonte,
    pub id: u64,
    pub titulo: String,
}

/// As telas e, depois, as janelas com título. Demora um pouco: chame fora da thread da janela.
pub fn fontes() -> Vec<Fonte> {
    este::fontes()
}

/// Como uma fonte está agora, pequena: BGRA, sem sobra no fim das linhas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Miniatura {
    pub largura: u32,
    pub altura: u32,
    pub pontos: Vec<u8>,
}

const MINIATURA: (u32, u32) = (320, 180);

/// Tira a foto das fontes, uma por vez. Guarda o que custa a abrir: o mesmo serve para todas, e no fim se
/// larga.
#[derive(Default)]
pub struct Fotografo(este::Preparo);

impl Fotografo {
    /// Demora um pouco: chame fora da thread da janela.
    pub fn foto(&mut self, fonte: &Fonte) -> Option<Miniatura> {
        este::miniatura(fonte, &mut self.0)
    }
}

/// Cada ponto da miniatura é a média dos que ele cobre: pulando pontos, o texto viraria poeira.
fn encolher(dados: &[u8], passo: usize, (l, a): (i32, i32)) -> Option<Miniatura> {
    let (l, a) = (u32::try_from(l).ok()?, u32::try_from(a).ok()?);
    if l < 2 || a < 2 || dados.len() < passo * (a as usize - 1) + l as usize * 4 {
        return None;
    }
    let escala = (f64::from(MINIATURA.0) / f64::from(l)).min(f64::from(MINIATURA.1) / f64::from(a));
    let lado = |n: u32| ((f64::from(n) * escala.min(1.)) as u32).max(1);
    let (nl, na) = (lado(l), lado(a));
    let mut pontos = Vec::with_capacity((nl * na * 4) as usize);
    let faixa = |i: u32, novo: u32, todo: u32| {
        let de = i * todo / novo;
        de as usize..((i + 1) * todo / novo).max(de + 1) as usize
    };
    for y in 0..na {
        for x in 0..nl {
            let mut soma = [0u32; 3];
            let mut quantos = 0;
            for linha in faixa(y, na, a) {
                for coluna in faixa(x, nl, l) {
                    let ponto = &dados[linha * passo + coluna * 4..][..3];
                    for (s, &p) in soma.iter_mut().zip(ponto) {
                        *s += u32::from(p);
                    }
                    quantos += 1;
                }
            }
            pontos.extend(soma.map(|s| (s / quantos) as u8));
            pontos.push(255);
        }
    }
    Some(Miniatura {
        largura: nl,
        altura: na,
        pontos,
    })
}

/// Captura até `parar` virar verdade ou a fonte acabar (a janela fechou). Nos dois casos, ao
/// terminar, `parar` é verdade.
pub(crate) fn capturar(
    fonte: Fonte,
    qualidade: Qualidade,
    destino: NativeVideoSource,
    parar: Arc<AtomicBool>,
) -> std::io::Result<thread::JoinHandle<()>> {
    thread::Builder::new().name("tela".into()).spawn(move || {
        este::rodar(&fonte, qualidade, destino, &parar);
        parar.store(true, Ordering::Relaxed);
    })
}

/// O quadro em BGRA, do jeito que o codificador quer e sem passar do `teto`.
fn converter(dados: &[u8], passo: u32, (l, a): (i32, i32), teto: (u32, u32)) -> Option<I420Buffer> {
    let tamanho = (u32::try_from(l).ok()?, u32::try_from(a).ok()?);
    // Janela minimizada vem com tamanho zero ou um.
    if tamanho.0 < 2 || tamanho.1 < 2 {
        return None;
    }
    let mut imagem = I420Buffer::new(tamanho.0, tamanho.1);
    let (py, pu, pv) = imagem.strides();
    let (y, u, v) = imagem.data_mut();
    yuv_helper::argb_to_i420(dados, passo, y, py, u, pu, v, pv, l, a);
    let (nl, na) = caber(tamanho, teto);
    if (nl, na) != tamanho {
        imagem = imagem.scale(nl as i32, na as i32);
    }
    Some(imagem)
}

/// `quando` é a hora do quadro, contada desde que a captura começou.
fn mandar(imagem: &I420Buffer, destino: &NativeVideoSource, quando: Duration) {
    destino.capture_frame(&VideoFrame {
        rotation: VideoRotation::VideoRotation0,
        timestamp_us: i64::try_from(quando.as_micros()).unwrap_or_default(),
        frame_metadata: None,
        buffer: imagem,
    });
}

/// Captura a primeira tela de verdade e conta os quadros. Nenhuma imagem é guardada:
///   cargo test --release -p call -- --ignored --nocapture
#[cfg(test)]
mod testes {
    use super::*;
    use futures_util::StreamExt;
    use livekit::{
        prelude::LocalVideoTrack,
        webrtc::{prelude::RtcVideoSource, video_stream::native::NativeVideoStream},
    };
    use std::time::Instant;

    #[test]
    fn a_miniatura_encolhe_pela_media() {
        // Duas colunas brancas e duas pretas, com sobra no fim de cada linha.
        let (l, a) = (640, 720);
        let passo = l * 4 + 16;
        let mut dados = vec![9; passo * a];
        for (i, ponto) in dados.iter_mut().enumerate() {
            let coluna = i % passo / 4;
            if coluna < l {
                *ponto = if coluna % 4 < 2 { 255 } else { 0 };
            }
        }
        let foto = encolher(&dados, passo, (l as i32, a as i32)).unwrap();
        assert_eq!((foto.largura, foto.altura), (160, 180));
        assert_eq!(foto.pontos.len(), 160 * 180 * 4);
        assert_eq!(foto.pontos[..4], [127, 127, 127, 255]);
        assert_eq!(encolher(&dados, passo, (1, 1)), None);
        assert_eq!(encolher(&dados[..passo], passo, (l as i32, a as i32)), None);
    }

    #[test]
    #[ignore = "captura a tela deste computador"]
    fn cada_fonte_tem_miniatura() {
        let todas = fontes();
        let comeco = Instant::now();
        let mut fotografo = Fotografo::default();
        let fotos = todas.iter().filter_map(|f| fotografo.foto(f));
        let quantas = fotos.count();
        println!("{quantas} de {} em {:?}", todas.len(), comeco.elapsed());
        assert!(quantas > 0);
    }

    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "captura a tela deste computador"]
    async fn a_tela_chega_no_tamanho_e_no_passo_pedidos() {
        let todas = fontes();
        let telas = todas.iter().filter(|f| f.tipo == TipoDeFonte::Tela).count();
        println!("{telas} tela(s) e {} janela(s)", todas.len() - telas);
        let tela = todas.into_iter().next().expect("sem tela para capturar");

        // No Mac, a tela parada não manda quadro: o cursor passeia para haver o que medir.
        #[cfg(target_os = "macos")]
        let _mexe = mac::testes::Passeio::comecar();
        // Enquanto nada chega, o LiveKit manda quadros pretos do tamanho que se disser aqui, a dez por
        // segundo. Num tamanho que tela nenhuma tem, eles não se confundem com os de verdade.
        const ESPERA: VideoResolution = VideoResolution {
            width: 64,
            height: 64,
        };
        for qualidade in Qualidade::TODAS {
            let (width, height) = qualidade.tamanho();
            let fonte = NativeVideoSource::new(ESPERA, true);
            let faixa =
                LocalVideoTrack::create_video_track("tela", RtcVideoSource::Native(fonte.clone()));
            let mut quadros = NativeVideoStream::new(faixa.rtc_track());
            let parar = Arc::new(AtomicBool::new(false));
            let fio = capturar(tela.clone(), qualidade, fonte, parar.clone()).unwrap();

            let mut tamanho = (0, 0);
            let mut contados = 0u32;
            let primeiro =
                async { while quadros.next().await.unwrap().buffer.width() == ESPERA.width {} };
            let veio = tokio::time::timeout(Duration::from_secs(10), primeiro).await;
            veio.expect("não veio quadro nenhum");
            let comeco = Instant::now();
            while comeco.elapsed() < Duration::from_secs(4) {
                let Ok(Some(q)) =
                    tokio::time::timeout(Duration::from_secs(1), quadros.next()).await
                else {
                    break;
                };
                tamanho = (q.buffer.width(), q.buffer.height());
                contados += 1;
            }
            let passo = f64::from(contados) / comeco.elapsed().as_secs_f64();
            parar.store(true, Ordering::Relaxed);
            fio.join().unwrap();
            println!(
                "{}: {}x{} a {passo:.1} quadros",
                qualidade.nome(),
                tamanho.0,
                tamanho.1
            );
            assert!(tamanho.0 <= width && tamanho.1 <= height && tamanho.0 > 0);
            // Com a tela parada, o Windows repete o último quadro a cada 400 ms, mais ou menos. O passo
            // pedido só aparece com algo se mexendo o tempo todo.
            assert!(passo > 1., "devagar demais");
        }
    }
}
