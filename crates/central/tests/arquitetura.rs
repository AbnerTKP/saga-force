//! A divisão em camadas, conferida por teste: combinado escrito num documento dura até o primeiro dia
//! corrido.

use std::fs;
use std::path::{Path, PathBuf};

fn codigo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

/// Os arquivos de uma pasta e das de dentro, sem os testes que cada um traz no fim.
fn arquivos(pasta: &Path) -> Vec<(String, String)> {
    let mut achados = Vec::new();
    for entrada in fs::read_dir(pasta).unwrap() {
        let caminho = entrada.unwrap().path();
        if caminho.is_dir() {
            achados.extend(arquivos(&caminho));
            continue;
        }
        let texto = fs::read_to_string(&caminho).unwrap();
        let sem_testes = texto.split("#[cfg(test)]").next().unwrap().to_owned();
        let nome = caminho.strip_prefix(codigo()).unwrap();
        achados.push((nome.to_str().unwrap().replace('\\', "/"), sem_testes));
    }
    achados
}

/// As tabelas em que um texto escreve. Os comandos são em maiúsculas, para não pescar a palavra de um
/// comentário.
fn tabelas_escritas(texto: &str) -> Vec<String> {
    let palavras: Vec<&str> = texto
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|p| !p.is_empty())
        .collect();
    let mut achadas = Vec::new();
    for (i, palavra) in palavras.iter().enumerate() {
        let mut resto = palavras[i + 1..].iter().copied().peekable();
        if matches!(*palavra, "INSERT" | "UPDATE") && resto.next_if_eq(&"OR").is_some() {
            resto.next();
        }
        let antes_da_tabela = match *palavra {
            "INSERT" => resto.next() == Some("INTO"),
            "REPLACE" => {
                i.checked_sub(1).is_none_or(|a| palavras[a] != "OR") && resto.next() == Some("INTO")
            }
            "DELETE" => resto.next() == Some("FROM"),
            "UPDATE" => true,
            _ => false,
        };
        let tabela = resto.next().filter(|_| antes_da_tabela);
        // `ON CONFLICT … DO UPDATE SET` é da tabela que o INSERT já disse.
        achadas.extend(tabela.filter(|t| *t != "SET").map(str::to_owned));
    }
    achadas
}

#[test]
fn a_conferencia_ve_toda_forma_de_escrever() {
    for sql in [
        "INSERT INTO membros (x)",
        "INSERT OR REPLACE INTO membros (x)",
        "REPLACE INTO membros (x)",
        "UPDATE membros SET x = 1",
        "UPDATE OR IGNORE membros SET x = 1",
        "DELETE\n  FROM membros",
    ] {
        assert_eq!(tabelas_escritas(sql), ["membros"], "{sql}");
    }
    assert!(tabelas_escritas("// update do cargo, sem SQL nenhum").is_empty());
    assert!(tabelas_escritas("ON CONFLICT (id) DO UPDATE SET x = 1").is_empty());
}

#[test]
fn sql_so_mora_nos_repositorios() {
    const DO_SQLITE: [&str; 8] = [
        ".prepare(",
        ".prepare_cached(",
        ".query_row(",
        ".query_map(",
        ".execute(",
        ".execute_batch(",
        "SELECT ",
        "PRAGMA ",
    ];
    for (nome, texto) in arquivos(&codigo()) {
        if nome.starts_with("repositorios/") || ["banco.rs", "migracoes.rs"].contains(&&*nome) {
            continue;
        }
        for sinal in DO_SQLITE {
            assert!(!texto.contains(sinal), "{nome} usa `{sinal}`");
        }
        assert_eq!(tabelas_escritas(&texto), [""; 0], "{nome}");
    }
}

/// Repositório lê e escreve; quem pergunta "pode?" é a regra, uma camada acima.
#[test]
fn repositorio_nao_conhece_regra() {
    for (nome, texto) in arquivos(&codigo().join("repositorios")) {
        for linha in texto.lines().filter(|l| l.contains("crate::")) {
            assert!(linha.contains("crate::banco"), "{nome}: {linha}");
        }
    }
}

#[test]
fn a_regra_nao_sabe_de_http() {
    let do_http = ["main.rs", "http.rs", "lib.rs"];
    for (nome, texto) in arquivos(&codigo()) {
        if nome.starts_with("rotas/") || do_http.contains(&&*nome) {
            continue;
        }
        for proibido in ["crate::http", "crate::rotas", "hyper"] {
            assert!(!texto.contains(proibido), "{nome} conhece `{proibido}`");
        }
    }
}

/// O nome do arquivo é o da tabela. Escrever na de outro esconderia a dependência.
#[test]
fn cada_repositorio_escreve_so_na_sua_tabela() {
    for (nome, texto) in arquivos(&codigo().join("repositorios")) {
        let minha = nome
            .trim_start_matches("repositorios/")
            .trim_end_matches(".rs");
        for tabela in tabelas_escritas(&texto) {
            // A conversa e quem está nela nascem juntas: sem ninguém dentro, é uma linha quebrada.
            let excecao = minha == "conversas" && tabela == "conversa_pessoas";
            assert!(tabela == minha || excecao, "{nome} escreve em {tabela}");
        }
    }
}
