//! O botão "Relatar": um erro ou uma ideia. Vale até para quem não conseguiu entrar, que é justamente
//! quem pode ter um erro para contar.

use serde_json::{Value, json};

use crate::banco::Db;
use crate::erro::{Erro, Res, recusa};
use crate::js;
use crate::plataforma::exigir_dono_da_saga;
use crate::relogio::HORA;
use crate::repositorios::relatos::{self as tabela, Novo, Relato};

const TEXTO_MAXIMO: usize = 4000;
const REGISTRO_MAXIMO: usize = 60_000;
const POR_HORA: i64 = 10;
const SEM_CONTA_POR_HORA: i64 = 30;
/// Quantos a administração mostra de uma vez.
const NA_TELA: i64 = 300;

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

// --- o dono da Saga lê e decide -----------------------------------------------------------------

fn ver(r: &Relato) -> Value {
    let quem = r
        .quem
        .as_ref()
        .map(|q| json!({ "id": q.id, "apelido": q.apelido, "foto": q.foto }));
    json!({
        "id": r.id,
        "tipo": r.tipo,
        "texto": r.texto,
        "contexto": serde_json::from_str::<Value>(&r.contexto).unwrap_or_else(|_| json!({})),
        "estado": r.estado,
        "temRegistro": r.tem_registro,
        "criadoEm": r.criado_em,
        "decididoEm": r.decidido_em,
        "quem": quem,
    })
}

fn nao_existe() -> Erro {
    recusa(404, "Esse relato não existe.")
}

pub fn listar(db: &Db, quem: i64) -> Res<Vec<Value>> {
    exigir_dono_da_saga(db, quem)?;
    Ok(tabela::listar(db, NA_TELA)?.iter().map(ver).collect())
}

pub fn registro(db: &Db, quem: i64, id: i64) -> Res<String> {
    exigir_dono_da_saga(db, quem)?;
    tabela::registro(db, id)?.ok_or_else(nao_existe)
}

pub fn decidir(db: &Db, quem: i64, id: i64, estado: Option<&Value>, agora: i64) -> Res<Value> {
    exigir_dono_da_saga(db, quem)?;
    let estado = estado
        .and_then(Value::as_str)
        .filter(|e| matches!(*e, "novo" | "aceito" | "recusado" | "feito"))
        .ok_or_else(|| recusa(400, "Essa decisão não existe."))?;
    let decisao = (estado != "novo").then_some((quem, agora));
    if tabela::decidir(db, id, estado, decisao)? == 0 {
        return Err(nao_existe());
    }
    tabela::buscar(db, id)?
        .as_ref()
        .map(ver)
        .ok_or_else(nao_existe)
}
