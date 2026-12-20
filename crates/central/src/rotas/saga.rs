//! O painel do dono da Saga: todas as contas e todos os servidores.

use std::sync::Arc;

use serde_json::{Value, json};

use super::{call, quem};
use crate::central::Central;
use crate::erro::Res;
use crate::http::Pedido;
use crate::js;
use crate::membros;
use crate::participantes::em_call_por_sala;
use crate::plataforma;
use crate::registro::dizer;
use crate::relatos;
use crate::relogio::agora;

pub fn contas(c: &Central, p: &Pedido) -> Res<Value> {
    let eu = quem::conta(c, p)?;
    Ok(json!({ "contas": plataforma::listar_contas(&c.db(), eu.id)? }))
}

pub async fn berserk(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let eu = quem::conta(c, p)?;
    let corpo = p.json().await?;
    let ligado = js::verdade(corpo.get("berserk"));
    let alvo = js::id(corpo.get("alvo"));
    let conta = plataforma::definir_berserk(&c.db(), eu.id, alvo, ligado)?;
    Ok(json!({ "conta": conta }))
}

pub async fn recuperacao(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let eu = quem::conta(c, p)?;
    let corpo = p.json().await?;
    let alvo = js::id(corpo.get("alvo"));
    let emitida = c
        .com_senha(move |c| {
            plataforma::emitir_recuperacao(&c.banco, eu.id, alvo, corpo.get("senha"))
        })
        .await?;
    // Quem emitiu e para quem, e nunca o código.
    dizer(&format!(
        "recuperação: código emitido para {} por {}",
        emitida.apelido, eu.apelido
    ));
    Ok(emitida.resposta)
}

pub fn relatos(c: &Central, p: &Pedido) -> Res<Value> {
    let eu = quem::conta(c, p)?;
    Ok(json!({ "relatos": relatos::listar(&c.db(), eu.id)? }))
}

pub fn registro_do_relato(c: &Central, p: &Pedido) -> Res<Value> {
    let eu = quem::conta(c, p)?;
    let id = js::id_do_texto(p.consulta("id").as_deref());
    Ok(json!({ "registro": relatos::registro(&c.db(), eu.id, id)? }))
}

pub async fn decidir_relato(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let eu = quem::conta(c, p)?;
    let corpo = p.json().await?;
    let id = js::id(corpo.get("id"));
    let relato = relatos::decidir(&c.db(), eu.id, id, corpo.get("estado"), agora())?;
    Ok(json!({ "relato": relato }))
}

pub async fn servidores(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let eu = quem::conta(c, p)?;
    plataforma::exigir_dono_da_saga(&c.db(), eu.id)?;
    let em_call = em_call_por_sala(&c.livekit.salas_vivas().await);
    let todos = plataforma::listar_servidores(&c.db(), eu.id, &em_call)?;
    Ok(json!({ "servidores": todos }))
}

pub async fn servidor(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let eu = quem::conta(c, p)?;
    plataforma::exigir_dono_da_saga(&c.db(), eu.id)?;
    let vivas = c.livekit.salas_vivas().await;
    let id = js::id_do_texto(p.consulta("id").as_deref());
    let em_call = em_call_por_sala(&vivas);
    let mut visto = plataforma::ver_servidor(&c.db(), eu.id, id, &em_call)?;
    for sala in visto["salas"].as_array_mut().into_iter().flatten() {
        let gente = if sala["tipo"] == "voz" {
            call::participantes(c, id, js::id(sala.get("id")), &vivas).await?
        } else {
            Vec::new()
        };
        sala["naCall"] = gente.into_iter().map(|g| g.visto).collect();
    }
    visto["membros"] = membros::listar(&c.db(), id)?
        .iter()
        .map(|m| m.ver(&c.atividades))
        .collect();
    Ok(json!({ "servidor": visto }))
}
