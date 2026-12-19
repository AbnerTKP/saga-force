//! Lê o ambiente, abre o banco e a porta, e atende até mandarem parar.

use std::process::ExitCode;
use std::time::Duration;

use central::ajustes::Ajustes;
use central::central::Central;
use central::erro::{Erro, Res};
use central::registro::{avisar, dizer};
use central::repositorios::{salas, servidores};
use central::{http, servidores as regra_dos_servidores};

const DE_QUANTO_EM_QUANTO: Duration = Duration::from_secs(10 * 60);

fn main() -> ExitCode {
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
    let ajustes = Ajustes::ler(|nome| std::env::var(nome).ok()).map_err(Erro::Interno)?;
    let central = Central::abrir(ajustes)?;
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
