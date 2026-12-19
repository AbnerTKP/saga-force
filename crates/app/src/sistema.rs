//! O que só o sistema operacional sabe ou faz: abrir o app quando o computador liga.

#[cfg(windows)]
mod janelas {
    use windows_registry::CURRENT_USER;

    const ONDE: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const NOME: &str = "SAGA FORCE";

    /// O programa instalado. Uma versão de desenvolvimento não se põe para abrir sozinha.
    fn instalado() -> Option<String> {
        let caminho = std::env::current_exe().ok()?;
        let em_teste = caminho.components().any(|c| c.as_os_str() == "target");
        (!em_teste).then(|| format!("\"{}\" --encolhido", caminho.display()))
    }

    pub fn abre() -> Option<bool> {
        let comando = instalado()?;
        let guardado = CURRENT_USER.open(ONDE).and_then(|c| c.get_string(NOME));
        Some(guardado.is_ok_and(|g| g == comando))
    }

    pub fn abrir(liga: bool) -> Result<(), String> {
        let comando = instalado().ok_or("só vale no app instalado")?;
        let chave = CURRENT_USER.create(ONDE).map_err(|e| e.message())?;
        if liga {
            chave.set_string(NOME, comando).map_err(|e| e.message())
        } else {
            // Apagar o que não existe é já estar desligado.
            let _ = chave.remove_value(NOME);
            Ok(())
        }
    }
}

/// Se o app abre sozinho quando o computador liga. `None`: aqui não dá para saber, ou não vale.
pub fn abre_com_o_sistema() -> Option<bool> {
    #[cfg(windows)]
    return janelas::abre();
    #[cfg(not(windows))]
    None
}

pub fn abrir_com_o_sistema(liga: bool) -> Result<(), String> {
    #[cfg(windows)]
    return janelas::abrir(liga);
    #[cfg(not(windows))]
    {
        let _ = liga;
        Err("neste sistema ainda não dá".into())
    }
}
