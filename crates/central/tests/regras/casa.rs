//! Um servidor com gente dentro, para os testes começarem já na parte que interessa.

use std::fmt::Debug;

use central::banco::{self, Db};
use central::cargos;
use central::contas::Conta;
use central::erro::{Erro, Recusa, Res};
use central::membros::{self, Membro};
use central::repositorios::usuarios;
use rusqlite::params;
use serde_json::{Value, json};

pub struct Casa {
    pub db: Db,
    pub id: i64,
}

impl Casa {
    pub fn com(salas: &[&str]) -> Self {
        let db = banco::abrir(":memory:").unwrap();
        let salas: Vec<String> = salas.iter().map(|s| (*s).to_owned()).collect();
        let id = banco::garantir_servidor(&db, "Casa", &salas).unwrap();
        Casa { db, id }
    }

    pub fn nova() -> Self {
        Self::com(&["Geral"])
    }

    /// Uma conta sem senha nenhuma: calcular o scrypt de cada uma custaria mais que o teste.
    pub fn conta(&self, apelido: &str) -> Conta {
        let chave = apelido.to_lowercase();
        let id = usuarios::inserir(&self.db, apelido, &chave, "sem senha", 1).unwrap();
        usuarios::por_id(&self.db, id).unwrap().unwrap()
    }

    /// A conta já dentro do servidor. Quem entra primeiro fica sendo quem o criou.
    pub fn entra(&self, apelido: &str) -> Membro {
        self.entra_com_dono(apelido, None)
    }

    pub fn entra_com_dono(&self, apelido: &str, dono: Option<&str>) -> Membro {
        membros::garantir(&self.db, self.id, &self.conta(apelido), dono).unwrap()
    }

    pub fn de_novo(&self, quem: &Membro) -> Membro {
        membros::buscar(&self.db, self.id, quem.id)
            .unwrap()
            .unwrap()
    }

    pub fn cargo(&self, nome: &str) -> i64 {
        let todos = cargos::listar(&self.db, self.id).unwrap();
        todos.iter().find(|c| c.nome == nome).unwrap().id
    }

    /// Veste alguém de moderador, por ordem de quem criou o servidor.
    pub fn promove(&self, dono: &Membro, quem: &Membro) -> Membro {
        let cargo = self.cargo("Moderador");
        membros::definir_cargo(&self.db, self.id, dono.id, quem.id, cargo).unwrap()
    }

    pub fn faz(&self, sql: &str) {
        self.db.execute_batch(sql).unwrap();
    }

    pub fn conta_linhas(&self, tabela: &str) -> i64 {
        let sql = format!("SELECT count(*) FROM {tabela}");
        self.db.query_row(&sql, [], |l| l.get(0)).unwrap()
    }
}

#[track_caller]
pub fn recusa<T: Debug>(r: Res<T>) -> Recusa {
    match r {
        Err(Erro::Recusa(r)) => r,
        outro => panic!("devia ter recusado, e veio {outro:?}"),
    }
}

/// Recusou com este status e dizendo isto.
#[track_caller]
pub fn recusou<T: Debug>(r: Res<T>, status: u16, trecho: &str) {
    let r = recusa(r);
    assert_eq!(r.status, status, "{}", r.mensagem);
    assert!(
        r.mensagem.contains(trecho),
        "\"{}\" não diz \"{trecho}\"",
        r.mensagem
    );
}

pub fn textos(mensagens: &[Value]) -> Vec<&str> {
    mensagens
        .iter()
        .map(|m| m["texto"].as_str().unwrap())
        .collect()
}

/// Escreve direto na tabela, com a hora que o teste quer. Sem autor, quem fala é a Saga.
pub fn escrever(db: &Db, sala: i64, autor: Option<i64>, texto: &str, em: i64) -> i64 {
    db.execute(
        "INSERT INTO mensagens (sala_id, usuario_id, texto, criado_em) VALUES (?, ?, ?, ?)",
        params![sala, autor, texto, em],
    )
    .unwrap();
    db.last_insert_rowid()
}

pub fn id(valor: &Value) -> i64 {
    valor["id"].as_i64().unwrap()
}

pub fn nome(valor: &str) -> Option<Value> {
    Some(json!(valor))
}
