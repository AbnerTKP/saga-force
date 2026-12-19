//! O campo de texto, de uma linha ou de várias. O GPUI não traz um pronto: este nasceu do exemplo
//! `input.rs` dele (Apache 2.0), com senha, várias linhas, desfazer e palavras inteiras.

use crate::{
    computador,
    icones::{self, icone},
};
use gpui::{
    App, Bounds, ClipboardEntry, ClipboardItem, ContentMask, Context, CursorStyle, ElementId,
    ElementInputHandler, Entity, EntityInputHandler, EventEmitter, ExternalPaths, FocusHandle,
    Focusable, GlobalElementId, Image, InspectorElementId, KeyBinding, LayoutId, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, PaintQuad, Pixels, Point, ScrollEvent,
    SharedString, Style, TextAlign, TextRun, TextStyle, UTF16Selection, UnderlineStyle, Window,
    WrappedLine, actions, div, fill, point, prelude::*, px, relative, rgb, rgba, size,
};
use nucleo::{colagem::lista_colada, tema};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

actions!(
    campo,
    [
        Apagar,
        ApagarAdiante,
        ApagarPalavra,
        Esquerda,
        Direita,
        Cima,
        Baixo,
        PalavraEsquerda,
        PalavraDireita,
        MarcarEsquerda,
        MarcarDireita,
        MarcarCima,
        MarcarBaixo,
        MarcarPalavraEsquerda,
        MarcarPalavraDireita,
        MarcarInicio,
        MarcarFim,
        MarcarTudo,
        Inicio,
        Fim,
        Colar,
        Recortar,
        Copiar,
        Desfazer,
        Refazer,
        Quebrar,
        Confirmar
    ]
);

pub enum Evento {
    /// O Enter dentro do campo.
    Confirmou,
    Mudou,
    /// Colaram uma imagem ou arquivos, e não texto. Quem usa o campo decide o que fazer.
    ColouImagem(Image),
    ColouArquivos(ExternalPaths),
}

const BOLINHA: &str = "•";
/// Quantos passos o desfazer lembra.
const PASSADO: usize = 100;

#[derive(Clone, Copy, PartialEq)]
enum Tipo {
    Linha,
    Senha,
    /// Cresce até esta altura, e daí em diante rola.
    Varias(f32),
}

pub struct Campo {
    foco: FocusHandle,
    tipo: Tipo,
    texto: SharedString,
    dica: SharedString,
    /// Em letras.
    limite: Option<usize>,
    /// Arruma o que se digita ou cola: o código do convite só aceita letra e número.
    filtro: Option<fn(&str) -> String>,
    /// A altura da caixa. Sem ela, quem o usa desenha a sua.
    caixa: Option<f32>,
    /// A lupa na frente.
    lupa: bool,
    parado: bool,
    marcado: Range<usize>,
    ao_contrario: bool,
    compondo: Option<Range<usize>>,
    linhas: Vec<Pedaco>,
    area: Option<Bounds<Pixels>>,
    altura: Pixels,
    rola: Point<Pixels>,
    /// Na próxima pintura, traz o cursor para dentro do que se vê.
    seguir: bool,
    arrastando: bool,
    passado: Vec<(SharedString, usize)>,
    futuro: Vec<(SharedString, usize)>,
}

/// Uma linha do texto (até o Enter), já quebrada na largura do campo.
struct Pedaco {
    /// Onde ela começa no texto exibido.
    comeco: usize,
    topo: Pixels,
    forma: WrappedLine,
}

