//! Os códigos de 8 letras (convite, e-mail, recuperação) e o resto do acaso. O alfabeto não tem
//! `I`, `O`, `0` nem `1`: o código é ditado em voz alta e digitado à mão.

use crate::js;

pub const ALFABETO: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

pub fn acaso<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).expect("o sistema não deu números ao acaso");
    bytes
}

pub fn gerar() -> String {
    acaso::<8>()
        .iter()
        .map(|b| char::from(ALFABETO[usize::from(*b) % ALFABETO.len()]))
        .collect()
}

/// Quem copia de uma mensagem traz o hífen, espaço ou minúscula junto.
pub fn limpar(texto: &str) -> String {
    texto
        .to_uppercase()
        .chars()
        .filter(|c| *c != '-' && !js::espaco(*c))
        .collect()
}

pub fn com_hifen(codigo: &str) -> String {
    let (a, b) = codigo.split_at(codigo.len() / 2);
    format!("{a}-{b}")
}

pub fn hexadecimal(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_codigo_so_usa_o_que_da_para_ditar() {
        for _ in 0..200 {
            let codigo = gerar();
            assert_eq!(codigo.len(), 8);
            assert!(codigo.bytes().all(|b| ALFABETO.contains(&b)), "{codigo}");
        }
        assert_ne!(gerar(), gerar());
    }

    #[test]
    fn limpar_aceita_o_codigo_como_a_pessoa_cola() {
        assert_eq!(limpar(" abcd-ef23\n"), "ABCDEF23");
        assert_eq!(limpar(&com_hifen("ABCDEF23")), "ABCDEF23");
        assert_eq!(com_hifen("ABCDEF23"), "ABCD-EF23");
    }
}
