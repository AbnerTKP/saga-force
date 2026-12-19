//! O que a janela por cima do jogo pede direto ao Windows.

use gpui::Window;
use nucleo::sobreposta::Lugar;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::{
    Foundation::{HWND, POINT},
    UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetCursorPos, GetWindowLongPtrW, HWND_NOTOPMOST, HWND_TOPMOST, LWA_ALPHA,
        SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetLayeredWindowAttributes, SetWindowLongPtrW,
        SetWindowPos, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
    },
};

pub const DA: bool = true;

/// A janela, para o Windows. Depois que ela fecha, os pedidos só não fazem nada.
#[derive(Clone, Copy)]
pub struct Nativa(HWND);

impl Nativa {
    pub fn de(window: &Window) -> Option<Self> {
        match HasWindowHandle::window_handle(window).ok()?.as_raw() {
            RawWindowHandle::Win32(w) => Some(Self(w.hwnd.get() as HWND)),
            _ => None,
        }
    }

    /// Travada, o clique e a mira passam por ela como se ela não existisse. Nunca toma o teclado.
    pub fn travar(self, sim: bool) {
        let passa = (WS_EX_TRANSPARENT | WS_EX_LAYERED) as isize;
        // SAFETY: só troca o estilo de uma janela deste processo.
        unsafe {
            let era = GetWindowLongPtrW(self.0, GWL_EXSTYLE) | WS_EX_NOACTIVATE as isize;
            let fica = if sim { era | passa } else { era & !passa };
            SetWindowLongPtrW(self.0, GWL_EXSTYLE, fica);
            if sim {
                // Sem dizer que ela é opaca, o Windows não a desenha.
                SetLayeredWindowAttributes(self.0, 0, 255, LWA_ALPHA);
            }
        }
        self.por_cima();
    }

    /// Há jogo que se põe na frente de tudo ao abrir. E de vez em quando o Windows diz que atendeu o pedido
    /// e não atende: insistir não adianta, mas tirar do alto e pôr de novo, sim.
    fn por_cima(self) {
        let quieta = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        // SAFETY: só muda a ordem de uma janela deste processo, e lê o estilo dela.
        unsafe {
            SetWindowPos(self.0, HWND_TOPMOST, 0, 0, 0, 0, quieta);
            if GetWindowLongPtrW(self.0, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST == 0 {
                SetWindowPos(self.0, HWND_NOTOPMOST, 0, 0, 0, 0, quieta);
                SetWindowPos(self.0, HWND_TOPMOST, 0, 0, 0, 0, quieta);
            }
        }
    }

    pub fn ir_para(self, l: Lugar, escala: f32) {
        let ponto = |v: f32| (v * escala).round() as i32;
        let (x, y) = (ponto(l.x), ponto(l.y));
        let (largura, altura) = (ponto(l.largura), ponto(l.altura));
        // SAFETY: só muda o lugar de uma janela deste processo.
        unsafe {
            SetWindowPos(self.0, HWND_TOPMOST, x, y, largura, altura, SWP_NOACTIVATE);
        }
    }
}

/// O ponteiro, em pontos da tela física. Os da janela não servem: ela anda junto.
pub fn ponteiro() -> Option<(f32, f32)> {
    let mut ponto = POINT { x: 0, y: 0 };
    // SAFETY: só escreve no ponto dado.
    let deu = unsafe { GetCursorPos(&raw mut ponto) };
    (deu != 0).then_some((ponto.x as f32, ponto.y as f32))
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::ptr::{null, null_mut};
    use windows_sys::{
        Win32::{
            Foundation::RECT,
            UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, GetWindowRect, WS_POPUP},
        },
        w,
    };

    /// Com uma janela que nunca aparece: o estilo é o que decide para quem vai o clique.
    #[test]
    fn travada_o_clique_passa_e_solta_ela_o_recebe() {
        // SAFETY: a classe é do próprio Windows, e a janela é destruída no fim.
        let janela = unsafe {
            CreateWindowExW(
                0,
                w!("STATIC"),
                null(),
                WS_POPUP,
                0,
                0,
                10,
                10,
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            )
        };
        assert!(!janela.is_null());
        // SAFETY: só lê o estilo.
        let estilo = || unsafe { GetWindowLongPtrW(janela, GWL_EXSTYLE) } as u32;
        let passa = WS_EX_TRANSPARENT | WS_EX_LAYERED;
        let sempre = WS_EX_NOACTIVATE | WS_EX_TOPMOST;
        Nativa(janela).travar(true);
        assert_eq!(estilo() & (passa | sempre), passa | sempre);
        Nativa(janela).travar(false);
        assert_eq!(estilo() & (passa | sempre), sempre);

        let lugar = Lugar {
            x: 100.,
            y: 40.,
            largura: 384.,
            altura: 216.,
        };
        Nativa(janela).ir_para(lugar, 1.5);
        let mut area = RECT::default();
        // SAFETY: a ficha vive até o fim da chamada; depois disto ninguém usa mais a janela.
        unsafe {
            GetWindowRect(janela, &raw mut area);
            DestroyWindow(janela);
        }
        let medida = (area.right - area.left, area.bottom - area.top);
        assert_eq!((area.left, area.top, medida), (150, 60, (576, 324)));
    }
}
