//! As salas de um servidor: criar, editar, ordenar, e quem enxerga a privada.

use std::collections::{HashMap, HashSet};

use serde_json::{Value, json};

use crate::banco::Db;
use crate::erro::{Res, malformado, recusa};
use crate::js;
use crate::membros::Membro;
pub use crate::repositorios::salas::Sala;
use crate::repositorios::salas::{self as tabela, Gaveta};
use crate::repositorios::{
    cargos as tabela_de_cargos, categorias as tabela_de_categorias, sala_cargos,
};

/// Quem gere as salas não vê a privada por isso: ela é de quem tem o cargo, e de quem criou o
/// servidor.
pub fn pode_ver(quem: &Membro, sala: &Sala, cargos_com_acesso: &[i64]) -> bool {
    sala.privada == 0
        || quem
            .cargo
            .as_ref()
            .is_some_and(|c| c.dono || c.id.is_some_and(|id| cargos_com_acesso.contains(&id)))
}

/// Os cargos de cada sala privada, do servidor inteiro numa consulta.
pub fn acessos(db: &Db, servidor: i64) -> Res<HashMap<i64, Vec<i64>>> {
    let mut por_sala: HashMap<i64, Vec<i64>> = HashMap::new();
    for (sala, cargo) in sala_cargos::do_servidor(db, servidor)? {
        por_sala.entry(sala).or_default().push(cargo);
    }
    Ok(por_sala)
}

pub fn listar(db: &Db, servidor: i64) -> Res<Vec<Sala>> {
    Ok(tabela::listar(db, servidor)?)
}

/// As que esta pessoa vê, na ordem da barra.
pub fn de(db: &Db, servidor: i64, quem: &Membro) -> Res<Vec<Sala>> {
    let acessos = acessos(db, servidor)?;
    let mut salas = tabela::listar(db, servidor)?;
    salas.retain(|s| pode_ver(quem, s, acessos.get(&s.id).map_or(&[], Vec::as_slice)));
    Ok(salas)
}

pub fn buscar(db: &Db, servidor: i64, id: i64) -> Res<Option<Sala>> {
    Ok(tabela::buscar(db, servidor, id)?)
}

/// A sala, se esta pessoa a vê. Para quem não vê, ela não existe.
pub fn visivel(db: &Db, servidor: i64, quem: &Membro, id: i64) -> Res<Option<Sala>> {
    let Some(sala) = tabela::buscar(db, servidor, id)? else {
        return Ok(None);
    };
    let acessos = sala_cargos::da_sala(db, sala.id)?;
    Ok(pode_ver(quem, &sala, &acessos).then_some(sala))
}

/// A sala com os cargos que entram nela, como a tela de ajustes a lê.
pub fn ver(db: &Db, servidor: i64, id: i64) -> Res<Value> {
    let Some(sala) = tabela::buscar(db, servidor, id)? else {
        return Ok(Value::Null);
    };
    Ok(json!({
        "id": sala.id,
        "nome": sala.nome,
        "tipo": sala.tipo,
        "ordem": sala.ordem,
        "papel": sala.papel,
        "privada": sala.privada != 0,
        "categoriaId": sala.categoria,
        "cargos": sala_cargos::da_sala(db, sala.id)?,
    }))
}

pub fn exigir_gestao(quem: &Membro) -> Res<()> {
    if quem.pode("gerirSalas") {
        Ok(())
    } else {
        Err(recusa(403, "Seu cargo não permite mexer nas salas."))
    }
}

fn exigir(db: &Db, servidor: i64, id: i64) -> Res<Sala> {
    tabela::buscar(db, servidor, id)?.ok_or_else(|| recusa(404, "Essa sala não existe."))
}

fn exigir_que_nao_seja_de_notas(sala: &Sala, o_que: &str) -> Res<()> {
    if sala.papel.is_some() {
        return Err(recusa(
            403,
            format!("A sala de notas não pode ser {o_que}."),
        ));
    }
    Ok(())
}

fn conferir_nome(db: &Db, servidor: i64, nome: Option<&Value>, exceto: Option<i64>) -> Res<String> {
    let limpo = js::limpo(nome);
    if !js::uma_linha(&limpo, 1, 32) {
        return Err(recusa(
            400,
            "O nome da sala precisa ter de 1 a 32 caracteres, numa linha só.",
        ));
    }
    if tabela::com_o_nome(db, servidor, &limpo)?.is_some_and(|id| Some(id) != exceto) {
        return Err(recusa(409, "Já existe uma sala com esse nome."));
    }
    Ok(limpo)
}

pub fn criar(db: &Db, servidor: i64, quem: &Membro, pedido: &Value) -> Res<Sala> {
    exigir_gestao(quem)?;
    let tipo = pedido
        .get("tipo")
        .and_then(Value::as_str)
        .filter(|t| matches!(*t, "voz" | "texto"))
        .ok_or_else(|| recusa(400, "A sala precisa ser de voz ou de texto."))?;
    let nome = conferir_nome(db, servidor, pedido.get("nome"), None)?;
    let ordem = tabela::ultima_ordem(db, servidor)?.unwrap_or(-1) + 1;
    let id = tabela::inserir(db, servidor, &nome, tipo, ordem, None)?;
    exigir(db, servidor, id)
}

