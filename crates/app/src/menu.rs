//! O menu do botão direito. Quem abre diz as linhas; o desenho é um só.

use crate::{
    camadas::Acao,
    comum::Comum,
    icones::{self, icone},
    musica::{avatar_do_bot, selo_do_bot},
    pecas::{FORTE, NEGRITO, TENUE, avatar, caixinha, cor_do_cargo, cor_do_status, nome},
    regua::Regua,
};
use gpui::{
    AnyElement, App, Context, DismissEvent, Entity, EventEmitter, SharedString, Window, div,
    prelude::*, px, rgb, rgba,
};
use nucleo::{
    pessoas::Pessoa,
    tema::{self, Cor},
};
use std::rc::Rc;

pub struct Fazer {
    texto: SharedString,
    desenho: Option<&'static str>,
    perigo: bool,
    destaque: bool,
    parado: bool,
    marcado: Option<bool>,
    /// O status cuja bolinha vai na frente.
    bolinha: Option<&'static str>,
    explica: Option<&'static str>,
    escolhido: bool,
    cor: Option<Cor>,
    /// O que a linha diz no segundo clique. Sem isto, o primeiro já vale.
    confirma: Option<SharedString>,
    /// Continua aberto depois do clique.
    fica: bool,
    sub: Vec<Fazer>,
    ao: Acao,
}

pub fn fazer(
    texto: impl Into<SharedString>,
    ao: impl Fn(&mut Window, &mut App) + 'static,
) -> Fazer {
    Fazer {
        texto: texto.into(),
        desenho: None,
        perigo: false,
        destaque: false,
        parado: false,
        marcado: None,
        bolinha: None,
        explica: None,
        escolhido: false,
        cor: None,
        confirma: None,
        fica: false,
        sub: Vec::new(),
        ao: Rc::new(ao),
    }
}

impl Fazer {
    pub fn com(mut self, desenho: &'static str) -> Self {
        self.desenho = Some(desenho);
        self
    }

    pub fn de_perigo(mut self) -> Self {
        self.perigo = true;
        self
    }

    pub fn em_destaque(mut self) -> Self {
        self.destaque = true;
        self
    }

    pub fn parado(mut self, parado: bool) -> Self {
        self.parado = parado;
        self
    }

    pub fn marcado(mut self, marcado: bool) -> Self {
        self.marcado = Some(marcado);
        self
    }

    pub fn com_bolinha(mut self, status: &'static str) -> Self {
        self.bolinha = Some(status);
        self
    }

    /// Uma segunda linha, menor, dizendo o que aquilo faz.
    pub fn explicando(mut self, texto: &'static str) -> Self {
        self.explica = Some(texto);
        self
    }

    pub fn escolhido(mut self, escolhido: bool) -> Self {
        self.escolhido = escolhido;
        self
    }

    pub fn na_cor(mut self, cor: Option<Cor>) -> Self {
        self.cor = cor;
        self
    }

    pub fn confirmando(mut self, texto: impl Into<SharedString>) -> Self {
        self.confirma = Some(texto.into());
        self
    }

    pub fn e_fica(mut self) -> Self {
        self.fica = true;
        self
    }

    pub fn com_submenu(mut self, linhas: Vec<Fazer>) -> Self {
        self.sub = linhas;
        self
    }
}

enum Linha {
    Titulo(SharedString),
    Pessoa(Comum, Box<Pessoa>),
    Fazer(Fazer),
    Volume(Entity<Regua>),
    Dica(SharedString),
    Bot(SharedString),
    Fila {
        fila: Vec<(SharedString, SharedString)>,
        sobra: usize,
        aberta: bool,
    },
    Risco,
}

pub struct Menu {
    largura: f32,
    linhas: Vec<Linha>,
    armado: Option<usize>,
    /// A linha com o submenu aberto.
    aberta: Option<usize>,
}

impl EventEmitter<DismissEvent> for Menu {}

impl Menu {
    pub fn novo(largura: f32) -> Self {
        Self {
            largura,
            linhas: Vec::new(),
            armado: None,
            aberta: None,
        }
    }

    pub fn titulo(mut self, texto: impl Into<SharedString>) -> Self {
        self.linhas.push(Linha::Titulo(texto.into()));
        self
    }

