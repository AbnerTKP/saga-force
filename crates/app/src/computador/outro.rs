//! No Linux, como na Saga, ninguém aparece jogando. O resto se pergunta.

use nucleo::jogo::{AppDoSteam, Janela};
use std::{collections::BTreeSet, path::PathBuf};

mod parado;
pub use parado::parado_ha;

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

pub fn icone(_: &str) -> Option<image::RgbaImage> {
    None
}

pub fn icone_da_janela(_: isize) -> Option<image::RgbaImage> {
    None
}
