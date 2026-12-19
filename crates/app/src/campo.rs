//! O campo de texto de uma linha. O GPUI não traz um pronto: este nasceu do exemplo `input.rs`
//! dele (Apache 2.0), com a parte de senha.

use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, ElementId, ElementInputHandler, Entity,
    EntityInputHandler, EventEmitter, FocusHandle, Focusable, GlobalElementId, InspectorElementId,
    KeyBinding, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PaintQuad,
    Pixels, Point, ShapedLine, SharedString, Style, TextAlign, TextRun, UTF16Selection,
    UnderlineStyle, Window, actions, div, fill, point, prelude::*, px, relative, rgb, rgba, size,
};
use nucleo::tema;
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

actions!(
    campo,
    [
        Apagar,
        ApagarAdiante,
        Esquerda,
        Direita,
        MarcarEsquerda,
        MarcarDireita,
        MarcarTudo,
        Inicio,
        Fim,
        Colar,
        Recortar,
        Copiar,
        Confirmar
    ]
);

/// O Enter dentro do campo.
pub struct Confirmou;

const BOLINHA: &str = "•";

pub struct Campo {
    foco: FocusHandle,
    texto: SharedString,
    dica: SharedString,
    senha: bool,
    marcado: Range<usize>,
    ao_contrario: bool,
    compondo: Option<Range<usize>>,
    linha: Option<ShapedLine>,
    area: Option<Bounds<Pixels>>,
    arrastando: bool,
}

/// Cmd no Mac, Ctrl no resto.
macro_rules! atalho {
    ($tecla:literal) => {
        if cfg!(target_os = "macos") {
            concat!("cmd-", $tecla)
        } else {
            concat!("ctrl-", $tecla)
        }
    };
}

pub fn teclas() -> impl IntoIterator<Item = KeyBinding> {
    let aqui = Some("Campo");
    [
        KeyBinding::new("backspace", Apagar, aqui),
        KeyBinding::new("delete", ApagarAdiante, aqui),
        KeyBinding::new("left", Esquerda, aqui),
        KeyBinding::new("right", Direita, aqui),
        KeyBinding::new("shift-left", MarcarEsquerda, aqui),
        KeyBinding::new("shift-right", MarcarDireita, aqui),
        KeyBinding::new(atalho!("a"), MarcarTudo, aqui),
        KeyBinding::new(atalho!("v"), Colar, aqui),
        KeyBinding::new(atalho!("c"), Copiar, aqui),
        KeyBinding::new(atalho!("x"), Recortar, aqui),
        KeyBinding::new("home", Inicio, aqui),
        KeyBinding::new("end", Fim, aqui),
        KeyBinding::new("enter", Confirmar, aqui),
    ]
}

impl EventEmitter<Confirmou> for Campo {}

impl Campo {
    pub fn novo(dica: &'static str, senha: bool, cx: &mut Context<Self>) -> Self {
        Self {
            foco: cx.focus_handle().tab_stop(true),
            texto: SharedString::default(),
            dica: dica.into(),
            senha,
            marcado: 0..0,
            ao_contrario: false,
            compondo: None,
            linha: None,
            area: None,
            arrastando: false,
        }
    }

    pub fn texto(&self) -> &str {
        &self.texto
    }

    pub fn por(&mut self, texto: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.texto = texto.into();
        self.marcado = self.texto.len()..self.texto.len();
        self.ao_contrario = false;
        self.compondo = None;
        cx.notify();
    }

    /// O que aparece na tela: numa senha, uma bolinha por letra.
    fn exibido(&self) -> SharedString {
        if self.senha {
            BOLINHA.repeat(self.texto.graphemes(true).count()).into()
        } else {
            self.texto.clone()
        }
    }

    fn para_exibido(&self, posicao: usize) -> usize {
        if self.senha {
            self.texto[..posicao].graphemes(true).count() * BOLINHA.len()
        } else {
            posicao
        }
    }

    fn do_exibido(&self, posicao: usize) -> usize {
        if self.senha {
            self.texto
                .grapheme_indices(true)
                .nth(posicao / BOLINHA.len())
                .map_or(self.texto.len(), |(i, _)| i)
        } else {
            posicao
        }
    }

    fn cursor(&self) -> usize {
        if self.ao_contrario {
            self.marcado.start
        } else {
            self.marcado.end
        }
    }

    fn ir(&mut self, posicao: usize, window: &Window, cx: &mut Context<Self>) {
        self.marcado = posicao..posicao;
        self.ao_contrario = false;
        window.notify_text_selection_changed(&self.foco);
        cx.notify();
    }

