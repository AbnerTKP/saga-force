//! Duas contas numa call de verdade, sem microfone nem alto-falante: cada uma manda um tom.
//!
//! Precisa do servidor da Saga (`SAGA_LEGACY`) e de um LiveKit de teste neste computador
//! (`LIVEKIT_URL`, `LIVEKIT_API_KEY`, `LIVEKIT_API_SECRET`). Captura a tela, e não a guarda:
//!   cargo test --release -p call --test call_inteira -- --ignored --nocapture

#[path = "../../servidor/tests/saga/mod.rs"]
mod saga;

use call::{Aparelhos, Call, Estado, Pessoa, TipoDeFonte, fontes};
use nucleo::qualidade::Qualidade;
use saga::{LiveKit, Saga};
use serde_json::json;
use servidor::Servidor;
use std::time::{Duration, Instant};

async fn esperar(call: &Call, o_que: &str, quando: impl Fn(&Estado) -> bool) -> Estado {
    let mut estado = call.estado();
    let chegou = tokio::time::timeout(Duration::from_secs(15), estado.wait_for(|e| quando(e)));
    match chegou.await {
        Ok(e) => e.unwrap().clone(),
        Err(_) => panic!("não aconteceu: {o_que}. Ficou {:?}", call.estado().borrow()),
    }
}

fn outro(e: &Estado) -> Option<&Pessoa> {
    e.pessoas.iter().find(|p| !p.eu)
}

fn conta(saga: &Saga, apelido: &str) -> Servidor {
    let senha = "uma-senha-de-teste";
    let dados = json!({ "apelido": apelido, "senha": senha, "senhaRepetida": senha });
    let criada = saga.postar("/cadastrar", "", dados);
    Servidor::novo(&saga.base).com_sessao(criada["token"].as_str().unwrap())
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "precisa de um LiveKit de teste; ver o alto do arquivo"]
async fn duas_pessoas_se_ouvem_e_uma_assiste_a_outra() {
    let var = |nome| std::env::var(nome).unwrap_or_else(|_| panic!("falta {nome}"));
    let saga = Saga::subir(&LiveKit {
        url: var("LIVEKIT_URL"),
        chave: var("LIVEKIT_API_KEY"),
        segredo: var("LIVEKIT_API_SECRET"),
    });
    let (ana, beto) = (conta(&saga, "ana"), conta(&saga, "beto"));
    saga.postar(
        "/servidores/criar",
        ana.sessao().unwrap(),
        json!({ "nome": "Casa" }),
    );
    let convite = saga.postar("/servidores/convite", ana.sessao().unwrap(), json!({}));
    let codigo = &convite["convite"]["codigo"];
    saga.postar(
        "/servidores/entrar",
        beto.sessao().unwrap(),
        json!({ "codigo": codigo }),
    );
    let sala = ana
        .salas(&Default::default(), &Default::default())
        .unwrap()
        .rooms
        .into_iter()
        .find(|s| s.de_voz())
        .unwrap()
        .id;

    let entrar = |servidor: &Servidor| {
        let cracha = servidor.cracha(sala).unwrap();
        let call = Call::nova(Aparelhos::DeMentira).unwrap();
        call.entrar(&cracha.url, &cracha.token);
        call
    };
    let (na_ana, no_beto) = (entrar(&ana), entrar(&beto));

    esperar(&na_ana, "a Ana ver o Beto falando", |e| {
        outro(e).is_some_and(|p| p.falando && !p.mudo)
    })
    .await;
    esperar(&no_beto, "o Beto ver a Ana falando", |e| {
        outro(e).is_some_and(|p| p.falando && !p.mudo)
    })
    .await;

    na_ana.microfone(false);
    esperar(&no_beto, "o Beto ver a Ana muda", |e| {
        outro(e).is_some_and(|p| p.mudo)
    })
    .await;
    na_ana.surdo(true);
    esperar(&no_beto, "o Beto ver a Ana sem fone", |e| {
        outro(e).is_some_and(|p| p.surdo)
    })
    .await;
    na_ana.microfone(true);
    esperar(&no_beto, "a Ana voltar", |e| {
        outro(e).is_some_and(|p| !p.surdo && !p.mudo)
    })
    .await;

    let tela = fontes()
        .into_iter()
        .find(|f| f.tipo == TipoDeFonte::Tela)
        .unwrap();
    na_ana.transmitir(tela, Qualidade::P1080Q30, true);
    let e = esperar(&na_ana, "a Ana transmitir", |e| e.transmitindo).await;
    assert_eq!(e.aviso, None);
    let e = esperar(&no_beto, "o Beto ver a live", |e| {
        outro(e).is_some_and(|p| p.transmitindo)
    })
    .await;
    no_beto.assistir(outro(&e).map(|p| p.identidade.clone()));

    let vitrine = no_beto.vitrine();
    let quadro = tokio::time::timeout(Duration::from_secs(15), vitrine.proximo())
        .await
        .unwrap();
    assert!(quadro.largura <= 1920 && quadro.altura <= 1080);
    let (comeco, mut contados) = (Instant::now(), 0u32);
    let mut tamanho = (0, 0);
    while comeco.elapsed() < Duration::from_secs(10) {
        if let Ok(q) = tokio::time::timeout(Duration::from_secs(1), vitrine.proximo()).await {
            tamanho = (q.largura, q.altura);
            contados += 1;
        }
    }
    let passo = f64::from(contados) / comeco.elapsed().as_secs_f64();
    println!("live: {}x{} a {passo:.1} quadros", tamanho.0, tamanho.1);
    assert!(passo > 20., "a live chegou aos soluços");

    na_ana.parar_de_transmitir();
    esperar(&no_beto, "o palco fechar sozinho", |e| {
        e.assistindo.is_none()
    })
    .await;
    drop(no_beto);
    esperar(&na_ana, "o Beto sumir da call", |e| outro(e).is_none()).await;
}
