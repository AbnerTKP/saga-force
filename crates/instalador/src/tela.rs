//! A telinha de quem espera: o nome, o que está acontecendo e uma barra que anda. Entre o app velho fechar
//! e o novo aparecer passam uns segundos, e sem ela pareceria que o app sumiu.

use std::{
    cell::RefCell,
    sync::mpsc,
    thread::{self, JoinHandle},
    time::Instant,
};
use windows::{
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::{
            Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute},
            Gdi::{
                BeginPaint, BitBlt, CLEARTYPE_QUALITY, CreateCompatibleBitmap, CreateCompatibleDC,
                CreateFontW, CreateSolidBrush, DT_END_ELLIPSIS, DT_NOPREFIX, DT_SINGLELINE,
                DeleteDC, DeleteObject, DrawTextW, EndPaint, FW_BOLD, FW_NORMAL, FillRect, HBITMAP,
                HDC, InvalidateRect, PAINTSTRUCT, SRCCOPY, SelectObject, SetBkMode, SetTextColor,
                TRANSPARENT,
            },
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            HiDpi::GetDpiForSystem,
            WindowsAndMessaging::{
                CreateWindowExW, DI_NORMAL, DefWindowProcW, DestroyIcon, DispatchMessageW,
                DrawIconEx, GetClientRect, GetMessageW, GetSystemMetrics, HICON, IDC_APPSTARTING,
                IMAGE_ICON, LR_DEFAULTCOLOR, LoadCursorW, LoadImageW, MSG, PostMessageW,
                PostQuitMessage, RegisterClassW, SM_CXSCREEN, SM_CYSCREEN, SW_SHOWNOACTIVATE,
                SetTimer, ShowWindow, WM_CLOSE, WM_DESTROY, WM_ERASEBKGND, WM_PAINT, WM_TIMER,
                WNDCLASSW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
            },
        },
    },
    core::{HSTRING, PCWSTR, w},
};

const LARGURA: i32 = 380;
const ALTURA: i32 = 124;
/// De quanto em quanto a barra anda, e quanto ela leva para atravessar.
const QUADRO: u32 = 16;
const VOLTA: f32 = 1.5;

/// As cores do tema Brasa, em `0xRRGGBB`.
const FUNDO: u32 = 0x1b1516;
const BORDA: u32 = 0x3a3031;
const TRILHO: u32 = 0x2c2526;
const ACENTO: u32 = 0xff4b3e;
const TEXTO_FORTE: u32 = 0xfbf6f5;
const TEXTO: u32 = 0xc9bcbb;

struct Cena {
    texto: String,
    desde: Instant,
    icone: Option<HICON>,
    dpi: i32,
}

thread_local! {
    /// Cada telinha vive na sua linha de execução.
    static CENA: RefCell<Option<Cena>> = const { RefCell::new(None) };
}

/// Fica na tela até sair de cena.
pub struct Tela {
    janela: isize,
    linha: Option<JoinHandle<()>>,
}

impl Tela {
    /// `None` quando o Windows não deixa: instalar sem telinha é melhor que não instalar.
    pub fn abrir(texto: &str) -> Option<Self> {
        let texto = texto.to_owned();
        let (diz, soube) = mpsc::channel();
        let linha = thread::spawn(move || {
            // SAFETY: a janela, a cena e as mensagens dela são todas desta linha.
            unsafe {
                let janela = criar(texto).ok();
                let _ = diz.send(janela.map(|j| j.0 as isize));
                let mut mensagem = MSG::default();
                while janela.is_some() && GetMessageW(&raw mut mensagem, None, 0, 0).0 > 0 {
                    DispatchMessageW(&raw const mensagem);
                }
            }
        });
        Some(Self {
            janela: soube.recv().ok().flatten()?,
            linha: Some(linha),
        })
    }
}

