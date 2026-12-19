//! O banco: abrir, migrar e semear. Este arquivo e `repositorios/` são os únicos que escrevem SQL.
//!
//! É o mesmo arquivo SQLite do servidor em Node, e a lista de migrações é a dele por inteiro: a
//! posição é a identidade de cada uma.

use std::collections::{BTreeMap, HashSet};
use std::sync::{Mutex, MutexGuard, PoisonError};

use rusqlite::{OpenFlags, OptionalExtension, params};

use crate::erro::{Erro, Res};
use crate::migracoes::MIGRACOES;
use crate::relogio::agora;

pub type Db = rusqlite::Connection;

/// A conexão única, como no Node. Quem a pega não espera por mais nada com ela na mão: nem rede,
/// nem disco, nem o scrypt.
pub struct Banco(Mutex<Db>);

impl Banco {
    pub fn novo(db: Db) -> Self {
        Banco(Mutex::new(db))
    }

    pub fn usar(&self) -> MutexGuard<'_, Db> {
        // Um pânico no meio de um pedido não pode derrubar todos os seguintes.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub fn abrir(caminho: &str) -> Res<Db> {
    let db = Db::open(caminho)?;
    db.set_prepared_statement_cache_capacity(160);
    db.query_row("PRAGMA journal_mode = WAL", [], |_| Ok(()))?;
    db.execute_batch("PRAGMA foreign_keys = ON; PRAGMA synchronous = NORMAL")?;
    migrar(&db)?;
    Ok(db)
}

fn migrar(db: &Db) -> Res<()> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS migracoes (n INTEGER PRIMARY KEY, aplicada_em INTEGER NOT NULL)",
    )?;
    let feitas: HashSet<i64> = db
        .prepare("SELECT n FROM migracoes")?
        .query_map([], |l| l.get(0))?
        .collect::<Result<_, _>>()?;
    for (n, sql) in (0_i64..).zip(MIGRACOES) {
        if feitas.contains(&n) {
            continue;
        }
        db.execute_batch("BEGIN")?;
        let aplicada = db.execute_batch(sql).and_then(|()| {
            db.execute(
                "INSERT INTO migracoes (n, aplicada_em) VALUES (?, ?)",
                params![n, agora()],
            )
        });
        if let Err(e) = aplicada {
            db.execute_batch("ROLLBACK")?;
            return Err(Erro::Interno(format!("migração {n} falhou: {e}")));
        }
        db.execute_batch("COMMIT")?;
    }
    Ok(())
}

