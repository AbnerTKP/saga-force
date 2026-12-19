//! Quem está pedindo, e de dentro de que servidor.

use serde_json::{Value, json};

use crate::banco::Db;
use crate::central::Central;
use crate::contas::{self, Conta};
use crate::enquadramento;
use crate::erro::{Res, recusa};
use crate::http::Pedido;
use crate::js;
use crate::membros::{self, Membro};
use crate::presenca::status_de_verdade;
use crate::relogio::agora;
use crate::repositorios::usuarios;
use crate::servidores;

/// Um membro falando de dentro de um servidor.
pub struct Aqui {
    pub conta: Conta,
    pub servidor: i64,
    pub eu: Membro,
}

/// A conta dona do crachá, se ele ainda vale.
pub fn da_sessao(c: &Central, db: &Db, p: &Pedido) -> Res<Option<Conta>> {
    contas::conta_da_sessao(db, &c.anotadas, p.cabecalho("x-sessao").unwrap_or(""))
}

pub fn conta(c: &Central, p: &Pedido) -> Res<Conta> {
    exigir_conta(c, &c.db(), p)
}

fn exigir_conta(c: &Central, db: &Db, p: &Pedido) -> Res<Conta> {
    da_sessao(c, db, p)?.ok_or_else(|| recusa(401, "Faça login novamente."))
}

/// O servidor é o do cabeçalho `x-servidor`. Não sendo um dos da pessoa, vale o primeiro dela: o app
/// pode ter guardado um de que ela já saiu.
fn no_servidor(db: &Db, conta: Conta, meus: &[i64], p: &Pedido) -> Res<Aqui> {
    let pedido = js::id_do_texto(p.cabecalho("x-servidor"));
    let servidor = meus
        .iter()
        .copied()
        .find(|id| *id == pedido)
        .or_else(|| meus.first().copied())
        .ok_or_else(|| recusa(404, "Você não faz parte de nenhum servidor."))?;
    let eu = membros::buscar(db, servidor, conta.id)?
        .ok_or_else(|| recusa(403, "Você não faz parte deste servidor."))?;
    Ok(Aqui {
        conta,
        servidor,
        eu,
    })
}

pub fn membro(c: &Central, p: &Pedido) -> Res<Aqui> {
    let db = c.db();
    let conta = exigir_conta(c, &db, p)?;
    let meus = servidores::meus_ids(&db, conta.id)?;
    no_servidor(&db, conta, &meus, p)
}

/// Para o que vale também para quem ainda não tem servidor nenhum: a foto, a conversa privada.
pub fn conta_e_membro(c: &Central, p: &Pedido) -> Res<(Conta, Option<Aqui>)> {
    let db = c.db();
    let conta = exigir_conta(c, &db, p)?;
    let meus = servidores::meus_ids(&db, conta.id)?;
    if meus.is_empty() {
        return Ok((conta, None));
    }
    let aqui = no_servidor(&db, conta.clone(), &meus, p)?;
    Ok((conta, Some(aqui)))
}

/// Banido ou de castigo não fala e não entra em call.
pub fn exigir_livre(eu: &Membro) -> Res<()> {
    match membros::impedimento(Some(eu), agora()) {
        Some(motivo) => Err(recusa(403, motivo)),
        None => Ok(()),
    }
}

/// A conta no formato de um membro, para quem não está em servidor nenhum.
pub fn ver_conta(c: &Central, conta: &Conta) -> Value {
    let agora = agora();
    json!({
        "id": conta.id,
        "apelido": conta.apelido,
        "nome": conta.apelido,
        "cargo": null,
        "cargoNome": "Sem cargo",
        "foto": conta.foto,
        "banner": conta.banner,
        "enquadramento": enquadramento::ler(conta.enquadramento.as_deref()),
        "turbo": conta.turbo,
        "donoDaSaga": conta.dono,
        "status": status_de_verdade(conta.status.as_deref(), conta.visto_em, agora),
        "atividade": c.atividades.de(conta.id, conta.visto_em, agora),
        "idExibido": null,
        "banido": false,
        "banidoPor": null,
        "castigoAte": null,
        "entrouEm": null,
    })
}

/// Eu, relido depois de uma mudança minha.
pub fn eu_depois(c: &Central, db: &Db, conta: i64, servidor: Option<i64>) -> Res<Value> {
    Ok(match servidor {
        Some(s) => membros::buscar(db, s, conta)?.map(|m| m.ver(&c.atividades)),
        None => usuarios::por_id(db, conta)?.map(|u| ver_conta(c, &u)),
    }
    .unwrap_or(Value::Null))
}
