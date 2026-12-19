//! O registro que o `docker logs` mostra. Nunca leva código, senha, chave nem e-mail de ninguém: a
//! saída da publicação é pública.

use std::io::Write;

/// Registro que não dá para escrever não pode derrubar o pedido, e `println!` derruba.
pub fn dizer(texto: &str) {
    let _ = writeln!(std::io::stdout(), "{texto}");
}

/// O que deu errado, na saída de erro.
pub fn avisar(texto: &str) {
    let _ = writeln!(std::io::stderr(), "{texto}");
}
