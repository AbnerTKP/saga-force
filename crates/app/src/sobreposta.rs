//! A live por cima do jogo: uma janela sem moldura, sempre na frente. Travada, o clique passa por ela
//! e vai para o jogo; o atalho do sistema inteiro a destrava, para arrastar, esticar e mexer no som.

#[cfg(windows)]
#[path = "sobreposta/windows.rs"]
mod nativa;
#[cfg(not(windows))]
#[path = "sobreposta/outro.rs"]
mod nativa;

use crate::{
    comum::Comum,
    dados::Tipo,
    icones::{self, icone},
    palco::Palco,
    pecas::{FORTE, NEGRITO, dica},
};
use call::{Onde, Vitrine};
use futures::StreamExt;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState, hotkey::HotKey};
use gpui::{
    AnyElement, App, Bounds, Context, CursorStyle, Entity, MouseButton, MouseMoveEvent, ObjectFit,
    Pixels, Stateful, Subscription, Task, Window, WindowBackgroundAppearance, WindowBounds,
    WindowControlArea, WindowHandle, WindowKind, WindowOptions, div, img, point, prelude::*, px,
    rgb, rgba, size,
};
use nucleo::{
    sobreposta::{Lugar, Quina, como_se_le, encaixar, esticar},
    tema,
};
use std::{error::Error, sync::Arc, time::Duration};

/// Quanto o ponteiro precisa parar quieto para os controles sumirem.
const A_VISTA: Duration = Duration::from_millis(2500);
const QUINA: f32 = 18.;

/// Se este sistema sabe pôr uma janela por cima do jogo e deixar o clique passar por ela.
pub const DA: bool = nativa::DA;

pub struct Sobreposta {
    janela: Option<WindowHandle<Quadro>>,
    abrindo: Option<Task<()>>,
    travada: bool,
    atalhos: Option<Atalhos>,
    /// Uma foto ou um ensaio não mostra a janela nem toma o atalho de ninguém.
    #[cfg(feature = "foto")]
    escondida: bool,
}

/// Quem pede ao sistema as teclas, e a que está valendo.
struct Atalhos {
    gerente: GlobalHotKeyManager,
    vale: Option<HotKey>,
    _ouve: Task<()>,
}

impl Sobreposta {
    pub fn nova() -> Self {
        Self {
            janela: None,
            abrindo: None,
            travada: true,
            atalhos: None,
            #[cfg(feature = "foto")]
            escondida: std::env::args().any(|a| a == "--foto" || a == "--roteiro"),
        }
    }

    pub fn aberta(&self) -> bool {
        self.janela.is_some() || self.abrindo.is_some()
    }

    fn a_vista(&self) -> bool {
        #[cfg(feature = "foto")]
        return !self.escondida;
        #[cfg(not(feature = "foto"))]
        true
    }

