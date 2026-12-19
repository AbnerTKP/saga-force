//! As regras da conversa: o que junta com o quê, o que é link, o que é lista.

use crate::{protocolo::Mensagem, tempo};
use std::ops::Range;

/// Duas mensagens seguidas da mesma pessoa, neste prazo, dividem o mesmo nome e foto.
const JUNTAS_ATE: i64 = 5 * 60_000;

pub fn mudou_de_dia(antes: Option<&Mensagem>, agora: &Mensagem) -> bool {
    antes.is_none_or(|a| tempo::dia(a.criado_em) != tempo::dia(agora.criado_em))
}

pub fn continua(antes: Option<&Mensagem>, agora: &Mensagem) -> bool {
    let Some(antes) = antes else { return false };
    antes.autor_id.is_some()
        && antes.autor_id == agora.autor_id
        && antes.bot.is_none()
        && agora.bot.is_none()
        && !mudou_de_dia(Some(antes), agora)
        && agora.criado_em - antes.criado_em <= JUNTAS_ATE
}

/// Junta o que chegou com o que já estava na tela, sem repetir. As do servidor vão em ordem; as só
/// desta tela (id negativo) ficam no fim.
pub fn juntar(tela: &mut Vec<Mensagem>, novas: Vec<Mensagem>, limite: usize) -> bool {
    let antes = tela.len();
    for m in novas {
        if !tela.iter().any(|t| t.id == m.id) {
            tela.push(m);
        }
    }
    if tela.len() == antes {
        return false;
    }
    // Estável: entre as locais, vale a ordem de chegada.
    tela.sort_by_key(|m| if m.id > 0 { m.id } else { i64::MAX });
    let sobra = tela.len().saturating_sub(limite);
    tela.drain(..sobra);
    true
}

pub fn quem_digita(nomes: &[&str]) -> Option<String> {
    match nomes {
        [] => None,
        [um] => Some(format!("{um} está digitando")),
        [inicio @ .., ultimo] if nomes.len() <= 3 => {
            Some(format!("{} e {ultimo} estão digitando", inicio.join(", ")))
        }
        _ => Some("várias pessoas estão digitando".into()),
    }
}

/// Um endereço dentro do texto: onde está e para onde leva.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub onde: Range<usize>,
    pub href: String,
}

pub fn links(texto: &str) -> Vec<Link> {
    let mut achados = Vec::new();
    let mut resto = 0;
    while let Some((inicio, prefixo)) = proximo_link(texto, resto) {
        let fim = texto[inicio..]
            .find(|c: char| c.is_whitespace() || "<>\"'".contains(c))
            .map_or(texto.len(), |n| inicio + n);
        let limpo = sem_sobra(&texto[inicio..fim]);
        resto = fim;
        if limpo.len() > prefixo.len() {
            achados.push(Link {
                onde: inicio..inicio + limpo.len(),
                href: if prefixo == "www." {
                    format!("https://{limpo}")
                } else {
                    limpo.to_owned()
                },
            });
        }
    }
    achados
}

fn proximo_link(texto: &str, de: usize) -> Option<(usize, &'static str)> {
    texto[de..].char_indices().find_map(|(i, _)| {
        let aqui = &texto[de + i..];
        ["https://", "http://", "www."]
            .into_iter()
            .find(|p| {
                aqui.get(..p.len())
                    .is_some_and(|a| a.eq_ignore_ascii_case(p))
            })
            .map(|p| (de + i, p))
    })
}

/// A pontuação da frase não faz parte do endereço, nem o parêntese que fecha a frase.
fn sem_sobra(url: &str) -> &str {
    let mut url = url.trim_end_matches(|c| ".,;:!?»”’".contains(c));
    while url.ends_with(')') && url.matches('(').count() < url.matches(')').count() {
        url = &url[..url.len() - 1];
    }
    url
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Linha {
    Texto(String),
    Item {
        nivel: usize,
        marcador: String,
        texto: String,
    },
}

/// As linhas de um texto com lista, ou nada se não houver lista nenhuma.
pub fn linhas_com_lista(texto: &str) -> Option<Vec<Linha>> {
    let linhas: Vec<Linha> = texto
        .split('\n')
        .map(|l| item(l).unwrap_or_else(|| Linha::Texto(l.to_owned())))
        .collect();
    linhas
        .iter()
        .any(|l| matches!(l, Linha::Item { .. }))
        .then_some(linhas)
}

fn item(linha: &str) -> Option<Linha> {
    const BOLINHAS: [&str; 3] = ["•", "◦", "▪"];
    let corpo = linha.trim_start_matches([' ', '\t']);
    let recuo: usize = linha[..linha.len() - corpo.len()]
        .chars()
        .map(|c| if c == '\t' { 2 } else { 1 })
        .sum();
    let nivel = (recuo / 2).min(3);
    let (marca, texto) = corpo.split_once([' ', '\t'])?;
    let texto = texto.trim_start_matches([' ', '\t']);
    if texto.is_empty() {
        return None;
    }
    let numero = marca
        .strip_suffix(['.', ')'])
        .is_some_and(|n| (1..=3).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit()));
    let marcador = if numero {
        marca
    } else if ["•", "◦", "▪", "·", "*", "-", "–"].contains(&marca) {
        BOLINHAS[nivel.min(2)]
    } else {
        return None;
    };
    Some(Linha::Item {
        nivel,
        marcador: marcador.into(),
        texto: texto.into(),
    })
}

