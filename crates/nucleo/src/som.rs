//! O que a pessoa escolheu para o som da call: o microfone dela e o volume dos outros.

use crate::audivel::Som;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Quanto do que não é voz se tira do microfone. Age em quem fala, e por isso nasce no Forte: quem
/// ouve a casa de um amigo não tem ajuste nenhum que resolva.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Supressao {
    Desligada,
    Padrao,
    #[default]
    Forte,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AjustesDoMicrofone {
    /// Vazio é o do sistema.
    pub aparelho: Option<String>,
    pub supressao: Supressao,
    /// Abaixo disto, em decibéis, nada sai para a call.
    pub corte: f32,
}

impl Default for AjustesDoMicrofone {
    fn default() -> Self {
        Self {
            aparelho: None,
            supressao: Supressao::default(),
            corte: -50.,
        }
    }
}

/// O volume de cada coisa que se ouve na call. Pessoas e lives vão pela identidade, e quem não está
/// aqui fica em 100%.
#[derive(Debug, Clone, PartialEq)]
pub struct Volumes {
    pub pessoas: BTreeMap<String, f32>,
    pub lives: BTreeMap<String, f32>,
    pub soundboard: f32,
    pub musica: f32,
}

impl Default for Volumes {
    fn default() -> Self {
        Self {
            pessoas: BTreeMap::new(),
            lives: BTreeMap::new(),
            soundboard: 1.,
            musica: 0.5,
        }
    }
}

impl Volumes {
    pub fn de(&self, som: Som, dono: &str) -> f32 {
        let da_lista = |lista: &BTreeMap<String, f32>| lista.get(dono).copied().unwrap_or(1.);
        let volume = match som {
            Som::Microfone => da_lista(&self.pessoas),
            Som::Tela => da_lista(&self.lives),
            Som::Soundboard => self.soundboard,
            Som::Musica => self.musica,
        };
        if volume.is_finite() {
            volume.clamp(0., 1.)
        } else {
            1.
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn abaixar_alguem_nao_mexe_na_live_dele_nem_no_soundboard() {
        let volumes = Volumes {
            pessoas: BTreeMap::from([("u1".into(), 0.3)]),
            soundboard: 0.8,
            ..Default::default()
        };
        assert_eq!(volumes.de(Som::Microfone, "u1"), 0.3);
        assert_eq!(volumes.de(Som::Microfone, "u2"), 1.);
        assert_eq!(volumes.de(Som::Tela, "u1"), 1.);
        assert_eq!(volumes.de(Som::Soundboard, "u1"), 0.8);
    }

    #[test]
    fn volume_estragado_no_disco_nao_emudece_nem_estoura() {
        let volumes = Volumes {
            soundboard: f32::NAN,
            musica: 7.,
            ..Default::default()
        };
        assert_eq!(volumes.de(Som::Soundboard, ""), 1.);
        assert_eq!(volumes.de(Som::Musica, ""), 1.);
    }
}
