//! `amizades`: uma linha por par, com os ids em ordem. "Somos amigos" não tem direção; o que tem é
//! `pedido_de`. Recusar e desfazer apagam a linha, e ninguém fica marcado.

use rusqlite::{Result, params};

use super::{mudar, um, varios};
use crate::banco::Db;

fn par(x: i64, y: i64) -> (i64, i64) {
    (x.min(y), x.max(y))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Amizade {
    pub pedido_de: i64,
    pub amigos: bool,
}

pub fn buscar(db: &Db, x: i64, y: i64) -> Result<Option<Amizade>> {
    let (a, b) = par(x, y);
    um(
        db,
        "SELECT pedido_de, estado = 'amigos' FROM amizades WHERE a = ? AND b = ?",
        [a, b],
        |l| {
            Ok(Amizade {
                pedido_de: l.get(0)?,
                amigos: l.get(1)?,
            })
        },
    )
}

pub fn pedir(db: &Db, de: i64, para: i64, quando: i64) -> Result<usize> {
    let (a, b) = par(de, para);
    mudar(
        db,
        "INSERT INTO amizades (a, b, pedido_de, estado, criada_em) VALUES (?, ?, ?, 'pedido', ?)",
        [a, b, de, quando],
    )
}

pub fn aceitar(db: &Db, x: i64, y: i64, quando: i64) -> Result<usize> {
    let (a, b) = par(x, y);
    mudar(
        db,
        "UPDATE amizades SET estado = 'amigos', aceita_em = ? WHERE a = ? AND b = ?",
        [quando, a, b],
    )
}

pub fn apagar(db: &Db, x: i64, y: i64) -> Result<usize> {
    let (a, b) = par(x, y);
    mudar(db, "DELETE FROM amizades WHERE a = ? AND b = ?", [a, b])
}

#[derive(Debug)]
pub struct Linha {
    pub id: i64,
    pub nome: String,
    pub foto: Option<String>,
    pub enquadramento: Option<String>,
    pub turbo: bool,
    pub status: Option<String>,
    pub visto_em: Option<i64>,
    pub amigos: bool,
    pub pedido_de: i64,
    pub criada_em: i64,
}

/// Amigos, pedidos que recebi e pedidos que mandei, com a conta do outro junto.
pub fn minhas(db: &Db, usuario: i64) -> Result<Vec<Linha>> {
    varios(
        db,
        "SELECT u.id, u.apelido, u.foto, u.enquadramento, u.turbo, u.status, u.visto_em,
                am.estado = 'amigos', am.pedido_de, am.criada_em
           FROM amizades am
           JOIN usuarios u ON u.id = CASE WHEN am.a = ?1 THEN am.b ELSE am.a END
          WHERE am.a = ?1 OR am.b = ?1
          ORDER BY u.apelido COLLATE NOCASE",
        params![usuario],
        |l| {
            Ok(Linha {
                id: l.get(0)?,
                nome: l.get(1)?,
                foto: l.get(2)?,
                enquadramento: l.get(3)?,
                turbo: l.get(4)?,
                status: l.get(5)?,
                visto_em: l.get(6)?,
                amigos: l.get(7)?,
                pedido_de: l.get(8)?,
                criada_em: l.get(9)?,
            })
        },
    )
}
