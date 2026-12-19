//! Duas contas numa call de verdade, sem microfone nem alto-falante: cada uma manda um tom.
//!
//! Precisa do servidor da Saga (`SAGA_LEGACY`) e do programa `livekit-server` (`LIVEKIT_PROGRAMA`), que
//! cada teste sobe e derruba. Captura a tela, e não a guarda:
//!   cargo test --release -p call --test call_inteira -- --ignored --nocapture --test-threads=1
//!
//! O WebRTC não usa 127.0.0.1, e por isso a voz e a live passam pelo endereço da rede: o firewall do
//! Windows pergunta na tela, uma vez para este teste e outra para o LiveKit.

#[path = "../../servidor/tests/saga/mod.rs"]
mod saga;

use call::{Aparelhos, Call, Estado, Fonte, Pessoa, Situacao, TipoDeFonte, fontes};
use nucleo::qualidade::Qualidade;
use saga::{LiveKit, Saga};
use serde_json::json;
use servidor::{Acao, Servidor};
use std::{
    net::{TcpListener, TcpStream, UdpSocket},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

/// O servidor de voz, que um teste pode derrubar no meio da call.
struct Voz {
    processo: Child,
    ajustes: String,
    porta: u16,
}

const CHAVE: &str = "chave";
const SEGREDO: &str = "um-segredo-de-teste-que-so-vale-aqui";

impl Voz {
    fn subir() -> Self {
        let tcp = || TcpListener::bind("127.0.0.1:0").unwrap();
        let (sinal, reserva) = (tcp(), tcp());
        let porta = sinal.local_addr().unwrap().port();
        let reserva = reserva.local_addr().unwrap().port();
        let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
        let udp = udp.local_addr().unwrap().port();
        drop(sinal);
        let ajustes = format!(
            "port: {porta}\nbind_addresses: [127.0.0.1]\n\
             rtc: {{udp_port: {udp}, tcp_port: {reserva}, use_external_ip: false}}\n\
             keys: {{{CHAVE}: {SEGREDO}}}\nlogging: {{level: warn}}\n"
        );
        Self {
            processo: Self::ligar(&ajustes, porta),
            ajustes,
            porta,
        }
    }

    fn ligar(ajustes: &str, porta: u16) -> Child {
        let programa = std::env::var("LIVEKIT_PROGRAMA").expect("falta LIVEKIT_PROGRAMA");
        let processo = Command::new(programa)
            .args(["--config-body", ajustes])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let limite = Instant::now() + Duration::from_secs(20);
        while TcpStream::connect(("127.0.0.1", porta)).is_err() {
            assert!(Instant::now() < limite, "o LiveKit não respondeu");
            std::thread::sleep(Duration::from_millis(100));
        }
        processo
    }

    fn cair(&mut self) {
        self.processo.kill().unwrap();
        self.processo.wait().unwrap();
    }

    fn voltar(&mut self) {
        self.processo = Self::ligar(&self.ajustes, self.porta);
    }
}

impl Drop for Voz {
    fn drop(&mut self) {
        let _ = self.processo.kill();
        let _ = self.processo.wait();
    }
}

async fn esperar(call: &Call, o_que: &str, quando: impl Fn(&Estado) -> bool) -> Estado {
    esperar_ate(15, call, o_que, quando).await
}

async fn esperar_ate(
    segundos: u64,
    call: &Call,
    o_que: &str,
    quando: impl Fn(&Estado) -> bool,
) -> Estado {
    let mut estado = call.estado();
    let prazo = Duration::from_secs(segundos);
    let chegou = tokio::time::timeout(prazo, estado.wait_for(|e| quando(e)));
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

/// A Ana, que manda no servidor, e o Beto, na mesma sala. As calls vêm antes: saem antes de o resto cair.
struct Cena {
    na_ana: Call,
    no_beto: Call,
    ana: Servidor,
    beto: Servidor,
    voz: Voz,
    _saga: Saga,
}

fn dois_na_call() -> Cena {
    let voz = Voz::subir();
    let saga = Saga::subir(&LiveKit {
        url: format!("ws://127.0.0.1:{}", voz.porta),
        chave: CHAVE.into(),
        segredo: SEGREDO.into(),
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
    Cena {
        na_ana: entrar(&ana),
        no_beto: entrar(&beto),
        ana,
        beto,
        voz,
        _saga: saga,
    }
}

/// Começa uma live da Ana, e o Beto a assiste. Devolve a identidade dela.
async fn a_ana_transmite(cena: &Cena) -> String {
    cena.na_ana
        .transmitir(uma_tela(), Qualidade::P720Q30, false);
    let e = esperar(&cena.no_beto, "o Beto ver a live", |e| {
        outro(e).is_some_and(|p| p.transmitindo)
    })
    .await;
    let ana = outro(&e).unwrap().identidade.clone();
    cena.no_beto.assistir(Some(ana.clone()));
    ana
}

/// O que se espera continua valendo: ninguém o desfaz no acerto seguinte, que vem a cada meio segundo.
async fn continua(call: &Call, o_que: &str, assim: impl Fn(&Estado) -> bool) {
    let mut estado = call.estado();
    let mudou = tokio::time::timeout(Duration::from_secs(3), estado.wait_for(|e| !assim(e))).await;
    if let Ok(e) = mudou {
        panic!("não durou: {o_que}. Ficou {:?}", *e.unwrap());
    }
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
    let cena = dois_na_call();
    let (na_ana, no_beto) = (&cena.na_ana, &cena.no_beto);
    for qualidade in Qualidade::TODAS {
        na_ana.transmitir(uma_tela(), qualidade, false);
        let e = esperar(no_beto, "o Beto ver a live", |e| {
            outro(e).is_some_and(|p| p.transmitindo)
        });
        no_beto.assistir(outro(&e.await).map(|p| p.identidade.clone()));
        let (passo, (l, a)) = contar(no_beto, Duration::from_secs(12)).await;
        println!("{}: chegou {l}x{a} a {passo:.1} quadros", qualidade.nome());
        na_ana.parar_de_transmitir();
        esperar(no_beto, "o palco fechar", |e| e.assistindo.is_none()).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "precisa de um LiveKit de teste; ver o alto do arquivo"]
async fn quem_modera_cala_e_move() {
    let cena = dois_na_call();
    let (na_ana, no_beto) = (&cena.na_ana, &cena.no_beto);
    let e = esperar(na_ana, "a Ana ver o Beto falando", |e| {
        outro(e).is_some_and(|p| p.falando)
    })
    .await;
    let beto: i64 = outro(&e).unwrap().identidade[1..].parse().unwrap();

    cena.ana.moderar(beto, &Acao::Mutar).unwrap();
    let e = esperar(no_beto, "o Beto saber que foi calado", |e| !e.microfone).await;
    println!("o Beto leu: {:?}", e.aviso);
    assert!(e.aviso.is_some());
    let calado = |e: &Estado| outro(e).is_some_and(|p| p.mudo && !p.falando);
    esperar(na_ana, "a Ana ver o Beto mudo", calado).await;
    continua(na_ana, "o mudo do Beto", calado).await;
    no_beto.microfone(true);
    esperar(na_ana, "o Beto se abrir de novo", |e| {
        outro(e).is_some_and(|p| !p.mudo && p.falando)
    })
    .await;

    let outra = cena.ana.criar_sala("Outra", true).unwrap().id;
    let antes = no_beto.estado().borrow().chamados;
    let pediu = Instant::now();
    cena.ana
        .moderar(beto, &Acao::Mover { sala: outra })
        .unwrap();
    esperar(no_beto, "o Beto ser chamado", |e| e.chamados > antes).await;
    println!("o chamado chegou em {:?}", pediu.elapsed());
    assert!(cena.beto.movimento().unwrap().is_some());
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "precisa de um LiveKit de teste; ver o alto do arquivo"]
async fn a_minha_live_aparece_para_mim() {
    let cena = dois_na_call();
    esperar(&cena.no_beto, "o Beto ver a Ana", |e| outro(e).is_some()).await;
    let ana = a_ana_transmite(&cena).await;
    cena.na_ana.assistir(Some(ana));
    let (passo, tamanho) = contar(&cena.na_ana, Duration::from_secs(4)).await;
    println!("a minha: {tamanho:?} a {passo:.1} quadros");
    assert!(passo > 10.);
    cena.na_ana.parar_de_transmitir();
    esperar(&cena.na_ana, "o palco fechar", |e| e.assistindo.is_none()).await;
}

/// O servidor de voz some e volta, como num reinício da VPS: a sala nasce outra vez, vazia.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "precisa de um LiveKit de teste; ver o alto do arquivo"]
async fn depois_de_uma_queda_inteira_a_call_continua() {
    let _ = log::set_logger(&NaTela);
    log::set_max_level(log::LevelFilter::Info);
    let mut cena = dois_na_call();
    let juntos = |e: &Estado| e.situacao == Situacao::Dentro && outro(e).is_some();
    esperar(&cena.na_ana, "os dois na call", juntos).await;
    cena.no_beto.surdo(true);
    let sem_fone = |e: &Estado| juntos(e) && outro(e).is_some_and(|p| p.surdo);
    esperar(&cena.na_ana, "a Ana ver o Beto sem fone", sem_fone).await;
    let ana = a_ana_transmite(&cena).await;
    contar(&cena.no_beto, Duration::from_secs(1)).await;

    let caiu = Instant::now();
    cena.voz.cair();
    esperar(&cena.na_ana, "a Ana saber que caiu", |e| {
        e.situacao != Situacao::Dentro
    })
    .await;
    cena.voz.voltar();
    esperar_ate(60, &cena.na_ana, "o Beto voltar, sem fone", sem_fone).await;
    let assiste = |e: &Estado| e.assistindo.as_ref() == Some(&ana);
    esperar_ate(60, &cena.no_beto, "a live voltar sozinha", assiste).await;
    let (passo, _) = contar(&cena.no_beto, Duration::from_secs(3)).await;
    println!("de volta em {:?}, a {passo:.1} quadros", caiu.elapsed());
    cena.na_ana.parar_de_transmitir();
    let sem_live = |e: &Estado| juntos(e) && outro(e).is_some_and(|p| !p.transmitindo);
    esperar(&cena.no_beto, "a live parar", sem_live).await;
    continua(&cena.no_beto, "a live parada", sem_live).await;

    // E a que a pessoa para no meio da queda não volta com a conexão.
    a_ana_transmite(&cena).await;
    cena.voz.cair();
    esperar(&cena.na_ana, "a Ana saber que caiu de novo", |e| {
        e.situacao != Situacao::Dentro
    })
    .await;
    cena.na_ana.parar_de_transmitir();
    cena.voz.voltar();
    esperar_ate(60, &cena.na_ana, "a Ana voltar", juntos).await;
    esperar_ate(60, &cena.no_beto, "a Ana voltar sem live", sem_live).await;
    // O SDK às vezes cai mais uma vez antes de assentar; a live é que não pode reaparecer.
    continua(&cena.no_beto, "a Ana sem live", |e| {
        outro(e).is_none_or(|p| !p.transmitindo)
    })
    .await;
    cena.no_beto.surdo(false);
    // Quem fala se mede do som que chega: aceso, a voz atravessou mesmo.
    let ouve = |e: &Estado| juntos(e) && outro(e).is_some_and(|p| p.falando && !p.mudo);
    esperar_ate(60, &cena.no_beto, "o Beto ouvir a Ana", ouve).await;
    esperar_ate(60, &cena.na_ana, "a Ana ouvir o Beto", ouve).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "precisa de um LiveKit de teste; ver o alto do arquivo"]
async fn duas_pessoas_se_ouvem_e_uma_assiste_a_outra() {
    let Cena {
        na_ana,
        no_beto,
        voz: _voz,
        _saga,
        ..
    } = dois_na_call();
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
