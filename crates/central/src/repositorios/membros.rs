//! `membros`: o vínculo da pessoa com o servidor, que guarda cargo, nome exibido, identificador,
//! banimento e castigo. A leitura junta a conta, o servidor e o cargo numa linha só.

use rusqlite::{Result, Row, params};

use super::{Num, mudar, um, varios};
use crate::banco::Db;

#[derive(Debug, Clone)]
pub struct Linha {
    pub id: i64,
    pub apelido: String,
    pub nome: String,
    pub foto: Option<String>,
    pub banner: Option<String>,
    pub enquadramento: Option<String>,
    pub dono_da_saga: bool,
    pub turbo: bool,
    pub status: Option<String>,
    pub visto_em: Option<i64>,
    pub entrou_em: Option<i64>,
    pub banido_em: Option<i64>,
    pub banido_por: Option<String>,
    pub silenciado_ate: Option<Num>,
    pub id_exibido: Option<String>,
    pub criou_o_servidor: bool,
    pub cargo: Option<CargoDaLinha>,
}

#[derive(Debug, Clone)]
pub struct CargoDaLinha {
    pub id: i64,
    pub nome: Option<String>,
    pub cor: Option<String>,
    pub nivel: i64,
    pub permissoes: String,
}

const SELECT: &str = "
  SELECT u.id, u.apelido, u.foto, u.banner, u.enquadramento, u.dono, u.status, u.visto_em, u.turbo,
         m.entrou_em, m.banido_em, m.banido_por, m.silenciado_ate, m.id_exibido, m.cargo_id,
         c.nome AS cargo_nome, c.cor AS cargo_cor, COALESCE(c.nivel, 0) AS cargo_nivel,
         COALESCE(c.permissoes, '') AS cargo_permissoes,
         COALESCE(s.criado_por = m.usuario_id, 0) AS criou_o_servidor,
         COALESCE(NULLIF(m.nome_exibido, ''), u.apelido) AS nome
    FROM membros m
    JOIN usuarios u ON u.id = m.usuario_id
    JOIN servidores s ON s.id = m.servidor_id
    LEFT JOIN cargos c ON c.id = m.cargo_id";

fn ler(l: &Row<'_>) -> Result<Linha> {
    let cargo = match l.get("cargo_id")? {
        None => None,
        Some(id) => Some(CargoDaLinha {
            id,
            nome: l.get("cargo_nome")?,
            cor: l.get("cargo_cor")?,
            nivel: l.get("cargo_nivel")?,
            permissoes: l.get("cargo_permissoes")?,
        }),
    };
    Ok(Linha {
        id: l.get("id")?,
        apelido: l.get("apelido")?,
        nome: l.get("nome")?,
        foto: l.get("foto")?,
        banner: l.get("banner")?,
        enquadramento: l.get("enquadramento")?,
        dono_da_saga: l.get("dono")?,
        turbo: l.get("turbo")?,
        status: l.get("status")?,
        visto_em: l.get("visto_em")?,
        entrou_em: l.get("entrou_em")?,
        banido_em: l.get("banido_em")?,
        banido_por: l.get("banido_por")?,
        silenciado_ate: l.get("silenciado_ate")?,
        id_exibido: l.get("id_exibido")?,
        criou_o_servidor: l.get("criou_o_servidor")?,
        cargo,
    })
}

pub fn buscar(db: &Db, servidor: i64, usuario: i64) -> Result<Option<Linha>> {
    um(
        db,
        &format!("{SELECT} WHERE m.servidor_id = ? AND m.usuario_id = ?"),
        [servidor, usuario],
        ler,
    )
}

pub fn listar(db: &Db, servidor: i64) -> Result<Vec<Linha>> {
    varios(
        db,
        &format!("{SELECT} WHERE m.servidor_id = ? ORDER BY c.nivel DESC, nome COLLATE NOCASE"),
        [servidor],
        ler,
    )
}

/// O cargo que se dá a alguém: a linha e o nível dela, que a coluna antiga `cargo` ainda guarda.
#[derive(Debug, Clone, Copy)]
pub struct CargoDado {
    pub id: Option<i64>,
    pub nivel: i64,
}

