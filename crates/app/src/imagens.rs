//! As fotos, as capas e os GIFs que vêm do servidor: baixados uma vez, guardados no disco e
//! desenhados já do tamanho em que aparecem.

use crate::viva::mexe;
use gpui::{App, Asset, Global, ImageCacheError, ImageSource, RenderImage, SharedString, Window};
use image::{AnimationDecoder, DynamicImage, Frame, ImageDecoder, RgbaImage, imageops};
use nucleo::protocolo::Enquadramento;
use std::{
    hash::{Hash, Hasher},
    io::Cursor,
    path::PathBuf,
    sync::{Arc, OnceLock},
    time::{Duration, SystemTime},
};

/// Quanto as imagens guardadas podem ocupar no disco.
const TETO: u64 = 300 * 1024 * 1024;
/// Um GIF de mil quadros encheria a memória: daqui para a frente ele recomeça.
const QUADROS: usize = 240;

/// Com quem se baixa e onde se guarda. Um só para o app inteiro.
pub struct Acervo {
    servidor: servidor::Servidor,
    pasta: Option<PathBuf>,
}

impl Global for Acervo {}

impl Acervo {
    pub fn abrir(servidor: servidor::Servidor, pasta: Option<PathBuf>, cx: &mut App) {
        if let Some(pasta) = pasta.clone() {
            cx.background_executor()
                .spawn(async move { limpar(&pasta) })
                .detach();
        }
        cx.set_global(Self { servidor, pasta });
    }

    /// O endereço de um arquivo do servidor.
    pub fn url(nome: &str, cx: &App) -> SharedString {
        cx.try_global::<Self>()
            .map(|a| a.servidor.url_do_arquivo(nome))
            .unwrap_or_default()
            .into()
    }

    /// Só se guarda o que é do servidor, cujo nome nunca muda de conteúdo.
    fn guardado(&self, url: &str) -> Option<PathBuf> {
        let nome = url
            .strip_prefix(self.servidor.base())?
            .strip_prefix("/arquivos/")?;
        let seguro = !nome.is_empty()
            && !nome.starts_with('.')
            && nome
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b));
        seguro.then(|| self.pasta.as_ref().map(|p| p.join(nome)))?
    }
}

/// Apaga as mais antigas até caber no teto.
fn limpar(pasta: &PathBuf) {
    let _ = std::fs::create_dir_all(pasta);
    let Ok(dentro) = std::fs::read_dir(pasta) else {
        return;
    };
    let mut arquivos: Vec<(SystemTime, u64, PathBuf)> = dentro
        .flatten()
        .filter_map(|a| {
            let sobre = a.metadata().ok().filter(|m| m.is_file())?;
            Some((sobre.modified().ok()?, sobre.len(), a.path()))
        })
        .collect();
    arquivos.sort();
    let mut total: u64 = arquivos.iter().map(|(_, peso, _)| peso).sum();
    for (_, peso, caminho) in arquivos {
        if total <= TETO {
            break;
        }
        if std::fs::remove_file(caminho).is_ok() {
            total -= peso;
        }
    }
}

/// O que se quer ver. Dois pedidos iguais são a mesma imagem.
#[derive(Debug, Clone)]
pub struct Pedido {
    pub url: SharedString,
    pub como: Como,
    /// Só quem está debaixo do mouse se mexe: GIF parado não gasta nada.
    pub anima: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Como {
    /// Inteira, encolhida até caber.
    Caber(u32, u32),
    /// Enchendo a caixa, no enquadramento que o dono dela escolheu.
    Encher(u32, u32, Option<Enquadramento>),
}

impl Pedido {
    /// Os números que distinguem um pedido do outro.
    fn chave(&self) -> (u32, u32, [u32; 3], bool) {
        let (l, a, q) = match self.como {
            Como::Caber(l, a) => (l, a, [1, 0, 0]),
            Como::Encher(l, a, q) => {
                let q = q.unwrap_or_default();
                (l, a, [q.x.to_bits(), q.y.to_bits(), q.zoom.to_bits()])
            }
        };
        (l, a, q, self.anima)
    }

