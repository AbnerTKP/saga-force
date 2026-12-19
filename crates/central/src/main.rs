//! Lê o ambiente, abre o banco e a porta, e atende até mandarem parar. Traz também os comandos de quem
//! cuida do servidor.

use std::process::ExitCode;
use std::time::Duration;

use central::ajustes::Ajustes;
use central::central::Central;
use central::erro::{Erro, Res};
use central::registro::{avisar, dizer};
use central::relogio::agora;
use central::repositorios::{salas, servidores};
use central::{conferir, http, servidores as regra_dos_servidores, versoes};

const DE_QUANTO_EM_QUANTO: Duration = Duration::from_secs(10 * 60);

/// Sem nada, atende. Os comandos são para quem cuida do servidor.
const COMO_SE_USA: &str = "\
saga-central                                   atende
saga-central conferir-banco                    abre uma cópia do banco e diz se ele serve
saga-central publicar-versao 1.2.0 \"O que mudou\" [\"Outra coisa\"]";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let feito = match args.as_slice() {
        [] => return atender(),
        [qual] if qual == "conferir-banco" => ler_ajustes().and_then(|a| conferir::conferir(&a)),
        [qual, versao, notas @ ..] if qual == "publicar-versao" => ler_ajustes()
            .and_then(|a| versoes::publicar(&a.atualizacoes, versao, notas, agora()))
            .map(|saiu| format!("a {versao} saiu para {}\n", saiu.join(", "))),
        _ => Err(Erro::Interno(COMO_SE_USA.to_owned())),
    };
    match feito {
        Ok(texto) => {
            print!("{texto}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn ler_ajustes() -> Res<Ajustes> {
    Ajustes::ler(|nome| std::env::var(nome).ok()).map_err(Erro::Interno)
}

fn atender() -> ExitCode {
    // Uma linha de execução basta para uma VPS de um núcleo. O que bloqueia (senha, rede, disco) vai
    // para as outras, que nascem quando precisa e somem depois.
    let resultado = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(32)
        .build()
        .map_err(Erro::from)
        .and_then(|tokio| tokio.block_on(rodar()));
    match resultado {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            avisar(&e.to_string());
            ExitCode::FAILURE
        }
    }
}

async fn rodar() -> Res<()> {
    let central = Central::abrir(ler_ajustes()?)?;
    let a = &central.ajustes;
    let (porta, endereco) = http::abrir_porta(&a.escuta, a.porta)
        .await
        .map_err(|e| Erro::Interno(format!("não abri a porta {}:{}: {e}", a.escuta, a.porta)))?;

    {
        let db = central.db();
        dizer(&format!(
            "Saga em http://{endereco} — {} servidor(es), o de casa é \"{}\" com {} salas",
            servidores::quantos(&db)?,
            regra_dos_servidores::buscar(&db, central.casa)?["nome"]
                .as_str()
                .unwrap_or(""),
            salas::listar(&db, central.casa)?.len(),
        ));
    }
    let guardados = std::fs::read_dir(&a.arquivos).map_or(0, Iterator::count);
    dizer(&format!(
        "banco em {} — arquivos em {} ({guardados})",
        a.banco,
        a.arquivos.display()
    ));
    dizer(&format!("pix: {}", a.pix.situacao));

    if !a.sem_notas {
        let central = central.clone();
        tokio::spawn(async move {
            loop {
                central.cuidar_das_notas().await;
                tokio::time::sleep(DE_QUANTO_EM_QUANTO).await;
            }
        });
    }
    tokio::select! {
        () = http::servir(porta, central.clone()) => Ok(()),
        () = mandaram_parar() => Ok(()),
    }
}

/// No contêiner este é o processo número um, e o sistema não encerra o número um por conta própria:
/// sem ouvir o pedido, cada atualização esperaria dez segundos até o Docker matá-lo.
async fn mandaram_parar() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let Ok(mut termo) = signal(SignalKind::terminate()) {
            tokio::select! {
                _ = termo.recv() => {}
                _ = tokio::signal::ctrl_c() => {}
            }
            return;
        }
    }
    if tokio::signal::ctrl_c().await.is_err() {
        std::future::pending::<()>().await;
    }
}
