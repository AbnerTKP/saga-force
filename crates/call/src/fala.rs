//! Quem está falando, medido do som que passa por aqui. O servidor da voz também diz, mas depois: medido
//! na Saga contra a produção, 394 ms da primeira sílaba ao aviso dele, e 267 ms medindo o que chega.

/// Acima disto é voz, e não o chiado de um microfone aberto: os 0,02 da Saga (`niveis.ts`), em decibéis.
const LIMIAR: f32 = -34.;
/// Entre uma sílaba e outra o som some, e o anel piscaria. Em blocos de dez milissegundos.
const SEGURA: u32 = 50;

#[derive(Debug, Default)]
pub(crate) struct Fala {
    faltam: u32,
}

impl Fala {
    /// Ouve mais dez milissegundos, e diz se a pessoa começou ou parou de falar neles.
    pub(crate) fn ouvir(&mut self, nivel: f32) -> Option<bool> {
        let antes = self.faltam > 0;
        self.faltam = if nivel > LIMIAR {
            SEGURA
        } else {
            self.faltam.saturating_sub(1)
        };
        let agora = self.faltam > 0;
        (agora != antes).then_some(agora)
    }

    /// O som acabou no meio da fala. Diz se havia alguém falando.
    pub(crate) fn calar(&mut self) -> bool {
        std::mem::take(&mut self.faltam) > 0
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_anel_acende_na_hora_e_nao_pisca_entre_as_silabas() {
        let mut fala = Fala::default();
        assert_eq!(fala.ouvir(-60.), None, "o chiado não acende");
        assert_eq!(fala.ouvir(-20.), Some(true));
        for _ in 1..SEGURA {
            assert_eq!(fala.ouvir(-60.), None);
        }
        assert_eq!(fala.ouvir(-60.), Some(false));
        assert_eq!(fala.ouvir(-60.), None);
    }
}
