//! O servidor de que se é membro: nome, gente, cargos, convites e sons.

use std::sync::Arc;

use serde_json::{Map, Value, json};

use super::quem::{self, Aqui};
use crate::arquivos;
use crate::cargos;
use crate::central::Central;
use crate::erro::{Res, recusa};
use crate::http::Pedido;
use crate::js;
use crate::membros;
use crate::permissoes::PERMISSOES;
use crate::salas;
use crate::servidores;
use crate::sons;

pub fn ver(c: &Central, p: &Pedido) -> Res<Value> {
    let Aqui {
        conta, servidor, ..
    } = quem::membro(c, p)?;
    let db = c.db();
    let todas: Vec<Value> = salas::listar(&db, servidor)?
        .iter()
        .map(|s| salas::ver(&db, servidor, s.id))
        .collect::<Res<_>>()?;
    let gente: Vec<Value> = membros::listar(&db, servidor)?
        .iter()
        .map(|m| m.ver(&c.atividades))
        .collect();
    let permissoes: Map<String, Value> = PERMISSOES
        .iter()
        .map(|(nome, oque)| ((*nome).to_owned(), json!(oque)))
        .collect();
    Ok(json!({
        "servidor": servidores::buscar(&db, servidor)?,
        "salas": todas,
        "membros": gente,
        "cargos": cargos::listar(&db, servidor)?,
        "servidores": servidores::meus(&db, conta.id)?,
        "permissoes": permissoes,
    }))
}

pub async fn renomear(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let Aqui { servidor, eu, .. } = quem::membro(c, p)?;
    if !eu.pode("gerirServidor") {
        return Err(recusa(403, "Seu cargo não permite editar o servidor."));
    }
    let corpo = p.json().await?;
    let novo = servidores::renomear(&c.db(), servidor, corpo.get("nome"))?;
    Ok(json!({ "servidor": novo }))
}

// --- entrar e sair de servidores ----------------------------------------------------------------

pub fn meus(c: &Central, p: &Pedido) -> Res<Value> {
    let conta = quem::conta(c, p)?;
    Ok(json!({ "servidores": servidores::meus(&c.db(), conta.id)? }))
}

pub async fn criar(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let conta = quem::conta(c, p)?;
    let corpo = p.json().await?;
    let novo = servidores::criar(&c.db(), conta.id, corpo.get("nome"))?;
    Ok(json!({ "servidor": novo }))
}

pub async fn entrar(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let conta = quem::conta(c, p)?;
    let corpo = p.json().await?;
    let entrou = servidores::usar_convite(&c.db(), conta.id, corpo.get("codigo"))?;
    Ok(json!({ "servidor": entrou }))
}

pub fn sair(c: &Central, p: &Pedido) -> Res<Value> {
    let Aqui {
        conta, servidor, ..
    } = quem::membro(c, p)?;
    servidores::sair(&c.db(), servidor, conta.id)
}

pub async fn convidar(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let Aqui { servidor, eu, .. } = quem::membro(c, p)?;
    let corpo = p.json().await?;
    let convite = servidores::criar_convite(&c.db(), servidor, &eu, corpo.get("maxUsos"))?;
    Ok(json!({ "convite": convite }))
}

pub fn convites(c: &Central, p: &Pedido) -> Res<Value> {
    let Aqui { servidor, eu, .. } = quem::membro(c, p)?;
    if !eu.pode("gerirServidor") {
        return Err(recusa(403, "Seu cargo não permite ver os convites."));
    }
    Ok(json!({ "convites": servidores::listar_convites(&c.db(), servidor)? }))
}

// --- cargos -------------------------------------------------------------------------------------

pub async fn criar_cargo(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let Aqui { servidor, eu, .. } = quem::membro(c, p)?;
    let corpo = p.json().await?;
    Ok(json!({ "cargo": cargos::criar(&c.db(), servidor, &eu, &corpo)? }))
}

pub async fn editar_cargo(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let Aqui { servidor, eu, .. } = quem::membro(c, p)?;
    let corpo = p.json().await?;
    let id = js::id(corpo.get("id"));
    Ok(json!({ "cargo": cargos::editar(&c.db(), servidor, &eu, id, &corpo)? }))
}

pub async fn apagar_cargo(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let Aqui { servidor, eu, .. } = quem::membro(c, p)?;
    let corpo = p.json().await?;
    cargos::apagar(&c.db(), servidor, &eu, js::id(corpo.get("id")))
}

// --- sons ---------------------------------------------------------------------------------------

pub fn sons(c: &Central, p: &Pedido) -> Res<Value> {
    let Aqui { servidor, .. } = quem::membro(c, p)?;
    Ok(json!({ "sons": sons::listar(&c.db(), servidor)? }))
}

pub async fn subir_som(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let Aqui { servidor, eu, .. } = quem::membro(c, p)?;
    let nome = p.consulta("nome").unwrap_or_default();
    let bruto = p.binario(arquivos::LIMITE_DO_SOM, "O som").await?;
    let arquivo = c
        .a_parte(move |c| arquivos::salvar_som(&c.ajustes.arquivos, &bruto))
        .await?;
    let som = sons::adicionar(&c.db(), servidor, &eu, &nome, &arquivo)?;
    Ok(json!({ "som": som }))
}

pub async fn apagar_som(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let Aqui { servidor, eu, .. } = quem::membro(c, p)?;
    let corpo = p.json().await?;
    sons::remover(&c.db(), servidor, &eu, js::id(corpo.get("id")))
}
