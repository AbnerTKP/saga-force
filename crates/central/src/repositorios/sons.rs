//! `sons`: o soundboard de um servidor. Quem subiu vem por `LEFT JOIN`: apagar a conta não leva os
//! sons dela embora.

use rusqlite::{Result, Row, params};
use serde::Serialize;

use super::{criar, existe, mudar, um, valor, varios};
use crate::banco::Db;

/// Vai para o app como está no banco, com `criado_em` escrito assim.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Som {
    pub id: i64,
    pub nome: String,
    pub arquivo: String,
    pub criado_em: i64,
    #[serde(rename = "porQuem")]
    pub por_quem: Option<String>,
}

const SELECT: &str = "
  SELECT s.id, s.nome, s.arquivo, s.criado_em, COALESCE(NULLIF(m.nome_exibido, ''), u.apelido)
    FROM sons s
    LEFT JOIN usuarios u ON u.id = s.enviado_por
    LEFT JOIN membros  m ON m.usuario_id = s.enviado_por AND m.servidor_id = s.servidor_id";

fn ler(l: &Row<'_>) -> Result<Som> {
    Ok(Som {
        id: l.get(0)?,
        nome: l.get(1)?,
        arquivo: l.get(2)?,
        criado_em: l.get(3)?,
        por_quem: l.get(4)?,
    })
}

pub fn listar(db: &Db, servidor: i64) -> Result<Vec<Som>> {
    varios(
        db,
        &format!("{SELECT} WHERE s.servidor_id = ? ORDER BY s.nome COLLATE NOCASE"),
        [servidor],
        ler,
    )
}

pub fn buscar(db: &Db, servidor: i64, id: i64) -> Result<Option<Som>> {
    um(
        db,
        &format!("{SELECT} WHERE s.servidor_id = ? AND s.id = ?"),
        [servidor, id],
        ler,
    )
}

pub fn quantos(db: &Db, servidor: i64) -> Result<i64> {
    valor(
        db,
        "SELECT count(*) FROM sons WHERE servidor_id = ?",
        [servidor],
    )
}

pub fn tem_o_nome(db: &Db, servidor: i64, nome: &str) -> Result<bool> {
    existe(
        db,
        "SELECT 1 FROM sons WHERE servidor_id = ? AND nome = ? COLLATE NOCASE",
        params![servidor, nome],
    )
}

pub fn inserir(
    db: &Db,
    servidor: i64,
    nome: &str,
    arquivo: &str,
    enviado_por: i64,
    criado_em: i64,
) -> Result<i64> {
    criar(
        db,
        "INSERT INTO sons (servidor_id, nome, arquivo, enviado_por, criado_em) VALUES (?, ?, ?, ?, ?)",
        params![servidor, nome, arquivo, enviado_por, criado_em],
    )
}

pub fn apagar(db: &Db, servidor: i64, id: i64) -> Result<usize> {
    mudar(
        db,
        "DELETE FROM sons WHERE servidor_id = ? AND id = ?",
        [servidor, id],
    )
}
