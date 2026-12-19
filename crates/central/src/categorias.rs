//! As categorias da barra. Quem gere as salas gere as categorias.

use std::collections::HashSet;

use serde_json::{Value, json};

use crate::banco::Db;
use crate::erro::{Res, recusa};
use crate::js;
use crate::membros::Membro;
use crate::relogio::agora;
pub use crate::repositorios::categorias::Categoria;
use crate::repositorios::{categorias as tabela, salas as tabela_de_salas};
use crate::salas::{exigir_gestao, lista};

pub fn listar(db: &Db, servidor: i64) -> Res<Vec<Categoria>> {
    Ok(tabela::listar(db, servidor)?)
}

fn exigir(db: &Db, servidor: i64, id: i64) -> Res<Categoria> {
    tabela::buscar(db, servidor, id)?.ok_or_else(|| recusa(404, "Essa categoria não existe."))
}

fn conferir_nome(db: &Db, servidor: i64, nome: Option<&Value>, exceto: Option<i64>) -> Res<String> {
    let limpo = js::limpo(nome);
    if !js::uma_linha(&limpo, 1, 32) {
        return Err(recusa(
            400,
            "O nome da categoria precisa ter de 1 a 32 caracteres, numa linha só.",
        ));
    }
    if tabela::com_o_nome(db, servidor, &limpo)?.is_some_and(|id| Some(id) != exceto) {
        return Err(recusa(409, "Já existe uma categoria com esse nome."));
    }
    Ok(limpo)
}

pub fn criar(db: &Db, servidor: i64, quem: &Membro, nome: Option<&Value>) -> Res<Categoria> {
    exigir_gestao(quem)?;
    let limpo = conferir_nome(db, servidor, nome, None)?;
    let ordem = tabela::ultima_ordem(db, servidor)?.unwrap_or(-1) + 1;
    let id = tabela::inserir(db, servidor, &limpo, ordem, agora())?;
    exigir(db, servidor, id)
}

pub fn renomear(
    db: &Db,
    servidor: i64,
    quem: &Membro,
    id: i64,
    nome: Option<&Value>,
) -> Res<Categoria> {
    exigir_gestao(quem)?;
    let categoria = exigir(db, servidor, id)?;
    let limpo = conferir_nome(db, servidor, nome, Some(categoria.id))?;
    tabela::renomear(db, categoria.id, &limpo)?;
    exigir(db, servidor, categoria.id)
}

/// As salas de dentro ficam, soltas na barra.
pub fn apagar(db: &Db, servidor: i64, quem: &Membro, id: i64) -> Res<Value> {
    exigir_gestao(quem)?;
    let categoria = exigir(db, servidor, id)?;
    tabela_de_salas::soltar_da_categoria(db, categoria.id)?;
    tabela::apagar(db, categoria.id)?;
    Ok(json!({ "ok": true }))
}

pub fn reordenar(
    db: &Db,
    servidor: i64,
    quem: &Membro,
    ids: Option<&Value>,
) -> Res<Vec<Categoria>> {
    exigir_gestao(quem)?;
    let atuais: HashSet<i64> = listar(db, servidor)?.iter().map(|c| c.id).collect();
    let ids: Vec<i64> = lista(ids)?
        .iter()
        .map(|id| js::id(Some(id)))
        .filter(|id| atuais.contains(id))
        .collect();
    if ids.iter().collect::<HashSet<_>>().len() != atuais.len() {
        return Err(recusa(
            400,
            "A ordem precisa citar todas as categorias, uma vez cada.",
        ));
    }
    for (ordem, id) in (0_i64..).zip(ids) {
        tabela::mover(db, id, ordem)?;
    }
    listar(db, servidor)
}
