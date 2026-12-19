//! O que o `yt-dlp` e o Spotify respondem, virado em música.

use crate::{Erro, pedido::id_de_video};
use nucleo::musica::{ListaAchada, MusicaAchada};
use serde_json::Value;

/// Como no servidor, que recusa o resto.
const DURACAO_MAXIMA: f64 = 2. * 60. * 60.;
pub(crate) const MAXIMO_POR_LISTA: usize = 50;

const NADA_TOCAVEL: &str = "Nenhuma música dessa playlist dá para tocar.";

fn texto(v: &Value) -> String {
    v.as_str().unwrap_or_default().trim().to_owned()
}

/// O primeiro dos campos que diz alguma coisa.
fn um_de(v: &Value, campos: &[&str]) -> String {
    let mut ditos = campos.iter().map(|c| texto(&v[*c]));
    ditos.find(|t| !t.is_empty()).unwrap_or_default()
}

pub(crate) fn musica(json: &Value, origem: &'static str) -> Result<MusicaAchada, Erro> {
    // A busca responde uma lista de um só.
    let v = match json["entries"].as_array() {
        Some(achados) => achados.first().unwrap_or(&Value::Null),
        None => json,
    };
    let id = texto(&v["id"]);
    if !id_de_video(&id) {
        return Err(Erro::diga("Não achei nada com esse nome."));
    }
    let ao_vivo = matches!(v["live_status"].as_str(), Some("is_live" | "is_upcoming"));
    if ao_vivo || v["is_live"] == true {
        return Err(Erro::diga("Ao vivo não dá: a música precisa ter fim."));
    }
    let duracao = v["duration"].as_f64().unwrap_or_default();
    if duracao <= 0. {
        return Err(Erro::diga(
            "Não sei quanto essa dura, e sem isso não dá para pôr na fila.",
        ));
    }
    if duracao > DURACAO_MAXIMA {
        return Err(Erro::diga("Passa de 2 horas. Escolha algo mais curto."));
    }
    let autor = um_de(v, &["artist", "uploader", "channel"]);
    let titulo = um_de(v, &["track", "title"]);
    Ok(MusicaAchada {
        autor: autor.trim_end_matches(" - Topic").trim().to_owned(),
        titulo: if titulo.is_empty() {
            id.clone()
        } else {
            titulo
        },
        duracao: duracao.round(),
        id,
        origem,
    })
}

fn somar(musicas: &[MusicaAchada]) -> f64 {
    musicas.iter().map(|m| m.duracao).sum()
}

/// `None` quando o vídeo do link não está no que se leu da lista.
pub(crate) fn lista(json: &Value, a_partir_de: Option<&str>) -> Result<Option<ListaAchada>, Erro> {
    let Some(todas) = json["entries"].as_array() else {
        return Err(Erro::diga(
            "Não consegui abrir essa playlist. Ela pode ser privada: abra o link e confira se está \
             como pública ou não listada.",
        ));
    };
    let inicio = match a_partir_de {
        Some(video) => todas.iter().position(|e| e["id"] == video),
        None => Some(0),
    };
    let Some(inicio) = inicio else {
        return Ok(None);
    };
    // Vídeo apagado ou privado vem sem duração, e só fica de fora.
    let tocaveis = todas[inicio..]
        .iter()
        .filter_map(|e| musica(e, "youtube").ok());
    let mut musicas: Vec<_> = tocaveis.collect();
    if musicas.is_empty() {
        return Err(Erro::diga(NADA_TOCAVEL));
    }
    let achadas = musicas.len() as i64;
    let diz_ter = json["playlist_count"].as_i64().unwrap_or_default();
    let leu_tudo = todas.len() as i64 >= diz_ter;
    musicas.truncate(MAXIMO_POR_LISTA);
    let nome = texto(&json["title"]);
    Ok(Some(ListaAchada {
        nome: if nome.is_empty() {
            "Playlist".into()
        } else {
            nome
        },
        total: if leu_tudo {
            achadas
        } else {
            achadas.max(diz_ter - inicio as i64)
        },
        mais_de: false,
        quantas: musicas.len() as i64,
        duracao: somar(&musicas),
        origem: "youtube",
        musicas,
    }))
}

