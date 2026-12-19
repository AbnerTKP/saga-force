//! Procurar sem se importar com acento nem maiúscula.

use std::ops::Range;

/// Cada letra vira uma só, para o lugar dela no texto continuar o mesmo.
fn simples(c: char) -> char {
    let c = c.to_lowercase().next().unwrap_or(c);
    match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        _ => c,
    }
}

/// O pedaço do texto em que a busca aparece, em bytes. Busca vazia não acha nada.
pub fn onde(texto: &str, busca: &str) -> Option<Range<usize>> {
    let busca: Vec<char> = busca.trim().chars().map(simples).collect();
    let letras: Vec<(usize, char)> = texto.char_indices().collect();
    if busca.is_empty() || busca.len() > letras.len() {
        return None;
    }
    let comeco = (0..=letras.len() - busca.len()).find(|&i| {
        busca
            .iter()
            .zip(&letras[i..])
            .all(|(b, l)| *b == simples(l.1))
    })?;
    let fim = letras
        .get(comeco + busca.len())
        .map_or(texto.len(), |l| l.0);
    Some(letras[comeco].0..fim)
}

pub fn tem(texto: &str, busca: &str) -> bool {
    onde(texto, busca).is_some()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn acha_sem_acento_e_sem_maiuscula() {
        assert!(tem("Configurações", "CONFIGURACOES"));
        assert!(tem("Inicialização", "zacao"));
        assert!(!tem("Pessoas", "salas"));
        assert!(!tem("Pessoas", "  "));
        assert!(!tem("eu", "eu mesmo"));
    }

    #[test]
    fn o_pedaco_achado_respeita_as_letras_de_dois_bytes() {
        let texto = "Permissões do João";
        let pedaco = onde(texto, "soes d").unwrap();
        assert_eq!(&texto[pedaco], "sões d");
        assert_eq!(&texto[onde(texto, "joao").unwrap()], "João");
    }
}