/// Uma cópia inteira de um banco que pode estar em uso. Dele só se lê.
pub fn copiar(de: &str, para: &str) -> Res<()> {
    let db = Db::open_with_flags(de, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    db.execute("VACUUM INTO ?", [para])?;
    Ok(())
}

/// Quantas linhas há em cada tabela de um arquivo, sem mexer nele.
pub fn contagens(caminho: &str) -> Res<BTreeMap<String, i64>> {
    let db = Db::open_with_flags(caminho, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let tabelas: Vec<String> = db
        .prepare(
            "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
        )?
        .query_map([], |l| l.get(0))?
        .collect::<Result<_, _>>()?;
    let contar = |tabela: String| {
        let sql = format!("SELECT count(*) FROM \"{tabela}\"");
        let n = db.query_row(&sql, [], |l| l.get(0))?;
        Ok((tabela, n))
    };
    tabelas.into_iter().map(contar).collect()
}

/// O que há de errado num banco já aberto: arquivo estragado, ligação para o que não existe, ou
/// migração que este servidor não conhece, porque a Saga andou depois dele.
pub fn defeitos(db: &Db) -> Res<Vec<String>> {
    let mut achados: Vec<String> = db
        .prepare("PRAGMA integrity_check")?
        .query_map([], |l| l.get(0))?
        .collect::<Result<_, _>>()?;
    achados.retain(|a| a != "ok");
    let soltas: i64 = db.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |l| {
        l.get(0)
    })?;
    if soltas > 0 {
        achados.push(format!("{soltas} ligações para o que não existe"));
    }
    let ultima: i64 = db.query_row("SELECT max(n) + 1 FROM migracoes", [], |l| l.get(0))?;
    if ultima > MIGRACOES.len() as i64 {
        let n = MIGRACOES.len();
        achados.push(format!(
            "o banco tem {ultima} migrações e este servidor conhece {n}"
        ));
    }
    Ok(achados)
}

/// Os nomes de todo arquivo que o banco espera achar no disco.
pub fn arquivos_citados(db: &Db) -> Res<HashSet<String>> {
    let citados = db
        .prepare(
            "SELECT foto FROM usuarios UNION SELECT banner FROM usuarios
             UNION SELECT foto FROM servidores UNION SELECT banner FROM servidores
             UNION SELECT arquivo FROM sons
             UNION SELECT imagem FROM mensagens WHERE apagada_em IS NULL
             UNION SELECT arquivo FROM mensagens WHERE apagada_em IS NULL",
        )?
        .query_map([], |l| l.get::<_, Option<String>>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(citados
        .into_iter()
        .flatten()
        .filter(|nome| !nome.is_empty())
        .collect())
}

/// Garante que existe um servidor e devolve o id do primeiro, o "de casa". As salas do ambiente só
/// semeiam um servidor sem sala nenhuma: semear a cada arranque ressuscitaria a sala apagada.
pub fn garantir_servidor(db: &Db, nome: &str, salas: &[String]) -> Res<i64> {
    let ja: Option<i64> = db
        .query_row("SELECT id FROM servidores ORDER BY id LIMIT 1", [], |l| {
            l.get(0)
        })
        .optional()?;
    let id = match ja {
        Some(id) => id,
        None => {
            db.execute(
                "INSERT INTO servidores (nome, criado_em) VALUES (?, ?)",
                params![nome, agora()],
            )?;
            db.last_insert_rowid()
        }
    };
    garantir_cargos(db, id)?;

    let quantas: i64 = db.query_row(
        "SELECT count(*) FROM salas WHERE servidor_id = ?",
        [id],
        |l| l.get(0),
    )?;
    if quantas == 0 {
        for (ordem, sala) in (0_i64..).zip(salas) {
            db.execute(
                "INSERT INTO salas (servidor_id, nome, ordem, tipo) VALUES (?, ?, ?, 'voz')",
                params![id, sala, ordem],
            )?;
        }
    }
    Ok(id)
}

/// O ponto de partida de um servidor: nome, nível, cor e permissões. Não há "Dono" aqui; quem manda
/// é quem criou o servidor, e isso mora em `servidores.criado_por`.
const CARGOS_INICIAIS: [(&str, i64, Option<&str>, &str); 2] = [
    (
        "Moderador",
        50,
        Some("#3f7fe0"),
        r#"["mutar","desconectar","timeout","expulsar","gerirSons","apagarMensagens","convidar"]"#,
    ),
    ("Membro", 10, None, r#"["convidar"]"#),
];

/// Cria os cargos na primeira vez e liga quem ainda não tem cargo ao mais alto que o nível antigo
/// dele alcança. Rodar de novo não mexe no que o dono do servidor ajustou.
pub fn garantir_cargos(db: &Db, servidor: i64) -> Res<()> {
    let quantos: i64 = db.query_row(
        "SELECT count(*) FROM cargos WHERE servidor_id = ?",
        [servidor],
        |l| l.get(0),
    )?;
    if quantos == 0 {
        for (nome, nivel, cor, permissoes) in CARGOS_INICIAIS {
            db.execute(
                "INSERT INTO cargos (servidor_id, nome, cor, nivel, dono, permissoes, criado_em)
                 VALUES (?, ?, ?, ?, 0, ?, ?)",
                params![servidor, nome, cor, nivel, permissoes, agora()],
            )?;
        }
    }

    let sem_cargo: Vec<(i64, i64)> = db
        .prepare(
            "SELECT usuario_id, cargo FROM membros WHERE servidor_id = ? AND cargo_id IS NULL",
        )?
        .query_map([servidor], |l| Ok((l.get(0)?, l.get(1)?)))?
        .collect::<Result<_, _>>()?;
    for (usuario, nivel) in sem_cargo {
        db.execute(
            "UPDATE membros SET cargo_id = COALESCE(
               (SELECT id FROM cargos WHERE servidor_id = ?1 AND nivel <= ?3 ORDER BY nivel DESC, id LIMIT 1),
               (SELECT id FROM cargos WHERE servidor_id = ?1 ORDER BY nivel, id LIMIT 1))
             WHERE servidor_id = ?1 AND usuario_id = ?2",
            params![servidor, usuario, nivel],
        )?;
    }
    Ok(())
}
