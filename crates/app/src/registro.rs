//! O registro de erros: o que deu errado, num arquivo que se pode mandar para quem vai ajudar.

use crate::ajustes::pasta;
use std::{
    fs::{File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::PathBuf,
    sync::{
        OnceLock,
        atomic::{AtomicU32, Ordering},
    },
};

/// Passou disto, o arquivo velho sai do caminho e começa outro.
const TETO: u64 = 512 * 1024;
/// O que o servidor aceita num relato.
const DO_RELATO: usize = 60_000;

static ONDE: OnceLock<PathBuf> = OnceLock::new();

/// Começa a anotar, inclusive o que quebrar sem ninguém tratar.
pub fn ligar() {
    let ensaio = crate::sistema::ensaio().map(|p| p.join("dados"));
    if let Some(pasta) = ensaio.or_else(pasta) {
        let _ = std::fs::create_dir_all(&pasta);
        let _ = ONDE.set(pasta.join("registro.txt"));
    }
    let antes = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        anotar("quebrou", &info.to_string());
        antes(info);
    }));
    let _ = log::set_logger(&DO_DESENHO);
    log::set_max_level(log::LevelFilter::Info);
    anotar("abriu", crate::VERSAO);
}

/// O que o desenho da tela diz da placa de vídeo, e a call e o bot de música do que se passou neles. Sem
/// isto, uma janela preta, uma voz que não chega ou uma música pulada não contaria por quê.
struct DoDesenho {
    quantos: AtomicU32,
}

static DO_DESENHO: DoDesenho = DoDesenho {
    quantos: AtomicU32::new(0),
};

/// Um desenho que falha se queixa a cada quadro.
const DO_DESENHO_POR_VEZ: u32 = 60;

impl log::Log for DoDesenho {
    /// Só o desenho: o que a rede e a call dizem pode levar um crachá no meio.
    fn enabled(&self, o_que: &log::Metadata) -> bool {
        let de = o_que.target();
        let desenho = ["gpui", "wgpu", "naga"].iter().any(|d| de.starts_with(d));
        let escolha_da_placa = de.ends_with("::wgpu_context");
        nosso(o_que) || desenho && (o_que.level() <= log::Level::Warn || escolha_da_placa)
    }

    fn log(&self, o_que: &log::Record) {
        // A call e o bot já escolhem o que anotam: quem se repete é o desenho.
        if self.enabled(o_que.metadata())
            && (nosso(o_que.metadata())
                || self.quantos.fetch_add(1, Ordering::Relaxed) < DO_DESENHO_POR_VEZ)
        {
            anotar(o_que.target(), &o_que.args().to_string());
        }
    }

    fn flush(&self) {}
}

/// O diário da nossa call e o do bot de música. O do LiveKit tem outro nome, e não entra.
fn nosso(o_que: &log::Metadata) -> bool {
    matches!(o_que.target(), "call" | "música")
}

/// O erro de uma conexão pode trazer o endereço inteiro, e nele o crachá de quem entrava.
fn sem_cracha(texto: &str) -> String {
    let mut limpo = String::new();
    let mut resto = texto;
    loop {
        let depois_de = resto.find("token=").map(|i| i + "token=".len());
        let Some(i) = resto.find("eyJ").into_iter().chain(depois_de).min() else {
            break;
        };
        let dele = |c: char| c.is_ascii_alphanumeric() || "._-%".contains(c);
        let fim = resto[i..].find(|c| !dele(c)).map_or(resto.len(), |n| i + n);
        limpo.push_str(&resto[..i]);
        limpo.push_str("[crachá]");
        resto = &resto[fim..];
    }
    limpo + resto
}