    fn marcar_ate(&mut self, posicao: usize, window: &Window, cx: &mut Context<Self>) {
        if self.ao_contrario {
            self.marcado.start = posicao;
        } else {
            self.marcado.end = posicao;
        }
        if self.marcado.end < self.marcado.start {
            self.ao_contrario = !self.ao_contrario;
            self.marcado = self.marcado.end..self.marcado.start;
        }
        window.notify_text_selection_changed(&self.foco);
        cx.notify();
    }

    fn antes(&self, posicao: usize) -> usize {
        self.texto[..posicao]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(i, _)| i)
    }

    fn depois(&self, posicao: usize) -> usize {
        self.texto[posicao..]
            .graphemes(true)
            .next()
            .map_or(self.texto.len(), |g| posicao + g.len())
    }

    fn apagar(&mut self, _: &Apagar, window: &mut Window, cx: &mut Context<Self>) {
        if self.marcado.is_empty() {
            self.marcar_ate(self.antes(self.cursor()), window, cx);
        }
        self.replace_text_in_range(None, "", window, cx);
    }

    fn apagar_adiante(&mut self, _: &ApagarAdiante, window: &mut Window, cx: &mut Context<Self>) {
        if self.marcado.is_empty() {
            self.marcar_ate(self.depois(self.cursor()), window, cx);
        }
        self.replace_text_in_range(None, "", window, cx);
    }

    fn esquerda(&mut self, _: &Esquerda, window: &mut Window, cx: &mut Context<Self>) {
        let alvo = if self.marcado.is_empty() {
            self.antes(self.cursor())
        } else {
            self.marcado.start
        };
        self.ir(alvo, window, cx);
    }

    fn direita(&mut self, _: &Direita, window: &mut Window, cx: &mut Context<Self>) {
        let alvo = if self.marcado.is_empty() {
            self.depois(self.cursor())
        } else {
            self.marcado.end
        };
        self.ir(alvo, window, cx);
    }

    fn marcar_esquerda(&mut self, _: &MarcarEsquerda, window: &mut Window, cx: &mut Context<Self>) {
        self.marcar_ate(self.antes(self.cursor()), window, cx);
    }

    fn marcar_direita(&mut self, _: &MarcarDireita, window: &mut Window, cx: &mut Context<Self>) {
        self.marcar_ate(self.depois(self.cursor()), window, cx);
    }

    fn marcar_tudo(&mut self, _: &MarcarTudo, window: &mut Window, cx: &mut Context<Self>) {
        self.ir(0, window, cx);
        self.marcar_ate(self.texto.len(), window, cx);
    }

    fn inicio(&mut self, _: &Inicio, window: &mut Window, cx: &mut Context<Self>) {
        self.ir(0, window, cx);
    }

    fn fim(&mut self, _: &Fim, window: &mut Window, cx: &mut Context<Self>) {
        self.ir(self.texto.len(), window, cx);
    }

    fn colar(&mut self, _: &Colar, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(texto) = cx.read_from_clipboard().and_then(|i| i.text()) {
            self.replace_text_in_range(None, &texto.replace(['\r', '\n'], ""), window, cx);
        }
    }

    /// Senha não vai para a área de transferência.
    fn copiar(&mut self, _: &Copiar, _: &mut Window, cx: &mut Context<Self>) {
        if !self.senha && !self.marcado.is_empty() {
            let pedaco = self.texto[self.marcado.clone()].to_owned();
            cx.write_to_clipboard(ClipboardItem::new_string(pedaco));
        }
    }

    fn recortar(&mut self, _: &Recortar, window: &mut Window, cx: &mut Context<Self>) {
        if !self.senha && !self.marcado.is_empty() {
            self.copiar(&Copiar, window, cx);
            self.replace_text_in_range(None, "", window, cx);
        }
    }

    fn confirmar(&mut self, _: &Confirmar, _: &mut Window, cx: &mut Context<Self>) {
        cx.emit(Confirmou);
    }

    fn apertou(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.arrastando = true;
        let posicao = self.posicao_do_mouse(e.position);
        if e.modifiers.shift {
            self.marcar_ate(posicao, window, cx);
        } else {
            self.ir(posicao, window, cx);
        }
    }

    fn soltou(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.arrastando = false;
    }

    fn arrastou(&mut self, e: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.arrastando {
            self.marcar_ate(self.posicao_do_mouse(e.position), window, cx);
        }
    }

    fn posicao_do_mouse(&self, mouse: Point<Pixels>) -> usize {
        match (&self.area, &self.linha) {
            (Some(area), Some(linha)) if !self.texto.is_empty() => {
                self.do_exibido(linha.closest_index_for_x(mouse.x - area.left()))
            }
            _ => 0,
        }
    }

    fn do_utf16(&self, posicao: usize) -> usize {
        let mut contados = 0;
        for (i, c) in self.texto.char_indices() {
            if contados >= posicao {
                return i;
            }
            contados += c.len_utf16();
        }
        self.texto.len()
    }

    fn para_utf16(&self, posicao: usize) -> usize {
        self.texto[..posicao].encode_utf16().count()
    }

    fn faixa_do_utf16(&self, f: &Range<usize>) -> Range<usize> {
        self.do_utf16(f.start)..self.do_utf16(f.end)
    }

    fn faixa_para_utf16(&self, f: &Range<usize>) -> Range<usize> {
        self.para_utf16(f.start)..self.para_utf16(f.end)
    }

    /// Troca o pedaço e devolve onde o texto novo começou.
    fn trocar(&mut self, onde: Option<Range<usize>>, novo: &str) -> usize {
        let onde = onde
            .map(|f| self.faixa_do_utf16(&f))
            .or_else(|| self.compondo.clone())
            .unwrap_or_else(|| self.marcado.clone());
        self.texto = format!(
            "{}{novo}{}",
            &self.texto[..onde.start],
            &self.texto[onde.end..]
        )
        .into();
        self.ao_contrario = false;
        onde.start
    }
}

