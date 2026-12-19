//! O instalador: o programa vai comprimido dentro dele. Dois cliques instalam e abrem, sem pergunta
//! nenhuma. A Saga antiga e o próprio SAGA FORCE o chamam calado, com as opções que a Saga já usava:
//! `/S` não pergunta nem avisa nada, `--force-run` abre no fim e `--updated` diz que é uma atualização.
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
        ENCOLHIDO, ESPERA, Lugar, Tela, dizer, esperar_fechar, fechar_a_tela_dela, tem_janela,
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

    /// O que dizer a quem olha. A Saga mostra a telinha dela, e quem abre encolhido não pediu janela.
    fn o_que_dizer(calado: bool) -> Option<String> {
        let versao = env!("CARGO_PKG_VERSION");
        if !calado {
            return Some("Instalando, e já abre…".into());
        }
        let do_app = depois_de(ESPERA).is_some() && tem("--force-run") && !tem(ENCOLHIDO);
        do_app.then(|| format!("Atualizando para a versão {versao}…"))
    }

    fn tentar(ensaio: Option<&Path>) -> Result<(), Box<dyn Error>> {
        // Um ensaio só abre quando lhe pedem.
        let calado = tem("/S") || ensaio.is_some();
        // Some sozinha no fim, dando certo ou não.
        let _tela = o_que_dizer(calado).and_then(|texto| Tela::abrir(&texto));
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
        // Encolhido, ele pode não ter janela à vista, e a telinha da Saga não espera por isso.
        let limite = Instant::now() + Duration::from_secs(30);
        while Instant::now() < limite && !tem_janela(aberto.id()) && aberto.try_wait()?.is_none() {
            sleep(Duration::from_millis(50));
        }
        if tem("--updated") {
            fechar_a_tela_dela();
        }
        Ok(())
    }
}