/// Acima disto a imagem vai como arquivo a baixar.
pub const LIMITE_DA_IMAGEM: usize = 15 * 1024 * 1024;

/// O tipo de uma imagem pelos primeiros bytes: o nome do arquivo pode mentir.
pub fn tipo_de_imagem(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [0xff, 0xd8, 0xff, ..] => Some("image/jpeg"),
        [b'G', b'I', b'F', b'8', ..] => Some("image/gif"),
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => Some("image/webp"),
        _ => None,
    }
}

pub fn vai_como_imagem(bytes: &[u8]) -> bool {
    bytes.len() <= LIMITE_DA_IMAGEM && tipo_de_imagem(bytes).is_some()
}

pub fn extensao(nome: &str) -> Option<String> {
    let (antes, ext) = nome.rsplit_once('.')?;
    (!antes.is_empty() && (1..=5).contains(&ext.len())).then(|| ext.to_uppercase())
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::protocolo::MensagemDoBot;

    fn fala(id: i64, autor: i64, quando: i64) -> Mensagem {
        Mensagem {
            id,
            autor_id: Some(autor),
            criado_em: quando,
            ..Default::default()
        }
    }

    #[test]
    fn seguidas_da_mesma_pessoa_dividem_o_nome() {
        let meio_dia = 1_790_000_000_000;
        let a = fala(1, 7, meio_dia);
        assert!(continua(Some(&a), &fala(2, 7, meio_dia + 60_000)));
        assert!(!continua(Some(&a), &fala(2, 8, meio_dia + 60_000)));
        assert!(!continua(Some(&a), &fala(2, 7, meio_dia + 6 * 60_000)));
        assert!(!continua(None, &a));
        let mut bot = fala(2, 7, meio_dia + 1);
        bot.bot = Some(MensagemDoBot::Texto {
            cmd: None,
            texto: "oi".into(),
            playlist: None,
        });
        assert!(!continua(Some(&a), &bot));
    }

    #[test]
    fn juntar_nao_repete_nem_perde_a_ordem() {
        let ids = |t: &[Mensagem]| t.iter().map(|m| m.id).collect::<Vec<_>>();
        let mut tela = vec![fala(3, 1, 0), fala(-1, 1, 0)];
        let chegou = vec![fala(2, 1, 0), fala(3, 1, 0), fala(5, 1, 0)];
        assert!(juntar(&mut tela, chegou, 10));
        assert_eq!(ids(&tela), [2, 3, 5, -1]);
        assert!(!juntar(&mut tela, vec![fala(5, 1, 0)], 10));
        assert!(juntar(&mut tela, vec![fala(6, 1, 0)], 3));
        assert_eq!(ids(&tela), [5, 6, -1]);
    }

    #[test]
    fn a_frase_de_quem_digita() {
        assert_eq!(quem_digita(&[]), None);
        assert_eq!(quem_digita(&["Ana"]).unwrap(), "Ana está digitando");
        assert_eq!(
            quem_digita(&["Ana", "Bia", "Caio"]).unwrap(),
            "Ana, Bia e Caio estão digitando"
        );
        assert_eq!(
            quem_digita(&["a", "b", "c", "d"]).unwrap(),
            "várias pessoas estão digitando"
        );
    }

    #[test]
    fn acha_os_links_e_deixa_a_pontuacao_de_fora() {
        let so = |t: &str| {
            links(t)
                .into_iter()
                .map(|l| (t[l.onde].to_owned(), l.href))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            so("olha (https://a.com/b_(c)), e www.x.com.br!"),
            [
                ("https://a.com/b_(c)".into(), "https://a.com/b_(c)".into()),
                ("www.x.com.br".into(), "https://www.x.com.br".into()),
            ]
        );
        assert_eq!(so("é ação, não http:// nem www."), []);
        assert_eq!(
            so("HTTPS://A.com."),
            [("HTTPS://A.com".into(), "HTTPS://A.com".into())]
        );
    }

    #[test]
    fn separa_lista_de_texto() {
        assert_eq!(linhas_com_lista("oi\n-sem espaço\n2 ovos"), None);
        let linhas = linhas_com_lista("compras:\n- ovos\n  * brancos\n10) pão").unwrap();
        let item = |nivel, marcador: &str, texto: &str| Linha::Item {
            nivel,
            marcador: marcador.into(),
            texto: texto.into(),
        };
        assert_eq!(
            linhas,
            [
                Linha::Texto("compras:".into()),
                item(0, "•", "ovos"),
                item(1, "◦", "brancos"),
                item(0, "10)", "pão"),
            ]
        );
    }

    #[test]
    fn imagem_se_conhece_pelos_bytes() {
        assert!(vai_como_imagem(b"GIF89a..."));
        assert!(!vai_como_imagem(b"%PDF-1.7"));
        assert!(!vai_como_imagem(b""));
        assert_eq!(extensao("foto.Final.jpeg").as_deref(), Some("JPEG"));
        assert_eq!(extensao(".env"), None);
    }
}