impl EntityInputHandler for Campo {
    fn text_for_range(
        &mut self,
        faixa: Range<usize>,
        de_verdade: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let faixa = self.faixa_do_utf16(&faixa);
        de_verdade.replace(self.faixa_para_utf16(&faixa));
        // Quem pergunta é o sistema (corretor, leitor de tela): a senha sai em bolinhas.
        Some(if self.senha {
            BOLINHA.repeat(self.texto[faixa].encode_utf16().count())
        } else {
            self.texto[faixa].to_owned()
        })
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.faixa_para_utf16(&self.marcado),
            reversed: self.ao_contrario,
        })
    }

    fn set_selected_text_range(
        &mut self,
        faixa: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.marcado = self.faixa_do_utf16(&faixa);
        self.ao_contrario = false;
        window.notify_text_selection_changed(&self.foco);
        cx.notify();
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.texto.encode_utf16().count())
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.compondo.as_ref().map(|f| self.faixa_para_utf16(f))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.compondo = None;
        window.notify_text_input_changed(&self.foco);
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        faixa: Option<Range<usize>>,
        novo: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let fim = self.trocar(faixa, novo) + novo.len();
        self.marcado = fim..fim;
        self.compondo = None;
        window.notify_text_input_changed(&self.foco);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        faixa: Option<Range<usize>>,
        novo: &str,
        marcar: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let inicio = self.trocar(faixa, novo);
        let fim = inicio + novo.len();
        self.compondo = (!novo.is_empty()).then_some(inicio..fim);
        let base = self.para_utf16(inicio);
        self.marcado = marcar.map_or(fim..fim, |m| {
            let teto = novo.encode_utf16().count();
            self.faixa_do_utf16(&(base + m.start.min(teto)..base + m.end.min(teto)))
        });
        window.notify_text_input_changed(&self.foco);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        faixa: Range<usize>,
        area: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let faixa = self.faixa_do_utf16(&faixa);
        let linha = self.linha.as_ref()?;
        let x = |p| area.left() + linha.x_for_index(self.para_exibido(p));
        Some(Bounds::from_corners(
            point(x(faixa.start), area.top()),
            point(x(faixa.end), area.bottom()),
        ))
    }

    fn character_index_for_point(
        &mut self,
        ponto: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        self.area?.localize(&ponto)?;
        Some(self.para_utf16(self.posicao_do_mouse(ponto)))
    }
}

impl Focusable for Campo {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.foco.clone()
    }
}

