//! O bot de música: os comandos do chat, os botões da call e o que o anfitrião conta.

use std::sync::Arc;

use serde_json::{Value, json};

use super::call::{self, NaCall};
use super::quem::{self, Aqui};
use crate::banco::Db;
use crate::central::Central;
use crate::erro::{Erro, Res, recusa, recusa_de};
use crate::http::Pedido;
use crate::js;
use crate::membros::{self, Membro};
use crate::mensagens;
use crate::musica::{Item, Pedido as PedidoDeMusica, Pediu};
use crate::participantes::identidade;
use crate::registro::avisar;
use crate::relogio::agora;
use crate::salas::{self, Sala};

/// Quantas músicas da fila cabem no cartão.
const NO_CARTAO: usize = 20;

/// A recusa que o app pinta como do bot, e não como erro.
pub fn recusa_do_bot(status: u16, mensagem: &str) -> Erro {
    recusa_de("musica", status, mensagem)
}

// --- as falas -----------------------------------------------------------------------------------

/// A sala no cartão. O cartão fica numa sala de texto que pode ter mais gente do que a de voz: o nome
/// da privada não sai de dentro dela.
fn sala_do_bot(voz: &Sala) -> Value {
    json!({ "id": voz.id, "nome": (voz.privada == 0).then_some(&voz.nome) })
}

fn na_sala(voz: &Sala) -> String {
    if voz.privada == 0 {
        format!("na {}", voz.nome)
    } else {
        "na call".to_owned()
    }
}

fn tocando_agora(voz: &Sala, item: &Item) -> String {
    format!("♪ Tocando agora {}: {}", na_sala(voz), item.linha())
}

/// O cartão e o texto de quem pulou. A música seguinte de uma playlist não ganha cartão próprio.
fn do_pulo(pulou: &Item, seguinte: Option<&Item>, voz: &Sala) -> (Value, String) {
    match seguinte {
        Some(item) if item.lote.is_none() => (
            json!({
                "tipo": "tocando", "cmd": "pular", "item": item, "pulou": pulou.titulo,
                "sala": sala_do_bot(voz),
            }),
            tocando_agora(voz, item),
        ),
        _ => {
            let fim = if seguinte.is_some() {
                ""
            } else {
                " A fila acabou."
            };
            so_texto("pular", format!("Pulei \"{}\".{fim}", pulou.titulo))
        }
    }
}

fn so_texto(comando: &str, texto: String) -> (Value, String) {
    let bot = json!({ "tipo": "texto", "cmd": comando, "texto": texto });
    (bot, texto)
}

/// Fala sem ninguém ter pedido nada. Não conseguindo, a música continua: registra e segue.
fn falar(db: &Db, servidor: i64, quem: &Membro, sala: i64, bot: &Value, texto: &str) {
    if let Err(e) = mensagens::enviar_do_bot(db, servidor, quem, sala, texto, bot) {
        avisar(&format!("[musica] o bot não conseguiu falar: {e}"));
    }
}

/// Conta que a música andou sozinha, em nome de quem a pediu. De uma playlist, só a primeira.
fn anunciar(c: &Central, db: &Db, servidor: i64, voz: &Sala, item: &Item) -> Res<()> {
    let quem = membros::buscar(db, servidor, item.pediu.id)?;
    let livre = quem.filter(|q| membros::impedimento(Some(q), agora()).is_none());
    let (Some(fila), Some(quem)) = (c.filas.ver(voz.id), livre) else {
        return Ok(());
    };
    let (bot, texto) = match &item.lote {
        Some(lote) if lote.n > 1 => return Ok(()),
        Some(lote) => {
            let nome = c.filas.nome_da_playlist(voz.id, &lote.id);
            let texto = format!(
                "♪ Começou a playlist \"{}\" {}.",
                nome.as_deref().unwrap_or("Playlist"),
                na_sala(voz)
            );
            (json!({ "tipo": "texto", "texto": texto }), texto)
        }
        None => (
            json!({ "tipo": "tocando", "item": item, "sala": sala_do_bot(voz) }),
            tocando_agora(voz, item),
        ),
    };
    falar(db, servidor, &quem, fila.sala_do_chat, &bot, &texto);
    Ok(())
}

