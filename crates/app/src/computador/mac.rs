//! As perguntas ao macOS.

use nucleo::jogo::{AppDoSteam, Janela, apps_do_vdf};
use std::{collections::BTreeSet, path::PathBuf, process::Command, time::Duration};

pub const STEAM: &str = "steam_osx";

pub fn programas() -> BTreeSet<String> {
    let saida = Command::new("/bin/ps").args(["-axo", "comm="]).output();
    let saida = saida.map(|s| s.stdout).unwrap_or_default();
    let nome = |linha: &str| Some(linha.trim().rsplit('/').next()?.to_lowercase());
    let texto = String::from_utf8_lossy(&saida);
    texto.lines().filter_map(nome).collect()
}

/// Os títulos das janelas pedem a permissão de gravar a tela, e não vale pedi-la por isto: aqui são
/// os aplicativos abertos, pelo nome.
pub fn janelas() -> Vec<Janela> {
    let saida = Command::new("/bin/ps").args(["-axo", "comm="]).output();
    let saida = saida.map(|s| s.stdout).unwrap_or_default();
    let texto = String::from_utf8_lossy(&saida);
    let app = |(i, linha): (usize, &str)| {
        let (antes, depois) = linha.split_once(".app/Contents/MacOS/")?;
        let de_fora = !antes.starts_with("/System/") && !antes.contains(".app/");
        (de_fora && !depois.contains('/')).then(|| Janela {
            id: i as isize,
            exe: depois.trim().to_lowercase(),
            titulo: antes.rsplit('/').next().unwrap_or(antes).to_owned(),
        })
    };
    texto.lines().enumerate().filter_map(app).collect()
}

pub fn apps_do_steam() -> Vec<AppDoSteam> {
    let texto = pasta_do_steam().and_then(|p| std::fs::read_to_string(p.join("registry.vdf")).ok());
    apps_do_vdf(&texto.unwrap_or_default())
}

pub fn pasta_do_steam() -> Option<PathBuf> {
    let casa = PathBuf::from(std::env::var_os("HOME")?);
    Some(casa.join("Library/Application Support/Steam"))
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventSourceSecondsSinceLastEventType(estado: i32, tipo: u32) -> f64;
}

/// Há quanto tempo ninguém mexe no teclado nem no mouse.
pub fn parado_ha() -> Option<Duration> {
    /// O estado da sessão inteira, e qualquer tipo de entrada.
    const DA_SESSAO: i32 = 0;
    const QUALQUER: u32 = u32::MAX;
    // SAFETY: a função só lê dois números e devolve outro.
    let segundos = unsafe { CGEventSourceSecondsSinceLastEventType(DA_SESSAO, QUALQUER) };
    Duration::try_from_secs_f64(segundos).ok()
}

/// Ainda não: no Mac o desenho do programa fica com o ícone de controle.
pub fn icone(_: &str) -> Option<image::RgbaImage> {
    None
}

pub fn icone_da_janela(_: isize) -> Option<image::RgbaImage> {
    None
}

/// Ainda não: aqui a lista copiada de uma página cola como texto puro.
pub fn html_copiado() -> Option<String> {
    None
}
