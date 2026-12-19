//! O que vem do ambiente. São as variáveis do `.env` da Saga, com os mesmos nomes e padrões, mais
//! `ESCUTA`.

use std::path::{Path, PathBuf};

use crate::js;
use crate::pix::{self, Pix};

#[derive(Debug, Clone)]
pub struct Ajustes {
    pub porta: u16,
    /// Em que endereço escutar. Nos testes é `127.0.0.1`: em todos, o firewall do Windows pergunta.
    pub escuta: String,
    pub salas_iniciais: Vec<String>,
    pub nome_do_servidor: String,
    /// O apelido que vira dono. Vazio, o primeiro a entrar.
    pub dono: String,
    pub banco: String,
    pub arquivos: PathBuf,
    /// Onde ficam os instaladores que este servidor entrega.
    pub atualizacoes: PathBuf,
    pub giphy: String,
    pub pix: Pix,
    pub resend: String,
    pub email_de: String,
    pub resend_url: String,
    pub livekit: AjustesDoLiveKit,
    pub sem_notas: bool,
}

#[derive(Debug, Clone)]
pub struct AjustesDoLiveKit {
    pub chave: String,
    pub segredo: String,
    /// Por onde este servidor fala com ele.
    pub host: String,
    /// Por onde o app fala com ele, e o mesmo para quem chegou por HTTPS.
    pub publica: String,
    pub publica_tls: String,
}

impl Ajustes {
    /// Variável presente e vazia vale vazia, como no Node: é o que o compose manda quando a linha não
    /// está no `.env`.
    pub fn ler(var: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let ou = |nome: &str, padrao: &str| var(nome).unwrap_or_else(|| padrao.to_owned());
        let ou_vazio = |nome: &str| var(nome).unwrap_or_default();
        let (chave, segredo) = (ou_vazio("LIVEKIT_API_KEY"), ou_vazio("LIVEKIT_API_SECRET"));
        if chave.is_empty() || segredo.is_empty() {
            return Err("Defina LIVEKIT_API_KEY e LIVEKIT_API_SECRET".to_owned());
        }
        let porta = ou("PORT", "3001");
        let banco = ou("BANCO", "./dados/cantinho.db");
        let ao_lado_do_banco = |nome: &str, pasta: &str| match var(nome) {
            Some(pasta) => PathBuf::from(pasta),
            None => Path::new(&banco)
                .parent()
                .unwrap_or(Path::new(""))
                .join(pasta),
        };
        let arquivos = ao_lado_do_banco("ARQUIVOS", "arquivos");
        let atualizacoes = ao_lado_do_banco("ATUALIZACOES", "atualizacoes");
        Ok(Ajustes {
            porta: js::aparar(&porta)
                .parse()
                .map_err(|_| format!("PORT não é uma porta: {porta}"))?,
            escuta: ou("ESCUTA", "0.0.0.0"),
            salas_iniciais: ou("ROOMS", "Geral")
                .split(',')
                .map(|s| js::aparar(s).to_owned())
                .filter(|s| !s.is_empty())
                .collect(),
            nome_do_servidor: ou("SERVER_NAME", "Saga"),
            dono: ou_vazio("DONO"),
            arquivos,
            atualizacoes,
            banco,
            giphy: ou_vazio("GIPHY_KEY"),
            pix: pix::ler(
                &ou_vazio("PIX_CHAVE"),
                &ou_vazio("PIX_NOME"),
                &ou_vazio("PIX_CIDADE"),
            ),
            resend: ou_vazio("RESEND_KEY"),
            email_de: ou_vazio("EMAIL_DE"),
            resend_url: var("RESEND_URL")
                .filter(|u| !u.is_empty())
                .unwrap_or_else(|| "https://api.resend.com/emails".to_owned()),
            livekit: AjustesDoLiveKit {
                chave,
                segredo,
                host: ou("LIVEKIT_HOST", "http://localhost:7880"),
                publica: ou("LIVEKIT_PUBLIC_URL", "ws://localhost:7880"),
                publica_tls: ou_vazio("LIVEKIT_PUBLIC_URL_TLS"),
            },
            sem_notas: !ou_vazio("SEM_NOTAS").is_empty(),
        })
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn ler(vars: &[(&str, &str)]) -> Result<Ajustes, String> {
        let chaves = [("LIVEKIT_API_KEY", "k"), ("LIVEKIT_API_SECRET", "s")];
        Ajustes::ler(|nome| {
            let achada = vars.iter().chain(&chaves).find(|(n, _)| *n == nome);
            achada.map(|(_, valor)| (*valor).to_owned())
        })
    }

    #[test]
    fn os_padroes_sao_os_da_saga() {
        let a = ler(&[]).unwrap();
        assert_eq!((a.porta, a.escuta.as_str()), (3001, "0.0.0.0"));
        assert_eq!(a.salas_iniciais, ["Geral"]);
        assert_eq!(a.arquivos, Path::new("./dados/arquivos"));
        assert!(!a.sem_notas && a.pix.codigo.is_none());
    }

    #[test]
    fn o_que_vem_do_ambiente_manda() {
        let a = ler(&[
            ("ROOMS", " Geral, Jogos ,,"),
            ("BANCO", "/dados/cantinho.db"),
            ("SEM_NOTAS", "1"),
            ("RESEND_URL", ""),
        ])
        .unwrap();
        assert_eq!(a.salas_iniciais, ["Geral", "Jogos"]);
        assert_eq!(a.arquivos, Path::new("/dados/arquivos"));
        assert!(a.sem_notas);
        assert_eq!(a.resend_url, "https://api.resend.com/emails");
        assert!(ler(&[("PORT", "abc")]).is_err());
    }

    #[test]
    fn sem_as_chaves_do_livekit_nao_sobe() {
        let erro = Ajustes::ler(|_| None).unwrap_err();
        assert_eq!(erro, "Defina LIVEKIT_API_KEY e LIVEKIT_API_SECRET");
    }
}
