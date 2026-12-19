//! Um SAGA FORCE por computador. Abrindo junto com o Windows, clicar no ícone com o app já aberto é o
//! normal: sem isto nasceria um segundo, e a pessoa apareceria duas vezes na call. Quem chega depois
//! só chama o primeiro para a frente, e sai.

use futures::channel::mpsc;

/// Enquanto existir, é este o SAGA FORCE do computador.
pub struct Unico {
    /// Alguém abriu o app de novo.
    pub chamaram: mpsc::UnboundedReceiver<()>,
    _segura: este::Segura,
}

/// `None` quando já há um aberto, que acabou de ser chamado.
pub fn pegar(nome: &str) -> Option<Unico> {
    let (avisa, chamaram) = mpsc::unbounded();
    Some(Unico {
        chamaram,
        _segura: este::pegar(nome, avisa)?,
    })
}

#[cfg(windows)]
mod este {
    use futures::channel::mpsc;
    use windows_sys::Win32::{
        Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_OBJECT_0},
        System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForSingleObject},
        UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow},
    };

    /// Um evento do Windows com o nosso nome: ele é de quem o criar primeiro, e some com o processo.
    pub struct Segura(HANDLE);

    impl Drop for Segura {
        fn drop(&mut self) {
            // SAFETY: a alça é nossa. A linha de execução que espera por ela tem a dela.
            unsafe { CloseHandle(self.0) };
        }
    }

    fn evento(nome: &str) -> (HANDLE, bool) {
        let nome: Vec<u16> = format!("Local\\{nome}\0").encode_utf16().collect();
        // SAFETY: o nome termina em zero e vive até o fim da chamada.
        unsafe {
            let alca = CreateEventW(std::ptr::null(), 0, 0, nome.as_ptr());
            (alca, GetLastError() == ERROR_ALREADY_EXISTS)
        }
    }

    pub fn pegar(nome: &str, avisa: mpsc::UnboundedSender<()>) -> Option<Segura> {
        let (alca, ja_havia) = evento(nome);
        if alca.is_null() {
            // Sem saber, abre: dois abertos incomodam menos que nenhum.
            return Some(Segura(alca));
        }
        let segura = Segura(alca);
        if ja_havia {
            // SAFETY: só cede a vez de vir para a frente, que é de quem a pessoa acabou de clicar.
            unsafe {
                AllowSetForegroundWindow(ASFW_ANY);
                SetEvent(segura.0);
            }
            return None;
        }
        let nome = nome.to_owned();
        std::thread::spawn(move || {
            let (alca, _) = evento(&nome);
            // SAFETY: a alça é desta linha de execução, que dura até o programa acabar.
            while unsafe { WaitForSingleObject(alca, INFINITE) } == WAIT_OBJECT_0 {
                if avisa.unbounded_send(()).is_err() {
                    break;
                }
            }
            // SAFETY: como acima.
            unsafe { CloseHandle(alca) };
        });
        Some(segura)
    }

    #[cfg(test)]
    mod testes {
        use futures::{StreamExt, executor::block_on};

        #[test]
        fn o_segundo_chama_o_primeiro_e_sai() {
            let nome = format!("SAGA FORCE teste {}", std::process::id());
            let mut primeiro = super::super::pegar(&nome).expect("não havia nenhum");
            assert!(super::super::pegar(&nome).is_none());
            assert_eq!(block_on(primeiro.chamaram.next()), Some(()));
            assert!(super::super::pegar(&nome).is_none());
            assert_eq!(block_on(primeiro.chamaram.next()), Some(()));
            assert!(super::super::pegar(&format!("{nome} outro")).is_some());
        }
    }
}

/// No Mac o sistema já não abre o mesmo app duas vezes. No Linux, um arquivo preso impede o segundo,
/// que sai calado.
#[cfg(not(windows))]
mod este {
    use futures::channel::mpsc;
    use std::fs::{File, TryLockError};

    pub struct Segura {
        _avisa: mpsc::UnboundedSender<()>,
        _arquivo: Option<File>,
    }

    pub fn pegar(nome: &str, avisa: mpsc::UnboundedSender<()>) -> Option<Segura> {
        let arquivo = crate::ajustes::pasta().and_then(|pasta| {
            std::fs::create_dir_all(&pasta).ok()?;
            File::create(pasta.join(format!("{nome}.aberto"))).ok()
        });
        if let Some(arquivo) = &arquivo
            && matches!(arquivo.try_lock(), Err(TryLockError::WouldBlock))
        {
            return None;
        }
        Some(Segura {
            _avisa: avisa,
            _arquivo: arquivo,
        })
    }
}