impl Pedaco {
    /// O começo e o fim de cada linha que se vê, contados dentro do pedaço.
    fn fileiras(&self) -> Vec<Range<usize>> {
        let mut cortes: Vec<usize> = self
            .forma
            .wrap_boundaries()
            .iter()
            .map(|b| self.forma.runs()[b.run_ix].glyphs[b.glyph_ix].index)
            .collect();
        cortes.push(self.forma.len());
        let mut antes = 0;
        cortes
            .into_iter()
            .map(|fim| std::mem::replace(&mut antes, fim)..fim)
            .collect()
    }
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

/// A palavra se pula com Alt no Mac e com Ctrl no resto.
macro_rules! palavra {
    ($tecla:literal) => {
        if cfg!(target_os = "macos") {
            concat!("alt-", $tecla)
        } else {
            concat!("ctrl-", $tecla)
        }
    };
}

pub fn teclas() -> impl IntoIterator<Item = KeyBinding> {
    let aqui = Some("Campo");
    [
        KeyBinding::new("backspace", Apagar, aqui),
        KeyBinding::new("shift-backspace", Apagar, aqui),
        KeyBinding::new("delete", ApagarAdiante, aqui),
        KeyBinding::new(palavra!("backspace"), ApagarPalavra, aqui),
        KeyBinding::new("left", Esquerda, aqui),
        KeyBinding::new("right", Direita, aqui),
        KeyBinding::new("up", Cima, aqui),
        KeyBinding::new("down", Baixo, aqui),
        KeyBinding::new(palavra!("left"), PalavraEsquerda, aqui),
        KeyBinding::new(palavra!("right"), PalavraDireita, aqui),
        KeyBinding::new("shift-left", MarcarEsquerda, aqui),
        KeyBinding::new("shift-right", MarcarDireita, aqui),
        KeyBinding::new("shift-up", MarcarCima, aqui),
        KeyBinding::new("shift-down", MarcarBaixo, aqui),
        KeyBinding::new(palavra!("shift-left"), MarcarPalavraEsquerda, aqui),
        KeyBinding::new(palavra!("shift-right"), MarcarPalavraDireita, aqui),
        KeyBinding::new("shift-home", MarcarInicio, aqui),
        KeyBinding::new("shift-end", MarcarFim, aqui),
        KeyBinding::new(atalho!("a"), MarcarTudo, aqui),
        KeyBinding::new(atalho!("v"), Colar, aqui),
        KeyBinding::new(atalho!("c"), Copiar, aqui),
        KeyBinding::new(atalho!("x"), Recortar, aqui),
        KeyBinding::new(atalho!("z"), Desfazer, aqui),
        KeyBinding::new(atalho!("shift-z"), Refazer, aqui),
        KeyBinding::new(atalho!("y"), Refazer, aqui),
        KeyBinding::new("home", Inicio, aqui),
        KeyBinding::new("end", Fim, aqui),
        KeyBinding::new("enter", Confirmar, aqui),
        KeyBinding::new("shift-enter", Quebrar, aqui),
    ]
}

impl EventEmitter<Evento> for Campo {}

impl Campo {
    pub fn novo(dica: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        Self {
            foco: cx.focus_handle().tab_stop(true),
            tipo: Tipo::Linha,
            texto: SharedString::default(),
            dica: dica.into(),
            limite: None,
            filtro: None,
            caixa: Some(42.),
            lupa: false,
            parado: false,
            marcado: 0..0,
            ao_contrario: false,
            compondo: None,
            linhas: Vec::new(),
            area: None,
            altura: px(0.),
            rola: Point::default(),
            seguir: false,
            arrastando: false,
            passado: Vec::new(),
            futuro: Vec::new(),
        }
    }

    pub fn senha(mut self) -> Self {
        self.tipo = Tipo::Senha;
        self
    }

    /// Várias linhas, sem caixa. Enter confirma e Shift+Enter quebra.
    pub fn de_varias_linhas(mut self, altura_maxima: f32) -> Self {
        self.tipo = Tipo::Varias(altura_maxima);
        self.caixa = None;
        self
    }

    /// A caixa mais baixa, para ficar ao lado de um botão numa página.
    pub fn de_pagina(mut self) -> Self {
        self.caixa = Some(36.);
        self
    }

    pub fn de_busca(mut self) -> Self {
        self.lupa = true;
        self.de_pagina()
    }

    pub fn ate(mut self, letras: usize) -> Self {
        self.limite = Some(letras);
        self
    }

    pub fn com_filtro(mut self, filtro: fn(&str) -> String) -> Self {
        self.filtro = Some(filtro);
        self
    }

    pub fn com(mut self, texto: impl Into<SharedString>) -> Self {
        self.texto = texto.into();
        self.marcado = self.texto.len()..self.texto.len();
        self
    }

    pub fn texto(&self) -> &str {
        &self.texto
    }

    pub fn vazio(&self) -> bool {
        self.texto.trim().is_empty()
    }

    pub fn por(&mut self, texto: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.texto = texto.into();
        self.marcado = self.texto.len()..self.texto.len();
        self.ao_contrario = false;
        self.compondo = None;
        self.passado.clear();
        self.futuro.clear();
        self.seguir = true;
        cx.notify();
    }

