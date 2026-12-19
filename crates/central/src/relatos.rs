//! O botão "Relatar": um erro ou uma ideia. Vale até para quem não conseguiu entrar, que é justamente
//! quem pode ter um erro para contar.

use serde_json::{Value, json};

use crate::banco::Db;
use crate::erro::{Res, recusa};
use crate::js;
use crate::relogio::HORA;
use crate::repositorios::relatos::{self as tabela, Novo};

const TEXTO_MAXIMO: usize = 4000;
const REGISTRO_MAXIMO: usize = 60_000;
const POR_HORA: i64 = 10;
const SEM_CONTA_POR_HORA: i64 = 30;

/// Os quatro campos que se espera, cortados. O resto do que vier no contexto não é guardado.
fn limpar_contexto(contexto: Option<&Value>) -> Value {
    let curto = |chave: &str, maximo| {
        contexto
            .and_then(|c| c.get(chave))
            .and_then(Value::as_str)
            .map(|v| js::comeco(js::aparar(v), maximo))
    };
    json!({
        "versao": curto("versao", 20),
        "sistema": curto("sistema", 20),
        "servidor": curto("servidor", 60),
        "tela": curto("tela", 80),
    })
}

/// Guarda e devolve o id do relato.
pub fn relatar(db: &Db, usuario: Option<i64>, pedido: &Value, agora: i64) -> Res<i64> {
    let texto_de = |chave: &str| pedido.get(chave).and_then(Value::as_str);
    let tipo = texto_de("tipo")
        .filter(|t| matches!(*t, "erro" | "melhoria"))
        .ok_or_else(|| recusa(400, "Diga se é um erro ou uma ideia de melhoria."))?;
    let texto = js::aparar(texto_de("texto").unwrap_or(""));
    if js::tamanho(texto) < 3 {
        return Err(recusa(
            400,
            "Conte o que aconteceu, com pelo menos algumas palavras.",
        ));
    }
    if js::tamanho(texto) > TEXTO_MAXIMO {
        return Err(recusa(
            400,
            format!("O relato passa de {TEXTO_MAXIMO} caracteres."),
        ));
    }
    let teto = if usuario.is_some() {
        POR_HORA
    } else {
        SEM_CONTA_POR_HORA
    };
    if tabela::contar_desde(db, usuario, agora - HORA)? >= teto {
        return Err(recusa(
            429,
            "Muitos relatos em pouco tempo — tente de novo daqui a pouco.",
        ));
    }
    let contexto = limpar_contexto(pedido.get("contexto")).to_string();
    // Do registro interessa o fim: é o que aconteceu por último.
    let registro = texto_de("registro")
        .filter(|r| !js::aparar(r).is_empty())
        .map(|r| js::fim(r, REGISTRO_MAXIMO));
    Ok(tabela::inserir(
        db,
        &Novo {
            usuario,
            tipo,
            texto,
            contexto: &contexto,
            registro,
            criado_em: agora,
        },
    )?)
}
