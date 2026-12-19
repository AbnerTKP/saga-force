//! O que se escreveu depois de `/tocar`: um link que se sabe tocar, ou o nome de uma música.

use crate::Erro;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Pedido {
    Youtube {
        id: String,
    },
    Spotify {
        url: String,
    },
    ListaDoYoutube {
        url: String,
        a_partir_de: Option<String>,
    },
    ListaDoSpotify {
        url: String,
    },
    Busca(String),
}

/// Só os pedaços do endereço que interessam. Nada dele é usado como veio: os pedidos são montados
/// aqui, com os identificadores conferidos.
struct Endereco<'a> {
    host: String,
    caminho: &'a str,
    consulta: &'a str,
}

impl<'a> Endereco<'a> {
    fn ler(link: &'a str) -> Option<Self> {
        let resto = link.split_once("://")?.1;
        let resto = resto.split('#').next()?;
        let (antes, consulta) = resto.split_once('?').unwrap_or((resto, ""));
        let (host, caminho) = antes.split_once('/').unwrap_or((antes, ""));
        Some(Self {
            host: host.to_lowercase(),
            caminho,
            consulta,
        })
    }

    fn pedaco(&self, n: usize) -> Option<&'a str> {
        self.caminho.split('/').nth(n)
    }

    fn valor(&self, nome: &str) -> Option<&'a str> {
        let pares = self.consulta.split('&').filter_map(|p| p.split_once('='));
        pares.into_iter().find(|(n, _)| *n == nome).map(|(_, v)| v)
    }

    fn do_youtube(&self) -> bool {
        self.host == "youtu.be" || self.host == "youtube.com" || self.host.ends_with(".youtube.com")
    }

    fn video(&self) -> Option<&'a str> {
        let id = if self.host == "youtu.be" {
            self.pedaco(0)
        } else if self.do_youtube() {
            match self.pedaco(0)? {
                "watch" => self.valor("v"),
                "shorts" | "live" | "embed" => self.pedaco(1),
                _ => None,
            }
        } else {
            None
        };
        id.filter(|id| id_de_video(id))
    }
}

fn so_letras(texto: &str) -> bool {
    let vale = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    texto.chars().all(vale)
}

pub(crate) fn id_de_video(id: &str) -> bool {
    id.len() == 11 && so_letras(id)
}

/// O link no meio do que se escreveu, com ou sem o `https://` na frente.
fn link_do_texto(texto: &str) -> Option<String> {
    let palavras = || texto.split_whitespace();
    if let Some(link) = palavras().find_map(|p| {
        let onde = p.find("https://").or_else(|| p.find("http://"))?;
        Some(p[onde..].to_owned())
    }) {
        return Some(link);
    }
    let primeira = palavras().next()?;
    let minuscula = primeira.to_lowercase();
    let sem_prefixo = ["www.", "m.", "music."]
        .iter()
        .find_map(|p| minuscula.strip_prefix(p))
        .unwrap_or(&minuscula);
    ["youtube.com/", "youtu.be/", "open.spotify.com/"]
        .iter()
        .any(|s| sem_prefixo.starts_with(s))
        .then(|| format!("https://{primeira}"))
}

impl Pedido {
    pub(crate) fn ler(texto: &str) -> Result<Self, Erro> {
        let texto = texto.trim();
        if texto.is_empty() {
            return Err(Erro::diga(
                "Diga o que tocar: um link do YouTube ou do Spotify, ou o nome da música.",
            ));
        }
        let Some(link) = link_do_texto(texto) else {
            return Ok(Self::Busca(texto.chars().take(200).collect()));
        };
        let nao_sei = "Esse link eu não sei tocar. Mande um do YouTube ou do Spotify, ou o nome da \
                       música.";
        let onde = Endereco::ler(&link).ok_or_else(|| Erro::diga(nao_sei))?;
        if onde.host == "open.spotify.com" {
            return Self::do_spotify(&onde).ok_or_else(|| {
                Erro::diga(
                    "Esse link do Spotify eu não sei tocar. Mande uma música, um álbum ou uma \
                     playlist.",
                )
            });
        }
        let video = onde.video().map(str::to_owned);
        let lista = onde.valor("list").filter(|_| onde.do_youtube());
        // O mix é infinito e feito na hora, e as outras são da conta de quem mandou. As de rádio
        // oficial começam igual ao mix, mas são listas comuns.
        let so_dele = |l: &str| {
            (l.starts_with("RD") && !l.starts_with("RDCLAK5uy_")) || matches!(l, "WL" | "LL" | "LM")
        };
        let aberta = lista
            .filter(|l| (10..=80).contains(&l.len()) && so_letras(l))
            .filter(|l| !so_dele(l));
        if let Some(lista) = aberta {
            return Ok(Self::ListaDoYoutube {
                url: format!("https://www.youtube.com/playlist?list={lista}"),
                a_partir_de: video,
            });
        }
        match video {
            Some(id) => Ok(Self::Youtube { id }),
            None if lista.is_some_and(so_dele) => Err(Erro::diga(
                "Essa lista só existe na sua conta do YouTube. Mande o link de um vídeo ou de uma \
                 playlist pública.",
            )),
            None => Err(Erro::diga(nao_sei)),
        }
    }

