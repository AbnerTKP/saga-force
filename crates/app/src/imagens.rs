//! As fotos, as capas e os GIFs que vêm do servidor: baixados uma vez, guardados no disco e
//! desenhados já do tamanho em que aparecem.

use crate::{
    filmes::{self, Filmes},
    viva::mexe,
};
use gpui::{
    App, Asset, Global, ImageCacheError, ImageSource, Img, RenderImage, SharedString, Styled,
    Window, img, px,
};
use image::{AnimationDecoder, DynamicImage, Frame, ImageDecoder, RgbaImage, imageops};
use nucleo::protocolo::Enquadramento;
use std::{
    cell::RefCell,
    collections::HashMap,
    hash::{Hash, Hasher},
    io::Cursor,
    path::PathBuf,
    sync::{
        Arc, Mutex, OnceLock, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant, SystemTime},
};

/// Quanto as imagens guardadas podem ocupar no disco.
const TETO: u64 = 300 * 1024 * 1024;
/// Quanto podem ocupar na memória as que já saíram da tela, para quem rola de volta logo em seguida.
const SOBRA: usize = 16 * 1024 * 1024;
/// E por quanto tempo.
const DEMORA: Duration = Duration::from_secs(60);
/// Até onde se procura o quadro do meio de um GIF comprido.
const QUADROS: usize = 240;

/// Com quem se baixa e onde se guarda. Um só para o app inteiro.
pub struct Acervo {
    servidor: servidor::Servidor,
    pasta: Option<PathBuf>,
    vistas: RefCell<Vistas>,
    pub(crate) filmes: RefCell<Filmes>,
}

impl Global for Acervo {}

impl Acervo {
    fn novo(servidor: servidor::Servidor, pasta: Option<PathBuf>) -> Self {
        Self {
            servidor,
            pasta,
            vistas: RefCell::default(),
            filmes: RefCell::default(),
        }
    }

