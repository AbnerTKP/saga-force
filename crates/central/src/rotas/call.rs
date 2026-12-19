//! A call: o crachá de entrar, quem está em cada sala, e a moderação, que mexe nas duas coisas.

use std::sync::Arc;

use serde_json::{Value, json};

use super::juntar;
use super::quem::{self, Aqui};
use crate::central::{Central, Movimento};
use crate::enquadramento;
use crate::erro::{Erro, Res, recusa};
use crate::http::Pedido;
use crate::js;
use crate::membros;
use crate::participantes::{self, Participante, SalaViva, identidade, sala_no_livekit};
use crate::permissoes::{self, Patente};
use crate::relogio::agora;
use crate::salas::{self, Sala};

/// Alguém numa call, com o que a Saga sabe da pessoa.
pub struct NaCall {
    /// Nada é de quem está na call e não é membro daqui.
    pub usuario: Option<i64>,
    pub toca_musica: bool,
    cargo: Option<Patente>,
    pub visto: Value,
}

impl NaCall {
    pub fn pode(&self, permissao: &str) -> bool {
        permissoes::tem(self.cargo.as_ref(), permissao)
    }
}

/// Quem está numa sala de voz. Sala que o LiveKit não listou não tem ninguém, e nem se pergunta.
pub async fn participantes(
    c: &Central,
    servidor: i64,
    sala: i64,
    vivas: &[SalaViva],
) -> Res<Vec<NaCall>> {
    let nome = sala_no_livekit(sala);
    if !vivas.iter().any(|v| v.nome == nome) {
        return Ok(Vec::new());
    }
    let gente = c.livekit.gente_da_sala(&nome).await;
    let db = c.db();
    gente
        .iter()
        .map(|p| {
            let membro = membros::buscar(&db, servidor, p.usuario())?;
            let visto = match &membro {
                None => p.ver(),
                Some(m) => juntar(
                    p.ver(),
                    json!({
                        "usuarioId": m.id,
                        "name": m.nome,
                        "cargo": m.cargo,
                        "foto": m.foto,
                        "banner": m.banner,
                        "enquadramento": enquadramento::ler(m.enquadramento.as_deref()),
                        "entrouEm": m.entrou_em,
                        "turbo": m.turbo,
                        "idExibido": m.id_exibido,
                    }),
                ),
            };
            Ok(NaCall {
                usuario: membro.as_ref().map(|m| m.id),
                toca_musica: p.toca_musica,
                cargo: membro.and_then(|m| m.cargo),
                visto,
            })
        })
        .collect()
}

/// Em que call deste servidor a pessoa está agora. Pergunta direto ao LiveKit: é para agir sobre
/// ela, e um segundo de atraso erraria de sala.
async fn onde_esta(
    c: &Central,
    servidor: i64,
    usuario: i64,
) -> Res<Option<(String, Participante)>> {
    let alvo = identidade(usuario);
    let todas = salas::listar(&c.db(), servidor)?;
    for sala in todas.iter().filter(|s| s.de_voz()) {
        let nome = sala_no_livekit(sala.id);
        let gente = c.livekit.listar_gente(&nome).await.unwrap_or_default();
        if let Some(p) = gente.into_iter().find(|p| p.identidade == alvo) {
            return Ok(Some((nome, p)));
        }
    }
    Ok(None)
}

async fn exigir_na_call(c: &Central, servidor: i64, usuario: i64) -> Res<(String, Participante)> {
    onde_esta(c, servidor, usuario)
        .await?
        .ok_or_else(|| recusa(409, "Essa pessoa não está em nenhuma sala."))
}

/// A sala de voz em que a pessoa está, para o bot tocar nela.
pub async fn minha_sala(c: &Central, servidor: i64, usuario: i64) -> Res<Sala> {
    let alvo = identidade(usuario);
    let vivas = c.livekit.salas_vivas().await;
    let todas = salas::listar(&c.db(), servidor)?;
    for sala in todas.into_iter().filter(Sala::de_voz) {
        let nome = sala_no_livekit(sala.id);
        if !vivas.iter().any(|v| v.nome == nome) {
            continue;
        }
        let gente = c.livekit.listar_gente(&nome).await.unwrap_or_default();
        if gente.iter().any(|p| p.identidade == alvo) {
            return Ok(sala);
        }
    }
    Err(super::musica::recusa_do_bot(
        409,
        "Entre numa sala de voz primeiro: eu toco na call em que você está.",
    ))
}

async fn tirar_da_sala(c: &Central, servidor: i64, usuario: i64) -> Res<()> {
    if let Some((sala, _)) = onde_esta(c, servidor, usuario).await? {
        // Banir já valeu no banco. O LiveKit não responder não desfaz isso, e o crachá novo é negado.
        let _ = c.livekit.tirar(&sala, &identidade(usuario)).await;
    }
    c.livekit.esquecer();
    Ok(())
}

/// De todas as calls, de qualquer servidor: para quem trocou a senha por código.
pub async fn tirar_de_todas(c: &Central, usuario: i64) {
    let alvo = identidade(usuario);
    for sala in c.livekit.listar_salas().await.unwrap_or_default() {
        let _ = c.livekit.tirar(&sala.nome, &alvo).await;
    }
    c.livekit.esquecer();
}

// --- as rotas -----------------------------------------------------------------------------------

