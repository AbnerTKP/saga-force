//! O `yt-dlp`: baixado na primeira música, trocado quando sai outro, e rodado sem janela. Não vem
//! no instalador porque o YouTube o quebra quase todo mês, e cada quebra pediria uma versão nova do
//! app inteiro.

use crate::{Erro, anotar};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex, MutexGuard, PoisonError, Weak, mpsc},
    thread::JoinHandle,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const CONFERIR_A_CADA: u64 = 3 * 24 * 60 * 60;
const ONDE: &str = "https://github.com/yt-dlp/yt-dlp/releases";
/// O pacote tem uns 20 MB.
const MAIOR: u64 = 200 * 1024 * 1024;

/// O pacote em pasta, e não o de arquivo único, que se desempacota de novo a cada música.
const PACOTE: &str = if cfg!(windows) {
    if cfg!(target_arch = "aarch64") {
        "yt-dlp_win_arm64.zip"
    } else {
        "yt-dlp_win.zip"
    }
} else if cfg!(target_os = "macos") {
    "yt-dlp_macos.zip"
} else if cfg!(target_arch = "aarch64") {
    "yt-dlp_linux_aarch64.zip"
} else {
    "yt-dlp_linux.zip"
};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Instalado {
    versao: String,
    nome: String,
    /// Segundos desde 1970.
    conferido_em: u64,
}

fn agora() -> u64 {
    let desde = SystemTime::now().duration_since(UNIX_EPOCH);
    desde.unwrap_or_default().as_secs()
}

/// A versão vira nome de pasta.
fn versao_valida(versao: &str) -> bool {
    let vale = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_');
    (1..=40).contains(&versao.len()) && versao.chars().all(vale) && !versao.contains("..")
}

/// Onde o `yt-dlp` mora neste computador.
pub(crate) struct Instalacao {
    pasta: PathBuf,
    /// Instala um por vez: dois `/tocar` juntos não podem baixar dois.
    vez: Mutex<()>,
    /// Quanto já veio do programa, em centésimos, até ele ficar pronto.
    veio: Mutex<Option<u8>>,
}

impl Instalacao {
    pub(crate) fn em(pasta: PathBuf) -> Self {
        Self {
            pasta,
            vez: Mutex::new(()),
            veio: Mutex::new(None),
        }
    }

    fn lembrete(&self) -> PathBuf {
        self.pasta.join("estado.json")
    }

    fn binario(&self, i: &Instalado) -> PathBuf {
        self.pasta.join(&i.versao).join(&i.nome)
    }

    fn atual(&self) -> Option<Instalado> {
        let lido: Instalado = serde_json::from_slice(&fs::read(self.lembrete()).ok()?).ok()?;
        let inteiro = versao_valida(&lido.versao) && versao_valida(&lido.nome);
        (inteiro && self.binario(&lido).is_file()).then_some(lido)
    }

    fn lembrar(&self, i: &Instalado) -> Result<(), Erro> {
        let texto = serde_json::to_vec(i).map_err(|e| Erro::Outro(e.to_string()))?;
        fs::write(self.lembrete(), texto)?;
        Ok(())
    }

    pub(crate) fn tem(&self) -> bool {
        self.atual().is_some()
    }