    pub fn abrir(servidor: servidor::Servidor, pasta: Option<PathBuf>, cx: &mut App) {
        if let Some(pasta) = pasta.clone() {
            cx.background_executor()
                .spawn(async move { limpar(&pasta) })
                .detach();
        }
        // Quem sai de uma conta e entra em outra não leva as imagens da primeira.
        if cx.has_global::<Self>() {
            let velho = cx.remove_global::<Self>().vistas.into_inner();
            for chave in velho.imagens.into_keys() {
                cx.remove_asset::<Carregar>(&chave);
            }
        }
        cx.set_global(Self::novo(servidor, pasta));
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

    /// O que trará o arquivo, do disco ou do servidor. Quem o chamar fica à espera.
    pub(crate) fn buscar(
        &self,
        url: &SharedString,
    ) -> impl FnOnce() -> Result<Vec<u8>, String> + Send + use<> {
        let (servidor, guardado, url) = (self.servidor.clone(), self.guardado(url), url.clone());
        move || {
            if let Some(bytes) = guardado.as_ref().and_then(|g| std::fs::read(g).ok()) {
                return Ok(bytes);
            }
            let bytes = servidor.baixar(&url).map_err(|e| e.texto)?;
            if let Some(guardado) = guardado {
                // Pela metade, o arquivo ficaria estragado para sempre: grava à parte e troca.
                let parte = guardado.with_extension(format!("{:x}.parte", aleatorio()));
                if std::fs::write(&parte, &bytes).is_ok() {
                    let _ = std::fs::rename(&parte, &guardado);
                }
            }
            Ok(bytes)
        }
    }
}

/// As imagens abertas, e quando cada uma foi desenhada pela última vez.
#[derive(Default)]
struct Vistas {
    desenho: Option<Instant>,
    imagens: HashMap<Chave, Vista>,
}

struct Vista {
    quando: Instant,
    peso: usize,
}

impl Vistas {
    /// Tira as que o último desenho não usou: as de há muito tempo, e as mais antigas além da sobra.
    fn largar(&mut self, ultimo: Instant, agora: Instant) -> Vec<Chave> {
        let fora = self.imagens.iter().filter(|(_, v)| v.quando < ultimo);
        let mut fora: Vec<_> = fora.map(|(c, v)| (v.quando, v.peso, c.clone())).collect();
        fora.sort_by_key(|(quando, ..)| std::cmp::Reverse(*quando));
        let mut sobra = 0;
        fora.retain(|(quando, peso, _)| {
            sobra += peso;
            sobra > SOBRA || agora - *quando > DEMORA
        });
        for (.., chave) in &fora {
            self.imagens.remove(chave);
        }
        fora.into_iter().map(|(.., chave)| chave).collect()
    }
}

/// A cada desenho da janela, antes que ela peça as imagens. O GPUI guarda para sempre tudo o que abriu;
/// aqui se solta o que ninguém mais está vendo.
pub fn desenhando(cx: &mut App) {
    let agora = Instant::now();
    let Some(acervo) = cx.try_global::<Acervo>() else {
        return;
    };
    let mut vistas = acervo.vistas.borrow_mut();
    let Some(ultimo) = vistas.desenho.replace(agora) else {
        return;
    };
    acervo.filmes.borrow_mut().largar(ultimo, agora);
    let fora = vistas.largar(ultimo, agora);
    drop(vistas);
    for chave in fora {
        cx.remove_asset::<Carregar>(&chave);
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

/// O que se quer ver, em pontos do desenho.
#[derive(Debug, Clone)]
pub struct Pedido {
    pub url: SharedString,
    pub como: Como,
    /// Um GIF se mexe, e sem isto fica onde está.
    pub anima: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Como {
    /// Inteira, encolhida até caber.
    Caber(u32, u32),
    /// Enchendo a caixa, no enquadramento que o dono dela escolheu.
    Encher(u32, u32, Option<Enquadramento>),
}

impl Como {
    /// Uma caixa de medidas quebradas, inteira.
    pub fn encher(largura: f32, altura: f32, quadro: Option<Enquadramento>) -> Self {
        Self::Encher(largura.ceil() as u32, altura.ceil() as u32, quadro)
    }

    /// Em pontos da tela, que numa de 150% são um e meio dos do desenho. Abrir a imagem maior do que
    /// isso só gasta memória.
    fn na_tela(self, window: &Window) -> Self {
        let n = |v: u32| (v as f32 * window.scale_factor()).ceil() as u32;
        match self {
            Self::Caber(l, a) => Self::Caber(n(l), n(a)),
            Self::Encher(l, a, quadro) => Self::Encher(n(l), n(a), quadro),
        }
    }
}

/// Uma imagem aberta: duas chaves iguais são a mesma. O tamanho já é o da tela.
#[derive(Debug, Clone, PartialEq)]
pub struct Chave {
    pub url: SharedString,
    pub como: Como,
}

impl Eq for Chave {}

impl Hash for Chave {
    fn hash<H: Hasher>(&self, estado: &mut H) {
        self.url.hash(estado);
        match self.como {
            Como::Caber(l, a) => (l, a).hash(estado),
            Como::Encher(l, a, quadro) => {
                let q = quadro.unwrap_or_default();
                (l, a, [q.x, q.y, q.zoom].map(f32::to_bits)).hash(estado);
            }
        }
    }
}

impl Pedido {
    pub fn fonte(self) -> ImageSource {
        uma_resposta(move |window, cx| {
            let chave = Chave {
                url: self.url.clone(),
                como: self.como.na_tela(window),
            };
            if pode_mexer(&self.url, cx) {
                let anda = self.anima && na_frente(window);
                match filmes::quadro(&chave, anda, window, cx) {
                    Some(Some(quadro)) => return Some(Ok(quadro)),
                    // Abrindo. Se a parada já estava ali, ela continua.
                    Some(None) if !ja_aberta(&chave, cx) => return None,
                    _ => {}
                }
            }
            pronta(chave, window, cx)
        })
    }
}

/// Só estes se mexem. O endereço do Giphy leva coisas depois do nome.
fn pode_mexer(url: &str, cx: &App) -> bool {
    let nome = url.split('?').next().unwrap_or_default();
    !cx.reduce_motion() && [".gif", ".webp"].iter().any(|f| nome.ends_with(f))
}

/// Com outro programa na frente, nada se mexe. A janela da bancada nunca está na frente.
fn na_frente(window: &Window) -> bool {
    window.is_window_active() || cfg!(feature = "foto")
}

fn ja_aberta(chave: &Chave, cx: &App) -> bool {
    cx.try_global::<Acervo>()
        .is_some_and(|a| a.vistas.borrow().imagens.contains_key(chave))
}

/// A imagem parada, do tamanho que a chave diz.
pub fn pronta(chave: Chave, window: &mut Window, cx: &mut App) -> Resposta {
    let imagem = window.use_asset::<Carregar>(&chave, cx);
    let aberta = imagem.as_ref().and_then(|i| i.as_ref().ok()?.as_bytes(0));
    let vista = Vista {
        quando: Instant::now(),
        peso: aberta.map_or(0, <[u8]>::len),
    };
    if let Some(acervo) = cx.try_global::<Acervo>() {
        acervo.vistas.borrow_mut().imagens.insert(chave, vista);
    }
    imagem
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
    uma_resposta(move |window, cx| {
        let chave = Chave {
            url: url.clone(),
            como: como.na_tela(window),
        };
        let vai = mexe() && na_frente(window) && pode_mexer(&url, cx);
        let viva = vai.then(|| filmes::quadro(&chave, true, window, cx));
        let parada = pronta(chave, window, cx);
        viva.flatten().flatten().map(Ok).or(parada)
    })
}

pub const LOGO: &[u8] = include_bytes!("../recursos/logo-256.png");

/// A logo, encolhida aqui até o tamanho exato em que aparece. Deixada para a placa de vídeo, que pula
/// pontos ao encolher muito, a da faixa sai serrilhada.
pub fn logo(lado: f32) -> Img {
    static PRONTAS: Mutex<Vec<(u32, Arc<RenderImage>)>> = Mutex::new(Vec::new());
    let fonte = uma_resposta(move |window, _| {
        let pontos = (lado * window.scale_factor()).round() as u32;
        let mut prontas = PRONTAS.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, pronta)) = prontas.iter().find(|(p, _)| *p == pontos) {
            return Some(Ok(pronta.clone()));
        }
        let imagem = decodificar(LOGO, Como::Caber(pontos, pontos)).ok()?;
        let pronta = Arc::new(RenderImage::new([Frame::new(imagem)]));
        prontas.push((pontos, pronta.clone()));
        Some(Ok(pronta))
    });
    img(fonte).size(px(lado))
}

/// Uma foto de celular, aberta para encolher, passa de cinquenta megas. Numa sala cheia delas, abrem-se
/// duas por vez, e não todas juntas.
static FILAS: [Mutex<()>; 2] = [Mutex::new(()), Mutex::new(())];
static VEZ: AtomicUsize = AtomicUsize::new(0);

pub enum Carregar {}

impl Asset for Carregar {
    type Source = Chave;
    type Output = Result<Arc<RenderImage>, ImageCacheError>;

    fn load(chave: Chave, cx: &mut App) -> impl Future<Output = Self::Output> + Send + 'static {
        let buscar = cx.try_global::<Acervo>().map(|a| a.buscar(&chave.url));
        async move {
            let erro = |texto: String| ImageCacheError::Asset(texto.into());
            let buscar = buscar.ok_or_else(|| erro("sem servidor".into()))?;
            let bytes = buscar().map_err(erro)?;
            let fila = FILAS[VEZ.fetch_add(1, Ordering::Relaxed) % FILAS.len()].lock();
            let imagem = decodificar(&bytes, chave.como).map_err(|e| erro(e.to_string()))?;
            drop(fila);
            Ok(Arc::new(RenderImage::new([Frame::new(imagem)])))
        }
    }
}

fn aleatorio() -> u128 {
    SystemTime::UNIX_EPOCH
        .elapsed()
        .unwrap_or(Duration::ZERO)
        .as_nanos()
}

/// Os quadros de um GIF ou de um WebP animado, um a um. `None` se a imagem não se mexe.
pub(crate) fn animados(bytes: &[u8]) -> image::ImageResult<Option<image::Frames<'_>>> {
    let cursor = Cursor::new(bytes);
    Ok(match image::guess_format(bytes)? {
        image::ImageFormat::Gif => Some(image::codecs::gif::GifDecoder::new(cursor)?.into_frames()),
        image::ImageFormat::WebP => {
            let webp = image::codecs::webp::WebPDecoder::new(cursor)?;
            webp.has_animation().then(|| webp.into_frames())
        }
        _ => None,
    })
}

