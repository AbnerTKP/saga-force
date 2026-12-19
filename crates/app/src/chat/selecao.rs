//! Marcar com o mouse o texto das mensagens, de uma ou de várias, para copiar. O GPUI desenha texto,
//! mas não o deixa marcar: aqui se guarda onde cada pedaço caiu na tela e quais letras estão marcadas.

use super::Chat;
use gpui::{
    App, Bounds, ClipboardItem, Context, Div, Focusable, HighlightStyle, InteractiveText,
    MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point, SharedString, StyledText,
    TextLayout, UnderlineStyle, Window, canvas, combine_highlights, div, prelude::*, px, rgb, rgba,
};
use nucleo::{
    conversa::{self, Linha, links},
    protocolo::Mensagem,
    tema,
};
use std::{
    cell::{Cell, RefCell},
    ops::Range,
    rc::Rc,
};
use unicode_segmentation::UnicodeSegmentation;

/// Uma letra de uma linha de uma mensagem.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Ponto {
    mensagem: i64,
    linha: usize,
    letra: usize,
}

/// Um pedaço de texto que está na tela agora.
struct Trecho {
    mensagem: i64,
    linha: usize,
    onde: Bounds<Pixels>,
    texto: SharedString,
    forma: TextLayout,
}

#[derive(Default)]
pub(super) struct Selecao {
    /// Onde começou e onde está, na ordem em que o mouse andou.
    marcado: Option<(Ponto, Ponto)>,
    arrastando: bool,
    na_tela: Rc<RefCell<Vec<Trecho>>>,
    /// Arrastar por cima de um endereço e soltar ali não é clicar nele.
    moveu: Rc<Cell<bool>>,
}

/// As linhas de uma mensagem, com o marcador de lista na frente das que têm.
fn linhas(m: &Mensagem) -> Vec<(String, String)> {
    match conversa::linhas_com_lista(&m.texto) {
        None => vec![(String::new(), m.texto.clone())],
        Some(linhas) => linhas
            .into_iter()
            .map(|l| match l {
                Linha::Texto(texto) => (String::new(), texto),
                Linha::Item {
                    nivel,
                    marcador,
                    texto,
                } => (format!("{}{marcador} ", "  ".repeat(nivel)), texto),
            })
            .collect(),
    }
}

/// Os dois pontos na ordem da conversa. `None` se algum já não está nela, ou se não há nada entre eles.
fn em_ordem(mensagens: &[Mensagem], (a, b): (Ponto, Ponto)) -> Option<(Ponto, Ponto)> {
    let lugar = |p: Ponto| {
        let i = mensagens.iter().position(|m| m.id == p.mensagem)?;
        Some((i, p.linha, p.letra))
    };
    let (la, lb) = (lugar(a)?, lugar(b)?);
    match la.cmp(&lb) {
        std::cmp::Ordering::Less => Some((a, b)),
        std::cmp::Ordering::Equal => None,
        std::cmp::Ordering::Greater => Some((b, a)),
    }
}

/// As letras marcadas de uma linha, entre dois pontos já em ordem.
fn da_linha(
    mensagens: &[Mensagem],
    (de, ate): (Ponto, Ponto),
    m: i64,
    linha: usize,
    tamanho: usize,
) -> Option<Range<usize>> {
    let lugar = |id: i64| mensagens.iter().position(|m| m.id == id);
    let aqui = (lugar(m)?, linha);
    let (primeira, ultima) = (
        (lugar(de.mensagem)?, de.linha),
        (lugar(ate.mensagem)?, ate.linha),
    );
    if aqui < primeira || aqui > ultima {
        return None;
    }
    let comeco = if aqui == primeira { de.letra } else { 0 };
    let fim = if aqui == ultima { ate.letra } else { tamanho };
    (comeco < fim).then(|| comeco.min(tamanho)..fim.min(tamanho))
}

fn texto_marcado(mensagens: &[Mensagem], marcado: (Ponto, Ponto)) -> Option<String> {
    let marcado = em_ordem(mensagens, marcado)?;
    let mut copia = Vec::new();
    for m in mensagens.iter().filter(|m| !m.texto.is_empty()) {
        for (i, (marcador, texto)) in linhas(m).into_iter().enumerate() {
            match da_linha(mensagens, marcado, m.id, i, texto.len()) {
                Some(f) if f.start == 0 => copia.push(format!("{marcador}{}", &texto[f])),
                Some(f) => copia.push(texto[f].to_owned()),
                None => {}
            }
        }
    }
    (!copia.is_empty()).then(|| copia.join("\n"))
}

impl Selecao {
    pub(super) fn esquecer(&mut self) {
        self.marcado = None;
        self.arrastando = false;
    }

    /// Chamado antes de cada desenho: os pedaços se apresentam de novo.
    pub(super) fn redesenhar(&self) {
        self.na_tela.borrow_mut().clear();
    }

