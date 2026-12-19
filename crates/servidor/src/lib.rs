//! A conversa com o servidor da Saga, que é o Node de hoje. Tudo aqui espera a resposta: chame de
//! uma thread de fundo, nunca da janela.

mod atualizacao;
mod rotas;

use serde::de::DeserializeOwned;
use serde_json::Value;
use std::{
    fmt,
    io::{self, Read},
    time::Duration,
};

pub use atualizacao::Nova;
pub use rotas::{Acao, Imagem, Quem};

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

    /// Faltou rede, ou o servidor está reiniciando: daqui a pouco pode dar certo.
    pub fn passa(&self) -> bool {
        self.codigo.is_none_or(|c| c == 429 || c >= 500)
    }

    fn pela_metade() -> Self {
        Self {
            codigo: None,
            texto: "O servidor respondeu algo que não entendi. Tente de novo.".into(),
        }
    }

    fn sem_rede() -> Self {
        Self {
            codigo: None,
            texto: "Não consegui falar com o servidor. Confira sua internet.".into(),
        }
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
    /// O servidor da Saga em que se está, que vai em todo pedido.
    grupo: Option<i64>,
    agente: ureq::Agent,
}

/// O maior corpo que se aceita de volta: é o teto do servidor para um arquivo, com folga.
const MAIOR_RESPOSTA: u64 = 128 * 1024 * 1024;

impl Servidor {
    pub fn novo(base: &str) -> Self {
        let agente = ureq::Agent::config_builder()
            .timeout_connect(Some(Duration::from_secs(10)))
            .timeout_recv_response(Some(Duration::from_secs(20)))
            // O servidor explica o erro no corpo, então o corpo interessa também no 4xx.
            .http_status_as_error(false)
            .build()
            .into();
        Self {
            base: base.trim_end_matches('/').to_owned(),
            sessao: None,
            grupo: None,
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

    pub fn base(&self) -> &str {
        &self.base
    }

    pub fn grupo(&self) -> Option<i64> {
        self.grupo
    }

    /// Os próximos pedidos são sobre este servidor da Saga.
    pub fn no_servidor(&mut self, grupo: Option<i64>) {
        self.grupo = grupo;
    }

    /// O endereço de uma foto, de um som ou de um anexo, pelo nome que o servidor deu.
    pub fn url_do_arquivo(&self, nome: &str) -> String {
        format!("{}/arquivos/{nome}", self.base)
    }

    /// Baixa de qualquer lugar. A sessão nunca vai junto: o endereço pode ser de fora.
    pub fn baixar(&self, url: &str) -> Result<Vec<u8>, Erro> {
        let mut resposta = self.agente.get(url).call().map_err(|_| Erro::sem_rede())?;
        let codigo = resposta.status().as_u16();
        if !(200..300).contains(&codigo) {
            return Err(Erro {
                codigo: Some(codigo),
                texto: format!("Não consegui baixar ({codigo})."),
            });
        }
        resposta
            .body_mut()
            .with_config()
            .limit(MAIOR_RESPOSTA)
            .read_to_vec()
            .map_err(|_| Erro::sem_rede())
    }

    fn pedir<T: DeserializeOwned>(
        &self,
        metodo: &str,
        rota: &str,
        corpo: Option<Value>,
    ) -> Result<T, Erro> {
        let pedido = self.pedido(metodo, rota);
        let resposta = match corpo {
            Some(corpo) => self.agente.run(
                pedido
                    .header("content-type", "application/json")
                    .body(corpo.to_string())
                    .map_err(|_| Erro::pela_metade())?,
            ),
            None => self
                .agente
                .run(pedido.body(()).map_err(|_| Erro::pela_metade())?),
        };
        responder(resposta.map_err(|_| Erro::sem_rede())?)
    }

    /// Manda um arquivo inteiro no corpo, contando quanto já foi (de 0 a 1).
    fn subir(
        &self,
        rota: &str,
        tipo: &str,
        bytes: Vec<u8>,
        progresso: impl Fn(f32) + Send + Sync + 'static,
    ) -> Result<Value, Erro> {
        let total = bytes.len();
        let corpo = Contado {
            resto: io::Cursor::new(bytes),
            total: total.max(1) as f32,
            progresso: Box::new(progresso),
        };
        let pedido = self
            .pedido("POST", rota)
            .header("content-type", tipo)
            .header("content-length", total.to_string())
            .body(ureq::SendBody::from_owned_reader(corpo))
            .map_err(|_| Erro::pela_metade())?;
        let resposta = self.agente.run(pedido).map_err(|_| Erro {
            codigo: None,
            texto: "A conexão caiu no meio do envio.".into(),
        })?;
        responder(resposta)
    }

    fn pedido(&self, metodo: &str, rota: &str) -> ureq::http::request::Builder {
        let mut pedido = ureq::http::Request::builder()
            .method(metodo)
            .uri(format!("{}{rota}", self.base));
        if let Some(sessao) = &self.sessao {
            pedido = pedido.header("x-sessao", sessao);
        }
        if let Some(grupo) = self.grupo {
            pedido = pedido.header("x-servidor", grupo.to_string());
        }
        pedido
    }
}

struct Contado {
    resto: io::Cursor<Vec<u8>>,
    total: f32,
    progresso: Box<dyn Fn(f32) + Send + Sync>,
}

impl Read for Contado {
    fn read(&mut self, destino: &mut [u8]) -> io::Result<usize> {
        let lidos = self.resto.read(destino)?;
        (self.progresso)(self.resto.position() as f32 / self.total);
        Ok(lidos)
    }
}

fn responder<T: DeserializeOwned>(
    mut resposta: ureq::http::Response<ureq::Body>,
) -> Result<T, Erro> {
    let codigo = resposta.status().as_u16();
    let texto = resposta
        .body_mut()
        .with_config()
        .limit(MAIOR_RESPOSTA)
        .read_to_string()
        .unwrap_or_default();
    ler(codigo, &texto)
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
    serde_json::from_str(texto).map_err(|_| Erro::pela_metade())
}

#[cfg(test)]
mod testes {
    use super::*;
    use nucleo::protocolo::Salas;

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
