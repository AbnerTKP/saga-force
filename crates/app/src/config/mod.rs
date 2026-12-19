//! As configurações: do servidor, da minha conta e deste computador.

mod atalhos;
mod cargos;
mod cor;
#[cfg(feature = "foto")]
pub use cor::EscolheCor;
mod da_conta;
mod do_jogo;
mod do_servidor;
pub mod folha;
mod paginas;
mod salas;
mod voz;

pub use do_servidor::de_castigo;
pub use paginas::{Pagina, paginas_do_servidor};

use crate::{
    camadas::Fechar,
    campo::{self, Campo},
    comum::Comum,
    dados::{Aconteceu, Dados},
    icones::{self, icone},
    pecas::{FORTE, NEGRITO, TENUE, Tom, avatar, botao_de_icone, quadro_do_servidor, rotulo},
    saga,
};
use folha::apertar;
use gpui::{
    Animation, AnimationExt, AnyElement, AnyView, App, Context, Entity, HighlightStyle,
    MouseButton, Render, SharedString, StyledText, Subscription, Window, div, prelude::*, px, rgb,
    rgba,
};
use nucleo::{busca, tema};
use paginas::{buscar, da_conta};
use std::{f32::consts::TAU, rc::Rc, time::Duration};

/// Quanto tempo o "Sair mesmo" espera o segundo clique.
const ARMADO: Duration = Duration::from_secs(4);
const TREMOR: Duration = Duration::from_millis(700);

/// O que uma página mudou e ainda não foi salvo.
pub struct Pendente {
    pub frase: &'static str,
    pub desfazer: &'static str,
    pub salvar: &'static str,
    pub pode: bool,
    pub ocupado: bool,
}

impl Default for Pendente {
    fn default() -> Self {
        Self {
            frase: "Você tem alterações que não foram salvas",
            desfazer: "Desfazer",
            salvar: "Salvar alterações",
            pode: true,
            ocupado: false,
        }
    }
}

/// Uma página. A maioria não guarda nada por salvar.
pub trait Folha: Render + Sized {
    fn pendente(&self, _: &App) -> Option<Pendente> {
        None
    }
    fn salvar(&mut self, _: &mut Window, _: &mut Context<Self>) {}
    fn desfazer(&mut self, _: &mut Window, _: &mut Context<Self>) {}
}

/// A página aberta, seja ela qual for.
trait Aberta {
    fn vista(&self) -> AnyView;
    fn pendente(&self, cx: &App) -> Option<Pendente>;
    fn salvar(&self, window: &mut Window, cx: &mut App);
    fn desfazer(&self, window: &mut Window, cx: &mut App);
}

impl<T: Folha> Aberta for Entity<T> {
    fn vista(&self) -> AnyView {
        self.clone().into()
    }
    fn pendente(&self, cx: &App) -> Option<Pendente> {
        self.read(cx).pendente(cx)
    }
    fn salvar(&self, window: &mut Window, cx: &mut App) {
        self.update(cx, |p, cx| p.salvar(window, cx));
    }
    fn desfazer(&self, window: &mut Window, cx: &mut App) {
        self.update(cx, |p, cx| p.desfazer(window, cx));
    }
}

/// Guarda a página e redesenha a moldura quando ela mudar.
fn por<T: Folha>(vista: Entity<T>, cx: &mut Context<Config>) -> (Rc<dyn Aberta>, Subscription) {
    let ouve = cx.observe(&vista, |_, _, cx| cx.notify());
    (Rc::new(vista), ouve)
}

pub struct Config {
    comum: Comum,
    atual: Pagina,
    aberta: Option<(Rc<dyn Aberta>, Subscription)>,
    busca: Entity<Campo>,
    /// Alguém tentou sair com alterações por salvar.
    tremendo: bool,
    /// O "Sair de…" já foi clicado uma vez.
    armado: bool,
    _ouve: [Subscription; 2],
}