impl Render for Campo {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let borda = if self.foco.is_focused(window) {
            tema::FOCO
        } else {
            tema::BORDA
        };
        div()
            .id("campo")
            .key_context("Campo")
            .track_focus(&self.foco)
            .cursor(CursorStyle::IBeam)
            .on_action(cx.listener(Self::apagar))
            .on_action(cx.listener(Self::apagar_adiante))
            .on_action(cx.listener(Self::esquerda))
            .on_action(cx.listener(Self::direita))
            .on_action(cx.listener(Self::marcar_esquerda))
            .on_action(cx.listener(Self::marcar_direita))
            .on_action(cx.listener(Self::marcar_tudo))
            .on_action(cx.listener(Self::inicio))
            .on_action(cx.listener(Self::fim))
            .on_action(cx.listener(Self::colar))
            .on_action(cx.listener(Self::copiar))
            .on_action(cx.listener(Self::recortar))
            .on_action(cx.listener(Self::confirmar))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::apertou))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::soltou))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::soltou))
            .on_mouse_move(cx.listener(Self::arrastou))
            .flex()
            .items_center()
            .w_full()
            .h(px(44.))
            .px(px(12.))
            .overflow_hidden()
            .rounded(px(10.))
            .border_1()
            .border_color(rgb(borda))
            .bg(rgb(tema::FUNDO))
            .text_size(px(15.))
            .line_height(px(22.))
            .text_color(rgb(tema::TEXTO_FORTE))
            .child(Linha(cx.entity()))
    }
}

struct Linha(Entity<Campo>);

struct Desenho {
    linha: ShapedLine,
    cursor: Option<PaintQuad>,
    marca: Option<PaintQuad>,
}

impl Element for Linha {
    type RequestLayoutState = ();
    type PrepaintState = Option<Desenho>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut estilo = Style::default();
        estilo.size.width = relative(1.).into();
        estilo.size.height = window.line_height().into();
        (window.request_layout(estilo, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        area: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Desenho> {
        let campo = self.0.read(cx);
        let estilo = window.text_style();
        let vazio = campo.texto.is_empty();
        let (texto, cor) = if vazio {
            (campo.dica.clone(), rgb(tema::TEXTO_APAGADO).into())
        } else {
            (campo.exibido(), estilo.color)
        };
        let trecho = |len, sublinhado| TextRun {
            len,
            font: estilo.font(),
            color: cor,
            background_color: None,
            underline: sublinhado,
            strikethrough: None,
        };
        let trechos = match campo.compondo.as_ref().filter(|_| !vazio) {
            Some(f) => {
                let (a, b) = (campo.para_exibido(f.start), campo.para_exibido(f.end));
                let risco = UnderlineStyle {
                    color: Some(cor),
                    thickness: px(1.),
                    wavy: false,
                };
                [
                    trecho(a, None),
                    trecho(b - a, Some(risco)),
                    trecho(texto.len() - b, None),
                ]
                .into_iter()
                .filter(|t| t.len > 0)
                .collect()
            }
            None => vec![trecho(texto.len(), None)],
        };
        let tamanho = estilo.font_size.to_pixels(window.rem_size());
        let linha = window
            .text_system()
            .shape_line(texto, tamanho, &trechos, None);
        let x = |p| {
            area.left()
                + if vazio {
                    px(0.)
                } else {
                    linha.x_for_index(campo.para_exibido(p))
                }
        };
        let marcado = campo.marcado.clone();
        let (marca, cursor) = if marcado.is_empty() {
            let traco = Bounds::new(
                point(x(campo.cursor()), area.top() + px(2.)),
                size(px(1.5), area.size.height - px(4.)),
            );
            (None, Some(fill(traco, rgb(tema::TEXTO_FORTE))))
        } else {
            let trecho = Bounds::from_corners(
                point(x(marcado.start), area.top()),
                point(x(marcado.end), area.bottom()),
            );
            (Some(fill(trecho, rgba(0xff8a7a55))), None)
        };
        Some(Desenho {
            linha,
            cursor,
            marca,
        })
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        area: Bounds<Pixels>,
        _: &mut (),
        desenho: &mut Option<Desenho>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let foco = self.0.read(cx).foco.clone();
        window.handle_input(&foco, ElementInputHandler::new(area, self.0.clone()), cx);
        let Some(desenho) = desenho.take() else {
            return;
        };
        if let Some(marca) = desenho.marca {
            window.paint_quad(marca);
        }
        let altura = window.line_height();
        // Só falha se a letra não existir na fonte; o campo continua valendo sem ela.
        let _ = desenho
            .linha
            .paint(area.origin, altura, TextAlign::Left, None, window, cx);
        if let Some(cursor) = desenho.cursor.filter(|_| foco.is_focused(window)) {
            window.paint_quad(cursor);
        }
        self.0.update(cx, |campo, _| {
            campo.linha = Some(desenho.linha);
            campo.area = Some(area);
        });
    }
}
