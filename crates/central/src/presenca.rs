//! Online, ausente, ocupado ou offline, e o "Jogando…". Offline não se guarda: é silêncio. O app bate
//! de tempos em tempos, e quem some por noventa segundos saiu.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde_json::{Value, json};

use crate::banco::Db;
use crate::erro::{Res, recusa};
use crate::js;
use crate::relogio::{DIA, agora};
use crate::repositorios::usuarios;

const STATUS: [&str; 3] = ["online", "ausente", "ocupado"];
pub const SILENCIO_ATE_OFFLINE: i64 = 90_000;

pub fn status_de_verdade(
    guardado: Option<&str>,
    visto_em: Option<i64>,
    agora: i64,
) -> &'static str {
    match visto_em {
        Some(visto) if visto != 0 && agora - visto <= SILENCIO_ATE_OFFLINE => STATUS
            .into_iter()
            .find(|s| Some(*s) == guardado)
            .unwrap_or("online"),
        _ => "offline",
    }
}

/// O jogo aberto no computador de alguém.
#[derive(Debug, Clone, PartialEq)]
pub struct Atividade {
    nome: String,
    desde: f64,
    steam: Option<i64>,
    icone: Option<String>,
    imagem: Option<String>,
}

const NOME_MAXIMO: usize = 80;
const DESDE_MAIS_ANTIGO: i64 = 7 * DIA;

fn so_hexadecimal(texto: &str, tamanho: usize) -> bool {
    texto.len() == tamanho
        && texto
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Lê o que o app mandou. Nada quer dizer "parou de jogar".
pub fn ler_atividade(pedido: &Value, agora: i64) -> Res<Option<Atividade>> {
    if pedido.is_null() {
        return Ok(None);
    }
    let campos = pedido
        .as_object()
        .ok_or_else(|| recusa(400, "Atividade inválida."))?;
    let cru = js::texto(campos.get("nome"));
    // O nome vem do título de uma janela qualquer: controle vira espaço, e espaço não se repete.
    let palavras: Vec<&str> = cru
        .split(|c: char| js::espaco(c) || c.is_control())
        .filter(|p| !p.is_empty())
        .collect();
    let nome: String = palavras.join(" ").chars().take(NOME_MAXIMO).collect();
    if nome.is_empty() {
        return Err(recusa(400, "A atividade precisa de um nome."));
    }
    let desde = js::numero(campos.get("desde"));
    let desde = if desde.is_finite() {
        desde.clamp((agora - DESDE_MAIS_ANTIGO) as f64, agora as f64)
    } else {
        agora as f64
    };
    let steam = campos
        .get("steam")
        .and_then(Value::as_f64)
        .map(js::inteiro)
        .filter(|id| (1..1 << 31).contains(id));
    let texto = |chave| campos.get(chave).and_then(Value::as_str);
    Ok(Some(Atividade {
        nome,
        desde,
        steam,
        icone: texto("icone")
            .filter(|i| steam.is_some() && so_hexadecimal(i, 40))
            .map(str::to_owned),
        imagem: texto("imagem")
            .filter(|i| {
                i.strip_suffix(".png")
                    .is_some_and(|n| so_hexadecimal(n, 32))
            })
            .map(str::to_owned),
    }))
}

/// Quem joga o quê, e quando disse. Só na memória: ao reiniciar, o app conta de novo.
#[derive(Debug, Default)]
pub struct Atividades(Mutex<HashMap<i64, (Atividade, i64)>>);

impl Atividades {
    fn todas(&self) -> MutexGuard<'_, HashMap<i64, (Atividade, i64)>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn anotar(&self, usuario: i64, atividade: Option<Atividade>, agora: i64) {
        match atividade {
            Some(a) => self.todas().insert(usuario, (a, agora)),
            None => self.todas().remove(&usuario),
        };
    }

    /// O que mostrar ao lado do nome. Quem está offline não está jogando.
    pub fn de(&self, usuario: i64, visto_em: Option<i64>, agora: i64) -> Value {
        match self.todas().get(&usuario) {
            Some((a, em))
                if agora - em <= SILENCIO_ATE_OFFLINE
                    && status_de_verdade(None, visto_em, agora) != "offline" =>
            {
                json!({
                    "nome": a.nome, "desde": js::num(a.desde), "steam": a.steam,
                    "icone": a.icone, "imagem": a.imagem,
                })
            }
            _ => Value::Null,
        }
    }
}