impl Config {
    fn nova(comum: Comum, pagina: Pagina, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let busca = cx.new(|cx| Campo::novo("Buscar nas configurações", cx).de_busca());
        let ouve = cx.subscribe_in(&busca, window, |this, _, e, window, cx| {
            if matches!(e, campo::Evento::Confirmou) {
                let busca = this.busca.read(cx).texto().to_owned();
                if let Some(&primeira) = buscar(&this.paginas(cx), &busca).first() {
                    this.ir(primeira, window, cx);
                }
            }
            cx.notify();
        });
        let dos_dados = cx.observe(&comum.dados, |_, _, cx| cx.notify());
        let mut config = Self {
            comum,
            atual: pagina,
            aberta: None,
            busca,
            tremendo: false,
            armado: false,
            _ouve: [ouve, dos_dados],
        };
        config.montar(pagina, window, cx);
        config
    }

    fn paginas(&self, cx: &App) -> Vec<Pagina> {
        let dados = self.comum.dados.read(cx);
        if self.atual.do_servidor() {
            paginas_do_servidor(dados.eu().cargo.as_ref())
        } else {
            da_conta(dados.sessao.eu.dono_da_saga)
        }
    }

    fn montar(&mut self, pagina: Pagina, window: &mut Window, cx: &mut Context<Self>) {
        use Pagina as P;
        let (c, casa) = (self.comum.clone(), cx.weak_entity());
        self.atual = pagina;
        self.aberta = Some(match pagina {
            P::DoServidor => por(cx.new(|cx| do_servidor::Perfil::novo(c, window, cx)), cx),
            P::Pessoas => por(cx.new(|cx| do_servidor::Pessoas::nova(c, cx)), cx),
            P::Cargos => por(cx.new(|cx| cargos::Cargos::nova(c, casa, window, cx)), cx),
            P::Convites => por(cx.new(|cx| do_servidor::Convites::nova(c, window, cx)), cx),
            P::Banidos => por(cx.new(|cx| do_servidor::Banidos::nova(c, cx)), cx),
            P::Salas => por(cx.new(|cx| salas::Salas::nova(c, window, cx)), cx),
            P::Perfil => por(cx.new(|cx| da_conta::Perfil::novo(c, window, cx)), cx),
            P::Conta => por(cx.new(|cx| da_conta::Conta::nova(c, window, cx)), cx),
            P::Voz => por(cx.new(|cx| voz::Voz::nova(c, window, cx)), cx),
            P::Atividade => por(cx.new(|cx| do_jogo::Atividade::nova(c, window, cx)), cx),
            P::Atalhos => por(cx.new(|cx| atalhos::Atalhos::nova(c, cx)), cx),
            P::Inicializacao => por(cx.new(|cx| da_conta::Inicializacao::nova(c, cx)), cx),
            P::Relatar | P::Registro | P::Administracao | P::Sair => return,
        });
    }

    fn pendente(&self, cx: &App) -> Option<Pendente> {
        self.aberta.as_ref()?.0.pendente(cx)
    }

    /// Com alterações por salvar, sair daqui só faz a barra tremer. Devolve se segurou.
    fn segurar(&mut self, cx: &mut Context<Self>) -> bool {
        let segurou = self.pendente(cx).is_some();
        if segurou {
            self.tremer(cx);
        }
        segurou
    }

    fn tremer(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.tremendo, true) {
            return;
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TREMOR).await;
            let _ = this.update(cx, |this, cx| {
                this.tremendo = false;
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn ir(&mut self, pagina: Pagina, window: &mut Window, cx: &mut Context<Self>) {
        if self.segurar(cx) {
            return;
        }
        self.busca.update(cx, |c, cx| c.por("", cx));
        let comum = self.comum.clone();
        match pagina {
            Pagina::Relatar => window.defer(cx, move |w, cx| saga::relatar(&comum, w, cx)),
            Pagina::Registro => {
                window.defer(cx, move |w, cx| saga::registro(&comum.camadas, w, cx))
            }
            Pagina::Administracao => window.defer(cx, move |w, cx| comum.administrar(w, cx)),
            Pagina::Sair => self.sair(window, cx),
            _ if pagina == self.atual => {}
            _ => self.montar(pagina, window, cx),
        }
        cx.notify();
    }

    fn sair(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !std::mem::replace(&mut self.armado, true) {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(ARMADO).await;
                let _ = this.update(cx, |this, cx| {
                    this.armado = false;
                    cx.notify();
                });
            })
            .detach();
            return;
        }
        let (comum, do_servidor) = (self.comum.clone(), self.atual.do_servidor());
        window.defer(cx, move |window, cx| {
            comum.fechar(window, cx);
            if do_servidor {
                comum.sair_do_servidor(cx);
            } else {
                comum
                    .dados
                    .update(cx, |_, cx| cx.emit(Aconteceu::QueroSair));
            }
        });
    }

