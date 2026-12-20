//! O que só o sistema operacional sabe ou faz: se o app está instalado, abrir com o computador, se
//! trocar pela versão nova, vir encolhido.

use gpui::{Bounds, Pixels, Window};
use std::path::{Path, PathBuf};

#[cfg(windows)]
use {crate::registro::anotar, instalador::Lugar};

/// Como o servidor chama este sistema.
pub const QUAL: &str = if cfg!(windows) {
    "windows"
} else if cfg!(target_os = "macos") {
    "mac"
} else {
    "linux"
};

/// Se o app se troca sozinho. No Mac, sem o certificado da Apple, quem arrasta a versão nova para o
/// lugar é a pessoa.
pub const SE_TROCA: bool = !cfg!(target_os = "macos");

/// Num ensaio, a pasta em que tudo acontece: a instalação, os dados e a Saga de mentira.
pub fn ensaio() -> Option<PathBuf> {
    if cfg!(feature = "foto") {
        std::env::var_os("SAGA_FORCE_ENSAIO").map(PathBuf::from)
    } else {
        None
    }
}

#[cfg(windows)]
fn lugar() -> Option<Lugar> {
    let lugar = match ensaio() {
        Some(pasta) => Lugar::de_ensaio(&pasta),
        None => Lugar::deste_computador().ok()?,
    };
    lugar.sou_eu().then_some(lugar)
}

/// Se este é o app que a pessoa instalou, e não uma cópia solta ou de desenvolvimento.
pub fn instalado() -> bool {
    #[cfg(windows)]
    return lugar().is_some();
    #[cfg(target_os = "macos")]
    return std::env::current_exe().is_ok_and(|e| e.to_string_lossy().contains(".app/Contents/"));
    #[cfg(not(any(windows, target_os = "macos")))]
    std::env::var_os("APPIMAGE").is_some()
}

/// Se o app abre sozinho quando o computador liga. `None`: aqui não dá para saber, ou não vale.
pub fn abre_com_o_sistema() -> Option<bool> {
    #[cfg(windows)]
    return Some(lugar()?.abre_com_o_sistema());
    #[cfg(not(windows))]
    Some(arranque()?.0.exists())
}

pub fn abrir_com_o_sistema(liga: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        let lugar = lugar().ok_or("só vale no app instalado")?;
        lugar.abrir_com_o_sistema(liga).map_err(|e| e.to_string())
    }
    #[cfg(not(windows))]
    {
        use std::{fs, io::ErrorKind};
        let (arquivo, texto) = arranque().ok_or("só vale no app instalado")?;
        let pasta = arquivo.parent().ok_or("não achei a pasta")?;
        let fez = match liga {
            true => fs::create_dir_all(pasta).and_then(|()| fs::write(&arquivo, texto)),
            false => fs::remove_file(&arquivo),
        };
        match fez {
            Err(e) if liga || e.kind() != ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        }
    }
}

/// O arquivo que faz o sistema abrir o app ao ligar, e o que vai escrito nele.
#[cfg(target_os = "macos")]
fn arranque() -> Option<(PathBuf, String)> {
    const NOME: &str = "br.com.tkp.sagaforce";
    let eu = std::env::current_exe().ok().filter(|_| instalado())?;
    let eu = eu.to_str()?.replace('&', "&amp;").replace('<', "&lt;");
    let texto = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>Label</key><string>{NOME}</string>
  <key>ProgramArguments</key><array><string>{eu}</string><string>{}</string></array>
  <key>RunAtLoad</key><true/>
</dict></plist>
"#,
        instalador::ENCOLHIDO
    );
    let casa = PathBuf::from(std::env::var_os("HOME")?);
    let pasta = casa.join("Library/LaunchAgents");
    Some((pasta.join(format!("{NOME}.plist")), texto))
}

