//! `emails_pendentes`: o endereço que alguém digitou e ainda não provou receber. Um por conta, com
//! o hash do código.

use rusqlite::{Result, params};

use super::{existe, mudar, um};
use crate::banco::Db;

#[derive(Debug, Clone)]
pub struct Pendente {
    pub email: String,
    pub codigo_hash: String,
    pub expira_em: i64,
    pub erros: i64,
}

/// Toma o lugar do pedido anterior, e os erros voltam a zero: eram contra o código velho.
pub fn guardar(
    db: &Db,
    usuario: i64,
    email: &str,
    codigo_hash: &str,
    criado_em: i64,
    expira_em: i64,
) -> Result<usize> {
    mudar(
        db,
        "INSERT OR REPLACE INTO emails_pendentes (usuario_id, email, codigo_hash, criado_em, expira_em, erros)
         VALUES (?, ?, ?, ?, ?, 0)",
        params![usuario, email, codigo_hash, criado_em, expira_em],
    )
}

pub fn da_conta(db: &Db, usuario: i64) -> Result<Option<Pendente>> {
    um(
        db,
        "SELECT email, codigo_hash, expira_em, erros FROM emails_pendentes WHERE usuario_id = ?",
        [usuario],
        |l| {
            Ok(Pendente {
                email: l.get(0)?,
                codigo_hash: l.get(1)?,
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
        "UPDATE emails_pendentes SET erros = erros + 1 WHERE usuario_id = ? RETURNING erros",
        [usuario],
        |l| l.get(0),
    )
    .map(Option::unwrap_or_default)
}

pub fn apagar(db: &Db, usuario: i64) -> Result<usize> {
    mudar(
        db,
        "DELETE FROM emails_pendentes WHERE usuario_id = ?",
        [usuario],
    )
}

/// Sem isto, duas contas esperariam pelo mesmo endereço e a segunda a confirmar levaria um erro de
/// banco no lugar de uma explicação.
pub fn de_outra_conta(db: &Db, email: &str, usuario: i64, agora: i64) -> Result<bool> {
    existe(
        db,
        "SELECT 1 FROM emails_pendentes WHERE email = ? AND usuario_id <> ? AND expira_em > ?",
        params![email, usuario, agora],
    )
}
