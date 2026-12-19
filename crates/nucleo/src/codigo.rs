//! O código que deixa trocar a senha ou confirmar o e-mail: XXXX-XXXX, sem letra que se confunda.

const TAMANHO: usize = 8;
const ALFABETO: &str = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

/// Só o que conta: letras e dígitos, em maiúsculas.
fn limpo(texto: &str) -> impl Iterator<Item = char> + '_ {
    let maiusculas = texto.chars().map(|c| c.to_ascii_uppercase());
    maiusculas.filter(char::is_ascii_alphanumeric)
}

/// O que se digita ou cola vira o código como ele foi mandado.
pub fn formatar(texto: &str) -> String {
    let mut codigo: String = limpo(texto).take(TAMANHO).collect();
    if codigo.len() > 4 {
        codigo.insert(4, '-');
    }
    codigo
}

pub fn completo(texto: &str) -> bool {
    limpo(texto).count() == TAMANHO && !tem_letra_de_fora(texto)
}

fn tem_letra_de_fora(texto: &str) -> bool {
    limpo(texto).any(|c| !ALFABETO.contains(c))
}

/// Um código que não pode existir: avisa antes de gastar uma tentativa.
pub fn aviso(texto: &str, por_email: bool) -> Option<String> {
    let confira = if por_email {
        "Confira o e-mail."
    } else {
        "Confira o que o dono mandou."
    };
    tem_letra_de_fora(texto).then(|| {
        format!("Esse código não existe: ele não usa as letras O e I, nem zero e um. {confira}")
    })
}

/// Sem querer acertar toda a regra dos e-mails: quem decide é o servidor.
pub fn parece_email(texto: &str) -> bool {
    let texto = texto.trim();
    texto.split_once('@').is_some_and(|(nome, casa)| {
        !nome.is_empty()
            && !casa.contains('@')
            && !texto.contains(char::is_whitespace)
            && casa
                .split_once('.')
                .is_some_and(|(a, b)| !a.is_empty() && !b.is_empty() && !b.ends_with('.'))
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_que_se_cola_vira_o_codigo() {
        assert_eq!(formatar("abcd"), "ABCD");
        assert_eq!(formatar(" abcd efgh\n"), "ABCD-EFGH");
        assert_eq!(formatar("ABCD-EFGH-sobra"), "ABCD-EFGH");
        assert!(completo("abcd-2345"));
        assert!(!completo("ABCD-234"));
    }

    #[test]
    fn letra_que_o_codigo_nao_usa_avisa() {
        assert!(!completo("ABCD-EFG0"));
        assert!(aviso("ABCO", false).unwrap().contains("dono"));
        assert!(aviso("ABC1", true).unwrap().contains("e-mail"));
        assert_eq!(aviso("ABCD", true), None);
    }

    #[test]
    fn o_que_parece_email() {
        assert!(parece_email(" ana@casa.com.br "));
        for nao in [
            "ana",
            "ana@casa",
            "@casa.com",
            "a b@c.d",
            "a@b@c.d",
            "a@.com",
            "a@b.",
        ] {
            assert!(!parece_email(nao), "{nao}");
        }
    }
}
