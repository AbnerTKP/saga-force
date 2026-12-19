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

/// Em call, com um jogo pesado na frente, o Windows deixa a voz para depois: ela passa a vir antes
/// dos programas comuns e sai da economia de energia. Fora da call, volta ao normal.
pub fn por_a_voz_na_frente(sim: bool) {
    #[cfg(windows)]
    prioridade::por(sim);
    #[cfg(not(windows))]
    let _ = sim;
}

#[cfg(windows)]
mod prioridade {
    use windows_sys::Win32::System::Threading::{
        ABOVE_NORMAL_PRIORITY_CLASS, GetCurrentProcess, GetPriorityClass, NORMAL_PRIORITY_CLASS,
        PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION, PROCESS_POWER_THROTTLING_STATE,
        ProcessPowerThrottling, SetPriorityClass, SetProcessInformation,
    };

    pub fn por(sim: bool) {
        let quero = if sim {
            ABOVE_NORMAL_PRIORITY_CLASS
        } else {
            NORMAL_PRIORITY_CLASS
        };
        // O controle diz em que se manda; o estado zerado, que nada disso se aplica. Sem controle
        // nenhum, o Windows volta a decidir sozinho.
        let energia = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: if sim {
                PROCESS_POWER_THROTTLING_EXECUTION_SPEED
                    | PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION
            } else {
                0
            },
            StateMask: 0,
        };
        // SAFETY: só mexe neste processo, cuja alça vale sempre; `energia` vive até o fim da
        // chamada, e o tamanho passado é o dela.
        unsafe {
            let este = GetCurrentProcess();
            if GetPriorityClass(este) == quero {
                return;
            }
            let deu = SetPriorityClass(este, quero) != 0;
            let solto = SetProcessInformation(
                este,
                ProcessPowerThrottling,
                (&raw const energia).cast(),
                size_of_val(&energia) as u32,
            ) != 0;
            let onde = if sim {
                "na frente"
            } else {
                "no lugar de sempre"
            };
            eprintln!("a voz {onde}: prioridade {deu}, energia {solto}");
        }
    }

    #[cfg(test)]
    mod testes {
        use super::*;

        #[test]
        fn a_voz_passa_a_frente_e_volta() {
            // SAFETY: a alça do próprio processo vale sempre.
            let agora = || unsafe { GetPriorityClass(GetCurrentProcess()) };
            por(true);
            assert_eq!(agora(), ABOVE_NORMAL_PRIORITY_CLASS);
            por(false);
            assert_eq!(agora(), NORMAL_PRIORITY_CLASS);
        }
    }
}
