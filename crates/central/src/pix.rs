//! O Pix "copia e cola" do cartão "ajude a manter a Saga no ar". A chave mora só no ambiente do
//! servidor, e aqui nada a escreve no registro.

use unicode_normalization::UnicodeNormalization;

use crate::js;

/// O código pronto, ou por que não há um. A situação vai para o registro do arranque.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pix {
    pub codigo: Option<String>,
    pub situacao: String,
}

fn campo(id: &str, valor: &str) -> String {
    format!("{id}{:02}{valor}", valor.len())
}

/// CRC-16/CCITT-FALSE, o que fecha o código do Banco Central.
pub fn crc16(texto: &str) -> String {
    let mut crc: u16 = 0xffff;
    for byte in texto.bytes() {
        crc ^= u16::from(byte) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 {
                (crc << 1) ^ 0x1021
            } else {
                crc << 1
            };
        }
    }
    format!("{crc:04X}")
}

/// Só ASCII visível, sem acento e com um espaço de cada vez: banco antigo engasga com o resto.
fn sem_acento(texto: &str, maximo: usize) -> String {
    let limpo: String = texto
        .nfd()
        .filter(|c| matches!(c, ' '..='~'))
        .collect::<String>()
        .split(' ')
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    js::comeco(&limpo, maximo).trim().to_owned()
}

fn valores(texto: &str) -> Vec<u32> {
    texto.bytes().map(|b| u32::from(b) - 48).collect()
}

fn repetido(texto: &str) -> bool {
    texto.bytes().all(|b| Some(b) == texto.bytes().next())
}

/// Também o CNPJ com letras, que vale desde julho de 2026.
pub fn cnpj_valido(cnpj: &str) -> bool {
    if !parece_cnpj(cnpj) || repetido(cnpj) {
        return false;
    }
    let digito = |corpo: &[u32], pesos: &[u32]| {
        let soma: u32 = corpo.iter().zip(pesos).map(|(v, p)| v * p).sum();
        if soma % 11 < 2 { 0 } else { 11 - soma % 11 }
    };
    let todos = valores(cnpj);
    let pesos = [6, 5, 4, 3, 2, 9, 8, 7, 6, 5, 4, 3, 2];
    todos[12] == digito(&todos[..12], &pesos[1..]) && todos[13] == digito(&todos[..13], &pesos)
}

fn parece_cnpj(texto: &str) -> bool {
    let b = texto.as_bytes();
    b.len() == 14
        && b[..12]
            .iter()
            .all(|b| b.is_ascii_digit() || b.is_ascii_uppercase())
        && b[12..].iter().all(u8::is_ascii_digit)
}

pub fn cpf_valido(cpf: &str) -> bool {
    if cpf.len() != 11 || !cpf.bytes().all(|b| b.is_ascii_digit()) || repetido(cpf) {
        return false;
    }
    let todos = valores(cpf);
    let digito = |corpo: &[u32]| {
        let pesos = (2..=corpo.len() as u32 + 1).rev();
        let soma: u32 = corpo.iter().zip(pesos).map(|(v, p)| v * p).sum();
        soma * 10 % 11 % 10
    };
    todos[9] == digito(&todos[..9]) && todos[10] == digito(&todos[..10])
}

/// A chave como ela entra no código. CNPJ ou CPF com dígito errado é recusado: o dinheiro iria para
/// ninguém, ou para outra pessoa.
fn normalizar_chave(bruta: &str) -> Result<String, &'static str> {
    let chave = js::aparar(bruta);
    if chave
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'/' | b'-'))
    {
        let limpa = chave.replace(['.', '/', '-'], "").to_ascii_uppercase();
        if parece_cnpj(&limpa) {
            return if cnpj_valido(&limpa) {
                Ok(limpa)
            } else {
                Err("a chave parece um CNPJ, mas o dígito verificador não confere")
            };
        }
        if limpa.len() == 11 && limpa.bytes().all(|b| b.is_ascii_digit()) {
            return if cpf_valido(&limpa) {
                Ok(limpa)
            } else {
                Err("a chave parece um CPF, mas o dígito verificador não confere")
            };
        }
    }
    if js::tamanho(chave) > 77 {
        return Err("a chave passa de 77 caracteres");
    }
    Ok(chave.to_owned())
}

