//! O tema Brasa, escolhido pelo dono em 14/12/2026.
//!
//! Três regras vêm junto com o acento vermelho:
//! - o foco de um campo é neutro, porque borda vermelha num campo lê "inválido";
//! - o erro se distingue pela forma (cartão inteiro tingido, o X), nunca só pela cor;
//! - o Berserk continua roxo.

/// Uma cor opaca, `0xRRGGBB`.
pub type Cor = u32;

pub const FUNDO: Cor = 0x110d0d;
pub const CAIXA: Cor = 0x1b1516;
pub const REALCE: Cor = 0x2c2526;
/// A coluna das salas.
pub const LATERAL: Cor = 0x161112;
/// Borda de campo e círculo sem foto.
pub const BORDA: Cor = 0x3a3031;
/// O anel do foco, neutro de propósito.
pub const FOCO: Cor = 0xc9bcbb;

pub const TEXTO_FORTE: Cor = 0xfbf6f5;
pub const TEXTO: Cor = 0xe6dbda;
pub const TEXTO_APAGADO: Cor = 0xab9e9d;

/// O acento em texto e ícone.
pub const ACENTO_TEXTO: Cor = 0xff8a7a;
/// O acento em anel e risco.
pub const ACENTO: Cor = 0xff4b3e;
/// O acento em botão cheio, com texto branco.
pub const BOTAO: Cor = 0xd1302a;
pub const BOTAO_HOVER: Cor = 0xb32520;

/// Estados, com significado fixo: verde deu certo ou está online, âmbar é impedimento.
pub const VERDE: Cor = 0x2ea36a;
pub const VERDE_TEXTO: Cor = 0x57d98a;
pub const AMBAR: Cor = 0xe0a233;
/// O cartão de recado inteiro tingido.
pub const ERRO_FUNDO: Cor = 0x3a1715;
pub const ERRO_BORDA: Cor = 0x6b2420;
pub const ERRO_TEXTO: Cor = 0xff9a8c;

/// O Berserk.
pub const ROXO: Cor = 0xc084fc;
pub const ROXO_TEXTO: Cor = 0xd8b4fe;
pub const ROXO_FUNDO: Cor = 0x3a2748;
/// O arco-íris do nome de quem é Berserk, no pedaço que aparece parado.
pub const ARCO: [Cor; 4] = [0xffc371, 0xb3d57c, 0x6ee7b7, 0x66bfe0];

/// O contraste entre duas cores pela conta do WCAG, de 1 (iguais) a 21 (preto e branco).
pub fn contraste(a: Cor, b: Cor) -> f64 {
    let (a, b) = (luminancia(a), luminancia(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn luminancia(cor: Cor) -> f64 {
    let canal = |desloca: u32| {
        let v = f64::from((cor >> desloca) & 0xff) / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * canal(16) + 0.7152 * canal(8) + 0.0722 * canal(0)
}

#[cfg(test)]
mod testes {
    use super::*;

    /// O mínimo do WCAG AA para texto de tamanho comum.
    const LEGIVEL: f64 = 4.5;

    #[test]
    fn a_conta_acerta_os_extremos() {
        assert!((contraste(0x000000, 0xffffff) - 21.0).abs() < 1e-9);
        assert!((contraste(BOTAO, BOTAO) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn o_branco_no_botao_e_o_que_foi_decidido() {
        assert_eq!(format!("{:.2}", contraste(0xffffff, BOTAO)), "5.04");
        assert_eq!(format!("{:.2}", contraste(0xffffff, BOTAO_HOVER)), "6.56");
    }

    #[test]
    fn todo_texto_se_le_em_toda_superficie() {
        for superficie in [FUNDO, LATERAL, CAIXA, REALCE] {
            for texto in [
                TEXTO_FORTE,
                TEXTO,
                TEXTO_APAGADO,
                ACENTO_TEXTO,
                VERDE_TEXTO,
                ROXO_TEXTO,
            ] {
                let c = contraste(texto, superficie);
                assert!(c >= LEGIVEL, "{texto:06x} sobre {superficie:06x}: {c:.2}");
            }
        }
        assert!(contraste(ERRO_TEXTO, ERRO_FUNDO) >= LEGIVEL);
        assert!(contraste(ROXO_TEXTO, ROXO_FUNDO) >= LEGIVEL);
    }
}
