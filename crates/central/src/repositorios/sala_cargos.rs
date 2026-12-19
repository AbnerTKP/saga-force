//! `sala_cargos`: quais cargos entram em cada sala privada.

use rusqlite::Result;

use super::{mudar, varios};
use crate::banco::Db;

pub fn da_sala(db: &Db, sala: i64) -> Result<Vec<i64>> {
    varios(
        db,
        "SELECT cargo_id FROM sala_cargos WHERE sala_id = ?",
        [sala],
        |l| l.get(0),
    )
}

/// Pares de sala e cargo, do servidor inteiro de uma vez.
pub fn do_servidor(db: &Db, servidor: i64) -> Result<Vec<(i64, i64)>> {
    varios(
        db,
        "SELECT sc.sala_id, sc.cargo_id FROM sala_cargos sc
           JOIN salas s ON s.id = sc.sala_id
          WHERE s.servidor_id = ?",
        [servidor],
        |l| Ok((l.get(0)?, l.get(1)?)),
    )
}

pub fn limpar(db: &Db, sala: i64) -> Result<usize> {
    mudar(db, "DELETE FROM sala_cargos WHERE sala_id = ?", [sala])
}

pub fn dar(db: &Db, sala: i64, cargo: i64) -> Result<usize> {
    mudar(
        db,
        "INSERT OR IGNORE INTO sala_cargos (sala_id, cargo_id) VALUES (?, ?)",
        [sala, cargo],
    )
}
