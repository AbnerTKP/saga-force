use central::banco::{abrir, garantir_cargos, garantir_servidor};
use central::migracoes::MIGRACOES;
use rusqlite::Connection;
use sha2::{Digest, Sha256};

use crate::casa::Casa;

/// A impressão digital de cada migração, a mesma do `banco.test.mjs` da Saga. Migração é reconhecida
/// pela posição: uma editada, ou posta no meio, faria a produção dar por aplicada outra que nunca
/// rodou. Migração nova entra no fim, com a linha dela aqui.
const IMPRESSOES: [&str; 61] = [
    "126b42e2e45f",
    "a6c1b7bcd4c5",
    "d43c7810259e",
    "fcb5b554a160",
    "9e76db943e5d",
    "d85d3c798a4a",
    "78e4601defeb",
    "a2cbe6c4eacf",
    "8b0535660d75",
    "89541d4a2506",
    "dc92e35733c9",
    "828329d3702c",
    "86a198ad22f7",
    "b8d9e085c8e1",
    "665cf2b3ada3",
    "b82ab7deb06c",
    "c7478768ae58",
    "def5e5aab371",
    "393600a0c9a2",
    "7e000e21d81b",
    "e47efb98833d",
    "bf5bffec61bd",
    "90125bd0e30a",
    "a9415f3e8440",
    "0fced285c329",
    "51329ea7751a",
    "75910a23ea2f",
    "dbaf4d092025",
    "4debb0eb4e71",
    "df3844962f6e",
    "82e31b667a97",
    "97d33f11bb13",
    "23b2a587c3d1",
    "9b6bdf868462",
    "a6bfb898802f",
    "5efe47c844b8",
    "4d5b7607bb97",
    "f9821b9fa74e",
    "40758e8a6181",
    "9661609923c8",
    "63a23738c8ea",
    "736605861bd8",
    "8b80fe8fe26d",
    "a481cf46ecbf",
    "f4956d3de868",
    "f662e6ee6ae3",
    "c6e3e0e2aadd",
    "8807ab302e98",
    "e179f2754686",
    "fdc7af335ba5",
    "9a67840b39d7",
    "5c0713c5ea71",
    "8a01e8cc0053",
    "ba4840732bf2",
    "9a26490a93b0",
    "ebc5a9ec323b",
    "515a01a2c443",
    "93906f078740",
    "6fe331481858",
    "21d03fa19595",
    "febe497e425e",
];

fn digital(sql: &str) -> String {
    let hash = Sha256::digest(sql.as_bytes());
    hash.iter().take(6).map(|b| format!("{b:02x}")).collect()
}

#[test]
fn nenhuma_migracao_ja_publicada_mudou() {
    let daqui: Vec<String> = MIGRACOES.iter().map(|sql| digital(sql)).collect();
    assert_eq!(daqui, IMPRESSOES);
}

#[test]
fn abrir_de_novo_nao_repete_migracao_nem_perde_nada() {
    let pasta = std::env::temp_dir().join(format!("central-banco-{}", std::process::id()));
    std::fs::create_dir_all(&pasta).unwrap();
    let caminho = pasta.join("teste.db");
    let caminho = caminho.to_str().unwrap();
    for _ in 0..2 {
        let db = abrir(caminho).unwrap();
        garantir_servidor(&db, "Casa", &["Geral".to_owned()]).unwrap();
        let contar = |tabela: &str| -> i64 {
            let sql = format!("SELECT count(*) FROM {tabela}");
            db.query_row(&sql, [], |l| l.get(0)).unwrap()
        };
        assert_eq!(contar("migracoes"), MIGRACOES.len() as i64);
        assert_eq!((contar("servidores"), contar("salas")), (1, 1));
    }
    std::fs::remove_dir_all(&pasta).unwrap();
}

