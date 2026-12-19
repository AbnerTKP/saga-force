//! Comparar versões: `1.10.0` é mais nova que `1.9.3`.

fn numeros(versao: &str) -> Option<[u32; 3]> {
    let partes: Vec<u32> = versao
        .trim_start_matches('v')
        .split('.')
        .map(|p| p.parse().ok())
        .collect::<Option<_>>()?;
    partes.try_into().ok()
}

/// Uma versão que não se entende nunca é mais nova: na dúvida, fica-se como está.
pub fn mais_nova(esta: &str, que_esta: &str) -> bool {
    match (numeros(esta), numeros(que_esta)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn compara_numero_e_nao_texto() {
        assert!(mais_nova("1.10.0", "1.9.3"));
        assert!(mais_nova("v1.0.1", "1.0.0"));
        assert!(!mais_nova("1.0.0", "1.0.0"));
        assert!(!mais_nova("0.83.2", "1.0.0"));
        for torta in ["", "1.0", "1.0.0.0", "1.x.0", "2.0.0-beta", "-1.0.0"] {
            assert!(!mais_nova(torta, "0.0.1"), "{torta}");
        }
    }
}
