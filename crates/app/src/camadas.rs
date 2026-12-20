//! O que abre por cima da tela: um menu, as caixas com o véu atrás e os recados do canto.

use crate::{
    dados::Tipo,
    icones::{self, icone},
    menu::Menu,
    pecas::{botao_de_icone, elo},
};
use gpui::{
    AnyView, App, ClickEvent, Context, DismissEvent, FocusHandle, Global, MouseButton, Pixels,
    Point, SharedString, Subscription, WeakEntity, Window, actions, anchored, deferred, div,
    prelude::*, px, rgb, rgba,
};
use nucleo::tema;
use std::{rc::Rc, time::Duration};

actions!(camadas, [Fechar]);

pub type Acao = Rc<dyn Fn(&mut Window, &mut App)>;

/// Pergunta a uma caixa se ela não quer fechar agora.
pub type Segura = Rc<dyn Fn(&mut App) -> bool>;

struct Recado {
    id: usize,
    tipo: Tipo,
    texto: SharedString,
    /// Um botão dentro do recado: o que ele diz e o que ele faz.
    acao: Option<(SharedString, Acao)>,
}

struct Aberto {
    onde: Point<Pixels>,
    vista: AnyView,
    foco: FocusHandle,
    antes: Option<FocusHandle>,
    _fecha: Option<Subscription>,
}

struct Caixa {
    vista: AnyView,
    foco: FocusHandle,
    /// Quem estava com o teclado antes de ela abrir.
    antes: Option<FocusHandle>,
    segura: Option<Segura>,
}

#[derive(Default)]
pub struct Camadas {
    menu: Option<Aberto>,
    caixas: Vec<Caixa>,
    recados: Vec<Recado>,
    /// Em cima dos recados, até alguém o fechar.
    cartao: Option<AnyView>,
    /// O aviso de versão nova, embaixo de tudo. Sem ela, não desenha nada.
    versao_nova: Option<AnyView>,
    proximo: usize,
    /// Até onde a live que flutua ocupa o canto de baixo: os recados ficam em cima dela.
    pub canto_ocupado: Option<Pixels>,
}

/// As camadas da tela que se vê.
struct DaTela(WeakEntity<Camadas>);

impl Global for DaTela {}

/// Com um menu aberto, uma dica taparia as linhas dele.
pub fn cabe_uma_dica(cx: &App) -> bool {
    let camadas = cx.try_global::<DaTela>().and_then(|c| c.0.upgrade());
    camadas.is_none_or(|c| !c.read(cx).tem_menu())
}

impl Camadas {
    pub fn nova(cx: &mut Context<Self>) -> Self {
        cx.set_global(DaTela(cx.weak_entity()));
        Self::default()
    }

    pub fn abrir_menu(
        &mut self,
        onde: Point<Pixels>,
        menu: Menu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let menu = cx.new(|_| menu.sem_sobra());
        let fecha = cx.subscribe_in(&menu, window, |this, _, _: &DismissEvent, window, cx| {
            this.fechar_o_menu(window, cx);
        });
        self.por_menu(onde, menu.into(), Some(fecha), window, cx);
    }

    fn por_menu(
        &mut self,
        onde: Point<Pixels>,
        vista: AnyView,
        fecha: Option<Subscription>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let antes = match self.menu.take() {
            Some(outro) => outro.antes,
            None => window.focused(cx),
        };
        let foco = cx.focus_handle();
        foco.focus(window, cx);
        self.menu = Some(Aberto {
            onde,
            vista,
            foco,
            antes,
            _fecha: fecha,
        });
        cx.notify();
    }