/// Nunca com senha nem sessão: quem chama só passa o texto do erro.
pub fn anotar(onde: &str, texto: &str) {
    let Some(caminho) = ONDE.get() else { return };
    if std::fs::metadata(caminho).is_ok_and(|m| m.len() > TETO) {
        let _ = std::fs::rename(caminho, caminho.with_extension("antigo.txt"));
    }
    let agora = nucleo::tempo::agora();
    let (data, hora) = (nucleo::tempo::data(agora), nucleo::tempo::hora(agora));
    let linha = format!(
        "{data} {hora} [{onde}] {}\n",
        sem_cracha(texto).replace('\n', " ")
    );
    let arquivo = OpenOptions::new().create(true).append(true).open(caminho);
    if let Ok(mut arquivo) = arquivo {
        let _ = arquivo.write_all(linha.as_bytes());
    }
}

/// O fim do registro, que é o que interessa e cabe num relato.
pub fn ler() -> String {
    ONDE.get().and_then(fim_de).unwrap_or_default()
}

fn fim_de(caminho: &PathBuf) -> Option<String> {
    let mut arquivo = File::open(caminho).ok()?;
    let sobra = arquivo
        .metadata()
        .ok()?
        .len()
        .saturating_sub(DO_RELATO as u64);
    arquivo.seek(SeekFrom::Start(sobra)).ok()?;
    let mut bytes = Vec::new();
    arquivo.read_to_end(&mut bytes).ok()?;
    let texto = String::from_utf8_lossy(&bytes);
    // Cortado no meio, a primeira linha não diz nada.
    let inteiro = sobra == 0;
    let comeco = texto.find('\n').filter(|_| !inteiro).map_or(0, |n| n + 1);
    Some(texto[comeco..].to_owned())
}

pub fn caminho() -> Option<&'static PathBuf> {
    ONDE.get()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn do_que_os_outros_dizem_so_o_desenho_entra() {
        use log::Log;
        let entra = |de, nivel| {
            let o_que = log::Metadata::builder().target(de).level(nivel).build();
            DO_DESENHO.enabled(&o_que)
        };
        assert!(entra(
            "gpui_renderer_wgpu::wgpu_renderer",
            log::Level::Error
        ));
        assert!(entra("gpui_renderer_wgpu::wgpu_context", log::Level::Info));
        assert!(!entra("gpui::window", log::Level::Info));
        assert!(!entra("livekit::room", log::Level::Error));
        assert!(entra("call", log::Level::Info));
        assert!(entra("música", log::Level::Info));
        assert!(!entra("call::ator", log::Level::Error));
        assert!(!entra("reqwest::connect", log::Level::Warn));
    }

    #[test]
    fn o_cracha_nunca_vai_para_o_registro() {
        let erro = "ws://a/rtc?access_token=eyJhbGci.eyJzdWIi.x-Y_z&sdk=rust: recusou";
        let limpo = "ws://a/rtc?access_token=[crachá]&sdk=rust: recusou";
        assert_eq!(sem_cracha(erro), limpo);
        assert_eq!(sem_cracha("Bearer eyJa.b.c"), "Bearer [crachá]");
        assert_eq!(
            sem_cracha("token=&x token=ab"),
            "token=[crachá]&x token=[crachá]"
        );
        assert_eq!(sem_cracha("não há conexão"), "não há conexão");
    }

    #[test]
    fn do_registro_grande_fica_o_fim_em_linhas_inteiras() {
        let caminho = std::env::temp_dir().join(format!("saga-registro-{}", std::process::id()));
        let linhas: String = (0..9000).map(|i| format!("linha {i}\n")).collect();
        std::fs::write(&caminho, &linhas).unwrap();
        let fim = fim_de(&caminho).unwrap();
        assert!(fim.starts_with("linha ") && fim.ends_with("linha 8999\n"));
        assert!(fim.len() <= DO_RELATO && linhas.ends_with(&fim));
        std::fs::write(&caminho, "uma só\n").unwrap();
        assert_eq!(fim_de(&caminho).unwrap(), "uma só\n");
        std::fs::remove_file(caminho).unwrap();
    }
}
