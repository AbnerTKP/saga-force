//! Acha a música pedida e a deixa pronta no disco. O áudio vem da internet de quem toca: o YouTube
//! recusa os servidores, e aceita a casa das pessoas.
//!
//! Tudo aqui demora e trava quem chama: nunca na janela.

mod leitura;
mod pedido;
mod programa;
#[cfg(test)]
mod testes;

use leitura::MAXIMO_POR_LISTA;
use nucleo::musica::{ListaAchada, MusicaAchada};
use pedido::{Pedido, id_de_video};
use programa::{Instalacao, Programa, Rodando};
use serde_json::Value;
use std::{
    collections::HashMap,
    fmt, fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, PoisonError},
    time::{Duration, Instant, SystemTime},
};

const GUARDAR_POR: Duration = Duration::from_secs(12 * 60 * 60);
/// Um pouco a mais do que cabe, porque vídeo apagado não conta.
const LER_DA_LISTA: usize = MAXIMO_POR_LISTA + 30;
/// Até onde se procura na lista o vídeo do link.
const LER_ATE_O_VIDEO: usize = 500;
/// De quantas em quantas chegam as outras de uma lista do Spotify, ou de quanto em quanto.
const LEVA: usize = 5;
const ENTRE_LEVAS: Duration = Duration::from_secs(4);
/// Quantas vezes refazer um download recusado antes de o bot pular a música.
const REFAZER: u32 = 3;
/// Uma música inteira, com as recusas.
const PRAZO: Duration = Duration::from_secs(15 * 60);

#[derive(Debug, Clone, PartialEq)]
pub enum Erro {
    /// Uma frase para quem pediu.
    Diga(String),
    Outro(String),
}

impl Erro {
    fn diga(texto: &str) -> Self {
        Self::Diga(texto.to_owned())
    }
}

impl fmt::Display for Erro {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (Self::Diga(texto) | Self::Outro(texto)) = self;
        f.write_str(texto)
    }
}

impl std::error::Error for Erro {}

impl From<io::Error> for Erro {
    fn from(e: io::Error) -> Self {
        Self::Outro(e.to_string())
    }
}

pub enum Achada {
    Uma(MusicaAchada),
    /// Do Spotify vem só a primeira: cada uma das outras é uma busca, e elas chegam pelo `Resto`.
    Lista(ListaAchada, Option<Resto>),
}

/// Um download que está andando, e que se pode esperar.
#[derive(Default)]
struct Espera(Mutex<Option<Result<(), Erro>>>, Condvar);

impl Espera {
    fn acabou(&self, como: Result<(), Erro>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(como);
        self.1.notify_all();
    }

    fn esperar(&self) -> Result<(), Erro> {
        let guarda = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let guarda = self.1.wait_while(guarda, |como| como.is_none());
        let guarda = guarda.unwrap_or_else(PoisonError::into_inner);
        guarda.clone().unwrap_or(Ok(()))
    }
}

struct Dentro {
    instalacao: Instalacao,
    /// O programa dos testes, no lugar do baixado.
    falso: Option<PathBuf>,
    audios: PathBuf,
    rodando: Rodando,
    baixando: Mutex<HashMap<String, Arc<Espera>>>,
    /// Começar um download por vez: pedir a mesma música duas vezes não a baixa duas.
    comecando: Mutex<()>,
}

/// Quem busca e baixa. Copiar é barato, e todas as cópias são a mesma.
#[derive(Clone)]
pub struct Buscador(Arc<Dentro>);

impl Buscador {
    /// Não baixa nem roda nada: só aponta a pasta.
    pub fn em(pasta: &Path) -> Self {
        Self::com(pasta, None)
    }

    /// Com outro programa no lugar do `yt-dlp`, e sem internet. Para testes.
    pub fn com_programa(pasta: &Path, programa: PathBuf) -> Self {
        Self::com(pasta, Some(programa))
    }

    fn com(pasta: &Path, falso: Option<PathBuf>) -> Self {
        Self(Arc::new(Dentro {
            instalacao: Instalacao::em(pasta.join("yt-dlp")),
            falso,
            audios: pasta.join("audios"),
            rodando: Rodando::default(),
            baixando: Mutex::default(),
            comecando: Mutex::default(),
        }))
    }

    /// Apaga o que ninguém mais usa. Só ao abrir o app.
    pub fn limpar(&self) {
        self.0.instalacao.limpar_velhas();
        self.limpar_audios();
    }