/// A imagem parada pronta para a placa de vídeo, em BGRA e do tamanho pedido.
pub fn decodificar(bytes: &[u8], como: Como) -> image::ImageResult<RgbaImage> {
    if let Some(quadros) = animados(bytes)? {
        // Vale o quadro do meio: há foto que entra aparecendo, e o primeiro é todo branco. São duas
        // leituras para nunca ter todos na memória.
        let quantos = quadros.take(QUADROS).map_while(Result::ok).count();
        let do_meio = animados(bytes)?.and_then(|mut q| q.nth(quantos / 2)?.ok());
        if let Some(quadro) = do_meio {
            let imagem = DynamicImage::ImageRgba8(quadro.into_buffer());
            return Ok(preparar(imagem, como));
        }
    }
    let leitor = image::ImageReader::with_format(Cursor::new(bytes), image::guess_format(bytes)?);
    let mut leitor = leitor.into_decoder()?;
    // A foto do celular vem deitada, com um bilhete dizendo para que lado virar.
    let virada = leitor.orientation()?;
    let mut imagem = DynamicImage::from_decoder(leitor)?;
    imagem.apply_orientation(virada);
    Ok(preparar(imagem, como))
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

pub(crate) fn preparar(imagem: DynamicImage, como: Como) -> RgbaImage {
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
            // Esticar uma imagem pequena é com a placa de vídeo, que não gasta memória para isso.
            imagem
                .crop_imm(x, y, largura, altura)
                .resize_exact(cl.min(largura), ca.min(altura), filtro)
                .into_rgba8()
        }
    };
    for ponto in pronta.pixels_mut() {
        ponto.0.swap(0, 2);
    }
    pronta
}