    fn item(&self, pagina: Pagina, texto: StyledText, cx: &Context<Self>) -> AnyElement {
        let atual = pagina == self.atual;
        let sair = pagina == Pagina::Sair;
        let armado = sair && self.armado;
        let (cor, do_icone) = match () {
            () if armado => (0xffffff, 0xffffff),
            () if sair => (tema::ERRO_TEXTO, tema::ERRO_TEXTO),
            () if atual => (tema::TEXTO_FORTE, tema::ACENTO_TEXTO),
            () => (tema::TEXTO_APAGADO, tema::TEXTO_APAGADO),
        };
        let (sobre, sobre_cor) = if sair {
            (tema::ERRO_FUNDO, cor)
        } else {
            (tema::REALCE, tema::TEXTO)
        };
        div()
            .id(("pagina", pagina as u64))
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .min_h(px(32.))
            .px(px(8.))
            .rounded(px(6.))
            .text_size(px(14.))
            .text_color(rgb(cor))
            .cursor_pointer()
            .tab_index(0)
            .focus_visible(|s| s.bg(rgb(tema::REALCE)))
            .map(|d| match () {
                () if armado => d.bg(rgb(tema::BOTAO)),
                () if atual => d.bg(rgba(TENUE)).font_weight(FORTE),
                () => d.hover(move |s| s.bg(rgb(sobre)).text_color(rgb(sobre_cor))),
            })
            .when(atual, |d| {
                d.child(
                    div()
                        .absolute()
                        .left(px(-8.))
                        .top(px(8.))
                        .w(px(3.))
                        .h(px(16.))
                        .rounded_r(px(3.))
                        .bg(rgb(tema::ACENTO_TEXTO)),
                )
            })
            .child(icone(pagina.icone(), 16.).text_color(rgb(do_icone)))
            .child(div().flex_1().min_w_0().truncate().child(texto))
            .on_click(cx.listener(move |this, _, window, cx| this.ir(pagina, window, cx)))
            .into_any_element()
    }