    pub(crate) fn veio(&self) -> Option<u8> {
        *self.veio.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn vindo(&self, quanto: Option<u8>) {
        *self.veio.lock().unwrap_or_else(PoisonError::into_inner) = quanto;
    }

    /// O programa pronto para rodar. `forcar` confere já se há outro: é o que se faz quando ele
    /// falha, porque o conserto costuma ter saído horas antes.
    pub(crate) fn pronto(&self, forcar: bool) -> Result<PathBuf, Erro> {
        // O que se tem serve já: quem pediu a música não espera a versão nova, que vem por trás.
        if !forcar && let Some(atual) = self.atual() {
            return Ok(self.binario(&atual));
        }
        let _vez = self.vez.lock().unwrap_or_else(PoisonError::into_inner);
        // Outro pode ter acabado de instalá-lo enquanto este esperava a vez.
        match self.atual() {
            Some(atual) if !forcar => Ok(self.binario(&atual)),
            atual => self.conferir(atual.as_ref()),
        }
    }

    /// Deixa a versão mais nova aqui, se há dias que não se olha.
    pub(crate) fn renovar(&self) -> Result<(), Erro> {
        let Ok(_vez) = self.vez.try_lock() else {
            return Ok(());
        };
        let atual = self.atual();
        let em_dia = |a: &Instalado| agora().saturating_sub(a.conferido_em) <= CONFERIR_A_CADA;
        if !atual.as_ref().is_some_and(em_dia) {
            self.conferir(atual.as_ref())?;
        }
        Ok(())
    }

    fn conferir(&self, atual: Option<&Instalado>) -> Result<PathBuf, Erro> {
        fs::create_dir_all(&self.pasta)?;
        let versao = ultima_versao()?;
        let novo = match atual {
            Some(atual) if atual.versao == versao => Instalado {
                conferido_em: agora(),
                ..atual.clone()
            },
            _ => self.instalar(versao)?,
        };
        self.lembrar(&novo)?;
        Ok(self.binario(&novo))
    }

    fn instalar(&self, versao: String) -> Result<Instalado, Erro> {
        self.vindo(Some(0));
        let instalado = self.baixar_e_abrir(versao);
        self.vindo(None);
        instalado
    }

    fn baixar_e_abrir(&self, versao: String) -> Result<Instalado, Erro> {
        anotar(&format!("baixando o yt-dlp {versao}"));
        let onde = format!("{ONDE}/download/{versao}");
        let conta = |quanto| self.vindo(Some(quanto));
        let pacote = baixar_contando(&format!("{onde}/{PACOTE}"), Duration::from_secs(300), conta)?;
        let somas = baixar(&format!("{onde}/SHA2-256SUMS"), Duration::from_secs(30))?;
        if !confere(&pacote, &String::from_utf8_lossy(&somas), PACOTE) {
            return Err(Erro::Outro(format!(
                "o yt-dlp baixado não confere com a soma publicada ({PACOTE})"
            )));
        }
        let destino = self.pasta.join(&versao);
        let _ = fs::remove_dir_all(&destino);
        fs::create_dir_all(&destino)?;
        let zip = self.pasta.join(format!("{versao}.zip"));
        fs::write(&zip, pacote)?;
        let abriu = abrir_pacote(&self.pasta, &versao);
        let _ = fs::remove_file(&zip);
        abriu?;
        let dentro = fs::read_dir(&destino)?.filter_map(Result::ok);
        let mut dentro = dentro.filter(|e| e.path().is_file());
        let nome = dentro.find_map(|e| {
            let nome = e.file_name().into_string().ok()?;
            nome.starts_with("yt-dlp").then_some(nome)
        });
        let nome =
            nome.ok_or_else(|| Erro::Outro("o pacote do yt-dlp veio sem o programa".into()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(destino.join(&nome), fs::Permissions::from_mode(0o755))?;
        }
        anotar(&format!("yt-dlp {versao} instalado"));
        Ok(Instalado {
            versao,
            nome,
            conferido_em: agora(),
        })
    }

    /// Só na abertura do app, quando ninguém está usando uma versão velha.
    pub(crate) fn limpar_velhas(&self) {
        let (Some(atual), Ok(todas)) = (self.atual(), fs::read_dir(&self.pasta)) else {
            return;
        };
        for velha in todas.filter_map(Result::ok) {
            if velha.path().is_dir() && velha.file_name() != *atual.versao {
                let _ = fs::remove_dir_all(velha.path());
            }
        }
    }
}

/// Se o que se baixou é o que o projeto publicou, pela lista de somas dele.
fn confere(pacote: &[u8], somas: &str, nome: &str) -> bool {
    let mut linhas = somas.lines().map(str::split_whitespace);
    let esperada = linhas.find_map(|mut l| {
        let soma = l.next()?;
        (l.next()? == nome).then_some(soma)
    });
    let soma: String = Sha256::digest(pacote)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    esperada.is_some_and(|e| e.eq_ignore_ascii_case(&soma))
}

/// O `tar` do Linux não abre zip, e nem todo Linux traz o `unzip`.
#[cfg(target_os = "linux")]
fn abrir_pacote(pasta: &Path, versao: &str) -> Result<(), Erro> {
    let zip = fs::File::open(pasta.join(format!("{versao}.zip")))?;
    zip::ZipArchive::new(zip)
        .and_then(|mut zip| zip.extract(pasta.join(versao)))
        .map_err(|erro| Erro::Outro(format!("abrir o pacote do yt-dlp: {erro}")))
}

/// O Windows 10 e o 11 trazem um `tar` que abre zip, e o Mac também. O do Windows não entende um caminho com
/// letra de outro alfabeto: ele roda dentro da pasta, e só ouve o nome da versão.
#[cfg(not(target_os = "linux"))]
fn abrir_pacote(pasta: &Path, versao: &str) -> Result<(), Erro> {
    let tar = match std::env::var_os("SystemRoot") {
        Some(raiz) if cfg!(windows) => PathBuf::from(raiz).join("System32").join("tar.exe"),
        _ => "tar".into(),
    };
    let mut comando = Command::new(tar);
    sem_janela(&mut comando);
    comando.current_dir(pasta);
    comando.args(["-xf", &format!("{versao}.zip"), "-C", versao]);
    let saida = comando.output()?;
    if saida.status.success() {
        return Ok(());
    }
    let motivo = String::from_utf8_lossy(&saida.stderr).trim().to_owned();
    Err(Erro::Outro(format!("abrir o pacote do yt-dlp: {motivo}")))
}

/// Sem saber a versão, o primeiro `/tocar` de um computador não tem o que baixar: são dois caminhos.
fn ultima_versao() -> Result<String, Erro> {
    pela_pagina().or_else(|erro| {
        anotar(&format!("{erro}; perguntando à API"));
        pela_api().map_err(|da_api| Erro::Outro(format!("{erro}; a API: {da_api}")))
    })
}

/// Aceita poucas perguntas por hora de cada casa, e por isso fica de reserva.
fn pela_api() -> Result<String, Erro> {
    let url = "https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest";
    versao_da_api(&baixar(url, Duration::from_secs(15))?)
}

fn versao_da_api(resposta: &[u8]) -> Result<String, Erro> {
    let lida: serde_json::Value = serde_json::from_slice(resposta).unwrap_or_default();
    let versao = lida["tag_name"].as_str().filter(|v| versao_valida(v));
    versao
        .map(str::to_owned)
        .ok_or_else(|| Erro::Outro("resposta sem a versão".into()))
}

/// Pelo endereço para onde a página da última versão manda.
fn pela_pagina() -> Result<String, Erro> {
    let agente: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .max_redirects(0)
        .max_redirects_will_error(false)
        .http_status_as_error(false)
        .build()
        .into();
    let resposta = agente.get(format!("{ONDE}/latest")).call();
    let resposta = resposta.map_err(|e| Erro::Outro(e.to_string()))?;
    let para = resposta.headers().get("location");
    let para = para.and_then(|p| p.to_str().ok()).unwrap_or_default();
    let versao = para.split_once("/releases/tag/").map(|(_, v)| v);
    let versao = versao.filter(|v| versao_valida(v));
    versao.map(str::to_owned).ok_or_else(|| {
        let codigo = resposta.status().as_u16();
        Erro::Outro(format!(
            "o GitHub não disse qual é a última versão do yt-dlp ({codigo})"
        ))
    })
}

pub(crate) fn baixar(url: &str, prazo: Duration) -> Result<Vec<u8>, Erro> {
    baixar_contando(url, prazo, |_| {})
}

/// Baixa dizendo, de 0 a 100, quanto já veio.
fn baixar_contando(url: &str, prazo: Duration, conta: impl Fn(u8)) -> Result<Vec<u8>, Erro> {
    let agente: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(prazo))
        .build()
        .into();
    let erro = |e: ureq::Error| Erro::Outro(e.to_string());
    let mut resposta = agente.get(url).call().map_err(erro)?;
    let inteiro = resposta.body().content_length().unwrap_or_default();
    let mut corpo = resposta.body_mut().with_config().limit(MAIOR).reader();
    let (mut tudo, mut pedaco) = (Vec::new(), vec![0; 64 * 1024]);
    loop {
        let veio = corpo.read(&mut pedaco)?;
        if veio == 0 {
            return Ok(tudo);
        }
        tudo.extend_from_slice(&pedaco[..veio]);
        if let Some(quanto) = (tudo.len() as u64 * 100).checked_div(inteiro) {
            conta(quanto.min(100) as u8);
        }
    }
}

fn sem_janela(comando: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        comando.creation_flags(CREATE_NO_WINDOW);
    }
    comando.stdin(Stdio::null());
}

