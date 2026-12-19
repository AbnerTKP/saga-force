//! As perguntas ao Windows. Nenhuma abre outro programa nem mexe no jogo: só se lê o que o sistema
//! já conta a qualquer um.

use nucleo::jogo::{AppDoSteam, Janela};
use std::{
    collections::{BTreeSet, HashMap},
    ffi::c_void,
    mem::size_of,
    path::PathBuf,
    ptr::null_mut,
    time::Duration,
};
use windows_registry::CURRENT_USER;
use windows_sys::{
    Win32::{
        Foundation::{CloseHandle, HWND, INVALID_HANDLE_VALUE, LPARAM},
        Graphics::Gdi::{
            BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC,
            GetDIBits, GetObjectW, HBITMAP, ReleaseDC,
        },
        System::{
            DataExchange::{
                CloseClipboard, GetClipboardData, OpenClipboard, RegisterClipboardFormatW,
            },
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
                TH32CS_SNAPPROCESS,
            },
            Memory::{GlobalLock, GlobalSize, GlobalUnlock},
            SystemInformation::GetTickCount,
        },
        UI::{
            Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
            WindowsAndMessaging::{
                EnumWindows, GCLP_HICON, GW_OWNER, GetClassLongPtrW, GetIconInfo, GetWindow,
                GetWindowTextW, GetWindowThreadProcessId, HICON, ICON_BIG, ICONINFO,
                IsWindowVisible, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_GETICON,
            },
        },
    },
    core::{BOOL, w},
};

pub const STEAM: &str = "steam.exe";
const DO_STEAM: &str = r"Software\Valve\Steam";
/// Quanto se espera a janela do jogo dizer qual é o ícone dela.
const PARA_O_ICONE: u32 = 200;

/// Até o zero, ou tudo.
fn texto(letras: &[u16]) -> String {
    let fim = letras.iter().position(|&l| l == 0).unwrap_or(letras.len());
    String::from_utf16_lossy(&letras[..fim])
}

/// Cada processo, com o nome do programa em minúsculas. Vale também para os jogos que um
/// antitrapaça protege: a lista não abre processo nenhum.
fn processos() -> HashMap<u32, String> {
    let mut lista = HashMap::new();
    // SAFETY: `dwSize` diz ao Windows o tamanho da ficha que ele preenche; a alça é fechada uma vez,
    // e só quando é boa.
    unsafe {
        let foto = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if foto == INVALID_HANDLE_VALUE {
            return lista;
        }
        let mut ficha: PROCESSENTRY32W = std::mem::zeroed();
        ficha.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut tem = Process32FirstW(foto, &raw mut ficha) != 0;
        while tem {
            let nome = texto(&ficha.szExeFile).to_lowercase();
            lista.insert(ficha.th32ProcessID, nome);
            tem = Process32NextW(foto, &raw mut ficha) != 0;
        }
        CloseHandle(foto);
    }
    lista
}

pub fn programas() -> BTreeSet<String> {
    processos().into_values().collect()
}

/// As janelas à vista que não pertencem a outra.
pub fn janelas() -> Vec<Janela> {
    unsafe extern "system" fn anotar(janela: HWND, lista: LPARAM) -> BOOL {
        // SAFETY: `lista` é o vetor logo abaixo, que vive até o `EnumWindows` voltar.
        unsafe { (*(lista as *mut Vec<HWND>)).push(janela) };
        1
    }
    let mut todas: Vec<HWND> = Vec::new();
    // SAFETY: o ponteiro vale durante a chamada, que é quando `anotar` o usa.
    unsafe { EnumWindows(Some(anotar), (&raw mut todas) as LPARAM) };
    let processos = processos();
    let ver = |janela: HWND| {
        let mut letras = [0u16; 256];
        let mut processo = 0;
        // SAFETY: uma janela que já fechou só devolve erro ou vazio; o título vem do que o Windows
        // guardou, sem perguntar ao programa, e cabe no espaço dito.
        unsafe {
            if IsWindowVisible(janela) == 0 || !GetWindow(janela, GW_OWNER).is_null() {
                return None;
            }
            GetWindowTextW(janela, letras.as_mut_ptr(), letras.len() as i32);
            GetWindowThreadProcessId(janela, &raw mut processo);
        }
        Some(Janela {
            id: janela as isize,
            exe: processos.get(&processo)?.clone(),
            titulo: texto(&letras),
        })
    };
    todas.into_iter().filter_map(ver).collect()
}