    /// De quem são estas configurações: o servidor ou eu.
    fn escopo(&self, dados: &Dados, cx: &App) -> impl IntoElement + use<> {
        let (quadro, nome, meta) = match dados.atual() {
            Some(s) if self.atual.do_servidor() => {
                let gente = dados.grupo.membros.iter().filter(|m| !m.banido).count();
                let quadro = quadro_do_servidor(s, 40., 10., cx);
                let meta = format!("{gente} {}", if gente == 1 { "pessoa" } else { "pessoas" });
                (quadro, s.nome.clone(), meta)
            }
            _ => {
                let eu = dados.eu();
                let meta = format!("@{}", eu.apelido);
                (avatar(eu, 40., cx), eu.nome.clone(), meta)
            }
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .px(px(8.))
            .py(px(6.))
            .child(quadro)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .line_height(px(18.))
                    .child(
                        div()
                            .truncate()
                            .text_size(px(15.))
                            .font_weight(NEGRITO)
                            .text_color(rgb(tema::TEXTO_FORTE))
                            .child(nome),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(12.))
                            .text_color(rgb(tema::TEXTO_APAGADO))
                            .child(meta),
                    ),
            )
    }

    fn itens(&self, dados: &Dados, cx: &Context<Self>) -> Vec<AnyElement> {
        let paginas = self.paginas(cx);
        let procura = self.busca.read(cx).texto().trim().to_owned();
        let mut itens: Vec<AnyElement> = Vec::new();
        if !procura.is_empty() {
            let achadas = buscar(&paginas, &procura);
            if achadas.is_empty() {
                let nada = folha::vazio(format!("Nada com “{procura}” aqui."));
                itens.push(nada.px(px(8.)).into_any_element());
            }
            for pagina in achadas {
                let realce = HighlightStyle {
                    color: Some(rgb(tema::ACENTO_TEXTO).into()),
                    ..Default::default()
                };
                let pedaco = busca::onde(pagina.titulo(), &procura).map(|onde| (onde, realce));
                let texto = StyledText::new(pagina.titulo()).with_highlights(pedaco);
                itens.push(self.item(pagina, texto, cx));
            }
            return itens;
        }
        let mut grupo = "";
        for pagina in paginas {
            let deste = pagina.ficha().grupo;
            if deste != grupo {
                grupo = deste;
                let titulo = rotulo(grupo.to_uppercase()).flex_none();
                let titulo = titulo.px(px(8.)).pt(px(16.)).pb(px(6.));
                itens.push(titulo.into_any_element());
            }
            itens.push(self.item(pagina, StyledText::new(pagina.titulo()), cx));
        }
        if let Some(sair) = self.texto_de_sair(dados) {
            let risco = div().flex_none().h(px(1.)).mx(px(8.)).my(px(12.));
            itens.push(risco.bg(rgb(tema::REALCE)).into_any_element());
            itens.push(self.item(Pagina::Sair, StyledText::new(sair), cx));
        }
        itens
    }

    fn texto_de_sair(&self, dados: &Dados) -> Option<SharedString> {
        let mesmo = if self.armado { "Sair mesmo" } else { "Sair" };
        if !self.atual.do_servidor() {
            return Some(format!("{mesmo} da conta").into());
        }
        // Quem criou o servidor não sai dele: ficaria sem dono.
        let dono = dados.eu().cargo.as_ref().is_some_and(|c| c.dono);
        let nome = &dados.atual().filter(|_| !dono)?.nome;
        Some(format!("{mesmo} de {nome}").into())
    }

    fn menu(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let dados = self.comum.dados.read(cx);
        div()
            .id("paginas")
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(2.))
            .w(px(232.))
            .h_full()
            .px(px(8.))
            .py(px(16.))
            .overflow_y_scroll()
            .bg(rgb(tema::LATERAL))
            .rounded_l(px(15.))
            .border_r_1()
            .border_color(rgb(tema::REALCE))
            .child(self.escopo(dados, cx))
            .child(
                div()
                    .flex_none()
                    .mt(px(8.))
                    .mb(px(4.))
                    .child(self.busca.clone()),
            )
            .children(self.itens(dados, cx))
    }

    fn cabeca(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let casa = if self.atual.do_servidor() {
            "Configurações do servidor"
        } else {
            "Configurações"
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(12.))
            .h(px(56.))
            .pl(px(32.))
            .pr(px(12.))
            .border_b_1()
            .border_color(rgb(tema::REALCE))
            .text_size(px(14.))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(px(6.))
                    .text_color(rgb(tema::TEXTO_APAGADO))
                    .child(casa)
                    .child(icone(icones::SETA_DIREITA, 14.).text_color(rgb(tema::TEXTO_APAGADO)))
                    .child(
                        div()
                            .font_weight(FORTE)
                            .text_color(rgb(tema::TEXTO_FORTE))
                            .child(self.atual.titulo()),
                    ),
            )
            .child(
                div()
                    .px(px(6.))
                    .py(px(2.))
                    .rounded(px(4.))
                    .border_1()
                    .border_color(rgb(tema::BORDA))
                    .bg(rgb(tema::LATERAL))
                    .text_size(px(10.))
                    .font_weight(NEGRITO)
                    .text_color(rgb(tema::TEXTO_APAGADO))
                    .child("ESC"),
            )
            .child(
                botao_de_icone("fechar", icones::FECHAR, 32., "Fechar (Esc)").on_click(
                    cx.listener(|this, _, window, cx| {
                        let comum = this.comum.clone();
                        // Quem fecha pergunta a esta tela se pode: só depois que ela se soltar.
                        window.defer(cx, move |window, cx| comum.fechar(window, cx));
                    }),
                ),
            )
    }

    /// O que falta salvar, flutuando no pé da página.
    fn barra(&self, p: Pendente) -> impl IntoElement + use<> {
        let aberta = self.aberta.as_ref().map(|a| a.0.clone());
        let (desfaz, salva) = (aberta.clone(), aberta);
        let (fundo, borda, frase, tom) = if self.tremendo {
            let frase = "Cuidado — você tem alterações que não foram salvas!";
            (tema::BOTAO, tema::ACENTO, frase, Tom::Comum)
        } else {
            (tema::FUNDO, tema::BORDA, p.frase, Tom::Principal)
        };
        let barra = div()
            .occlude()
            .relative()
            .flex()
            .items_center()
            .gap(px(8.))
            .max_w(px(880.))
            .p(px(8.))
            .pl(px(16.))
            .rounded(px(12.))
            .border_1()
            .border_color(rgb(borda))
            .bg(rgb(fundo))
            .shadow_lg()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(14.))
                    .text_color(rgb(tema::TEXTO_FORTE))
                    .child(frase),
            )
            .child(apertar(
                "desfazer",
                Tom::Fantasma,
                p.desfazer,
                !p.ocupado,
                move |_, window, cx| {
                    if let Some(pagina) = &desfaz {
                        pagina.desfazer(window, cx);
                    }
                },
            ))
            .child(apertar(
                "salvar",
                tom,
                if p.ocupado { "Salvando…" } else { p.salvar },
                p.pode && !p.ocupado,
                move |_, window, cx| {
                    if let Some(pagina) = &salva {
                        pagina.salvar(window, cx);
                    }
                },
            ));
        let barra = if self.tremendo {
            let treme = Animation::new(Duration::from_millis(500));
            barra
                .with_animation("tremor", treme, |d, quanto| {
                    d.left(px((quanto * TAU * 3.).sin() * 6. * (1. - quanto)))
                })
                .into_any_element()
        } else {
            barra.into_any_element()
        };
        div()
            .absolute()
            .left(px(32.))
            .right(px(32.))
            .bottom(px(16.))
            .child(barra)
    }
}

