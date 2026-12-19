//! Entrar, sair, a própria conta e o que é só dela.

use std::sync::Arc;

use serde_json::{Value, json};

use super::quem::{self, Aqui};
use super::{call, juntar};
use crate::banco::Db;
use crate::categorias;
use crate::central::Central;
use crate::contas::{self, Conta, ERROS_POR_CODIGO, Sessao, chave_do_apelido};
use crate::email::Carta;
use crate::erro::{Erro, Res, recusa};
use crate::http::Pedido;
use crate::membros;
use crate::plataforma;
use crate::presenca;
use crate::registro::dizer;
use crate::relatos;
use crate::relogio::agora;
use crate::repositorios::{membros as tabela_de_membros, servidores as tabela_de_servidores};
use crate::salas;
use crate::servidores;
use crate::versoes;

fn estado_do_email(c: &Central, db: &Db, conta: &Conta) -> Res<Value> {
    let ligado = c.correio.ligado();
    Ok(json!({
        "emailLigado": ligado,
        "email": conta.email,
        "emailPendente": contas::email_pendente(db, conta.id, agora())?,
        "precisaDeEmail": ligado && conta.email.is_none(),
    }))
}

/// O que recebe quem não está em servidor nenhum. Tendo sido banido do único que tinha, ainda sabe
/// por que não entra.
fn sem_servidor(c: &Central, db: &Db, conta: &Conta) -> Res<Value> {
    let membro = match tabela_de_membros::qualquer_servidor(db, conta.id)? {
        Some(servidor) => membros::buscar(db, servidor, conta.id)?,
        None => None,
    };
    Ok(json!({
        "eu": match &membro {
            Some(m) => m.ver(&c.atividades),
            None => quem::ver_conta(c, conta),
        },
        "servidor": null,
        "servidores": [],
        "salas": [],
        "impedimento": membro.as_ref().and_then(|m| membros::impedimento(Some(m), agora())),
    }))
}

/// O dono escolhido no ambiente entra sozinho no servidor de casa, enquanto ninguém o criou. Os
/// outros só entram em servidor por convite.
fn garantir_casa_do_dono(c: &Central, db: &Db, conta: &Conta) -> Res<()> {
    let dono = &c.ajustes.dono;
    if chave_do_apelido(dono) == conta.apelido_chave
        && tabela_de_servidores::quem_criou(db, c.casa)?.is_none()
    {
        membros::garantir(db, c.casa, conta, Some(dono))?;
    }
    Ok(())
}

/// Tudo o que o app precisa para abrir já desenhado, logo depois de entrar.
fn sessao_de_quem_entrou(c: &Central, db: &Db, sessao: &Sessao) -> Res<Value> {
    let Sessao { conta, token } = sessao;
    plataforma::garantir_dono_da_saga(db, &c.ajustes.dono)?;
    garantir_casa_do_dono(c, db, conta)?;
    let comeco = juntar(json!({ "token": token }), estado_do_email(c, db, conta)?);
    let meus = servidores::meus(db, conta.id)?;
    let primeiro = servidores::meus_ids(db, conta.id)?.first().copied();
    let eu = match primeiro {
        Some(servidor) => membros::buscar(db, servidor, conta.id)?.map(|eu| (servidor, eu)),
        None => None,
    };
    let Some((servidor, eu)) = eu else {
        return Ok(juntar(comeco, sem_servidor(c, db, conta)?));
    };
    Ok(juntar(
        comeco,
        json!({
            "eu": eu.ver(&c.atividades),
            "servidor": servidores::buscar(db, servidor)?,
            "servidores": meus,
            "salas": salas::de(db, servidor, &eu)?,
            "categorias": categorias::listar(db, servidor)?,
            "impedimento": membros::impedimento(Some(&eu), agora()),
        }),
    ))
}

// --- o correio ----------------------------------------------------------------------------------

async fn mandar_codigo(c: &Arc<Central>, para: String, carta: Carta) -> Res<()> {
    let agora = agora();
    if !c.correio.tem_vaga(agora) {
        return Err(recusa(
            429,
            "A Saga já mandou e-mails demais nesta hora. Tente daqui a pouco.",
        ));
    }
    c.correio.anotar(agora);
    c.a_parte(move |c| c.correio.mandar(&para, &carta)).await
}