    pub fn fonte(self) -> ImageSource {
        uma_resposta(move |window, cx| window.use_asset::<Carregar>(&self, cx))
    }
}

type Resposta = Option<<Carregar as Asset>::Output>;

/// A cada desenho, o GPUI pergunta pela imagem duas vezes: ao montar, quando escolhe o quadro do GIF, e ao
/// pintar. Se a segunda resposta for outra imagem, com menos quadros, o app fecha. Por isso a primeira vale
/// para as duas, e a fonte serve para um desenho só: guardada, nunca sairia do lugar.
fn uma_resposta(
    procurar: impl Fn(&mut Window, &mut App) -> Resposta + Send + Sync + 'static,
) -> ImageSource {
    let primeira = OnceLock::new();
    ImageSource::Custom(Arc::new(move |window, cx| {
        primeira.get_or_init(|| procurar(window, cx)).clone()
    }))
}

/// Parada, e mexendo-se com o mouse na linha dela. Enquanto a que se mexe não fica pronta, a parada
/// continua no lugar.
pub fn parada_ou_viva(url: SharedString, como: Como) -> ImageSource {
    let pedido = move |anima| Pedido {
        url: url.clone(),
        como,
        anima,
    };
    uma_resposta(move |window, cx| {
        let anima = [".gif", ".webp"]
            .iter()
            .any(|f| pedido(false).url.ends_with(f));
        let viva = (anima && mexe()).then(|| window.use_asset::<Carregar>(&pedido(true), cx));
        viva.flatten()
            .or_else(|| window.use_asset::<Carregar>(&pedido(false), cx))
    })
}

impl Hash for Pedido {
    fn hash<H: Hasher>(&self, estado: &mut H) {
        self.url.hash(estado);
        self.chave().hash(estado);
    }
}

pub enum Carregar {}

impl Asset for Carregar {
    type Source = Pedido;
    type Output = Result<Arc<RenderImage>, ImageCacheError>;

    fn load(pedido: Pedido, cx: &mut App) -> impl Future<Output = Self::Output> + Send + 'static {
        let acervo = cx
            .try_global::<Acervo>()
            .map(|a| (a.servidor.clone(), a.guardado(&pedido.url)));
        async move {
            let erro = |texto: String| ImageCacheError::Asset(texto.into());
            let (servidor, guardado) = acervo.ok_or_else(|| erro("sem servidor".into()))?;
            let bytes = match guardado.as_ref().and_then(|g| std::fs::read(g).ok()) {
                Some(bytes) => bytes,
                None => {
                    let bytes = servidor.baixar(&pedido.url).map_err(|e| erro(e.texto))?;
                    if let Some(guardado) = guardado {
                        // Pela metade, o arquivo ficaria estragado para sempre: grava à parte e troca.
                        let parte = guardado.with_extension(format!("{:x}.parte", aleatorio()));
                        if std::fs::write(&parte, &bytes).is_ok() {
                            let _ = std::fs::rename(&parte, &guardado);
                        }
                    }
                    bytes
                }
            };
            let quadros =
                decodificar(&bytes, pedido.como, pedido.anima).map_err(|e| erro(e.to_string()))?;
            Ok(Arc::new(RenderImage::new(quadros)))
        }
    }
}

fn aleatorio() -> u128 {
    SystemTime::UNIX_EPOCH
        .elapsed()
        .unwrap_or(Duration::ZERO)
        .as_nanos()
}

/// Os quadros prontos para a placa de vídeo, em BGRA e do tamanho pedido.
pub fn decodificar(bytes: &[u8], como: Como, anima: bool) -> image::ImageResult<Vec<Frame>> {
    let formato = image::guess_format(bytes)?;
    let cursor = || Cursor::new(bytes);
    let animados = || -> image::ImageResult<Option<image::Frames<'_>>> {
        Ok(match formato {
            image::ImageFormat::Gif => {
                Some(image::codecs::gif::GifDecoder::new(cursor())?.into_frames())
            }
            image::ImageFormat::WebP => {
                let webp = image::codecs::webp::WebPDecoder::new(cursor())?;
                webp.has_animation().then(|| webp.into_frames())
            }
            _ => None,
        })
    };
    if !anima && let Some(quadros) = animados()? {
        // Parada, vale a do meio: há foto que entra aparecendo, e o primeiro quadro é todo branco.
        // São duas leituras para nunca ter todos os quadros na memória.
        let quantos = quadros.take(QUADROS).map_while(Result::ok).count();
        let do_meio = animados()?.and_then(|mut q| q.nth(quantos / 2)?.ok());
        if let Some(quadro) = do_meio {
            let imagem = DynamicImage::ImageRgba8(quadro.into_buffer());
            return Ok(vec![Frame::new(preparar(imagem, como))]);
        }
    }
    if anima && let Some(quadros) = animados()? {
        let prontos: Vec<Frame> = quadros
            .take(QUADROS)
            .map_while(Result::ok)
            .map(|q| {
                let demora = q.delay();
                let imagem = preparar(DynamicImage::ImageRgba8(q.into_buffer()), como);
                Frame::from_parts(imagem, 0, 0, demora)
            })
            .collect();
        if !prontos.is_empty() {
            return Ok(prontos);
        }
    }
    let mut leitor = image::ImageReader::with_format(cursor(), formato).into_decoder()?;
    // A foto do celular vem deitada, com um bilhete dizendo para que lado virar.
    let virada = leitor.orientation()?;
    let mut imagem = DynamicImage::from_decoder(leitor)?;
    imagem.apply_orientation(virada);
    Ok(vec![Frame::new(preparar(imagem, como))])
}

