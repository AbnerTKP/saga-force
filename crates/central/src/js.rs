//! As conversões do JavaScript. O app de hoje manda `"5"` onde devia mandar `5` e mede texto em
//! unidades UTF-16; aceitar e contar de outro jeito seria recusar o que a Saga aceitava.

use serde_json::Value;

/// `Number(x)`: ausente e objeto dão `NaN`, `null` e texto vazio dão zero.
pub fn numero(v: Option<&Value>) -> f64 {
    match v {
        None | Some(Value::Object(_)) => f64::NAN,
        Some(Value::Null) => 0.0,
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) => numero_do_texto(s),
        Some(lista @ Value::Array(_)) => numero_do_texto(&texto(Some(lista))),
    }
}

pub fn numero_do_texto(texto: &str) -> f64 {
    let t = aparar(texto);
    if t.is_empty() {
        return 0.0;
    }
    for (prefixo, base) in [
        ("0x", 16),
        ("0X", 16),
        ("0b", 2),
        ("0B", 2),
        ("0o", 8),
        ("0O", 8),
    ] {
        if let Some(resto) = t.strip_prefix(prefixo) {
            return u64::from_str_radix(resto, base).map_or(f64::NAN, |n| n as f64);
        }
    }
    match t {
        "Infinity" | "+Infinity" => f64::INFINITY,
        "-Infinity" => f64::NEG_INFINITY,
        // O Rust também lê "inf" e "nan", que para o JavaScript são texto qualquer.
        _ if t
            .bytes()
            .any(|b| b.is_ascii_alphabetic() && !matches!(b, b'e' | b'E')) =>
        {
            f64::NAN
        }
        _ => t.parse().unwrap_or(f64::NAN),
    }
}

/// O número como id de linha. Zero é "nenhum": nenhuma tabela tem id menor que um.
pub fn id(v: Option<&Value>) -> i64 {
    inteiro(numero(v))
}

pub fn id_do_texto(v: Option<&str>) -> i64 {
    v.map_or(0, |t| inteiro(numero_do_texto(t)))
}

pub fn inteiro(n: f64) -> i64 {
    if n.fract() == 0.0 && (1.0..9_007_199_254_740_992.0).contains(&n) {
        n as i64
    } else {
        0
    }
}

/// `String(x ?? '')`.
pub fn texto(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::Number(n)) => numero_em_texto(n.as_f64().unwrap_or(f64::NAN)),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(itens)) => {
            let partes: Vec<String> = itens.iter().map(|i| texto(Some(i))).collect();
            partes.join(",")
        }
        Some(Value::Object(_)) => "[object Object]".to_owned(),
    }
}

fn numero_em_texto(n: f64) -> String {
    if n.is_nan() {
        return "NaN".to_owned();
    }
    // Fora desta faixa o JavaScript troca para `1e+21`; e o zero negativo ele escreve sem o sinal.
    if n == 0.0 || (1e-6..1e21).contains(&n.abs()) {
        return format!("{}", n + 0.0);
    }
    let curto = format!("{n:e}");
    match curto.split_once('e') {
        Some((base, expoente)) if !expoente.starts_with('-') => format!("{base}e+{expoente}"),
        _ => curto,
    }
}

/// `!!x`.
pub fn verdade(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|n| n != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(_) | Value::Object(_)) => true,
    }
}

/// O número como o JSON do JavaScript o escreve: `50`, e não `50.0`.
pub fn num(n: f64) -> Value {
    if n.fract() == 0.0 && n.abs() < 9_007_199_254_740_992.0 {
        Value::from(n as i64)
    } else {
        Value::from(n)
    }
}

/// O `\s` do JavaScript, que tem o BOM e não tem o U+0085.
pub fn espaco(c: char) -> bool {
    (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}'
}

pub fn aparar(texto: &str) -> &str {
    texto.trim_matches(espaco)
}

/// `String(x ?? '').trim()`, que é como quase todo campo de texto chega às regras.
pub fn limpo(v: Option<&Value>) -> String {
    aparar(&texto(v)).to_owned()
}

/// `texto.length`.
pub fn tamanho(texto: &str) -> usize {
    texto.chars().map(char::len_utf16).sum()
}

/// `texto.slice(0, n)`, sem deixar meio emoji no fim.
pub fn comeco(texto: &str, n: usize) -> &str {
    let mut unidades = 0;
    for (i, c) in texto.char_indices() {
        unidades += c.len_utf16();
        if unidades > n {
            return &texto[..i];
        }
    }
    texto
}

/// `texto.slice(-n)`, sem deixar meio emoji no começo.
pub fn fim(texto: &str, n: usize) -> &str {
    let mut unidades = 0;
    for (i, c) in texto.char_indices().rev() {
        unidades += c.len_utf16();
        if unidades > n {
            return &texto[i + c.len_utf8()..];
        }
    }
    texto
}

/// Uma linha só e entre `min` e `max` unidades UTF-16: a regra dos nomes de sala, cargo e servidor.
pub fn uma_linha(texto: &str, min: usize, max: usize) -> bool {
    !texto.contains(['\r', '\n']) && (min..=max).contains(&tamanho(texto))
}

/// O `.` das expressões com `u`: conta letras, e não unidades, e também não passa de linha.
pub fn letras_numa_linha(texto: &str, min: usize, max: usize) -> bool {
    !texto.contains(['\r', '\n', '\u{2028}', '\u{2029}'])
        && (min..=max).contains(&texto.chars().count())
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn numero_como_no_javascript() {
        assert!(numero(None).is_nan());
        assert!(numero(Some(&json!({}))).is_nan());
        assert!(numero(Some(&json!("inf"))).is_nan());
        assert!(numero(Some(&json!("5 maçãs"))).is_nan());
        assert_eq!(numero(Some(&Value::Null)), 0.0);
        assert_eq!(numero(Some(&json!(""))), 0.0);
        assert_eq!(numero(Some(&json!(" 5 "))), 5.0);
        assert_eq!(numero(Some(&json!("0x10"))), 16.0);
        assert_eq!(numero(Some(&json!(true))), 1.0);
        assert_eq!(numero(Some(&json!([7]))), 7.0);
        assert_eq!(id(Some(&json!(1.5))), 0);
        assert_eq!(id(Some(&json!(-3))), 0);
        assert_eq!(id(Some(&json!("12"))), 12);
    }

    #[test]
    fn texto_como_no_javascript() {
        assert_eq!(texto(Some(&Value::Null)), "");
        assert_eq!(texto(Some(&json!(5.0))), "5");
        assert_eq!(texto(Some(&json!(-0.0))), "0");
        assert_eq!(texto(Some(&json!(0.5))), "0.5");
        assert_eq!(texto(Some(&json!(1e21))), "1e+21");
        assert_eq!(texto(Some(&json!(-1.5e300))), "-1.5e+300");
        assert_eq!(texto(Some(&json!(1.5e-7))), "1.5e-7");
        assert_eq!(texto(Some(&json!([1, null, "a"]))), "1,,a");
        assert_eq!(texto(Some(&json!({"a": 1}))), "[object Object]");
        assert_eq!(aparar("\u{feff} oi\u{a0}\n"), "oi");
    }

    #[test]
    fn tamanho_e_corte_contam_utf16() {
        assert_eq!(tamanho("a😀"), 3);
        assert_eq!(comeco("a😀b", 2), "a");
        assert_eq!(comeco("a😀b", 3), "a😀");
        assert_eq!(fim("a😀b", 2), "b");
        assert_eq!(fim("a😀b", 3), "😀b");
        assert_eq!(fim("abc", 9), "abc");
    }
}
