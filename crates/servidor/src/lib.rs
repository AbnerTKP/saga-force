//! A conversa com o servidor da Saga, que é o Node de hoje. Tudo aqui espera a resposta: chame de
//! uma thread de fundo, nunca da janela.

use nucleo::protocolo::{Cracha, Salas, Sessao};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::{fmt, time::Duration};

/// O mesmo endereço que a Saga usa.
pub const PRODUCAO: &str = "https://76.13.225.79";

#[derive(Debug, Clone, PartialEq)]
pub struct Erro {
    /// O código HTTP, ou `None` quando nem resposta houve.
    pub codigo: Option<u16>,
    pub texto: String,
}

impl Erro {
    /// A sessão não vale mais: é para voltar à tela de entrar.
    pub fn sessao_caiu(&self) -> bool {
        self.codigo == Some(401)
    }
}

impl fmt::Display for Erro {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.texto)
    }
}

impl std::error::Error for Erro {}

#[derive(Clone)]
pub struct Servidor {
    base: String,
    sessao: Option<String>,
    agente: ureq::Agent,
}

impl Servidor {
    pub fn novo(base: &str) -> Self {
        let agente = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(15)))
            // O servidor explica o erro no corpo, então o corpo interessa também no 4xx.
            .http_status_as_error(false)
            .build()
            .into();
        Self {
            base: base.trim_end_matches('/').to_owned(),
            sessao: None,
            agente,
        }
    }

    pub fn com_sessao(mut self, token: &str) -> Self {
        self.sessao = Some(token.to_owned());
        self
    }

    pub fn sessao(&self) -> Option<&str> {
        self.sessao.as_deref()
    }

    /// Entra na conta e já guarda a sessão para os próximos pedidos.
    pub fn entrar(&mut self, apelido: &str, senha: &str) -> Result<Sessao, Erro> {
        let sessao: Sessao = self.pedir(
            "/entrar",
            Some(json!({ "apelido": apelido, "senha": senha })),
        )?;
        self.sessao.clone_from(&sessao.token);
        Ok(sessao)
    }

    pub fn eu(&self) -> Result<Sessao, Erro> {
        self.pedir("/eu", None)
    }

    pub fn salas(&self) -> Result<Salas, Erro> {
        self.pedir("/rooms", None)
    }

    pub fn cracha(&self, sala: i64) -> Result<Cracha, Erro> {
        self.pedir("/token", Some(json!({ "sala": sala })))
    }

    pub fn sair(&self) -> Result<(), Erro> {
        self.pedir::<Value>("/sair", Some(json!({}))).map(drop)
    }

    /// Com corpo é POST; sem corpo, GET.
    fn pedir<T: DeserializeOwned>(&self, rota: &str, corpo: Option<Value>) -> Result<T, Erro> {
        let url = format!("{}{rota}", self.base);
        let sessao = self.sessao.as_deref();
        let resposta = match corpo {
            Some(corpo) => {
                let mut p = self.agente.post(url);
                if let Some(s) = sessao {
                    p = p.header("x-sessao", s);
                }
                p.send_json(corpo)
            }
            None => {
                let mut p = self.agente.get(url);
                if let Some(s) = sessao {
                    p = p.header("x-sessao", s);
                }
                p.call()
            }
        };
        let mut resposta = resposta.map_err(|_| Erro {
            codigo: None,
            texto: "Não consegui falar com o servidor. Confira sua internet.".into(),
        })?;
        let codigo = resposta.status().as_u16();
        let texto = resposta.body_mut().read_to_string().unwrap_or_default();
        ler(codigo, &texto)
    }
}

fn ler<T: DeserializeOwned>(codigo: u16, texto: &str) -> Result<T, Erro> {
    let erro = |texto: String| Erro {
        codigo: Some(codigo),
        texto,
    };
    if !(200..300).contains(&codigo) {
        let dito = serde_json::from_str::<Value>(texto)
            .ok()
            .and_then(|v| Some(v.get("error")?.as_str()?.to_owned()));
        return Err(erro(
            dito.unwrap_or_else(|| format!("O servidor respondeu {codigo}.")),
        ));
    }
    serde_json::from_str(texto)
        .map_err(|_| erro("O servidor respondeu algo que não entendi.".into()))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_erro_do_servidor_chega_com_as_palavras_dele() {
        let e = ler::<Salas>(401, r#"{"error":"Faça login novamente."}"#).unwrap_err();
        assert_eq!(e.texto, "Faça login novamente.");
        assert!(e.sessao_caiu());
    }

    #[test]
    fn resposta_que_nao_e_json_vira_erro_e_nao_lista_vazia() {
        assert_eq!(
            ler::<Salas>(502, "<html>").unwrap_err().texto,
            "O servidor respondeu 502."
        );
        assert!(ler::<Salas>(200, "{").is_err());
    }
}
