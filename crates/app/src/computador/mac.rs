//! As perguntas ao macOS.

use nucleo::jogo::{AppDoSteam, Janela, apps_do_vdf};
use objc2::{AnyThread, rc::autoreleasepool};
use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSWorkspace};
use objc2_foundation::{NSDictionary, NSPoint, NSRect, NSSize, NSString};
use std::{collections::BTreeSet, path::PathBuf, process::Command, time::Duration};

pub const STEAM: &str = "steam_osx";

/// O caminho de cada programa aberto, um por linha.
fn abertos() -> String {
    let saida = Command::new("/bin/ps").args(["-axo", "comm="]).output();
    let saida = saida.map(|s| s.stdout).unwrap_or_default();
    String::from_utf8_lossy(&saida).into_owned()
}

pub fn programas() -> BTreeSet<String> {
    let nome = |linha: &str| Some(linha.trim().rsplit('/').next()?.to_lowercase());
    abertos().lines().filter_map(nome).collect()
}

/// Os títulos das janelas pedem a permissão de gravar a tela, e não vale pedi-la por isto: aqui são
/// os aplicativos abertos, pelo nome.
pub fn janelas() -> Vec<Janela> {
    let app = |(i, linha): (usize, &str)| {
        let (antes, depois) = linha.split_once(".app/Contents/MacOS/")?;
        let de_fora = !antes.starts_with("/System/") && !antes.contains(".app/");
        (de_fora && !depois.contains('/')).then(|| Janela {
            id: i as isize,
            exe: depois.trim().to_lowercase(),
            titulo: antes.rsplit('/').next().unwrap_or(antes).to_owned(),
        })
    };
    abertos().lines().enumerate().filter_map(app).collect()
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

/// O ícone do aplicativo em que o programa mora, como o Finder o mostra.
pub fn icone(exe: &str) -> Option<image::RgbaImage> {
    const LADO: f64 = 64.;
    let app = aplicativo_de(&abertos(), exe)?;
    autoreleasepool(|_| {
        let imagem = NSWorkspace::sharedWorkspace().iconForFile(&NSString::from_str(&app));
        let mut onde = NSRect::new(NSPoint::ZERO, NSSize::new(LADO, LADO));
        // SAFETY: o retângulo vale durante a chamada, e os outros dois podem faltar.
        let imagem =
            unsafe { imagem.CGImageForProposedRect_context_hints(&raw mut onde, None, None) }?;
        let imagem = NSBitmapImageRep::initWithCGImage(NSBitmapImageRep::alloc(), &imagem);
        // SAFETY: sem propriedade nenhuma, não há tipo a errar.
        let png = unsafe {
            imagem.representationUsingType_properties(
                NSBitmapImageFileType::PNG,
                &NSDictionary::new(),
            )
        }?;
        Some(image::load_from_memory(&png.to_vec()).ok()?.into_rgba8())
    })
}

/// De `/Applications/Um Jogo.app/Contents/MacOS/jogo`, o `/Applications/Um Jogo.app`.
fn aplicativo_de(abertos: &str, exe: &str) -> Option<String> {
    abertos.lines().find_map(|linha| {
        let (app, programa) = linha.trim().split_once(".app/Contents/MacOS/")?;
        (programa.to_lowercase() == exe).then(|| format!("{app}.app"))
    })
}

pub fn icone_da_janela(_: isize) -> Option<image::RgbaImage> {
    None
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn acha_o_aplicativo_de_um_programa() {
        let abertos = "/sbin/launchd\n/Applications/Um Jogo.app/Contents/MacOS/UmJogo\n";
        let app = aplicativo_de(abertos, "umjogo");
        assert_eq!(app.as_deref(), Some("/Applications/Um Jogo.app"));
        assert_eq!(aplicativo_de(abertos, "launchd"), None);
    }

    /// O Finder está sempre aberto, e tem ícone.
    #[test]
    #[ignore = "precisa de uma sessão gráfica"]
    fn o_icone_do_mac_vira_imagem() {
        let icone = icone("finder").expect("sem ícone");
        println!("{}x{}", icone.width(), icone.height());
        assert!(icone.width() >= 64);
        assert!(icone.pixels().any(|p| p.0[3] == 255 && p.0[2] > p.0[0]));
    }
}
