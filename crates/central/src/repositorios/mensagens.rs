//! `mensagens`: o que foi dito nas salas e nas conversas. Cada linha é de uma sala ou de uma
//! conversa, nunca das duas.

use rusqlite::{Result, Row, params};

use super::{criar, mudar, um, valor, varios};
use crate::banco::Db;

#[derive(Debug, Clone)]
pub struct Linha {
    pub id: i64,
    pub texto: String,
    pub imagem: Option<String>,
    pub arquivo: Option<String>,
    pub arquivo_nome: Option<String>,
    pub arquivo_bytes: Option<i64>,
    pub bot: Option<String>,
    pub criado_em: i64,
    pub usuario: Option<i64>,
    pub nome: Option<String>,
    pub foto: Option<String>,
    pub enquadramento: Option<String>,
    pub turbo: bool,
    pub id_exibido: Option<String>,
}

/// O nome é o exibido naquele servidor; numa conversa não há servidor, e fica o apelido.
const SELECT: &str = "
  SELECT m.id, m.texto, m.imagem, m.arquivo, m.arquivo_nome, m.arquivo_bytes, m.bot, m.criado_em, m.usuario_id,
         COALESCE(NULLIF(mem.nome_exibido, ''), u.apelido),
         u.foto, u.enquadramento, COALESCE(u.turbo, 0), mem.id_exibido
    FROM mensagens m
    LEFT JOIN usuarios u   ON u.id = m.usuario_id
    LEFT JOIN membros  mem ON mem.usuario_id = m.usuario_id AND mem.servidor_id = ?";

fn ler(l: &Row<'_>) -> Result<Linha> {
    Ok(Linha {
        id: l.get(0)?,
        texto: l.get(1)?,
        imagem: l.get(2)?,
        arquivo: l.get(3)?,
        arquivo_nome: l.get(4)?,
        arquivo_bytes: l.get(5)?,
        bot: l.get(6)?,
        criado_em: l.get(7)?,
        usuario: l.get(8)?,
        nome: l.get(9)?,
        foto: l.get(10)?,
        enquadramento: l.get(11)?,
        turbo: l.get(12)?,
        id_exibido: l.get(13)?,
    })
}

/// Onde a mensagem mora. Na conversa, o servidor fica de fora de propósito.
#[derive(Debug, Clone, Copy)]
pub enum Onde {
    Sala { servidor: i64, sala: i64 },
    Conversa(i64),
}

impl Onde {
    fn partes(self) -> (&'static str, Option<i64>, i64) {
        match self {
            Onde::Sala { servidor, sala } => ("sala_id", Some(servidor), sala),
            Onde::Conversa(id) => ("conversa_id", None, id),
        }
    }
}

pub fn depois_de(db: &Db, onde: Onde, id: f64, quantas: i64) -> Result<Vec<Linha>> {
    let (coluna, servidor, dono) = onde.partes();
    varios(
        db,
        &format!(
            "{SELECT} WHERE m.{coluna} = ? AND m.id > ? AND m.apagada_em IS NULL ORDER BY m.id LIMIT ?"
        ),
        params![servidor, dono, id, quantas],
        ler,
    )
}

pub fn ultimas(db: &Db, onde: Onde, quantas: i64) -> Result<Vec<Linha>> {
    let (coluna, servidor, dono) = onde.partes();
    let mut linhas = varios(
        db,
        &format!(
            "{SELECT} WHERE m.{coluna} = ? AND m.apagada_em IS NULL ORDER BY m.id DESC LIMIT ?"
        ),
        params![servidor, dono, quantas],
        ler,
    )?;
    linhas.reverse();
    Ok(linhas)
}

/// Um anexo já guardado em disco: o nome lá, o nome que a pessoa vê e o tamanho.
#[derive(Debug, Clone)]
pub struct Anexo {
    pub no_disco: String,
    pub nome: String,
    pub bytes: i64,
}

#[derive(Debug, Default)]
pub struct Nova<'a> {
    pub usuario: i64,
    pub texto: &'a str,
    pub imagem: Option<&'a str>,
    pub anexo: Option<&'a Anexo>,
    pub bot: Option<&'a str>,
    pub criado_em: i64,
}

pub fn inserir(db: &Db, onde: Onde, nova: &Nova<'_>) -> Result<i64> {
    let (sala, conversa) = match onde {
        Onde::Sala { sala, .. } => (Some(sala), None),
        Onde::Conversa(id) => (None, Some(id)),
    };
    criar(
        db,
        "INSERT INTO mensagens (sala_id, conversa_id, usuario_id, texto, imagem, arquivo, arquivo_nome,
                                arquivo_bytes, bot, criado_em)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        params![
            sala,
            conversa,
            nova.usuario,
            nova.texto,
            nova.imagem,
            nova.anexo.map(|a| &a.no_disco),
            nova.anexo.map(|a| &a.nome),
            nova.anexo.map(|a| a.bytes),
            nova.bot,
            nova.criado_em
        ],
    )
}

