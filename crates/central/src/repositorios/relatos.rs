//! `relatos`: os erros e as ideias mandados pelo botão "Relatar". Por enquanto só se escreve.

use rusqlite::{Result, params};

use super::{criar, valor};
use crate::banco::Db;

#[derive(Debug)]
pub struct Novo<'a> {
    pub usuario: Option<i64>,
    pub tipo: &'a str,
    pub texto: &'a str,
    pub contexto: &'a str,
    pub registro: Option<&'a str>,
    pub criado_em: i64,
}

pub fn inserir(db: &Db, novo: &Novo<'_>) -> Result<i64> {
    criar(
        db,
        "INSERT INTO relatos (usuario_id, tipo, texto, contexto, registro, criado_em) VALUES (?, ?, ?, ?, ?, ?)",
        params![
            novo.usuario,
            novo.tipo,
            novo.texto,
            novo.contexto,
            novo.registro,
            novo.criado_em
        ],
    )
}

/// Quantos a conta mandou desde então; sem conta, quantos vieram sem ninguém.
pub fn contar_desde(db: &Db, usuario: Option<i64>, desde: i64) -> Result<i64> {
    valor(
        db,
        "SELECT count(*) FROM relatos WHERE usuario_id IS ? AND criado_em >= ?",
        params![usuario, desde],
    )
}
