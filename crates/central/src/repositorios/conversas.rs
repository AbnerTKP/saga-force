//! `conversas` e `conversa_pessoas`: a conversa privada. É da conta, e não de um servidor.

use rusqlite::{Result, params};

use super::{criar, existe, mudar, um, varios};
use crate::banco::Db;

/// A conversa que tem exatamente estas duas pessoas.
pub fn entre(db: &Db, x: i64, y: i64) -> Result<Option<i64>> {
    um(
        db,
        "SELECT c.id
           FROM conversas c
           JOIN conversa_pessoas p ON p.conversa_id = c.id
          WHERE p.usuario_id IN (?, ?)
          GROUP BY c.id
         HAVING count(*) = 2
            AND (SELECT count(*) FROM conversa_pessoas t WHERE t.conversa_id = c.id) = 2",
        [x, y],
        |l| l.get(0),
    )
}

pub fn abrir(db: &Db, pessoas: [i64; 2], quando: i64) -> Result<i64> {
    let id = criar(db, "INSERT INTO conversas (criada_em) VALUES (?)", [quando])?;
    for pessoa in pessoas {
        mudar(
            db,
            "INSERT INTO conversa_pessoas (conversa_id, usuario_id) VALUES (?, ?)",
            [id, pessoa],
        )?;
    }
    Ok(id)
}

pub fn sou_dela(db: &Db, conversa: i64, usuario: i64) -> Result<bool> {
    existe(
        db,
        "SELECT 1 FROM conversa_pessoas WHERE conversa_id = ? AND usuario_id = ?",
        [conversa, usuario],
    )
}

/// A outra pessoa da conversa, se a conta dela ainda existe.
pub fn o_outro(db: &Db, conversa: i64, usuario: i64) -> Result<Option<i64>> {
    um(
        db,
        "SELECT usuario_id FROM conversa_pessoas WHERE conversa_id = ? AND usuario_id <> ?",
        [conversa, usuario],
        |l| l.get(0),
    )
}

#[derive(Debug, Default)]
pub struct Linha {
    pub id: i64,
    pub outro_id: i64,
    pub outro_nome: String,
    pub foto: Option<String>,
    pub enquadramento: Option<String>,
    pub turbo: bool,
    pub status: Option<String>,
    pub visto_em: Option<i64>,
    pub ultima_id: Option<i64>,
    pub ultima_texto: Option<String>,
    pub ultima_imagem: Option<String>,
    pub ultima_arquivo: Option<String>,
    pub ultima_em: Option<i64>,
    pub ultima_de: Option<i64>,
}

/// Da mais recente para a mais antiga, já com o outro e a última mensagem. Uma consulta só: uma por
/// conversa é o laço que já comeu um terço do núcleo da VPS.
pub fn minhas(db: &Db, usuario: i64) -> Result<Vec<Linha>> {
    varios(
        db,
        "SELECT c.id, u.id, u.apelido, u.foto, u.enquadramento, u.turbo, u.status, u.visto_em,
                m.id, m.texto, m.imagem, m.arquivo_nome, m.criado_em, m.usuario_id
           FROM conversa_pessoas minha
           JOIN conversas c        ON c.id = minha.conversa_id
           JOIN conversa_pessoas o ON o.conversa_id = c.id AND o.usuario_id <> minha.usuario_id
           JOIN usuarios u         ON u.id = o.usuario_id
           LEFT JOIN mensagens m   ON m.id = (SELECT id FROM mensagens
                                               WHERE conversa_id = c.id AND apagada_em IS NULL
                                               ORDER BY id DESC LIMIT 1)
          WHERE minha.usuario_id = ?
          ORDER BY COALESCE(m.criado_em, c.criada_em) DESC",
        params![usuario],
        |l| {
            Ok(Linha {
                id: l.get(0)?,
                outro_id: l.get(1)?,
                outro_nome: l.get(2)?,
                foto: l.get(3)?,
                enquadramento: l.get(4)?,
                turbo: l.get(5)?,
                status: l.get(6)?,
                visto_em: l.get(7)?,
                ultima_id: l.get(8)?,
                ultima_texto: l.get(9)?,
                ultima_imagem: l.get(10)?,
                ultima_arquivo: l.get(11)?,
                ultima_em: l.get(12)?,
                ultima_de: l.get(13)?,
            })
        },
    )
}
