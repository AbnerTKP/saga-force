//! O texto de uma lista colada no chat. Quem copia uma lista de uma página leva o HTML dela e uma
//! versão em texto puro que perdeu os marcadores: com lista no HTML, o texto sai dele. É um leitor
//! pequeno, que só precisa saber onde as linhas quebram: negrito, cor e tamanho não existem no chat.

const BLOCOS: [&str; 32] = [
    "p",
    "div",
    "section",
    "article",
    "header",
    "footer",
    "aside",
    "main",
    "nav",
    "blockquote",
    "pre",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "table",
    "tr",
    "dl",
    "dt",
    "dd",
    "figure",
    "figcaption",
    "hr",
    "address",
    "details",
    "summary",
    "body",
    "html",
    "form",
    "fieldset",
];
/// O que está dentro destes não é texto de ninguém.
const FORA: [&str; 7] = [
    "style", "script", "head", "title", "template", "noscript", "xml",
];
const BOLINHAS: [char; 3] = ['•', '◦', '▪'];
const NOMEADAS: [(&str, char); 24] = [
    ("amp", '&'),
    ("lt", '<'),
    ("gt", '>'),
    ("quot", '"'),
    ("apos", '\''),
    ("nbsp", NAO_QUEBRA),
    ("bull", '•'),
    ("middot", '·'),
    ("hellip", '…'),
    ("mdash", '—'),
    ("ndash", '–'),
    ("laquo", '«'),
    ("raquo", '»'),
    ("ldquo", '“'),
    ("rdquo", '”'),
    ("lsquo", '‘'),
    ("rsquo", '’'),
    ("ordm", 'º'),
    ("ordf", 'ª'),
    ("deg", '°'),
    ("euro", '€'),
    ("copy", '©'),
    ("reg", '®'),
    ("times", '×'),
];
const ACENTOS: [(&str, &str); 6] = [
    ("acute", "aáeéiíoóuúyý"),
    ("grave", "aàeèiìoòuù"),
    ("circ", "aâeêiîoôuû"),
    ("tilde", "aãnñoõ"),
    ("uml", "aäeëiïoöuüyÿ"),
    ("cedil", "cç"),
];
/// O espaço que não quebra linha.
const NAO_QUEBRA: char = '\u{a0}';