fn codigo(chave: &str, nome: &str, cidade: &str) -> String {
    let conta = campo("00", "br.gov.bcb.pix") + &campo("01", chave);
    let sem_crc = [
        campo("00", "01"),
        campo("26", &conta),
        campo("52", "0000"),
        campo("53", "986"),
        campo("58", "BR"),
        campo("59", nome),
        campo("60", cidade),
        campo("62", &campo("05", "***")),
        "6304".to_owned(),
    ]
    .concat();
    let crc = crc16(&sem_crc);
    sem_crc + &crc
}

pub fn ler(chave: &str, nome: &str, cidade: &str) -> Pix {
    let desligado = |situacao: String| Pix {
        codigo: None,
        situacao,
    };
    let nome = sem_acento(nome, 25);
    let cidade = sem_acento(cidade, 15);
    let faltando: Vec<&str> = [
        (js::aparar(chave).is_empty(), "PIX_CHAVE"),
        (nome.is_empty(), "PIX_NOME"),
        (cidade.is_empty(), "PIX_CIDADE"),
    ]
    .into_iter()
    .filter_map(|(falta, qual)| falta.then_some(qual))
    .collect();
    if faltando.len() == 3 {
        return desligado("desligado".to_owned());
    }
    if !faltando.is_empty() {
        return desligado(format!("desligado: falta {}", faltando.join(", ")));
    }
    match normalizar_chave(chave) {
        Ok(chave) => Pix {
            codigo: Some(codigo(&chave, &nome, &cidade)),
            situacao: "ligado".to_owned(),
        },
        Err(motivo) => desligado(format!("desligado: {motivo}")),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_crc_e_o_do_manual_do_banco_central() {
        assert_eq!(crc16("123456789"), "29B1");
    }

    #[test]
    fn cnpj_com_numeros_e_com_letras() {
        assert!(cnpj_valido("11222333000181"));
        assert!(cnpj_valido("12ABC34501DE35"));
        assert!(!cnpj_valido("11222333000182"));
        assert!(!cnpj_valido("00000000000000"));
        assert!(cpf_valido("52998224725"));
        assert!(!cpf_valido("52998224724"));
        assert!(!cpf_valido("11111111111"));
    }

    #[test]
    fn o_codigo_fecha_com_o_proprio_crc() {
        let pix = ler(
            "11.222.333/0001-81",
            "Saga do Vorcarão Muito Comprida",
            "São Paulo",
        );
        let codigo = pix.codigo.unwrap();
        assert_eq!(pix.situacao, "ligado");
        assert!(codigo.contains("011411222333000181"), "{codigo}");
        assert!(codigo.contains("5925Saga do Vorcarao Muito Co"), "{codigo}");
        assert!(codigo.contains("6009Sao Paulo"), "{codigo}");
        let (corpo, crc) = codigo.split_at(codigo.len() - 4);
        assert_eq!(crc16(corpo), crc);
    }

    #[test]
    fn desligado_diz_por_que_e_nunca_diz_a_chave() {
        let situacao = |c, n, d| ler(c, n, d).situacao;
        assert_eq!(situacao("", "", " "), "desligado");
        assert_eq!(
            situacao("a@b.c", "", ""),
            "desligado: falta PIX_NOME, PIX_CIDADE"
        );
        let errado = situacao("11.222.333/0001-82", "Saga", "Campinas");
        assert!(
            errado.contains("CNPJ") && !errado.contains("222"),
            "{errado}"
        );
        assert!(ler("a@b.c", "Saga", "Campinas").codigo.is_some());
    }
}
