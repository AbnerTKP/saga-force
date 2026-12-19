//! O que a call faz quando não há call: nada pode travar nem quebrar.

use call::{Aparelhos, Call, Situacao};
use std::time::{Duration, Instant};

#[tokio::test]
async fn servidor_que_nao_responde_vira_aviso_e_nao_trava() {
    let call = Call::nova(Aparelhos::DeMentira).unwrap();
    let mut estado = call.estado();
    call.entrar("ws://127.0.0.1:9", "um token qualquer");
    let chegou = tokio::time::timeout(
        Duration::from_secs(30),
        estado.wait_for(|e| e.situacao == Situacao::Fora && e.aviso.is_some()),
    );
    let e = chegou.await.expect("desistiu a tempo").unwrap().clone();
    let aviso = e.aviso.unwrap();
    // O erro técnico é do registro; na tela, só o que a pessoa entende.
    assert!(aviso.contains("o servidor de voz não respondeu"), "{aviso}");
    // É por aqui que a janela sabe que é hora de tentar de novo.
    assert_eq!(e.tentativas, 1);
    call.entrar("ws://127.0.0.1:9", "um token qualquer");
    let de_novo = estado.wait_for(|e| e.tentativas == 2 && e.situacao == Situacao::Fora);
    let de_novo = tokio::time::timeout(Duration::from_secs(30), de_novo).await;
    de_novo.expect("desistiu a tempo").unwrap();
}

#[tokio::test]
async fn fora_da_call_os_controles_so_guardam_a_escolha() {
    let call = Call::nova(Aparelhos::DeMentira).unwrap();
    let mut estado = call.estado();
    assert!(estado.borrow().microfone);
    call.assistir(Some("u2".into()));
    call.parar_de_transmitir();
    call.sair();
    call.surdo(true);
    estado.wait_for(|e| e.surdo).await.unwrap();
    // Abrir o microfone devolve o som junto, como na Saga.
    call.microfone(true);
    let e = estado.wait_for(|e| !e.surdo).await.unwrap().clone();
    assert!(e.microfone && e.pessoas.is_empty() && e.assistindo.is_none());
}

#[test]
fn fechar_no_meio_da_entrada_nao_prende_a_janela() {
    let mut call = Call::nova(Aparelhos::DeMentira).unwrap();
    call.entrar("ws://127.0.0.1:9", "um token qualquer");
    let comeco = Instant::now();
    call.encerrar();
    assert!(comeco.elapsed() < Duration::from_secs(5));
    call.microfone(false);
}

/// Bate na porta da produção sem conta nenhuma: o que importa é a recusa vir do servidor, e não do
/// certificado dele, que é emitido para um IP.
#[tokio::test]
#[ignore = "fala com o servidor de produção, sem entrar em nada"]
async fn o_certificado_da_producao_e_aceito() {
    let recusa = servidor::Servidor::novo(servidor::PRODUCAO)
        .salas(&Default::default(), &Default::default())
        .unwrap_err();
    assert_eq!(recusa.codigo, Some(401), "{recusa}");

    let call = Call::nova(Aparelhos::DeMentira).unwrap();
    let mut estado = call.estado();
    call.entrar(
        &servidor::PRODUCAO.replacen("http", "ws", 1),
        "um token qualquer",
    );
    let e = estado.wait_for(|e| e.situacao == Situacao::Fora && e.aviso.is_some());
    let aviso = e.await.unwrap().aviso.clone().unwrap();
    println!("{aviso}");
    assert!(aviso.contains("não aceitou a entrada"), "{aviso}");
}
