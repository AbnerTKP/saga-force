//! Amizade: pedir, responder e desfazer. É da conta, e vale em qualquer servidor.

use serde_json::{Value, json};

use crate::banco::Db;
use crate::contas::{Conta, chave_do_apelido};
use crate::enquadramento;
use crate::erro::{Res, recusa};
use crate::js;
use crate::presenca::{Atividades, status_de_verdade};
use crate::relogio::agora;
use crate::repositorios::{amizades as tabela, usuarios};

/// Uma pessoa fora de servidor: só o que é da conta.
#[derive(Debug, Clone, Copy)]
pub struct Cara<'a> {
    pub id: i64,
    pub nome: &'a str,
    pub foto: Option<&'a str>,
    pub enquadramento: Option<&'a str>,
    pub turbo: bool,
    pub status: Option<&'a str>,
    pub visto_em: Option<i64>,
}

impl<'a> From<&'a Conta> for Cara<'a> {
    fn from(c: &'a Conta) -> Self {
        Cara {
            id: c.id,
            nome: &c.apelido,
            foto: c.foto.as_deref(),
            enquadramento: c.enquadramento.as_deref(),
            turbo: c.turbo,
            status: c.status.as_deref(),
            visto_em: c.visto_em,
        }
    }
}

pub fn ver(quem: Cara<'_>, atividades: &Atividades) -> Value {
    let agora = agora();
    json!({
        "id": quem.id,
        "nome": quem.nome,
        "foto": quem.foto,
        "enquadramento": enquadramento::ler(quem.enquadramento),
        "turbo": quem.turbo,
        "status": status_de_verdade(quem.status, quem.visto_em, agora),
        "atividade": atividades.de(quem.id, quem.visto_em, agora),
    })
}

pub fn sao_amigos(db: &Db, x: i64, y: i64) -> Res<bool> {
    Ok(tabela::buscar(db, x, y)?.is_some_and(|a| a.amigos))
}

/// Pede pelo apelido, ou pelo id de quem já está na tela. Se o outro já tinha pedido, os dois
/// queriam a mesma coisa: vira amizade na hora.
pub fn pedir(db: &Db, atividades: &Atividades, eu: i64, pedido: &Value) -> Res<Value> {
    let outro = match pedido.get("alvo") {
        None | Some(Value::Null) => {
            let chave = chave_do_apelido(&js::texto(pedido.get("apelido")));
            if chave.is_empty() {
                return Err(recusa(
                    400,
                    "Escreva o apelido de quem você quer adicionar.",
                ));
            }
            usuarios::por_chave(db, &chave)?
        }
        alvo => usuarios::por_id(db, js::id(alvo))?,
    };
    let outro = outro.ok_or_else(|| recusa(404, "Não achei ninguém com esse apelido."))?;
    if outro.id == eu {
        return Err(recusa(400, "Você não precisa se adicionar."));
    }
    let nome = &outro.apelido;
    let estado = match tabela::buscar(db, eu, outro.id)? {
        Some(a) if a.amigos => {
            return Err(recusa(409, format!("Você e {nome} já são amigos.")));
        }
        Some(a) if a.pedido_de == eu => {
            return Err(recusa(
                409,
                format!("Você já mandou um pedido para {nome}."),
            ));
        }
        Some(_) => {
            tabela::aceitar(db, eu, outro.id, agora())?;
            "amigos"
        }
        None => {
            tabela::pedir(db, eu, outro.id, agora())?;
            "pedido"
        }
    };
    Ok(json!({ "amigo": ver(Cara::from(&outro), atividades), "estado": estado }))
}

pub fn responder(db: &Db, eu: i64, outro: i64, aceitar: bool) -> Res<Value> {
    let pedido = tabela::buscar(db, eu, outro)?
        .filter(|a| !a.amigos)
        .ok_or_else(|| recusa(404, "Esse pedido não existe mais."))?;
    if pedido.pedido_de == eu {
        return Err(recusa(403, "Esse pedido é seu: quem responde é o outro."));
    }
    if aceitar {
        tabela::aceitar(db, eu, outro, agora())?;
    } else {
        tabela::apagar(db, eu, outro)?;
    }
    Ok(json!({ "ok": true, "estado": aceitar.then_some("amigos") }))
}

/// Serve para deixar de ser amigo e para desistir de um pedido.
pub fn desfazer(db: &Db, eu: i64, outro: i64) -> Res<Value> {
    if tabela::buscar(db, eu, outro)?.is_none() {
        return Err(recusa(404, "Vocês não são amigos."));
    }
    tabela::apagar(db, eu, outro)?;
    Ok(json!({ "ok": true }))
}

#[derive(Debug, Default)]
pub struct Lista {
    pub amigos: Vec<Value>,
    pub recebidos: Vec<Value>,
    pub enviados: Vec<Value>,
}

impl Lista {
    pub fn em_json(self) -> Value {
        json!({ "amigos": self.amigos, "recebidos": self.recebidos, "enviados": self.enviados })
    }
}

pub fn listar(db: &Db, atividades: &Atividades, eu: i64) -> Res<Lista> {
    let mut lista = Lista::default();
    for l in tabela::minhas(db, eu)? {
        let mut pessoa = ver(
            Cara {
                id: l.id,
                nome: &l.nome,
                foto: l.foto.as_deref(),
                enquadramento: l.enquadramento.as_deref(),
                turbo: l.turbo,
                status: l.status.as_deref(),
                visto_em: l.visto_em,
            },
            atividades,
        );
        if l.amigos {
            lista.amigos.push(pessoa);
            continue;
        }
        pessoa["desde"] = l.criada_em.into();
        if l.pedido_de == eu {
            lista.enviados.push(pessoa);
        } else {
            lista.recebidos.push(pessoa);
        }
    }
    Ok(lista)
}
