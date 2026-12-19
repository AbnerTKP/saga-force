//! O ensaio da troca com o banco de verdade: copia, abre a cópia como o servidor abriria e diz se tudo
//! o que havia continua lá. O banco original só é lido, e o servidor que o usa pode estar no ar.
//!
//! O que sai daqui são contagens, e nunca o que alguém escreveu.

use std::fmt::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use crate::ajustes::Ajustes;
use crate::banco;
use crate::central::Central;
use crate::erro::{Erro, Res};

/// Uma pasta temporária que some no fim, dê no que der: o que está nela é o banco de todo mundo.
struct Copia(PathBuf);

impl Copia {
    fn nova() -> Res<Self> {
        static QUANTAS: AtomicU32 = AtomicU32::new(0);
        let vez = QUANTAS.fetch_add(1, Ordering::Relaxed);
        let pasta = format!("saga-conferir-{}-{vez}", std::process::id());
        let pasta = std::env::temp_dir().join(pasta);
        // Já existir é sinal de coisa errada: nada de escrever por cima.
        std::fs::create_dir(&pasta)?;
        Ok(Self(pasta))
    }

    fn banco(&self) -> String {
        self.0.join("copia.db").to_string_lossy().into_owned()
    }
}

impl Drop for Copia {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// O relatório, ou o que impede a troca.
pub fn conferir(ajustes: &Ajustes) -> Res<String> {
    let copia = Copia::nova()?;
    banco::copiar(&ajustes.banco, &copia.banco())?;
    let antes = banco::contagens(&copia.banco())?;

    let aberto = Central::abrir(Ajustes {
        banco: copia.banco(),
        ..ajustes.clone()
    })?;
    let depois = banco::contagens(&copia.banco())?;
    let db = aberto.db();
    let mut problemas = banco::defeitos(&db)?;
    let mut relatorio = String::new();
    for (tabela, havia) in &antes {
        let ha = depois.get(tabela).copied();
        let _ = writeln!(relatorio, "  {tabela}: {havia}");
        // O registro das migrações cresce sozinho ao abrir, e a sala das notas pode nascer ali.
        let cresce = ["migracoes", "salas", "cargos"].contains(&&**tabela);
        if ha != Some(*havia) && !(cresce && ha > Some(*havia)) {
            let ha = ha.map_or("nada".into(), |n| n.to_string());
            problemas.push(format!("{tabela} tinha {havia} e ficou com {ha}"));
        }
    }

    let citados = banco::arquivos_citados(&db)?;
    let faltam = citados
        .iter()
        .filter(|nome| !ajustes.arquivos.join(nome).is_file())
        .count();
    let _ = writeln!(
        relatorio,
        "  arquivos: {} citados no banco, {faltam} fora do disco",
        citados.len()
    );
    if !citados.is_empty() && faltam == citados.len() {
        problemas.push(format!(
            "nenhum arquivo do banco está em {}",
            ajustes.arquivos.display()
        ));
    }
    drop(db);

    if problemas.is_empty() {
        Ok(relatorio)
    } else {
        let problemas = problemas.join("\n  ");
        Err(Erro::Interno(format!(
            "{relatorio}NÃO SERVE:\n  {problemas}"
        )))
    }
}