    pub fn pessoa(mut self, comum: &Comum, quem: Pessoa) -> Self {
        self.linhas
            .push(Linha::Pessoa(comum.clone(), Box::new(quem)));
        self
    }

    pub fn fazer(mut self, linha: Fazer) -> Self {
        self.linhas.push(Linha::Fazer(linha));
        self
    }

    pub fn fazer_se(self, vale: bool, linha: impl FnOnce() -> Fazer) -> Self {
        if vale { self.fazer(linha()) } else { self }
    }

    pub fn volume(mut self, regua: Entity<Regua>) -> Self {
        self.linhas.push(Linha::Volume(regua));
        self
    }

    /// O bot de música, com o que ele toca.
    pub fn bot(mut self, tocando: String) -> Self {
        self.linhas.push(Linha::Bot(tocando.into()));
        self
    }

    /// A fila da música, que abre e fecha ali mesmo, com quantas ficaram de fora da lista.
    pub fn fila(mut self, fila: Vec<(SharedString, SharedString)>, sobra: usize) -> Self {
        self.linhas.push(Linha::Fila {
            fila,
            sobra,
            aberta: false,
        });
        self
    }

    pub fn dica(mut self, texto: impl Into<SharedString>) -> Self {
        self.linhas.push(Linha::Dica(texto.into()));
        self
    }

    pub fn sem_sobra(mut self) -> Self {
        self.linhas.pop_if(|ultima| matches!(ultima, Linha::Risco));
        self
    }

    /// Um risco entre dois assuntos. No começo ou no fim, ou atrás de outro, ele some.
    pub fn risco(mut self) -> Self {
        if !matches!(self.linhas.last(), None | Some(Linha::Risco)) {
            self.linhas.push(Linha::Risco);
        }
        self
    }