/// Os programas que estão rodando, para acabarem junto com o app.
#[derive(Default)]
pub(crate) struct Rodando(Mutex<Filhos>);

#[derive(Default)]
struct Filhos {
    todos: Vec<Weak<Mutex<Child>>>,
    fechou: bool,
}

impl Rodando {
    fn filhos(&self) -> MutexGuard<'_, Filhos> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Mata os que há, e não deixa começar outro.
    pub(crate) fn matar(&self) {
        let mut filhos = self.filhos();
        filhos.fechou = true;
        for filho in filhos.todos.drain(..).filter_map(|f| f.upgrade()) {
            let _ = filho.lock().unwrap_or_else(PoisonError::into_inner).kill();
        }
    }

    pub(crate) fn fechou(&self) -> bool {
        self.filhos().fechou
    }
}

/// Um programa rodando, lido linha a linha. Largá-lo o mata.
pub(crate) struct Programa {
    filho: Arc<Mutex<Child>>,
    linhas: mpsc::Receiver<String>,
    falha: Option<JoinHandle<String>>,
    ate: Instant,
}

pub(crate) struct Demorou;

impl Programa {
    pub(crate) fn ligar(
        binario: &Path,
        argumentos: &[String],
        pasta: &Path,
        prazo: Duration,
        rodando: &Rodando,
    ) -> Result<Self, Erro> {
        let mut comando = Command::new(binario);
        sem_janela(&mut comando);
        comando
            .args(argumentos)
            .current_dir(pasta)
            // Senão os títulos com acento viriam na tabela de letras do Windows.
            .env("PYTHONIOENCODING", "utf-8")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // A lista fica presa enquanto ele nasce: o app que fecha nesse instante também o mata.
        let mut filhos = rodando.filhos();
        if filhos.fechou {
            return Err(Erro::Outro("o app está fechando".into()));
        }
        let mut filho = comando.spawn()?;
        let (saida, falha) = (filho.stdout.take(), filho.stderr.take());
        let (manda, linhas) = mpsc::channel();
        std::thread::spawn(move || {
            let Some(saida) = saida else { return };
            for linha in BufReader::new(saida).split(b'\n').map_while(Result::ok) {
                let linha = String::from_utf8_lossy(&linha).trim().to_owned();
                if manda.send(linha).is_err() {
                    break;
                }
            }
        });
        let falha = std::thread::spawn(move || {
            let mut tudo = Vec::new();
            if let Some(mut falha) = falha {
                let _ = falha.read_to_end(&mut tudo);
            }
            String::from_utf8_lossy(&tudo).into_owned()
        });
        let filho = Arc::new(Mutex::new(filho));
        filhos.todos.retain(|f| f.strong_count() > 0);
        filhos.todos.push(Arc::downgrade(&filho));
        drop(filhos);
        Ok(Self {
            filho,
            linhas,
            falha: Some(falha),
            ate: Instant::now() + prazo,
        })
    }