    fn limpar_audios(&self) {
        let Ok(todos) = fs::read_dir(&self.0.audios) else {
            return;
        };
        for audio in todos.filter_map(Result::ok) {
            let mexido = audio.metadata().and_then(|m| m.modified());
            let idade = mexido.map(|m| SystemTime::now().duration_since(m).unwrap_or_default());
            if idade.is_ok_and(|i| i > GUARDAR_POR) {
                let _ = fs::remove_file(audio.path());
            }
        }
    }

    /// Deixa o `yt-dlp` pronto antes da primeira música, e em dia depois. Baixá-lo só na hora fazia a
    /// primeira música de cada computador esperar por 24 MB.
    pub fn deixar_pronto(&self) {
        if self.0.falso.is_none()
            && let Err(erro) = self.0.instalacao.renovar()
        {
            anotar(&format!("deixar o yt-dlp pronto: {erro}"));
        }
    }

    /// Quanto já veio do `yt-dlp`, de 0 a 100, enquanto ele é baixado.
    pub fn preparando(&self) -> Option<u8> {
        self.0.instalacao.veio()
    }

    /// O app vai fechar: nenhum programa fica para trás.
    pub fn encerrar(&self) {
        self.0.rodando.matar();
    }

    /// A frase para quem pediu, seja qual for o erro.
    pub fn explicar(&self, erro: &Erro) -> String {
        let curto = |n| erro.to_string().chars().take(n).collect::<String>();
        match erro {
            Erro::Diga(texto) => texto.clone(),
            Erro::Outro(_) if self.0.falso.is_none() && !self.0.instalacao.tem() => format!(
                "Não consegui preparar o bot de música neste computador ({}). Tente de novo daqui \
                 a pouco.",
                curto(120)
            ),
            Erro::Outro(_) => format!("Não consegui buscar a música agora ({}).", curto(160)),
        }
    }

    fn ligar(&self, forcar: bool, args: &[String], prazo: Duration) -> Result<Programa, Erro> {
        let binario = match &self.0.falso {
            Some(falso) => falso.clone(),
            None => self.0.instalacao.pronto(forcar)?,
        };
        fs::create_dir_all(&self.0.audios)?;
        Programa::ligar(&binario, args, &self.0.audios, prazo, &self.0.rodando)
    }

    pub fn achar(&self, texto: &str) -> Result<Achada, Erro> {
        match Pedido::ler(texto)? {
            Pedido::Youtube { id } => self.do_youtube(&id),
            Pedido::Busca(termo) => self.buscar(&termo, "busca").map(Achada::Uma),
            Pedido::Spotify { url } => {
                let pagina = pagina(&url, "Não consegui abrir esse link do Spotify.")?;
                let termo = leitura::faixa_do_spotify(&pagina)?;
                self.buscar(&termo, "spotify").map(Achada::Uma)
            }
            Pedido::ListaDoYoutube { url, a_partir_de } => {
                let lida = self.lista_do_youtube(&url, a_partir_de.as_deref());
                match (lida, a_partir_de) {
                    (Ok(Some(lista)), _) => Ok(Achada::Lista(lista, None)),
                    // O vídeo do link toca de qualquer jeito.
                    (_, Some(id)) => self.do_youtube(&id),
                    (Err(erro), None) => Err(erro),
                    (Ok(None), None) => Err(Erro::diga("Não consegui abrir essa playlist.")),
                }
            }
            Pedido::ListaDoSpotify { url } => self.lista_do_spotify(&url),
        }
    }

    fn do_youtube(&self, id: &str) -> Result<Achada, Erro> {
        self.baixar(&endereco(id), "youtube").map(Achada::Uma)
    }

    fn buscar(&self, termo: &str, origem: &'static str) -> Result<MusicaAchada, Erro> {
        self.baixar(&format!("ytsearch1:{termo}"), origem)
    }

    /// Volta assim que se sabe que música é; o som continua vindo por trás.
    fn baixar(&self, alvo: &str, origem: &'static str) -> Result<MusicaAchada, Erro> {
        self.limpar_audios();
        let args = para_baixar(alvo);
        let tentar = |forcar| {
            let programa = self.ligar(forcar, &args, PRAZO)?;
            let Some(linha) = programa.linha()? else {
                programa.fim()?;
                return Err(Erro::diga("Não achei nada com esse nome."));
            };
            let musica = leitura::musica(&ler_json(&linha)?, origem)?;
            self.esperar_por_tras(&musica.id, programa);
            Ok(musica)
        };
        match tentar(false) {
            Err(Erro::Outro(erro)) if !self.0.rodando.fechou() => {
                anotar(&format!(
                    "{erro}; tentando com a versão mais nova do yt-dlp"
                ));
                tentar(true)
            }
            certo => certo,
        }
    }

