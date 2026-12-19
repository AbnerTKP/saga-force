//! Onde cada imagem foi arrastada e o quanto foi aproximada. Guarda-se um JSON numa coluna só, com a
//! foto e o banner, e o enquadramento padrão não se guarda.

use serde_json::{Map, Value, json};

use crate::js;
use crate::repositorios::Papel;

const ZOOM_MAXIMO: f64 = 4.0;

/// Nada quando não veio um enquadramento, ou quando ele é o padrão.
pub fn limpar(valor: Option<&Value>) -> Option<Value> {
    let campos = valor?.as_object()?;
    let numero = |chave: &str, padrao: f64| match campos.get(chave) {
        None | Some(Value::Null) => padrao,
        Some(Value::String(s)) if s.is_empty() => padrao,
        v => Some(js::numero(v))
            .filter(|n| n.is_finite())
            .unwrap_or(padrao),
    };
    let x = numero("x", 50.0).clamp(0.0, 100.0);
    let y = numero("y", 50.0).clamp(0.0, 100.0);
    let zoom = numero("zoom", 1.0).clamp(1.0, ZOOM_MAXIMO);
    if (x, y, zoom) == (50.0, 50.0, 1.0) {
        return None;
    }
    Some(json!({ "x": js::num(x), "y": js::num(y), "zoom": js::num(zoom) }))
}

fn abrir(texto: Option<&str>) -> Map<String, Value> {
    let cru: Value = texto
        .and_then(|t| serde_json::from_str(t).ok())
        .unwrap_or_default();
    [Papel::Foto, Papel::Banner]
        .into_iter()
        .filter_map(|p| Some((p.nome().to_owned(), limpar(cru.get(p.nome()))?)))
        .collect()
}

/// O que o app recebe: `{}` quando não há nada, e nunca erro por causa de um JSON torto.
pub fn ler(texto: Option<&str>) -> Value {
    Value::Object(abrir(texto))
}

/// O texto novo da coluna, com o enquadramento daquele papel trocado e o do outro intacto.
pub fn guardar(atual: Option<&str>, papel: Papel, valor: Option<&Value>) -> Option<String> {
    let mut campos = abrir(atual);
    match limpar(valor) {
        Some(limpo) => campos.insert(papel.nome().to_owned(), limpo),
        None => campos.remove(papel.nome()),
    };
    (!campos.is_empty()).then(|| Value::Object(campos).to_string())
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_que_vem_torto_fica_dentro_dos_limites() {
        assert_eq!(
            limpar(Some(&json!({"x": -5, "y": 300, "zoom": "9"}))),
            Some(json!({"x": 0, "y": 100, "zoom": 4}))
        );
        assert_eq!(
            limpar(Some(&json!({"x": 12.5, "zoom": null}))),
            Some(json!({"x": 12.5, "y": 50, "zoom": 1}))
        );
        for nada in [
            json!({}),
            json!({"x": 50}),
            json!([]),
            json!("x"),
            json!({"x": "abc"}),
        ] {
            assert_eq!(limpar(Some(&nada)), None, "{nada}");
        }
    }

    #[test]
    fn mexer_num_papel_nao_mexe_no_outro() {
        let foto = guardar(None, Papel::Foto, Some(&json!({"zoom": 2}))).unwrap();
        let dois = guardar(Some(&foto), Papel::Banner, Some(&json!({"x": 10}))).unwrap();
        assert_eq!(
            ler(Some(&dois)),
            json!({"foto": {"x": 50, "y": 50, "zoom": 2}, "banner": {"x": 10, "y": 50, "zoom": 1}})
        );
        assert_eq!(
            guardar(Some(&dois), Papel::Banner, None),
            Some(foto.clone())
        );
        assert_eq!(guardar(Some(&foto), Papel::Foto, None), None);
        assert_eq!(ler(Some("{quebrado")), json!({}));
        assert_eq!(ler(None), json!({}));
    }
}