    pub fn abrir(&mut self, comum: &Comum, cx: &mut Context<Self>) {
        if self.aberta() {
            return;
        }
        self.travada = true;
        let comum = comum.clone();
        let guardado = comum.dados.read(cx).ajustes().lugar_da_live;
        let telas: Vec<_> = cx.displays().iter().map(|t| de_area(t.bounds())).collect();
        let principal = cx.primary_display().map(|t| de_area(t.visible_bounds()));
        let Some(principal) = principal.or_else(|| telas.first().copied()) else {
            return;
        };
        let lugar = encaixar(guardado, &telas, principal);
        let opcoes = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(para_area(lugar))),
            titlebar: None,
            focus: false,
            show: self.a_vista(),
            kind: WindowKind::PopUp,
            is_movable: true,
            is_resizable: false,
            is_minimizable: false,
            // Ela nunca está ativa, e é um vídeo.
            inactive_frame_interval: None,
            window_background: WindowBackgroundAppearance::Opaque,
            ..Default::default()
        };
        let do_quadro = comum.clone();
        let abre = cx.open_window(opcoes, |window, cx| {
            cx.new(|cx| Quadro::novo(do_quadro, window, cx))
        });
        self.abrindo = Some(cx.spawn(async move |this, cx| {
            let aberta = abre.await;
            let _ = this.update(cx, |this, cx| {
                this.abrindo = None;
                match aberta {
                    Ok(janela) => {
                        this.janela = Some(janela);
                        this.travar(true, cx);
                        this.tomar_o_atalho(&comum, cx);
                    }
                    Err(erro) => {
                        crate::registro::anotar("live por cima", &format!("não abriu: {erro:#}"));
                        let diz = "Não consegui pôr a live por cima do jogo.";
                        comum.recado(Tipo::Erro, diz, cx);
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub fn fechar(&mut self, cx: &mut Context<Self>) {
        self.abrindo = None;
        if let Some(janela) = self.janela.take() {
            // De dentro da própria janela, ela só pode fechar depois deste clique acabar.
            cx.defer(move |cx| {
                let _ = janela.update(cx, |_, window, _| window.remove_window());
            });
        }
        // Fora dela, o atalho volta a ser de quem quiser.
        self.atalhos = None;
        cx.notify();
    }

    fn travar(&mut self, travada: bool, cx: &mut Context<Self>) {
        self.travada = travada;
        if let Some(janela) = self.janela {
            let _ = janela.update(cx, |quadro, window, cx| {
                quadro.travada = travada;
                quadro.controles = None;
                quadro.esticando = None;
                cx.notify();
                if let Some(nativa) = nativa::Nativa::de(window) {
                    // Fora daqui: o Windows avisa a janela da mudança, e ela está ocupada com isto.
                    cx.spawn(async move |_, _| nativa.travar(travada)).detach();
                }
            });
        }
        cx.notify();
    }

    /// A janela pronta para a foto, travada ou solta, com os controles à mostra.
    #[cfg(feature = "foto")]
    pub fn de_mentira(
        &mut self,
        solta: bool,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyWindowHandle> {
        let janela = self.janela?;
        // Escondida, ela nasce do tamanho que o Windows quiser.
        let tamanho = size(px(384.), px(216.));
        let pronta = janela.update(cx, |_, window, _| {
            let pronta = window.viewport_size() == tamanho;
            if !pronta {
                window.resize(tamanho);
            }
            pronta
        });
        if !pronta.unwrap_or(false) {
            return None;
        }
        self.travar(!solta, cx);
        let _ = janela.update(cx, |q, _, cx| q.controles = Some(cx.spawn(async |_, _| ())));
        Some(janela.into())
    }

    /// O atalho só é pedido ao sistema enquanto a janela existe.
    fn tomar_o_atalho(&mut self, comum: &Comum, cx: &mut Context<Self>) {
        if !self.a_vista() {
            return;
        }
        let atalho = comum.dados.read(cx).ajustes().atalho_da_live.clone();
        if let Err(erro) = self.pedir_atalho(&atalho, cx) {
            crate::registro::anotar("atalho", &format!("{atalho} não valeu: {erro}"));
            comum.recado(
                Tipo::Aviso,
                format!(
                    "{} já é de outro programa. Escolha outro em Configurações › Atalhos para \
                     poder mexer na live por cima do jogo.",
                    como_se_le(&atalho)
                ),
                cx,
            );
        }
    }

    fn pedir_atalho(&mut self, atalho: &str, cx: &mut Context<Self>) -> Result<(), Box<dyn Error>> {
        let novo: HotKey = atalho.parse()?;
        let atalhos = match &mut self.atalhos {
            Some(atalhos) => atalhos,
            vazio => vazio.insert(Atalhos::novos(cx)?),
        };
        if atalhos.vale == Some(novo) {
            return Ok(());
        }
        atalhos.gerente.register(novo)?;
        if let Some(velho) = atalhos.vale.replace(novo) {
            atalhos.gerente.unregister(velho)?;
        }
        Ok(())
    }

    /// Troca o atalho, e diz se o sistema o aceitou. Recusado, continua valendo o de antes.
    pub fn trocar_atalho(&mut self, comum: &Comum, novo: &str, cx: &mut Context<Self>) -> bool {
        let deu = self.pedir_atalho(novo, cx);
        if !self.aberta() {
            self.atalhos = None;
        }
        if deu.is_ok() {
            comum.dados.update(cx, |d, cx| {
                d.ajustar(cx).atalho_da_live = novo.into();
                cx.notify();
            });
        }
        deu.is_ok()
    }
}

impl Atalhos {
    fn novos(cx: &mut Context<Sobreposta>) -> Result<Self, global_hotkey::Error> {
        let (avisa, mut ouve) = futures::channel::mpsc::unbounded();
        GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
            if e.state == HotKeyState::Pressed {
                let _ = avisa.unbounded_send(());
            }
        }));
        Ok(Self {
            gerente: GlobalHotKeyManager::new()?,
            vale: None,
            _ouve: cx.spawn(async move |this, cx| {
                while ouve.next().await.is_some() {
                    let seguiu = this.update(cx, |this, cx| this.travar(!this.travada, cx));
                    if seguiu.is_err() {
                        break;
                    }
                }
            }),
        })
    }
}

impl Drop for Atalhos {
    fn drop(&mut self) {
        if let Some(vale) = self.vale {
            let _ = self.gerente.unregister(vale);
        }
    }
}

fn de_area(area: Bounds<Pixels>) -> Lugar {
    Lugar {
        x: area.origin.x.into(),
        y: area.origin.y.into(),
        largura: area.size.width.into(),
        altura: area.size.height.into(),
    }
}

fn para_area(l: Lugar) -> Bounds<Pixels> {
    Bounds::new(point(px(l.x), px(l.y)), size(px(l.largura), px(l.altura)))
}

// ---- o que se vê nela ----

pub struct Quadro {
    comum: Comum,
    palco: Entity<Palco>,
    vitrine: Arc<Vitrine>,
    /// O volume da live antes de tirar o som dela.
    volume: f32,
    travada: bool,
    /// Os controles à mostra, até o ponteiro sossegar.
    controles: Option<Task<()>>,
    /// A quina puxada, com o lugar e o ponteiro de quando se começou.
    esticando: Option<(Quina, Lugar, (f32, f32))>,
    _ouve: [Subscription; 4],
}

impl Quadro {
    fn novo(comum: Comum, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let palco = comum.chamada.read(cx).palco.clone();
        let ouve = [
            // O mesmo quadro da janela do app, desenhado também aqui: a live só se decodifica uma vez.
            cx.observe(&palco, |_, _, cx| cx.notify()),
            cx.observe(&comum.chamada, |_, _, cx| cx.notify()),
            cx.observe(&comum.dados, |_, _, cx| cx.notify()),
            cx.observe_window_bounds(window, |this, window, cx| {
                let lugar = de_area(window.bounds());
                this.comum.dados.update(cx, |d, cx| {
                    if d.ajustes().lugar_da_live != Some(lugar) {
                        d.ajustar(cx).lugar_da_live = Some(lugar);
                    }
                });
                cx.notify();
            }),
        ];
        Self {
            vitrine: comum.chamada.read(cx).call.vitrine(),
            comum,
            palco,
            volume: 1.,
            travada: true,
            controles: None,
            esticando: None,
            _ouve: ouve,
        }
    }

    /// De quem é a live que se assiste: a identidade e o nome. A minha própria não vem para cá.
    fn dono(&self, cx: &App) -> Option<(String, String)> {
        let chamada = self.comum.chamada.read(cx);
        let dono = chamada.pessoa(chamada.estado.assistindo.as_deref()?)?;
        (!dono.eu).then(|| (dono.identidade.clone(), dono.nome.clone()))
    }

    fn mexeu(&mut self, _: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((quina, inicio, (x, y))) = self.esticando {
            let escala = window.scale_factor();
            if let Some(nativa) = nativa::Nativa::de(window)
                && let Some((agora_x, agora_y)) = nativa::ponteiro()
            {
                let andou = ((agora_x - x) / escala, (agora_y - y) / escala);
                let lugar = esticar(inicio, quina, andou);
                cx.spawn(async move |_, _| nativa.ir_para(lugar, escala))
                    .detach();
            }
        }
        self.controles = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(A_VISTA).await;
            let _ = this.update(cx, |this, cx| {
                this.controles = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn quina(&self, quina: Quina, cx: &Context<Self>) -> AnyElement {
        let cursor = if quina.direita() == quina.embaixo() {
            CursorStyle::ResizeUpLeftDownRight
        } else {
            CursorStyle::ResizeUpRightDownLeft
        };
        div()
            .id(("quina", quina as u64))
            .absolute()
            .occlude()
            .size(px(QUINA))
            .map(|d| {
                if quina.direita() {
                    d.right_0()
                } else {
                    d.left_0()
                }
            })
            .map(|d| {
                if quina.embaixo() {
                    d.bottom_0()
                } else {
                    d.top_0()
                }
            })
            .cursor(cursor)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    let inicio = de_area(window.bounds());
                    this.esticando = nativa::ponteiro().map(|onde| (quina, inicio, onde));
                }),
            )
            .into_any_element()
    }

    fn botoes(&self, dono: Option<&str>, cx: &Context<Self>) -> impl IntoElement + use<> {
        let volumes = &self.comum.dados.read(cx).ajustes().volumes_da_live;
        let volume = dono.and_then(|d| volumes.get(d)).copied().unwrap_or(1.);
        let mudo = volume <= 0.;
        let quem = dono.map(str::to_owned);
        let (desenho, diz) = if mudo {
            (icones::ALTO_FALANTE_MUDO, "Ouvir de novo")
        } else {
            (icones::ALTO_FALANTE, "Tirar o som desta live")
        };
        div()
            .id("controles")
            .absolute()
            .occlude()
            .right(px(8.))
            .bottom(px(8.))
            .flex()
            .items_center()
            .gap(px(4.))
            .p(px(3.))
            .rounded(px(8.))
            .bg(rgba(0x0a0c10c7))
            .children(quem.map(|quem| {
                botao("som-da-live", desenho, diz, mudo).on_click(cx.listener(
                    move |this, _, _, cx| {
                        if mudo {
                            this.comum.mudar_volume_da_live(&quem, this.volume, cx);
                        } else {
                            this.volume = volume;
                            this.comum.mudar_volume_da_live(&quem, 0., cx);
                        }
                    },
                ))
            }))
            .child(
                botao(
                    "fechar-a-sobreposta",
                    icones::FECHAR,
                    "Fechar (a live continua na Saga)",
                    false,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    let sobreposta = this.comum.sobreposta.clone();
                    sobreposta.update(cx, |s, cx| s.fechar(cx));
                })),
            )
    }
}

impl Render for Quadro {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dono = self.dono(cx);
        let palco = self.palco.read(cx);
        let quadro = palco.quadro().filter(|_| dono.is_some());
        let pontos = |p: Pixels| (f32::from(p) * window.scale_factor()) as u32;
        let area = window.viewport_size();
        self.vitrine
            .cabe_em(Onde::PorCima, pontos(area.width), pontos(area.height));
        let atalho = como_se_le(&self.comum.dados.read(cx).ajustes().atalho_da_live);
        let solta = !self.travada;
        let a_mostra = solta && self.controles.is_some();
        div()
            .id("sobreposta")
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(rgb(0x000000))
            .text_color(rgb(0xffffff))
            .when(solta, |d| {
                d.window_control_area(WindowControlArea::Drag)
                    .on_mouse_move(cx.listener(Self::mexeu))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|this, _, _, _| this.esticando = None),
                    )
            })
            .child(match quadro {
                Some(quadro) => img(quadro)
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(ObjectFit::Contain)
                    .into_any_element(),
                None => div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(12.))
                    .text_color(rgb(tema::TEXTO_APAGADO))
                    .child(if dono.is_some() {
                        "ESPERANDO A IMAGEM…"
                    } else {
                        "NENHUMA LIVE AGORA"
                    })
                    .into_any_element(),
            })
            .child(
                // O único sinal de quem é a tela, enquanto se joga.
                div()
                    .absolute()
                    .left(px(8.))
                    .bottom(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .max_w(px((f32::from(area.width) - 90.).max(60.)))
                    .px(px(8.))
                    .py(px(3.))
                    .rounded_full()
                    .bg(rgba(0x0a0c10b8))
                    .text_size(px(11.))
                    .line_height(px(15.))
                    .font_weight(FORTE)
                    .child(
                        div()
                            .flex_none()
                            .size(px(5.))
                            .rounded_full()
                            .bg(rgb(tema::ACENTO)),
                    )
                    .child(
                        div().min_w_0().truncate().child(
                            dono.as_ref()
                                .map_or("live".into(), |(_, nome)| nome.clone()),
                        ),
                    ),
            )
            .when(solta, |d| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .border_2()
                        .border_color(rgb(tema::ACENTO)),
                )
            })
            .when(a_mostra, |d| {
                d.child(self.botoes(dono.as_ref().map(|(id, _)| id.as_str()), cx))
                    .child(
                        div()
                            .absolute()
                            .right(px(8.))
                            .top(px(8.))
                            .px(px(7.))
                            .py(px(2.))
                            .rounded_full()
                            .bg(rgb(tema::BOTAO))
                            .text_size(px(10.))
                            .line_height(px(14.))
                            .font_weight(NEGRITO)
                            .child(format!("{atalho} trava")),
                    )
            })
            .when(solta, |d| {
                d.children(Quina::TODAS.map(|q| self.quina(q, cx)))
            })
    }
}