#[cfg(not(any(windows, target_os = "macos")))]
fn arranque() -> Option<(PathBuf, String)> {
    let eu = std::env::var("APPIMAGE").ok()?;
    // Dentro das aspas de um `.desktop`, estes têm de vir com uma barra antes, e o `%` dobrado.
    let mut entre_aspas = String::new();
    for c in eu.chars() {
        match c {
            '"' | '`' | '$' | '\\' => entre_aspas.extend(['\\', c]),
            '%' => entre_aspas.push_str("%%"),
            _ => entre_aspas.push(c),
        }
    }
    let texto = format!(
        "[Desktop Entry]\nType=Application\nName={}\nExec=\"{entre_aspas}\" {}\n",
        instalador::NOME,
        instalador::ENCOLHIDO
    );
    let pasta = crate::ajustes::dos_aplicativos()?;
    Some((pasta.join("autostart/saga-force.desktop"), texto))
}

/// O que fazer depois de trocar a versão.
#[derive(Clone, Copy, PartialEq)]
pub enum Depois {
    /// A pessoa fechou o app: a próxima abertura já é a nova.
    Nada,
    Abre,
    /// Estava encolhido, e trocar de versão não é motivo para vir à frente.
    AbreEncolhido,
}

/// Abre o instalador, que espera este app fechar antes de pôr o outro no lugar.
#[cfg(not(target_os = "linux"))]
pub fn trocar(instalador: &Path, depois: Depois) -> Result<(), String> {
    let mut comando = std::process::Command::new(instalador);
    comando.args(["/S", "--updated", instalador::ESPERA]);
    comando.arg(std::process::id().to_string());
    if depois != Depois::Nada {
        comando.arg("--force-run");
    }
    if depois == Depois::AbreEncolhido {
        comando.arg(instalador::ENCOLHIDO);
    }
    if let Some(pasta) = ensaio() {
        comando.arg("--ensaio").arg(pasta);
    }
    comando.spawn().map(drop).map_err(|e| e.to_string())
}

/// O AppImage é um arquivo só: o novo toma o lugar do velho, que continua aberto até fechar.
#[cfg(target_os = "linux")]
pub fn trocar(novo: &Path, depois: Depois) -> Result<(), String> {
    use std::{fs, os::unix::fs::PermissionsExt};
    let aqui = std::env::var_os("APPIMAGE").ok_or("só o AppImage se troca sozinho")?;
    let aqui = PathBuf::from(aqui);
    // Ao lado, para a troca ser um nome no lugar do outro: cortada no meio, o velho ainda abre.
    let ao_lado = aqui.with_extension("novo");
    let por = || {
        fs::copy(novo, &ao_lado)?;
        fs::set_permissions(&ao_lado, fs::Permissions::from_mode(0o755))?;
        fs::rename(&ao_lado, &aqui)
    };
    por().map_err(|e| e.to_string())?;
    if depois != Depois::Nada {
        // Este app ainda está fechando, e o novo encontraria o lugar ocupado.
        let espera = format!(
            "while kill -0 {} 2>/dev/null; do sleep 0.1; done; exec \"$0\" \"$@\"",
            std::process::id()
        );
        let abrir = std::process::Command::new("sh")
            .arg("-c")
            .arg(espera)
            .arg(&aqui)
            .args((depois == Depois::AbreEncolhido).then_some(instalador::ENCOLHIDO))
            .spawn();
        abrir.map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Tira a Saga antiga do computador. Os dados dela ficam.
pub fn aposentar_a_saga() {
    #[cfg(windows)]
    if let Some(lugar) = lugar() {
        match lugar.aposentar_a_saga() {
            Ok(true) => anotar("saga antiga", "saiu deste computador"),
            Ok(false) => {}
            Err(erro) => anotar("saga antiga", &format!("não saiu: {erro}")),
        }
    }
}

pub fn pedir_para_fechar() {
    #[cfg(windows)]
    instalador::dizer(
        "O SAGA FORCE está aberto. Clique com o botão direito no ícone dele, ao lado do relógio, escolha \
         Sair e tente de novo.",
    );
}

/// O que Aplicativos instalados chama. A pessoa já disse lá que quer tirar; aqui confirma-se uma vez.
pub fn desinstalar() {
    #[cfg(windows)]
    {
        let Some(lugar) = lugar() else { return };
        let certeza = ensaio().is_some()
            || instalador::perguntar(
                "Tirar o SAGA FORCE deste computador?\n\nSua conta, as mensagens e os seus ajustes continuam guardados.",
            );
        if certeza && let Err(erro) = lugar.desinstalar() {
            instalador::dizer(&format!("Não consegui tirar o SAGA FORCE: {erro}"));
        }
    }
}

#[cfg(windows)]
fn alca(window: &Window) -> Option<windows_sys::Win32::Foundation::HWND> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Win32(a) => Some(a.hwnd.get() as _),
        _ => None,
    }
}

