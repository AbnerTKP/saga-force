//! O dono da Saga: o Berserk de cada conta, o código de quem perdeu a senha e a visão de todos os
//! servidores. É outra coisa que o dono de um servidor, e nenhum cargo dá isso a ninguém.

use std::collections::HashMap;

use serde_json::{Value, json};

use crate::banco::{Banco, Db};
use crate::cargos;
use crate::categorias;
use crate::codigos;
use crate::contas::{self, chave_do_apelido};
use crate::erro::{Res, recusa};
use crate::presenca::status_de_verdade;
use crate::relogio::{DIA, agora};
use crate::repositorios::membros::{self as tabela_de_membros, Vinculo};
use crate::repositorios::mensagens::{self as tabela_de_mensagens, PorServidor};
use crate::repositorios::salas::{self as tabela_de_salas, SalaNoResumo};
use crate::repositorios::servidores::{self as tabela_de_servidores, ComCriador};
use crate::repositorios::{convites, sons, usuarios};
use crate::salas;

pub fn eh_dono_da_saga(db: &Db, usuario: i64) -> Res<bool> {
    Ok(usuarios::eh_dono(db, usuario)?)
}

pub fn exigir_dono_da_saga(db: &Db, usuario: i64) -> Res<()> {
    if eh_dono_da_saga(db, usuario)? {
        Ok(())
    } else {
        Err(recusa(403, "Isto é do dono da Saga."))
    }
}

/// O apelido do ambiente vira dono só enquanto não há nenhum: trocar a variável depois não passa a
/// Saga para outra pessoa.
pub fn garantir_dono_da_saga(db: &Db, apelido: &str) -> Res<()> {
    let chave = chave_do_apelido(apelido);
    if chave.is_empty() || usuarios::quantos_donos(db)? > 0 {
        return Ok(());
    }
    if let Some(conta) = usuarios::por_chave(db, &chave)? {
        usuarios::definir_dono(db, conta.id)?;
    }
    Ok(())
}

pub fn listar_contas(db: &Db, quem: i64) -> Res<Vec<Value>> {
    exigir_dono_da_saga(db, quem)?;
    let pendentes = contas::codigos_pendentes(db, agora())?;
    Ok(usuarios::listar_com_contagem(db)?
        .into_iter()
        .map(|u| {
            json!({
                "id": u.id,
                "apelido": u.apelido,
                "foto": u.foto,
                "berserk": u.turbo,
                "dono": u.dono,
                "criadoEm": u.criado_em,
                "servidores": u.servidores,
                "recuperacaoAte": pendentes.get(&u.id),
            })
        })
        .collect())
}

fn na_lista(db: &Db, quem: i64, alvo: i64) -> Res<Value> {
    Ok(listar_contas(db, quem)?
        .into_iter()
        .find(|c| c["id"] == alvo)
        .unwrap_or(Value::Null))
}

pub fn definir_berserk(db: &Db, quem: i64, alvo: i64, ligado: bool) -> Res<Value> {
    exigir_dono_da_saga(db, quem)?;
    if usuarios::definir_turbo(db, alvo, ligado)? == 0 {
        return Err(recusa(404, "Essa conta não existe."));
    }
    na_lista(db, quem, alvo)
}

/// O código que o dono passa a quem perdeu a senha.
#[derive(Debug)]
pub struct Emitida {
    pub apelido: String,
    pub resposta: Value,
}

/// Pede a senha do dono de novo: um app deixado aberto não pode virar a chave de todas as contas.
pub fn emitir_recuperacao(
    banco: &Banco,
    quem: i64,
    alvo: i64,
    senha_do_dono: Option<&Value>,
) -> Res<Emitida> {
    let hash = {
        let db = banco.usar();
        exigir_dono_da_saga(&db, quem)?;
        if alvo == quem {
            return Err(recusa(
                403,
                "A sua senha se troca em Sua conta, com a senha atual.",
            ));
        }
        if usuarios::eh_dono(&db, alvo)? {
            return Err(recusa(
                403,
                "Conta de dono da Saga não recebe código: a senha dela se troca em Sua conta.",
            ));
        }
        usuarios::por_id(&db, quem)?.map(|c| c.senha_hash)
    };
    let certa = match (senha_do_dono.and_then(Value::as_str), hash) {
        (Some(senha), Some(hash)) => contas::senha_confere(senha, &hash),
        _ => false,
    };
    if !certa {
        return Err(recusa(403, "A sua senha não confere."));
    }
    let (emitido, expira_em) =
        contas::emitir_codigo_de_recuperacao(banco, alvo, Some(quem), agora())?;
    let resposta = json!({
        "codigo": codigos::com_hifen(&emitido.codigo),
        "expiraEm": expira_em,
        "conta": na_lista(&banco.usar(), quem, alvo)?,
    });
    Ok(Emitida {
        apelido: emitido.conta.apelido,
        resposta,
    })
}

// --- todos os servidores ------------------------------------------------------------------------

/// Quantas pessoas o LiveKit diz que há em cada sala de voz.
pub type EmCall = HashMap<i64, i64>;

/// A Saga inteira em três consultas, e não em três por servidor.
struct Leitura {
    vinculos: HashMap<i64, Vec<Vinculo>>,
    salas: HashMap<i64, Vec<SalaNoResumo>>,
    mensagens: HashMap<i64, PorServidor>,
    agora: i64,
}

