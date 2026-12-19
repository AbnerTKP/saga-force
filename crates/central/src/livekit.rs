//! O que a Saga pede ao LiveKit: o crachá de quem entra na call e cinco chamadas do RoomService. São
//! poucas, e feitas à mão para não trazer a biblioteca inteira.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use hmac::{Hmac, KeyInit, Mac};
use serde_json::{Value, json};
use sha2::Sha256;

use crate::ajustes::AjustesDoLiveKit;
use crate::codigos::acaso;
use crate::participantes::{Participante, SalaViva};
use crate::rede;
use crate::relogio::agora;

const ESPERA: Duration = Duration::from_secs(10);
const CRACHA_VALE: i64 = 12 * 60 * 60;

/// Por quanto vale o que o LiveKit disse. Com cinco pessoas de app aberto são dezenas de pedidos por
/// segundo, e a VPS tem um núcleo.
const LEMBRAR: i64 = 1000;

pub type Falha = String;

fn assinar(segredo: &str, carga: &Value) -> String {
    let corpo = format!(
        "{}.{}",
        URL_SAFE_NO_PAD.encode(r#"{"alg":"HS256"}"#),
        URL_SAFE_NO_PAD.encode(carga.to_string())
    );
    let mut mac = Hmac::<Sha256>::new_from_slice(segredo.as_bytes())
        .expect("o HMAC aceita chave de qualquer tamanho");
    mac.update(corpo.as_bytes());
    let assinatura = URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes());
    format!("{corpo}.{assinatura}")
}

/// O que se lembra de uma pergunta: a resposta, quando veio e se a última tentativa falhou. Falhando,
/// fica a resposta velha: um soluço do LiveKit não pode esvaziar a barra de todo mundo.
struct Caixa<T> {
    /// Quem pergunta segura a vez; os outros esperam e levam a mesma resposta.
    vez: tokio::sync::Mutex<()>,
    dentro: Mutex<Lembranca<T>>,
}

struct Lembranca<T> {
    em: i64,
    valor: Arc<Vec<T>>,
    falhou: bool,
}

impl<T> Default for Caixa<T> {
    fn default() -> Self {
        Caixa {
            vez: tokio::sync::Mutex::default(),
            dentro: Mutex::new(Lembranca {
                em: 0,
                valor: Arc::default(),
                falhou: false,
            }),
        }
    }
}

impl<T> Caixa<T> {
    fn dentro(&self) -> MutexGuard<'_, Lembranca<T>> {
        self.dentro.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn fresca(&self) -> Option<Arc<Vec<T>>> {
        let l = self.dentro();
        (agora() - l.em < LEMBRAR).then(|| l.valor.clone())
    }

    async fn lembrar(&self, buscar: impl Future<Output = Result<Vec<T>, Falha>>) -> Arc<Vec<T>> {
        if let Some(valor) = self.fresca() {
            return valor;
        }
        let _vez = self.vez.lock().await;
        if let Some(valor) = self.fresca() {
            return valor;
        }
        let veio = buscar.await;
        let mut l = self.dentro();
        l.falhou = veio.is_err();
        if let Ok(valor) = veio {
            l.valor = Arc::new(valor);
        }
        l.em = agora();
        l.valor.clone()
    }

    fn esquecer(&self) {
        self.dentro().em = 0;
    }
}

pub struct LiveKit {
    ajustes: AjustesDoLiveKit,
    base: String,
    salas: Caixa<SalaViva>,
    gente: Mutex<HashMap<String, Arc<Caixa<Participante>>>>,
}

impl LiveKit {
    pub fn novo(ajustes: AjustesDoLiveKit) -> Self {
        let host = ajustes.host.trim_end_matches('/');
        let base = match host.strip_prefix("ws") {
            Some(resto) => format!("http{resto}"),
            None => host.to_owned(),
        };
        LiveKit {
            base,
            ajustes,
            salas: Caixa::default(),
            gente: Mutex::default(),
        }
    }

