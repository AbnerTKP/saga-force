//! O cliente contra o servidor da Saga de verdade, num banco vazio que some no fim.
//!
//! Precisa do Node e da pasta `server` da Saga com as dependências instaladas. Nada é escrito lá:
//!   SAGA_LEGACY=../app-comunicacao/server cargo test -p servidor -- --ignored

mod saga;

use saga::{LiveKit, Saga};
use serde_json::json;
use servidor::Servidor;

#[test]
#[ignore = "sobe o servidor da Saga; ver o alto do arquivo"]
fn entra_ve_as_salas_e_recebe_o_cracha() {
    let saga = Saga::subir(&LiveKit {
        url: "ws://127.0.0.1:9".into(),
        chave: "chave-de-teste".into(),
        segredo: "segredo-de-teste-com-mais-de-32-letras".into(),
    });
    let conta = json!({ "apelido": "teste", "senha": "uma-senha-de-teste", "senhaRepetida": "uma-senha-de-teste" });
    let criada = saga.postar("/cadastrar", "", conta);
    saga.postar(
        "/servidores/criar",
        criada["token"].as_str().unwrap(),
        json!({ "nome": "Casa" }),
    );

    let mut cliente = Servidor::novo(&saga.base);
    let recusa = cliente.entrar("teste", "outra-senha").unwrap_err();
    assert_eq!(recusa.texto, "Apelido ou senha incorretos.");

    let sessao = cliente.entrar("teste", "uma-senha-de-teste").unwrap();
    assert_eq!(sessao.servidor.unwrap().nome, "Casa");
    assert_eq!(sessao.impedimento, None);
    assert_eq!(cliente.eu().unwrap().eu.id, sessao.eu.id);

    let salas = cliente
        .salas(&Default::default(), &Default::default())
        .unwrap()
        .rooms;
    let voz = salas
        .iter()
        .find(|s| s.de_voz())
        .expect("servidor novo nasce com uma sala de voz");
    let cracha = cliente.cracha(voz.id).unwrap();
    assert_eq!(cracha.url, "ws://127.0.0.1:9");
    assert_eq!(cracha.identity, format!("u{}", sessao.eu.id));
    assert_eq!(cracha.token.split('.').count(), 3, "é um JWT");
    assert!(
        cliente.cracha(9999).is_err(),
        "sala que não existe não dá crachá"
    );

    cliente.sair().unwrap();
    assert!(cliente.eu().unwrap_err().sessao_caiu());
}
