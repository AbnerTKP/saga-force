//! Duas contas numa call de verdade, sem microfone nem alto-falante: cada uma manda um tom.
//!
//! Precisa do servidor da Saga (`SAGA_LEGACY`) e de um LiveKit de teste neste computador
//! (`LIVEKIT_URL`, `LIVEKIT_API_KEY`, `LIVEKIT_API_SECRET`). Captura a tela, e não a guarda:
//!   cargo test --release -p call --test call_inteira -- --ignored --nocapture
//!
//! O WebRTC não usa 127.0.0.1, e por isso a voz e a live passam pelo endereço da rede: o firewall do
//! Windows pergunta na tela, uma vez para este teste e outra para o LiveKit.

#[path = "../../servidor/tests/saga/mod.rs"]
mod saga;

use call::{Aparelhos, Call, Estado, Fonte, Pessoa, TipoDeFonte, fontes};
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

/// A Ana e o Beto na mesma sala, com o servidor que os recebe.
fn dois_na_call() -> (Saga, Call, Call) {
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
    (saga, na_ana, no_beto)
}

fn uma_tela() -> Fonte {
    let mut todas = fontes().into_iter();
    todas.find(|f| f.tipo == TipoDeFonte::Tela).unwrap()
}

/// Escreve o diário da call, que diz onde os quadros se perdem.
struct NaTela;

impl log::Log for NaTela {
    fn enabled(&self, o_que: &log::Metadata) -> bool {
        o_que.target() == "call"
    }

    fn log(&self, o_que: &log::Record) {
        if self.enabled(o_que.metadata()) {
            println!("    {}", o_que.args());
        }
    }

    fn flush(&self) {}
}

/// Quantos quadros por segundo chegam a quem assiste, e de que tamanho.
async fn contar(call: &Call, por: Duration) -> (f64, (u32, u32)) {
    let vitrine = call.vitrine();
    let primeiro = tokio::time::timeout(Duration::from_secs(15), vitrine.proximo());
    primeiro.await.expect("a live não chegou");
    let (comeco, mut contados, mut tamanho) = (Instant::now(), 0u32, (0, 0));
    while comeco.elapsed() < por {
        if let Ok(q) = tokio::time::timeout(Duration::from_secs(1), vitrine.proximo()).await {
            tamanho = (q.largura, q.altura);
            contados += 1;
        }
    }
    (
        f64::from(contados) / comeco.elapsed().as_secs_f64(),
        tamanho,
    )
}

/// Mede, e não reprova: o resultado é deste computador, com o que estiver aberto nele.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "precisa de um LiveKit de teste; ver o alto do arquivo"]
async fn a_live_em_cada_qualidade() {
    let _ = log::set_logger(&NaTela);
    log::set_max_level(log::LevelFilter::Info);
    let (_saga, na_ana, no_beto) = dois_na_call();
    for qualidade in Qualidade::TODAS {
        na_ana.transmitir(uma_tela(), qualidade, false);
        let e = esperar(&no_beto, "o Beto ver a live", |e| {
            outro(e).is_some_and(|p| p.transmitindo)
        });
        no_beto.assistir(outro(&e.await).map(|p| p.identidade.clone()));
        let (passo, (l, a)) = contar(&no_beto, Duration::from_secs(12)).await;
        println!("{}: chegou {l}x{a} a {passo:.1} quadros", qualidade.nome());
        na_ana.parar_de_transmitir();
        esperar(&no_beto, "o palco fechar", |e| e.assistindo.is_none()).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "precisa de um LiveKit de teste; ver o alto do arquivo"]
async fn duas_pessoas_se_ouvem_e_uma_assiste_a_outra() {
    let (_saga, na_ana, no_beto) = dois_na_call();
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

    na_ana.transmitir(uma_tela(), Qualidade::P1080Q30, true);
    let e = esperar(&na_ana, "a Ana transmitir", |e| e.transmitindo).await;
    assert_eq!(e.aviso, None);
    let e = esperar(&no_beto, "o Beto ver a live", |e| {
        outro(e).is_some_and(|p| p.transmitindo)
    })
    .await;
    no_beto.assistir(outro(&e).map(|p| p.identidade.clone()));

    let (passo, tamanho) = contar(&no_beto, Duration::from_secs(10)).await;
    assert!(tamanho.0 <= 1920 && tamanho.1 <= 1080);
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
