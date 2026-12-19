// Sem isto, o .exe de quem instala abre uma janela preta de console atrás do app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ajustes;
mod amigos;
mod atividade;
mod camadas;
mod campo;
mod casa;
mod chamada;
mod chat;
mod comum;
mod config;
mod dados;
mod dialogos;
mod entrar;
mod escolha;
mod gifs;
mod icones;
mod imagens;
mod inicio;
mod janela;
mod lateral;
mod membros;
mod menu;
mod menus;
mod palco;
mod pecas;
mod perfil;
mod regua;
mod trilha;
mod voz;

use gpui::{
    App, Bounds, KeyBinding, Pixels, Size, TitlebarOptions, WindowBounds, WindowOptions,
    prelude::*, px, size,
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
        cx.bind_keys([KeyBinding::new("escape", camadas::Fechar, Some("Caixa"))]);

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

/// Uma live de mentira (1080p, ou outra `--largura`), para medir quanto custa desenhar cada quadro e conferir que a
/// memória não cresce. Com `--tela live`.
#[cfg(feature = "foto")]
async fn passar_quadros(
    janela: gpui::WindowHandle<Janela>,
    n: u32,
    cx: &mut gpui::AsyncApp,
) -> gpui::Result<()> {
    // `--parado` desenha sempre o mesmo quadro: o que sobrar é custo da medição, e não da live.
    let parado = std::env::args().any(|a| a == "--parado");
    let largura = argumento("--largura")
        .and_then(|n| n.to_str()?.parse().ok())
        .unwrap_or(1920);
    let mut gasto = std::time::Duration::ZERO;
    for i in 0..n {
        let comeco = std::time::Instant::now();
        if !parado {
            janela.update(cx, |janela, window, cx| {
                janela.trocar_quadro(i, largura, window, cx)
            })?;
        }
        gpui::AnyWindowHandle::from(janela)
            .update(cx, |_, window, cx| window.draw(cx).clear(cx))?;
        gasto += comeco.elapsed();
        // Entrega o quadro à placa, como a janela à mostra faz. Sem isto o Direct3D não destrói
        // nenhuma das texturas largadas, e a medição gasta gigabytes que o app não gastaria.
        gpui::AnyWindowHandle::from(janela)
            .update(cx, |_, window, _| window.render_to_image().map(drop))??;
        cx.background_executor()
            .timer(std::time::Duration::from_millis(5))
            .await;
    }
    println!(
        "{n} quadros de {largura} de largura, {:.2} ms cada",
        gasto.as_secs_f64() * 1000. / f64::from(n)
    );
    Ok(())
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

    if let Some(n) = argumento("--quadros").and_then(|n| n.to_str()?.parse().ok()) {
        passar_quadros(janela, n, cx).await?;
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
