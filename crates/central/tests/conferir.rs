//! O ensaio da troca: a cópia é conferida, e o banco de origem sai como entrou.

use std::path::PathBuf;

use central::ajustes::Ajustes;
use central::banco;
use central::conferir::conferir;

struct Pasta(PathBuf);

impl Drop for Pasta {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn ajustes(nome: &str) -> (Pasta, Ajustes) {
    let pasta = std::env::temp_dir().join(format!("saga-ensaio-{nome}-{}", std::process::id()));
    std::fs::create_dir_all(pasta.join("arquivos")).unwrap();
    let banco = pasta.join("cantinho.db").to_str().unwrap().to_owned();
    let ajustes = Ajustes::ler(|var| match var {
        "BANCO" => Some(banco.clone()),
        "LIVEKIT_API_KEY" | "LIVEKIT_API_SECRET" => Some("de-teste".into()),
        _ => None,
    });
    (Pasta(pasta), ajustes.unwrap())
}

/// Uma conta com foto, e o disco com ou sem ela.
fn semear(a: &Ajustes, com_a_foto: bool) -> banco::Db {
    let db = banco::abrir(&a.banco).unwrap();
    banco::garantir_servidor(&db, "Saga", &["Geral".into()]).unwrap();
    db.execute(
        "INSERT INTO usuarios (apelido, apelido_chave, senha_hash, foto, criado_em) VALUES ('Ana', 'ana', 'x', 'a.png', 1)",
        [],
    )
    .unwrap();
    if com_a_foto {
        std::fs::write(a.arquivos.join("a.png"), "png").unwrap();
    }
    db
}

#[test]
fn confere_com_o_servidor_de_antes_no_ar_e_nao_mexe_no_banco() {
    let (_pasta, a) = ajustes("certo");
    // Fica aberta até o fim, como a do servidor em Node que ainda está atendendo.
    let no_ar = semear(&a, true);
    let antes = banco::contagens(&a.banco).unwrap();
    let relatorio = conferir(&a).unwrap();
    assert!(relatorio.contains("usuarios: 1"), "{relatorio}");
    assert!(relatorio.contains("1 citados no banco, 0 fora do disco"));
    assert!(!relatorio.contains("Ana"), "só contagens");
    assert_eq!(banco::contagens(&a.banco).unwrap(), antes);
    drop(no_ar);
}

#[test]
fn acha_o_que_impede_a_troca() {
    let (_pasta, a) = ajustes("torto");
    let db = semear(&a, false);
    let erro = conferir(&a).unwrap_err().to_string();
    assert!(erro.contains("nenhum arquivo do banco"), "{erro}");

    std::fs::write(a.arquivos.join("a.png"), "png").unwrap();
    assert!(conferir(&a).is_ok());
    // A Saga ganhou uma migração depois que este servidor foi feito.
    db.execute("INSERT INTO migracoes (n, aplicada_em) VALUES (900, 1)", [])
        .unwrap();
    let erro = conferir(&a).unwrap_err().to_string();
    assert!(erro.contains("901 migrações"), "{erro}");
}

#[test]
fn sem_banco_nao_inventa_um() {
    let (_pasta, a) = ajustes("vazio");
    assert!(conferir(&a).is_err());
    assert!(!std::path::Path::new(&a.banco).exists());
}
