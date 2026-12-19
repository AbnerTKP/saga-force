//! As peças que se repetem nas telas.

use crate::{
    camadas,
    icones::{self, NaCorDoTexto, icone},
    imagens::{self, Acervo, Como},
};
use gpui::{
    AnyElement, AnyView, App, ClickEvent, Context, Div, ElementId, FontWeight, HighlightStyle,
    Hsla, MouseButton, ObjectFit, Render, SharedString, Stateful, StyledImage, StyledText, Window,
    div, img, prelude::*, px, rgb, rgba,
};
use nucleo::{
    pessoas::Pessoa,
    protocolo::{Conta, Enquadramento, Membro, Mensagem, Servidor},
    tema::{self, Cor},
};

pub const FORTE: FontWeight = FontWeight::SEMIBOLD;
pub const NEGRITO: FontWeight = FontWeight::BOLD;
pub const PRETO: FontWeight = FontWeight::EXTRA_BOLD;
/// O acento da Brasa bem fraco, atrás do que está escolhido.
pub const TENUE: u32 = 0xff4b3e26;

/// O que o botão é, e não a cor que ele tem.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tom {
    Principal,
    Comum,
    /// Uma coisa desligada que costuma estar ligada: o microfone mudo, o fone tirado.
    Desligado,
    /// Sem fundo, ao lado de outro que importa mais.
    Fantasma,
    /// O que não tem volta, antes e depois do primeiro clique.
    Perigo,
    Armado,
}

pub fn botao(
    id: impl Into<ElementId>,
    tom: Tom,
    desenho: Option<&'static str>,
    texto: impl Into<SharedString>,
) -> Stateful<Div> {
    const NADA: u32 = 0;
    let cheia = |cor: Cor| cor << 8 | 0xff;
    let (fundo, sobre, cor): (u32, u32, Cor) = match tom {
        Tom::Principal => (cheia(tema::BOTAO), cheia(tema::BOTAO_HOVER), 0xffffff),
        Tom::Comum => (cheia(tema::REALCE), cheia(tema::BORDA), tema::TEXTO_FORTE),
        Tom::Desligado => (cheia(tema::REALCE), cheia(tema::BORDA), tema::ACENTO_TEXTO),
        Tom::Fantasma => (NADA, cheia(tema::REALCE), tema::TEXTO),
        Tom::Perigo => (NADA, cheia(tema::ERRO_FUNDO), tema::ERRO_TEXTO),
        Tom::Armado => (cheia(tema::BOTAO), cheia(tema::BOTAO_HOVER), 0xffffff),
    };
    let borda = match tom {
        Tom::Perigo => cheia(tema::ERRO_BORDA),
        _ => fundo,
    };
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .h(px(40.))
        .px(px(18.))
        .rounded(px(10.))
        .border_2()
        .border_color(rgba(borda))
        .bg(rgba(fundo))
        .text_color(rgb(cor))
        .text_size(px(14.))
        .font_weight(NEGRITO)
        .whitespace_nowrap()
        .cursor_pointer()
        .tab_index(0)
        .hover(move |s| s.bg(rgba(sobre)).border_color(rgba(sobre)))
        .focus_visible(|s| s.border_color(rgb(tema::FOCO)))
        .children(desenho.map(|d| icone(d, 18.).text_color(rgb(cor))))
        .child(texto.into())
}

/// O botão de dentro de uma lista ou de um cartão.
pub fn botao_miudo(
    id: impl Into<ElementId>,
    tom: Tom,
    texto: impl Into<SharedString>,
) -> Stateful<Div> {
    botao(id, tom, None, texto)
        .h(px(32.))
        .px(px(12.))
        .rounded(px(8.))
        .text_size(px(13.))
}

/// Só o desenho, com a dica dizendo o que é.
pub fn botao_de_icone(
    id: impl Into<ElementId>,
    desenho: &'static str,
    tamanho: f32,
    diz: impl Into<SharedString>,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(tamanho))
        .rounded(px(8.))
        .border_2()
        .border_color(rgba(0))
        .cursor_pointer()
        .tab_index(0)
        .text_color(rgb(tema::TEXTO_APAGADO))
        .hover(|s| s.bg(rgb(tema::REALCE)).text_color(rgb(tema::TEXTO_FORTE)))
        .focus_visible(|s| s.border_color(rgb(tema::FOCO)))
        .tooltip(dica(diz))
        .child(NaCorDoTexto(desenho, (tamanho * 0.6).clamp(14., 20.)))
}