/// O crachá para entrar numa call. `room`, pelo nome, é como a Saga mais antiga pedia.
pub async fn entrar(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let Aqui { servidor, eu, .. } = quem::membro(c, p)?;
    quem::exigir_livre(&eu)?;
    let corpo = p.json().await?;
    let daqui = salas::de(&c.db(), servidor, &eu)?;
    let pelo_id = corpo.get("sala").filter(|s| js::verdade(Some(s)));
    let sala = daqui
        .iter()
        .filter(|s| s.de_voz())
        .find(|s| match pelo_id {
            Some(id) => s.id == js::id(Some(id)),
            None => corpo.get("room").and_then(Value::as_str) == Some(&s.nome),
        })
        .ok_or_else(|| recusa(400, "Essa sala não existe, ou é de texto."))?;
    let alvo = identidade(eu.id);
    let cracha = c.livekit.cracha(&alvo, &eu.nome, &sala_no_livekit(sala.id));
    Ok(json!({
        "url": c.livekit.endereco(p.por_https()), "token": cracha, "identity": alvo,
    }))
}

pub fn movimento(c: &Central, p: &Pedido) -> Res<Value> {
    let conta = quem::conta(c, p)?;
    Ok(json!({ "movimento": c.levar_movimento(conta.id) }))
}

pub async fn moderar(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let Aqui { servidor, eu, .. } = quem::membro(c, p)?;
    let corpo = p.json().await?;
    let alvo = js::id(corpo.get("alvo"));
    let visto = |m: membros::Membro| json!({ "alvo": m.ver(&c.atividades) });
    let pronto = json!({ "ok": true });
    match corpo.get("acao").and_then(Value::as_str) {
        Some("banir") => {
            let m = membros::banir(&c.db(), servidor, eu.id, alvo)?;
            tirar_da_sala(c, servidor, alvo).await?;
            Ok(visto(m))
        }
        Some("timeout") => {
            let minutos = corpo.get("minutos");
            let m = membros::dar_timeout(&c.db(), servidor, eu.id, alvo, minutos)?;
            tirar_da_sala(c, servidor, alvo).await?;
            Ok(visto(m))
        }
        Some("expulsar") => {
            membros::expulsar(&c.db(), servidor, eu.id, alvo)?;
            tirar_da_sala(c, servidor, alvo).await?;
            Ok(pronto)
        }
        Some("desbanir") => Ok(visto(membros::desbanir(&c.db(), servidor, eu.id, alvo)?)),
        Some("tirarTimeout") => {
            let m = membros::tirar_timeout(&c.db(), servidor, eu.id, alvo)?;
            Ok(visto(m))
        }
        Some("cargo") => {
            let cargo = js::id(corpo.get("cargo"));
            let m = membros::definir_cargo(&c.db(), servidor, eu.id, alvo, cargo)?;
            Ok(visto(m))
        }
        Some("id") => {
            let id = corpo.get("idExibido");
            let m = membros::definir_id_exibido(&c.db(), servidor, eu.id, alvo, id)?;
            Ok(visto(m))
        }
        Some("mover") => {
            let sala = js::id(corpo.get("sala"));
            mover(c, servidor, &eu, alvo, sala).await?;
            Ok(pronto)
        }
        Some("desconectar") => {
            membros::exigir_permissao(&c.db(), servidor, eu.id, "desconectar", alvo)?;
            let (sala, _) = exigir_na_call(c, servidor, alvo).await?;
            let tirou = c.livekit.tirar(&sala, &identidade(alvo)).await;
            tirou.map_err(Erro::Interno)?;
            Ok(pronto)
        }
        Some("mutar") => {
            membros::exigir_permissao(&c.db(), servidor, eu.id, "mutar", alvo)?;
            let (sala, na_call) = exigir_na_call(c, servidor, alvo).await?;
            let mut mutadas = 0;
            for faixa in na_call.microfones() {
                let mutou = c.livekit.mutar(&sala, &identidade(alvo), &faixa.sid).await;
                mutou.map_err(Erro::Interno)?;
                mutadas += 1;
            }
            Ok(json!({ "ok": true, "mutadas": mutadas }))
        }
        _ => Err(recusa(400, "Ação desconhecida.")),
    }
}

/// Mover é pedir: o servidor anota o destino e cutuca o app da pessoa, que vem buscar e entra. O
/// LiveKit aberto não sabe mudar alguém de sala.
async fn mover(c: &Central, servidor: i64, eu: &membros::Membro, alvo: i64, sala: i64) -> Res<()> {
    let destino = {
        let db = c.db();
        let dupla = membros::exigir_permissao(&db, servidor, eu.id, "moverPessoas", alvo)?;
        let da_pessoa = salas::visivel(&db, servidor, &dupla.alvo, sala)?;
        let minha = salas::visivel(&db, servidor, eu, sala)?;
        da_pessoa
            .filter(|s| s.de_voz() && minha.is_some())
            .ok_or_else(|| recusa(403, "Essa pessoa não pode entrar nessa sala."))?
    };
    let (onde, _) = exigir_na_call(c, servidor, alvo).await?;
    if onde == participantes::sala_no_livekit(destino.id) {
        return Ok(());
    }
    c.anotar_movimento(
        alvo,
        Movimento {
            sala: destino.id,
            sala_nome: destino.nome,
            servidor,
            por: eu.nome.clone(),
            em: agora(),
        },
    );
    c.livekit
        .mandar_recado(&onde, &identidade(alvo), &json!({ "tipo": "confira" }))
        .await
        .map_err(Erro::Interno)
}