/// O sinal de vida do app. Sem `status`, só renova; sem `atividade`, não mexe no jogo.
pub fn bater(
    db: &Db,
    atividades: &Atividades,
    usuario: i64,
    status: Option<&Value>,
    atividade: Option<&Value>,
) -> Res<&'static str> {
    let status = match status {
        None => None,
        Some(s) => Some(
            s.as_str()
                .filter(|s| STATUS.contains(s))
                .ok_or_else(|| recusa(400, "Status desconhecido."))?,
        ),
    };
    let agora = agora();
    let atividade = atividade.map(|a| ler_atividade(a, agora)).transpose()?;
    match status {
        None => usuarios::anotar_sinal(db, usuario, agora)?,
        Some(s) => usuarios::anotar_status(db, usuario, s, agora)?,
    };
    if let Some(a) = atividade {
        atividades.anotar(usuario, a, agora);
    }
    let conta = usuarios::por_id(db, usuario)?;
    Ok(conta.map_or("offline", |c| {
        status_de_verdade(c.status.as_deref(), c.visto_em, agora)
    }))
}

/// Saiu de propósito: offline na hora, sem esperar o silêncio.
pub fn saiu(db: &Db, atividades: &Atividades, usuario: i64) -> Res<()> {
    usuarios::apagar_sinal(db, usuario)?;
    atividades.todas().remove(&usuario);
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;

    const AGORA: i64 = 1_800_000_000_000;

    #[test]
    fn o_silencio_vira_offline_e_o_status_guardado_volta() {
        let status = |guardado, visto| status_de_verdade(guardado, visto, AGORA);
        assert_eq!(status(Some("ocupado"), Some(AGORA - 89_000)), "ocupado");
        assert_eq!(status(Some("ocupado"), Some(AGORA - 91_000)), "offline");
        assert_eq!(status(Some("ocupado"), None), "offline");
        assert_eq!(status(Some("ocupado"), Some(0)), "offline");
        assert_eq!(status(Some("qualquer"), Some(AGORA)), "online");
    }

    #[test]
    fn a_atividade_chega_limpa() {
        let a = ler_atividade(
            &json!({"nome": " Grand\u{0}Theft \n Auto ", "desde": AGORA + 5000, "steam": 570,
                    "icone": "a".repeat(40), "imagem": format!("{}.png", "b".repeat(32))}),
            AGORA,
        )
        .unwrap()
        .unwrap();
        assert_eq!(a.nome, "Grand Theft Auto");
        assert_eq!(a.desde, AGORA as f64, "o futuro não existe");
        assert_eq!(a.steam, Some(570));
        assert!(a.icone.is_some() && a.imagem.is_some());

        let b = ler_atividade(
            &json!({"nome": "x".repeat(200), "desde": 5, "steam": "570", "icone": "a".repeat(40),
                    "imagem": "../../etc/passwd"}),
            AGORA,
        )
        .unwrap()
        .unwrap();
        assert_eq!(b.nome.len(), 80);
        assert_eq!(b.desde, (AGORA - 7 * DIA) as f64);
        assert_eq!((b.steam, b.icone, b.imagem), (None, None, None));

        assert!(ler_atividade(&json!([]), AGORA).is_err());
        assert!(ler_atividade(&json!({"nome": "  "}), AGORA).is_err());
        assert_eq!(ler_atividade(&Value::Null, AGORA).unwrap(), None);
    }

    #[test]
    fn a_atividade_some_com_quem_some() {
        let atividades = Atividades::default();
        let jogo = ler_atividade(&json!({"nome": "Xadrez"}), AGORA).unwrap();
        atividades.anotar(1, jogo, AGORA);
        assert_eq!(atividades.de(1, Some(AGORA), AGORA)["nome"], "Xadrez");
        assert_eq!(atividades.de(1, None, AGORA), Value::Null, "offline");
        let depois = AGORA + 91_000;
        assert_eq!(atividades.de(1, Some(depois), depois), Value::Null);
        atividades.anotar(1, None, AGORA);
        assert_eq!(atividades.de(1, Some(AGORA), AGORA), Value::Null);
    }
}
