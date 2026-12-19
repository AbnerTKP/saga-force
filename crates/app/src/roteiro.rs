//! A bancada: o app de verdade, com a janela escondida, seguindo um roteiro de cliques e teclas
//! contra um servidor de teste. Cada linha do arquivo é um passo.
//!
//! ```text
//! clica 100 200      direito 100 200    duplo 100 200
//! passa 100 200      aperta 100 200     solta 100 200
//! rola 100 200 -300  digita oi, gente   tecla ctrl-a
//! espera 500         janela 1280 800    foto fotos/casa.png
//! marca parado
//! ```

use crate::janela::Janela;
use gpui::{
    AnyWindowHandle, AsyncApp, Keystroke, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, PlatformInput, Point, ScrollDelta, ScrollEvent, WindowHandle, point, px,
    size,
};
use std::{
    path::Path,
    time::{Duration, Instant},
};

pub async fn seguir(
    janela: WindowHandle<Janela>,
    roteiro: &Path,
    cx: &mut AsyncApp,
) -> gpui::Result<()> {
    let janela = AnyWindowHandle::from(janela);
    let mut apertado = None;
    let roteiro = std::fs::read_to_string(roteiro)?;
    for (i, linha) in roteiro.lines().enumerate() {
        let linha = linha.trim();
        let (passo, resto) = linha.split_once(' ').unwrap_or((linha, ""));
        let numeros: Vec<f32> = resto.split(' ').filter_map(|n| n.parse().ok()).collect();
        let onde = match numeros[..] {
            [x, y, ..] => point(px(x), px(y)),
            _ => Point::default(),
        };
        match passo {
            "" | "#" => continue,
            "espera" => {
                let ate = Instant::now() + Duration::from_millis(numeros[0] as u64);
                while Instant::now() < ate {
                    desenhar(janela, cx)?;
                    cx.background_executor()
                        .timer(Duration::from_millis(30))
                        .await;
                }
            }
            // Para quem mede de fora saber em que passo está.
            "marca" => println!("marca: {resto}"),
            "foto" => {
                desenhar(janela, cx)?;
                crate::guardar_foto(janela, Path::new(resto), cx).await?;
            }
            "janela" => {
                let tamanho = size(onde.x, onde.y);
                janela.update(cx, |_, window, _| window.resize(tamanho))?;
            }
            "digita" => {
                for letra in resto.chars() {
                    let tecla = Keystroke {
                        modifiers: Modifiers::default(),
                        key: letra.to_lowercase().to_string(),
                        key_char: Some(letra.to_string()),
                    };
                    janela.update(cx, |_, window, cx| window.dispatch_keystroke(tecla, cx))?;
                    desenhar(janela, cx)?;
                }
            }
            "tecla" => {
                janela.update(cx, |_, window, cx| -> gpui::Result<()> {
                    let sistema = cx.platform_info().os;
                    let Ok(tecla) = Keystroke::parse_with_os(resto, sistema) else {
                        return Err(std::io::Error::other(format!("tecla {resto}?")).into());
                    };
                    window.dispatch_keystroke(tecla, cx);
                    Ok(())
                })??;
            }
            "rola" => {
                let delta = ScrollDelta::Pixels(point(px(0.), px(numeros[2])));
                manda(janela, cx, {
                    PlatformInput::Scroll(ScrollEvent {
                        position: onde,
                        delta,
                        ..Default::default()
                    })
                })?;
            }
            "passa" => mexer(janela, onde, apertado, cx)?,
            "aperta" => {
                mexer(janela, onde, None, cx)?;
                apertar(janela, onde, MouseButton::Left, 1, cx)?;
                apertado = Some(MouseButton::Left);
            }
            "solta" => {
                mexer(janela, onde, apertado, cx)?;
                soltar(janela, onde, MouseButton::Left, 1, cx)?;
                apertado = None;
            }
            "clica" | "duplo" | "direito" => {
                let botao = if passo == "direito" {
                    MouseButton::Right
                } else {
                    MouseButton::Left
                };
                mexer(janela, onde, None, cx)?;
                for vez in 1..=if passo == "duplo" { 2 } else { 1 } {
                    apertar(janela, onde, botao, vez, cx)?;
                    soltar(janela, onde, botao, vez, cx)?;
                }
            }
            outro => {
                return Err(
                    std::io::Error::other(format!("linha {}: não sei {outro}", i + 1)).into(),
                );
            }
        }
        desenhar(janela, cx)?;
    }
    Ok(())
}

/// Escondida, a janela não recebe do Windows o pedido de se desenhar.
fn desenhar(janela: AnyWindowHandle, cx: &mut AsyncApp) -> gpui::Result<()> {
    janela.update(cx, |_, window, cx| window.draw(cx).clear(cx))
}

fn manda(janela: AnyWindowHandle, cx: &mut AsyncApp, evento: PlatformInput) -> gpui::Result<()> {
    janela.update(cx, |_, window, cx| {
        window.dispatch_event(evento, cx);
    })?;
    desenhar(janela, cx)
}

fn mexer(
    janela: AnyWindowHandle,
    position: Point<Pixels>,
    pressed_button: Option<MouseButton>,
    cx: &mut AsyncApp,
) -> gpui::Result<()> {
    manda(janela, cx, {
        PlatformInput::MouseMove(MouseMoveEvent {
            position,
            pressed_button,
            modifiers: Modifiers::default(),
        })
    })
}

fn apertar(
    janela: AnyWindowHandle,
    position: Point<Pixels>,
    button: MouseButton,
    click_count: usize,
    cx: &mut AsyncApp,
) -> gpui::Result<()> {
    manda(janela, cx, {
        PlatformInput::MouseDown(MouseDownEvent {
            button,
            position,
            modifiers: Modifiers::default(),
            click_count,
            first_mouse: false,
        })
    })
}

fn soltar(
    janela: AnyWindowHandle,
    position: Point<Pixels>,
    button: MouseButton,
    click_count: usize,
    cx: &mut AsyncApp,
) -> gpui::Result<()> {
    manda(janela, cx, {
        PlatformInput::MouseUp(MouseUpEvent {
            button,
            position,
            modifiers: Modifiers::default(),
            click_count,
        })
    })
}
