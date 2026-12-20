// Sem isto, o .exe de quem instala abre uma janela preta de console atrás do app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ajustes;
mod amigos;
mod atividade;
mod atualiza;
mod bandeja;
mod barras;
mod camadas;
mod campo;
mod casa;
mod chama;
mod chamada;
mod chat;
mod computador;
mod comum;
mod conexao;
mod config;
mod dados;
mod dialogos;
mod entrar;
mod escolha;
mod estreia;
mod falta_email;
mod filmes;
mod fogo;
mod gifs;
mod heranca;
mod icones;
mod imagem;
mod imagens;
mod inicio;
mod introducao;
mod janela;
mod jogando;
mod lateral;
mod membros;
mod menu;
mod menus;
mod microfone;
mod musica;
mod palco;
mod pecas;
mod perfil;
mod pix;
mod registro;
mod regua;
mod relatos;
#[cfg(feature = "foto")]
mod roteiro;
mod saga;
mod sistema;
mod sobreposta;
mod sons;
mod soundboard;
mod trilha;
mod uma_so;
mod viva;
mod voz;

use futures::StreamExt;
use gpui::{
    App, Bounds, KeyBinding, Pixels, Size, TitlebarOptions, WindowBounds, WindowOptions, point,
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

const VERSAO: &str = env!("CARGO_PKG_VERSION");

const TAMANHO: Size<Pixels> = size(px(1080.), px(700.));

fn main() {
    #[cfg(feature = "foto")]
    let foto = argumento("--foto").map(std::path::PathBuf::from);
    #[cfg(not(feature = "foto"))]
    let foto: Option<std::path::PathBuf> = None;
    #[cfg(feature = "foto")]
    let roteiro = argumento("--roteiro").map(std::path::PathBuf::from);
    #[cfg(not(feature = "foto"))]
    let roteiro: Option<std::path::PathBuf> = None;
    let visivel = foto.is_none() && roteiro.is_none();
    // No Linux quem fotografa é o ImageMagick, e para isso a janela tem de aparecer, num monitor de mentira.
    let aparece = visivel || cfg!(target_os = "linux");
    let mut encolhido = false;
    let mut unico = None;
    // Uma foto não escreve no registro de quem usa o app, nem disputa o lugar com ele.
    if visivel {
        let mut sair_do_computador = false;
        for arg in std::env::args().skip(1) {
            match arg.as_str() {
                instalador::ENCOLHIDO => encolhido = true,
                instalador::DESINSTALAR => sair_do_computador = true,
                // Num programa de teste, um argumento que não se conhece não pode acabar numa janela à mostra.
                _ if cfg!(feature = "foto") => panic!("não sei o que fazer com {arg:?}"),
                _ => {}
            }
        }
        unico = match uma_so::pegar(&nome_do_unico()) {
            Some(unico) => Some(unico),
            // O aberto já veio para a frente, e é ele que a pessoa tem de fechar.
            None if sair_do_computador => return sistema::pedir_para_fechar(),
            None => return,
        };
        if sair_do_computador {
            return sistema::desinstalar();
        }
        registro::ligar();
    }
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
                    // No Windows e no Mac a faixa do alto é nossa; no Linux, a do sistema.
                    appears_transparent: !cfg!(target_os = "linux"),
                    // Os três botões do Mac, no meio da altura da faixa.
                    traffic_light_position: Some(point(px(12.), px(10.))),
                }),
                // Sem isto o Mac atrasa o clique no Relatar, à espera de um arrasto.
                app_owns_titlebar_drag: true,
                show: aparece && !encolhido,
                focus: aparece && !encolhido,
                ..Default::default()
            },
            |window, cx| {
                #[cfg(feature = "foto")]
                if let Some(qual) = argumento("--tela") {
                    return cx.new(|cx| Janela::de_mentira(&qual.to_string_lossy(), window, cx));
                }
                #[cfg(feature = "foto")]
                if argumento("--roteiro").is_some() {
                    let texto = |nome| argumento(nome).and_then(|a| a.into_string().ok());
                    let pasta = argumento("--pasta").map(std::path::PathBuf::from);
                    return cx.new(|cx| Janela::da_bancada(texto("--sessao"), pasta, window, cx));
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
            if foto.is_some() || roteiro.is_some() {
                let deu = match (&foto, &roteiro) {
                    (Some(caminho), _) => fotografar(janela, caminho, cx).await,
                    (_, Some(roteiro)) => ensaiar(janela, roteiro, cx).await,
                    _ => Ok(()),
                };
                match deu {
                    Ok(()) => std::process::exit(0),
                    Err(erro) => {
                        eprintln!("a foto não saiu: {erro:#}");
                        std::process::exit(1);
                    }
                }
            }
            let _ = roteiro;
            if encolhido {
                let _ = janela.update(cx, |_, window, _| sistema::encolher(window, limites));
            }
            // Clicaram no ícone com o app já aberto: ele vem para a frente.
            while let Some(unico) = &mut unico
                && unico.chamaram.next().await.is_some()
            {
                let _ = janela.update(cx, |_, window, _| sistema::trazer(window));
            }
        })
        .detach();

        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        if visivel && !encolhido {
            cx.activate(true);
        }
    });
}