/// Uma imagem colada, no formato em que a conversa a mostra, e o nome que ela leva.
pub fn para_mandar(bytes: Vec<u8>) -> Option<(&'static str, Vec<u8>)> {
    match nucleo::conversa::tipo_de_imagem(&bytes) {
        Some("image/jpeg") => Some(("imagem.jpg", bytes)),
        Some("image/gif") => Some(("imagem.gif", bytes)),
        Some("image/webp") => Some(("imagem.webp", bytes)),
        Some(_) => Some(("imagem.png", bytes)),
        None => {
            let mut png = Vec::new();
            image::load_from_memory(&bytes)
                .ok()?
                .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
                .ok()?;
            Some(("imagem.png", png))
        }
    }
}

fn preparar(imagem: DynamicImage, como: Como) -> RgbaImage {
    let (l, a) = (imagem.width().max(1), imagem.height().max(1));
    let filtro = imageops::FilterType::CatmullRom;
    let mut pronta = match como {
        Como::Caber(cl, ca) => {
            let escala = (cl as f32 / l as f32).min(ca as f32 / a as f32);
            if escala < 1. {
                let lado = |n: u32| (n as f32 * escala).round().max(1.) as u32;
                imagem.resize_exact(lado(l), lado(a), filtro).into_rgba8()
            } else {
                imagem.into_rgba8()
            }
        }
        Como::Encher(cl, ca, quadro) => {
            let (canto, tamanho) = quadro
                .unwrap_or_default()
                .na_caixa((l as f32, a as f32), (cl as f32, ca as f32));
            // Do que aparece na caixa de volta para a imagem original.
            let escala = l as f32 / tamanho.0;
            let x = ((-canto.0 * escala).max(0.) as u32).min(l - 1);
            let y = ((-canto.1 * escala).max(0.) as u32).min(a - 1);
            let largura = ((cl as f32 * escala) as u32).clamp(1, l - x);
            let altura = ((ca as f32 * escala) as u32).clamp(1, a - y);
            imagem
                .crop_imm(x, y, largura, altura)
                .resize_exact(cl, ca, filtro)
                .into_rgba8()
        }
    };
    for ponto in pronta.pixels_mut() {
        ponto.0.swap(0, 2);
    }
    pronta
}

#[cfg(test)]
mod testes {
    use super::*;
    use gpui::{Context, IntoElement, Render, TestAppContext};

    /// Metade vermelha à esquerda e azul à direita, num PNG.
    fn duas_cores() -> Vec<u8> {
        let imagem = RgbaImage::from_fn(40, 20, |x, _| {
            image::Rgba(if x < 20 {
                [255, 0, 0, 255]
            } else {
                [0, 0, 255, 255]
            })
        });
        let mut png = Vec::new();
        imagem
            .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        png
    }

    fn pronta(como: Como) -> RgbaImage {
        decodificar(&duas_cores(), como, false)
            .unwrap()
            .remove(0)
            .into_buffer()
    }

    #[test]
    fn caber_encolhe_e_nunca_estica() {
        assert_eq!(pronta(Como::Caber(20, 20)).dimensions(), (20, 10));
        assert_eq!(pronta(Como::Caber(400, 400)).dimensions(), (40, 20));
    }