    pub fn desmarcar(&mut self, cx: &mut Context<Self>) {
        let cursor = self.cursor();
        self.marcado = cursor..cursor;
        cx.notify();
    }

    pub fn dizer(&mut self, dica: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.dica = dica.into();
        cx.notify();
    }

    /// Troca o que se aceita, num campo que serve para duas coisas.
    pub fn limites(&mut self, letras: usize, filtro: fn(&str) -> String) {
        self.limite = Some(letras);
        self.filtro = Some(filtro);
    }

    /// Parado, mostra o texto mas não deixa mexer.
    pub fn parar(&mut self, parado: bool, cx: &mut Context<Self>) {
        self.parado = parado;
        cx.notify();
    }

    fn varias(&self) -> bool {
        matches!(self.tipo, Tipo::Varias(_))
    }

    /// O que aparece na tela: numa senha, uma bolinha por letra.
    fn exibido(&self) -> SharedString {
        if self.tipo == Tipo::Senha {
            BOLINHA.repeat(self.texto.graphemes(true).count()).into()
        } else {
            self.texto.clone()
        }
    }

    fn para_exibido(&self, posicao: usize) -> usize {
        if self.tipo == Tipo::Senha {
            self.texto[..posicao].graphemes(true).count() * BOLINHA.len()
        } else {
            posicao
        }
    }

