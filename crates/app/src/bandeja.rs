//! O ícone ao lado do relógio. O X não fecha o app: esconde a janela, como no Discord, e é por este ícone
//! que ela volta, ou que se sai de vez.

// Só o Windows tem o ícone que os faz.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pedido {
    Abrir,
    Sair,
}

pub use este::Bandeja;

/// O ícone tem a própria linha de execução: enquanto o menu dele está aberto, quem o abriu não faz mais
/// nada, e a call não pode esperar por isso.
#[cfg(windows)]
mod este {
    use super::Pedido;
    use crate::registro::anotar;
    use futures::channel::mpsc::UnboundedSender;
    use std::{
        cell::OnceCell,
        ptr::{null, null_mut},
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
            mpsc,
        },
    };
    use windows_sys::Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW},
        UI::{
            Shell::{
                NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE,
                NIM_MODIFY, NIM_SETVERSION, NIN_BALLOONUSERCLICK, NIN_SELECT, NINF_KEY,
                NOTIFYICON_VERSION_4, NOTIFYICONDATAW, Shell_NotifyIconW,
            },
            WindowsAndMessaging::{
                AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
                DestroyWindow, DispatchMessageW, GetMessageW, GetSystemMetrics, HICON, IMAGE_ICON,
                KillTimer, LR_DEFAULTCOLOR, LoadImageW, MF_SEPARATOR, MF_STRING, MSG, PostMessageW,
                PostQuitMessage, RegisterClassW, RegisterWindowMessageW, SM_CXSMICON, SM_CYSMICON,
                SMTO_ABORTIFHUNG, SendMessageTimeoutW, SetForegroundWindow, SetMenuDefaultItem,
                SetTimer, TPM_BOTTOMALIGN, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON,
                TrackPopupMenu, WM_APP, WM_CLOSE, WM_CONTEXTMENU, WM_DESTROY, WM_NULL, WM_TIMER,
                WNDCLASSW,
            },
        },
    };

    /// O que o Windows conta do ícone: clique, menu, o aviso clicado.
    const DO_ICONE: u32 = WM_APP + 1;
    const AVISAR: u32 = WM_APP + 2;
    const PELO_TECLADO: u32 = NIN_SELECT | NINF_KEY;

    const ABRIR: usize = 1;
    const SAIR: usize = 2;

    /// Ligando o computador, o app pode chegar antes da barra de tarefas.
    const DE_NOVO: u32 = 5000;

    pub struct Bandeja {
        /// A janela que ouve o ícone, como número: a alça só se usa para mandar recados.
        janela: usize,
        a_vista: Arc<AtomicBool>,
    }

    impl Bandeja {
        pub fn nova(pede: UnboundedSender<Pedido>) -> Option<Self> {
            let a_vista = Arc::new(AtomicBool::new(false));
            let (conta, soube) = mpsc::channel();
            let dela = a_vista.clone();
            let linha = std::thread::Builder::new().name("bandeja".into());
            linha.spawn(move || viver(pede, dela, &conta)).ok()?;
            let janela = soube.recv().ok().filter(|j| *j != 0);
            if janela.is_none() {
                anotar("bandeja", "o ícone não nasceu: o X volta a fechar o app");
            }
            Some(Self {
                janela: janela?,
                a_vista,
            })
        }

        /// Se o ícone está lá. Sem ele, quem escondesse a janela não teria como a trazer de volta.
        pub fn a_vista(&self) -> bool {
            self.a_vista.load(Ordering::Relaxed)
        }

        /// O recado de que o app continua aberto.
        pub fn avisar(&self) {
            // SAFETY: só manda um recado; se a janela já se foi, o Windows o recusa.
            unsafe { PostMessageW(self.janela as HWND, AVISAR, 0, 0) };
        }
    }

    impl Drop for Bandeja {
        /// Espera o ícone sair: se o programa acabasse antes, ele ficaria lá até alguém passar o mouse.
        fn drop(&mut self) {
            // SAFETY: como acima, e só espera dois segundos.
            unsafe {
                SendMessageTimeoutW(
                    self.janela as HWND,
                    WM_CLOSE,
                    0,
                    0,
                    SMTO_ABORTIFHUNG,
                    2000,
                    null_mut(),
                )
            };
        }
    }

    struct Dono {
        pede: UnboundedSender<Pedido>,
        a_vista: Arc<AtomicBool>,
        icone: HICON,
        /// O recado do Windows de que a barra de tarefas nasceu de novo, e sem o nosso ícone.
        barra_nova: u32,
    }

    thread_local! {
        static DONO: OnceCell<Dono> = const { OnceCell::new() };
    }

    fn largo(texto: &str) -> Vec<u16> {
        texto.encode_utf16().chain([0]).collect()
    }

    /// Escreve no espaço dado, cortando o que não couber e deixando o zero do fim.
    fn escrever(onde: &mut [u16], texto: &str) {
        let cabe = onde.len() - 1;
        for (lugar, letra) in onde[..cabe].iter_mut().zip(texto.encode_utf16()) {
            *lugar = letra;
        }
    }

    /// Deixa o menu escuro em quem usa o Windows escuro. A função não tem nome, só o número 135: é a que o
    /// Explorador e os navegadores usam. Se um dia ela sumir, o menu volta a ser claro, e mais nada.
    fn menu_no_tema() {
        const ACOMPANHA: i32 = 1;
        // SAFETY: a biblioteca é do Windows e nunca se solta; a função recebe e devolve um número.
        unsafe {
            let uxtheme = LoadLibraryW(largo("uxtheme.dll").as_ptr());
            if !uxtheme.is_null()
                && let Some(funcao) = GetProcAddress(uxtheme, 135 as _)
            {
                let jeito: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(funcao);
                jeito(ACOMPANHA);
            }
        }
    }

    fn viver(pede: UnboundedSender<Pedido>, a_vista: Arc<AtomicBool>, conta: &mpsc::Sender<usize>) {
        menu_no_tema();
        let nome = largo("SAGA FORCE bandeja");
        // SAFETY: os textos vivem até o fim da função, e a janela e os recados são desta linha de
        // execução. O ícone é o 1 do programa, o mesmo da janela.
        unsafe {
            let programa = GetModuleHandleW(null());
            let icone = LoadImageW(
                programa,
                1 as _,
                IMAGE_ICON,
                GetSystemMetrics(SM_CXSMICON),
                GetSystemMetrics(SM_CYSMICON),
                LR_DEFAULTCOLOR,
            );
            let dono = Dono {
                pede,
                a_vista,
                icone,
                barra_nova: RegisterWindowMessageW(largo("TaskbarCreated").as_ptr()),
            };
            DONO.with(|d| drop(d.set(dono)));
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(atender),
                hInstance: programa,
                lpszClassName: nome.as_ptr(),
                ..Default::default()
            });
            // Nunca aparece. Não é das que só recebem recados porque essas não sabem da barra nova.
            let janela = CreateWindowExW(
                0,
                nome.as_ptr(),
                nome.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                programa,
                null(),
            );
            let _ = conta.send(janela as usize);
            if janela.is_null() {
                return;
            }
            com_o_dono(|d| d.por(janela));
            let mut recado = MSG::default();
            while GetMessageW(&mut recado, null_mut(), 0, 0) > 0 {
                DispatchMessageW(&recado);
            }
        }
    }

    fn com_o_dono<T>(f: impl FnOnce(&Dono) -> T) -> Option<T> {
        DONO.try_with(|d| d.get().map(f)).ok().flatten()
    }

    unsafe extern "system" fn atender(janela: HWND, qual: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        if com_o_dono(|d| d.atender(janela, qual, w, l)) == Some(true) {
            return 0;
        }
        // SAFETY: repassa o que o Windows mandou.
        unsafe { DefWindowProcW(janela, qual, w, l) }
    }

    impl Dono {
        fn atender(&self, janela: HWND, qual: u32, w: WPARAM, l: LPARAM) -> bool {
            match qual {
                DO_ICONE => match l as u32 & 0xffff {
                    NIN_SELECT | PELO_TECLADO | NIN_BALLOONUSERCLICK => self.pedir(Pedido::Abrir),
                    WM_CONTEXTMENU => self.menu(janela, w),
                    _ => {}
                },
                AVISAR => self.avisar(janela),
                WM_TIMER => self.por(janela),
                // SAFETY: a janela é desta linha de execução, que é quem está aqui.
                WM_CLOSE => unsafe {
                    DestroyWindow(janela);
                },
                WM_DESTROY => {
                    self.a_vista.store(false, Ordering::Relaxed);
                    // SAFETY: como acima; os dados dizem o próprio tamanho.
                    unsafe {
                        Shell_NotifyIconW(NIM_DELETE, &dados(janela));
                        PostQuitMessage(0);
                    }
                }
                _ if qual == self.barra_nova => self.por(janela),
                _ => return false,
            }
            true
        }

        fn pedir(&self, pedido: Pedido) {
            let _ = self.pede.unbounded_send(pedido);
        }

        fn por(&self, janela: HWND) {
            let mut d = dados(janela);
            d.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
            d.uCallbackMessage = DO_ICONE;
            d.hIcon = self.icone;
            escrever(&mut d.szTip, instalador::NOME);
            d.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            // SAFETY: os dados dizem o próprio tamanho, e a janela é desta linha de execução.
            unsafe {
                // Com a barra ocupada, o Windows diz que não pôs e põe: por isso o segundo pedido.
                let deu =
                    Shell_NotifyIconW(NIM_ADD, &d) != 0 || Shell_NotifyIconW(NIM_MODIFY, &d) != 0;
                if deu {
                    Shell_NotifyIconW(NIM_SETVERSION, &d);
                    KillTimer(janela, 1);
                } else {
                    SetTimer(janela, 1, DE_NOVO, None);
                }
                self.a_vista.store(deu, Ordering::Relaxed);
            }
        }

        fn avisar(&self, janela: HWND) {
            let mut d = dados(janela);
            d.uFlags = NIF_INFO;
            escrever(&mut d.szInfoTitle, "O SAGA FORCE continua aberto");
            escrever(
                &mut d.szInfo,
                "Ele fica neste ícone, ao lado do relógio, e a call não cai. Para fechar de vez, \
                 clique nele com o botão direito e em Sair.",
            );
            // SAFETY: os dados dizem o próprio tamanho.
            unsafe { Shell_NotifyIconW(NIM_MODIFY, &d) };
        }

        /// `onde` é o canto do ícone, com o `x` e o `y` juntos num número só.
        fn menu(&self, janela: HWND, onde: WPARAM) {
            let (x, y) = (onde as u16 as i16, (onde >> 16) as u16 as i16);
            let abrir = largo(&format!("Abrir o {}", instalador::NOME));
            let sair = largo("Sair");
            // SAFETY: os textos vivem mais que o menu, que se desfaz aqui mesmo.
            let escolhido = unsafe {
                let menu = CreatePopupMenu();
                AppendMenuW(menu, MF_STRING, ABRIR, abrir.as_ptr());
                AppendMenuW(menu, MF_SEPARATOR, 0, null());
                AppendMenuW(menu, MF_STRING, SAIR, sair.as_ptr());
                SetMenuDefaultItem(menu, ABRIR as u32, 0);
                // Sem isto, e sem o recado vazio depois, clicar fora não fecha o menu.
                SetForegroundWindow(janela);
                let jeito = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN;
                let escolhido = TrackPopupMenu(menu, jeito, x.into(), y.into(), 0, janela, null());
                PostMessageW(janela, WM_NULL, 0, 0);
                DestroyMenu(menu);
                escolhido as usize
            };
            match escolhido {
                ABRIR => self.pedir(Pedido::Abrir),
                SAIR => self.pedir(Pedido::Sair),
                _ => {}
            }
        }
    }

    fn dados(janela: HWND) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: janela,
            uID: 1,
            ..Default::default()
        }
    }

    #[cfg(test)]
    mod testes {
        use super::escrever;

        #[test]
        fn o_texto_comprido_se_corta_e_termina_em_zero() {
            let mut onde = [7; 4];
            onde[3] = 0;
            escrever(&mut onde, "saga");
            assert_eq!(onde, [b's'.into(), b'a'.into(), b'g'.into(), 0]);
        }
    }
}

/// No Mac o app continua no Dock, e no Linux cada ambiente trata disto de um jeito: lá o X fecha.
#[cfg(not(windows))]
mod este {
    use super::Pedido;
    use futures::channel::mpsc::UnboundedSender;

    pub enum Bandeja {}

    impl Bandeja {
        pub fn nova(_: UnboundedSender<Pedido>) -> Option<Self> {
            None
        }

        pub fn a_vista(&self) -> bool {
            match *self {}
        }

        pub fn avisar(&self) {
            match *self {}
        }
    }
}
