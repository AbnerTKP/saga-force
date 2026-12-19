//! O instalador: o programa vai comprimido dentro dele. Dois cliques instalam e abrem, sem pergunta
//! nenhuma. A Saga antiga e o próprio SAGA FORCE o chamam calado, com as opções que a Saga já usava:
//! `/S` não mostra nada, `--force-run` abre no fim e `--updated` diz que é uma atualização.
//!
//! `--encolhido` abre sem vir à frente. `--ensaio <pasta>` faz tudo dentro de uma pasta, e só abre se vier
//! `--force-run`.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    janelas::instalar()
}

#[cfg(not(windows))]
fn main() {
    eprintln!("este instalador é o do Windows");
}

#[cfg(windows)]
mod janelas {
    use instalador::{
        ENCOLHIDO, ESPERA, Lugar, dizer, esperar_fechar, fechar_a_tela_dela, tem_janela,
    };
    use std::{
        env,
        error::Error,
        path::{Path, PathBuf},
        process::{Command, ExitCode},
        thread::sleep,
        time::{Duration, Instant},
    };

    static PROGRAMA: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/programa.zst"));

    fn tem(opcao: &str) -> bool {
        env::args_os().any(|a| a.eq_ignore_ascii_case(opcao))
    }

    fn depois_de(opcao: &str) -> Option<String> {
        let mut args = env::args().skip_while(|a| a != opcao);
        args.next()?;
        args.next()
    }

    pub fn instalar() -> ExitCode {
        let ensaio = depois_de("--ensaio").map(PathBuf::from);
        let Err(erro) = tentar(ensaio.as_deref()) else {
            return ExitCode::SUCCESS;
        };
        let texto = format!(
            "Não consegui instalar o SAGA FORCE: {erro}\n\nO que já estava instalado continua valendo."
        );
        if ensaio.is_some() {
            eprintln!("{texto}");
        } else {
            // Mesmo calado: quem esperava o app voltar precisa saber por que ele não voltou.
            dizer(&texto);
        }
        ExitCode::FAILURE
    }

    fn tentar(ensaio: Option<&Path>) -> Result<(), Box<dyn Error>> {
        let programa = zstd::stream::decode_all(PROGRAMA)?;
        if programa.is_empty() {
            return Err("este instalador foi feito sem o programa dentro".into());
        }
        let lugar = match ensaio {
            Some(pasta) => Lugar::de_ensaio(pasta),
            None => Lugar::deste_computador()?,
        };
        if let Some(processo) = depois_de(ESPERA).and_then(|p| p.parse().ok()) {
            esperar_fechar(processo, Duration::from_secs(20));
        }
        let instalado = lugar.instalar(&programa, env!("CARGO_PKG_VERSION"));
        // Um ensaio só abre quando lhe pedem.
        let calado = tem("/S") || ensaio.is_some();
        let abre = !calado || tem("--force-run");
        // Sem conseguir trocar, o velho volta a abrir: pior que desatualizado é ficar sem.
        if abre && lugar.programa().exists() {
            abrir(&lugar)?;
        }
        instalado?;
        Ok(())
    }

    fn abrir(lugar: &Lugar) -> Result<(), Box<dyn Error>> {
        let mut aberto = Command::new(lugar.programa())
            .args(tem(ENCOLHIDO).then_some(ENCOLHIDO))
            .spawn()?;
        if tem("--updated") {
            let limite = Instant::now() + Duration::from_secs(30);
            while Instant::now() < limite
                && !tem_janela(aberto.id())
                && aberto.try_wait()?.is_none()
            {
                sleep(Duration::from_millis(50));
            }
            fechar_a_tela_dela();
        }
        Ok(())
    }
}