    /// O endereço que o app usa. Quem chegou por HTTPS precisa do `wss`: uma página segura não abre
    /// conexão sem cifra.
    pub fn endereco(&self, por_https: bool) -> &str {
        if por_https && !self.ajustes.publica_tls.is_empty() {
            &self.ajustes.publica_tls
        } else {
            &self.ajustes.publica
        }
    }

    /// O crachá de quem entra. Não traz `canPublishSources`: a regra de quem pode publicar o quê é a
    /// do app, e um crachá mais fechado do que ele derrubaria a câmera no meio da call.
    pub fn cracha(&self, identidade: &str, nome: &str, sala: &str) -> String {
        let segundos = agora() / 1000;
        assinar(
            &self.ajustes.segredo,
            &json!({
                "video": {
                    "room": sala, "roomJoin": true, "roomCreate": true, "canPublish": true,
                    "canSubscribe": true, "canPublishData": true, "canUpdateOwnMetadata": true,
                },
                "name": nome,
                "iss": self.ajustes.chave,
                "sub": identidade,
                "nbf": segundos,
                "exp": segundos + CRACHA_VALE,
            }),
        )
    }

    async fn chamar(&self, metodo: &str, permissao: Value, pedido: Value) -> Result<Value, Falha> {
        let url = format!("{}/twirp/livekit.RoomService/{metodo}", self.base);
        let segundos = agora() / 1000;
        let cracha = assinar(
            &self.ajustes.segredo,
            &json!({
                "video": permissao, "iss": self.ajustes.chave, "nbf": segundos, "exp": segundos + 600,
            }),
        );
        let resposta =
            tokio::task::spawn_blocking(move || rede::mandar_json(&url, &cracha, &pedido, ESPERA))
                .await
                .map_err(|e| e.to_string())??;
        if !resposta.deu_certo() {
            return Err(format!(
                "o LiveKit respondeu {} a {metodo}",
                resposta.status
            ));
        }
        resposta
            .json()
            .ok_or_else(|| format!("o LiveKit respondeu a {metodo} algo que não é JSON"))
    }

    async fn na_sala(&self, metodo: &str, sala: &str, pedido: Value) -> Result<Value, Falha> {
        let permissao = json!({ "roomAdmin": true, "room": sala });
        self.chamar(metodo, permissao, pedido).await
    }

    pub async fn listar_salas(&self) -> Result<Vec<SalaViva>, Falha> {
        let r = self
            .chamar("ListRooms", json!({ "roomList": true }), json!({}))
            .await?;
        let salas = r.get("rooms").and_then(Value::as_array);
        Ok(salas.into_iter().flatten().map(SalaViva::ler).collect())
    }

    pub async fn listar_gente(&self, sala: &str) -> Result<Vec<Participante>, Falha> {
        let pedido = json!({ "room": sala });
        let r = self.na_sala("ListParticipants", sala, pedido).await?;
        let gente = r.get("participants").and_then(Value::as_array);
        Ok(gente.into_iter().flatten().map(Participante::ler).collect())
    }

    pub async fn tirar(&self, sala: &str, identidade: &str) -> Result<(), Falha> {
        let pedido = json!({ "room": sala, "identity": identidade });
        self.na_sala("RemoveParticipant", sala, pedido).await?;
        Ok(())
    }

    pub async fn mutar(&self, sala: &str, identidade: &str, faixa: &str) -> Result<(), Falha> {
        let pedido =
            json!({ "room": sala, "identity": identidade, "trackSid": faixa, "muted": true });
        self.na_sala("MutePublishedTrack", sala, pedido).await?;
        Ok(())
    }