/// `IS NOT`, e não `<>`: a mensagem sem autor é de alguém que não sou eu, e conta.
pub fn contar_depois_de(db: &Db, onde: Onde, desde: f64, exceto: i64) -> Result<i64> {
    let (coluna, _, dono) = onde.partes();
    valor(
        db,
        &format!(
            "SELECT count(*) FROM mensagens
              WHERE {coluna} = ? AND id > ? AND usuario_id IS NOT ? AND apagada_em IS NULL"
        ),
        params![dono, desde, exceto],
    )
}

pub fn apagadas_desde(db: &Db, onde: Onde, desde: f64) -> Result<Vec<i64>> {
    let (coluna, _, dono) = onde.partes();
    varios(
        db,
        &format!("SELECT id FROM mensagens WHERE {coluna} = ? AND apagada_em >= ?"),
        params![dono, desde],
        |l| l.get(0),
    )
}

pub fn textos_da_sala(db: &Db, sala: i64) -> Result<Vec<String>> {
    varios(
        db,
        "SELECT texto FROM mensagens WHERE sala_id = ?",
        [sala],
        |l| l.get(0),
    )
}

/// Sem autor: é a Saga falando, na sala das notas.
pub fn inserir_da_saga(db: &Db, sala: i64, texto: &str, criado_em: i64) -> Result<i64> {
    criar(
        db,
        "INSERT INTO mensagens (sala_id, usuario_id, texto, criado_em) VALUES (?, NULL, ?, ?)",
        params![sala, texto, criado_em],
    )
}

#[derive(Debug)]
pub struct Resumida {
    pub id: i64,
    pub sala: Option<i64>,
    pub conversa: Option<i64>,
    pub usuario: Option<i64>,
    pub apagada: bool,
}

pub fn buscar(db: &Db, id: i64) -> Result<Option<Resumida>> {
    um(
        db,
        "SELECT id, sala_id, conversa_id, usuario_id, apagada_em IS NOT NULL FROM mensagens WHERE id = ?",
        [id],
        |l| {
            Ok(Resumida {
                id: l.get(0)?,
                sala: l.get(1)?,
                conversa: l.get(2)?,
                usuario: l.get(3)?,
                apagada: l.get(4)?,
            })
        },
    )
}

/// A linha fica, vazia: é por ela que os outros apps ficam sabendo que a mensagem saiu.
pub fn apagar(db: &Db, id: i64, por_quem: i64, quando: i64) -> Result<usize> {
    mudar(
        db,
        "UPDATE mensagens
            SET texto = '', imagem = NULL, arquivo = NULL, arquivo_nome = NULL, arquivo_bytes = NULL, bot = NULL,
                apagada_em = ?, apagada_por = ?
          WHERE id = ? AND apagada_em IS NULL",
        [quando, por_quem, id],
    )
}

#[derive(Debug)]
pub struct PorServidor {
    pub servidor: i64,
    pub total: i64,
    pub ultimos_7_dias: i64,
    pub ultima_em: Option<i64>,
}

pub fn resumo_por_servidor(db: &Db, desde: i64) -> Result<Vec<PorServidor>> {
    varios(
        db,
        "SELECT s.servidor_id, count(*), count(CASE WHEN m.criado_em >= ? THEN 1 END), max(m.criado_em)
           FROM mensagens m
           JOIN salas s ON s.id = m.sala_id
          WHERE m.apagada_em IS NULL AND s.papel IS NULL
          GROUP BY s.servidor_id",
        [desde],
        |l| {
            Ok(PorServidor {
                servidor: l.get(0)?,
                total: l.get(1)?,
                ultimos_7_dias: l.get(2)?,
                ultima_em: l.get(3)?,
            })
        },
    )
}

#[derive(Debug)]
pub struct PorSala {
    pub sala: i64,
    pub total: i64,
    pub ultima_em: Option<i64>,
}

pub fn resumo_por_sala(db: &Db, servidor: i64) -> Result<Vec<PorSala>> {
    varios(
        db,
        "SELECT m.sala_id, count(*), max(m.criado_em)
           FROM mensagens m
           JOIN salas s ON s.id = m.sala_id
          WHERE s.servidor_id = ? AND m.apagada_em IS NULL
          GROUP BY m.sala_id",
        [servidor],
        |l| {
            Ok(PorSala {
                sala: l.get(0)?,
                total: l.get(1)?,
                ultima_em: l.get(2)?,
            })
        },
    )
}
