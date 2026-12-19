//! O bot de música: os comandos, o que a fila diz e em que ponto a música está. Quem busca e toca
//! é outro; aqui só se decide.

use crate::protocolo::{EstadoDaMusica, ItemDaMusica, PlaylistDoBot};
use std::time::{Duration, Instant};

/// Uma música como o servidor quer receber.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MusicaAchada {
    pub id: String,
    pub titulo: String,
    pub autor: String,
    pub duracao: f64,
    pub origem: &'static str,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ListaAchada {
    pub nome: String,
    pub total: i64,
    /// A playlist tem mais do que coube ler.
    pub mais_de: bool,
    pub quantas: i64,
    pub duracao: f64,
    pub origem: &'static str,
    pub musicas: Vec<MusicaAchada>,
}

// ---- os comandos ----

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Comando {
    Tocar,
    Pular,
    Parar,
    Fila,
    /// Só o cartão da playlist oferece: no menu, seria mais um nome para decorar.
    Tirar,
}

/// O que o menu mostra enquanto se digita a barra.
pub struct NoMenu {
    pub qual: Comando,
    pub argumento: Option<&'static str>,
    pub descricao: &'static str,
}

pub const NO_MENU: [NoMenu; 4] = [
    NoMenu {
        qual: Comando::Tocar,
        argumento: Some("link ou nome"),
        descricao: "Música ou playlist do YouTube ou do Spotify.",
    },
    NoMenu {
        qual: Comando::Pular,
        argumento: None,
        descricao: "Passa para a próxima da fila.",
    },
    NoMenu {
        qual: Comando::Parar,
        argumento: None,
        descricao: "Para a música e limpa a fila.",
    },
    NoMenu {
        qual: Comando::Fila,
        argumento: None,
        descricao: "Mostra o que vem depois.",
    },
];

impl Comando {
    pub fn nome(self) -> &'static str {
        match self {
            Self::Tocar => "tocar",
            Self::Pular => "pular",
            Self::Parar => "parar",
            Self::Fila => "fila",
            Self::Tirar => "tirar",
        }
    }

    /// O que se pediu ao bot, se a mensagem é um pedido a ele.
    pub fn ler(texto: &str) -> Option<(Self, String)> {
        let depois = texto.trim().strip_prefix('/')?;
        let (nome, resto) = depois
            .split_once(char::is_whitespace)
            .unwrap_or((depois, ""));
        let todos = [
            Self::Tocar,
            Self::Pular,
            Self::Parar,
            Self::Fila,
            Self::Tirar,
        ];
        let nome = nome.to_lowercase();
        let qual = todos.into_iter().find(|c| c.nome() == nome)?;
        Some((qual, resto.trim().to_owned()))
    }

    /// Os que cabem no que já se digitou. Depois do espaço, já se escolheu.
    pub fn que_comecam(texto: &str) -> Vec<&'static NoMenu> {
        let Some(comeco) = texto.strip_prefix('/') else {
            return Vec::new();
        };
        if comeco.contains(char::is_whitespace) {
            return Vec::new();
        }
        let comeco = comeco.to_lowercase();
        let cabem = NO_MENU
            .iter()
            .filter(|c| c.qual.nome().starts_with(&comeco));
        cabem.collect()
    }
}

/// Só para dizer "Abrindo a playlist…" em vez de "Procurando…": quem lê o link de verdade é a busca.
pub fn parece_playlist(texto: &str) -> bool {
    let spotify = texto.contains("open.spotify.com/")
        && (texto.contains("/playlist/") || texto.contains("/album/"));
    spotify || texto.contains("?list=") || texto.contains("&list=")
}

// ---- o que se sabe da fila ----

/// O que se sabe da fila de uma sala, e quando se soube.
#[derive(Debug, Clone, PartialEq)]
pub struct Noticia {
    pub estado: Option<EstadoDaMusica>,
    /// A hora do servidor quando ele disse isto.
    pub agora: i64,
    pub chegou: Instant,
}

/// Uma resposta que saiu antes da outra pode chegar depois dela, dizendo que a música velha ainda
/// toca: vale a que o servidor disse por último.
pub fn mais_nova(atual: Option<&Noticia>, chegou: &Noticia) -> bool {
    atual.is_none_or(|atual| chegou.agora >= atual.agora)
}

impl Noticia {
    /// Em que segundo a música deve estar.
    pub fn posicao(&self, agora: Instant) -> f64 {
        let Some(estado) = &self.estado else {
            return 0.;
        };
        let la = (self.agora - estado.comecou_em) as f64 / 1_000.;
        (la + agora.duration_since(self.chegou).as_secs_f64()).max(0.)
    }
}