    pub(super) fn texto(&self, mensagens: &[Mensagem]) -> Option<String> {
        texto_marcado(mensagens, self.marcado?)
    }

    /// A letra mais perto do mouse, e o pedaço em que ela está.
    fn perto<T>(&self, mouse: Point<Pixels>, e: impl FnOnce(&Trecho, usize) -> T) -> Option<T> {
        let na_tela = self.na_tela.borrow();
        let longe = |t: &&Trecho| {
            let (cima, baixo) = (t.onde.top(), t.onde.bottom());
            if mouse.y < cima {
                cima - mouse.y
            } else {
                (mouse.y - baixo).max(px(0.))
            }
        };
        let trecho = na_tela.iter().min_by(|a, b| longe(a).cmp(&longe(b)))?;
        let letra = if mouse.y < trecho.onde.top() {
            0
        } else if mouse.y > trecho.onde.bottom() {
            trecho.texto.len()
        } else {
            let (Ok(i) | Err(i)) = trecho.forma.index_for_position(mouse);
            i.min(trecho.texto.len())
        };
        Some(e(trecho, letra))
    }
}

impl Chat {
    pub(super) fn texto_da_mensagem(&self, m: &Mensagem) -> Div {
        let corpo = div()
            .cursor_text()
            .text_color(rgb(tema::TEXTO))
            .line_height(px(21.75));
        if conversa::linhas_com_lista(&m.texto).is_none() {
            return corpo.child(self.trecho(m.id, 0, &m.texto));
        }
        corpo.children(
            linhas(m)
                .into_iter()
                .enumerate()
                .map(|(i, (marcador, texto))| {
                    let recuo = marcador.len() - marcador.trim_start().len();
                    let marcador = marcador.trim_start().to_owned();
                    let item = !marcador.is_empty();
                    div()
                        .flex()
                        .min_h(px(21.75))
                        .pl(px(recuo as f32 / 2. * 19.5))
                        .when(item, |d| {
                            d.child(div().flex_none().min_w(px(19.5)).child(marcador))
                        })
                        .child(div().flex_1().min_w_0().child(self.trecho(m.id, i, &texto)))
                }),
        )
    }

    /// Um pedaço de texto com os endereços clicáveis, que abrem no navegador de sempre, e com a parte
    /// marcada pintada.
    fn trecho(&self, mensagem: i64, linha: usize, texto: &str) -> Div {
        let achados = links(texto);
        let de_link = HighlightStyle {
            color: Some(rgb(tema::ACENTO_TEXTO).into()),
            underline: Some(UnderlineStyle {
                thickness: px(1.),
                color: Some(rgba(0xff8a7a66).into()),
                wavy: false,
            }),
            ..Default::default()
        };
        let de_marcado = HighlightStyle {
            background_color: Some(rgba(0xff8a7a55).into()),
            ..Default::default()
        };
        let marcado = self
            .selecao
            .marcado
            .and_then(|m| em_ordem(&self.mensagens, m))
            .and_then(|m| da_linha(&self.mensagens, m, mensagem, linha, texto.len()));
        let realces = combine_highlights(
            achados.iter().map(|l| (l.onde.clone(), de_link)),
            marcado.map(|f| (f, de_marcado)),
        );
        let texto = SharedString::from(texto.to_owned());
        let desenho = StyledText::new(texto.clone()).with_highlights(realces);
        let forma = desenho.layout().clone();
        let na_tela = self.selecao.na_tela.clone();
        let faixas: Vec<_> = achados.iter().map(|l| l.onde.clone()).collect();
        let moveu = self.selecao.moveu.clone();
        let id = SharedString::from(format!("texto {mensagem} {linha}"));
        div()
            .relative()
            .child(if faixas.is_empty() {
                desenho.into_any_element()
            } else {
                InteractiveText::new(id, desenho)
                    .on_click(faixas, move |i, _, cx: &mut App| {
                        if !moveu.get() {
                            cx.open_url(&achados[i].href);
                        }
                    })
                    .into_any_element()
            })
            .child(
                canvas(
                    move |onde, _, _| {
                        na_tela.borrow_mut().push(Trecho {
                            mensagem,
                            linha,
                            onde,
                            texto,
                            forma,
                        });
                    },
                    |_, (), _, _| {},
                )
                .absolute()
                .inset_0(),
            )
    }

