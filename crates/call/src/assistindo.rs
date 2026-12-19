//! Que live se assiste. A escolha vale enquanto a live está no ar, e ainda um pouco depois: quem
//! transmite troca de janela, ou cai e volta, e ninguém precisa clicar em "Assistir" de novo.

use std::time::{Duration, Instant};

/// Passado isto, a live que começa já é outra, e entra nela quem quiser.
const VOLTA: Duration = Duration::from_secs(60);

#[derive(Debug, Default)]
pub(crate) struct Escolha {
    quem: Option<String>,
    /// De quem era a live que sumiu, e quando.
    sumiu: Option<(String, Instant)>,
}

impl Escolha {
    pub(crate) fn escolher(&mut self, quem: Option<String>) {
        *self = Self { quem, sumiu: None };
    }

    pub(crate) fn quem(&self) -> Option<&str> {
        self.quem.as_deref()
    }

    /// A live que saiu do ar fecha o palco; a que voltou logo o abre.
    pub(crate) fn conferir(&mut self, no_ar: impl Fn(&str) -> bool, agora: Instant) {
        if let Some(quem) = self.quem.take_if(|quem| !no_ar(quem)) {
            self.sumiu = Some((quem, agora));
        }
        self.sumiu.take_if(|(_, quando)| agora - *quando > VOLTA);
        if let Some((quem, _)) = self.sumiu.take_if(|(quem, _)| no_ar(quem)) {
            self.quem = Some(quem);
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_live_que_volta_logo_continua_escolhida() {
        let (agora, segundos) = (Instant::now(), Duration::from_secs);
        let mut escolha = Escolha::default();
        escolha.escolher(Some("u2".into()));
        escolha.conferir(|quem| quem == "u2", agora);
        assert_eq!(escolha.quem(), Some("u2"));
        escolha.conferir(|_| false, agora);
        assert_eq!(escolha.quem(), None, "o palco fecha sozinho");
        // A live de outro não abre nada.
        escolha.conferir(|quem| quem == "u3", agora + segundos(5));
        assert_eq!(escolha.quem(), None);
        escolha.conferir(|quem| quem == "u2", agora + segundos(10));
        assert_eq!(escolha.quem(), Some("u2"));
    }

    #[test]
    fn a_live_que_demora_a_voltar_ja_e_outra() {
        let agora = Instant::now();
        let mut escolha = Escolha::default();
        escolha.escolher(Some("u2".into()));
        escolha.conferir(|_| false, agora);
        escolha.conferir(|_| true, agora + VOLTA + Duration::from_secs(1));
        assert_eq!(escolha.quem(), None);
    }

    #[test]
    fn quem_sai_da_live_nao_volta_a_ela() {
        let agora = Instant::now();
        let mut escolha = Escolha::default();
        escolha.escolher(Some("u2".into()));
        escolha.conferir(|_| false, agora);
        escolha.escolher(None);
        escolha.conferir(|_| true, agora);
        assert_eq!(escolha.quem(), None);
    }
}