    fn esperar_por_tras(&self, id: &str, programa: Programa) {
        let (id, este) = (id.to_owned(), self.clone());
        let espera = Arc::<Espera>::default();
        este.baixando().insert(id.clone(), espera.clone());
        std::thread::spawn(move || {
            let como = este.insistir(&id, programa);
            let mut todos = este.baixando();
            if todos.get(&id).is_some_and(|e| Arc::ptr_eq(e, &espera)) {
                todos.remove(&id);
            }
            drop(todos);
            espera.acabou(como);
        });
    }

    /// O YouTube recusa ao acaso o arquivo de uma música que ele mesmo achou (HTTP 403), e o aceita
    /// segundos depois. Refaz pelo id, porque a mesma busca de novo poderia trazer outra música.
    fn insistir(&self, id: &str, primeira: Programa) -> Result<(), Erro> {
        let ate = Instant::now() + PRAZO;
        let mut como = primeira.fim();
        for vez in 1..=REFAZER {
            let Err(erro) = &como else { break };
            let falta = ate.saturating_duration_since(Instant::now());
            if falta.is_zero() || self.0.rodando.fechou() {
                break;
            }
            anotar(&format!("baixar {id}: {erro}; refazendo ({vez})"));
            // A última vai com a versão mais nova do programa, e as outras não esperam por ela.
            let outra = self.ligar(vez == REFAZER, &para_baixar(&endereco(id)), falta);
            como = outra.and_then(Programa::fim);
            if como.is_ok() {
                anotar(&format!("baixar {id}: deu certo ao refazer"));
            }
        }
        como
    }

    fn baixando(&self) -> std::sync::MutexGuard<'_, HashMap<String, Arc<Espera>>> {
        let todos = self.0.baixando.lock();
        todos.unwrap_or_else(PoisonError::into_inner)
    }

    fn arquivo_de(&self, id: &str) -> Option<PathBuf> {
        let todos = fs::read_dir(&self.0.audios).ok()?.filter_map(Result::ok);
        todos.map(|a| a.path()).find(|a| {
            let tipo = a.extension().and_then(|e| e.to_str()).unwrap_or_default();
            a.file_stem().and_then(|n| n.to_str()) == Some(id)
                && matches!(tipo, "webm" | "m4a" | "mp4" | "opus" | "ogg" | "mp3")
        })
    }

    /// O som inteiro no disco. Espera o download que já estiver andando, ou faz um.
    pub fn preparar(&self, id: &str) -> Result<PathBuf, Erro> {
        if !id_de_video(id) {
            return Err(Erro::Outro("essa música não existe".into()));
        }
        let andando = || self.baixando().get(id).cloned();
        {
            let vez = self.0.comecando.lock();
            let _vez = vez.unwrap_or_else(PoisonError::into_inner);
            if andando().is_none() && self.arquivo_de(id).is_none() {
                self.baixar(&endereco(id), "youtube")?;
            }
        }
        if let Some(espera) = andando() {
            espera.esperar()?;
        }
        self.arquivo_de(id)
            .ok_or_else(|| Erro::Outro("o áudio não ficou no disco".into()))
    }

    fn lista_do_youtube(
        &self,
        url: &str,
        a_partir_de: Option<&str>,
    ) -> Result<Option<ListaAchada>, Erro> {
        let teto = if a_partir_de.is_some() {
            LER_ATE_O_VIDEO
        } else {
            LER_DA_LISTA
        };
        let teto = teto.to_string();
        let args = [
            "--ignore-config",
            "--no-warnings",
            "--flat-playlist",
            "-J",
            "--playlist-end",
            &teto,
            "--",
            url,
        ]
        .map(str::to_owned);
        let ler = |forcar| {
            let programa = self.ligar(forcar, &args, Duration::from_secs(60))?;
            let linha = programa.linha()?.unwrap_or_default();
            programa.fim()?;
            ler_json(&linha)
        };
        let privada = |erro: &str| {
            let erro = erro.to_lowercase();
            let sinais = ["does not exist", "private", "unavailable"];
            sinais.iter().any(|s| erro.contains(s))
        };
        // Versão nova não abre a lista que o dono fechou.
        let lida = match ler(false) {
            Err(Erro::Outro(erro)) if !privada(&erro) && !self.0.rodando.fechou() => ler(true),
            outro => outro,
        };
        leitura::lista(&lida.unwrap_or_default(), a_partir_de)
    }

    fn lista_do_spotify(&self, url: &str) -> Result<Achada, Erro> {
        let pagina = pagina(url, "Não consegui abrir essa playlist do Spotify.")?;
        let lida = leitura::lista_do_spotify(&pagina)?;
        let faixas = &lida.faixas[..lida.faixas.len().min(MAXIMO_POR_LISTA)];
        let mut primeira = Err(Erro::diga("Não achei nada com esse nome."));
        let mut usadas = 0;
        for (termo, _) in faixas.iter().take(3) {
            usadas += 1;
            primeira = self.buscar(termo, "spotify");
            if primeira.is_ok() {
                break;
            }
        }
        let primeira = primeira?;
        // As que vinham antes da que se achou ficam de fora.
        let de_fora = usadas - 1;
        let lista = ListaAchada {
            nome: lida.nome,
            total: (lida.faixas.len() - de_fora) as i64,
            mais_de: lida.mais_de,
            quantas: (faixas.len() - de_fora) as i64,
            duracao: faixas[de_fora..].iter().map(|f| f.1).sum(),
            origem: "spotify",
            musicas: vec![primeira],
        };
        let faltam: Vec<_> = faixas[usadas..].iter().map(|f| f.0.as_str()).collect();
        let resto = if faltam.is_empty() {
            None
        } else {
            Some(self.buscar_por_tras(&faltam)?)
        };
        Ok(Achada::Lista(lista, resto))
    }

    fn buscar_por_tras(&self, termos: &[&str]) -> Result<Resto, Erro> {
        let fixos = [
            "--ignore-config",
            "--no-warnings",
            "--flat-playlist",
            "-j",
            "-i",
            "--",
        ];
        let mut args: Vec<_> = fixos.map(str::to_owned).into();
        args.extend(termos.iter().map(|t| format!("ytsearch1:{t}")));
        Ok(Resto {
            programa: self.ligar(false, &args, Duration::from_secs(5 * 60))?,
            achadas: 0,
            de: termos.len(),
        })
    }
}

