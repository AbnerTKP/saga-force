//! Os pedidos que o servidor faz para fora: LiveKit, Giphy, Resend e GitHub. São bloqueantes, e quem
//! chama os tira da linha de execução do servidor.

use std::sync::OnceLock;
use std::time::Duration;

use serde_json::Value;
use ureq::Agent;

/// Nenhuma resposta que interessa passa disto; a única grande de verdade é o GIF, que tem o próprio
/// limite.
const RESPOSTA_MAXIMA: u64 = 16 * 1024 * 1024;

#[derive(Debug)]
pub struct Resposta {
    pub status: u16,
    pub corpo: Vec<u8>,
}

impl Resposta {
    pub fn deu_certo(&self) -> bool {
        (200..300).contains(&self.status)
    }

    pub fn json(&self) -> Option<Value> {
        serde_json::from_slice(&self.corpo).ok()
    }
}

fn agente() -> &'static Agent {
    static AGENTE: OnceLock<Agent> = OnceLock::new();
    AGENTE.get_or_init(|| {
        Agent::config_builder()
            .http_status_as_error(false)
            .user_agent("saga-servidor")
            .build()
            .into()
    })
}

fn ler(
    resposta: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
    maximo: u64,
) -> Result<Resposta, String> {
    let mut resposta = resposta.map_err(|e| e.to_string())?;
    let corpo = resposta
        .body_mut()
        .with_config()
        .limit(maximo)
        .read_to_vec()
        .map_err(|e| e.to_string())?;
    Ok(Resposta {
        status: resposta.status().as_u16(),
        corpo,
    })
}

pub fn buscar(url: &str, espera: Duration, maximo: Option<u64>) -> Result<Resposta, String> {
    let pedido = agente()
        .get(url)
        .config()
        .timeout_global(Some(espera))
        .build();
    ler(pedido.call(), maximo.unwrap_or(RESPOSTA_MAXIMA))
}

/// `cracha` vai no `Authorization: Bearer`.
pub fn mandar_json(
    url: &str,
    cracha: &str,
    corpo: &Value,
    espera: Duration,
) -> Result<Resposta, String> {
    let pedido = agente()
        .post(url)
        .header("authorization", format!("Bearer {cracha}"))
        .header("content-type", "application/json;charset=UTF-8")
        .config()
        .timeout_global(Some(espera))
        .build();
    ler(pedido.send(corpo.to_string()), RESPOSTA_MAXIMA)
}