fn sem_codigos(texto: &str) -> String {
    texto
        .replace("&quot;", "\"")
        .replace("&#x27;", "'")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// O que buscar no YouTube para uma música do Spotify, que não entrega o som dele a ninguém.
pub(crate) fn faixa_do_spotify(html: &str) -> Result<String, Erro> {
    let meta = |nome: &str| {
        let marca = format!("<meta property=\"og:{nome}\" content=\"");
        let depois = html.split_once(&marca)?.1;
        Some(sem_codigos(depois.split_once('"')?.0).trim().to_owned())
    };
    let titulo = meta("title").filter(|t| !t.is_empty());
    let titulo = titulo.ok_or_else(|| Erro::diga("Não consegui ler essa música do Spotify."))?;
    let descricao = meta("description").unwrap_or_default();
    let artista = descricao.split(" · ").next().unwrap_or_default().trim();
    Ok(format!("{artista} {titulo}").trim().to_owned())
}

pub(crate) struct ListaDoSpotify {
    pub nome: String,
    /// O que buscar de cada uma, e quanto ela dura.
    pub faixas: Vec<(String, f64)>,
    pub mais_de: bool,
}

pub(crate) fn lista_do_spotify(html: &str) -> Result<ListaDoSpotify, Erro> {
    let ler = || {
        let depois = html.split_once("<script id=\"__NEXT_DATA__\"")?.1;
        let dentro = depois.split_once('>')?.1.split_once("</script>")?.0;
        let dados: Value = serde_json::from_str(dentro).ok()?;
        let dela = dados.pointer("/props/pageProps/state/data/entity")?.clone();
        let faixas = dela["trackList"].as_array()?.clone();
        Some((dela, faixas))
    };
    let (dela, todas) = ler().ok_or_else(|| {
        Erro::diga("Não consegui ler essa playlist do Spotify. Ela pode ser privada.")
    })?;
    let faixas: Vec<_> = todas
        .iter()
        .filter_map(|f| {
            let titulo = texto(&f["title"]);
            let duracao = (f["duration"].as_f64()? / 1_000.).round();
            if titulo.is_empty() || duracao <= 0. || duracao > DURACAO_MAXIMA {
                return None;
            }
            let artista = texto(&f["subtitle"]);
            let artista: Vec<_> = artista.split_whitespace().collect();
            let busca = format!("{} {titulo}", artista.join(" "));
            Some((busca.trim().chars().take(200).collect(), duracao))
        })
        .collect();
    if faixas.is_empty() {
        return Err(Erro::diga(NADA_TOCAVEL));
    }
    let nome = um_de(&dela, &["name", "title"]);
    Ok(ListaDoSpotify {
        nome: if nome.is_empty() {
            "Playlist".into()
        } else {
            nome
        },
        faixas,
        // A página corta em cem.
        mais_de: todas.len() >= 100,
    })
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    fn video(id: &str, duracao: Value) -> Value {
        json!({ "id": id, "title": format!("Vídeo {id}"), "uploader": "Alguém - Topic", "duration": duracao })
    }

    #[test]
    fn uma_musica() {
        let m = musica(
            &json!({ "entries": [video("abcdefghijk", json!(187.4))] }),
            "busca",
        );
        let m = m.unwrap();
        assert_eq!(
            (m.titulo.as_str(), m.autor.as_str()),
            ("Vídeo abcdefghijk", "Alguém")
        );
        assert_eq!(m.duracao, 187.);
        let recusa = |v: Value| musica(&v, "busca").unwrap_err().to_string();
        assert!(recusa(json!({ "entries": [] })).contains("Não achei"));
        assert!(recusa(video("abcdefghijk", json!(7201))).contains("2 horas"));
        assert!(recusa(video("abcdefghijk", Value::Null)).contains("quanto essa dura"));
        let mut ao_vivo = video("abcdefghijk", json!(10));
        ao_vivo["live_status"] = json!("is_live");
        assert!(recusa(ao_vivo).contains("Ao vivo"));
    }

    #[test]
    fn uma_lista_com_video_apagado_e_cortada() {
        let ids: Vec<_> = (0..70).map(|i| format!("video{i:06}")).collect();
        let mut entradas: Vec<_> = ids.iter().map(|id| video(id, json!(100))).collect();
        entradas[1] = json!({ "id": ids[1], "title": null, "duration": null });
        let json = json!({ "title": "Festa", "playlist_count": 125, "entries": entradas });
        let l = lista(&json, None).unwrap().unwrap();
        assert_eq!((l.quantas, l.total, l.duracao), (50, 125, 5_000.));
        assert_eq!(l.musicas[1].id, ids[2]);
        let l = lista(&json, Some(&ids[60])).unwrap().unwrap();
        assert_eq!((l.quantas, l.total), (10, 65));
        assert_eq!(lista(&json, Some("naoestaaqui")).unwrap(), None);
        assert!(lista(&Value::Null, None).is_err());
    }

    #[test]
    fn o_spotify() {
        let html = r#"<meta property="og:title" content="Don&#39;t Stop"/><meta property="og:description" content="Fleetwood Mac · Rumours · Song · 1977"/>"#;
        assert_eq!(faixa_do_spotify(html).unwrap(), "Fleetwood Mac Don't Stop");
        assert!(faixa_do_spotify("<html></html>").is_err());
        let dados = json!({ "props": { "pageProps": { "state": { "data": { "entity": {
            "name": "Rumours", "trackList": [
                { "title": "Dreams", "subtitle": "Fleetwood\u{a0}Mac", "duration": 257_800 },
                { "title": "Sem duração", "subtitle": "x" },
            ] } } } } } });
        let html =
            format!("<script id=\"__NEXT_DATA__\" type=\"application/json\">{dados}</script>");
        let l = lista_do_spotify(&html).unwrap();
        assert_eq!(l.nome, "Rumours");
        assert_eq!(l.faixas, [("Fleetwood Mac Dreams".to_owned(), 258.)]);
        assert!(!l.mais_de);
        assert!(lista_do_spotify("nada").is_err());
    }
}
