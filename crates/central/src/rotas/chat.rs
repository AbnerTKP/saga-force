//! O chat: mensagens de sala e de conversa privada, quem está digitando, e os amigos.
//!
//! Sala e conversa dividem as rotas, e `conversa` no pedido decide: com ela quem fala é a conta, sem
//! precisar de servidor nenhum.

use std::sync::Arc;

use serde_json::{Value, json};

use super::quem::{self, Aqui};
use crate::amigos;
use crate::arquivos::{self, Chegando};
use crate::central::Central;
use crate::conversas;
use crate::digitando::Lugar;
use crate::erro::{Res, recusa};
use crate::giphy;
use crate::http::Pedido;
use crate::js;
use crate::membros::{self, Membro};
use crate::mensagens::{self, Anexo, Conteudo, QuemApaga};
use crate::relogio::agora;
use crate::salas;

/// De onde se fala, já conferido que se pode falar ali.
enum Falando {
    Conversa {
        eu: i64,
        conversa: i64,
    },
    Sala {
        servidor: i64,
        eu: Box<Membro>,
        sala: i64,
    },
}

impl Falando {
    /// Na sala o crachá e o castigo são conferidos aqui, antes de qualquer arquivo subir.
    fn novo(c: &Central, p: &Pedido, conversa: Option<i64>, sala: i64) -> Res<Self> {
        if let Some(conversa) = conversa {
            let eu = quem::conta(c, p)?.id;
            return Ok(Falando::Conversa { eu, conversa });
        }
        let Aqui { servidor, eu, .. } = quem::membro(c, p)?;
        quem::exigir_livre(&eu)?;
        Ok(Falando::Sala {
            servidor,
            eu: Box::new(eu),
            sala,
        })
    }

    /// Para quem manda arquivo: descobrir que não são mais amigos depois de subir 500 MB é tarde.
    fn exigir_amizade(&self, c: &Central) -> Res<()> {
        match self {
            Falando::Conversa { eu, conversa }
                if !conversas::posso_escrever(&c.db(), *eu, *conversa)? =>
            {
                Err(conversas::nao_somos_amigos())
            }
            _ => Ok(()),
        }
    }

    /// Guarda a mensagem e tira a pessoa do "está digitando".
    fn dizer(&self, c: &Central, conteudo: &Conteudo<'_>) -> Res<Value> {
        let db = c.db();
        let (mensagem, lugar, eu) = match self {
            Falando::Conversa { eu, conversa } => (
                conversas::enviar(&db, *eu, *conversa, conteudo)?,
                Lugar::Conversa(*conversa),
                *eu,
            ),
            Falando::Sala { servidor, eu, sala } => (
                mensagens::enviar(&db, *servidor, eu, *sala, conteudo)?,
                Lugar::Sala(*sala),
                eu.id,
            ),
        };
        c.digitando.parou(lugar, eu);
        Ok(json!({ "mensagem": mensagem }))
    }
}

/// A conversa que veio no corpo, se veio.
fn conversa_do_corpo(corpo: &Value) -> Option<i64> {
    let conversa = corpo.get("conversa").filter(|v| js::verdade(Some(v)))?;
    Some(js::id(Some(conversa)))
}

/// E a que veio no endereço.
fn conversa_do_endereco(p: &Pedido) -> Option<i64> {
    let conversa = p.consulta("conversa").filter(|t| !t.is_empty())?;
    Some(js::id_do_texto(Some(&conversa)))
}

fn sala_do_endereco(p: &Pedido) -> i64 {
    js::id_do_texto(p.consulta("sala").as_deref())
}

// --- mensagens ----------------------------------------------------------------------------------

/// `agora` volta para quem pediu mandar em `apagadasDesde` da próxima vez. É a hora de antes da
/// leitura: a mensagem apagada no meio dela seria perdida.
pub fn ler(c: &Central, p: &Pedido) -> Res<Value> {
    let depois_de = mensagens::marcador(p.consulta("depoisDe").as_deref());
    let apagadas_desde = p.consulta("apagadasDesde");
    let desde = apagadas_desde.as_deref();
    if let Some(conversa) = conversa_do_endereco(p) {
        let eu = quem::conta(c, p)?.id;
        let (agora, db) = (agora(), c.db());
        return Ok(json!({
            "mensagens": conversas::listar(&db, eu, conversa, depois_de)?,
            "digitando": c.digitando.quem_esta(Lugar::Conversa(conversa), eu, agora),
            "apagadas": conversas::apagadas_desde(&db, eu, conversa, desde)?,
            "agora": agora,
        }));
    }
    let Aqui { servidor, eu, .. } = quem::membro(c, p)?;
    let sala = sala_do_endereco(p);
    let (agora, db) = (agora(), c.db());
    Ok(json!({
        "mensagens": mensagens::listar(&db, servidor, &eu, sala, depois_de)?,
        "digitando": c.digitando.quem_esta(Lugar::Sala(sala), eu.id, agora),
        "apagadas": mensagens::apagadas_desde(&db, servidor, &eu, sala, desde)?,
        "agora": agora,
    }))
}

pub async fn escrever(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let corpo = p.json().await?;
    let sala = js::id(corpo.get("sala"));
    let texto = js::texto(corpo.get("texto"));
    let conteudo = Conteudo {
        texto: &texto,
        ..Conteudo::default()
    };
    Falando::novo(c, p, conversa_do_corpo(&corpo), sala)?.dizer(c, &conteudo)
}

