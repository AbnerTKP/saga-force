//! `relatos`: os erros e as ideias mandados pelo botão "Relatar".

use rusqlite::{Result, Row, params};

use super::{criar, mudar, um, valor, varios};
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

#[derive(Debug)]
pub struct Quem {
    pub id: i64,
    pub apelido: String,
    pub foto: Option<String>,
}

/// Sem o registro de erros, que é grande e só se lê de um por vez.
#[derive(Debug)]
pub struct Relato {
    pub id: i64,
    pub tipo: String,
    pub texto: String,
    pub contexto: String,
    pub estado: String,
    pub tem_registro: bool,
    pub criado_em: i64,
    pub decidido_em: Option<i64>,
    /// Nada é de quem relatou sem entrar, ou apagou a conta.
    pub quem: Option<Quem>,
}

const COM_QUEM: &str = "SELECT r.id, r.tipo, r.texto, r.contexto, r.estado, r.registro IS NOT NULL, \
     r.criado_em, r.decidido_em, u.id, u.apelido, u.foto \
     FROM relatos r LEFT JOIN usuarios u ON u.id = r.usuario_id";

fn ler(l: &Row<'_>) -> Result<Relato> {
    let quem = match l.get(8)? {
        Some(id) => Some(Quem {
            id,
            apelido: l.get(9)?,
            foto: l.get(10)?,
        }),
        None => None,
    };
    Ok(Relato {
        id: l.get(0)?,
        tipo: l.get(1)?,
        texto: l.get(2)?,
        contexto: l.get(3)?,
        estado: l.get(4)?,
        tem_registro: l.get(5)?,
        criado_em: l.get(6)?,
        decidido_em: l.get(7)?,
        quem,
    })
}

/// Os por decidir vêm antes: são eles que não podem ficar de fora do teto.
pub fn listar(db: &Db, teto: i64) -> Result<Vec<Relato>> {
    let ordem = "ORDER BY r.estado = 'novo' DESC, r.criado_em DESC, r.id DESC LIMIT ?";
    varios(db, &format!("{COM_QUEM} {ordem}"), [teto], ler)
}

pub fn buscar(db: &Db, id: i64) -> Result<Option<Relato>> {
    um(db, &format!("{COM_QUEM} WHERE r.id = ?"), [id], ler)
}

pub fn registro(db: &Db, id: i64) -> Result<Option<String>> {
    let sql = "SELECT registro FROM relatos WHERE id = ?";
    Ok(um(db, sql, [id], |l| l.get(0))?.flatten())
}

/// Com quem decidiu e quando, ou nada quando ele volta a ser novo. Devolve quantos mudaram.
pub fn decidir(db: &Db, id: i64, estado: &str, decisao: Option<(i64, i64)>) -> Result<usize> {
    let (por, em) = decisao.unzip();
    mudar(
        db,
        "UPDATE relatos SET estado = ?, decidido_por = ?, decidido_em = ? WHERE id = ?",
        params![estado, por, em, id],
    )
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