/// Um ensaio tem o seu, para não chamar o app de verdade para a frente.
fn nome_do_unico() -> String {
    match sistema::ensaio() {
        Some(pasta) => format!("{} {}", instalador::NOME, pasta.display()).replace('\\', "/"),
        None => instalador::NOME.into(),
    }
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

#[cfg(feature = "foto")]
async fn fotografar(
    janela: gpui::WindowHandle<Janela>,
    caminho: &std::path::Path,
    cx: &mut gpui::AsyncApp,
) -> gpui::Result<()> {
    esperar_a_janela(janela, cx).await?;
    if let Some(n) = argumento("--quadros").and_then(|n| n.to_str()?.parse().ok()) {
        passar_quadros(janela, n, cx).await?;
    }
    if let Some(qual) =
        argumento("--tela").filter(|t| t.to_string_lossy().starts_with("sobreposta"))
    {
        let solta = qual == "sobreposta-solta";
        loop {
            if let Some(outra) = janela.update(cx, |j, _, cx| j.sobreposta(solta, cx))? {
                return guardar_foto(outra, caminho, cx).await;
            }
            cx.background_executor()
                .timer(std::time::Duration::from_millis(10))
                .await;
        }
    }
    guardar_foto(janela.into(), caminho, cx).await
}

#[cfg(feature = "foto")]
async fn ensaiar(
    janela: gpui::WindowHandle<Janela>,
    roteiro: &std::path::Path,
    cx: &mut gpui::AsyncApp,
) -> gpui::Result<()> {
    esperar_a_janela(janela, cx).await?;
    roteiro::seguir(janela, roteiro, cx).await
}

/// Escondida, a janela nasce do tamanho que o Windows quiser, e a logo só fica pronta depois do
/// primeiro desenho. A foto espera as duas coisas.
#[cfg(feature = "foto")]
async fn esperar_a_janela(
    janela: gpui::WindowHandle<Janela>,
    cx: &mut gpui::AsyncApp,
) -> gpui::Result<()> {
    use std::time::{Duration, Instant};

    janela.update(cx, |_, window, _| window.resize(TAMANHO))?;
    let limite = Instant::now() + Duration::from_secs(10);
    while !janela.update(cx, |janela, window, cx| {
        window.viewport_size() == TAMANHO && janela.pronta(cx)
    })? {
        if Instant::now() > limite {
            return Err(std::io::Error::other("a logo ou o tamanho não ficaram prontos").into());
        }
        cx.background_executor()
            .timer(Duration::from_millis(20))
            .await;
    }

    Ok(())
}

/// Pelo `AnyWindowHandle`: o `update` da própria janela segura a Janela, e desenhar precisa dela
/// livre ("already being updated").
#[cfg(all(feature = "foto", target_os = "linux"))]
async fn guardar_foto(
    janela: gpui::AnyWindowHandle,
    caminho: &std::path::Path,
    cx: &mut gpui::AsyncApp,
) -> gpui::Result<()> {
    janela.update(cx, |_, window, _| window.refresh())?;
    // O bastante para o quadro chegar ao monitor.
    let espera = std::time::Duration::from_secs(2);
    cx.background_executor().timer(espera).await;
    let mut import = std::process::Command::new("import");
    let deu = import.args(["-window", "root"]).arg(caminho).status()?;
    if !deu.success() {
        return Err(std::io::Error::other(format!("o ImageMagick saiu com {deu}")).into());
    }
    Ok(())
}

#[cfg(all(feature = "foto", not(target_os = "linux")))]
async fn guardar_foto(
    janela: gpui::AnyWindowHandle,
    caminho: &std::path::Path,
    cx: &mut gpui::AsyncApp,
) -> gpui::Result<()> {
    let imagem = janela.update(cx, |_, window, cx| {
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