/// O alto-falante que tira e devolve o som de uma live.
pub fn som_da_live(id: &'static str, mudo: bool, tamanho: f32) -> Stateful<Div> {
    let (desenho, diz) = if mudo {
        (icones::ALTO_FALANTE_MUDO, "Ouvir de novo")
    } else {
        (icones::ALTO_FALANTE, "Tirar o som desta live")
    };
    botao_de_icone(id, desenho, tamanho, diz)
}

/// Texto que se clica.
pub fn elo(id: impl Into<ElementId>, texto: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .cursor_pointer()
        .tab_index(0)
        .rounded(px(4.))
        .text_size(px(13.))
        .text_color(rgb(tema::ACENTO_TEXTO))
        .hover(|s| s.underline())
        .focus_visible(|s| s.underline())
        .child(texto.into())
}

struct Dica(SharedString);

impl Render for Dica {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().when(camadas::cabe_uma_dica(cx), |d| {
            d.font_family("Figtree")
                .max_w(px(320.))
                .px(px(10.))
                .py(px(6.))
                .rounded(px(8.))
                .bg(rgb(0x000000))
                .border_1()
                .border_color(rgb(tema::BORDA))
                .text_size(px(12.5))
                .text_color(rgb(tema::TEXTO_FORTE))
                .child(self.0.clone())
        })
    }
}

pub fn dica(texto: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let texto = texto.into();
    move |_, cx| cx.new(|_| Dica(texto.clone())).into()
}

/// A foto de alguém, ou a inicial de quem não pôs nenhuma.
#[derive(Clone, Copy)]
pub struct Rosto<'a> {
    pub nome: &'a str,
    pub foto: Option<&'a str>,
    pub quadro: Option<Enquadramento>,
}

macro_rules! tem_rosto {
    ($($tipo:ty),+) => {$(
        impl<'a> From<&'a $tipo> for Rosto<'a> {
            fn from(quem: &'a $tipo) -> Self {
                Self {
                    nome: &quem.nome,
                    foto: quem.foto.as_deref(),
                    quadro: quem.enquadramento.foto,
                }
            }
        }
    )+};
}

tem_rosto!(Pessoa, Membro, Conta, Mensagem);

impl<'a> Rosto<'a> {
    pub fn so_nome(nome: &'a str) -> Self {
        Self {
            nome,
            foto: None,
            quadro: None,
        }
    }
}

pub fn avatar<'a>(quem: impl Into<Rosto<'a>>, tamanho: f32, cx: &App) -> Div {
    let quem = quem.into();
    let Some(foto) = quem.foto else {
        return inicial(quem.nome, tamanho);
    };
    let nome = quem.nome.to_owned();
    let foto = figura(
        Acervo::url(foto, cx),
        (tamanho, tamanho),
        quem.quadro,
        move || inicial(&nome, tamanho).into_any_element(),
    );
    div()
        .flex_none()
        .size(px(tamanho))
        .rounded_full()
        .child(foto.rounded_full())
}

/// Uma imagem do servidor enchendo a caixa, no enquadramento escolhido.
pub fn figura(
    url: SharedString,
    (largura, altura): (f32, f32),
    quadro: Option<Enquadramento>,
    sem: impl Fn() -> AnyElement + 'static,
) -> Stateful<gpui::Img> {
    let como = Como::encher(largura, altura, quadro);
    img(imagens::parada_ou_viva(url.clone(), como))
        .id(url)
        .w(px(largura))
        .h(px(altura))
        .object_fit(ObjectFit::Fill)
        .with_fallback(sem)
}

pub fn inicial(nome: &str, tamanho: f32) -> Div {
    let letra = nome
        .chars()
        .next()
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_default();
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(tamanho))
        .rounded_full()
        .bg(rgb(tema::BOTAO))
        .text_color(rgb(0xffffff))
        .text_size(px(tamanho * 0.42))
        .font_weight(FORTE)
        .child(letra)
}

/// O quadrado de um servidor: a foto, ou as duas primeiras letras.
pub fn quadro_do_servidor(s: &Servidor, tamanho: f32, raio: f32, cx: &App) -> Div {
    let letras: String = s.nome.chars().take(2).collect();
    let letras = SharedString::from(letras.to_uppercase());
    let sem = move || {
        div()
            .flex()
            .items_center()
            .justify_center()
            .size(px(tamanho))
            .rounded(px(raio))
            .bg(rgb(tema::REALCE))
            .text_color(rgb(tema::TEXTO_FORTE))
            .text_size(px((tamanho * 0.33).clamp(11., 24.)))
            .font_weight(NEGRITO)
            .child(letras.clone())
            .into_any_element()
    };
    div()
        .flex_none()
        .size(px(tamanho))
        .child(match s.foto.as_deref() {
            Some(foto) => figura(
                Acervo::url(foto, cx),
                (tamanho, tamanho),
                s.enquadramento.foto,
                sem,
            )
            .rounded(px(raio))
            .into_any_element(),
            None => sem(),
        })
}

