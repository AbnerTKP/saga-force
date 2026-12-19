//! `convites`: os códigos que abrem a porta de um servidor.

use rusqlite::{Result, Row, params};

use super::{Num, mudar, um, valor, varios};
use crate::banco::Db;

#[derive(Debug, Clone)]
pub struct Convite {
    pub codigo: String,
    pub servidor: i64,
    pub criado_em: i64,
    pub expira_em: Option<i64>,
    pub usos: i64,
    pub max_usos: Option<Num>,
}

const COLUNAS: &str = "codigo, servidor_id, criado_em, expira_em, usos, max_usos";

fn ler(l: &Row<'_>) -> Result<Convite> {
    Ok(Convite {
        codigo: l.get(0)?,
        servidor: l.get(1)?,
        criado_em: l.get(2)?,
        expira_em: l.get(3)?,
        usos: l.get(4)?,
        max_usos: l.get(5)?,
    })
}

pub fn buscar(db: &Db, codigo: &str) -> Result<Option<Convite>> {
    um(
        db,
        &format!("SELECT {COLUNAS} FROM convites WHERE codigo = ?"),
        [codigo],
        ler,
    )
}

pub fn inserir(
    db: &Db,
    codigo: &str,
    servidor: i64,
    criado_por: i64,
    criado_em: i64,
    expira_em: i64,
    max_usos: Option<f64>,
) -> Result<usize> {
    mudar(
        db,
        "INSERT INTO convites (codigo, servidor_id, criado_por, criado_em, expira_em, max_usos)
         VALUES (?, ?, ?, ?, ?, ?)",
        params![codigo, servidor, criado_por, criado_em, expira_em, max_usos],
    )
}

pub fn do_servidor(db: &Db, servidor: i64) -> Result<Vec<Convite>> {
    varios(
        db,
        &format!("SELECT {COLUNAS} FROM convites WHERE servidor_id = ? ORDER BY criado_em DESC"),
        [servidor],
        ler,
    )
}

pub fn quantos_ativos(db: &Db, servidor: i64, agora: i64) -> Result<i64> {
    valor(
        db,
        "SELECT count(*) FROM convites
          WHERE servidor_id = ?
            AND (expira_em IS NULL OR expira_em > ?)
            AND (max_usos IS NULL OR usos < max_usos)",
        [servidor, agora],
    )
}

pub fn contar_uso(db: &Db, codigo: &str) -> Result<usize> {
    mudar(
        db,
        "UPDATE convites SET usos = usos + 1 WHERE codigo = ?",
        [codigo],
    )
}
