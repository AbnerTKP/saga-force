//! `recuperacoes`: o código de trocar a senha, um por conta, guardado em hash.

use rusqlite::{Result, params};

use super::{mudar, um, varios};
use crate::banco::Db;

#[derive(Debug, Clone)]
pub struct Recuperacao {
    pub codigo_hash: String,
    pub criado_em: i64,
    pub expira_em: i64,
    pub erros: i64,
}

/// Toma o lugar do código anterior, e os erros voltam a zero.
pub fn guardar(
    db: &Db,
    usuario: i64,
    codigo_hash: &str,
    criado_por: Option<i64>,
    criado_em: i64,
    expira_em: i64,
) -> Result<usize> {
    mudar(
        db,
        "INSERT OR REPLACE INTO recuperacoes (usuario_id, codigo_hash, criado_por, criado_em, expira_em, erros)
         VALUES (?, ?, ?, ?, ?, 0)",
        params![usuario, codigo_hash, criado_por, criado_em, expira_em],
    )
}

pub fn da_conta(db: &Db, usuario: i64) -> Result<Option<Recuperacao>> {
    um(
        db,
        "SELECT codigo_hash, criado_em, expira_em, erros FROM recuperacoes WHERE usuario_id = ?",
        [usuario],
        |l| {
            Ok(Recuperacao {
                codigo_hash: l.get(0)?,
                criado_em: l.get(1)?,
                expira_em: l.get(2)?,
                erros: l.get(3)?,
            })
        },
    )
}

/// Soma um erro e devolve quantos são agora.
pub fn contar_erro(db: &Db, usuario: i64) -> Result<i64> {
    um(
        db,
        "UPDATE recuperacoes SET erros = erros + 1 WHERE usuario_id = ? RETURNING erros",
        [usuario],
        |l| l.get(0),
    )
    .map(Option::unwrap_or_default)
}

pub fn apagar(db: &Db, usuario: i64) -> Result<usize> {
    mudar(
        db,
        "DELETE FROM recuperacoes WHERE usuario_id = ?",
        [usuario],
    )
}

/// Conta, validade e erros das que não venceram, para o painel do dono.
pub fn validas(db: &Db, agora: i64) -> Result<Vec<(i64, i64, i64)>> {
    varios(
        db,
        "SELECT usuario_id, expira_em, erros FROM recuperacoes WHERE expira_em > ?",
        [agora],
        |l| Ok((l.get(0)?, l.get(1)?, l.get(2)?)),
    )
}