/// Um pedaço do HTML.
enum Pedaco<'a> {
    Abre(String, &'a str),
    Fecha(String),
    Texto(&'a str),
}

/// Corta o próximo pedaço. `None` no pedaço é um comentário ou um `<!DOCTYPE>`.
fn cortar(html: &str) -> (Option<Pedaco<'_>>, &str) {
    let Some(depois) = html.strip_prefix('<') else {
        let fim = html.find('<').unwrap_or(html.len());
        return (Some(Pedaco::Texto(&html[..fim])), &html[fim..]);
    };
    let ate = |fim: &str| {
        let onde = depois.find(fim).map(|i| i + fim.len());
        &depois[onde.unwrap_or(depois.len())..]
    };
    if depois.starts_with("!--") {
        return (None, ate("-->"));
    }
    if depois.starts_with(['!', '?']) {
        return (None, ate(">"));
    }
    let (fecha, nome) = match depois.strip_prefix('/') {
        Some(nome) => (true, nome),
        None => (false, depois),
    };
    let fim_da_tag = depois.find('>');
    let (true, Some(fim)) = (
        nome.starts_with(|c: char| c.is_ascii_alphabetic()),
        fim_da_tag,
    ) else {
        // Um "<" solto é texto.
        return (Some(Pedaco::Texto("<")), depois);
    };
    let dentro = &depois[usize::from(fecha)..fim];
    let corte = dentro.find(|c: char| !(c.is_ascii_alphanumeric() || "-:_".contains(c)));
    let (nome, atributos) = dentro.split_at(corte.unwrap_or(dentro.len()));
    let nome = nome.to_ascii_lowercase();
    let pedaco = if fecha {
        Pedaco::Fecha(nome)
    } else {
        Pedaco::Abre(nome, atributos)
    };
    (Some(pedaco), &depois[fim + 1..])
}

/// O número de um atributo: `start="3"`.
fn numero(atributos: &str, nome: &str) -> Option<usize> {
    let minusculas = atributos.to_ascii_lowercase();
    let mut achados = minusculas.match_indices(nome);
    achados.find_map(|(i, _)| {
        let solto = minusculas[..i].ends_with(|c: char| c.is_whitespace());
        let depois = minusculas[i + nome.len()..].trim_start();
        let valor = depois.strip_prefix('=')?.trim_start();
        let valor = valor.trim_start_matches(['"', '\'']);
        let fim = valor.find(|c: char| !c.is_ascii_digit());
        valor[..fim.unwrap_or(valor.len())]
            .parse()
            .ok()
            .filter(|_| solto)
    })
}

fn entidade(nome: &str) -> Option<char> {
    if let Some(numero) = nome.strip_prefix('#') {
        let hexa = numero.strip_prefix(['x', 'X']);
        let codigo = match hexa {
            Some(h) => u32::from_str_radix(h, 16),
            None => numero.parse(),
        };
        return codigo.ok().filter(|n| *n > 0).and_then(char::from_u32);
    }
    if let Some((_, letra)) = NOMEADAS.iter().find(|(n, _)| *n == nome) {
        return Some(*letra);
    }
    // `&atilde;`: a letra e o acento.
    let letra = nome.chars().next().filter(char::is_ascii_alphabetic)?;
    let (_, pares) = ACENTOS.iter().find(|(n, _)| *n == &nome[1..])?;
    let mut pares = pares.chars();
    let acentuada = loop {
        let (sem, com) = (pares.next()?, pares.next()?);
        if sem == letra.to_ascii_lowercase() {
            break com;
        }
    };
    if letra.is_ascii_uppercase() {
        acentuada.to_uppercase().next()
    } else {
        Some(acentuada)
    }
}

fn decodificar(texto: &str) -> String {
    let mut pronto = String::with_capacity(texto.len());
    let mut resto = texto;
    while let Some(i) = resto.find('&') {
        pronto.push_str(&resto[..i]);
        let depois = &resto[i + 1..];
        let fim = depois.find(|c: char| !(c.is_ascii_alphanumeric() || c == '#'));
        let nome = &depois[..fim.unwrap_or(depois.len())];
        match entidade(nome).filter(|_| depois[nome.len()..].starts_with(';')) {
            Some(letra) => {
                pronto.push(letra);
                resto = &depois[nome.len() + 1..];
            }
            None => {
                pronto.push('&');
                resto = depois;
            }
        }
    }
    pronto.push_str(resto);
    pronto.retain(|c| !matches!(c, '\u{200b}' | '\u{feff}'));
    pronto
}

struct Lista {
    numerada: bool,
    n: usize,
}

#[derive(Default)]
struct Leitor {
    linhas: Vec<String>,
    prefixo: String,
    texto: String,
    listas: Vec<Lista>,
    /// O recuo de cada item aberto: a segunda linha de um item fica embaixo do texto dele.
    itens: Vec<usize>,
    /// Quantos `<pre>` abertos: dentro deles, as quebras e os espaços são o conteúdo.
    pre: usize,
}

impl Leitor {
    fn fechar_linha(&mut self) {
        let linha = format!("{}{}", self.prefixo, self.texto);
        self.linhas.push(linha.trim_end().to_owned());
        self.prefixo.clear();
        self.texto.clear();
    }

    /// Fecha a linha aberta, se ela tem o que dizer. Sem texto, o marcador espera: no Google Docs o
    /// item é `<li><p>texto</p></li>`, e o `<p>` chega antes do texto.
    fn quebrar(&mut self) {
        if self.texto.trim().is_empty() {
            self.texto.clear();
        } else {
            self.fechar_linha();
        }
    }

    fn escrever(&mut self, pedaco: &str) {
        if pedaco.is_empty() {
            return;
        }
        if self.texto.is_empty()
            && self.prefixo.is_empty()
            && let Some(recuo) = self.itens.last()
        {
            self.prefixo = " ".repeat(*recuo);
        }
        self.texto.push_str(pedaco);
    }

    fn corrido(&mut self, texto: &str) {
        let texto = decodificar(texto);
        if self.pre > 0 {
            let texto = texto.replace("\r\n", "\n").replace('\r', "\n");
            for (i, linha) in texto.split('\n').enumerate() {
                if i > 0 {
                    self.fechar_linha();
                }
                self.escrever(linha);
            }
            return;
        }
        let mut junto = String::with_capacity(texto.len());
        for letra in texto.chars() {
            if !letra.is_ascii_whitespace() {
                junto.push(letra);
            } else if !junto.ends_with(' ') {
                junto.push(' ');
            }
        }
        if self.texto.is_empty() {
            self.escrever(junto.trim_start_matches([' ', NAO_QUEBRA]));
        } else {
            self.escrever(&junto);
        }
    }

    fn abre(&mut self, nome: &str, atributos: &str) {
        match nome {
            // A linha em branco de propósito (`<p><br></p>`) é a única que fica vazia.
            "br" => self.fechar_linha(),
            "ul" | "ol" => {
                self.quebrar();
                self.listas.push(Lista {
                    numerada: nome == "ol",
                    n: numero(atributos, "start").map_or(0, |n| n.saturating_sub(1)),
                });
            }
            "li" => {
                self.quebrar();
                // O Google Docs pode dizer o nível no próprio item, numa lista só.
                let aria = numero(atributos, "aria-level");
                let nivel = aria.unwrap_or(self.listas.len()).saturating_sub(1).min(20);
                let marcador = match self.listas.last_mut() {
                    Some(lista) if lista.numerada => {
                        lista.n += 1;
                        format!("{}.", lista.n)
                    }
                    _ => BOLINHAS[nivel.min(BOLINHAS.len() - 1)].to_string(),
                };
                self.prefixo = format!("{}{marcador} ", "  ".repeat(nivel));
                self.itens.push(self.prefixo.chars().count());
            }
            "td" | "th" if !self.texto.trim().is_empty() => self.texto.push(' '),
            _ if BLOCOS.contains(&nome) => {
                self.pre += usize::from(nome == "pre");
                self.quebrar();
            }
            _ => {}
        }
    }

    fn fecha(&mut self, nome: &str) {
        match nome {
            "br" => self.fechar_linha(),
            "ul" | "ol" => {
                self.quebrar();
                self.listas.pop();
                self.prefixo.clear();
            }
            // Item vazio não deixa o marcador dele para a linha seguinte.
            "li" => {
                self.quebrar();
                self.itens.pop();
                self.prefixo.clear();
            }
            _ if BLOCOS.contains(&nome) => {
                self.pre = self.pre.saturating_sub(usize::from(nome == "pre"));
                self.quebrar();
            }
            _ => {}
        }
    }
}

/// `None` sem lista no HTML: o colar de sempre vale.
pub fn lista_colada(html: &str) -> Option<String> {
    let mut leitor = Leitor::default();
    let (mut tem_lista, mut fora) = (false, None::<String>);
    let mut resto = html;
    while !resto.is_empty() {
        let (pedaco, depois) = cortar(resto);
        resto = depois;
        match pedaco {
            Some(Pedaco::Fecha(nome)) if fora.is_some() => {
                fora.take_if(|f| *f == nome);
            }
            _ if fora.is_some() => {}
            Some(Pedaco::Abre(nome, atributos)) => {
                tem_lista |= nome == "li";
                if FORA.contains(&nome.as_str()) && !atributos.trim_end().ends_with('/') {
                    fora = Some(nome);
                } else {
                    leitor.abre(&nome, atributos);
                }
            }
            Some(Pedaco::Fecha(nome)) => leitor.fecha(&nome),
            Some(Pedaco::Texto(texto)) => leitor.corrido(texto),
            None => {}
        }
    }
    if !tem_lista {
        return None;
    }
    leitor.quebrar();
    let mut pronto: Vec<String> = Vec::with_capacity(leitor.linhas.len());
    for linha in leitor.linhas {
        // Uma linha em branco separa; duas, nada acrescentam.
        let vazia = linha.trim().is_empty();
        if !(vazia && pronto.last().is_none_or(String::is_empty)) {
            pronto.push(linha.replace(NAO_QUEBRA, " ").trim_end().to_owned());
        }
    }
    pronto.pop_if(|l| l.is_empty());
    let pronto = pronto.join("\n");
    (!pronto.is_empty()).then_some(pronto)
}

#[cfg(test)]
mod testes {
    use super::*;

    fn cola(html: &str, espera: &str) {
        assert_eq!(lista_colada(html).as_deref(), Some(espera), "{html}");
    }

    #[test]
    fn sem_lista_o_colar_de_sempre_vale() {
        assert_eq!(lista_colada("<p>Oi</p><p>tudo bem?</p>"), None);
        assert_eq!(lista_colada(""), None);
        // "<link" e "<line" não são lista.
        let parecidas = r#"<link rel="x"><svg><line x1="0"/></svg>"#;
        assert_eq!(lista_colada(parecidas), None);
    }

    #[test]
    fn a_lista_de_uma_pagina_volta_com_marcador_sublista_e_numeros() {
        let estilo = r#"style="font-family: &quot;Times New Roman&quot;; font-size: medium;""#;
        let html = format!(
            "<p {estilo}>Coisas para hoje:</p><ul {estilo}><li>Comprar<span> </span><b>pão</b>\
             </li><li>Ligar para o João<ul><li>antes das 18h</li><li>sobre o carro</li></ul></li>\
             <li>Treino</li></ul><ol {estilo}><li>primeiro</li><li>segundo</li></ol>\
             <p {estilo}>Fim.</p>"
        );
        let espera = "Coisas para hoje:\n• Comprar pão\n• Ligar para o João\n  ◦ antes das 18h\n  \
                      ◦ sobre o carro\n• Treino\n1. primeiro\n2. segundo\nFim.";
        cola(&html, espera);
    }

    #[test]
    fn o_envelope_da_area_de_transferencia_nao_vira_texto() {
        cola(
            "<html><head><meta charset=\"utf-8\"><title>Página</title><style>li { color: red }\
             </style></head><body><!--StartFragment--><ul><li>um</li><li>dois</li></ul>\
             <!--EndFragment--></body></html>",
            "• um\n• dois",
        );
    }

    #[test]
    fn o_item_do_google_docs_traz_o_nivel_nele() {
        cola(
            "<b id=\"docs-internal-guid-1a2b\"><ul><li dir=\"ltr\" aria-level=\"1\"><p><span>\
             Primeiro item</span></p></li><li dir=\"ltr\" aria-level=\"2\"><p><span>dentro dele\
             </span></p></li><li aria-level=\"1\"><p><span>Segundo</span></p></li></ul></b>",
            "• Primeiro item\n  ◦ dentro dele\n• Segundo",
        );
    }

    #[test]
    fn a_segunda_linha_do_item_fica_embaixo_do_texto_dele() {
        cola(
            "<ul><li>linha um<br>linha dois</li></ul>",
            "• linha um\n  linha dois",
        );
        cola(
            "<ol><li><p>primeiro parágrafo</p><p>segundo</p></li></ol>",
            "1. primeiro parágrafo\n   segundo",
        );
        cola(
            "<ol start=\"3\"><li>três</li><li>quatro</li></ol>",
            "3. três\n4. quatro",
        );
    }

    #[test]
    fn o_que_vem_como_entidade_volta_a_ser_letra() {
        cola(
            "<ul><li>P&atilde;o &amp; caf&eacute;&nbsp;com a&ccedil;&uacute;car, &Aacute;gua</li>\
             <li>&#8220;aspas&#x201D; &lt;tag&gt; 1 < 2 & &naoexiste; &#0;</li></ul>",
            "• Pão & café com açúcar, Água\n• “aspas” <tag> 1 < 2 & &naoexiste; &#0;",
        );
    }

    #[test]
    fn a_linha_em_branco_de_proposito_fica_e_o_item_vazio_some() {
        cola(
            "<p>Lista:</p><p><br></p>\n  <ul>\n    <li>\n      um\n    </li>\n  </ul>",
            "Lista:\n\n• um",
        );
        cola("<ul><li>um</li><li></li></ul><p>Fim</p>", "• um\nFim");
        cola(
            "<ul><li>a<ul><li>b<ul><li>c<ul><li>d</li></ul></li></ul></li></ul></li></ul>",
            "• a\n  ◦ b\n    ▪ c\n      ▪ d",
        );
    }

    #[test]
    fn html_estragado_nao_derruba() {
        for html in [
            "<li",
            "<li>a<",
            "<!--<li>",
            "<ul><li>&",
            "</li></ul></pre>",
            "<li>\u{1F600}</",
        ] {
            let _ = lista_colada(html);
        }
    }
}
