//! `servidores`: o nome, as imagens e quem criou cada um.

use rusqlite::{Result, Row, params};

use super::{Papel, criar, mudar, um, valor, varios};
use crate::banco::Db;

#[derive(Debug, Clone)]
pub struct Servidor {
    pub id: i64,
    pub nome: String,
    pub foto: Option<String>,
    pub banner: Option<String>,
    pub enquadramento: Option<String>,
    pub criado_em: i64,
    pub criado_por: Option<i64>,
}

fn ler(l: &Row<'_>) -> Result<Servidor> {
    Ok(Servidor {
        id: l.get("id")?,
        nome: l.get("nome")?,
        foto: l.get("foto")?,
        banner: l.get("banner")?,
        enquadramento: l.get("enquadramento")?,
        criado_em: l.get("criado_em")?,
        criado_por: l.get("criado_por")?,
    })
}

pub fn buscar(db: &Db, id: i64) -> Result<Option<Servidor>> {
    um(db, "SELECT * FROM servidores WHERE id = ?", [id], ler)
}

pub fn quantos(db: &Db) -> Result<i64> {
    valor(db, "SELECT count(*) FROM servidores", [])
}

pub fn inserir(db: &Db, nome: &str, criado_em: i64, criado_por: i64) -> Result<i64> {
    criar(
        db,
        "INSERT INTO servidores (nome, criado_em, criado_por) VALUES (?, ?, ?)",
        params![nome, criado_em, criado_por],
    )
}

pub fn renomear(db: &Db, id: i64, nome: &str) -> Result<usize> {
    mudar(
        db,
        "UPDATE servidores SET nome = ? WHERE id = ?",
        params![nome, id],
    )
}

pub fn trocar_imagem(db: &Db, id: i64, papel: Papel, nome: &str) -> Result<usize> {
    mudar(
        db,
        &format!("UPDATE servidores SET {} = ? WHERE id = ?", papel.nome()),
        params![nome, id],
    )
}

pub fn trocar_imagem_e_enquadramento(
    db: &Db,
    id: i64,
    papel: Papel,
    nome: Option<&str>,
    enquadramento: Option<&str>,
) -> Result<usize> {
    mudar(
        db,
        &format!(
            "UPDATE servidores SET {} = ?, enquadramento = ? WHERE id = ?",
            papel.nome()
        ),
        params![nome, enquadramento, id],
    )
}

pub fn ler_enquadramento(db: &Db, id: i64) -> Result<Option<String>> {
    um(
        db,
        "SELECT enquadramento FROM servidores WHERE id = ?",
        [id],
        |l| l.get(0),
    )
    .map(Option::flatten)
}

pub fn guardar_enquadramento(db: &Db, id: i64, enquadramento: Option<&str>) -> Result<usize> {
    mudar(
        db,
        "UPDATE servidores SET enquadramento = ? WHERE id = ?",
        params![enquadramento, id],
    )
}

pub fn quem_criou(db: &Db, id: i64) -> Result<Option<i64>> {
    um(
        db,
        "SELECT criado_por FROM servidores WHERE id = ?",
        [id],
        |l| l.get(0),
    )
    .map(Option::flatten)
}

pub fn definir_quem_criou(db: &Db, id: i64, usuario: i64) -> Result<usize> {
    mudar(
        db,
        "UPDATE servidores SET criado_por = ? WHERE id = ?",
        [usuario, id],
    )
}

#[derive(Debug)]
pub struct ComCriador {
    pub servidor: Servidor,
    pub criador_apelido: Option<String>,
    pub criador_foto: Option<String>,
}

const COM_CRIADOR: &str = "
  SELECT s.*, u.apelido AS criador_apelido, u.foto AS criador_foto
    FROM servidores s
    LEFT JOIN usuarios u ON u.id = s.criado_por";

fn ler_com_criador(l: &Row<'_>) -> Result<ComCriador> {
    Ok(ComCriador {
        servidor: ler(l)?,
        criador_apelido: l.get("criador_apelido")?,
        criador_foto: l.get("criador_foto")?,
    })
}

pub fn todos(db: &Db) -> Result<Vec<ComCriador>> {
    varios(
        db,
        &format!("{COM_CRIADOR} ORDER BY s.id"),
        [],
        ler_com_criador,
    )
}

pub fn buscar_com_criador(db: &Db, id: i64) -> Result<Option<ComCriador>> {
    um(
        db,
        &format!("{COM_CRIADOR} WHERE s.id = ?"),
        [id],
        ler_com_criador,
    )
}

pub fn do_usuario(db: &Db, usuario: i64) -> Result<Vec<Servidor>> {
    varios(
        db,
        "SELECT s.* FROM servidores s
           JOIN membros m ON m.servidor_id = s.id
          WHERE m.usuario_id = ? AND m.banido_em IS NULL
          ORDER BY m.entrou_em, s.id",
        [usuario],
        ler,
    )
}