/// As outras músicas de uma lista do Spotify, uma leva de cada vez. Largá-lo para a busca.
pub struct Resto {
    programa: Programa,
    pub achadas: usize,
    pub de: usize,
}

impl Resto {
    /// A próxima leva, que pode vir vazia, ou `None` no fim.
    pub fn mais(&mut self) -> Option<Vec<MusicaAchada>> {
        let mut leva = Vec::new();
        let ate = Instant::now() + ENTRE_LEVAS;
        while leva.len() < LEVA {
            match self.programa.linha_ate(ate) {
                Ok(Some(linha)) => {
                    let json = ler_json(&linha).unwrap_or_default();
                    leva.extend(leitura::musica(&json, "spotify").ok());
                }
                Ok(None) if leva.is_empty() => return None,
                Err(_) if leva.is_empty() && self.programa.passou_da_hora() => return None,
                Ok(None) | Err(_) => break,
            }
        }
        self.achadas += leva.len();
        Some(leva)
    }
}

fn ler_json(linha: &str) -> Result<Value, Erro> {
    serde_json::from_str(linha).map_err(|_| Erro::Outro("o yt-dlp respondeu outra coisa".into()))
}

/// Acha e baixa numa ida só, e conta que música é antes de baixar.
fn para_baixar(alvo: &str) -> [String; 13] {
    [
        "--ignore-config",
        "--no-warnings",
        "--no-playlist",
        "--quiet",
        "-f",
        "bestaudio[ext=webm]/bestaudio[ext=m4a]/bestaudio",
        "--print",
        "before_dl:%()j",
        "--no-simulate",
        "-o",
        "%(id)s.%(ext)s",
        "--",
        alvo,
    ]
    .map(str::to_owned)
}

/// Para o registro de erros do app, que escuta este nome.
pub(crate) fn anotar(texto: &str) {
    #[cfg(test)]
    println!("{texto}");
    log::info!(target: "música", "{texto}");
}

fn endereco(id: &str) -> String {
    format!("https://www.youtube.com/watch?v={id}")
}

fn pagina(url: &str, nao_deu: &str) -> Result<String, Erro> {
    let bytes = programa::baixar(url, Duration::from_secs(15)).map_err(|e| {
        anotar(&format!("abrir a página do Spotify: {e}"));
        Erro::diga(nao_deu)
    })?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}
