// Sem isto, o .exe de quem instala abre uma janela preta de console atrás do app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod campo;
mod casa;
mod entrar;
mod escolha;
mod icones;
mod janela;
mod palco;
mod pecas;

use gpui::{
    App, Bounds, Pixels, Size, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size,
};
use std::borrow::Cow;

use janela::Janela;

const FONTES: [&[u8]; 4] = [
    include_bytes!("../recursos/fontes/Figtree-Regular.ttf"),
    include_bytes!("../recursos/fontes/Figtree-SemiBold.ttf"),
    include_bytes!("../recursos/fontes/Figtree-Bold.ttf"),
    include_bytes!("../recursos/fontes/Figtree-ExtraBold.ttf"),
];

const TAMANHO: Size<Pixels> = size(px(1080.), px(700.));

fn main() {
    #[cfg(feature = "foto")]
    let foto = argumento("--foto").map(std::path::PathBuf::from);
    #[cfg(not(feature = "foto"))]
    let foto: Option<std::path::PathBuf> = None;
    let visivel = foto.is_none();

    let app = gpui_platform::application().with_assets(icones::Icones);
    app.run(move |cx: &mut App| {
        cx.text_system()
            .add_fonts(FONTES.map(Cow::Borrowed).to_vec())
            .expect("as fontes vêm dentro do programa");
        cx.bind_keys(campo::teclas());
        cx.bind_keys(janela::teclas());

        let limites = Bounds::centered(None, TAMANHO, cx);
        let abrindo = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(limites)),
                window_min_size: Some(size(px(720.), px(480.))),
                titlebar: Some(TitlebarOptions {
                    title: Some("SAGA FORCE".into()),
                    // No Windows a faixa do alto é nossa; no Mac e no Linux, a do sistema.
                    appears_transparent: cfg!(windows),
                    ..Default::default()
                }),
                show: visivel,
                focus: visivel,
                ..Default::default()
            },
            |window, cx| {
                #[cfg(feature = "foto")]
                if let Some(qual) = argumento("--tela") {
                    return cx.new(|cx| Janela::de_mentira(&qual.to_string_lossy(), window, cx));
                }
                cx.new(|cx| Janela::nova(window, cx))
            },
        );

        cx.spawn(async move |cx| {
            let janela = match abrindo.await {
                Ok(janela) => janela,
                Err(erro) => {
                    eprintln!("a janela não abriu: {erro:#}");
                    std::process::exit(1);
                }
            };
            #[cfg(feature = "foto")]
            if let Some(caminho) = foto {
                match fotografar(janela, &caminho, cx).await {
                    Ok(()) => std::process::exit(0),
                    Err(erro) => {
                        eprintln!("a foto não saiu: {erro:#}");
                        std::process::exit(1);
                    }
                }
            }
            let _ = (janela, cx);
        })
        .detach();

        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        if visivel {
            cx.activate(true);
        }
    });
}

#[cfg(feature = "foto")]
fn argumento(nome: &str) -> Option<std::ffi::OsString> {
    let mut args = std::env::args_os().skip_while(|a| a != nome);
    args.next()?;
    args.next()
}

/// Escondida, a janela nasce do tamanho que o Windows quiser, e a logo só fica pronta depois do
/// primeiro desenho. A foto espera as duas coisas.
#[cfg(feature = "foto")]
async fn fotografar(
    janela: gpui::WindowHandle<Janela>,
    caminho: &std::path::Path,
    cx: &mut gpui::AsyncApp,
) -> gpui::Result<()> {
    use std::time::{Duration, Instant};

    janela.update(cx, |_, window, _| window.resize(TAMANHO))?;
    let limite = Instant::now() + Duration::from_secs(10);
    while !janela.update(cx, |janela, window, cx| {
        window.viewport_size() == TAMANHO && janela.pronta(window, cx)
    })? {
        if Instant::now() > limite {
            return Err(std::io::Error::other("a logo ou o tamanho não ficaram prontos").into());
        }
        cx.background_executor()
            .timer(Duration::from_millis(20))
            .await;
    }

    // Pelo AnyWindowHandle: o `update` da própria janela segura a Janela, e desenhar precisa
    // dela livre ("already being updated").
    let imagem = gpui::AnyWindowHandle::from(janela).update(cx, |_, window, cx| {
        window.draw(cx).clear(cx);
        window.render_to_image()
    })??;
    if let Some(pasta) = caminho.parent() {
        std::fs::create_dir_all(pasta)?;
    }
    imagem.save(caminho)?;
    println!(
        "{}x{} em {}",
        imagem.width(),
        imagem.height(),
        caminho.display()
    );
    Ok(())
}
