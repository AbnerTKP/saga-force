//! Os ícones, com o traço dos da Saga.

use gpui::{AssetSource, Result, SharedString, Styled, Svg, px, svg};
use std::borrow::Cow;

macro_rules! icones {
    ($($nome:ident: $traco:literal),+ $(,)?) => {
        $(pub const $nome: &str = stringify!($nome);)+

        fn traco(nome: &str) -> Option<&'static [u8]> {
            match nome {
                $(stringify!($nome) => Some(concat!(
                    r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d=""#,
                    $traco,
                    r#""/></svg>"#
                ).as_bytes()),)+
                _ => None,
            }
        }
    };
}

icones! {
    ALTO_FALANTE: "M3 10v4h4l5 4V6L7 10H3zm13.5 2A4.5 4.5 0 0 0 14 8v8a4.5 4.5 0 0 0 2.5-4z",
    MICROFONE: "M12 14a3 3 0 0 0 3-3V5a3 3 0 0 0-6 0v6a3 3 0 0 0 3 3zm5-3a5 5 0 0 1-10 0H5a7 7 0 0 0 6 6.9V21h2v-3.1A7 7 0 0 0 19 11z",
    MICROFONE_MUDO: "M19 11h-2a5 5 0 0 1-.6 2.4l1.5 1.5A7 7 0 0 0 19 11zM4.3 3 3 4.3l6 6V11a3 3 0 0 0 4.4 2.7l1.5 1.5A5 5 0 0 1 7 11H5a7 7 0 0 0 6 6.9V21h2v-3.1a6.9 6.9 0 0 0 2.4-.8l4.3 4.3 1.3-1.3zM15 11V5a3 3 0 0 0-6 0v.2l6 6z",
    FONE: "M12 3a8 8 0 0 0-8 8v6a3 3 0 0 0 3 3h2v-7H6v-2a6 6 0 0 1 12 0v2h-3v7h2a3 3 0 0 0 3-3v-6a8 8 0 0 0-8-8z",
    FONE_DESLIGADO: "M12 3a8 8 0 0 0-8 8v6a3 3 0 0 0 3 3h2v-7H6v-2a6 6 0 0 1 12 0v2h-3v7h2a3 3 0 0 0 3-3v-6a8 8 0 0 0-8-8zM3 3l18 18-1.4 1.4L1.6 4.4z",
    TELA: "M3 5h18a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1h-7v2h3v2H7v-2h3v-2H3a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1zm9 2-4 4h3v4h2v-4h3z",
    DESLIGAR: "M12 9c-2.7 0-5.2.6-7.4 1.7-.5.3-.7.9-.5 1.4l.9 2.1c.2.5.8.7 1.3.5l2.4-1c.5-.2.7-.7.6-1.2l-.2-1.2a10 10 0 0 1 5.8 0l-.2 1.2c-.1.5.1 1 .6 1.2l2.4 1c.5.2 1.1 0 1.3-.5l.9-2.1c.2-.5 0-1.1-.5-1.4A16 16 0 0 0 12 9z",
    OLHO: "M12 4.5C7 4.5 2.73 7.61 1 12c1.73 4.39 6 7.5 11 7.5s9.27-3.11 11-7.5c-1.73-4.39-6-7.5-11-7.5zM12 17c-2.76 0-5-2.24-5-5s2.24-5 5-5 5 2.24 5 5-2.24 5-5 5zm0-8c-1.66 0-3 1.34-3 3s1.34 3 3 3 3-1.34 3-3-1.34-3-3-3z",
    CERTO: "M9 16.2 4.8 12l-1.4 1.4L9 19 21 7l-1.4-1.4z",
    FECHAR: "M18.3 5.7 12 12l6.3 6.3-1.4 1.4L10.6 13.4 4.3 19.7 2.9 18.3 9.2 12 2.9 5.7l1.4-1.4 6.3 6.3 6.3-6.3z",
}

pub struct Icones;

impl AssetSource for Icones {
    fn load(&self, nome: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(traco(nome).map(Cow::Borrowed))
    }

    fn list(&self, _: &str) -> Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}

/// Um ícone quadrado. A cor é a do texto que se puser nele.
pub fn icone(nome: &'static str, tamanho: f32) -> Svg {
    svg().path(nome).flex_none().size(px(tamanho))
}
