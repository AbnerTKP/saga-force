//! `cargos`: o que o dono de cada servidor desenhou. As permissões são um JSON de nomes.

use rusqlite::{Result, Row, params};

use super::membros::CargoDado;
use super::{criar, mudar, um, varios};
use crate::banco::Db;

#[derive(Debug, Clone)]
pub struct Linha {
    pub id: i64,
    pub nome: String,
    pub cor: Option<String>,
    pub nivel: i64,
    pub permissoes: String,
}

fn ler(l: &Row<'_>) -> Result<Linha> {
    Ok(Linha {
        id: l.get(0)?,
        nome: l.get(1)?,
        cor: l.get(2)?,
        nivel: l.get(3)?,
        permissoes: l.get(4)?,
    })
}

const COLUNAS: &str = "id, nome, cor, nivel, permissoes";

pub fn listar(db: &Db, servidor: i64) -> Result<Vec<Linha>> {
    varios(
        db,
        &format!("SELECT {COLUNAS} FROM cargos WHERE servidor_id = ? ORDER BY nivel DESC, id"),
        [servidor],
        ler,
    )
}

pub fn buscar(db: &Db, servidor: i64, id: i64) -> Result<Option<Linha>> {
    um(
        db,
        &format!("SELECT {COLUNAS} FROM cargos WHERE servidor_id = ? AND id = ?"),
        [servidor, id],
        ler,
    )
}

fn dado(l: &Row<'_>) -> Result<CargoDado> {
    Ok(CargoDado {
        id: l.get(0)?,
        nivel: l.get(1)?,
    })
}

/// Só id e nível de cada um, para quem não vai mostrar o cargo a ninguém.
pub fn niveis(db: &Db, servidor: i64) -> Result<Vec<CargoDado>> {
    varios(
        db,
        "SELECT id, nivel FROM cargos WHERE servidor_id = ?",
        [servidor],
        dado,
    )
}

pub fn com_o_nome(db: &Db, servidor: i64, nome: &str) -> Result<Option<i64>> {
    um(
        db,
        "SELECT id FROM cargos WHERE servidor_id = ? AND nome = ? COLLATE NOCASE",
        params![servidor, nome],
        |l| l.get(0),
    )
}

pub fn o_mais_alto(db: &Db, servidor: i64) -> Result<Option<CargoDado>> {
    um(
        db,
        "SELECT id, nivel FROM cargos WHERE servidor_id = ? ORDER BY nivel DESC, id LIMIT 1",
        [servidor],
        dado,
    )
}

pub fn o_mais_baixo(db: &Db, servidor: i64) -> Result<Option<CargoDado>> {
    um(
        db,
        "SELECT id, nivel FROM cargos WHERE servidor_id = ? ORDER BY nivel LIMIT 1",
        [servidor],
        dado,
    )
}

pub fn o_mais_baixo_exceto(db: &Db, servidor: i64, cargo: i64) -> Result<Option<CargoDado>> {
    um(
        db,
        "SELECT id, nivel FROM cargos WHERE servidor_id = ? AND id != ? ORDER BY nivel LIMIT 1",
        [servidor, cargo],
        dado,
    )
}

/// O que se escreve num cargo, novo ou editado.
#[derive(Debug)]
pub struct Dados<'a> {
    pub nome: &'a str,
    pub cor: Option<&'a str>,
    pub nivel: i64,
    pub permissoes: &'a str,
}

pub fn inserir(db: &Db, servidor: i64, dados: &Dados<'_>, criado_em: i64) -> Result<i64> {
    criar(
        db,
        "INSERT INTO cargos (servidor_id, nome, cor, nivel, dono, permissoes, criado_em)
         VALUES (?, ?, ?, ?, 0, ?, ?)",
        params![
            servidor,
            dados.nome,
            dados.cor,
            dados.nivel,
            dados.permissoes,
            criado_em
        ],
    )
}

pub fn atualizar(db: &Db, id: i64, dados: &Dados<'_>) -> Result<usize> {
    mudar(
        db,
        "UPDATE cargos SET nome = ?, cor = ?, nivel = ?, permissoes = ? WHERE id = ?",
        params![dados.nome, dados.cor, dados.nivel, dados.permissoes, id],
    )
}

pub fn apagar(db: &Db, id: i64) -> Result<usize> {
    mudar(db, "DELETE FROM cargos WHERE id = ?", [id])
}
