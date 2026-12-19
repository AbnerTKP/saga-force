//! As salas e as categorias, e o `/rooms`: a leitura que cada app repete a cada dois segundos.

use std::sync::Arc;

use serde_json::{Value, json};

use super::quem::{self, Aqui};
use super::{call, musica};
use crate::amigos;
use crate::categorias;
use crate::central::Central;
use crate::conversas;
use crate::erro::Res;
use crate::http::Pedido;
use crate::js;
use crate::mensagens::{self, Onde};
use crate::relogio::agora;
use crate::salas;

pub async fn todas(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let Aqui { servidor, eu, .. } = quem::membro(c, p)?;
    let lidas = mensagens::ler_marcadores(p.consulta("lidas").as_deref());
    let vivas = c.livekit.salas_vivas().await;

    let (acessos, daqui) = {
        let db = c.db();
        (
            salas::acessos(&db, servidor)?,
            salas::de(&db, servidor, &eu)?,
        )
    };
    let mut vistas = Vec::with_capacity(daqui.len());
    for s in &daqui {
        let gente = if s.de_voz() {
            call::participantes(c, servidor, s.id, &vivas).await?
        } else {
            Vec::new()
        };
        let nao_lidas = if s.de_texto() {
            let onde = Onde::Sala {
                servidor,
                sala: s.id,
            };
            let lida = lidas.get(&s.id).copied().unwrap_or(0.0);
            mensagens::contar_nao_lidas(&c.db(), onde, lida, eu.id)?
        } else {
            0
        };
        let mut vista = json!({
            "id": s.id,
            "name": s.nome,
            "tipo": s.tipo,
            "papel": s.papel,
            "categoriaId": s.categoria,
            "privada": s.privada != 0,
            "participants": gente.iter().map(|g| &g.visto).collect::<Vec<_>>(),
            "naoLidas": nao_lidas,
        });
        if s.privada != 0 {
            vista["cargos"] = json!(acessos.get(&s.id).map_or(&[][..], Vec::as_slice));
        }
        if s.de_voz() {
            vista["musica"] = musica::da_sala(c, servidor, s, &gente)?;
        }
        vistas.push(vista);
    }

    let lidas_das_conversas = mensagens::ler_marcadores(p.consulta("lidasConversas").as_deref());
    let db = c.db();
    let da_amizade = amigos::listar(&db, &c.atividades, eu.id)?;
    let ids: Vec<&Value> = da_amizade.amigos.iter().map(|a| &a["id"]).collect();
    // A Saga de antes do FORCE lê as mesas dos jogos daqui. Não há mais jogos, e vazias ela entende.
    let sem_mesas = json!({ "mesas": [], "convites": [] });
    Ok(json!({
        "servidorId": servidor,
        "agora": agora(),
        "rooms": vistas,
        "categorias": categorias::listar(&db, servidor)?,
        "jogos": sem_mesas,
        "damas": sem_mesas,
        "catan": sem_mesas,
        "garagem": [],
        "conversas": conversas::minhas(&db, &c.atividades, eu.id, &lidas_das_conversas)?,
        "amigos": { "pedidos": da_amizade.recebidos.len(), "ids": ids },
    }))
}

// --- salas --------------------------------------------------------------------------------------

pub async fn criar(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let Aqui { servidor, eu, .. } = quem::membro(c, p)?;
    let corpo = p.json().await?;
    Ok(json!({ "sala": salas::criar(&c.db(), servidor, &eu, &corpo)? }))
}

pub async fn renomear(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let Aqui { servidor, eu, .. } = quem::membro(c, p)?;
    let corpo = p.json().await?;
    let id = js::id(corpo.get("id"));
    let sala = salas::renomear(&c.db(), servidor, &eu, id, corpo.get("nome"))?;
    Ok(json!({ "sala": sala }))
}

pub async fn editar(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let Aqui { servidor, eu, .. } = quem::membro(c, p)?;
    let corpo = p.json().await?;
    Ok(json!({ "sala": salas::editar(&c.db(), servidor, &eu, &corpo)? }))
}

pub async fn apagar(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let Aqui { servidor, eu, .. } = quem::membro(c, p)?;
    let corpo = p.json().await?;
    salas::apagar(&c.db(), servidor, &eu, js::id(corpo.get("id")))
}

/// `salas` leva a categoria de cada uma; `ids` é a forma antiga, só com a ordem.
pub async fn ordenar(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let Aqui { servidor, eu, .. } = quem::membro(c, p)?;
    let corpo = p.json().await?;
    let itens = corpo
        .get("salas")
        .filter(|s| !s.is_null())
        .or_else(|| corpo.get("ids"));
    Ok(json!({ "salas": salas::reordenar(&c.db(), servidor, &eu, itens)? }))
}

// --- categorias ---------------------------------------------------------------------------------

pub async fn criar_categoria(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let Aqui { servidor, eu, .. } = quem::membro(c, p)?;
    let corpo = p.json().await?;
    let nova = categorias::criar(&c.db(), servidor, &eu, corpo.get("nome"))?;
    Ok(json!({ "categoria": nova }))
}

pub async fn renomear_categoria(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let Aqui { servidor, eu, .. } = quem::membro(c, p)?;
    let corpo = p.json().await?;
    let id = js::id(corpo.get("id"));
    let nova = categorias::renomear(&c.db(), servidor, &eu, id, corpo.get("nome"))?;
    Ok(json!({ "categoria": nova }))
}

pub async fn apagar_categoria(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let Aqui { servidor, eu, .. } = quem::membro(c, p)?;
    let corpo = p.json().await?;
    categorias::apagar(&c.db(), servidor, &eu, js::id(corpo.get("id")))
}

pub async fn ordenar_categorias(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let Aqui { servidor, eu, .. } = quem::membro(c, p)?;
    let corpo = p.json().await?;
    let novas = categorias::reordenar(&c.db(), servidor, &eu, corpo.get("ids"))?;
    Ok(json!({ "categorias": novas }))
}