// --- o estado -----------------------------------------------------------------------------------

fn estado(c: &Central, voz: i64) -> Value {
    c.filas.ver(voz).map_or(Value::Null, |f| {
        json!({
            "tocando": f.tocando,
            "fila": f.fila,
            "comecouEm": f.comecou_em,
            "anfitriao": identidade(f.anfitriao),
        })
    })
}

/// A música de uma sala, depois de conferir a fila contra quem está na call.
pub fn da_sala(c: &Central, servidor: i64, voz: &Sala, gente: &[NaCall]) -> Res<Value> {
    if !c.livekit.salas_falharam() {
        // Quem pode tocar música vem primeiro: é dali que sai o próximo anfitrião.
        let mut daqui: Vec<(&NaCall, i64)> =
            gente.iter().filter_map(|g| Some((g, g.usuario?))).collect();
        daqui.sort_by_key(|(g, _)| !g.pode("tocarMusica"));
        let presentes: Vec<i64> = daqui.iter().map(|(_, id)| *id).collect();
        let capazes: Vec<i64> = daqui
            .iter()
            .filter(|(g, _)| g.toca_musica)
            .map(|(_, id)| *id)
            .collect();
        if let Some(item) = c.filas.conferir(voz.id, &presentes, &capazes, agora()) {
            anunciar(c, &c.db(), servidor, voz, &item)?;
        }
    }
    Ok(estado(c, voz.id))
}

/// A sala de voz que a pessoa vê.
fn sala_de_voz(db: &Db, servidor: i64, eu: &Membro, id: i64) -> Res<Sala> {
    salas::visivel(db, servidor, eu, id)?
        .filter(Sala::de_voz)
        .ok_or_else(|| recusa(404, "Essa sala não existe."))
}

fn exigir_permissao(eu: &Membro) -> Res<()> {
    if eu.pode("tocarMusica") {
        Ok(())
    } else {
        Err(recusa_do_bot(
            403,
            "Seu cargo não pode pôr música. Peça ao dono do servidor a permissão \"Tocar música\".",
        ))
    }
}

fn nada_tocando() -> Erro {
    recusa_do_bot(409, "Não tem nada tocando.")
}

/// Dois que apertam "pular" juntos querem pular a mesma música, e não duas.
fn exigir_a_mesma(uid: Option<&Value>, tocando: Option<&str>) -> Res<()> {
    match (uid.filter(|u| js::verdade(Some(u))), tocando) {
        (Some(uid), Some(tocando)) if uid.as_str() != Some(tocando) => Err(recusa_do_bot(
            409,
            "Essa música já tinha acabado — não pulei a seguinte.",
        )),
        _ => Ok(()),
    }
}

// --- as rotas -----------------------------------------------------------------------------------

pub async fn ver(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let Aqui { servidor, eu, .. } = quem::membro(c, p)?;
    let id = js::id_do_texto(p.consulta("sala").as_deref());
    let voz = sala_de_voz(&c.db(), servidor, &eu, id)?;
    let vivas = c.livekit.salas_vivas().await;
    let gente = call::participantes(c, servidor, voz.id, &vivas).await?;
    Ok(json!({ "musica": da_sala(c, servidor, &voz, &gente)?, "agora": agora() }))
}