pub async fn apagar(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let (conta, aqui) = quem::conta_e_membro(c, p)?;
    let corpo = p.json().await?;
    let quem = QuemApaga {
        conta: conta.id,
        no_servidor: aqui.as_ref().map(|a| (a.servidor, &a.eu)),
    };
    mensagens::apagar(&c.db(), quem, js::id(corpo.get("id")))
}

pub async fn mandar_gif(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let corpo = p.json().await?;
    let sala = js::id(corpo.get("sala"));
    let falando = Falando::novo(c, p, conversa_do_corpo(&corpo), sala)?;
    let url = js::texto(corpo.get("url"));
    let limite = arquivos::LIMITE_DO_GIF;
    let nome = c
        .a_parte(move |c| {
            let gif = giphy::baixar(&url, limite)?;
            arquivos::salvar_imagem(&c.ajustes.arquivos, &gif, limite)
        })
        .await?;
    let conteudo = Conteudo {
        imagem: Some(&nome),
        ..Conteudo::default()
    };
    falando.dizer(c, &conteudo)
}

pub async fn mandar_imagem(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let falando = Falando::novo(c, p, conversa_do_endereco(p), sala_do_endereco(p))?;
    falando.exigir_amizade(c)?;
    let limite = arquivos::LIMITE_DA_IMAGEM_DO_CHAT;
    let bruto = p.binario(limite, "A imagem").await?;
    let nome = c
        .a_parte(move |c| arquivos::salvar_imagem(&c.ajustes.arquivos, &bruto, limite))
        .await?;
    let texto = p.consulta("texto").unwrap_or_default();
    let conteudo = Conteudo {
        texto: &texto,
        imagem: Some(&nome),
        ..Conteudo::default()
    };
    falando.dizer(c, &conteudo)
}

pub async fn mandar_arquivo(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let falando = Falando::novo(c, p, conversa_do_endereco(p), sala_do_endereco(p))?;
    falando.exigir_amizade(c)?;
    let mut chegando = Chegando::comecar(&c.ajustes.arquivos, arquivos::LIMITE_DO_ARQUIVO).await?;
    while let Some(pedaco) = p.pedaco().await? {
        chegando.juntar(&pedaco).await?;
    }
    let (no_disco, bytes) = chegando.terminar().await?;
    let anexo = Anexo {
        no_disco,
        nome: arquivos::nome_limpo(&p.consulta("nome").unwrap_or_default()),
        bytes,
    };
    let texto = p.consulta("texto").unwrap_or_default();
    let conteudo = Conteudo {
        texto: &texto,
        anexo: Some(&anexo),
        ..Conteudo::default()
    };
    falando.dizer(c, &conteudo)
}

/// O castigo aqui não é erro: o app avisa a cada tecla, e a recusa viraria uma tarja por letra.
pub async fn digitando(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let corpo = p.json().await?;
    let agora = agora();
    if let Some(conversa) = conversa_do_corpo(&corpo) {
        let eu = quem::conta(c, p)?;
        if conversas::posso_escrever(&c.db(), eu.id, conversa)? {
            let lugar = Lugar::Conversa(conversa);
            c.digitando.avisar(lugar, eu.id, &eu.apelido, agora);
        }
        return Ok(json!({ "ok": true }));
    }
    let Aqui { servidor, eu, .. } = quem::membro(c, p)?;
    let sala = salas::visivel(&c.db(), servidor, &eu, js::id(corpo.get("sala")))?
        .filter(|s| s.de_texto())
        .ok_or_else(|| recusa(400, "Essa sala não existe, ou é de voz."))?;
    if membros::impedimento(Some(&eu), agora).is_none() {
        c.digitando
            .avisar(Lugar::Sala(sala.id), eu.id, &eu.nome, agora);
    }
    Ok(json!({ "ok": true }))
}

// --- amigos -------------------------------------------------------------------------------------

pub fn amigos(c: &Central, p: &Pedido) -> Res<Value> {
    let eu = quem::conta(c, p)?;
    Ok(amigos::listar(&c.db(), &c.atividades, eu.id)?.em_json())
}

pub async fn pedir_amizade(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let eu = quem::conta(c, p)?;
    let corpo = p.json().await?;
    amigos::pedir(&c.db(), &c.atividades, eu.id, &corpo)
}

pub async fn responder_amizade(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let eu = quem::conta(c, p)?;
    let corpo = p.json().await?;
    let aceitar = js::verdade(corpo.get("aceitar"));
    amigos::responder(&c.db(), eu.id, js::id(corpo.get("alvo")), aceitar)
}

pub async fn desfazer_amizade(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let eu = quem::conta(c, p)?;
    let corpo = p.json().await?;
    amigos::desfazer(&c.db(), eu.id, js::id(corpo.get("alvo")))
}

pub async fn abrir_conversa(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let eu = quem::conta(c, p)?;
    let corpo = p.json().await?;
    let alvo = js::id(corpo.get("alvo"));
    let conversa = conversas::abrir(&c.db(), &c.atividades, eu.id, alvo)?;
    Ok(json!({ "conversa": conversa }))
}
