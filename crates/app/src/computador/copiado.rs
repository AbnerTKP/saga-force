//! O HTML do que se copiou, no Mac e no Linux.

use std::{sync::mpsc, thread, time::Duration};

/// Quem copiou é que entrega, e pode estar travado: sem resposta nisto, cola-se o texto puro.
const PACIENCIA: Duration = Duration::from_millis(500);

/// O HTML do que se copiou, que uma página manda junto do texto puro.
pub fn html_copiado() -> Option<String> {
    let (manda, resposta) = mpsc::channel();
    let ler = move || {
        let html = arboard::Clipboard::new().and_then(|mut c| c.get().html());
        let _ = manda.send(html.ok());
    };
    thread::Builder::new()
        .name("área de transferência".into())
        .spawn(ler)
        .ok()?;
    resposta.recv_timeout(PACIENCIA).ok()?
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Troca o que estiver copiado: só no GitHub.
    #[test]
    #[ignore = "mexe na área de transferência deste computador"]
    fn a_lista_copiada_chega_com_os_marcadores() {
        let mut area = arboard::Clipboard::new().unwrap();
        area.set_text("só texto").unwrap();
        assert_eq!(html_copiado(), None);
        let lista = "<ul><li>pão</li><li>café</li></ul>";
        area.set_html(lista, Some("pão café")).unwrap();
        let html = html_copiado().expect("o HTML não veio");
        println!("{html}");
        let colada = nucleo::colagem::lista_colada(&html);
        assert_eq!(colada.as_deref(), Some("• pão\n• café"));
    }
}