/// Fechada, ela não pede mais nada do tamanho da imagem.
impl Drop for Quadro {
    fn drop(&mut self) {
        self.vitrine.sumiu(Onde::PorCima);
    }
}

fn botao(
    id: &'static str,
    desenho: &'static str,
    diz: &'static str,
    ligado: bool,
) -> Stateful<gpui::Div> {
    let cor = if ligado { tema::ACENTO_TEXTO } else { 0xffffff };
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .size(px(26.))
        .rounded(px(6.))
        .cursor_pointer()
        .hover(|s| s.bg(rgba(0xffffff24)))
        .tooltip(dica(diz))
        .child(icone(desenho, 16.).text_color(rgb(cor)))
}

#[cfg(test)]
mod testes {
    use super::*;
    use nucleo::sobreposta::{ATALHO, Apoio, atalho};

    /// Todo atalho que a página aceita precisa ser um que o sistema entenda.
    #[test]
    fn o_sistema_entende_os_atalhos_que_a_pagina_aceita() {
        assert!(ATALHO.parse::<HotKey>().is_ok());
        let apoio = Apoio {
            control: true,
            alt: true,
            shift: true,
            sistema: true,
        };
        let teclas = "a z 0 9 f1 f12 f24 space tab home end insert delete pageup pagedown up down \
                      left right";
        for tecla in teclas.split_whitespace() {
            let atalho = atalho(apoio, tecla).expect(tecla);
            let lido: Result<HotKey, _> = atalho.parse();
            assert!(lido.is_ok(), "{atalho}: {lido:?}");
        }
    }

    /// Com uma combinação que ninguém usa, e devolvida em seguida.
    #[test]
    #[cfg(windows)]
    fn o_windows_aceita_o_atalho_e_o_devolve() {
        let gerente = GlobalHotKeyManager::new().unwrap();
        let outro = GlobalHotKeyManager::new().unwrap();
        let tecla: HotKey = "Control+Alt+Shift+F24".parse().unwrap();
        gerente.register(tecla).unwrap();
        assert!(outro.register(tecla).is_err(), "já tem dono");
        gerente.unregister(tecla).unwrap();
        outro.register(tecla).unwrap();
        outro.unregister(tecla).unwrap();
    }
}