/// Guarda o endereço à espera do código e manda o código para ele. Não saindo, o pendente é apagado:
/// a tela pediria um código que ninguém recebeu.
async fn avisar_por_email(c: &Arc<Central>, conta: i64, endereco: Value) -> Res<String> {
    let emitido = c
        .com_senha(move |c| contas::pedir_email(&c.banco, conta, Some(&endereco)))
        .await?;
    let carta = Carta::de_confirmacao(&emitido.conta.apelido, &emitido.codigo);
    if let Err(e) = mandar_codigo(c, emitido.email.clone(), carta).await {
        contas::desistir_do_email(&c.db(), conta)?;
        return Err(e);
    }
    Ok(emitido.email)
}

// --- as rotas -----------------------------------------------------------------------------------

/// A conta nasce mesmo que o e-mail não saia: o motivo vai junto da sessão. Devolver erro deixaria a
/// conta criada atrás de uma tela que diz "não deu", e o apelido "já em uso" na segunda tentativa.
pub async fn cadastrar(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let corpo = p.json().await?;
    let pede_email = c.correio.ligado();
    let endereco = corpo.get("email").cloned().filter(|_| pede_email);
    let sessao = c
        .com_senha(move |c| contas::criar_conta_e_entrar(&c.banco, &corpo, pede_email))
        .await?;
    let aviso = match endereco {
        None => json!({}),
        Some(endereco) => match avisar_por_email(c, sessao.conta.id, endereco).await {
            Ok(email) => json!({ "emailPendente": email }),
            Err(Erro::Recusa(r)) => json!({ "emailErro": r.mensagem }),
            Err(e) => return Err(e),
        },
    };
    Ok(juntar(sessao_de_quem_entrou(c, &c.db(), &sessao)?, aviso))
}

pub async fn entrar(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let corpo = p.json().await?;
    let sessao = c
        .com_senha(move |c| contas::entrar(&c.banco, &corpo))
        .await?;
    sessao_de_quem_entrou(c, &c.db(), &sessao)
}

pub async fn recuperar(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let corpo = p.json().await?;
    let sessao = c
        .com_senha(move |c| {
            contas::recuperar_senha(&c.banco, &corpo, |conta| {
                dizer(&format!(
                    "recuperação: o código de {} morreu depois de {ERROS_POR_CODIGO} erros",
                    conta.apelido
                ));
            })
        })
        .await?;
    dizer(&format!(
        "recuperação: {} trocou a senha com o código do dono",
        sessao.conta.apelido
    ));
    // O crachá da call vale doze horas e não depende da sessão: sem isto, quem estava dentro da
    // conta continuaria na call.
    let (central, conta) = (c.clone(), sessao.conta.id);
    tokio::spawn(async move { call::tirar_de_todas(&central, conta).await });
    sessao_de_quem_entrou(c, &c.db(), &sessao)
}

/// Responde igual, tenha ou não essa conta: senão viraria um jeito de descobrir quem tem.
pub async fn esqueci(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let mut corpo = p.json().await?;
    if !c.correio.ligado() {
        return Err(recusa(
            503,
            "Este servidor ainda não manda e-mail. Peça um código ao dono da Saga.",
        ));
    }
    let pronto = Ok(json!({ "ok": true }));
    if !c.correio.tem_vaga(agora()) {
        return pronto;
    }
    let quem = corpo["conta"].take();
    let emitido = c
        .com_senha(move |c| contas::pedir_codigo_de_senha(&c.banco, Some(&quem), agora()))
        .await?;
    if let Some(emitido) = emitido {
        let apelido = &emitido.conta.apelido;
        let carta = Carta::de_senha(apelido, &emitido.codigo);
        if let Err(e) = mandar_codigo(c, emitido.email, carta).await {
            contas::esquecer_codigo_de_senha(&c.db(), emitido.conta.id)?;
            return Err(e);
        }
        dizer(&format!(
            "recuperação: código de senha mandado por e-mail para {apelido}"
        ));
    }
    pronto
}