    /// Um recado pela própria call, com entrega garantida (o padrão do `kind`).
    pub async fn mandar_recado(
        &self,
        sala: &str,
        identidade: &str,
        recado: &Value,
    ) -> Result<(), Falha> {
        let pedido = json!({
            "room": sala,
            "data": STANDARD.encode(recado.to_string()),
            "destinationIdentities": [identidade],
            "topic": "saga",
            "nonce": STANDARD.encode(acaso::<16>()),
        });
        self.na_sala("SendData", sala, pedido).await?;
        Ok(())
    }

    // --- o que se lembra por um segundo ---

    pub async fn salas_vivas(&self) -> Arc<Vec<SalaViva>> {
        self.salas.lembrar(self.listar_salas()).await
    }

    /// Se a última pergunta sobre as salas ficou sem resposta. O bot não troca de anfitrião nem solta
    /// a fila por causa de um silêncio que é do LiveKit, e não da call.
    pub fn salas_falharam(&self) -> bool {
        self.salas.dentro().falhou
    }

    pub async fn gente_da_sala(&self, sala: &str) -> Arc<Vec<Participante>> {
        let caixa = self.gente().entry(sala.to_owned()).or_default().clone();
        caixa.lembrar(self.listar_gente(sala)).await
    }

    fn gente(&self) -> MutexGuard<'_, HashMap<String, Arc<Caixa<Participante>>>> {
        self.gente.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Depois de tirar alguém: a barra tem de mostrar isso na próxima leitura, e não daqui a pouco.
    pub fn esquecer(&self) {
        self.salas.esquecer();
        for caixa in self.gente().values() {
            caixa.esquecer();
        }
    }
}

#[cfg(test)]
mod testes {
    use std::cell::Cell;

    use super::*;

    fn livekit(host: &str, tls: &str) -> LiveKit {
        LiveKit::novo(AjustesDoLiveKit {
            chave: "chave".to_owned(),
            segredo: "segredo".to_owned(),
            host: host.to_owned(),
            publica: "ws://aberto".to_owned(),
            publica_tls: tls.to_owned(),
        })
    }

    #[test]
    fn a_assinatura_e_a_do_jwt() {
        // Conferida com `crypto.createHmac('sha256', 'segredo')` do Node.
        let cracha = assinar("segredo", &json!({"iss": "chave"}));
        let partes: Vec<&str> = cracha.split('.').collect();
        assert_eq!(partes[0], "eyJhbGciOiJIUzI1NiJ9");
        assert_eq!(partes[1], "eyJpc3MiOiJjaGF2ZSJ9");
        assert_eq!(partes[2], "KlWWIUu9aj5n0fz1V18BYBFbVJQaAceMgQ5PgXo9Smw");
    }

    #[test]
    fn o_endereco_cifrado_e_de_quem_chegou_cifrado() {
        let com = livekit("ws://x:7880/", "wss://fechado");
        assert_eq!(com.base, "http://x:7880");
        assert_eq!(com.endereco(true), "wss://fechado");
        assert_eq!(com.endereco(false), "ws://aberto");
        assert_eq!(livekit("http://x", "").endereco(true), "ws://aberto");
    }

    #[tokio::test]
    async fn quem_pergunta_junto_leva_a_mesma_resposta() {
        let caixa: Caixa<i64> = Caixa::default();
        let idas = Cell::new(0);
        let buscar = || async {
            idas.set(idas.get() + 1);
            tokio::task::yield_now().await;
            Ok(vec![idas.get()])
        };
        let (a, b) = tokio::join!(caixa.lembrar(buscar()), caixa.lembrar(buscar()));
        assert_eq!((a[0], b[0], idas.get()), (1, 1, 1));

        caixa.esquecer();
        let velha = caixa.lembrar(async { Err("caiu".to_owned()) }).await;
        assert_eq!(velha[0], 1, "falhando, fica a última resposta");
        assert!(caixa.dentro().falhou);
        caixa.esquecer();
        assert_eq!(caixa.lembrar(buscar()).await[0], 2);
        assert!(!caixa.dentro().falhou);
    }
}
