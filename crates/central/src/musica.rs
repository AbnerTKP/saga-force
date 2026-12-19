//! As filas do bot de música, uma por sala de voz, só na memória. O servidor não toca nada: guarda a
//! ordem e escolhe o anfitrião, que é quem na call toca por todos.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::Serialize;
use serde_json::{Value, json};

use crate::codigos::acaso;
use crate::erro::{Erro, Res, recusa};
use crate::js;
use crate::relogio::MINUTO;

pub const MAXIMO_NA_FILA: usize = 100;
pub const MAXIMO_POR_PLAYLIST: usize = 50;
const DURACAO_MAXIMA: f64 = 2.0 * 60.0 * 60.0;
/// Quanto uma música pode passar da própria duração antes de o servidor andar a fila por ela.
const FOLGA: i64 = MINUTO;
/// Call vazia por este tempo perde a fila.
const VAZIA: i64 = 20_000;
/// Anfitrião fora por este tempo perde o posto.
pub const AUSENTE: i64 = 10_000;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Pediu {
    pub id: i64,
    pub nome: String,
}

/// De que playlist a música veio, e a quantas ela é.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Lote {
    pub id: String,
    pub n: usize,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Item {
    pub id: String,
    pub titulo: String,
    pub autor: String,
    pub duracao: i64,
    pub capa: String,
    pub origem: &'static str,
    pub uid: String,
    pub pediu: Pediu,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lote: Option<Lote>,
}

impl Item {
    /// "Autor — Título", sem repetir o autor que já está no título.
    pub fn linha(&self) -> String {
        let ja_diz = self
            .titulo
            .to_lowercase()
            .contains(&self.autor.to_lowercase());
        if self.autor.is_empty() || ja_diz {
            self.titulo.clone()
        } else {
            format!("{} — {}", self.autor, self.titulo)
        }
    }
}

/// O app conversa com o YouTube; aqui só se confere que o que ele diz faz sentido.
fn validar(bruto: &Value, pediu: &Pediu) -> Res<Item> {
    let nao_reconheci = || recusa(400, "Não reconheci essa música.");
    let id = js::texto(bruto.get("id"));
    let do_youtube = id.len() == 11
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'));
    let titulo = js::comeco(&js::limpo(bruto.get("titulo")), 200).to_owned();
    if !do_youtube || titulo.is_empty() {
        return Err(nao_reconheci());
    }
    let duracao = arredondar(js::numero(bruto.get("duracao")));
    if duracao.is_nan() || duracao <= 0.0 {
        return Err(recusa(400, "Ao vivo não dá: a música precisa ter fim."));
    }
    if duracao > DURACAO_MAXIMA {
        return Err(recusa(400, "Passa de 2 horas. Escolha algo mais curto."));
    }
    let origem = match bruto.get("origem").and_then(Value::as_str) {
        Some("youtube") => "youtube",
        Some("spotify") => "spotify",
        _ => "busca",
    };
    Ok(Item {
        capa: format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg"),
        id,
        titulo,
        autor: js::comeco(&js::limpo(bruto.get("autor")), 120).to_owned(),
        duracao: duracao as i64,
        origem,
        uid: sortear_uid(),
        pediu: pediu.clone(),
        lote: None,
    })
}

/// De uma playlist, as que não dão para tocar ficam de fora sem reclamar.
fn validar_varias(brutas: Option<&Value>, pediu: &Pediu) -> Vec<Item> {
    let brutas = brutas.and_then(Value::as_array);
    brutas
        .into_iter()
        .flatten()
        .filter_map(|b| validar(b, pediu).ok())
        .collect()
}

/// `Math.round`: o meio vai para cima, inclusive nos negativos.
fn arredondar(n: f64) -> f64 {
    (n + 0.5).floor()
}

fn contagem(v: Option<&Value>) -> f64 {
    arredondar(js::numero(v)).max(0.0)
}

fn sortear_uid() -> String {
    const LETRAS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    acaso::<8>()
        .iter()
        .map(|b| char::from(LETRAS[usize::from(*b) % LETRAS.len()]))
        .collect()
}

#[derive(Debug)]
struct Playlist {
    nome: String,
    pediu: Pediu,
    quantas: usize,
    /// Quantas já entraram na fila.
    n: usize,
}