pub async fn pedir_email(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let eu = quem::conta(c, p)?;
    if !c.correio.ligado() {
        return Err(recusa(503, "Este servidor ainda não manda e-mail."));
    }
    let mut corpo = p.json().await?;
    let email = avisar_por_email(c, eu.id, corpo["email"].take()).await?;
    Ok(json!({ "ok": true, "emailPendente": email }))
}

pub async fn confirmar_email(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let eu = quem::conta(c, p)?.id;
    let corpo = p.json().await?;
    let conta = c
        .com_senha(move |c| contas::confirmar_email(&c.banco, eu, corpo.get("codigo")))
        .await?;
    dizer(&format!(
        "e-mail: {} confirmou o e-mail da conta",
        conta.apelido
    ));
    Ok(juntar(
        json!({ "ok": true }),
        estado_do_email(c, &c.db(), &conta)?,
    ))
}

pub fn desistir_do_email(c: &Central, p: &Pedido) -> Res<Value> {
    let eu = quem::conta(c, p)?;
    let db = c.db();
    contas::desistir_do_email(&db, eu.id)?;
    Ok(juntar(json!({ "ok": true }), estado_do_email(c, &db, &eu)?))
}

pub fn sair(c: &Central, p: &Pedido) -> Res<Value> {
    let db = c.db();
    if let Some(conta) = quem::da_sessao(c, &db, p)? {
        presenca::saiu(&db, &c.atividades, conta.id)?;
    }
    contas::sair(&db, p.cabecalho("x-sessao").unwrap_or(""))?;
    Ok(json!({ "ok": true }))
}

pub fn eu(c: &Central, p: &Pedido) -> Res<Value> {
    let (conta, aqui) = quem::conta_e_membro(c, p)?;
    let db = c.db();
    let email = estado_do_email(c, &db, &conta)?;
    let Some(Aqui { servidor, eu, .. }) = aqui else {
        return Ok(juntar(email, sem_servidor(c, &db, &conta)?));
    };
    Ok(juntar(
        email,
        json!({
            "eu": eu.ver(&c.atividades),
            "servidor": servidores::buscar(&db, servidor)?,
            "servidores": servidores::meus(&db, conta.id)?,
            "salas": salas::de(&db, servidor, &eu)?,
            "impedimento": membros::impedimento(Some(&eu), agora()),
        }),
    ))
}

pub async fn mudar_nome(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let Aqui { servidor, eu, .. } = quem::membro(c, p)?;
    let corpo = p.json().await?;
    let novo = membros::mudar_nome_exibido(&c.db(), servidor, eu.id, corpo.get("nome"))?;
    Ok(json!({ "eu": novo.ver(&c.atividades) }))
}

pub async fn trocar_senha(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    quem::conta(c, p)?;
    let corpo = p.json().await?;
    let token = p.cabecalho("x-sessao").unwrap_or("").to_owned();
    let encerradas = c
        .com_senha(move |c| contas::trocar_minha_senha(&c.banco, &c.anotadas, &token, &corpo))
        .await?;
    Ok(json!({ "ok": true, "encerradas": encerradas }))
}

pub async fn presenca(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let eu = quem::conta(c, p)?;
    let corpo = p.json().await?;
    let status = presenca::bater(
        &c.db(),
        &c.atividades,
        eu.id,
        corpo.get("status"),
        corpo.get("atividade"),
    )?;
    Ok(json!({ "status": status }))
}

pub async fn relatar(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let quem = quem::da_sessao(c, &c.db(), p)?.map(|conta| conta.id);
    let corpo = p.json().await?;
    let id = relatos::relatar(&c.db(), quem, &corpo, agora())?;
    Ok(json!({ "relato": { "id": id } }))
}

pub fn pix(c: &Central, p: &Pedido) -> Res<Value> {
    quem::conta(c, p)?;
    Ok(json!({ "codigo": c.ajustes.pix.codigo }))
}

/// Sem conta, porque o app pergunta antes de entrar.
pub async fn atualizacao(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let sistema = p.consulta("sistema").unwrap_or_default();
    c.a_parte(move |c| versoes::ver(&c.ajustes.atualizacoes, &sistema))
        .await
}
