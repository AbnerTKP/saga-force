//! Os servidores de que alguém faz parte, e os convites, que são a única porta deles.

use serde_json::{Value, json};

use crate::banco::{Db, garantir_cargos};
use crate::codigos;
use crate::enquadramento;
use crate::erro::{Res, recusa};
use crate::js;
use crate::membros::{Membro, ou_nenhum};
use crate::relogio::{DIA, agora};
use crate::repositorios::servidores::{self as tabela, Servidor};
use crate::repositorios::{cargos, convites, membros, salas};

const DURACAO_DO_CONVITE: i64 = 7 * DIA;

fn ver(s: &Servidor) -> Value {
    json!({
        "id": s.id,
        "nome": s.nome,
        "foto": s.foto,
        "banner": s.banner,
        "enquadramento": enquadramento::ler(s.enquadramento.as_deref()),
    })
}

/// Os ids, na ordem em que a pessoa entrou neles. O primeiro é onde o app abre.
pub fn meus_ids(db: &Db, usuario: i64) -> Res<Vec<i64>> {
    Ok(tabela::do_usuario(db, usuario)?
        .iter()
        .map(|s| s.id)
        .collect())
}

pub fn meus(db: &Db, usuario: i64) -> Res<Vec<Value>> {
    Ok(tabela::do_usuario(db, usuario)?.iter().map(ver).collect())
}

pub fn buscar(db: &Db, id: i64) -> Res<Value> {
    Ok(tabela::buscar(db, id)?.as_ref().map_or(Value::Null, ver))
}

pub fn criar(db: &Db, usuario: i64, nome: Option<&Value>) -> Res<Value> {
    let limpo = js::limpo(nome);
    if !js::uma_linha(&limpo, 2, 40) {
        return Err(recusa(
            400,
            "O nome do servidor precisa ter de 2 a 40 caracteres, numa linha só.",
        ));
    }
    let id = tabela::inserir(db, &limpo, agora(), usuario)?;
    garantir_cargos(db, id)?;
    salas::inserir(db, id, "Geral", "voz", 0, None)?;
    salas::inserir(db, id, "Avisos", "texto", 1, None)?;
    let cargo = ou_nenhum(cargos::o_mais_alto(db, id)?);
    membros::inserir(db, id, usuario, cargo, agora())?;
    buscar(db, id)
}

pub fn renomear(db: &Db, servidor: i64, nome: Option<&Value>) -> Res<Value> {
    let limpo = js::limpo(nome);
    if !(2..=40).contains(&js::tamanho(&limpo)) {
        return Err(recusa(
            400,
            "O nome do servidor precisa ter de 2 a 40 caracteres.",
        ));
    }
    tabela::renomear(db, servidor, &limpo)?;
    buscar(db, servidor)
}

pub fn criar_convite(
    db: &Db,
    servidor: i64,
    quem: &Membro,
    max_usos: Option<&Value>,
) -> Res<Value> {
    if !quem.pode("convidar") {
        return Err(recusa(403, "Seu cargo não permite convidar."));
    }
    let codigo = codigos::gerar();
    let agora = agora();
    let expira_em = agora + DURACAO_DO_CONVITE;
    let usos = max_usos
        .filter(|v| js::verdade(Some(v)))
        .map(|v| js::numero(Some(v)))
        // O que não é número virava `NULL` no banco, que é sem limite.
        .filter(|n| !n.is_nan())
        .map(|n| n.max(1.0));
    convites::inserir(db, &codigo, servidor, quem.id, agora, expira_em, usos)?;
    Ok(json!({ "codigo": codigo, "expiraEm": expira_em, "maxUsos": max_usos }))
}

pub fn listar_convites(db: &Db, servidor: i64) -> Res<Vec<Value>> {
    Ok(convites::do_servidor(db, servidor)?
        .into_iter()
        .map(|c| {
            json!({
                "codigo": c.codigo,
                "criadoEm": c.criado_em,
                "expiraEm": c.expira_em,
                "usos": c.usos,
                "maxUsos": c.max_usos.map(|n| js::num(n.0)),
            })
        })
        .collect())
}

/// Quem já é membro não gasta uso do convite.
pub fn usar_convite(db: &Db, usuario: i64, codigo: Option<&Value>) -> Res<Value> {
    let limpo = codigos::limpar(codigo.and_then(Value::as_str).unwrap_or(""));
    let agora = agora();
    let convite = convites::buscar(db, &limpo)?
        .filter(|c| c.expira_em.is_none_or(|em| em == 0 || em >= agora))
        .filter(|c| {
            c.max_usos
                .is_none_or(|max| max.0 == 0.0 || (c.usos as f64) < max.0)
        })
        .ok_or_else(|| recusa(404, "Convite inválido ou vencido."))?;
    match membros::banido(db, convite.servidor, usuario)? {
        Some(true) => return Err(recusa(403, "Você foi banido deste servidor.")),
        Some(false) => {}
        None => {
            let cargo = ou_nenhum(cargos::o_mais_baixo(db, convite.servidor)?);
            membros::inserir(db, convite.servidor, usuario, cargo, agora)?;
            convites::contar_uso(db, &convite.codigo)?;
        }
    }
    buscar(db, convite.servidor)
}

pub fn sair(db: &Db, servidor: i64, usuario: i64) -> Res<Value> {
    if membros::banido(db, servidor, usuario)?.is_none() {
        return Err(recusa(404, "Você não faz parte deste servidor."));
    }
    if tabela::quem_criou(db, servidor)? == Some(usuario) {
        return Err(recusa(409, "Quem criou o servidor não pode sair dele."));
    }
    membros::apagar(db, servidor, usuario)?;
    Ok(json!({ "ok": true }))
}