    /// Põe o marcar com o mouse em volta da lista de mensagens.
    pub(super) fn que_marca(&self, d: Div, cx: &Context<Self>) -> Div {
        d.on_mouse_down(MouseButton::Left, cx.listener(Self::comecou_a_marcar))
            .on_mouse_move(cx.listener(Self::andou_marcando))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.selecao.arrastando = false),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.selecao.arrastando = false),
            )
    }

    fn comecou_a_marcar(
        &mut self,
        e: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tinha = self.selecao.texto(&self.mensagens).is_some();
        self.selecao.moveu.set(false);
        let achado = self.selecao.perto(e.position, |t, letra| {
            let ponto = |letra| Ponto {
                mensagem: t.mensagem,
                linha: t.linha,
                letra,
            };
            match e.click_count {
                2 => {
                    let palavra = palavra_em(&t.texto, letra);
                    (ponto(palavra.start), ponto(palavra.end))
                }
                3.. => (ponto(0), ponto(t.texto.len())),
                _ => (ponto(letra), ponto(letra)),
            }
        });
        self.selecao.marcado = match (achado, self.selecao.marcado) {
            (Some((_, ate)), Some((de, _))) if e.modifiers.shift && e.click_count == 1 => {
                Some((de, ate))
            }
            (achado, _) => achado,
        };
        self.selecao.arrastando = e.click_count == 1 && self.selecao.marcado.is_some();
        if e.click_count > 1 {
            self.agora_o_marcado_e_daqui(window, cx);
        }
        if tinha || e.click_count > 1 {
            cx.notify();
        }
    }

    fn andou_marcando(&mut self, e: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.selecao.arrastando {
            return;
        }
        if e.pressed_button != Some(MouseButton::Left) {
            self.selecao.arrastando = false;
            return;
        }
        // Perto da beirada, a conversa rola junto.
        let area = self.lista.viewport_bounds();
        if e.position.y < area.top() + px(16.) {
            self.lista.scroll_by(px(-24.));
        } else if e.position.y > area.bottom() - px(16.) {
            self.lista.scroll_by(px(24.));
        }
        let ate = self.selecao.perto(e.position, |t, letra| Ponto {
            mensagem: t.mensagem,
            linha: t.linha,
            letra,
        });
        let (Some(ate), Some((de, antes))) = (ate, self.selecao.marcado) else {
            return;
        };
        if ate != antes {
            if !self.selecao.moveu.replace(true) {
                self.agora_o_marcado_e_daqui(window, cx);
            }
            self.selecao.marcado = Some((de, ate));
            cx.notify();
        }
    }

    /// O Ctrl+C vale para o que se marcou por último, e quem o recebe é o campo de escrever.
    fn agora_o_marcado_e_daqui(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.campo.update(cx, |c, cx| c.desmarcar(cx));
        let foco = self.campo.focus_handle(cx);
        foco.focus(window, cx);
    }

    /// O Ctrl+C que o campo não quis, por não ter nada marcado nele.
    pub(super) fn copiar_o_marcado(
        &mut self,
        _: &crate::campo::Copiar,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match self.selecao.texto(&self.mensagens) {
            Some(texto) => cx.write_to_clipboard(ClipboardItem::new_string(texto)),
            None => cx.propagate(),
        }
    }
}

fn palavra_em(texto: &str, letra: usize) -> Range<usize> {
    texto
        .split_word_bound_indices()
        .map(|(i, p)| i..i + p.len())
        .find(|f| letra < f.end)
        .unwrap_or(letra..letra)
}

#[cfg(test)]
mod testes {
    use super::*;

    fn fala(id: i64, texto: &str) -> Mensagem {
        Mensagem {
            id,
            texto: texto.into(),
            ..Default::default()
        }
    }

    const fn em(mensagem: i64, linha: usize, letra: usize) -> Ponto {
        Ponto {
            mensagem,
            linha,
            letra,
        }
    }

    #[test]
    fn copia_o_pedaco_em_qualquer_direcao() {
        let m = [fala(1, "boa noite"), fala(7, "oi"), fala(8, "até já")];
        let copia = |a, b| texto_marcado(&m, (a, b));
        assert_eq!(copia(em(1, 0, 4), em(1, 0, 9)).unwrap(), "noite");
        assert_eq!(copia(em(8, 0, 4), em(1, 0, 4)).unwrap(), "noite\noi\naté");
        assert_eq!(copia(em(1, 0, 4), em(1, 0, 4)), None);
        // A mensagem em que a marca começou foi apagada.
        assert_eq!(copia(em(2, 0, 0), em(1, 0, 4)), None);
    }

    #[test]
    fn a_lista_vai_com_os_marcadores() {
        let m = [fala(1, "compras:\n- pão\n  - de queijo\n- café")];
        let copia = |a, b| texto_marcado(&m, (a, b)).unwrap();
        assert_eq!(
            copia(em(1, 0, 0), em(1, 3, 5)),
            "compras:\n• pão\n  ◦ de queijo\n• café"
        );
        assert_eq!(copia(em(1, 1, 1), em(1, 2, 2)), "ão\n  ◦ de");
    }

    #[test]
    fn dois_cliques_marcam_a_palavra() {
        assert_eq!(palavra_em("boa noite, Ana", 5), 4..9);
        assert_eq!(palavra_em("boa", 3), 3..3);
    }
}