/// Um comando escrito no chat. O bot responde ali mesmo, com um cartão em nome de quem pediu.
pub async fn comandar(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let Aqui { servidor, eu, .. } = quem::membro(c, p)?;
    quem::exigir_livre(&eu)?;
    let corpo = p.json().await?;
    let chat = salas::visivel(&c.db(), servidor, &eu, js::id(corpo.get("sala")))?
        .ok_or_else(|| recusa(404, "Essa sala não existe."))?;
    if !chat.de_texto() || chat.de_notas() {
        return Err(recusa(400, "Os comandos do bot são numa sala de texto."));
    }
    let comando = corpo
        .get("comando")
        .and_then(Value::as_str)
        .filter(|c| matches!(*c, "tocar" | "pular" | "parar" | "fila" | "tirar"))
        .ok_or_else(|| recusa(400, "Esse comando não existe."))?;
    if comando != "fila" {
        exigir_permissao(&eu)?;
    }
    let voz = call::minha_sala(c, servidor, eu.id).await?;
    let pedido = PedidoDeMusica {
        pediu: Pediu {
            id: eu.id,
            nome: eu.nome.clone(),
        },
        sala_do_chat: chat.id,
    };
    let agora = agora();
    let na = na_sala(&voz);
    let sala = sala_do_bot(&voz);
    let lista = corpo.get("lista").filter(|l| js::verdade(Some(l)));
    let mut playlist = Value::Null;
    let (bot, texto) = match (comando, lista) {
        ("tocar", Some(lista)) => {
            let nova = c.filas.tocar_playlist(voz.id, lista, &pedido, agora)?;
            playlist = nova.id.clone().into();
            let musicas = if nova.quantas == 1 {
                "música"
            } else {
                "músicas"
            };
            let texto = format!(
                "♪ Playlist \"{}\" na fila {na}: {} {musicas}.",
                nova.nome, nova.quantas
            );
            let mut cartao = json!(nova);
            cartao["sala"] = sala;
            cartao["pediu"] = json!(pedido.pediu);
            let bot =
                json!({ "tipo": "texto", "cmd": "tocar", "texto": texto, "playlist": cartao });
            (bot, texto)
        }
        ("tocar", None) => {
            let musica = corpo.get("musica");
            let (item, posicao) = c.filas.tocar(voz.id, musica, &pedido, agora)?;
            if posicao == 0 {
                let texto = tocando_agora(&voz, &item);
                let bot = json!({ "tipo": "tocando", "cmd": "tocar", "item": item, "sala": sala });
                (bot, texto)
            } else {
                let texto = format!("♪ Na fila {na} ({posicao}ª): {}", item.linha());
                let bot = json!({
                    "tipo": "na-fila", "cmd": "tocar", "item": item, "posicao": posicao,
                    "sala": sala,
                });
                (bot, texto)
            }
        }
        ("tirar", _) => {
            let qual = js::texto(corpo.get("playlist"));
            let tirada = c.filas.tirar_playlist(voz.id, &qual, agora)?;
            let fim = match &tirada.agora {
                _ if c.filas.ver(voz.id).is_none() => " A fila acabou.".to_owned(),
                Some(item) => format!(" Agora: {}.", item.linha()),
                None => String::new(),
            };
            so_texto(
                "tirar",
                format!("Tirei a playlist \"{}\" da fila.{fim}", tirada.nome),
            )
        }
        ("pular", _) => {
            let tocando = c.filas.ver(voz.id).map(|f| f.tocando.uid);
            exigir_a_mesma(corpo.get("uid"), tocando.as_deref())?;
            let (pulou, seguinte) = c.filas.pular(voz.id, agora)?;
            do_pulo(&pulou, seguinte.as_ref(), &voz)
        }
        ("parar", _) => {
            c.filas.parar(voz.id)?;
            so_texto("parar", "Parei a música e limpei a fila.".to_owned())
        }
        _ => {
            let f = c.filas.ver(voz.id).ok_or_else(nada_tocando)?;
            let mostra = &f.fila[..f.fila.len().min(NO_CARTAO)];
            let linhas: Vec<String> = std::iter::once(&f.tocando)
                .chain(mostra)
                .map(Item::linha)
                .collect();
            let da = if voz.privada == 0 {
                format!("da {}", voz.nome)
            } else {
                "da call".to_owned()
            };
            let bot = json!({
                "tipo": "fila",
                "cmd": "fila",
                "tocando": f.tocando,
                "fila": mostra,
                "mais": f.fila.len() - mostra.len(),
                "tocouSegundos": ((agora - f.comecou_em) as f64 / 1000.0).round() as i64,
                "sala": sala,
            });
            (bot, format!("♪ Fila {da}: {}", linhas.join(" · ")))
        }
    };
    let mensagem = mensagens::enviar_do_bot(&c.db(), servidor, &eu, chat.id, &texto, &bot)?;
    Ok(json!({
        "mensagem": mensagem,
        "musica": estado(c, voz.id),
        "sala": { "id": voz.id },
        "agora": agora,
        "playlist": playlist,
    }))
}

