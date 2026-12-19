//! `usuarios`: a conta, que existe acima dos servidores. Cargo, nome exibido e banimento são do
//! vínculo e moram em `membros`.

use rusqlite::{Result, Row, params};

use super::{Papel, criar, existe, mudar, um, valor, varios};
use crate::banco::Db;

#[derive(Debug, Clone)]
pub struct Conta {
    pub id: i64,
    pub apelido: String,
    pub apelido_chave: String,
    pub senha_hash: String,
    pub email: Option<String>,
    pub foto: Option<String>,
    pub banner: Option<String>,
    pub enquadramento: Option<String>,
    /// O Berserk. No banco e no que anda entre app e servidor, o nome continua sendo `turbo`.
    pub turbo: bool,
    pub dono: bool,
    pub status: Option<String>,
    pub visto_em: Option<i64>,
}

fn ler(l: &Row<'_>) -> Result<Conta> {
    Ok(Conta {
        id: l.get("id")?,
        apelido: l.get("apelido")?,
        apelido_chave: l.get("apelido_chave")?,
        senha_hash: l.get("senha_hash")?,
        email: l.get("email")?,
        foto: l.get("foto")?,
        banner: l.get("banner")?,
        enquadramento: l.get("enquadramento")?,
        turbo: l.get("turbo")?,
        dono: l.get("dono")?,
        status: l.get("status")?,
        visto_em: l.get("visto_em")?,
    })
}

pub fn por_id(db: &Db, id: i64) -> Result<Option<Conta>> {
    um(db, "SELECT * FROM usuarios WHERE id = ?", [id], ler)
}

pub fn por_chave(db: &Db, chave: &str) -> Result<Option<Conta>> {
    um(
        db,
        "SELECT * FROM usuarios WHERE apelido_chave = ?",
        [chave],
        ler,
    )
}

pub fn por_email(db: &Db, email: &str) -> Result<Option<Conta>> {
    um(db, "SELECT * FROM usuarios WHERE email = ?", [email], ler)
}

pub fn apelido_existe(db: &Db, chave: &str) -> Result<bool> {
    existe(
        db,
        "SELECT 1 FROM usuarios WHERE apelido_chave = ?",
        [chave],
    )
}

/// Toda conta nasce Berserk (`turbo = 1`), pedido do dono. O padrão da coluna continua zero: quem
/// decide é esta linha, e só ela.
pub fn inserir(
    db: &Db,
    apelido: &str,
    chave: &str,
    senha_hash: &str,
    criado_em: i64,
) -> Result<i64> {
    criar(
        db,
        "INSERT INTO usuarios (apelido, apelido_chave, senha_hash, criado_em, turbo)
         VALUES (?, ?, ?, ?, 1)",
        params![apelido, chave, senha_hash, criado_em],
    )
}

pub fn trocar_senha(db: &Db, id: i64, senha_hash: &str) -> Result<usize> {
    mudar(
        db,
        "UPDATE usuarios SET senha_hash = ? WHERE id = ?",
        params![senha_hash, id],
    )
}

pub fn email_de_outra_conta(db: &Db, email: &str, id: i64) -> Result<bool> {
    existe(
        db,
        "SELECT 1 FROM usuarios WHERE email = ? AND id <> ?",
        params![email, id],
    )
}

pub fn definir_email(db: &Db, id: i64, email: &str) -> Result<usize> {
    mudar(
        db,
        "UPDATE usuarios SET email = ? WHERE id = ?",
        params![email, id],
    )
}

pub fn trocar_imagem(db: &Db, id: i64, papel: Papel, nome: &str) -> Result<usize> {
    mudar(
        db,
        &format!("UPDATE usuarios SET {} = ? WHERE id = ?", papel.nome()),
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
            "UPDATE usuarios SET {} = ?, enquadramento = ? WHERE id = ?",
            papel.nome()
        ),
        params![nome, enquadramento, id],
    )
}

pub fn ler_enquadramento(db: &Db, id: i64) -> Result<Option<String>> {
    um(
        db,
        "SELECT enquadramento FROM usuarios WHERE id = ?",
        [id],
        |l| l.get(0),
    )
    .map(Option::flatten)
}

pub fn guardar_enquadramento(db: &Db, id: i64, enquadramento: Option<&str>) -> Result<usize> {
    mudar(
        db,
        "UPDATE usuarios SET enquadramento = ? WHERE id = ?",
        params![enquadramento, id],
    )
}

pub fn anotar_sinal(db: &Db, id: i64, agora: i64) -> Result<usize> {
    mudar(
        db,
        "UPDATE usuarios SET visto_em = ? WHERE id = ?",
        [agora, id],
    )
}

pub fn anotar_status(db: &Db, id: i64, status: &str, agora: i64) -> Result<usize> {
    mudar(
        db,
        "UPDATE usuarios SET status = ?, visto_em = ? WHERE id = ?",
        params![status, agora, id],
    )
}

pub fn apagar_sinal(db: &Db, id: i64) -> Result<usize> {
    mudar(db, "UPDATE usuarios SET visto_em = NULL WHERE id = ?", [id])
}

pub fn eh_dono(db: &Db, id: i64) -> Result<bool> {
    existe(db, "SELECT 1 FROM usuarios WHERE id = ? AND dono = 1", [id])
}

pub fn quantos_donos(db: &Db) -> Result<i64> {
    valor(db, "SELECT count(*) FROM usuarios WHERE dono = 1", [])
}

pub fn definir_dono(db: &Db, id: i64) -> Result<usize> {
    mudar(db, "UPDATE usuarios SET dono = 1 WHERE id = ?", [id])
}

pub fn definir_turbo(db: &Db, id: i64, ligado: bool) -> Result<usize> {
    mudar(
        db,
        "UPDATE usuarios SET turbo = ? WHERE id = ?",
        params![ligado, id],
    )
}

#[derive(Debug)]
pub struct ContaNaLista {
    pub id: i64,
    pub apelido: String,
    pub foto: Option<String>,
    pub turbo: bool,
    pub dono: bool,
    pub criado_em: i64,
    pub servidores: i64,
}

pub fn listar_com_contagem(db: &Db) -> Result<Vec<ContaNaLista>> {
    varios(
        db,
        "SELECT u.id, u.apelido, u.foto, u.turbo, u.dono, u.criado_em,
                (SELECT count(*) FROM membros m WHERE m.usuario_id = u.id)
           FROM usuarios u ORDER BY u.apelido COLLATE NOCASE",
        [],
        |l| {
            Ok(ContaNaLista {
                id: l.get(0)?,
                apelido: l.get(1)?,
                foto: l.get(2)?,
                turbo: l.get(3)?,
                dono: l.get(4)?,
                criado_em: l.get(5)?,
                servidores: l.get(6)?,
            })
        },
    )
}