impl Render for Config {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pendente = self.pendente(cx);
        let sobra = if pendente.is_some() { 112. } else { 48. };
        div()
            .flex()
            .w_full()
            .max_w(px(1080.))
            .h_full()
            .max_h(px(720.))
            .rounded(px(16.))
            .bg(rgb(tema::CAIXA))
            .border_1()
            .border_color(rgb(tema::BORDA))
            .shadow_lg()
            // O clique aqui dentro não chega ao véu, que fecharia tudo.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            // O primeiro Esc limpa a busca.
            .on_action(cx.listener(|this, _: &Fechar, _, cx| {
                if this.busca.read(cx).texto().is_empty() {
                    return cx.propagate();
                }
                this.busca.update(cx, |c, cx| c.por("", cx));
                cx.notify();
            }))
            .child(self.menu(cx))
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(self.cabeca(cx))
                    .child(
                        div()
                            .id(("corpo", self.atual as u64))
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .px(px(32.))
                            .pt(px(24.))
                            .pb(px(sobra))
                            .children(self.aberta.as_ref().map(|a| a.0.vista())),
                    )
                    .children(pendente.map(|p| self.barra(p))),
            )
    }
}

impl Comum {
    pub fn abrir_config(&self, pagina: Pagina, window: &mut Window, cx: &mut App) {
        let vista = cx.new(|cx| Config::nova(self.clone(), pagina, window, cx));
        let fraca = vista.downgrade();
        let segura = move |cx: &mut App| {
            fraca
                .update(cx, |config, cx| config.segurar(cx))
                .unwrap_or(false)
        };
        self.camadas.update(cx, |c, cx| {
            c.abrir_caixa_que_segura(vista, Some(Rc::new(segura)), window, cx);
        });
    }

    pub fn abrir_minha_conta(&self, window: &mut Window, cx: &mut App) {
        self.abrir_config(Pagina::Perfil, window, cx);
    }
}