/// O resto de uma playlist, que o app de quem pediu vai achando e mandando.
pub async fn acrescentar(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let Aqui { servidor, eu, .. } = quem::membro(c, p)?;
    quem::exigir_livre(&eu)?;
    let corpo = p.json().await?;
    let voz = sala_de_voz(&c.db(), servidor, &eu, js::id(corpo.get("sala")))?;
    exigir_permissao(&eu)?;
    let qual = js::texto(corpo.get("playlist"));
    let mut r = c
        .filas
        .acrescentar(voz.id, &qual, corpo.get("musicas"), eu.id)?;
    r["musica"] = estado(c, voz.id);
    r["agora"] = agora().into();
    Ok(r)
}

/// O anfitrião conta que a música chegou ao fim, ou que não conseguiu tocá-la.
pub async fn acabou(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let Aqui { servidor, eu, .. } = quem::membro(c, p)?;
    let corpo = p.json().await?;
    let db = c.db();
    let voz = sala_de_voz(&db, servidor, &eu, js::id(corpo.get("sala")))?;
    let antes = c.filas.ver(voz.id);
    let uid = js::texto(corpo.get("uid"));
    let (andou, seguinte) = c.filas.acabou(voz.id, &uid, eu.id, agora())?;
    if andou {
        if let Some(antes) = antes.filter(|_| js::verdade(corpo.get("erro"))) {
            let texto = format!("Não consegui tocar \"{}\" — pulei.", antes.tocando.titulo);
            let bot = json!({ "tipo": "texto", "texto": texto });
            falar(&db, servidor, &eu, antes.sala_do_chat, &bot, &texto);
        }
        if let Some(item) = seguinte {
            anunciar(c, &db, servidor, &voz, &item)?;
        }
    }
    Ok(json!({ "musica": estado(c, voz.id), "agora": agora() }))
}

/// Os botões da call. Quem pode desconectar gente também pode tirar o bot, sem estar na call.
pub async fn agir(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let Aqui { servidor, eu, .. } = quem::membro(c, p)?;
    quem::exigir_livre(&eu)?;
    let corpo = p.json().await?;
    let voz = sala_de_voz(&c.db(), servidor, &eu, js::id(corpo.get("sala")))?;
    let pular = match corpo.get("acao").and_then(Value::as_str) {
        Some("pular") => true,
        Some("parar") => false,
        _ => return Err(recusa(400, "Essa ação não existe.")),
    };
    let moderacao = !pular && eu.pode("desconectar");
    if !moderacao && !eu.pode("tocarMusica") {
        return Err(recusa_do_bot(
            403,
            if pular {
                "Seu cargo não pode pular música."
            } else {
                "Seu cargo não pode tirar o bot da call."
            },
        ));
    }
    if !moderacao && call::minha_sala(c, servidor, eu.id).await?.id != voz.id {
        return Err(recusa_do_bot(
            409,
            "Só dá para mexer na música da call em que você está.",
        ));
    }
    let antes = c.filas.ver(voz.id).ok_or_else(nada_tocando)?;
    let (bot, texto) = if pular {
        exigir_a_mesma(corpo.get("uid"), Some(&antes.tocando.uid))?;
        let (pulou, seguinte) = c.filas.pular(voz.id, agora())?;
        do_pulo(&pulou, seguinte.as_ref(), &voz)
    } else {
        c.filas.parar(voz.id)?;
        so_texto(
            "parar",
            format!("{} tirou o bot da call e limpou a fila.", eu.nome),
        )
    };
    falar(&c.db(), servidor, &eu, antes.sala_do_chat, &bot, &texto);
    Ok(json!({ "musica": estado(c, voz.id), "agora": agora() }))
}

pub async fn comecou(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let Aqui { servidor, eu, .. } = quem::membro(c, p)?;
    let corpo = p.json().await?;
    let voz = sala_de_voz(&c.db(), servidor, &eu, js::id(corpo.get("sala")))?;
    let uid = js::texto(corpo.get("uid"));
    let posicao = corpo.get("posicao");
    Ok(json!({ "ok": c.filas.comecou(voz.id, &uid, eu.id, posicao, agora()) }))
}
