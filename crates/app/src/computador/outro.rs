//! No Linux ainda não se pergunta nada: ninguém aparece jogando nem fica ausente sozinho.

use nucleo::jogo::{AppDoSteam, Janela};
use std::{collections::BTreeSet, path::PathBuf, time::Duration};

pub const STEAM: &str = "steam";

pub fn programas() -> BTreeSet<String> {
    BTreeSet::new()
}

pub fn janelas() -> Vec<Janela> {
    Vec::new()
}

pub fn apps_do_steam() -> Vec<AppDoSteam> {
    Vec::new()
}

pub fn pasta_do_steam() -> Option<PathBuf> {
    None
}

pub fn parado_ha() -> Option<Duration> {
    None
}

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
