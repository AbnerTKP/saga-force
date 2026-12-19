//! `salas`: as de voz e as de texto, com a ordem e a categoria de cada uma.

use rusqlite::{Result, Row, params};
use serde::Serialize;

use super::{criar, mudar, um, valor, varios};
use crate::banco::Db;

/// A linha como o `/eu` a entrega: `privada` ali é 0 ou 1, e não verdadeiro ou falso.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Sala {
    pub id: i64,
    pub nome: String,
    pub tipo: String,
    pub ordem: i64,
    pub papel: Option<String>,
    pub privada: i64,
    #[serde(rename = "categoriaId")]
    pub categoria: Option<i64>,
}

impl Sala {
    pub fn de_voz(&self) -> bool {
        self.tipo == "voz"
    }

    pub fn de_texto(&self) -> bool {
        self.tipo == "texto"
    }

    /// A sala das notas de versão, que é da Saga e não do servidor.
    pub fn de_notas(&self) -> bool {
        self.papel.as_deref() == Some("notas")
    }
}

const COLUNAS: &str = "s.id, s.nome, s.tipo, s.ordem, s.papel, s.privada, s.categoria_id";

fn ler(l: &Row<'_>) -> Result<Sala> {
    Ok(Sala {
        id: l.get(0)?,
        nome: l.get(1)?,
        tipo: l.get(2)?,
        ordem: l.get(3)?,
        papel: l.get(4)?,
        privada: l.get(5)?,
        categoria: l.get(6)?,
    })
}

/// Na ordem da barra: a de notas, as soltas, e depois categoria por categoria.
pub fn listar(db: &Db, servidor: i64) -> Result<Vec<Sala>> {
    varios(
        db,
        &format!(
            "SELECT {COLUNAS} FROM salas s
               LEFT JOIN categorias c ON c.id = s.categoria_id
              WHERE s.servidor_id = ?
              ORDER BY CASE WHEN s.papel IS NULL THEN 1 ELSE 0 END,
                       (s.categoria_id IS NOT NULL), c.ordem, c.id, s.ordem, s.id"
        ),
        [servidor],
        ler,
    )
}

#[derive(Debug)]
pub struct SalaNoResumo {
    pub id: i64,
    pub servidor: i64,
    pub tipo: String,
    pub privada: bool,
}

pub fn resumo_de_todas(db: &Db) -> Result<Vec<SalaNoResumo>> {
    varios(
        db,
        "SELECT id, servidor_id, tipo, privada FROM salas",
        [],
        |l| {
            Ok(SalaNoResumo {
                id: l.get(0)?,
                servidor: l.get(1)?,
                tipo: l.get(2)?,
                privada: l.get(3)?,
            })
        },
    )
}

pub fn buscar(db: &Db, servidor: i64, id: i64) -> Result<Option<Sala>> {
    um(
        db,
        &format!("SELECT {COLUNAS} FROM salas s WHERE s.servidor_id = ? AND s.id = ?"),
        [servidor, id],
        ler,
    )
}

pub fn com_o_nome(db: &Db, servidor: i64, nome: &str) -> Result<Option<i64>> {
    um(
        db,
        "SELECT id FROM salas WHERE servidor_id = ? AND nome = ? COLLATE NOCASE",
        params![servidor, nome],
        |l| l.get(0),
    )
}

pub fn ultima_ordem(db: &Db, servidor: i64) -> Result<Option<i64>> {
    valor(
        db,
        "SELECT MAX(ordem) FROM salas WHERE servidor_id = ?",
        [servidor],
    )
}

pub fn inserir(
    db: &Db,
    servidor: i64,
    nome: &str,
    tipo: &str,
    ordem: i64,
    papel: Option<&str>,
) -> Result<i64> {
    criar(
        db,
        "INSERT INTO salas (servidor_id, nome, tipo, ordem, papel) VALUES (?, ?, ?, ?, ?)",
        params![servidor, nome, tipo, ordem, papel],
    )
}

pub fn renomear(db: &Db, id: i64, nome: &str) -> Result<usize> {
    mudar(
        db,
        "UPDATE salas SET nome = ? WHERE id = ?",
        params![nome, id],
    )
}

pub fn apagar(db: &Db, id: i64) -> Result<usize> {
    mudar(db, "DELETE FROM salas WHERE id = ?", [id])
}

/// Para onde a sala vai quando a ordem muda.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Gaveta {
    /// O app antigo manda só os ids: a sala fica na categoria em que está.
    Igual,
    Solta,
    Categoria(i64),
}

pub fn mover(db: &Db, id: i64, ordem: i64, gaveta: Gaveta) -> Result<usize> {
    match gaveta {
        Gaveta::Igual => mudar(db, "UPDATE salas SET ordem = ? WHERE id = ?", [ordem, id]),
        Gaveta::Solta => mudar(
            db,
            "UPDATE salas SET ordem = ?, categoria_id = NULL WHERE id = ?",
            [ordem, id],
        ),
        Gaveta::Categoria(categoria) => mudar(
            db,
            "UPDATE salas SET ordem = ?, categoria_id = ? WHERE id = ?",
            [ordem, categoria, id],
        ),
    }
}

pub fn soltar_da_categoria(db: &Db, categoria: i64) -> Result<usize> {
    mudar(
        db,
        "UPDATE salas SET categoria_id = NULL WHERE categoria_id = ?",
        [categoria],
    )
}

pub fn com_o_papel(db: &Db, servidor: i64, papel: &str) -> Result<Option<i64>> {
    um(
        db,
        "SELECT id FROM salas WHERE servidor_id = ? AND papel = ?",
        params![servidor, papel],
        |l| l.get(0),
    )
}

pub fn por_nome(db: &Db, servidor: i64, nome: &str) -> Result<Option<i64>> {
    um(
        db,
        "SELECT id FROM salas WHERE servidor_id = ? AND nome = ?",
        params![servidor, nome],
        |l| l.get(0),
    )
}

pub fn virar_sala_de_notas(db: &Db, id: i64, papel: &str) -> Result<usize> {
    mudar(
        db,
        "UPDATE salas SET papel = ?, tipo = 'texto', ordem = -1, categoria_id = NULL WHERE id = ?",
        params![papel, id],
    )
}

pub fn definir_privada(db: &Db, id: i64, privada: bool) -> Result<usize> {
    mudar(
        db,
        "UPDATE salas SET privada = ? WHERE id = ?",
        params![privada, id],
    )
}