/// Nunca fica com a lista vazia: a fila que acaba sai do mapa.
#[derive(Debug)]
struct Fila {
    itens: Vec<Item>,
    anfitriao: i64,
    comecou_em: i64,
    sala_do_chat: i64,
    playlists: HashMap<String, Playlist>,
    vazia_desde: Option<i64>,
    ausente_desde: Option<i64>,
}

impl Fila {
    fn nova(anfitriao: i64, sala_do_chat: i64, agora: i64) -> Self {
        Fila {
            itens: Vec::new(),
            anfitriao,
            comecou_em: agora,
            sala_do_chat,
            playlists: HashMap::new(),
            vazia_desde: None,
            ausente_desde: None,
        }
    }

    /// Põe no fim as que ainda cabem, na playlist e na fila. Devolve as que entraram.
    fn empurrar(&mut self, id: &str, musicas: Vec<Item>) -> Vec<Item> {
        let espaco = MAXIMO_NA_FILA - self.itens.len();
        let Some(playlist) = self.playlists.get_mut(id) else {
            return Vec::new();
        };
        let cabem = espaco.min(playlist.quantas - playlist.n);
        let entram: Vec<Item> = musicas
            .into_iter()
            .take(cabem)
            .map(|m| {
                playlist.n += 1;
                Item {
                    pediu: playlist.pediu.clone(),
                    lote: Some(Lote {
                        id: id.to_owned(),
                        n: playlist.n,
                    }),
                    ..m
                }
            })
            .collect();
        self.itens.extend(entram.iter().cloned());
        entram
    }
}

/// O que está tocando numa sala, como estava na hora em que se perguntou.
#[derive(Debug, Clone)]
pub struct Vista {
    pub tocando: Item,
    pub fila: Vec<Item>,
    pub anfitriao: i64,
    pub comecou_em: i64,
    pub sala_do_chat: i64,
}

/// Quem pede música e em que sala de texto o bot responde.
#[derive(Debug, Clone)]
pub struct Pedido {
    pub pediu: Pediu,
    pub sala_do_chat: i64,
}

/// O que se conta no chat quando uma playlist entra.
#[derive(Debug, Clone, Serialize)]
pub struct PlaylistNova {
    pub id: String,
    pub nome: String,
    pub quantas: usize,
    pub total: Value,
    #[serde(rename = "maisDe")]
    pub mais_de: bool,
    pub duracao: Value,
    pub origem: &'static str,
    pub primeira: Item,
    pub posicao: usize,
}

#[derive(Debug)]
pub struct Tirada {
    pub nome: String,
    pub agora: Option<Item>,
}

#[derive(Debug, Default)]
pub struct Filas(Mutex<HashMap<i64, Fila>>);

fn nada_tocando() -> Erro {
    recusa(409, "Não tem nada tocando.")
}

fn fila_cheia() -> Erro {
    recusa(
        409,
        format!("A fila já tem {MAXIMO_NA_FILA} músicas. Espere andar um pouco."),
    )
}

/// Tira a que toca e começa a seguinte. Acabando a fila, ela some.
fn andar(salas: &mut HashMap<i64, Fila>, voz: i64, agora: i64) -> Option<Item> {
    let fila = salas.get_mut(&voz)?;
    fila.itens.remove(0);
    let seguinte = fila.itens.first().cloned();
    if seguinte.is_some() {
        fila.comecou_em = agora;
    } else {
        salas.remove(&voz);
    }
    seguinte
}

