//! `categorias`: as gavetas em que as salas se agrupam na barra.

use rusqlite::{Result, Row, params};
use serde::Serialize;

use super::{criar, mudar, um, valor, varios};
use crate::banco::Db;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Categoria {
    pub id: i64,
    pub nome: String,
    pub ordem: i64,
}

fn ler(l: &Row<'_>) -> Result<Categoria> {
    Ok(Categoria {
        id: l.get(0)?,
        nome: l.get(1)?,
        ordem: l.get(2)?,
    })
}

pub fn listar(db: &Db, servidor: i64) -> Result<Vec<Categoria>> {
    varios(
        db,
        "SELECT id, nome, ordem FROM categorias WHERE servidor_id = ? ORDER BY ordem, id",
        [servidor],
        ler,
    )
}

pub fn buscar(db: &Db, servidor: i64, id: i64) -> Result<Option<Categoria>> {
    um(
        db,
        "SELECT id, nome, ordem FROM categorias WHERE servidor_id = ? AND id = ?",
        [servidor, id],
        ler,
    )
}

pub fn com_o_nome(db: &Db, servidor: i64, nome: &str) -> Result<Option<i64>> {
    um(
        db,
        "SELECT id FROM categorias WHERE servidor_id = ? AND nome = ? COLLATE NOCASE",
        params![servidor, nome],
        |l| l.get(0),
    )
}

pub fn ultima_ordem(db: &Db, servidor: i64) -> Result<Option<i64>> {
    valor(
        db,
        "SELECT MAX(ordem) FROM categorias WHERE servidor_id = ?",
        [servidor],
    )
}

pub fn inserir(db: &Db, servidor: i64, nome: &str, ordem: i64, criado_em: i64) -> Result<i64> {
    criar(
        db,
        "INSERT INTO categorias (servidor_id, nome, ordem, criado_em) VALUES (?, ?, ?, ?)",
        params![servidor, nome, ordem, criado_em],
    )
}

pub fn renomear(db: &Db, id: i64, nome: &str) -> Result<usize> {
    mudar(
        db,
        "UPDATE categorias SET nome = ? WHERE id = ?",
        params![nome, id],
    )
}

pub fn apagar(db: &Db, id: i64) -> Result<usize> {
    mudar(db, "DELETE FROM categorias WHERE id = ?", [id])
}

pub fn mover(db: &Db, id: i64, ordem: i64) -> Result<usize> {
    mudar(
        db,
        "UPDATE categorias SET ordem = ? WHERE id = ?",
        [ordem, id],
    )
}