    fn do_exibido(&self, posicao: usize) -> usize {
        if self.tipo == Tipo::Senha {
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
        self.seguir = true;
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
        self.seguir = true;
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

    /// O começo da palavra de trás. Numa senha, o começo dela: pular de palavra contaria o que
    /// está escrito.
    fn palavra_antes(&self, posicao: usize) -> usize {
        if self.tipo == Tipo::Senha {
            return 0;
        }
        self.texto[..posicao]
            .split_word_bound_indices()
            .rfind(|(_, p)| !p.trim().is_empty())
            .map_or(0, |(i, _)| i)
    }

    fn palavra_depois(&self, posicao: usize) -> usize {
        if self.tipo == Tipo::Senha {
            return self.texto.len();
        }
        self.texto[posicao..]
            .split_word_bound_indices()
            .find(|(_, p)| !p.trim().is_empty())
            .map_or(self.texto.len(), |(i, p)| posicao + i + p.len())
    }

    fn comeco_da_linha(&self, posicao: usize) -> usize {
        self.texto[..posicao].rfind('\n').map_or(0, |i| i + 1)
    }

    fn fim_da_linha(&self, posicao: usize) -> usize {
        self.texto[posicao..]
            .find('\n')
            .map_or(self.texto.len(), |i| posicao + i)
    }

    fn apagar(&mut self, _: &Apagar, window: &mut Window, cx: &mut Context<Self>) {
        self.apagar_ate(Self::antes, window, cx);
    }

    fn apagar_adiante(&mut self, _: &ApagarAdiante, window: &mut Window, cx: &mut Context<Self>) {
        self.apagar_ate(Self::depois, window, cx);
    }

    fn apagar_palavra(&mut self, _: &ApagarPalavra, window: &mut Window, cx: &mut Context<Self>) {
        self.apagar_ate(Self::palavra_antes, window, cx);
    }

    fn apagar_ate(
        &mut self,
        ate: fn(&Self, usize) -> usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.marcado.is_empty() {
            self.marcar_ate(ate(self, self.cursor()), window, cx);
        }
        if !self.marcado.is_empty() {
            self.replace_text_in_range(None, "", window, cx);
        }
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

    /// Para onde o cursor vai subindo ou descendo fileiras. `None` num campo de uma linha.
    fn vizinha(&self, fileiras: f32) -> Option<usize> {
        if !self.varias() {
            return None;
        }
        let onde = self.ponto(self.cursor())?;
        let y = onde.y + self.altura * (fileiras + 0.5);
        Some(if y < px(0.) {
            0
        } else if y > self.altura_toda() {
            self.texto.len()
        } else {
            self.no_ponto(point(onde.x, y))
        })
    }

    fn cima(&mut self, _: &Cima, window: &mut Window, cx: &mut Context<Self>) {
        match self.vizinha(-1.) {
            Some(alvo) => self.ir(alvo, window, cx),
            None => cx.propagate(),
        }
    }

    fn baixo(&mut self, _: &Baixo, window: &mut Window, cx: &mut Context<Self>) {
        match self.vizinha(1.) {
            Some(alvo) => self.ir(alvo, window, cx),
            None => cx.propagate(),
        }
    }

    fn marcar_cima(&mut self, _: &MarcarCima, window: &mut Window, cx: &mut Context<Self>) {
        self.marcar_ate(self.vizinha(-1.).unwrap_or(0), window, cx);
    }

    fn marcar_baixo(&mut self, _: &MarcarBaixo, window: &mut Window, cx: &mut Context<Self>) {
        let alvo = self.vizinha(1.).unwrap_or(self.texto.len());
        self.marcar_ate(alvo, window, cx);
    }

    fn palavra_esquerda(&mut self, _: &PalavraEsquerda, w: &mut Window, cx: &mut Context<Self>) {
        self.ir(self.palavra_antes(self.cursor()), w, cx);
    }

    fn palavra_direita(&mut self, _: &PalavraDireita, w: &mut Window, cx: &mut Context<Self>) {
        self.ir(self.palavra_depois(self.cursor()), w, cx);
    }

    fn marcar_palavra_esquerda(
        &mut self,
        _: &MarcarPalavraEsquerda,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.marcar_ate(self.palavra_antes(self.cursor()), window, cx);
    }

    fn marcar_palavra_direita(
        &mut self,
        _: &MarcarPalavraDireita,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.marcar_ate(self.palavra_depois(self.cursor()), window, cx);
    }

    fn marcar_esquerda(&mut self, _: &MarcarEsquerda, window: &mut Window, cx: &mut Context<Self>) {
        self.marcar_ate(self.antes(self.cursor()), window, cx);
    }

    fn marcar_direita(&mut self, _: &MarcarDireita, window: &mut Window, cx: &mut Context<Self>) {
        self.marcar_ate(self.depois(self.cursor()), window, cx);
    }

    fn marcar_inicio(&mut self, _: &MarcarInicio, window: &mut Window, cx: &mut Context<Self>) {
        self.marcar_ate(self.comeco_da_linha(self.cursor()), window, cx);
    }

    fn marcar_fim(&mut self, _: &MarcarFim, window: &mut Window, cx: &mut Context<Self>) {
        self.marcar_ate(self.fim_da_linha(self.cursor()), window, cx);
    }

    fn marcar_tudo(&mut self, _: &MarcarTudo, window: &mut Window, cx: &mut Context<Self>) {
        self.ir(0, window, cx);
        self.marcar_ate(self.texto.len(), window, cx);
    }

    fn inicio(&mut self, _: &Inicio, window: &mut Window, cx: &mut Context<Self>) {
        self.ir(self.comeco_da_linha(self.cursor()), window, cx);
    }

    fn fim(&mut self, _: &Fim, window: &mut Window, cx: &mut Context<Self>) {
        self.ir(self.fim_da_linha(self.cursor()), window, cx);
    }

    fn colar(&mut self, _: &Colar, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = cx.read_from_clipboard() else {
            return;
        };
        // Copiar uma imagem do navegador traz também o endereço dela em texto: o texto ganha.
        if let Some(texto) = item.text().filter(|t| !t.is_empty()) {
            let texto = self.lista_copiada().unwrap_or(texto);
            let texto = texto.replace("\r\n", "\n").replace('\r', "\n");
            self.replace_text_in_range(None, &texto, window, cx);
            return;
        }
        match item.into_entries().next() {
            Some(ClipboardEntry::Image(imagem)) => cx.emit(Evento::ColouImagem(imagem)),
            Some(ClipboardEntry::ExternalPaths(arquivos)) => {
                cx.emit(Evento::ColouArquivos(arquivos));
            }
            _ => {}
        }
    }

    /// A lista copiada de uma página, com os marcadores que o texto puro dela perdeu. Os testes usam
    /// uma área de transferência de mentira, e não a deste computador.
    fn lista_copiada(&self) -> Option<String> {
        let vale = self.varias() && !cfg!(test);
        lista_colada(&vale.then(computador::html_copiado).flatten()?)
    }

    /// Senha não vai para a área de transferência.
    fn copiar(&mut self, _: &Copiar, _: &mut Window, cx: &mut Context<Self>) {
        if self.tipo != Tipo::Senha && !self.marcado.is_empty() {
            let pedaco = self.texto[self.marcado.clone()].to_owned();
            cx.write_to_clipboard(ClipboardItem::new_string(pedaco));
        } else {
            // Nada marcado aqui: pode ser o texto de uma mensagem.
            cx.propagate();
        }
    }

    fn recortar(&mut self, _: &Recortar, window: &mut Window, cx: &mut Context<Self>) {
        if self.tipo != Tipo::Senha && !self.marcado.is_empty() {
            self.copiar(&Copiar, window, cx);
            self.replace_text_in_range(None, "", window, cx);
        }
    }

    fn desfazer(&mut self, _: &Desfazer, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(antes) = self.passado.pop() {
            self.futuro.push((self.texto.clone(), self.cursor()));
            self.voltar_a(antes, window, cx);
        }
    }

    fn refazer(&mut self, _: &Refazer, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(depois) = self.futuro.pop() {
            self.passado.push((self.texto.clone(), self.cursor()));
            self.voltar_a(depois, window, cx);
        }
    }

    fn voltar_a(
        &mut self,
        (texto, cursor): (SharedString, usize),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.texto = texto;
        self.compondo = None;
        window.notify_text_input_changed(&self.foco);
        self.ir(cursor, window, cx);
        cx.emit(Evento::Mudou);
    }

    /// Digitar letra por letra é um passo só, até a pessoa mudar de lugar ou de palavra.
    fn lembrar(&mut self, onde: usize, novo: &str) {
        let continua = novo.graphemes(true).count() == 1
            && !novo.trim().is_empty()
            && self.futuro.is_empty()
            && self.marcado.is_empty()
            && !self.passado.is_empty()
            && onde > 0
            && !self.texto[..onde].ends_with(char::is_whitespace);
        if !continua {
            self.passado.push((self.texto.clone(), self.cursor()));
            if self.passado.len() > PASSADO {
                self.passado.remove(0);
            }
        }
        self.futuro.clear();
    }

    fn quebrar(&mut self, _: &Quebrar, window: &mut Window, cx: &mut Context<Self>) {
        if self.varias() {
            self.replace_text_in_range(None, "\n", window, cx);
        } else {
            cx.emit(Evento::Confirmou);
        }
    }

    fn confirmar(&mut self, _: &Confirmar, _: &mut Window, cx: &mut Context<Self>) {
        cx.emit(Evento::Confirmou);
    }

    fn apertou(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.arrastando = e.click_count == 1;
        let posicao = self.posicao_do_mouse(e.position);
        match e.click_count {
            2 => {
                let fim = self.palavra_depois(self.palavra_antes(self.depois(posicao)));
                self.ir(self.palavra_antes(self.depois(posicao)), window, cx);
                self.marcar_ate(fim, window, cx);
            }
            3.. => {
                self.ir(self.comeco_da_linha(posicao), window, cx);
                self.marcar_ate(self.fim_da_linha(posicao), window, cx);
            }
            _ if e.modifiers.shift => self.marcar_ate(posicao, window, cx),
            _ => self.ir(posicao, window, cx),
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

    fn rolou(&mut self, e: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(area) = self.area.filter(|_| self.varias()) else {
            return;
        };
        let sobra = (self.altura_toda() - area.size.height).max(px(0.));
        let nova = (self.rola.y - e.delta.pixel_delta(self.altura).y).clamp(px(0.), sobra);
        if nova != self.rola.y {
            self.rola.y = nova;
            cx.stop_propagation();
            cx.notify();
        }
    }

    fn altura_toda(&self) -> Pixels {
        self.linhas
            .last()
            .map_or(self.altura, |l| l.topo + l.forma.size(self.altura).height)
    }

    /// Onde uma posição do texto cai, contado do canto do texto inteiro.
    fn ponto(&self, posicao: usize) -> Option<Point<Pixels>> {
        let posicao = self.para_exibido(posicao);
        let linha = self.linhas.iter().rfind(|l| l.comeco <= posicao)?;
        let dentro = linha
            .forma
            .position_for_index(posicao - linha.comeco, self.altura)?;
        Some(point(dentro.x, linha.topo + dentro.y))
    }

    /// A letra mais perto de um ponto do texto inteiro.
    fn no_ponto(&self, ponto: Point<Pixels>) -> usize {
        let y = ponto.y.clamp(px(0.), self.altura_toda() - px(1.));
        let Some(linha) = self.linhas.iter().rfind(|l| l.topo <= y) else {
            return 0;
        };
        let dentro = point(ponto.x, y - linha.topo);
        let (Ok(i) | Err(i)) = linha.forma.closest_index_for_position(dentro, self.altura);
        self.do_exibido(linha.comeco + i).min(self.texto.len())
    }

    fn posicao_do_mouse(&self, mouse: Point<Pixels>) -> usize {
        match self.area {
            Some(area) if !self.texto.is_empty() => self.no_ponto(mouse - area.origin + self.rola),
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

    /// O que cabe do texto novo neste campo.
    fn arrumado(&self, onde: &Range<usize>, novo: &str) -> String {
        let mut novo = match self.filtro {
            Some(filtro) => filtro(novo),
            None => novo.to_owned(),
        };
        if !self.varias() {
            novo = novo.replace('\n', " ");
        }
        if let Some(limite) = self.limite {
            let ficam = self.texto.chars().count() - self.texto[onde.clone()].chars().count();
            let cabem = limite.saturating_sub(ficam);
            if let Some((corte, _)) = novo.char_indices().nth(cabem) {
                novo.truncate(corte);
            }
        }
        novo
    }

    /// Troca o pedaço e devolve onde o texto novo ficou.
    fn trocar(&mut self, onde: Option<Range<usize>>, novo: &str) -> Range<usize> {
        let compondo = self.compondo.is_some();
        let onde = onde
            .map(|f| self.faixa_do_utf16(&f))
            .or_else(|| self.compondo.clone())
            .unwrap_or_else(|| self.marcado.clone());
        if self.parado {
            return onde.end..onde.end;
        }
        let novo = self.arrumado(&onde, novo);
        if !compondo {
            self.lembrar(onde.start, &novo);
        }
        self.texto = format!(
            "{}{novo}{}",
            &self.texto[..onde.start],
            &self.texto[onde.end..]
        )
        .into();
        self.ao_contrario = false;
        self.seguir = true;
        onde.start..onde.start + novo.len()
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
        Some(if self.tipo == Tipo::Senha {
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
        let posto = self.trocar(faixa, novo);
        self.marcado = posto.end..posto.end;
        self.compondo = None;
        window.notify_text_input_changed(&self.foco);
        cx.emit(Evento::Mudou);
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
        let posto = self.trocar(faixa, novo);
        self.compondo = (!posto.is_empty()).then_some(posto.clone());
        let base = self.para_utf16(posto.start);
        self.marcado = marcar.map_or(posto.end..posto.end, |m| {
            let teto = self.texto[posto.clone()].encode_utf16().count();
            self.faixa_do_utf16(&(base + m.start.min(teto)..base + m.end.min(teto)))
        });
        window.notify_text_input_changed(&self.foco);
        cx.emit(Evento::Mudou);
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
        let canto = area.origin - self.rola;
        let (a, b) = (self.ponto(faixa.start)?, self.ponto(faixa.end)?);
        let b = if b.y == a.y { b.x } else { a.x };
        Some(Bounds::from_corners(
            canto + a,
            canto + point(b, a.y + self.altura),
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
            .on_action(cx.listener(Self::apagar_palavra))
            .on_action(cx.listener(Self::esquerda))
            .on_action(cx.listener(Self::direita))
            .on_action(cx.listener(Self::cima))
            .on_action(cx.listener(Self::baixo))
            .on_action(cx.listener(Self::palavra_esquerda))
            .on_action(cx.listener(Self::palavra_direita))
            .on_action(cx.listener(Self::marcar_esquerda))
            .on_action(cx.listener(Self::marcar_direita))
            .on_action(cx.listener(Self::marcar_cima))
            .on_action(cx.listener(Self::marcar_baixo))
            .on_action(cx.listener(Self::marcar_palavra_esquerda))
            .on_action(cx.listener(Self::marcar_palavra_direita))
            .on_action(cx.listener(Self::marcar_inicio))
            .on_action(cx.listener(Self::marcar_fim))
            .on_action(cx.listener(Self::marcar_tudo))
            .on_action(cx.listener(Self::inicio))
            .on_action(cx.listener(Self::fim))
            .on_action(cx.listener(Self::colar))
            .on_action(cx.listener(Self::copiar))
            .on_action(cx.listener(Self::recortar))
            .on_action(cx.listener(Self::desfazer))
            .on_action(cx.listener(Self::refazer))
            .on_action(cx.listener(Self::quebrar))
            .on_action(cx.listener(Self::confirmar))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::apertou))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::soltou))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::soltou))
            .on_mouse_move(cx.listener(Self::arrastou))
            .on_scroll(cx.listener(Self::rolou))
            .flex()
            .items_center()
            .w_full()
            .min_w_0()
            .text_size(px(15.))
            .line_height(px(21.))
            .text_color(rgb(tema::TEXTO_FORTE))
            .when_some(self.caixa, |d, altura| {
                d.h(px(altura))
                    .px(px(12.))
                    .rounded(px(if altura < 40. { 8. } else { 10. }))
                    .border_1()
                    .border_color(rgb(borda))
                    .bg(rgb(tema::FUNDO))
                    .when(altura < 40., |d| d.text_size(px(14.)))
            })
            .when(self.lupa, |d| {
                let lupa = icone(icones::BUSCA, 16.).text_color(rgb(tema::TEXTO_APAGADO));
                d.pl(px(10.)).gap(px(8.)).child(lupa)
            })
            .child(Texto(cx.entity()))
    }
}

struct Texto(Entity<Campo>);

struct Desenho {
    cursor: Option<PaintQuad>,
    marcas: Vec<PaintQuad>,
}

impl Texto {
    /// Quebra o texto na largura dada. Sem largura, cada linha vai até onde for.
    fn formar(
        &self,
        estilo: &TextStyle,
        altura: Pixels,
        largura: Option<Pixels>,
        window: &Window,
        cx: &App,
    ) -> Vec<Pedaco> {
        let campo = self.0.read(cx);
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
                vec![
                    trecho(a, None),
                    trecho(b - a, Some(risco)),
                    trecho(texto.len() - b, None),
                ]
            }
            None => vec![trecho(texto.len(), None)],
        };
        let tamanho = estilo.font_size.to_pixels(window.rem_size());
        // Só falha se a letra não existir na fonte; o campo continua valendo sem ela.
        let formas = window
            .text_system()
            .shape_text(texto, tamanho, &trechos, largura, None)
            .unwrap_or_default();
        let (mut comeco, mut topo) = (0, px(0.));
        formas
            .into_iter()
            .map(|forma| {
                let pedaco = Pedaco {
                    comeco,
                    topo,
                    forma,
                };
                comeco += pedaco.forma.len() + 1;
                topo += pedaco.forma.size(altura).height;
                pedaco
            })
            .collect()
    }
}

impl Element for Texto {
    type RequestLayoutState = ();
    type PrepaintState = Desenho;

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
        let Tipo::Varias(teto) = self.0.read(cx).tipo else {
            estilo.size.height = window.line_height().into();
            return (window.request_layout(estilo, [], cx), ());
        };
        let este = Texto(self.0.clone());
        let letra = window.text_style();
        let altura = window.line_height();
        let id = window.request_measured_layout(estilo, move |sabida, espaco, window, cx| {
            let largura = sabida.width.unwrap_or(match espaco.width {
                gpui::AvailableSpace::Definite(l) => l,
                _ => px(400.),
            });
            let linhas = este.formar(&letra, altura, Some(largura), window, cx);
            let toda = linhas
                .last()
                .map_or(altura, |l| l.topo + l.forma.size(altura).height);
            size(largura, toda.clamp(altura, px(teto)))
        });
        (id, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        area: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Desenho {
        let altura = window.line_height();
        let largura = self.0.read(cx).varias().then_some(area.size.width);
        let linhas = self.formar(&window.text_style(), altura, largura, window, cx);
        self.0.update(cx, |campo, _| {
            campo.linhas = linhas;
            campo.area = Some(area);
            campo.altura = altura;
            let onde = if campo.texto.is_empty() {
                Point::default()
            } else {
                campo.ponto(campo.cursor()).unwrap_or_default()
            };
            if std::mem::take(&mut campo.seguir) {
                let (l, a) = (area.size.width - px(2.), area.size.height);
                campo.rola.x = campo.rola.x.clamp((onde.x - l).max(px(0.)), onde.x);
                campo.rola.y = campo
                    .rola
                    .y
                    .clamp((onde.y + altura - a).max(px(0.)), onde.y);
            }
            let sobra = (campo.altura_toda() - area.size.height).max(px(0.));
            campo.rola.y = campo.rola.y.min(sobra);
            let canto = area.origin - campo.rola;
            if campo.marcado.is_empty() || campo.texto.is_empty() {
                let traco = Bounds::new(
                    canto + onde + point(px(0.), px(2.)),
                    size(px(1.5), altura - px(4.)),
                );
                return Desenho {
                    cursor: Some(fill(traco, rgb(tema::TEXTO_FORTE))),
                    marcas: Vec::new(),
                };
            }
            let (a, b) = (
                campo.para_exibido(campo.marcado.start),
                campo.para_exibido(campo.marcado.end),
            );
            let mut marcas = Vec::new();
            for linha in &campo.linhas {
                for (i, f) in linha.fileiras().into_iter().enumerate() {
                    let (de, ate) = (linha.comeco + f.start, linha.comeco + f.end);
                    // A linha vazia no meio do marcado aparece como um risquinho.
                    if b <= de && !(b == de && a < de) || a > ate {
                        continue;
                    }
                    let base = linha.forma.unwrapped_layout.x_for_index(f.start);
                    let x = |p: usize| {
                        linha
                            .forma
                            .unwrapped_layout
                            .x_for_index(p.clamp(de, ate) - linha.comeco)
                            - base
                    };
                    let y = linha.topo + altura * i as f32;
                    let fim = if b > ate { x(b).max(px(5.)) } else { x(b) };
                    marcas.push(fill(
                        Bounds::from_corners(
                            canto + point(x(a), y),
                            canto + point(fim, y + altura),
                        ),
                        rgba(0xff8a7a55),
                    ));
                }
            }
            Desenho {
                cursor: None,
                marcas,
            }
        })
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        area: Bounds<Pixels>,
        _: &mut (),
        desenho: &mut Desenho,
        window: &mut Window,
        cx: &mut App,
    ) {
        let foco = self.0.read(cx).foco.clone();
        window.handle_input(&foco, ElementInputHandler::new(area, self.0.clone()), cx);
        let focado = foco.is_focused(window);
        let mascara = ContentMask {
            bounds: area.extend(gpui::Edges::all(px(1.))),
        };
        window.with_content_mask(Some(mascara), |window| {
            for marca in desenho.marcas.drain(..) {
                window.paint_quad(marca);
            }
            let campo = self.0.clone();
            campo.update(cx, |campo, cx| {
                let canto = area.origin - campo.rola;
                for linha in &campo.linhas {
                    let onde = canto + point(px(0.), linha.topo);
                    let _ =
                        linha
                            .forma
                            .paint(onde, campo.altura, TextAlign::Left, None, window, cx);
                }
            });
            if let Some(cursor) = desenho.cursor.take().filter(|_| focado) {
                window.paint_quad(cursor);
            }
        });
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use gpui::TestAppContext;

    fn com(texto: &'static str, cx: &mut TestAppContext) -> gpui::WindowHandle<Campo> {
        cx.add_window(|_, cx| Campo::novo("", cx).de_varias_linhas(200.).com(texto))
    }

    #[gpui::test]
    fn palavra_por_palavra(cx: &mut TestAppContext) {
        com("", cx)
            .update(cx, |c, window, cx| {
                c.replace_text_in_range(None, "olá, mundo novo", window, cx);
                c.apagar_palavra(&ApagarPalavra, window, cx);
                assert_eq!(c.texto(), "olá, mundo ");
                c.apagar_palavra(&ApagarPalavra, window, cx);
                assert_eq!(c.texto(), "olá, ");
                c.desfazer(&Desfazer, window, cx);
                c.desfazer(&Desfazer, window, cx);
                assert_eq!(c.texto(), "olá, mundo novo");
                c.refazer(&Refazer, window, cx);
                assert_eq!(c.texto(), "olá, mundo ");
            })
            .unwrap();
    }

    #[gpui::test]
    fn o_limite_conta_letras_e_respeita_o_que_sai(cx: &mut TestAppContext) {
        com("", cx)
            .update(cx, |c, window, cx| {
                c.limite = Some(5);
                c.replace_text_in_range(None, "maçãs demais", window, cx);
                assert_eq!(c.texto(), "maçãs");
                c.marcar_tudo(&MarcarTudo, window, cx);
                c.replace_text_in_range(None, "pêras", window, cx);
                assert_eq!(c.texto(), "pêras");
            })
            .unwrap();
    }

    #[gpui::test]
    fn uma_linha_nao_aceita_enter_colado(cx: &mut TestAppContext) {
        cx.add_window(|_, cx| Campo::novo("", cx))
            .update(cx, |c, window, cx| {
                c.replace_text_in_range(None, "a\nb", window, cx);
                assert_eq!(c.texto(), "a b");
            })
            .unwrap();
    }
}