/// Relaxar um `NOT NULL` no SQLite é refazer a tabela copiando tudo: a migração mais perigosa que há.
#[test]
fn refazer_a_tabela_de_mensagens_nao_perde_o_que_foi_dito() {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch("PRAGMA foreign_keys = ON").unwrap();
    let refazer = MIGRACOES
        .iter()
        .position(|sql| sql.contains("mensagens_nova"))
        .unwrap();
    for sql in &MIGRACOES[..refazer] {
        db.execute_batch(sql).unwrap();
    }
    db.execute_batch(
        "INSERT INTO servidores (nome, criado_em) VALUES ('Casa', 1);
         INSERT INTO salas (servidor_id, nome, ordem) VALUES (1, 'Geral', 0);
         INSERT INTO usuarios (apelido, apelido_chave, senha_hash, criado_em) VALUES ('T', 't', 'x', 1);
         INSERT INTO mensagens (sala_id, usuario_id, texto, arquivo, arquivo_nome, arquivo_bytes, criado_em, apagada_em, apagada_por)
         VALUES (1, 1, 'com anexo', 'a.bin', 'foto.png', 123, 2000, NULL, NULL),
                (1, 1, '', NULL, NULL, NULL, 3000, 3500, 1),
                (1, NULL, 'da Saga', NULL, NULL, NULL, 4000, NULL, NULL)",
    )
    .unwrap();
    let tudo = || -> Vec<String> {
        let sql = "SELECT json_array(id, sala_id, usuario_id, texto, arquivo, arquivo_nome, arquivo_bytes, criado_em, apagada_em, apagada_por)
                     FROM mensagens ORDER BY id";
        let mut consulta = db.prepare(sql).unwrap();
        let linhas = consulta.query_map([], |l| l.get(0)).unwrap();
        linhas.map(Result::unwrap).collect()
    };
    let antes = tudo();
    db.execute_batch("BEGIN").unwrap();
    db.execute_batch(MIGRACOES[refazer]).unwrap();
    db.execute_batch("COMMIT").unwrap();
    assert_eq!(tudo(), antes);

    // A mensagem mora num lugar só, e quem garante é o banco.
    db.execute_batch("INSERT INTO conversas (criada_em) VALUES (1)")
        .unwrap();
    for (sala, conversa) in [("NULL", "NULL"), ("1", "1")] {
        let sql = format!(
            "INSERT INTO mensagens (sala_id, conversa_id, texto, criado_em) VALUES ({sala}, {conversa}, 'x', 1)"
        );
        let erro = db.execute_batch(&sql).unwrap_err().to_string();
        assert!(erro.contains("CHECK"), "{erro}");
    }
}

#[test]
fn o_que_o_dono_ajustou_sobrevive_ao_reinicio() {
    let casa = Casa::com(&["Geral", "Jogos", "Filmes"]);
    casa.faz(
        "UPDATE servidores SET nome = 'Renomeado';
         DELETE FROM salas WHERE nome = 'Filmes';
         UPDATE cargos SET nome = 'Xerife' WHERE nivel = 50",
    );
    let salas = ["Geral", "Jogos", "Filmes"].map(str::to_owned);
    assert_eq!(
        garantir_servidor(&casa.db, "Casa", &salas).unwrap(),
        casa.id
    );
    let nome: String = casa
        .db
        .query_row("SELECT nome FROM servidores", [], |l| l.get(0))
        .unwrap();
    assert_eq!(nome, "Renomeado");
    assert_eq!(casa.conta_linhas("salas"), 2);
    assert_eq!(casa.conta_linhas("cargos"), 2);
    casa.cargo("Xerife");
}

#[test]
fn quem_e_de_antes_dos_cargos_ganha_o_que_o_nivel_antigo_alcanca() {
    let casa = Casa::nova();
    let contas = ["a", "b", "c"].map(|a| casa.conta(a).id);
    for (id, nivel) in contas.into_iter().zip([100, 50, 10]) {
        casa.faz(&format!(
            "INSERT INTO membros (servidor_id, usuario_id, cargo, entrou_em) VALUES ({}, {id}, {nivel}, 1)",
            casa.id
        ));
    }
    garantir_cargos(&casa.db, casa.id).unwrap();
    let mut consulta = casa
        .db
        .prepare(
            "SELECT c.nome FROM membros m JOIN cargos c ON c.id = m.cargo_id ORDER BY m.usuario_id",
        )
        .unwrap();
    let cargos: Vec<String> = consulta
        .query_map([], |l| l.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(cargos, ["Moderador", "Moderador", "Membro"]);
}

#[test]
fn apagar_leva_junto_o_que_e_daquilo() {
    let casa = Casa::nova();
    casa.entra("abner");
    casa.faz(
        "INSERT INTO mensagens (sala_id, usuario_id, texto, criado_em) VALUES (1, 1, 'oi', 1);
         INSERT INTO sessoes (token_hash, usuario_id, criada_em, vista_em) VALUES ('x', 1, 1, 1);
         DELETE FROM salas;
         DELETE FROM usuarios",
    );
    for tabela in ["mensagens", "sessoes", "membros"] {
        assert_eq!(casa.conta_linhas(tabela), 0, "{tabela}");
    }
}