    /// A próxima linha até tal hora. `Ok(None)` é o fim da saída.
    pub(crate) fn linha_ate(&self, ate: Instant) -> Result<Option<String>, Demorou> {
        let falta = ate.min(self.ate).saturating_duration_since(Instant::now());
        match self.linhas.recv_timeout(falta) {
            Ok(linha) => Ok(Some(linha)),
            Err(mpsc::RecvTimeoutError::Disconnected) => Ok(None),
            Err(mpsc::RecvTimeoutError::Timeout) => Err(Demorou),
        }
    }

    pub(crate) fn linha(&self) -> Result<Option<String>, Erro> {
        self.linha_ate(self.ate)
            .map_err(|Demorou| Erro::Outro("o yt-dlp demorou demais".into()))
    }

    pub(crate) fn passou_da_hora(&self) -> bool {
        Instant::now() >= self.ate
    }

    /// Espera acabar, e diz por que não deu se não deu.
    pub(crate) fn fim(mut self) -> Result<(), Erro> {
        while self.linha()?.is_some() {}
        let falha = self.falha.take().and_then(|f| f.join().ok());
        let mut filho = self.filho.lock().unwrap_or_else(PoisonError::into_inner);
        let acabou = filho.wait()?;
        drop(filho);
        if acabou.success() {
            return Ok(());
        }
        let falha = falha.unwrap_or_default();
        let linhas: Vec<_> = falha.lines().filter(|l| !l.trim().is_empty()).collect();
        let ultimas = linhas[linhas.len().saturating_sub(2)..].join(" | ");
        Err(Erro::Outro(if ultimas.is_empty() {
            format!("o yt-dlp acabou com {acabou}")
        } else {
            ultimas
        }))
    }
}

