//! Os cargos que cada servidor desenha: nome, cor, nível e o que podem.

use serde::Serialize;
use serde_json::{Value, json};

use crate::banco::Db;
use crate::erro::{Res, recusa};
use crate::js;
use crate::membros::Membro;
use crate::permissoes::{self, pode_mexer_no_cargo};
use crate::relogio::agora;
use crate::repositorios::cargos::{self as tabela, Dados, Linha};
use crate::repositorios::membros as tabela_de_membros;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Cargo {
    pub id: i64,
    pub nome: String,
    pub cor: Option<String>,
    pub nivel: i64,
    pub permissoes: Vec<String>,
}

impl From<Linha> for Cargo {
    fn from(l: Linha) -> Self {
        Cargo {
            id: l.id,
            nome: l.nome,
            cor: l.cor,
            nivel: l.nivel,
            permissoes: serde_json::from_str(&l.permissoes).unwrap_or_default(),
        }
    }
}

pub fn listar(db: &Db, servidor: i64) -> Res<Vec<Cargo>> {
    Ok(tabela::listar(db, servidor)?
        .into_iter()
        .map(Cargo::from)
        .collect())
}

pub fn buscar(db: &Db, servidor: i64, id: i64) -> Res<Option<Cargo>> {
    Ok(tabela::buscar(db, servidor, id)?.map(Cargo::from))
}

/// O que veio no pedido, conferido.
struct Conferido {
    nome: String,
    cor: Option<String>,
    nivel: i64,
    permissoes: Vec<String>,
}

impl Conferido {
    fn gravar<T>(&self, escrever: impl FnOnce(&Dados<'_>) -> rusqlite::Result<T>) -> Res<T> {
        let permissoes = Value::from(self.permissoes.clone()).to_string();
        Ok(escrever(&Dados {
            nome: &self.nome,
            cor: self.cor.as_deref(),
            nivel: self.nivel,
            permissoes: &permissoes,
        })?)
    }
}

fn cor_valida(cor: &str) -> bool {
    cor.len() == 7 && cor.starts_with('#') && cor[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

fn conferir(db: &Db, servidor: i64, pedido: &Value, exceto: Option<i64>) -> Res<Conferido> {
    let nome = js::limpo(pedido.get("nome"));
    if !js::uma_linha(&nome, 1, 24) {
        return Err(recusa(
            400,
            "O nome do cargo precisa ter de 1 a 24 caracteres, numa linha só.",
        ));
    }
    let cor = js::texto(pedido.get("cor"));
    if !cor.is_empty() && !cor_valida(&cor) {
        return Err(recusa(400, "A cor precisa ser um código como #a855f7."));
    }
    let nivel = js::id(pedido.get("nivel"));
    if !(1..=99).contains(&nivel) {
        return Err(recusa(400, "O nível precisa ser um número de 1 a 99."));
    }
    if tabela::com_o_nome(db, servidor, &nome)?.is_some_and(|id| Some(id) != exceto) {
        return Err(recusa(409, "Já existe um cargo com esse nome."));
    }
    let pedidas = pedido.get("permissoes").and_then(Value::as_array);
    Ok(Conferido {
        nome,
        cor: (!cor.is_empty()).then_some(cor),
        nivel,
        permissoes: permissoes::limpar(pedidas.into_iter().flatten().filter_map(Value::as_str)),
    })
}

fn abaixo_do_meu(quem: &Membro, nivel: i64) -> bool {
    quem.cargo
        .as_ref()
        .is_some_and(|c| c.dono || nivel < c.nivel)
}

pub fn criar(db: &Db, servidor: i64, quem: &Membro, pedido: &Value) -> Res<Option<Cargo>> {
    if !quem.pode("gerirCargos") {
        return Err(recusa(403, "Seu cargo não permite criar cargos."));
    }
    let novo = conferir(db, servidor, pedido, None)?;
    if !abaixo_do_meu(quem, novo.nivel) {
        return Err(recusa(
            403,
            "Não dá para criar um cargo do seu nível ou acima.",
        ));
    }
    let id = novo.gravar(|d| tabela::inserir(db, servidor, d, agora()))?;
    buscar(db, servidor, id)
}

fn exigir(db: &Db, servidor: i64, quem: &Membro, id: i64) -> Res<Cargo> {
    let cargo = buscar(db, servidor, id)?;
    pode_mexer_no_cargo(quem.cargo.as_ref(), cargo.as_ref().map(|c| c.nivel))
        .map_err(|motivo| recusa(403, motivo))?;
    cargo.ok_or_else(|| recusa(403, "cargo não encontrado"))
}

pub fn editar(
    db: &Db,
    servidor: i64,
    quem: &Membro,
    id: i64,
    pedido: &Value,
) -> Res<Option<Cargo>> {
    let cargo = exigir(db, servidor, quem, id)?;
    let mut novo = conferir(db, servidor, pedido, Some(cargo.id))?;
    if !abaixo_do_meu(quem, novo.nivel) {
        return Err(recusa(
            403,
            "Não dá para pôr um cargo no seu nível ou acima.",
        ));
    }
    // Ninguém dá a um cargo o que não tem: seria promover-se por tabela.
    novo.permissoes.retain(|p| quem.pode(p));
    novo.gravar(|d| tabela::atualizar(db, cargo.id, d))?;
    buscar(db, servidor, cargo.id)
}

/// Quem estava no cargo apagado desce para o mais baixo que sobra.
pub fn apagar(db: &Db, servidor: i64, quem: &Membro, id: i64) -> Res<Value> {
    let cargo = exigir(db, servidor, quem, id)?;
    let resta = tabela::o_mais_baixo_exceto(db, servidor, cargo.id)?
        .ok_or_else(|| recusa(409, "É o único cargo que sobrou."))?;
    tabela_de_membros::trocar_cargo_de_todos(db, servidor, cargo.id, resta)?;
    tabela::apagar(db, cargo.id)?;
    Ok(json!({ "ok": true, "movidosPara": resta.id }))
}