    fn do_spotify(onde: &Endereco) -> Option<Self> {
        let pedacos = onde.caminho.split('/');
        let mut pedacos = pedacos.skip_while(|p| p.starts_with("intl-"));
        let (que, id) = (pedacos.next()?, pedacos.next()?);
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
            return None;
        }
        match que {
            "track" => Some(Self::Spotify {
                url: format!("https://open.spotify.com/track/{id}"),
            }),
            // A página de incorporar traz nome, artista e duração; a comum, só os links.
            "album" | "playlist" => Some(Self::ListaDoSpotify {
                url: format!("https://open.spotify.com/embed/{que}/{id}"),
            }),
            _ => None,
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    const ID: &str = "dQw4w9WgXcQ";

    fn ler(texto: &str) -> Pedido {
        Pedido::ler(texto).unwrap()
    }

    #[test]
    fn todo_link_de_video() {
        let video = Pedido::Youtube { id: ID.into() };
        for link in [
            format!("https://www.youtube.com/watch?v={ID}"),
            format!("https://youtu.be/{ID}?si=abc"),
            format!("youtu.be/{ID}"),
            format!("http://m.youtube.com/watch?app=desktop&v={ID}&t=3s"),
            format!("https://music.youtube.com/watch?v={ID}"),
            format!("https://www.youtube.com/shorts/{ID}"),
            format!("toca essa https://youtu.be/{ID} por favor"),
            // O mix e as listas da conta de quem mandou não se abrem: toca só o vídeo.
            format!("https://www.youtube.com/watch?v={ID}&list=RD{ID}"),
            format!("https://www.youtube.com/watch?v={ID}&list=WL"),
        ] {
            assert_eq!(ler(&link), video, "{link}");
        }
    }

    #[test]
    fn listas() {
        let lista = "PLabcdefghijk";
        assert_eq!(
            ler(&format!("https://www.youtube.com/playlist?list={lista}")),
            Pedido::ListaDoYoutube {
                url: format!("https://www.youtube.com/playlist?list={lista}"),
                a_partir_de: None
            }
        );
        assert_eq!(
            ler(&format!(
                "https://www.youtube.com/watch?v={ID}&list={lista}"
            )),
            Pedido::ListaDoYoutube {
                url: format!("https://www.youtube.com/playlist?list={lista}"),
                a_partir_de: Some(ID.into())
            }
        );
        assert_eq!(
            ler("https://open.spotify.com/intl-pt/playlist/37i9dQ?si=1"),
            Pedido::ListaDoSpotify {
                url: "https://open.spotify.com/embed/playlist/37i9dQ".into()
            }
        );
        assert_eq!(
            ler("open.spotify.com/track/4uLU6h"),
            Pedido::Spotify {
                url: "https://open.spotify.com/track/4uLU6h".into()
            }
        );
    }

    #[test]
    fn o_resto_e_nome_ou_recusa() {
        assert_eq!(
            ler("daft punk one more time"),
            Pedido::Busca("daft punk one more time".into())
        );
        for link in [
            "",
            "https://exemplo.com/musica.mp3",
            "https://open.spotify.com/artist/abc",
            "https://www.youtube.com/playlist?list=WL",
            "https://www.youtube.com/@canal",
            "https://www.youtube.com/watch?v=curto",
        ] {
            assert!(Pedido::ler(link).is_err(), "{link}");
        }
    }
}
