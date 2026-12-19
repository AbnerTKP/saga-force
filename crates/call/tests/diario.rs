//! O que fica anotado quando a call não dá certo. Sozinho num arquivo, porque quem anota é um só por
//! programa.

use call::{Aparelhos, Call, Situacao};
use std::{
    sync::{Mutex, PoisonError},
    time::Duration,
};

static LINHAS: Mutex<Vec<String>> = Mutex::new(Vec::new());

struct Caderno;

impl log::Log for Caderno {
    fn enabled(&self, o_que: &log::Metadata) -> bool {
        o_que.target() == "call"
    }

    fn log(&self, o_que: &log::Record) {
        if self.enabled(o_que.metadata()) {
            let mut linhas = LINHAS.lock().unwrap_or_else(PoisonError::into_inner);
            linhas.push(o_que.args().to_string());
        }
    }

    fn flush(&self) {}
}

#[tokio::test]
async fn a_entrada_que_falha_diz_por_que() {
    log::set_logger(&Caderno).unwrap();
    log::set_max_level(log::LevelFilter::Info);
    let call = Call::nova(Aparelhos::DeMentira).unwrap();
    let mut estado = call.estado();
    // Ninguém atende no primeiro, e os outros nem endereço são: falham na hora.
    for (vez, url) in (1..).zip(["ws://127.0.0.1:9", "nada", "nada"]) {
        call.entrar(url, "eyJsegredo.dele.aqui");
        let falhou = estado.wait_for(|e| e.tentativas == vez && e.situacao == Situacao::Fora);
        let falhou = tokio::time::timeout(Duration::from_secs(30), falhou).await;
        falhou.expect("desistiu a tempo").unwrap();
    }
    let linhas = LINHAS.lock().unwrap().clone();
    println!("{linhas:#?}");
    // A terceira não se anota: sem rede, a noite inteira seria só isto.
    assert_eq!(linhas.len(), 2);
    for (linha, vez) in linhas.iter().zip(1..) {
        let comeco = format!("não entrou, vez {vez}: ");
        assert!(linha.len() > comeco.len() + 5 && linha.starts_with(&comeco));
        assert!(!linha.contains("segredo"));
    }
}