pub fn inserir(
    db: &Db,
    servidor: i64,
    usuario: i64,
    cargo: CargoDado,
    entrou_em: i64,
) -> Result<usize> {
    mudar(
        db,
        "INSERT INTO membros (servidor_id, usuario_id, cargo, cargo_id, entrou_em) VALUES (?, ?, ?, ?, ?)",
        params![servidor, usuario, cargo.nivel, cargo.id, entrou_em],
    )
}

pub fn apagar(db: &Db, servidor: i64, usuario: i64) -> Result<usize> {
    mudar(
        db,
        "DELETE FROM membros WHERE servidor_id = ? AND usuario_id = ?",
        [servidor, usuario],
    )
}

pub fn qualquer_servidor(db: &Db, usuario: i64) -> Result<Option<i64>> {
    um(
        db,
        "SELECT servidor_id FROM membros WHERE usuario_id = ? LIMIT 1",
        [usuario],
        |l| l.get(0),
    )
}

#[derive(Debug)]
pub struct Vinculo {
    pub servidor: i64,
    pub usuario: i64,
    pub banido: bool,
    pub cargo: Option<i64>,
    pub status: Option<String>,
    pub visto_em: Option<i64>,
}

pub fn vinculos_com_presenca(db: &Db) -> Result<Vec<Vinculo>> {
    varios(
        db,
        "SELECT m.servidor_id, m.usuario_id, m.banido_em IS NOT NULL, m.cargo_id, u.status, u.visto_em
           FROM membros m
           JOIN usuarios u ON u.id = m.usuario_id",
        [],
        |l| {
            Ok(Vinculo {
                servidor: l.get(0)?,
                usuario: l.get(1)?,
                banido: l.get(2)?,
                cargo: l.get(3)?,
                status: l.get(4)?,
                visto_em: l.get(5)?,
            })
        },
    )
}

/// Nada se a pessoa não tem vínculo; senão, se está banida.
pub fn banido(db: &Db, servidor: i64, usuario: i64) -> Result<Option<bool>> {
    um(
        db,
        "SELECT banido_em IS NOT NULL FROM membros WHERE servidor_id = ? AND usuario_id = ?",
        [servidor, usuario],
        |l| l.get(0),
    )
}

pub fn mudar_nome_exibido(
    db: &Db,
    servidor: i64,
    usuario: i64,
    nome: Option<&str>,
) -> Result<usize> {
    mudar(
        db,
        "UPDATE membros SET nome_exibido = ? WHERE servidor_id = ? AND usuario_id = ?",
        params![nome, servidor, usuario],
    )
}

pub fn definir_id_exibido(db: &Db, servidor: i64, usuario: i64, id: Option<&str>) -> Result<usize> {
    mudar(
        db,
        "UPDATE membros SET id_exibido = ? WHERE servidor_id = ? AND usuario_id = ?",
        params![id, servidor, usuario],
    )
}

pub fn definir_cargo(db: &Db, servidor: i64, usuario: i64, cargo: CargoDado) -> Result<usize> {
    mudar(
        db,
        "UPDATE membros SET cargo_id = ?, cargo = ? WHERE servidor_id = ? AND usuario_id = ?",
        params![cargo.id, cargo.nivel, servidor, usuario],
    )
}

pub fn banir(db: &Db, servidor: i64, usuario: i64, quando: i64, por_quem: &str) -> Result<usize> {
    mudar(
        db,
        "UPDATE membros SET banido_em = ?, banido_por = ? WHERE servidor_id = ? AND usuario_id = ?",
        params![quando, por_quem, servidor, usuario],
    )
}

pub fn desbanir(db: &Db, servidor: i64, usuario: i64) -> Result<usize> {
    mudar(
        db,
        "UPDATE membros SET banido_em = NULL, banido_por = NULL WHERE servidor_id = ? AND usuario_id = ?",
        [servidor, usuario],
    )
}

pub fn silenciar_ate(db: &Db, servidor: i64, usuario: i64, quando: Option<i64>) -> Result<usize> {
    mudar(
        db,
        "UPDATE membros SET silenciado_ate = ? WHERE servidor_id = ? AND usuario_id = ?",
        params![quando, servidor, usuario],
    )
}

pub fn trocar_cargo_de_todos(
    db: &Db,
    servidor: i64,
    antigo: i64,
    novo: CargoDado,
) -> Result<usize> {
    mudar(
        db,
        "UPDATE membros SET cargo_id = ?, cargo = ? WHERE servidor_id = ? AND cargo_id = ?",
        params![novo.id, novo.nivel, servidor, antigo],
    )
}