    /// O teclado volta a quem estava com ele.
    fn fechar_o_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(menu) = self.menu.take() else {
            return false;
        };
        if let Some(antes) = menu.antes {
            antes.focus(window, cx);
        }
        cx.notify();
        true
    }

    /// Um cartão solto, que fecha como um menu: com Esc ou clicando fora.
    pub fn abrir_cartao(
        &mut self,
        onde: Point<Pixels>,
        vista: impl Into<AnyView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.por_menu(onde, vista.into(), None, window, cx);
    }

    pub fn abrir_caixa(
        &mut self,
        vista: impl Into<AnyView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.abrir_caixa_que_segura(vista, None, window, cx);
    }

    pub fn abrir_caixa_que_segura(
        &mut self,
        vista: impl Into<AnyView>,
        segura: Option<Segura>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.fechar_o_menu(window, cx);
        let antes = window.focused(cx);
        let foco = cx.focus_handle();
        foco.focus(window, cx);
        self.caixas.push(Caixa {
            vista: vista.into(),
            foco,
            antes,
            segura,
        });
        cx.notify();
    }

    /// Fecha o que estiver mais em cima. Devolve se havia o que fechar.
    pub fn fechar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.fechar_o_menu(window, cx) {
            return true;
        }
        let segura = self.caixas.last().and_then(|c| c.segura.clone());
        if segura.is_some_and(|segura| segura(cx)) {
            return true;
        }
        let Some(caixa) = self.caixas.pop() else {
            return false;
        };
        if let Some(antes) = caixa.antes {
            antes.focus(window, cx);
        }
        cx.notify();
        true
    }

    /// Dá o teclado a quem pede. Com um menu aberto, só quando ele fechar; com uma caixa, não dá.
    pub fn teclado_para(&mut self, foco: FocusHandle, window: &mut Window, cx: &mut Context<Self>) {
        if self.tem_caixa() {
            return;
        }
        match &mut self.menu {
            Some(menu) => menu.antes = Some(foco),
            None => foco.focus(window, cx),
        }
    }

    pub fn tem_menu(&self) -> bool {
        self.menu.is_some()
    }

    pub fn tem_caixa(&self) -> bool {
        !self.caixas.is_empty()
    }

    pub fn por_cartao(&mut self, cartao: Option<AnyView>, cx: &mut Context<Self>) {
        self.cartao = cartao;
        cx.notify();
    }

    pub fn por_versao_nova(&mut self, aviso: AnyView) {
        self.versao_nova = Some(aviso);
    }

    pub fn recado(&mut self, tipo: Tipo, texto: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.recado_com(tipo, texto, None, cx);
    }

    pub fn recado_com(
        &mut self,
        tipo: Tipo,
        texto: impl Into<SharedString>,
        acao: Option<(SharedString, Acao)>,
        cx: &mut Context<Self>,
    ) {
        let texto = texto.into();
        // O mesmo recado duas vezes seguidas é um só, que recomeça a contar.
        self.recados.retain(|r| r.texto != texto);
        let id = self.proximo;
        self.proximo += 1;
        let demora = if tipo == Tipo::Erro || acao.is_some() {
            9
        } else {
            5
        };
        self.recados.push(Recado {
            id,
            tipo,
            texto,
            acao,
        });
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_secs(demora))
                .await;
            let _ = this.update(cx, |this, cx| this.dispensar(id, cx));
        })
        .detach();
        cx.notify();
    }

    fn dispensar(&mut self, id: usize, cx: &mut Context<Self>) {
        self.recados.retain(|r| r.id != id);
        cx.notify();
    }

    fn desenhar_recado(&self, r: &Recado, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (cor, desenho) = match r.tipo {
            Tipo::Erro => (tema::ACENTO_TEXTO, icones::INFO),
            Tipo::Aviso => (tema::AMBAR, icones::INFO),
            Tipo::Sucesso => (tema::VERDE_TEXTO, icones::CERTO),
            Tipo::Berserk => (tema::ROXO, icones::BERSERK),
            Tipo::Info => (tema::TEXTO, icones::INFO),
        };
        let id = r.id;
        div()
            .flex()
            .items_start()
            .gap(px(10.))
            .w_full()
            .px(px(12.))
            .py(px(10.))
            .rounded(px(8.))
            .bg(rgb(tema::CAIXA))
            .border_1()
            .border_color(rgb(tema::BORDA))
            .shadow_lg()
            .text_size(px(13.))
            .line_height(px(19.))
            .child(icone(desenho, 16.).mt(px(2.)).text_color(rgb(cor)))
            .child(div().flex_1().min_w_0().child(r.texto.clone()))
            .children(r.acao.clone().map(|(diz, faz)| {
                elo(("fazer", id), diz).on_click(cx.listener(
                    move |this, _: &ClickEvent, window, cx| {
                        this.dispensar(id, cx);
                        // Fora daqui: o que ele faz costuma abrir outra camada.
                        let faz = faz.clone();
                        window.defer(cx, move |window, cx| faz(window, cx));
                    },
                ))
            }))
            .child(
                botao_de_icone(("dispensar", id), icones::FECHAR, 22., "Fechar")
                    .on_click(cx.listener(move |this, _, _, cx| this.dispensar(id, cx))),
            )
    }
}

impl Render for Camadas {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let caixas = self.caixas.iter().map(|c| {
            div()
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .p(px(20.))
                .bg(rgba(0x000000a6))
                .track_focus(&c.foco)
                .key_context("Caixa")
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        this.fechar(window, cx);
                    }),
                )
                .child(c.vista.clone())
        });
        let caixas: Vec<_> = caixas.collect();
        let menu = self.menu.as_ref().map(|m| {
            deferred(
                anchored()
                    .position(m.onde)
                    .snap_to_window_with_margin(px(8.))
                    .child(
                        div()
                            .occlude()
                            .track_focus(&m.foco)
                            .key_context("Caixa")
                            .on_mouse_down_out(cx.listener(|this, _, window, cx| {
                                this.fechar_o_menu(window, cx);
                            }))
                            .child(m.vista.clone()),
                    ),
            )
            .with_priority(3)
        });
        let recados: Vec<_> = self
            .recados
            .iter()
            .map(|r| self.desenhar_recado(r, cx))
            .collect();
        div()
            .absolute()
            .inset_0()
            .on_action(cx.listener(|this, _: &Fechar, window, cx| {
                if !this.fechar(window, cx) {
                    cx.propagate();
                }
            }))
            .when(!caixas.is_empty(), |d| {
                d.child(deferred(div().absolute().inset_0().children(caixas)).with_priority(1))
            })
            .children(menu)
            .child(
                deferred(
                    div()
                        .absolute()
                        .right(px(16.))
                        .bottom(self.canto_ocupado.unwrap_or(px(80.)))
                        .flex()
                        .flex_col()
                        .items_end()
                        .gap(px(8.))
                        // Com uma caixa aberta, o cartão espera a vez dele.
                        .children(self.cartao.clone().filter(|_| !self.tem_caixa()))
                        .children(recados.into_iter().map(|r| div().w(px(380.)).child(r)))
                        .children(self.versao_nova.clone()),
                )
                .with_priority(2),
            )
    }
}