pub fn apps_do_steam() -> Vec<AppDoSteam> {
    let Ok(chave) = CURRENT_USER.open(format!(r"{DO_STEAM}\Apps")) else {
        return Vec::new();
    };
    let Ok(ids) = chave.keys() else {
        return Vec::new();
    };
    let app = |id: String| {
        let este = chave.open(&id).ok()?;
        Some(AppDoSteam {
            id: id.parse().ok()?,
            nome: este.get_string("Name").ok().filter(|n| !n.is_empty()),
            rodando: este.get_u32("Running").is_ok_and(|r| r == 1),
        })
    };
    ids.filter_map(app).collect()
}

pub fn pasta_do_steam() -> Option<PathBuf> {
    let chave = CURRENT_USER.open(DO_STEAM).ok()?;
    chave.get_string("SteamPath").ok().map(PathBuf::from)
}

/// Há quanto tempo ninguém mexe no teclado nem no mouse.
pub fn parado_ha() -> Option<Duration> {
    let mut ultima = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: o tamanho dito é o da ficha, que vive até o fim da chamada.
    let (deu, agora) = unsafe { (GetLastInputInfo(&raw mut ultima), GetTickCount()) };
    // O relógio dá a volta a cada 49 dias, e a conta dá junto.
    let passou = agora.wrapping_sub(ultima.dwTime);
    (deu != 0).then(|| Duration::from_millis(passou.into()))
}

/// O ícone que a janela do programa mostra.
pub fn icone(exe: &str) -> Option<image::RgbaImage> {
    let janelas = janelas();
    let mut dele = janelas.iter().filter(|j| j.exe == exe);
    dele.find_map(|j| icone_da_janela(j.id))
}

pub fn icone_da_janela(janela: isize) -> Option<image::RgbaImage> {
    let janela = janela as HWND;
    let mut achado = 0;
    // SAFETY: perguntar o ícone a uma janela que fechou, ou travada, só não responde, e o tempo de
    // espera é curto. O ícone continua sendo dela.
    unsafe {
        SendMessageTimeoutW(
            janela,
            WM_GETICON,
            ICON_BIG as usize,
            0,
            SMTO_ABORTIFHUNG,
            PARA_O_ICONE,
            &raw mut achado,
        );
        if achado == 0 {
            achado = GetClassLongPtrW(janela, GCLP_HICON);
        }
        desenho(achado as HICON)
    }
}

/// SAFETY: `icone` é um ícone, ou nulo.
unsafe fn desenho(icone: HICON) -> Option<image::RgbaImage> {
    // SAFETY: as fichas são do tamanho que o Windows espera; as duas imagens que o `GetIconInfo`
    // cria são apagadas aqui, uma vez cada.
    unsafe {
        let mut ficha: ICONINFO = std::mem::zeroed();
        if icone.is_null() || GetIconInfo(icone, &raw mut ficha) == 0 {
            return None;
        }
        let pontos = pontos(ficha.hbmColor);
        for imagem in [ficha.hbmColor, ficha.hbmMask] {
            if !imagem.is_null() {
                DeleteObject(imagem);
            }
        }
        pontos
    }
}