/// A partir de quantos segundos se continua do ponto em que os outros estão. Antes disso, o atraso
/// é só o do download, e pular o começo de toda música seria pior.
const RETOMA: f64 = 10.;

pub fn ponto_de_entrada(segundos: f64, duracao: f64) -> Duration {
    if segundos >= RETOMA && segundos < duracao - 3. {
        Duration::from_secs_f64(segundos)
    } else {
        Duration::ZERO
    }
}

// ---- os cartões do chat ----

/// O que a música de um cartão é agora, que pode não ser o que era quando ele nasceu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Situacao {
    /// Sem se saber da fila, não há o que os botões façam.
    Tocando {
        botoes: bool,
    },
    NaFila(i64),
    Tocou,
}

/// `estado` é `None` enquanto não se sabe nada da sala.
pub fn situacao(
    item: &ItemDaMusica,
    nasceu: Situacao,
    estado: Option<&Option<EstadoDaMusica>>,
) -> Situacao {
    let Some(estado) = estado else { return nasceu };
    let Some(estado) = estado else {
        return Situacao::Tocou;
    };
    if estado.tocando.uid == item.uid {
        return Situacao::Tocando { botoes: true };
    }
    match estado.fila.iter().position(|f| f.uid == item.uid) {
        Some(i) => Situacao::NaFila(i as i64 + 1),
        None => Situacao::Tocou,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SituacaoDaLista<'a> {
    Tocando {
        item: &'a ItemDaMusica,
        n: i64,
        botoes: bool,
    },
    NaFila {
        depois_de: i64,
        /// Já começou: outra música está no meio dela.
        continua: bool,
    },
    Tocou,
}

pub fn situacao_da_lista<'a>(
    p: &'a PlaylistDoBot,
    estado: Option<&'a Option<EstadoDaMusica>>,
) -> SituacaoDaLista<'a> {
    let Some(estado) = estado else {
        return if p.posicao == 0 {
            SituacaoDaLista::Tocando {
                item: &p.primeira,
                n: 1,
                botoes: false,
            }
        } else {
            SituacaoDaLista::NaFila {
                depois_de: p.posicao,
                continua: false,
            }
        };
    };
    let Some(estado) = estado else {
        return SituacaoDaLista::Tocou;
    };
    let dela = |i: &ItemDaMusica| i.lote.as_ref().filter(|l| l.id == p.id).map(|l| l.n);
    if let Some(n) = dela(&estado.tocando) {
        return SituacaoDaLista::Tocando {
            item: &estado.tocando,
            n,
            botoes: true,
        };
    }
    let na_fila = estado.fila.iter().enumerate();
    let mut na_fila = na_fila.filter_map(|(i, item)| Some((i, dela(item)?)));
    match na_fila.next() {
        Some((i, n)) => SituacaoDaLista::NaFila {
            depois_de: i as i64 + 1,
            continua: n > 1,
        },
        None => SituacaoDaLista::Tocou,
    }
}

pub fn aviso_de_corte(p: &PlaylistDoBot) -> Option<String> {
    let mais = if p.mais_de { " ou mais" } else { "" };
    (p.total > p.quantas).then(|| format!("só couberam {} de {}{mais}", p.quantas, p.total))
}

pub fn quantas_musicas(n: i64) -> String {
    format!("{n} {}", if n == 1 { "música" } else { "músicas" })
}