    fn clicou(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Linha::Fazer(f)) = self.linhas.get(i) else {
            return;
        };
        if f.parado {
            return;
        }
        if f.confirma.is_some() && self.armado != Some(i) {
            self.armado = Some(i);
            return cx.notify();
        }
        let (ao, fica) = (f.ao.clone(), f.fica);
        self.fazer_e_fechar(ao, fica, window, cx);
    }

    /// Fecha antes de fazer: a ação costuma abrir outra coisa no lugar do menu.
    fn fazer_e_fechar(
        &mut self,
        ao: Acao,
        fica: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !fica {
            cx.emit(DismissEvent);
        }
        window.defer(cx, move |window, cx| ao(window, cx));
    }

    fn desenhar_fazer(&self, i: usize, f: &Fazer, cx: &Context<Self>) -> AnyElement {
        let armado = self.armado == Some(i);
        let texto = match &f.confirma {
            Some(confirma) if armado => confirma.clone(),
            _ => f.texto.clone(),
        };
        let cor = if armado {
            0xffffff
        } else if f.perigo {
            tema::ERRO_TEXTO
        } else if f.destaque {
            tema::ACENTO_TEXTO
        } else {
            tema::TEXTO
        };
        let (perigo, parado) = (f.perigo, f.parado);
        let tem_sub = !f.sub.is_empty();
        let linha = div()
            .id(("linha", i))
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(10.))
            .py(px(7.))
            .rounded(px(6.))
            .text_size(px(13.5))
            .text_color(rgb(cor))
            .when(f.destaque, |d| d.font_weight(FORTE))
            .when(f.escolhido, |d| d.bg(rgba(TENUE)))
            .when(armado, |d| d.bg(rgb(tema::BOTAO)))
            .when(parado, |d| d.opacity(0.5))
            .when(!parado, |d| {
                d.cursor_pointer().when(!armado, |d| {
                    d.hover(move |s| {
                        s.bg(rgb(if perigo {
                            tema::ERRO_FUNDO
                        } else {
                            tema::REALCE
                        }))
                    })
                })
            })
            .on_hover(cx.listener(move |this, dentro: &bool, _, cx| {
                // O submenu só troca quando o mouse entra em outra linha: sair na diagonal, a
                // caminho dele, não pode fechá-lo.
                if *dentro {
                    let nova = tem_sub.then_some(i);
                    if this.aberta != nova {
                        this.aberta = nova;
                        cx.notify();
                    }
                }
            }))
            .on_click(cx.listener(move |this, _, window, cx| this.clicou(i, window, cx)))
            .children(f.desenho.map(|d| icone(d, 15.).text_color(rgb(cor))))
            .children(f.bolinha.map(|status| {
                div()
                    .flex_none()
                    .size(px(10.))
                    .rounded_full()
                    .bg(rgb(cor_do_status(Some(status))))
            }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(texto)
                    .children(f.explica.map(|texto| {
                        div()
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .text_color(rgb(tema::TEXTO_APAGADO))
                            .child(texto)
                    })),
            )
            .children(f.marcado.map(caixinha))
            .when(tem_sub, |d| {
                d.child(icone(icones::SETA_DIREITA, 15.).text_color(rgb(tema::TEXTO_APAGADO)))
            });
        if self.aberta != Some(i) || !tem_sub {
            return linha.into_any_element();
        }
        let sub = f.sub.iter().enumerate().map(|(j, s)| {
            let (ao, fica) = (s.ao.clone(), s.fica);
            div()
                .id(("sub", j))
                .flex()
                .items_center()
                .gap(px(8.))
                .px(px(10.))
                .py(px(7.))
                .rounded(px(6.))
                .text_size(px(13.5))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(tema::REALCE)))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.fazer_e_fechar(ao.clone(), fica, window, cx);
                }))
                .when_some(s.cor, |d, cor| d.text_color(rgb(cor)))
                .children(
                    s.desenho
                        .map(|d| icone(d, 15.).text_color(rgb(tema::TEXTO))),
                )
                .child(div().flex_1().min_w_0().truncate().child(s.texto.clone()))
                .children(s.marcado.map(caixinha))
        });
        div()
            .relative()
            .child(linha)
            .child(
                moldura(220.)
                    .absolute()
                    .top(px(-8.))
                    .left(px(self.largura - 14.))
                    .children(sub),
            )
            .into_any_element()
    }

    fn desenhar(&self, i: usize, linha: &Linha, cx: &Context<Self>) -> AnyElement {
        match linha {
            Linha::Titulo(texto) => div()
                .px(px(10.))
                .pt(px(5.))
                .pb(px(5.))
                .text_size(px(11.))
                .font_weight(NEGRITO)
                .text_color(rgb(tema::TEXTO_APAGADO))
                .truncate()
                .child(texto.clone())
                .into_any_element(),
            Linha::Pessoa(comum, quem) => topo(comum, quem, cx).into_any_element(),
            Linha::Fazer(f) => self.desenhar_fazer(i, f, cx),
            Linha::Volume(regua) => {
                let quanto = (regua.read(cx).valor() * 100.).round();
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .px(px(10.))
                    .py(px(4.))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(tema::TEXTO_APAGADO))
                            .child(format!("Volume · {quanto}%")),
                    )
                    .child(div().flex().child(regua.clone()))
                    .into_any_element()
            }
            Linha::Dica(texto) => div()
                .px(px(10.))
                .pb(px(5.))
                .text_size(px(12.))
                .line_height(px(17.))
                .text_color(rgb(tema::TEXTO_APAGADO))
                .child(texto.clone())
                .into_any_element(),
            Linha::Bot(tocando) => topo_do_bot(tocando.clone()).into_any_element(),
            Linha::Fila {
                fila,
                sobra,
                aberta,
            } => self.desenhar_fila(i, fila, *sobra, *aberta, cx),
            Linha::Risco => div()
                .h(px(1.))
                .my(px(4.))
                .bg(rgb(tema::BORDA))
                .into_any_element(),
        }
    }
}