fn agrupar<T>(linhas: Vec<T>, servidor: impl Fn(&T) -> i64) -> HashMap<i64, Vec<T>> {
    let mut grupos: HashMap<i64, Vec<T>> = HashMap::new();
    for linha in linhas {
        grupos.entry(servidor(&linha)).or_default().push(linha);
    }
    grupos
}

impl Leitura {
    fn nova(db: &Db, agora: i64) -> Res<Self> {
        Ok(Leitura {
            vinculos: agrupar(tabela_de_membros::vinculos_com_presenca(db)?, |v| {
                v.servidor
            }),
            salas: agrupar(tabela_de_salas::resumo_de_todas(db)?, |s| s.servidor),
            mensagens: tabela_de_mensagens::resumo_por_servidor(db, agora - 7 * DIA)?
                .into_iter()
                .map(|m| (m.servidor, m))
                .collect(),
            agora,
        })
    }

    fn vinculos(&self, servidor: i64) -> &[Vinculo] {
        self.vinculos.get(&servidor).map_or(&[], Vec::as_slice)
    }

    fn resumo(&self, s: &ComCriador, quem: i64, em_call: &EmCall) -> Value {
        let ComCriador {
            servidor,
            criador_apelido,
            criador_foto,
        } = s;
        let vinculos = self.vinculos(servidor.id);
        let ficam: Vec<&Vinculo> = vinculos.iter().filter(|v| !v.banido).collect();
        let salas = self.salas.get(&servidor.id).map_or(&[][..], Vec::as_slice);
        let de_voz: Vec<&SalaNoResumo> = salas.iter().filter(|s| s.tipo == "voz").collect();
        let mensagens = self.mensagens.get(&servidor.id);
        let online = ficam
            .iter()
            .filter(|v| status_de_verdade(v.status.as_deref(), v.visto_em, self.agora) != "offline")
            .count();
        json!({
            "id": servidor.id,
            "nome": servidor.nome,
            "foto": servidor.foto,
            "criadoEm": servidor.criado_em,
            "criador": criador_apelido.as_ref().map(|apelido| json!({
                "id": servidor.criado_por, "apelido": apelido, "foto": criador_foto,
            })),
            "pessoas": ficam.len(),
            "banidos": vinculos.len() - ficam.len(),
            "online": online,
            "emCall": de_voz.iter().filter_map(|s| em_call.get(&s.id)).sum::<i64>(),
            "salas": {
                "voz": de_voz.len(),
                "texto": salas.iter().filter(|s| s.tipo == "texto").count(),
                "privadas": salas.iter().filter(|s| s.privada).count(),
            },
            "mensagens": {
                "total": mensagens.map_or(0, |m| m.total),
                "ultimos7Dias": mensagens.map_or(0, |m| m.ultimos_7_dias),
                "ultimaEm": mensagens.and_then(|m| m.ultima_em),
            },
            "souMembro": ficam.iter().any(|v| v.usuario == quem),
        })
    }
}

pub fn listar_servidores(db: &Db, quem: i64, em_call: &EmCall) -> Res<Vec<Value>> {
    exigir_dono_da_saga(db, quem)?;
    let saga = Leitura::nova(db, agora())?;
    Ok(tabela_de_servidores::todos(db)?
        .iter()
        .map(|s| saga.resumo(s, quem, em_call))
        .collect())
}

/// O servidor por dentro, sem precisar ser membro dele. Só números e nomes: o que foi escrito
/// continua sendo de quem escreveu.
pub fn ver_servidor(db: &Db, quem: i64, servidor: i64, em_call: &EmCall) -> Res<Value> {
    exigir_dono_da_saga(db, quem)?;
    let s = tabela_de_servidores::buscar_com_criador(db, servidor)?
        .ok_or_else(|| recusa(404, "Esse servidor não existe."))?;
    let saga = Leitura::nova(db, agora())?;
    let acessos = salas::acessos(db, servidor)?;
    let escritas: HashMap<i64, _> = tabela_de_mensagens::resumo_por_sala(db, servidor)?
        .into_iter()
        .map(|m| (m.sala, m))
        .collect();

    let salas: Vec<Value> = salas::listar(db, servidor)?
        .iter()
        .map(|sala| {
            let mensagens = escritas.get(&sala.id).filter(|_| sala.de_texto());
            let cargos = acessos.get(&sala.id).filter(|_| sala.privada != 0);
            json!({
                "id": sala.id,
                "nome": sala.nome,
                "tipo": sala.tipo,
                "papel": sala.papel,
                "privada": sala.privada != 0,
                "categoriaId": sala.categoria,
                "cargos": cargos.map_or(&[][..], Vec::as_slice),
                "mensagens": {
                    "total": mensagens.map_or(0, |m| m.total),
                    "ultimaEm": mensagens.and_then(|m| m.ultima_em),
                },
            })
        })
        .collect();
    let cargos: Vec<Value> = cargos::listar(db, servidor)?
        .iter()
        .map(|c| {
            let pessoas = saga
                .vinculos(servidor)
                .iter()
                .filter(|v| !v.banido && v.cargo == Some(c.id))
                .count();
            let mut cargo = json!(c);
            cargo["pessoas"] = pessoas.into();
            cargo
        })
        .collect();

    let mut visto = saga.resumo(&s, quem, em_call);
    visto["banner"] = json!(s.servidor.banner);
    visto["categorias"] = json!(categorias::listar(db, servidor)?);
    visto["salas"] = salas.into();
    visto["cargos"] = cargos.into();
    visto["convitesAtivos"] = convites::quantos_ativos(db, servidor, saga.agora)?.into();
    visto["sons"] = sons::quantos(db, servidor)?.into();
    Ok(visto)
}
