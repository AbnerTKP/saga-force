//! A Saga antiga neste Windows: achar, tirar, e fechar a tela que ela deixa aberta ao se atualizar.

use crate::Erro;
use std::{path::PathBuf, process::Command};
use windows::{
    Win32::{
        Foundation::{CloseHandle, HWND, LPARAM, WPARAM},
        System::Threading::{
            OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            QueryFullProcessImageNameW,
        },
        UI::WindowsAndMessaging::{
            EnumWindows, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible, PostMessageW,
            WM_CLOSE,
        },
    },
    core::{BOOL, PWSTR},
};
use windows_registry::CURRENT_USER;

pub struct Antiga {
    desinstalador: PathBuf,
}

impl Antiga {
    /// O instalador dela faz este código a partir do `appId`, e ele é o mesmo em todo computador.
    pub const CHAVE: &str = "25323771-893b-5899-8a59-fe279377e339";
    pub const NOME_NO_ARRANQUE: &str = "Saga";

    pub(crate) fn achar(registro: &str) -> Option<Self> {
        let chave = CURRENT_USER
            .open(format!(r"{registro}\Uninstall\{}", Self::CHAVE))
            .ok()?;
        let nome = chave.get_string("DisplayName").ok()?;
        let comando = chave.get_string("UninstallString").ok()?;
        // O caminho vem entre aspas, e depois dele as opções.
        let desinstalador = PathBuf::from(comando.strip_prefix('"')?.split_once('"')?.0);
        (nome.starts_with("Saga ") && desinstalador.is_file()).then_some(Self { desinstalador })
    }

    pub(crate) fn desinstalar(&self) -> Result<(), Erro> {
        // Calado, e só desta conta. Ele se copia para outro lugar e segue sozinho.
        Command::new(&self.desinstalador)
            .args(["/currentuser", "/S"])
            .spawn()?;
        Ok(())
    }
}

/// Ao se atualizar, a Saga abre uma janelinha por cima de tudo, que só se fecha quando aparece outra
/// janela dela, e ela não volta mais: sem isto, ficaria dois minutos na frente do SAGA FORCE.
/// Diz quantas fechou.
pub fn fechar_a_tela_dela() -> usize {
    unsafe extern "system" fn cada(janela: HWND, fechadas: LPARAM) -> BOOL {
        // SAFETY: `fechadas` aponta para o contador da função de fora, que espera o fim da volta.
        unsafe {
            if IsWindowVisible(janela).as_bool() && titulo(janela) == "Saga" && e_dela(janela) {
                let _ = PostMessageW(Some(janela), WM_CLOSE, WPARAM(0), LPARAM(0));
                *(fechadas.0 as *mut usize) += 1;
            }
        }
        true.into()
    }
    let mut fechadas = 0_usize;
    // SAFETY: o contador vive mais que a chamada, e a volta acontece nesta linha de execução.
    unsafe {
        let _ = EnumWindows(Some(cada), LPARAM((&raw mut fechadas) as isize));
    }
    fechadas
}

/// Se este processo já pôs uma janela na tela.
pub fn tem_janela(processo: u32) -> bool {
    unsafe extern "system" fn cada(janela: HWND, procura: LPARAM) -> BOOL {
        // SAFETY: `procura` aponta para o par da função de fora, que espera o fim da volta.
        unsafe {
            let procura = &mut *(procura.0 as *mut (u32, bool));
            let mut dono = 0;
            GetWindowThreadProcessId(janela, Some(&mut dono));
            procura.1 |= dono == procura.0 && IsWindowVisible(janela).as_bool();
        }
        true.into()
    }
    let mut procura = (processo, false);
    // SAFETY: o par vive mais que a chamada, e a volta acontece nesta linha de execução.
    unsafe {
        let _ = EnumWindows(Some(cada), LPARAM((&raw mut procura) as isize));
    }
    procura.1
}

fn titulo(janela: HWND) -> String {
    let mut letras = [0; 64];
    // SAFETY: escreve só no espaço dado.
    let quantas = unsafe { GetWindowTextW(janela, &mut letras) };
    String::from_utf16_lossy(&letras[..usize::try_from(quantas).unwrap_or(0)])
}

/// Quem desenha a janelinha é o PowerShell. Uma janela de outro programa com o mesmo nome fica em paz.
fn e_dela(janela: HWND) -> bool {
    let mut caminho = [0; 1024];
    let mut tamanho = caminho.len() as u32;
    // SAFETY: a alça é nossa e se fecha aqui; o caminho só se escreve no espaço dado.
    unsafe {
        let mut processo = 0;
        GetWindowThreadProcessId(janela, Some(&mut processo));
        let Ok(alca) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, processo) else {
            return false;
        };
        let leu = QueryFullProcessImageNameW(
            alca,
            PROCESS_NAME_WIN32,
            PWSTR(caminho.as_mut_ptr()),
            &mut tamanho,
        );
        let _ = CloseHandle(alca);
        let caminho = String::from_utf16_lossy(&caminho[..tamanho as usize]).to_lowercase();
        leu.is_ok() && caminho.ends_with(r"\powershell.exe")
    }
}