impl Menu {
    fn desenhar_fila(
        &self,
        i: usize,
        fila: &[(SharedString, SharedString)],
        sobra: usize,
        aberta: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let diz = match (aberta, fila.len() + sobra) {
            (true, _) => "Esconder a fila".to_owned(),
            (false, 0) => "Ver a fila".to_owned(),
            (false, n) => format!("Ver a fila ({n})"),
        };
        let apagado = || {
            div()
                .text_size(px(12.))
                .line_height(px(16.))
                .text_color(rgb(tema::TEXTO_APAGADO))
        };
        let musicas = fila.iter().enumerate().map(|(n, (titulo, quem))| {
            div()
                .flex()
                .gap(px(8.))
                .px(px(10.))
                .py(px(4.))
                .child(
                    apagado()
                        .flex_none()
                        .min_w(px(14.))
                        .child((n + 1).to_string()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(13.))
                        .child(div().truncate().child(titulo.clone()))
                        .child(apagado().truncate().child(quem.clone())),
                )
        });
        let resto = match (fila.is_empty(), sobra) {
            (true, _) => Some("Depois desta, nada.".to_owned()),
            (false, 0) => None,
            (false, n) => Some(format!("E mais {n}.")),
        };
        div()
            .child(
                div()
                    .id(("fila", i))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .px(px(10.))
                    .py(px(7.))
                    .rounded(px(6.))
                    .text_size(px(13.5))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(tema::REALCE)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(Linha::Fila { aberta, .. }) = this.linhas.get_mut(i) {
                            *aberta = !*aberta;
                            cx.notify();
                        }
                    }))
                    .child(icone(icones::FILA, 15.).text_color(rgb(tema::TEXTO)))
                    .child(diz),
            )
            .when(aberta, |d| {
                d.children(musicas)
                    .children(resto.map(|r| apagado().px(px(10.)).py(px(4.)).child(r)))
            })
            .into_any_element()
    }
}

/// O bot e o que ele toca.
fn topo_do_bot(tocando: SharedString) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap(px(9.))
        .px(px(8.))
        .py(px(5.))
        .child(avatar_do_bot(34.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_size(px(14.))
                        .font_weight(NEGRITO)
                        .text_color(rgb(tema::TEXTO_FORTE))
                        .child("Música")
                        .child(selo_do_bot()),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(tema::VERDE_TEXTO))
                        .truncate()
                        .child(tocando),
                ),
        )
}

fn moldura(largura: f32) -> gpui::Div {
    div()
        .occlude()
        .flex()
        .flex_col()
        .w(px(largura))
        .p(px(8.))
        .rounded(px(10.))
        .bg(rgb(tema::CAIXA))
        .border_1()
        .border_color(rgb(tema::BORDA))
        .shadow_lg()
        .text_color(rgb(tema::TEXTO))
}

/// Quem é a pessoa do menu. Clicar nela abre o perfil.
fn topo(comum: &Comum, quem: &Pessoa, cx: &Context<Menu>) -> impl IntoElement + use<> {
    let eu = quem.conta == Some(comum.dados.read(cx).minha_conta());
    let cargo = quem.cargo.as_ref();
    let embaixo = if eu {
        Some("você".to_owned())
    } else {
        cargo.map(|c| c.nome.clone())
    };
    let cor = cargo.and_then(|c| cor_do_cargo(c.cor.as_deref()));
    let abre = (comum.clone(), quem.clone());
    div()
        .id("quem")
        .flex()
        .items_center()
        .gap(px(9.))
        .px(px(8.))
        .py(px(5.))
        .rounded(px(6.))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(tema::REALCE)))
        .on_click(cx.listener(move |_, _, window, cx| {
            cx.emit(DismissEvent);
            let (comum, quem) = abre.clone();
            window.defer(cx, move |window, cx| comum.ver_perfil(quem, window, cx));
        }))
        .child(avatar(quem, 34., cx))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    nome(&quem.nome, quem.id_exibido.as_deref(), quem.turbo, None)
                        .text_size(px(14.))
                        .font_weight(NEGRITO)
                        .text_color(rgb(tema::TEXTO_FORTE)),
                )
                .children(embaixo.map(|texto| {
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(cor.filter(|_| !eu).unwrap_or(tema::TEXTO_APAGADO)))
                        .truncate()
                        .child(texto)
                })),
        )
}

impl Render for Menu {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let linhas: Vec<AnyElement> = self
            .linhas
            .iter()
            .enumerate()
            .map(|(i, l)| self.desenhar(i, l, cx))
            .collect();
        moldura(self.largura).gap(px(1.)).children(linhas)
    }
}