#[cfg(test)]
pub(crate) mod testes {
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
        decodificar(&duas_cores(), como).unwrap()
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
        // A metade de 20 por 20 não se estica até 90 por 90.
        let pequena = pronta(Como::Encher(90, 90, q(0.)));
        assert_eq!(pequena.dimensions(), (20, 20));
    }

    /// Até três quadros: branco, vermelho e branco.
    pub(crate) fn gif(quadros: usize) -> Vec<u8> {
        let mut gif = Vec::new();
        let mut escrita = image::codecs::gif::GifEncoder::new(&mut gif);
        let demora = image::Delay::from_numer_denom_ms(20, 1);
        let cor = |c: [u8; 4]| {
            let imagem = RgbaImage::from_pixel(8, 8, image::Rgba(c));
            Frame::from_parts(imagem, 0, 0, demora)
        };
        let branco = [255, 255, 255, 255];
        escrita
            .encode_frames(
                [cor(branco), cor([255, 0, 0, 255]), cor(branco)]
                    .into_iter()
                    .take(quadros),
            )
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
        std::fs::write(pasta.join("a.gif"), gif(3)).unwrap();
        cx.executor().allow_parking();
        cx.update(|cx| {
            let servidor = servidor::Servidor::novo("https://a");
            cx.set_global(Acervo::novo(servidor, Some(pasta.clone())));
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

    /// O que está na tela fica, por mais velho que seja; do resto, só o recente e até a sobra.
    #[test]
    fn solta_o_que_saiu_da_tela() {
        let agora = Instant::now() + DEMORA * 4;
        let ha = |segundos| agora - Duration::from_secs(segundos);
        let chave = |nome: &'static str| Chave {
            url: nome.into(),
            como: Como::Caber(1, 1),
        };
        let mut vistas = Vistas::default();
        for (nome, segundos, peso) in [
            ("na tela", 100, SOBRA * 2),
            ("saiu agora", 101, SOBRA / 2),
            ("saiu antes", 102, SOBRA),
            ("pequena e velha", 170, 1),
        ] {
            let quando = ha(segundos);
            vistas.imagens.insert(chave(nome), Vista { quando, peso });
        }
        // O app ficou parado cem segundos: ninguém saiu da tela por isso.
        assert_eq!(vistas.largar(ha(200), agora), []);
        let fora = vistas.largar(ha(100), ha(99));
        assert_eq!(fora, ["saiu antes", "pequena e velha"].map(chave));
        assert_eq!(vistas.largar(ha(100), agora), [chave("saiu agora")]);
        assert!(vistas.imagens.contains_key(&chave("na tela")));
    }

    #[gpui::test]
    fn trocar_de_conta_solta_as_imagens(cx: &mut TestAppContext) {
        let chave = Chave {
            url: "https://a/arquivos/a.png".into(),
            como: Como::Caber(1, 1),
        };
        cx.update(|cx| {
            Acervo::abrir(servidor::Servidor::novo("https://a"), None, cx);
            cx.fetch_asset::<Carregar>(&chave);
            let vista = Vista {
                quando: Instant::now(),
                peso: 1,
            };
            let acervo = cx.global::<Acervo>();
            let mut vistas = acervo.vistas.borrow_mut();
            vistas.imagens.insert(chave.clone(), vista);
            drop(vistas);
            assert!(cx.has_asset::<Carregar>(&chave));
            Acervo::abrir(servidor::Servidor::novo("https://b"), None, cx);
            assert!(!cx.has_asset::<Carregar>(&chave));
        });
    }

    #[test]
    fn parado_o_gif_mostra_o_quadro_do_meio() {
        let parado = decodificar(&gif(3), Como::Caber(8, 8)).unwrap();
        assert_eq!(parado.get_pixel(4, 4).0, [0, 0, 255, 255]);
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
        let acervo = Acervo::novo(servidor::Servidor::novo("https://a"), Some("p".into()));
        assert!(acervo.guardado("https://a/arquivos/ab12.png").is_some());
        assert_eq!(acervo.guardado("https://a/arquivos/../x"), None);
        assert_eq!(acervo.guardado("https://b/arquivos/ab12.png"), None);
    }
}