/// `3:07`, `1:02:09`.
pub fn duracao(segundos: f64) -> String {
    let s = segundos.round().max(0.) as u64;
    let (h, m, s) = (s / 3600, s % 3600 / 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// O autor some quando o título já o diz, como em quase todo vídeo do YouTube.
pub fn nome_da_musica(m: &ItemDaMusica) -> String {
    let ja_diz = m.titulo.to_lowercase().contains(&m.autor.to_lowercase());
    if m.autor.is_empty() || ja_diz {
        m.titulo.clone()
    } else {
        format!("{} — {}", m.autor, m.titulo)
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::protocolo::Lote;

    fn item(uid: &str, lote: Option<(&str, i64)>) -> ItemDaMusica {
        ItemDaMusica {
            uid: uid.into(),
            lote: lote.map(|(id, n)| Lote { id: id.into(), n }),
            ..Default::default()
        }
    }

    fn estado(itens: &[ItemDaMusica]) -> Option<EstadoDaMusica> {
        Some(EstadoDaMusica {
            tocando: itens[0].clone(),
            fila: itens[1..].to_vec(),
            ..Default::default()
        })
    }

    #[test]
    fn o_comando_e_o_que_vem_depois_dele() {
        let ler = Comando::ler;
        assert_eq!(
            ler("/Tocar  daft punk "),
            Some((Comando::Tocar, "daft punk".into()))
        );
        assert_eq!(ler("/pular"), Some((Comando::Pular, String::new())));
        assert_eq!(ler("/shrug"), None);
        assert_eq!(ler("tocar x"), None);
        let nomes = |t| -> Vec<_> {
            let cabem = Comando::que_comecam(t).into_iter();
            cabem.map(|c| c.qual.nome()).collect()
        };
        assert_eq!(nomes("/p"), ["pular", "parar"]);
        assert_eq!(nomes("/").len(), 4);
        assert_eq!(nomes("/ti"), Vec::<&str>::new());
        assert_eq!(nomes("/tocar "), Vec::<&str>::new());
        assert!(parece_playlist(
            "https://open.spotify.com/intl-pt/album/abc"
        ));
        assert!(parece_playlist("youtube.com/watch?v=a&list=PLx"));
        assert!(!parece_playlist("https://youtu.be/abc"));
    }

    #[test]
    fn a_resposta_atrasada_nao_volta_a_fila() {
        let chegou = Instant::now();
        let com = |agora| Noticia {
            estado: None,
            agora,
            chegou,
        };
        assert!(mais_nova(None, &com(1)));
        assert!(mais_nova(Some(&com(5)), &com(5)));
        assert!(!mais_nova(Some(&com(5)), &com(4)));
    }

    #[test]
    fn a_posicao_conta_o_tempo_daqui() {
        let chegou = Instant::now();
        let n = Noticia {
            estado: Some(EstadoDaMusica {
                comecou_em: 10_000,
                ..Default::default()
            }),
            agora: 25_000,
            chegou,
        };
        assert_eq!(n.posicao(chegou + Duration::from_secs(5)), 20.);
        assert_eq!(ponto_de_entrada(9., 200.), Duration::ZERO);
        assert_eq!(ponto_de_entrada(20., 200.), Duration::from_secs(20));
        // No finzinho, recomeçar é melhor que entrar para ouvir dois segundos.
        assert_eq!(ponto_de_entrada(198., 200.), Duration::ZERO);
    }

    #[test]
    fn o_cartao_diz_o_que_a_musica_e_agora() {
        let (a, b, c) = (item("a", None), item("b", None), item("c", None));
        let fila = estado(&[a.clone(), b.clone()]);
        let nasceu = Situacao::NaFila(3);
        assert_eq!(situacao(&b, nasceu, None), nasceu);
        assert_eq!(
            situacao(&a, nasceu, Some(&fila)),
            Situacao::Tocando { botoes: true }
        );
        assert_eq!(situacao(&b, nasceu, Some(&fila)), Situacao::NaFila(1));
        assert_eq!(situacao(&c, nasceu, Some(&fila)), Situacao::Tocou);
        assert_eq!(situacao(&a, nasceu, Some(&None)), Situacao::Tocou);
    }

    #[test]
    fn a_playlist_continua_depois_do_pedido_de_outro() {
        let p = PlaylistDoBot {
            id: "x".into(),
            quantas: 50,
            total: 125,
            ..Default::default()
        };
        let fila = estado(&[item("a", None), item("b", Some(("x", 4)))]);
        assert_eq!(
            situacao_da_lista(&p, Some(&fila)),
            SituacaoDaLista::NaFila {
                depois_de: 1,
                continua: true
            }
        );
        let fila = estado(&[item("b", Some(("x", 4)))]);
        assert!(matches!(
            situacao_da_lista(&p, Some(&fila)),
            SituacaoDaLista::Tocando {
                n: 4,
                botoes: true,
                ..
            }
        ));
        assert_eq!(situacao_da_lista(&p, Some(&None)), SituacaoDaLista::Tocou);
        assert_eq!(aviso_de_corte(&p).unwrap(), "só couberam 50 de 125");
    }

    #[test]
    fn os_textos() {
        assert_eq!(duracao(187.4), "3:07");
        assert_eq!(duracao(3729.), "1:02:09");
        let m = |autor: &str, titulo: &str| {
            nome_da_musica(&ItemDaMusica {
                autor: autor.into(),
                titulo: titulo.into(),
                ..Default::default()
            })
        };
        assert_eq!(
            m("Queen", "Queen - Bohemian Rhapsody"),
            "Queen - Bohemian Rhapsody"
        );
        assert_eq!(m("Queen", "Bohemian Rhapsody"), "Queen — Bohemian Rhapsody");
    }
}