/// SAFETY: `imagem` é uma imagem do GDI, ou nula.
unsafe fn pontos(imagem: HBITMAP) -> Option<image::RgbaImage> {
    // SAFETY: o `GetObjectW` escreve só a ficha do tamanho dito; o `GetDIBits`, as linhas pedidas
    // de 4 bytes por ponto, que é o que `bytes` tem.
    unsafe {
        let mut medida: BITMAP = std::mem::zeroed();
        let onde = (&raw mut medida).cast::<c_void>();
        if imagem.is_null() || GetObjectW(imagem, size_of::<BITMAP>() as i32, onde) == 0 {
            return None;
        }
        let (largura, altura) = (
            medida.bmWidth.unsigned_abs(),
            medida.bmHeight.unsigned_abs(),
        );
        if !(1..=512).contains(&largura) || !(1..=512).contains(&altura) {
            return None;
        }
        let mut formato: BITMAPINFO = std::mem::zeroed();
        formato.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: largura as i32,
            // Negativa: de cima para baixo.
            biHeight: -(altura as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..std::mem::zeroed()
        };
        let mut bytes = vec![0u8; (largura * altura * 4) as usize];
        let tela = GetDC(null_mut());
        let linhas = GetDIBits(
            tela,
            imagem,
            0,
            altura,
            bytes.as_mut_ptr().cast(),
            &raw mut formato,
            DIB_RGB_COLORS,
        );
        ReleaseDC(null_mut(), tela);
        if linhas as u32 != altura {
            return None;
        }
        // Um ícone antigo não tem transparência nos pontos: sem isto, sairia invisível.
        let opaco = bytes.as_chunks::<4>().0.iter().all(|p| p[3] == 0);
        for p in bytes.as_chunks_mut::<4>().0 {
            p.swap(0, 2);
            if opaco {
                p[3] = 255;
            }
        }
        image::RgbaImage::from_raw(largura, altura, bytes)
    }
}

/// O HTML do que se copiou, que uma página manda junto do texto puro.
pub fn html_copiado() -> Option<String> {
    // SAFETY: a área de transferência é fechada aqui, uma vez, e só se abriu; o bloco é dela, e só é
    // lido, dentro do tamanho que o Windows diz, enquanto está preso.
    unsafe {
        let formato = RegisterClipboardFormatW(w!("HTML Format"));
        if formato == 0 || OpenClipboard(null_mut()) == 0 {
            return None;
        }
        let bloco = GetClipboardData(formato);
        let onde = if bloco.is_null() {
            null_mut()
        } else {
            GlobalLock(bloco)
        };
        let bytes = (!onde.is_null()).then(|| {
            let bytes = std::slice::from_raw_parts(onde.cast::<u8>(), GlobalSize(bloco));
            let bytes = bytes.to_vec();
            GlobalUnlock(bloco);
            bytes
        });
        CloseClipboard();
        fragmento(&bytes?)
    }
}

/// O envelope do Windows diz em que byte começa e acaba o que se copiou.
fn fragmento(bytes: &[u8]) -> Option<String> {
    let texto = String::from_utf8_lossy(bytes);
    let onde = |nome: &str| {
        let (_, depois) = texto.split_once(nome)?;
        depois.lines().next()?.trim().parse::<usize>().ok()
    };
    let pedaco = bytes.get(onde("StartFragment:")?..onde("EndFragment:")?)?;
    Some(String::from_utf8_lossy(pedaco).into_owned())
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_html_copiado_sai_do_envelope() {
        let dentro = "<ul><li>pão</li></ul>";
        let envelope = |de: usize, ate: usize| {
            format!(
                "Version:0.9\r\nStartHTML:0000000105\r\nEndHTML:0000000200\r\n\
                 StartFragment:{de:010}\r\nEndFragment:{ate:010}\r\n<html><body>\
                 <!--StartFragment-->{dentro}<!--EndFragment--></body></html>"
            )
        };
        let de = envelope(0, 0).find(dentro).unwrap();
        let inteiro = envelope(de, de + dentro.len());
        assert_eq!(fragmento(inteiro.as_bytes()).as_deref(), Some(dentro));
        assert_eq!(fragmento(envelope(50, 9999).as_bytes()), None);
        assert_eq!(fragmento(b"lixo"), None);
    }

    use windows_sys::Win32::UI::WindowsAndMessaging::{IDI_APPLICATION, LoadIconW};

    #[test]
    fn o_icone_do_windows_vira_imagem() {
        // SAFETY: é um ícone do próprio sistema, que não se apaga.
        let imagem = unsafe { desenho(LoadIconW(null_mut(), IDI_APPLICATION)) }.unwrap();
        assert_eq!(imagem.width(), imagem.height());
        assert!(imagem.width() >= 16);
        assert!(imagem.pixels().any(|p| p[3] == 255));
        // SAFETY: nulo é o caso de quem não tem ícone.
        assert!(unsafe { desenho(null_mut()) }.is_none());
    }
}