/// Aberto pelo arranque do computador, o app vem encolhido e sem tomar o teclado: quem ligou a
/// máquina ia fazer outra coisa. Ao clicar nele, abre do tamanho e no lugar de sempre.
pub fn encolher(window: &Window, limites: Bounds<Pixels>) {
    #[cfg(windows)]
    if let Some(alca) = alca(window) {
        use windows_sys::Win32::{
            Foundation::RECT,
            UI::WindowsAndMessaging::{
                GetWindowPlacement, SW_SHOWMINNOACTIVE, SetWindowPlacement, WINDOWPLACEMENT,
            },
        };
        let escala = window.scale_factor();
        let em_pontos = |p: Pixels| (p.as_f32() * escala).round() as i32;
        let mut lugar = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        // SAFETY: a janela é nossa e está aberta; `lugar` diz o próprio tamanho.
        unsafe {
            GetWindowPlacement(alca, &mut lugar);
            lugar.showCmd = SW_SHOWMINNOACTIVE as u32;
            lugar.rcNormalPosition = RECT {
                left: em_pontos(limites.left()),
                top: em_pontos(limites.top()),
                right: em_pontos(limites.right()),
                bottom: em_pontos(limites.bottom()),
            };
            SetWindowPlacement(alca, &lugar);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = limites;
        window.minimize_window();
    }
}

/// Encolhida na barra de tarefas ou escondida na bandeja.
pub fn fora_da_vista(window: &Window) -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{IsIconic, IsWindowVisible};
        // SAFETY: a janela é nossa e está aberta, e as funções só a consultam.
        alca(window).is_some_and(|a| unsafe { IsIconic(a) != 0 || IsWindowVisible(a) == 0 })
    }
    #[cfg(not(windows))]
    {
        let _ = window;
        false
    }
}

/// Tira a janela da tela e da barra de tarefas. O app continua, com a call e tudo.
pub fn esconder(window: &Window) {
    #[cfg(windows)]
    if let Some(alca) = alca(window) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{SW_HIDE, ShowWindowAsync};
        // SAFETY: a janela é nossa e está aberta.
        unsafe { ShowWindowAsync(alca, SW_HIDE) };
    }
    #[cfg(not(windows))]
    let _ = window;
}

/// Põe a janela na frente, de onde quer que ela esteja.
pub fn trazer(window: &Window) {
    #[cfg(windows)]
    if let Some(alca) = alca(window) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            IsWindowVisible, SW_SHOW, ShowWindowAsync,
        };
        // SAFETY: a janela é nossa e está aberta.
        unsafe {
            if IsWindowVisible(alca) == 0 {
                ShowWindowAsync(alca, SW_SHOW);
            }
        }
    }
    window.activate_window();
}

/// Se o computador está desligando, ou a pessoa saindo da conta do Windows.
pub fn desligando() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SHUTTINGDOWN};
        // SAFETY: só consulta o sistema.
        unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) != 0 }
    }
    #[cfg(not(windows))]
    false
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