impl Drop for Programa {
    fn drop(&mut self) {
        let mut filho = self.filho.lock().unwrap_or_else(PoisonError::into_inner);
        if matches!(filho.try_wait(), Ok(None)) {
            let _ = filho.kill();
            let _ = filho.wait();
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_versao_vira_pasta_so_se_for_versao() {
        assert!(versao_valida("2026.11.30"));
        for ruim in ["", "../fora", "a/b", "a\\b", "1..2"] {
            assert!(!versao_valida(ruim), "{ruim}");
        }
    }

    #[test]
    fn a_api_diz_a_versao_e_resposta_estranha_nao_vira_pasta() {
        let diz = |r: &str| versao_da_api(r.as_bytes()).ok();
        let certa = diz(r#"{"tag_name": "2026.12.12", "name": "yt-dlp"}"#);
        assert_eq!(certa.as_deref(), Some("2026.12.12"));
        for ruim in [
            "",
            "<html>",
            "{}",
            r#"{"tag_name": "../.."}"#,
            r#"{"tag_name": 3}"#,
        ] {
            assert_eq!(diz(ruim), None, "{ruim}");
        }
    }

    #[test]
    #[ignore = "pergunta ao GitHub"]
    fn os_dois_caminhos_dizem_a_mesma_versao() {
        assert_eq!(pela_pagina().unwrap(), pela_api().unwrap());
    }

    #[test]
    fn o_download_conta_quanto_ja_veio() {
        use std::io::Write;
        const PEDACO: usize = 100_000;
        let ouve = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let onde = format!("http://{}/pacote", ouve.local_addr().unwrap());
        let manda = std::thread::spawn(move || {
            let (mut quem, _) = ouve.accept().unwrap();
            let _ = quem.read(&mut [0; 4096]);
            let inteiro = 4 * PEDACO;
            write!(quem, "HTTP/1.1 200 OK\r\nContent-Length: {inteiro}\r\n\r\n").unwrap();
            for _ in 0..4 {
                quem.write_all(&[7; PEDACO]).unwrap();
                quem.flush().unwrap();
                std::thread::sleep(Duration::from_millis(60));
            }
        });
        let visto = Mutex::new(Vec::new());
        let conta = |q| visto.lock().unwrap().push(q);
        let tudo = baixar_contando(&onde, Duration::from_secs(10), conta).unwrap();
        manda.join().unwrap();
        let visto = visto.into_inner().unwrap();
        assert_eq!(tudo.len(), 4 * PEDACO);
        assert!(visto.is_sorted() && visto.last() == Some(&100), "{visto:?}");
        assert!(visto.iter().any(|q| (1..100).contains(q)), "{visto:?}");
    }

    #[test]
    fn a_musica_nao_espera_a_versao_nova() {
        let raiz = std::env::temp_dir().join(format!("saga-musica-velha-{}", std::process::id()));
        let este = Instalacao::em(raiz.clone());
        let velha = Instalado {
            versao: "2026.01.01".into(),
            nome: "yt-dlp.exe".into(),
            conferido_em: 1,
        };
        fs::create_dir_all(raiz.join(&velha.versao)).unwrap();
        fs::write(este.binario(&velha), "").unwrap();
        este.lembrar(&velha).unwrap();
        // Nem enquanto a nova está vindo.
        let vindo = este.vez.lock().unwrap();
        let pronto = este.pronto(false).unwrap();
        drop(vindo);
        assert_eq!(pronto, este.binario(&velha));
        assert_eq!(
            este.atual().unwrap().conferido_em,
            1,
            "foi ver a nova na hora da música"
        );
        let _ = fs::remove_dir_all(raiz);
    }

    /// O nome da pessoa no Windows vira pasta, e ele tem espaço e acento.
    #[test]
    fn o_pacote_abre_numa_pasta_com_espaco_e_acento() {
        // Comprimido e com uma pasta dentro, como o de verdade.
        const ZIP: &[u8] = b"\
            PK\x03\x04\x14\0\0\0\x08\0\0\0\x95]k\xbc\xd2\x97\x04\0\0\0\x02\0\0\0\x0a\
            \0\0\0yt-dlp.exe\xcb\xcf\x04\0\
            PK\x03\x04\x14\0\0\0\x08\0\0\0\x95]\xd9i\xf0\x13\x06\0\0\0\x14\0\0\0\x12\
            \0\0\0_internal/base.txt\xcb\xcf\xcc\xc7\x80\0\
            PK\x01\x02\x14\0\x14\0\0\0\x08\0\0\0\x95]k\xbc\xd2\x97\x04\0\0\0\x02\0\0\0\x0a\
            \0\0\0\0\0\0\0\0\0\0\0\x80\x01\0\0\0\0yt-dlp.exe\
            PK\x01\x02\x14\0\x14\0\0\0\x08\0\0\0\x95]\xd9i\xf0\x13\x06\0\0\0\x14\0\0\0\x12\
            \0\0\0\0\0\0\0\0\0\0\0\x80\x01,\0\0\0_internal/base.txt\
            PK\x05\x06\0\0\0\0\x02\0\x02\0x\0\0\0b\0\0\0\0\0";
        let mut falhou = Vec::new();
        for nome in ["Ana Maria", "João", "Łukasz 日本"] {
            let raiz = format!("saga-musica-{nome}-{}", std::process::id());
            let raiz = std::env::temp_dir().join(raiz);
            fs::create_dir_all(raiz.join("2026.12.12")).unwrap();
            fs::write(raiz.join("2026.12.12.zip"), ZIP).unwrap();
            let abriu = abrir_pacote(&raiz, "2026.12.12");
            let dentro = fs::read(raiz.join("2026.12.12/yt-dlp.exe")).unwrap_or_default();
            let na_pasta = fs::read(raiz.join("2026.12.12/_internal/base.txt")).unwrap_or_default();
            let _ = fs::remove_dir_all(&raiz);
            if dentro != b"oi" || na_pasta != b"oi".repeat(10) {
                falhou.push(format!("{nome}: {abriu:?}"));
            }
        }
        assert!(falhou.is_empty(), "{falhou:#?}");
    }

    #[test]
    #[ignore = "fala com o GitHub"]
    fn o_github_diz_a_versao_e_as_somas() {
        let versao = ultima_versao().unwrap();
        let somas = format!("{ONDE}/download/{versao}/SHA2-256SUMS");
        let somas = baixar(&somas, Duration::from_secs(30)).unwrap();
        println!("{versao}");
        let tem = |nome: &str| {
            String::from_utf8_lossy(&somas)
                .lines()
                .any(|l| l.ends_with(nome))
        };
        assert!(tem(PACOTE), "sem {PACOTE}");
    }

    #[test]
    fn a_soma_publicada_e_conferida() {
        // SHA-256 de "abc".
        let soma = "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD";
        let somas = format!("{}  outro.zip\n{soma}  este.zip\n", "0".repeat(64));
        assert!(confere(b"abc", &somas, "este.zip"));
        assert!(!confere(b"abd", &somas, "este.zip"));
        assert!(!confere(b"abc", &somas, "outro.zip"));
        assert!(!confere(b"abc", &somas, "falta.zip"));
    }
}