pub fn renomear(db: &Db, servidor: i64, quem: &Membro, id: i64, nome: Option<&Value>) -> Res<Sala> {
    exigir_gestao(quem)?;
    let sala = exigir(db, servidor, id)?;
    exigir_que_nao_seja_de_notas(&sala, "renomeada")?;
    let limpo = conferir_nome(db, servidor, nome, Some(sala.id))?;
    tabela::renomear(db, sala.id, &limpo)?;
    exigir(db, servidor, sala.id)
}

/// Muda só o que veio no pedido: nome, se é privada, e os cargos que entram.
pub fn editar(db: &Db, servidor: i64, quem: &Membro, pedido: &Value) -> Res<Value> {
    exigir_gestao(quem)?;
    let cargos = match pedido.get("cargos") {
        None => None,
        Some(Value::Array(ids)) => Some(ids),
        Some(_) => return Err(malformado()),
    };
    let sala = exigir(db, servidor, js::id(pedido.get("id")))?;
    if pedido.get("nome").is_some() {
        exigir_que_nao_seja_de_notas(&sala, "renomeada")?;
        let limpo = conferir_nome(db, servidor, pedido.get("nome"), Some(sala.id))?;
        tabela::renomear(db, sala.id, &limpo)?;
    }
    if let Some(privada) = pedido.get("privada") {
        exigir_que_nao_seja_de_notas(&sala, "privada")?;
        tabela::definir_privada(db, sala.id, js::verdade(Some(privada)))?;
    }
    if let Some(cargos) = cargos {
        let daqui: HashSet<i64> = tabela_de_cargos::niveis(db, servidor)?
            .iter()
            .filter_map(|c| c.id)
            .collect();
        sala_cargos::limpar(db, sala.id)?;
        for cargo in cargos.iter().map(|c| js::id(Some(c))) {
            if daqui.contains(&cargo) {
                sala_cargos::dar(db, sala.id, cargo)?;
            }
        }
    }
    ver(db, servidor, sala.id)
}

pub fn apagar(db: &Db, servidor: i64, quem: &Membro, id: i64) -> Res<Value> {
    exigir_gestao(quem)?;
    let sala = exigir(db, servidor, id)?;
    exigir_que_nao_seja_de_notas(&sala, "apagada")?;
    if tabela::listar(db, servidor)?.len() <= 1 {
        return Err(recusa(
            409,
            "Esta é a única sala: crie outra antes de apagar esta.",
        ));
    }
    tabela::apagar(db, sala.id)?;
    Ok(json!({ "ok": true }))
}

/// A lista que veio no pedido. Ausente vale vazia, que nunca fecha com as salas que existem.
pub fn lista(itens: Option<&Value>) -> Res<&[Value]> {
    match itens {
        None | Some(Value::Null) => Ok(&[]),
        Some(Value::Array(itens)) => Ok(itens),
        Some(_) => Err(malformado()),
    }
}

/// A ordem nova, com a categoria de cada sala. Precisa citar todas as que a pessoa vê, uma vez cada:
/// uma lista parcial embaralharia as que ela nem sabe que existem.
pub fn reordenar(db: &Db, servidor: i64, quem: &Membro, itens: Option<&Value>) -> Res<Vec<Sala>> {
    exigir_gestao(quem)?;
    let itens = lista(itens)?;
    let atuais: HashSet<i64> = de(db, servidor, quem)?
        .iter()
        .filter(|s| s.papel.is_none())
        .map(|s| s.id)
        .collect();
    let pedidos: Vec<(i64, Gaveta)> = itens
        .iter()
        .map(|item| match item {
            Value::Object(campos) => {
                let gaveta = match campos.get("categoriaId") {
                    None | Some(Value::Null) => Gaveta::Solta,
                    categoria => Gaveta::Categoria(js::id(categoria)),
                };
                (js::id(campos.get("id")), gaveta)
            }
            id => (js::id(Some(id)), Gaveta::Igual),
        })
        .collect();
    let distintos: HashSet<i64> = pedidos
        .iter()
        .map(|(id, _)| *id)
        .filter(|id| atuais.contains(id))
        .collect();
    if pedidos.len() != atuais.len() || distintos.len() != atuais.len() {
        return Err(recusa(
            400,
            "A ordem precisa citar todas as salas, uma vez cada.",
        ));
    }
    let categorias: HashSet<i64> = tabela_de_categorias::listar(db, servidor)?
        .iter()
        .map(|c| c.id)
        .collect();
    if pedidos
        .iter()
        .any(|(_, g)| matches!(g, Gaveta::Categoria(c) if !categorias.contains(c)))
    {
        return Err(recusa(404, "Essa categoria não existe."));
    }
    let mut proxima: HashMap<Gaveta, i64> = HashMap::new();
    for (id, gaveta) in pedidos {
        let ordem = proxima.entry(gaveta).or_default();
        tabela::mover(db, id, *ordem, gaveta)?;
        *ordem += 1;
    }
    listar(db, servidor)
}