pub fn cor_do_status(status: Option<&str>) -> Cor {
    match status {
        Some("online") => tema::VERDE,
        Some("ausente") => tema::AMBAR,
        Some("ocupado") => tema::ACENTO,
        _ => 0x6f6061,
    }
}

/// A bolinha na ponta do avatar. `fundo` é a cor de trás, para ela parecer recortada.
pub fn com_presenca(avatar: Div, status: Option<&str>, fundo: Cor) -> Div {
    div().relative().flex_none().child(avatar).child(
        div()
            .absolute()
            .right(px(-3.))
            .bottom(px(-3.))
            .size(px(14.))
            .rounded_full()
            .border(px(2.5))
            .border_color(rgb(fundo))
            .bg(rgb(cor_do_status(status))),
    )
}

pub fn como_se_le(status: Option<&str>) -> &'static str {
    match status {
        Some("online") => "Online",
        Some("ausente") => "Ausente",
        Some("ocupado") => "Ocupado",
        _ => "Offline",
    }
}

/// O nome com o identificador na frente, e o arco-íris de quem é Berserk. `cor` vale para quem
/// não é.
pub fn nome(texto: &str, id: Option<&str>, berserk: bool, cor: Option<Cor>) -> Div {
    let texto = texto.to_owned();
    let (fundo, letra) = if berserk {
        (tema::ROXO_FUNDO, tema::ROXO_TEXTO)
    } else {
        (tema::REALCE, tema::TEXTO_APAGADO)
    };
    div()
        .flex()
        .items_center()
        .min_w_0()
        .gap(px(5.))
        .children(id.map(|id| {
            div()
                .flex_none()
                .px(px(4.))
                .rounded(px(3.))
                .bg(rgb(fundo))
                .text_color(rgb(letra))
                .text_size(px(11.))
                .font_weight(NEGRITO)
                .child(id.to_owned())
        }))
        .child(
            div()
                .min_w_0()
                .truncate()
                .when_some(cor.filter(|_| !berserk), |d, c| d.text_color(rgb(c)))
                .child(if berserk {
                    let cores = arco_iris(&texto);
                    StyledText::new(texto)
                        .with_highlights(cores)
                        .into_any_element()
                } else {
                    texto.into_any_element()
                }),
        )
}

/// Uma cor por letra, do âmbar ao azul.
pub fn arco_iris(texto: &str) -> Vec<(std::ops::Range<usize>, HighlightStyle)> {
    let letras: Vec<(usize, char)> = texto.char_indices().collect();
    let ultima = letras.len().saturating_sub(1).max(1) as f32;
    letras
        .iter()
        .enumerate()
        .map(|(i, &(onde, letra))| {
            let t = i as f32 / ultima * (tema::ARCO.len() - 1) as f32;
            let de = (t as usize).min(tema::ARCO.len() - 2);
            let cor = misturar(tema::ARCO[de], tema::ARCO[de + 1], t - de as f32);
            let estilo = HighlightStyle {
                color: Some(Hsla::from(rgb(cor))),
                ..Default::default()
            };
            (onde..onde + letra.len_utf8(), estilo)
        })
        .collect()
}

fn misturar(a: Cor, b: Cor, t: f32) -> Cor {
    [16, 8, 0].into_iter().fold(0, |cor, casa| {
        let (a, b) = (((a >> casa) & 0xff) as f32, ((b >> casa) & 0xff) as f32);
        cor | (((a + (b - a) * t).round() as u32) << casa)
    })
}

/// `#rrggbb` de um cargo.
pub fn cor_do_cargo(texto: Option<&str>) -> Option<Cor> {
    let hexa = texto?.strip_prefix('#').filter(|h| h.len() == 6)?;
    Cor::from_str_radix(hexa, 16).ok()
}

/// A etiqueta arredondada: cargo, "você", ao vivo.
pub fn selo(texto: impl Into<SharedString>, cor: Cor, fundo: u32) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(4.))
        .px(px(8.))
        .py(px(2.))
        .rounded(px(10.))
        .bg(rgba(fundo))
        .text_color(rgb(cor))
        .text_size(px(11.))
        .font_weight(NEGRITO)
        .child(texto.into())
}

pub fn selo_ao_vivo() -> Div {
    selo("AO VIVO", tema::ACENTO_TEXTO, TENUE).text_size(px(9.5))
}

