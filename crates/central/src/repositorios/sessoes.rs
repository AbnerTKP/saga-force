//! `sessoes`: quem está com a Saga aberta. Guarda-se o hash do crachá, nunca ele.

use rusqlite::{Result, params};

use super::{mudar, um};
use crate::banco::Db;

pub fn inserir(db: &Db, token_hash: &str, usuario: i64, agora: i64) -> Result<usize> {
    mudar(
        db,
        "INSERT INTO sessoes (token_hash, usuario_id, criada_em, vista_em) VALUES (?, ?, ?, ?)",
        params![token_hash, usuario, agora, agora],
    )
}

pub fn usuario_do_token(db: &Db, token_hash: &str) -> Result<Option<i64>> {
    um(
        db,
        "SELECT usuario_id FROM sessoes WHERE token_hash = ?",
        [token_hash],
        |l| l.get(0),
    )
}

pub fn anotar_vista(db: &Db, token_hash: &str, agora: i64) -> Result<usize> {
    mudar(
        db,
        "UPDATE sessoes SET vista_em = ? WHERE token_hash = ?",
        params![agora, token_hash],
    )
}

pub fn apagar(db: &Db, token_hash: &str) -> Result<usize> {
    mudar(db, "DELETE FROM sessoes WHERE token_hash = ?", [token_hash])
}

pub fn apagar_da_conta(db: &Db, usuario: i64) -> Result<usize> {
    mudar(db, "DELETE FROM sessoes WHERE usuario_id = ?", [usuario])
}

pub fn apagar_outras_da_conta(db: &Db, usuario: i64, que_fica: &str) -> Result<usize> {
    mudar(
        db,
        "DELETE FROM sessoes WHERE usuario_id = ? AND token_hash <> ?",
        params![usuario, que_fica],
    )
}
