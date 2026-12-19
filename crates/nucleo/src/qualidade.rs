//! As qualidades da transmissão de tela e quem alcança cada uma. Espelho do `qualidades.ts` e do
//! `QUALIDADES` da Saga: o servidor reenvia a live para cada pessoa, então a banda é a mesma.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Qualidade {
    P720Q30,
    P1080Q30,
    P720Q60,
    P1080Q60,
}

impl Qualidade {
    pub const TODAS: [Self; 4] = [Self::P720Q30, Self::P1080Q30, Self::P720Q60, Self::P1080Q60];

    pub fn tamanho(self) -> (u32, u32) {
        match self {
            Self::P720Q30 | Self::P720Q60 => (1280, 720),
            Self::P1080Q30 | Self::P1080Q60 => (1920, 1080),
        }
    }

    pub fn quadros(self) -> u32 {
        match self {
            Self::P720Q30 | Self::P1080Q30 => 30,
            Self::P720Q60 | Self::P1080Q60 => 60,
        }
    }

    pub fn banda(self) -> u64 {
        match self {
            Self::P720Q30 => 2_500_000,
            Self::P1080Q30 => 5_000_000,
            Self::P720Q60 => 4_000_000,
            Self::P1080Q60 => 8_000_000,
        }
    }

    /// Quem escolhe 60 quadros quer fluidez, e a nitidez é que cede quando a cena pesa. Em 30, o
    /// contrário.
    pub fn quer_fluidez(self) -> bool {
        self.quadros() == 60
    }

    pub fn nome(self) -> &'static str {
        match self {
            Self::P720Q30 => "720p a 30",
            Self::P1080Q30 => "1080p a 30",
            Self::P720Q60 => "720p a 60",
            Self::P1080Q60 => "1080p a 60",
        }
    }

    /// Só o 720p a 30 é livre; o resto é do Berserk.
    pub fn disponiveis(berserk: bool) -> &'static [Self] {
        if berserk {
            &Self::TODAS
        } else {
            &[Self::P720Q30]
        }
    }
}

/// O maior tamanho que cabe em `teto` sem deformar nem aumentar. Sempre par, que é o que o
/// codificador aceita.
pub fn caber(original: (u32, u32), teto: (u32, u32)) -> (u32, u32) {
    let (l, a) = (u64::from(original.0.max(1)), u64::from(original.1.max(1)));
    let (tl, ta) = (u64::from(teto.0), u64::from(teto.1));
    let (l, a) = if l <= tl && a <= ta {
        (l, a)
    } else if l * ta >= a * tl {
        (tl, a * tl / l)
    } else {
        (l * ta / a, ta)
    };
    let par = |n: u64| u32::try_from((n & !1).max(2)).unwrap_or(2);
    (par(l), par(a))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn sem_berserk_so_ha_o_720p_a_30() {
        assert_eq!(Qualidade::disponiveis(false), &[Qualidade::P720Q30]);
        assert_eq!(Qualidade::disponiveis(true).len(), 4);
    }

    #[test]
    fn a_tela_cabe_inteira_sem_deformar() {
        let teto = (1920, 1080);
        assert_eq!(caber((1920, 1080), teto), (1920, 1080));
        assert_eq!(caber((1280, 720), teto), (1280, 720), "não aumenta");
        assert_eq!(caber((2560, 1440), teto), (1920, 1080));
        assert_eq!(caber((2560, 1600), teto), (1728, 1080));
        assert_eq!(caber((2560, 1080), teto), (1920, 810));
        assert_eq!(caber((1080, 1920), teto), (606, 1080), "em pé, e par");
    }

    #[test]
    fn tamanho_estranho_nao_quebra() {
        assert_eq!(caber((0, 0), (1280, 720)), (2, 2));
        assert_eq!(caber((1, 5000), (1280, 720)), (2, 720));
    }
}