    #[test]
    fn encher_corta_onde_a_pessoa_escolheu() {
        let q = |x| {
            Some(Enquadramento {
                x,
                y: 50.,
                zoom: 1.,
            })
        };
        // Sai em BGRA: o azul é o primeiro número.
        let esquerda = pronta(Como::Encher(10, 10, q(0.)));
        assert_eq!(esquerda.dimensions(), (10, 10));
        assert_eq!(esquerda.get_pixel(5, 5).0, [0, 0, 255, 255]);
        let direita = pronta(Como::Encher(10, 10, q(100.)));
        assert_eq!(direita.get_pixel(5, 5).0, [255, 0, 0, 255]);
    }

    /// Três quadros: branco, vermelho e branco.
    fn gif() -> Vec<u8> {
        let mut gif = Vec::new();
        let mut escrita = image::codecs::gif::GifEncoder::new(&mut gif);
        let demora = image::Delay::from_numer_denom_ms(20, 1);
        let cor = |c: [u8; 4]| {
            let imagem = RgbaImage::from_pixel(8, 8, image::Rgba(c));
            Frame::from_parts(imagem, 0, 0, demora)
        };
        let branco = [255, 255, 255, 255];
        escrita
            .encode_frames([cor(branco), cor([255, 0, 0, 255]), cor(branco)])
            .unwrap();
        drop(escrita);
        gif
    }

    struct Linha {
        apontada: bool,
    }

    impl Render for Linha {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let url = "https://a/arquivos/a.gif".into();
            let sem = || gpui::div().into_any_element();
            let foto = crate::pecas::figura(url, (8., 8.), None, sem);
            if self.apontada {
                crate::viva::sempre_viva("linha", foto)
            } else {
                crate::viva::viva("linha", foto)
            }
        }
    }

    /// Com o mouse na linha de quem tem a foto em GIF, o app fechava no segundo quadro.
    #[gpui::test]
    fn o_gif_se_mexe_com_o_mouse_na_linha(cx: &mut TestAppContext) {
        let pasta = std::env::temp_dir().join(format!("saga-force-gif-{}", std::process::id()));
        std::fs::create_dir_all(&pasta).unwrap();
        std::fs::write(pasta.join("a.gif"), gif()).unwrap();
        cx.executor().allow_parking();
        cx.update(|cx| {
            cx.set_global(Acervo {
                servidor: servidor::Servidor::novo("https://a"),
                pasta: Some(pasta.clone()),
            });
        });
        let janela = cx.add_window(|_, _| Linha { apontada: true });
        for vez in 0..12 {
            // No meio, o mouse sai: a foto parada não pode herdar o quadro em que o GIF estava.
            let feito = janela.update(cx, |linha, window, cx| {
                window.activate_window();
                linha.apontada = !(5..8).contains(&vez);
                cx.notify();
            });
            feito.unwrap();
            cx.run_until_parked();
            std::thread::sleep(Duration::from_millis(25));
        }
        std::fs::remove_dir_all(&pasta).unwrap();
    }

    #[test]
    fn parado_o_gif_mostra_o_quadro_do_meio() {
        let gif = gif();
        let parado = decodificar(&gif, Como::Caber(8, 8), false).unwrap();
        assert_eq!(parado.len(), 1);
        assert_eq!(parado[0].buffer().get_pixel(4, 4).0, [0, 0, 255, 255]);
        let vivo = decodificar(&gif, Como::Caber(8, 8), true).unwrap();
        assert_eq!(vivo.len(), 3);
    }

    #[test]
    fn o_print_do_windows_vira_png() {
        let mut bmp = Vec::new();
        image::load_from_memory(&duas_cores())
            .unwrap()
            .into_rgb8()
            .write_to(&mut Cursor::new(&mut bmp), image::ImageFormat::Bmp)
            .unwrap();
        let (nome, png) = para_mandar(bmp).unwrap();
        assert_eq!(nome, "imagem.png");
        assert!(nucleo::conversa::vai_como_imagem(&png));
        let volta = image::load_from_memory(&png).unwrap().into_rgb8();
        assert_eq!(volta.get_pixel(5, 5).0, [255, 0, 0]);
        assert_eq!(para_mandar(b"nada".to_vec()), None);
    }

    #[test]
    fn so_se_guarda_o_que_e_do_servidor() {
        let acervo = Acervo {
            servidor: servidor::Servidor::novo("https://a"),
            pasta: Some("p".into()),
        };
        assert!(acervo.guardado("https://a/arquivos/ab12.png").is_some());
        assert_eq!(acervo.guardado("https://a/arquivos/../x"), None);
        assert_eq!(acervo.guardado("https://b/arquivos/ab12.png"), None);
    }
}