impl Filas {
    fn todas(&self) -> MutexGuard<'_, HashMap<i64, Fila>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn ver(&self, voz: i64) -> Option<Vista> {
        let salas = self.todas();
        let f = salas.get(&voz)?;
        let (tocando, fila) = f.itens.split_first()?;
        Some(Vista {
            tocando: tocando.clone(),
            fila: fila.to_vec(),
            anfitriao: f.anfitriao,
            comecou_em: f.comecou_em,
            sala_do_chat: f.sala_do_chat,
        })
    }

    /// Devolve a música e a posição dela: zero é "já está tocando".
    pub fn tocar(
        &self,
        voz: i64,
        bruto: Option<&Value>,
        pedido: &Pedido,
        agora: i64,
    ) -> Res<(Item, usize)> {
        let item = validar(bruto.unwrap_or(&Value::Null), &pedido.pediu)?;
        let mut salas = self.todas();
        let fila = salas
            .entry(voz)
            .or_insert_with(|| Fila::nova(pedido.pediu.id, pedido.sala_do_chat, agora));
        if fila.itens.len() >= MAXIMO_NA_FILA {
            return Err(fila_cheia());
        }
        fila.itens.push(item.clone());
        fila.sala_do_chat = pedido.sala_do_chat;
        Ok((item, fila.itens.len() - 1))
    }

    /// A playlist entra com as músicas que já vieram, e o resto chega por `acrescentar`.
    pub fn tocar_playlist(
        &self,
        voz: i64,
        lista: &Value,
        pedido: &Pedido,
        agora: i64,
    ) -> Res<PlaylistNova> {
        let musicas = validar_varias(lista.get("musicas"), &pedido.pediu);
        if musicas.is_empty() {
            return Err(recusa(400, "Nenhuma música dessa playlist dá para tocar."));
        }
        let mut salas = self.todas();
        let posicao = salas.get(&voz).map_or(0, |f| f.itens.len());
        if posicao >= MAXIMO_NA_FILA {
            return Err(fila_cheia());
        }
        let disse = contagem(lista.get("quantas"));
        let quantas = disse
            .max(musicas.len() as f64)
            .min((MAXIMO_NA_FILA - posicao).min(MAXIMO_POR_PLAYLIST) as f64);
        let fila = salas
            .entry(voz)
            .or_insert_with(|| Fila::nova(pedido.pediu.id, pedido.sala_do_chat, agora));
        fila.sala_do_chat = pedido.sala_do_chat;
        let id = sortear_uid();
        let nome = match js::comeco(&js::limpo(lista.get("nome")), 120) {
            "" => "Playlist".to_owned(),
            nome => nome.to_owned(),
        };
        fila.playlists.insert(
            id.clone(),
            Playlist {
                nome: nome.clone(),
                pediu: pedido.pediu.clone(),
                quantas: quantas as usize,
                n: 0,
            },
        );
        let itens = fila.empurrar(&id, musicas);
        // Cortada pelo limite, a duração que o app disse é a da lista inteira, e não serve.
        let duracao = if quantas < disse {
            itens.iter().map(|i| i.duracao as f64).sum()
        } else {
            contagem(lista.get("duracao")).min(quantas * DURACAO_MAXIMA)
        };
        let origem = match lista.get("origem").and_then(Value::as_str) {
            Some("spotify") => "spotify",
            _ => "youtube",
        };
        Ok(PlaylistNova {
            id,
            nome,
            quantas: quantas as usize,
            total: js::num(contagem(lista.get("total")).max(quantas)),
            mais_de: js::verdade(lista.get("maisDe")),
            duracao: js::num(duracao),
            origem,
            primeira: itens[0].clone(),
            posicao,
        })
    }

    /// O app que pediu a playlist continua mandando as músicas enquanto ela estiver `ativa`.
    pub fn acrescentar(&self, voz: i64, id: &str, brutas: Option<&Value>, quem: i64) -> Res<Value> {
        let mut salas = self.todas();
        let aberta = salas
            .get_mut(&voz)
            .and_then(|f| f.playlists.get(id).map(|p| p.pediu.clone()).map(|p| (f, p)));
        let Some((fila, pediu)) = aberta else {
            return Ok(json!({ "ativa": false, "entraram": 0 }));
        };
        if pediu.id != quem {
            return Err(recusa(403, "Essa playlist foi outra pessoa que pediu."));
        }
        let entraram = fila.empurrar(id, validar_varias(brutas, &pediu)).len();
        let falta = fila.playlists.get(id).is_some_and(|p| p.n < p.quantas);
        let ativa = falta && fila.itens.len() < MAXIMO_NA_FILA;
        Ok(json!({ "ativa": ativa, "entraram": entraram }))
    }

    /// Tira uma playlist inteira; sem dizer qual, a primeira que estiver na fila.
    pub fn tirar_playlist(&self, voz: i64, id: &str, agora: i64) -> Res<Tirada> {
        let mut salas = self.todas();
        let fila = salas.get_mut(&voz).ok_or_else(nada_tocando)?;
        let alvo = if id.is_empty() {
            let primeira = fila.itens.iter().find_map(|i| i.lote.as_ref());
            primeira.map(|l| l.id.clone())
        } else {
            Some(id.to_owned())
        };
        let nao_esta = || recusa(409, "Essa playlist não está mais na fila.");
        let alvo = alvo.ok_or_else(nao_esta)?;
        let e_dela = |i: &Item| i.lote.as_ref().is_some_and(|l| l.id == alvo);
        let playlist = fila.playlists.get(&alvo).ok_or_else(nao_esta)?;
        let nenhuma = !fila.itens.iter().any(e_dela);
        if nenhuma && playlist.n >= playlist.quantas {
            return Err(nao_esta());
        }
        let nome = playlist.nome.clone();
        let tocava = e_dela(&fila.itens[0]);
        fila.playlists.remove(&alvo);
        fila.itens.retain(|i| !e_dela(i));
        let seguinte = fila.itens.first().filter(|_| tocava).cloned();
        if fila.itens.is_empty() {
            salas.remove(&voz);
        } else if tocava {
            fila.comecou_em = agora;
        }
        Ok(Tirada {
            nome,
            agora: seguinte,
        })
    }

    pub fn nome_da_playlist(&self, voz: i64, id: &str) -> Option<String> {
        let salas = self.todas();
        Some(salas.get(&voz)?.playlists.get(id)?.nome.clone())
    }

    /// A que saiu e a que entrou no lugar.
    pub fn pular(&self, voz: i64, agora: i64) -> Res<(Item, Option<Item>)> {
        let mut salas = self.todas();
        let pulou = salas.get(&voz).ok_or_else(nada_tocando)?.itens[0].clone();
        let seguinte = andar(&mut salas, voz, agora);
        Ok((pulou, seguinte))
    }

    pub fn parar(&self, voz: i64) -> Res<()> {
        let tirou = self.todas().remove(&voz);
        tirou.map(|_| ()).ok_or_else(nada_tocando)
    }

    /// O anfitrião diz em que ponto está, e é por ele que os outros acertam a barra.
    pub fn comecou(
        &self,
        voz: i64,
        uid: &str,
        quem: i64,
        posicao: Option<&Value>,
        agora: i64,
    ) -> bool {
        let mut salas = self.todas();
        let Some(fila) = salas.get_mut(&voz) else {
            return false;
        };
        if fila.itens[0].uid != uid || fila.anfitriao != quem {
            return false;
        }
        let posicao = js::numero(posicao);
        let posicao = if posicao.is_nan() { 0.0 } else { posicao };
        let segundos = posicao.clamp(0.0, fila.itens[0].duracao as f64);
        fila.comecou_em = agora - (segundos * 1000.0).round() as i64;
        true
    }

    /// Acabou a música `uid`. Aviso de uma que já passou não anda a fila de novo.
    pub fn acabou(&self, voz: i64, uid: &str, quem: i64, agora: i64) -> Res<(bool, Option<Item>)> {
        let mut salas = self.todas();
        let Some(fila) = salas.get(&voz) else {
            return Ok((false, None));
        };
        if fila.itens[0].uid != uid {
            return Ok((false, Some(fila.itens[0].clone())));
        }
        if fila.anfitriao != quem {
            return Err(recusa(403, "Só quem está tocando avisa que acabou."));
        }
        Ok((true, andar(&mut salas, voz, agora)))
    }

    /// Chamado a cada leitura das salas: esvazia a fila da call vazia, troca o anfitrião que saiu e
    /// anda a música que passou da hora. Devolve a que começou, se alguma começou.
    pub fn conferir(
        &self,
        voz: i64,
        presentes: &[i64],
        capazes: &[i64],
        agora: i64,
    ) -> Option<Item> {
        let mut salas = self.todas();
        let fila = salas.get_mut(&voz)?;
        if presentes.is_empty() {
            let desde = *fila.vazia_desde.get_or_insert(agora);
            if agora - desde >= VAZIA {
                salas.remove(&voz);
            }
            return None;
        }
        fila.vazia_desde = None;
        if capazes.contains(&fila.anfitriao) {
            fila.ausente_desde = None;
        } else {
            let desde = *fila.ausente_desde.get_or_insert(agora);
            if let Some(novo) = capazes.first().filter(|_| agora - desde >= AUSENTE) {
                fila.anfitriao = *novo;
                fila.ausente_desde = None;
            }
        }
        let passou = agora > fila.comecou_em + fila.itens[0].duracao * 1000 + FOLGA;
        if passou {
            andar(&mut salas, voz, agora)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    const VOZ: i64 = 3;

    fn pedido(id: i64) -> Pedido {
        Pedido {
            pediu: Pediu {
                id,
                nome: format!("pessoa {id}"),
            },
            sala_do_chat: 9,
        }
    }

    fn musica(n: usize) -> Value {
        json!({"id": format!("abcdefgh{n:03}"), "titulo": format!("Música {n}"), "autor": "Banda",
               "duracao": 100, "origem": "youtube"})
    }

    fn tocar(filas: &Filas, n: usize) -> Item {
        filas.tocar(VOZ, Some(&musica(n)), &pedido(1), 0).unwrap().0
    }

    fn tocando(filas: &Filas) -> Option<String> {
        filas.ver(VOZ).map(|v| v.tocando.titulo)
    }

    fn motivo<T: std::fmt::Debug>(r: Res<T>) -> String {
        r.unwrap_err().to_string()
    }

    #[test]
    fn so_entra_musica_que_faz_sentido() {
        let filas = Filas::default();
        let ruins = [
            (
                json!({"id": "curto", "titulo": "x", "duracao": 10}),
                "Não reconheci",
            ),
            (
                json!({"id": "abcdefgh001", "titulo": " ", "duracao": 10}),
                "Não reconheci",
            ),
            (
                json!({"id": "abcdefgh001", "titulo": "x", "duracao": 0}),
                "Ao vivo",
            ),
            (json!({"id": "abcdefgh001", "titulo": "x"}), "Ao vivo"),
            (
                json!({"id": "abcdefgh001", "titulo": "x", "duracao": 7201}),
                "2 horas",
            ),
        ];
        for (ruim, porque) in ruins {
            let disse = motivo(filas.tocar(VOZ, Some(&ruim), &pedido(1), 0));
            assert!(disse.contains(porque), "{ruim}: {disse}");
        }
        assert!(filas.ver(VOZ).is_none());
        let item = tocar(&filas, 1);
        assert_eq!(
            item.capa,
            "https://i.ytimg.com/vi/abcdefgh001/hqdefault.jpg"
        );
        assert_eq!(item.linha(), "Banda — Música 1");
    }

    #[test]
    fn a_fila_anda_pula_e_acaba() {
        let filas = Filas::default();
        let um = tocar(&filas, 1);
        let dois = tocar(&filas, 2);
        assert_eq!(tocando(&filas).as_deref(), Some("Música 1"));
        assert!(filas.acabou(VOZ, &um.uid, 2, 5).is_err(), "só o anfitrião");
        let (andou, agora) = filas.acabou(VOZ, &um.uid, 1, 5).unwrap();
        assert!(andou && agora.as_ref() == Some(&dois));
        assert!(
            !filas.acabou(VOZ, &um.uid, 1, 6).unwrap().0,
            "aviso repetido"
        );
        let (pulou, agora) = filas.pular(VOZ, 7).unwrap();
        assert_eq!((pulou, agora), (dois, None));
        assert!(filas.pular(VOZ, 8).is_err());
        assert!(filas.parar(VOZ).is_err());
    }

    #[test]
    fn cem_e_o_teto() {
        let filas = Filas::default();
        for n in 0..MAXIMO_NA_FILA {
            tocar(&filas, n);
        }
        let disse = motivo(filas.tocar(VOZ, Some(&musica(1)), &pedido(1), 0));
        assert!(disse.contains("100 músicas"), "{disse}");
    }

    #[test]
    fn a_call_vazia_perde_a_fila_e_o_anfitriao_que_sai_perde_o_posto() {
        let filas = Filas::default();
        tocar(&filas, 1);
        assert!(filas.conferir(VOZ, &[2, 3], &[3], 0).is_none());
        assert_eq!(filas.ver(VOZ).unwrap().anfitriao, 1, "ainda pode voltar");
        filas.conferir(VOZ, &[2, 3], &[3], AUSENTE);
        assert_eq!(filas.ver(VOZ).unwrap().anfitriao, 3);
        filas.conferir(VOZ, &[], &[], 20_000);
        filas.conferir(VOZ, &[3], &[3], 30_000);
        filas.conferir(VOZ, &[], &[], 45_000);
        assert!(
            filas.ver(VOZ).is_some(),
            "a conta recomeça quando alguém volta"
        );
        filas.conferir(VOZ, &[], &[], 65_000);
        assert!(filas.ver(VOZ).is_none());
    }

    #[test]
    fn a_musica_que_passou_da_hora_anda_sozinha() {
        let filas = Filas::default();
        let um = tocar(&filas, 1);
        tocar(&filas, 2);
        assert!(filas.comecou(VOZ, &um.uid, 1, Some(&json!(40)), 100_000));
        assert_eq!(filas.ver(VOZ).unwrap().comecou_em, 60_000);
        assert!(!filas.comecou(VOZ, &um.uid, 2, None, 100_000));
        assert!(filas.conferir(VOZ, &[1], &[1], 220_000).is_none());
        let comecou = filas.conferir(VOZ, &[1], &[1], 220_001).unwrap();
        assert_eq!(comecou.titulo, "Música 2");
    }

    #[test]
    fn a_playlist_entra_aos_poucos_e_sai_inteira() {
        let filas = Filas::default();
        tocar(&filas, 99);
        let lista = json!({"nome": " Festa ", "quantas": 4, "total": 4, "duracao": 400,
                           "musicas": [musica(1), {"id": "x"}, musica(2)]});
        let p = filas.tocar_playlist(VOZ, &lista, &pedido(1), 0).unwrap();
        assert_eq!((p.nome.as_str(), p.quantas, p.posicao), ("Festa", 4, 1));
        assert_eq!((p.total, p.duracao), (json!(4), json!(400)));
        assert_eq!(
            p.primeira.lote,
            Some(Lote {
                id: p.id.clone(),
                n: 1
            })
        );

        let mais = json!([musica(3)]);
        assert!(filas.acrescentar(VOZ, &p.id, Some(&mais), 2).is_err());
        assert_eq!(
            filas.acrescentar(VOZ, &p.id, Some(&mais), 1).unwrap(),
            json!({"ativa": true, "entraram": 1})
        );
        let sobra = json!([musica(4), musica(5)]);
        assert_eq!(
            filas.acrescentar(VOZ, &p.id, Some(&sobra), 1).unwrap(),
            json!({"ativa": false, "entraram": 1})
        );
        assert_eq!(
            filas.acrescentar(VOZ, "outra", Some(&mais), 1).unwrap(),
            json!({"ativa": false, "entraram": 0})
        );

        let tirada = filas.tirar_playlist(VOZ, "", 5).unwrap();
        assert_eq!(tirada.nome, "Festa");
        assert_eq!(tirada.agora, None, "não era ela que tocava");
        assert_eq!(filas.ver(VOZ).unwrap().fila, []);
        assert!(filas.tirar_playlist(VOZ, &p.id, 6).is_err());
    }

    #[test]
    fn a_playlist_cortada_soma_so_o_que_entrou() {
        let filas = Filas::default();
        let musicas: Vec<Value> = (0..60).map(musica).collect();
        let lista = json!({"quantas": 300, "total": 900, "maisDe": true, "duracao": 99999,
                           "origem": "spotify", "musicas": musicas});
        let p = filas.tocar_playlist(VOZ, &lista, &pedido(1), 0).unwrap();
        assert_eq!(
            (p.quantas, p.nome.as_str()),
            (MAXIMO_POR_PLAYLIST, "Playlist")
        );
        assert_eq!((p.total, p.duracao), (json!(900), json!(5000)));
        assert!(p.mais_de && p.origem == "spotify");
        let tirada = filas.tirar_playlist(VOZ, &p.id, 1).unwrap();
        assert!(tirada.agora.is_none() && filas.ver(VOZ).is_none());
    }
}