impl Drop for Tela {
    fn drop(&mut self) {
        // SAFETY: só deixa uma mensagem; uma janela que já fechou a recusa.
        unsafe {
            let janela = HWND(self.janela as *mut _);
            let _ = PostMessageW(Some(janela), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        if let Some(linha) = self.linha.take() {
            let _ = linha.join();
        }
    }
}

unsafe fn criar(texto: String) -> windows::core::Result<HWND> {
    // SAFETY: os textos e a classe vivem até o fim da chamada, e o Windows copia o que guarda.
    unsafe {
        let dpi = i32::try_from(GetDpiForSystem()).unwrap_or(96);
        let modulo = GetModuleHandleW(None)?;
        let lado = 40 * dpi / 96;
        // O ícone do próprio instalador.
        let icone = LoadImageW(
            Some(modulo.into()),
            PCWSTR(std::ptr::without_provenance(1)),
            IMAGE_ICON,
            lado,
            lado,
            LR_DEFAULTCOLOR,
        );
        CENA.set(Some(Cena {
            texto,
            desde: Instant::now(),
            icone: icone.ok().map(|i| HICON(i.0)),
            dpi,
        }));
        let classe = WNDCLASSW {
            lpfnWndProc: Some(ouvir),
            hInstance: modulo.into(),
            hCursor: LoadCursorW(None, IDC_APPSTARTING)?,
            lpszClassName: w!("SagaForceInstalando"),
            ..Default::default()
        };
        RegisterClassW(&raw const classe);
        let (largura, altura) = (LARGURA * dpi / 96, ALTURA * dpi / 96);
        let janela = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            classe.lpszClassName,
            w!("Instalando o SAGA FORCE"),
            WS_POPUP,
            (GetSystemMetrics(SM_CXSCREEN) - largura) / 2,
            (GetSystemMetrics(SM_CYSCREEN) - altura) / 2,
            largura,
            altura,
            None,
            None,
            Some(modulo.into()),
            None,
        )?;
        // Só o Windows 11 arredonda; nos outros ela fica reta.
        let canto = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            janela,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&raw const canto).cast(),
            size_of_val(&canto) as u32,
        );
        SetTimer(Some(janela), 1, QUADRO, None);
        // Sem tomar o teclado: a pessoa pode estar escrevendo noutro lugar.
        let _ = ShowWindow(janela, SW_SHOWNOACTIVATE);
        Ok(janela)
    }
}

unsafe extern "system" fn ouvir(janela: HWND, qual: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: o Windows chama isto na linha da janela, com os argumentos de cada mensagem.
    unsafe {
        match qual {
            WM_TIMER => {
                let _ = InvalidateRect(Some(janela), None, false);
            }
            // O desenho cobre tudo; apagar antes faria piscar.
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => {
                let mut pintura = PAINTSTRUCT::default();
                let tela = BeginPaint(janela, &raw mut pintura);
                let mut area = RECT::default();
                let _ = GetClientRect(janela, &raw mut area);
                CENA.with_borrow(|cena| {
                    if let Some(cena) = cena {
                        let agora = cena.desde.elapsed().as_secs_f32();
                        por_inteiro(tela, area, cena, agora);
                    }
                });
                let _ = EndPaint(janela, &raw const pintura);
            }
            WM_DESTROY => {
                if let Some(icone) = CENA.take().and_then(|c| c.icone) {
                    let _ = DestroyIcon(icone);
                }
                PostQuitMessage(0);
            }
            _ => return DefWindowProcW(janela, qual, w, l),
        }
    }
    LRESULT(0)
}

/// Desenha à parte e só então põe na tela: o meio do caminho não aparece.
unsafe fn por_inteiro(tela: HDC, area: RECT, cena: &Cena, agora: f32) {
    // SAFETY: o que se cria aqui se desfaz aqui.
    unsafe {
        let parte = CreateCompatibleDC(Some(tela));
        let papel: HBITMAP = CreateCompatibleBitmap(tela, area.right, area.bottom);
        let antes = SelectObject(parte, papel.into());
        desenhar(parte, area, cena, agora);
        let _ = BitBlt(
            tela,
            0,
            0,
            area.right,
            area.bottom,
            Some(parte),
            0,
            0,
            SRCCOPY,
        );
        SelectObject(parte, antes);
        let _ = DeleteObject(papel.into());
        let _ = DeleteDC(parte);
    }
}

/// Onde a barra está, em partes da largura: entra por um lado e sai pelo outro.
fn da_barra(agora: f32) -> (f32, f32) {
    let t = (agora / VOLTA).fract();
    // Sai devagar, corre no meio e chega devagar.
    let t = t * t * (3. - 2. * t);
    let inicio = 1.4 * t - 0.4;
    (inicio.clamp(0., 1.), (inicio + 0.4).clamp(0., 1.))
}

unsafe fn desenhar(tela: HDC, area: RECT, cena: &Cena, agora: f32) {
    let dpi = cena.dpi;
    let px = |n: i32| n * dpi / 96;
    // SAFETY: cada pincel e cada fonte se desfaz logo depois de usado.
    unsafe {
        let pintar = |area: RECT, cor| {
            let pincel = CreateSolidBrush(colorref(cor));
            FillRect(tela, &raw const area, pincel);
            let _ = DeleteObject(pincel.into());
        };
        let escrever = |texto: &str, (x, y): (i32, i32), tamanho, peso, cor| {
            let fonte = CreateFontW(
                -px(tamanho),
                0,
                0,
                0,
                peso,
                0,
                0,
                0,
                Default::default(),
                Default::default(),
                Default::default(),
                CLEARTYPE_QUALITY,
                0,
                &HSTRING::from("Segoe UI"),
            );
            let antes = SelectObject(tela, fonte.into());
            SetBkMode(tela, TRANSPARENT);
            SetTextColor(tela, colorref(cor));
            let mut letras: Vec<u16> = texto.encode_utf16().collect();
            let mut onde = RECT {
                left: px(x),
                top: px(y),
                right: area.right - px(24),
                bottom: area.bottom,
            };
            let como = DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS;
            DrawTextW(tela, &mut letras, &raw mut onde, como);
            SelectObject(tela, antes);
            let _ = DeleteObject(fonte.into());
        };
        pintar(area, BORDA);
        let fio = px(1).max(1);
        let dentro = RECT {
            left: fio,
            top: fio,
            right: area.right - fio,
            bottom: area.bottom - fio,
        };
        pintar(dentro, FUNDO);
        if let Some(icone) = cena.icone {
            let lado = px(40);
            let _ = DrawIconEx(tela, px(24), px(24), icone, lado, lado, 0, None, DI_NORMAL);
        }
        escrever("SAGA FORCE", (78, 22), 16, FW_BOLD.0 as i32, TEXTO_FORTE);
        escrever(&cena.texto, (78, 44), 14, FW_NORMAL.0 as i32, TEXTO);
        let trilho = RECT {
            left: px(24),
            top: area.bottom - px(32),
            right: area.right - px(24),
            bottom: area.bottom - px(28),
        };
        pintar(trilho, TRILHO);
        let (de, ate) = da_barra(agora);
        let ponto = |p: f32| trilho.left + ((trilho.right - trilho.left) as f32 * p) as i32;
        let barra = RECT {
            left: ponto(de),
            right: ponto(ate),
            ..trilho
        };
        pintar(barra, ACENTO);
    }
}

