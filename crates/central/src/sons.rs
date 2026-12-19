//! O soundboard do servidor.

use serde_json::{Value, json};

use crate::banco::Db;
use crate::erro::{Res, recusa};
use crate::js;
use crate::membros::Membro;
use crate::permissoes::{Veredito, pode_mexer_nos_sons};
use crate::relogio::agora;
pub use crate::repositorios::sons::Som;
use crate::repositorios::{cargos, sons as tabela};

pub fn listar(db: &Db, servidor: i64) -> Res<Vec<Som>> {
    Ok(tabela::listar(db, servidor)?)
}

fn posso(db: &Db, servidor: i64, quem: &Membro) -> Res<Veredito> {
    let niveis = cargos::niveis(db, servidor)?;
    Ok(pode_mexer_nos_sons(
        quem.cargo.as_ref(),
        niveis.iter().map(|c| c.nivel),
    ))
}

pub fn adicionar(
    db: &Db,
    servidor: i64,
    quem: &Membro,
    nome: &str,
    arquivo: &str,
) -> Res<Option<Som>> {
    posso(db, servidor, quem)?
        .map_err(|motivo| recusa(403, format!("Não dá para subir sons: {motivo}.")))?;
    let limpo = js::aparar(nome);
    if !js::letras_numa_linha(limpo, 1, 40) {
        return Err(recusa(400, "Dê um nome ao som, de 1 a 40 caracteres."));
    }
    if tabela::tem_o_nome(db, servidor, limpo)? {
        return Err(recusa(409, "Já existe um som com esse nome."));
    }
    let id = tabela::inserir(db, servidor, limpo, arquivo, quem.id, agora())?;
    Ok(tabela::buscar(db, servidor, id)?)
}

pub fn remover(db: &Db, servidor: i64, quem: &Membro, id: i64) -> Res<Value> {
    posso(db, servidor, quem)?
        .map_err(|motivo| recusa(403, format!("Não dá para apagar sons: {motivo}.")))?;
    if tabela::apagar(db, servidor, id)? == 0 {
        return Err(recusa(404, "Esse som não existe."));
    }
    Ok(json!({ "ok": true }))
}
