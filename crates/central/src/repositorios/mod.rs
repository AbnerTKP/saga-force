//! O SQL, um arquivo por tabela. Aqui se lê e se escreve; quem pode e o que a tela vê são da regra,
//! uma camada acima. `tests/arquitetura.rs` falha se o SQL vazar daqui.

pub mod amizades;
pub mod cargos;
pub mod categorias;
pub mod conversas;
pub mod convites;
pub mod emails_pendentes;
pub mod membros;
pub mod mensagens;
pub mod recuperacoes;
pub mod relatos;
pub mod sala_cargos;
pub mod salas;
pub mod servidores;
pub mod sessoes;
pub mod sons;
pub mod usuarios;

use rusqlite::types::{FromSql, FromSqlResult, ValueRef};
use rusqlite::{OptionalExtension, Params, Result, Row};

use crate::banco::Db;

/// Qual das duas imagens de uma conta ou de um servidor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Papel {
    Foto,
    Banner,
}

impl Papel {
    pub fn de(texto: &str) -> Option<Self> {
        match texto {
            "foto" => Some(Papel::Foto),
            "banner" => Some(Papel::Banner),
            _ => None,
        }
    }

    /// O nome da coluna, que é também a chave no JSON do enquadramento.
    pub fn nome(self) -> &'static str {
        match self {
            Papel::Foto => "foto",
            Papel::Banner => "banner",
        }
    }
}

/// Número que o Node pode ter guardado quebrado: ele passava adiante o que vinha no pedido, e a
/// coluna `INTEGER` do SQLite aceita 1.5 do mesmo jeito.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Num(pub f64);

impl FromSql for Num {
    fn column_result(valor: ValueRef<'_>) -> FromSqlResult<Self> {
        match valor {
            ValueRef::Integer(n) => Ok(Num(n as f64)),
            _ => f64::column_result(valor).map(Num),
        }
    }
}

fn um<T>(
    db: &Db,
    sql: &str,
    valores: impl Params,
    ler: impl FnOnce(&Row<'_>) -> Result<T>,
) -> Result<Option<T>> {
    db.prepare_cached(sql)?.query_row(valores, ler).optional()
}

fn varios<T>(
    db: &Db,
    sql: &str,
    valores: impl Params,
    ler: impl FnMut(&Row<'_>) -> Result<T>,
) -> Result<Vec<T>> {
    db.prepare_cached(sql)?.query_map(valores, ler)?.collect()
}

fn existe(db: &Db, sql: &str, valores: impl Params) -> Result<bool> {
    db.prepare_cached(sql)?.exists(valores)
}

/// Para `count(*)` e `MAX`, que sempre devolvem uma linha.
fn valor<T: FromSql>(db: &Db, sql: &str, valores: impl Params) -> Result<T> {
    db.prepare_cached(sql)?.query_row(valores, |l| l.get(0))
}

/// Quantas linhas mudaram.
fn mudar(db: &Db, sql: &str, valores: impl Params) -> Result<usize> {
    db.prepare_cached(sql)?.execute(valores)
}

/// O id da linha nova.
fn criar(db: &Db, sql: &str, valores: impl Params) -> Result<i64> {
    db.prepare_cached(sql)?.insert(valores)
}