/// O Windows guarda as cores ao contrário.
fn colorref(cor: u32) -> COLORREF {
    COLORREF((cor & 0xff) << 16 | cor & 0xff00 | cor >> 16)
}

#[cfg(test)]
mod testes {
    use super::*;
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateDIBSection, DIB_RGB_COLORS, GdiFlush,
    };

    #[test]
    fn a_barra_atravessa_sem_sair_do_trilho() {
        assert_eq!(da_barra(0.), (0., 0.));
        let (de, ate) = da_barra(VOLTA / 2.);
        assert!((de - 0.3).abs() < 1e-3 && (ate - 0.7).abs() < 1e-3);
        for i in 0..200 {
            let (de, ate) = da_barra(i as f32 * 0.017);
            assert!((0. ..=1.).contains(&de) && de <= ate && ate <= 1.);
        }
    }

    /// Desenha numa folha da memória: nenhuma janela se abre.
    #[test]
    fn desenha_o_texto_e_a_barra() {
        let dpi = 144;
        let (largura, altura) = (LARGURA * dpi / 96, ALTURA * dpi / 96);
        let cena = Cena {
            texto: "Atualizando para a versão 1.2.3…".into(),
            desde: Instant::now(),
            icone: None,
            dpi,
        };
        let area = RECT {
            right: largura,
            bottom: altura,
            ..Default::default()
        };
        // SAFETY: os pontos são da folha criada aqui, lidos antes de ela se desfazer.
        let pontos: Vec<u32> = unsafe {
            let tela = CreateCompatibleDC(None);
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: largura,
                    biHeight: -altura,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut onde = std::ptr::null_mut();
            let papel = CreateDIBSection(
                Some(tela),
                &raw const info,
                DIB_RGB_COLORS,
                &raw mut onde,
                None,
                0,
            )
            .unwrap();
            let antes = SelectObject(tela, papel.into());
            desenhar(tela, area, &cena, VOLTA / 2.);
            let _ = GdiFlush();
            let pontos =
                std::slice::from_raw_parts(onde.cast::<u32>(), (largura * altura) as usize);
            let pontos = pontos.iter().map(|p| p & 0xff_ffff).collect();
            SelectObject(tela, antes);
            let _ = DeleteObject(papel.into());
            let _ = DeleteDC(tela);
            pontos
        };
        let cor = |x: i32, y: i32| pontos[(y * largura + x) as usize];
        assert_eq!(cor(0, 0), BORDA);
        assert_eq!(cor(10, 10), FUNDO);
        let meio_da_barra = altura - 30 * dpi / 96;
        assert_eq!(cor(largura / 2, meio_da_barra), ACENTO);
        assert_eq!(cor(40 * dpi / 96, meio_da_barra), TRILHO);
        // Onde fica o nome há letras claras.
        let claros = pontos.iter().filter(|p| **p == TEXTO_FORTE).count();
        assert!(claros > 100, "só {claros} pontos do nome");
        if let Some(pasta) = std::env::var_os("FOTOS") {
            let mut bmp = b"BM".to_vec();
            let bytes = pontos.len() as u32 * 4;
            for n in [54 + bytes, 0, 54, 40, largura as u32, (-altura) as u32] {
                bmp.extend(n.to_le_bytes());
            }
            bmp.extend([1, 0, 32, 0]);
            for n in [0, bytes, 0, 0, 0, 0] {
                bmp.extend(n.to_le_bytes());
            }
            bmp.extend(pontos.iter().flat_map(|p| p.to_le_bytes()));
            let onde = std::path::Path::new(&pasta).join("instalador.bmp");
            std::fs::write(onde, bmp).unwrap();
        }
    }
}
