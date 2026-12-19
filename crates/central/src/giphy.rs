//! A busca de GIF. A chave fica aqui, e o GIF escolhido é baixado para a nossa pasta: mandar o
//! endereço do Giphy contaria a ele o IP de cada pessoa do chat.

use std::time::Duration;

use serde_json::{Value, json};

use crate::erro::{Res, recusa};
use crate::js;
use crate::rede;

const BASE: &str = "https://api.giphy.com/v1/gifs";

/// Só os servidores de mídia do Giphy: aceitar qualquer endereço faria do servidor um jeito de pedir
/// coisas à rede de dentro dele. Quem lê o endereço é o mesmo código que depois o busca, para não
/// haver duas leituras do mesmo texto.
pub fn endereco_valido(url: &str) -> bool {
    let Ok(uri) = url.parse::<ureq::http::Uri>() else {
        return false;
    };
    let (Some("https"), Some(autoridade)) = (uri.scheme_str(), uri.authority()) else {
        return false;
    };
    let host = autoridade.as_str().to_ascii_lowercase();
    host.strip_suffix(".giphy.com").is_some_and(|antes| {
        antes == "i"
            || antes
                .strip_prefix("media")
                .is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()))
    })
}

fn enxugar(g: &Value) -> Option<Value> {
    let imagem = |qual: &str| g.get("images")?.get(qual)?.get("url")?.as_str();
    let arquivo = imagem("fixed_width").or_else(|| imagem("original"))?;
    Some(json!({
        "id": g.get("id"),
        "titulo": js::texto(g.get("title")),
        "previa": imagem("fixed_width_small").or_else(|| imagem("preview_gif")),
        "arquivo": arquivo,
    }))
}

fn quantos(limite: Option<&str>) -> f64 {
    let pedido = limite.map_or(0.0, js::numero_do_texto);
    if pedido.is_nan() || pedido == 0.0 {
        24.0
    } else {
        pedido.clamp(1.0, 50.0)
    }
}

/// Sem termo, os que estão em alta.
pub fn buscar(chave: &str, termo: Option<&str>, limite: Option<&str>) -> Res<Vec<Value>> {
    if chave.is_empty() {
        return Err(recusa(
            503,
            "A busca de GIF não está configurada neste servidor.",
        ));
    }
    let termo = js::aparar(termo.unwrap_or(""));
    let mut consulta = form_urlencoded::Serializer::new(String::new());
    consulta
        .append_pair("api_key", chave)
        .append_pair("limit", &quantos(limite).to_string())
        .append_pair("rating", "pg-13")
        .append_pair("lang", "pt");
    if !termo.is_empty() {
        consulta.append_pair("q", termo);
    }
    let qual = if termo.is_empty() {
        "trending"
    } else {
        "search"
    };
    let url = format!("{BASE}/{qual}?{}", consulta.finish());
    let resposta = rede::buscar(&url, Duration::from_secs(8), None)
        .map_err(|_| recusa(502, "Não consegui falar com o Giphy."))?;
    if matches!(resposta.status, 401 | 403) {
        return Err(recusa(502, "A chave do Giphy deste servidor foi recusada."));
    }
    if !resposta.deu_certo() {
        return Err(recusa(
            502,
            format!("O Giphy respondeu {}.", resposta.status),
        ));
    }
    let dados = resposta.json().unwrap_or_default();
    let gifs = dados.get("data").and_then(Value::as_array);
    Ok(gifs.into_iter().flatten().filter_map(enxugar).collect())
}

pub fn baixar(url: &str, limite: usize) -> Res<Vec<u8>> {
    if !endereco_valido(url) {
        return Err(recusa(400, "Esse endereço não é do Giphy."));
    }
    let nao_deu = || recusa(502, "Não consegui baixar esse GIF.");
    // Um byte a mais do que cabe já basta para saber que não cabe.
    let resposta = rede::buscar(url, Duration::from_secs(15), Some(limite as u64 + 1));
    match resposta {
        Ok(r) if r.deu_certo() && r.corpo.len() <= limite => Ok(r.corpo),
        Ok(r) if r.deu_certo() => Err(recusa(413, "Esse GIF é grande demais.")),
        Ok(_) => Err(nao_deu()),
        Err(e) if e.contains("limit") => Err(recusa(413, "Esse GIF é grande demais.")),
        Err(_) => Err(nao_deu()),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn so_o_que_e_do_giphy() {
        for bom in [
            "https://media.giphy.com/media/x/giphy.gif",
            "https://media4.giphy.com/media/x/200w.gif?cid=1&rid=200w.gif",
            "https://i.giphy.com/x.gif",
        ] {
            assert!(endereco_valido(bom), "{bom}");
        }
        for ruim in [
            "",
            "http://media.giphy.com/x.gif",
            "https://giphy.com/x.gif",
            "https://media.giphy.com.evil.com/x.gif",
            "https://evilmedia.giphy.com/x.gif",
            "https://media.giphy.com@127.0.0.1/x.gif",
            "https://127.0.0.1/media.giphy.com",
            "https://media.giphy.com\\@127.0.0.1/",
            "https://mediax.giphy.com/x.gif",
            "file:///etc/passwd",
        ] {
            assert!(!endereco_valido(ruim), "{ruim}");
        }
    }

    #[test]
    fn do_gif_vai_so_o_que_a_tela_usa() {
        let g = json!({"id": "a", "title": "oi", "images": {
            "original": {"url": "o"}, "preview_gif": {"url": "p"}, "fixed_width": {}}});
        assert_eq!(
            enxugar(&g),
            Some(json!({"id": "a", "titulo": "oi", "previa": "p", "arquivo": "o"}))
        );
        assert_eq!(enxugar(&json!({"id": "b"})), None, "sem arquivo não serve");
    }

    #[test]
    fn quantos_por_vez() {
        assert_eq!(quantos(None), 24.0);
        assert_eq!(quantos(Some("abc")), 24.0);
        assert_eq!(quantos(Some("-3")), 1.0);
        assert_eq!(quantos(Some("900")), 50.0);
    }
}