/// Quantas coisas novas. Vermelho quando é com a pessoa; cinza quando é numa sala.
pub fn contagem(quantas: i64, comigo: bool) -> Div {
    let texto = if quantas > 99 {
        "99+".to_owned()
    } else {
        quantas.to_string()
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .min_w(px(18.))
        .h(px(18.))
        .px(px(5.))
        .rounded(px(9.))
        .bg(rgb(if comigo { tema::BOTAO } else { tema::BORDA }))
        .text_color(rgb(0xffffff))
        .text_size(px(11.))
        .font_weight(NEGRITO)
        .child(texto)
}

/// Um recado na tela: o cartão inteiro tingido, para não depender só da cor da letra.
pub fn recado(texto: impl Into<SharedString>) -> Div {
    div()
        .px(px(14.))
        .py(px(10.))
        .rounded(px(10.))
        .bg(rgb(tema::ERRO_FUNDO))
        .border_1()
        .border_color(rgb(tema::ERRO_BORDA))
        .text_color(rgb(tema::TEXTO_FORTE))
        .text_size(px(14.))
        .child(texto.into())
}

pub fn rotulo(texto: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(11.))
        .font_weight(PRETO)
        .text_color(rgb(tema::TEXTO_APAGADO))
        .child(texto.into())
}

/// Um parágrafo de explicação, no tom apagado.
pub fn explica(texto: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(13.))
        .line_height(px(19.))
        .text_color(rgb(tema::TEXTO_APAGADO))
        .child(texto.into())
}

/// O cabeçalho de 56 px do alto de cada coluna.
pub fn cabecalho() -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(10.))
        .h(px(56.))
        .px(px(16.))
        .border_b_1()
        .border_color(rgb(tema::REALCE))
        .text_size(px(15.5))
        .font_weight(NEGRITO)
        .text_color(rgb(tema::TEXTO_FORTE))
}

/// A caixinha de marcar, com o texto ao lado.
pub fn marcar(
    id: impl Into<ElementId>,
    marcada: bool,
    texto: impl Into<SharedString>,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(10.))
        .px(px(6.))
        .py(px(6.))
        .rounded(px(8.))
        .border_2()
        .border_color(rgba(0))
        .cursor_pointer()
        .tab_index(0)
        .text_size(px(14.))
        .hover(|s| s.bg(rgb(tema::REALCE)))
        .focus_visible(|s| s.border_color(rgb(tema::FOCO)))
        .child(caixinha(marcada))
        .child(div().flex_1().min_w_0().child(texto.into()))
}

pub fn caixinha(marcada: bool) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(20.))
        .rounded(px(6.))
        .border_2()
        .border_color(rgb(if marcada {
            tema::BOTAO
        } else {
            tema::TEXTO_APAGADO
        }))
        .when(marcada, |d| {
            d.bg(rgb(tema::BOTAO))
                .child(icone(icones::CERTO, 14.).text_color(rgb(0xffffff)))
        })
}

/// Cabeça, miolo e o botão de fechar: a moldura de toda caixa que abre por cima.
pub fn caixa(
    titulo: impl Into<SharedString>,
    largura: f32,
    fechar: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    moldura(largura).child(
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .pl(px(20.))
            .pr(px(12.))
            .pt(px(12.))
            .text_size(px(17.))
            .font_weight(NEGRITO)
            .text_color(rgb(tema::TEXTO_FORTE))
            .child(div().min_w_0().truncate().child(titulo.into()))
            .child(
                botao_de_icone("fechar-a-caixa", icones::FECHAR, 32., "Fechar").on_click(fechar),
            ),
    )
}

/// A caixa sem cabeça.
pub fn moldura(largura: f32) -> Div {
    div()
        .flex()
        .flex_col()
        .w(px(largura))
        .max_w_full()
        .max_h_full()
        .rounded(px(14.))
        .bg(rgb(tema::CAIXA))
        .border_1()
        .border_color(rgb(tema::BORDA))
        // O clique dentro da caixa não chega ao véu, que a fecharia.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

/// A linha de botões no pé de uma caixa.
pub fn pe_da_caixa() -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_end()
        .gap(px(10.))
        .pt(px(8.))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_cor_do_cargo_vem_em_hexa() {
        assert_eq!(cor_do_cargo(Some("#ff8a7a")), Some(0xff8a7a));
        assert_eq!(cor_do_cargo(Some("vermelho")), None);
        assert_eq!(cor_do_cargo(Some("#fff")), None);
    }

    #[test]
    fn o_arco_iris_cobre_o_nome_inteiro() {
        let faixas = arco_iris("João");
        assert_eq!(faixas.len(), 4);
        assert_eq!(faixas[0].0.start, 0);
        assert_eq!(faixas[3].0.end, "João".len());
        assert_eq!(misturar(0x000000, 0xffffff, 0.5), 0x808080);
        assert!(arco_iris("").is_empty());
    }
}
