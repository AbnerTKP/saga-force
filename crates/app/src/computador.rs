//! O que se pergunta ao sistema: os programas abertos, as janelas à vista, o Steam e há quanto
//! tempo ninguém mexe no computador. Nada disto sai daqui; quem decide o que conta é o `nucleo`.

#[cfg(target_os = "macos")]
#[path = "computador/mac.rs"]
mod este;
#[cfg(not(any(windows, target_os = "macos")))]
#[path = "computador/outro.rs"]
mod este;
#[cfg(windows)]
#[path = "computador/windows.rs"]
mod este;

#[cfg(not(windows))]
mod copiado;
#[cfg(not(windows))]
pub use copiado::html_copiado;
#[cfg(windows)]
pub use este::html_copiado;

use nucleo::jogo::{
    AjustesDoJogo, Jogo, Origem, bibliotecas_do_steam, icone_na_pasta, jogo_do_steam,
    jogo_dos_programas, nome_no_manifesto,
};
use std::{
    fs::read_to_string,
    path::{Path, PathBuf},
};

pub use este::{icone_da_janela, janelas, parado_ha};

/// O jogo aberto agora. O Steam diz na hora e sabe o nome certo, então vem antes.
pub fn jogo_aberto(ajustes: &AjustesDoJogo) -> Option<Jogo> {
    let programas = este::programas();
    // Fechado à força, o Steam deixa anotado que o jogo ainda roda.
    let no_steam = programas.contains(este::STEAM).then(|| do_steam(ajustes));
    no_steam
        .flatten()
        .or_else(|| jogo_dos_programas(&programas, &janelas(), ajustes))
}

/// O ícone do programa, num PNG pequeno. Só de um jogo que não é do Steam.
pub fn icone_do_programa(jogo: &Jogo) -> Option<Vec<u8>> {
    let exe = jogo.chave.strip_prefix("exe:")?;
    let icone = este::icone(exe)?;
    let icone = if icone.width() > 64 || icone.height() > 64 {
        image::imageops::thumbnail(&icone, 64, 64)
    } else {
        icone
    };
    let mut png = std::io::Cursor::new(Vec::new());
    icone.write_to(&mut png, image::ImageFormat::Png).ok()?;
    Some(png.into_inner())
}

fn do_steam(ajustes: &AjustesDoJogo) -> Option<Jogo> {
    let apps = este::apps_do_steam();
    let app = jogo_do_steam(&apps, ajustes)?;
    let pasta = este::pasta_do_steam();
    let nome = app.nome.clone();
    // Sem nome em lugar nenhum não há o que mostrar: "Jogando 892970" não diz nada a ninguém.
    let nome = nome.or_else(|| nome_no_disco(pasta.as_deref()?, app.id))?;
    Some(Jogo {
        chave: format!("steam:{}", app.id),
        nome,
        steam: Some(app.id),
        icone: pasta.and_then(|p| icone_no_disco(&p, app.id)),
        origem: Origem::Steam,
    })
}

/// O nome que o registro não tem sai do manifesto, procurado em cada biblioteca do Steam.
fn nome_no_disco(pasta: &Path, id: i64) -> Option<String> {
    let lista = read_to_string(pasta.join("steamapps/libraryfolders.vdf")).unwrap_or_default();
    let outras = bibliotecas_do_steam(&lista).into_iter().map(PathBuf::from);
    let mut todas = std::iter::once(pasta.to_owned()).chain(outras);
    todas.find_map(|b| {
        let manifesto = b.join(format!("steamapps/appmanifest_{id}.acf"));
        nome_no_manifesto(&read_to_string(manifesto).ok()?)
    })
}

fn icone_no_disco(pasta: &Path, id: i64) -> Option<String> {
    let pasta = pasta.join(format!("appcache/librarycache/{id}"));
    let arquivos = std::fs::read_dir(pasta).ok()?.flatten();
    let nomes: Vec<_> = arquivos
        .filter_map(|a| a.file_name().into_string().ok())
        .collect();
    icone_na_pasta(nomes.iter().map(String::as_str))
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Com o Steam de mentira numa pasta: o nome vem do manifesto, e o ícone, do arquivo certo.
    #[test]
    fn o_nome_e_o_icone_saem_da_pasta_do_steam() {
        let pasta = std::env::temp_dir().join(format!("saga-force-steam-{}", std::process::id()));
        let outra = pasta.join("outra");
        let cria = |p: &Path, texto: &str| {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, texto).unwrap();
        };
        let caminho = outra.display().to_string().replace('\\', "\\\\");
        cria(
            &pasta.join("steamapps/libraryfolders.vdf"),
            &format!(r#""libraryfolders" {{ "1" {{ "path" "{caminho}" }} }}"#),
        );
        cria(
            &outra.join("steamapps/appmanifest_7.acf"),
            r#""AppState" { "name" "Um jogo" }"#,
        );
        let hexa = "0123456789abcdef0123456789abcdef01234567";
        cria(
            &pasta.join(format!("appcache/librarycache/7/{hexa}.jpg")),
            "",
        );
        cria(&pasta.join("appcache/librarycache/7/header.jpg"), "");
        assert_eq!(nome_no_disco(&pasta, 7).as_deref(), Some("Um jogo"));
        assert_eq!(nome_no_disco(&pasta, 8), None);
        assert_eq!(icone_no_disco(&pasta, 7).as_deref(), Some(hexa));
        std::fs::remove_dir_all(pasta).unwrap();
    }

    /// Este próprio teste é um programa aberto, e perguntar não pode custar caro: é a cada 15 s.
    #[test]
    #[cfg(windows)]
    fn o_windows_responde_e_depressa() {
        let programas = este::programas();
        let eu = std::env::current_exe().unwrap();
        let eu = eu.file_name().unwrap().to_str().unwrap().to_lowercase();
        assert!(programas.contains(&eu), "{eu} não está na lista");
        assert!(parado_ha().is_some());
        let comeco = std::time::Instant::now();
        let mut ajustes = AjustesDoJogo::default();
        ajustes.apontar(&eu, "Este teste");
        let jogo = jogo_aberto(&ajustes);
        let gasto = comeco.elapsed();
        println!("{gasto:?}, {} janelas", janelas().len());
        assert!(jogo.is_some());
        assert!(gasto.as_millis() < 500, "{gasto:?}");
    }
}
