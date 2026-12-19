//! Foto e banner, de gente e de servidor: subir, escolher do Giphy e enquadrar.

use std::sync::Arc;

use serde_json::{Value, json};

use super::quem::{self, Aqui};
use crate::arquivos;
use crate::banco::Db;
use crate::central::Central;
use crate::contas::Conta;
use crate::enquadramento;
use crate::erro::{Res, recusa, recusa_de};
use crate::giphy;
use crate::http::Pedido;
use crate::js;
use crate::repositorios::{Papel, servidores as tabela_de_servidores, usuarios};
use crate::servidores;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeQuem {
    Minha,
    DoServidor,
}

/// De quem é a imagem que vai mudar, já conferido que se pode mudá-la.
struct Alvo {
    conta: Conta,
    /// Nada é de quem não está em servidor nenhum e muda a própria foto.
    servidor: Option<i64>,
    de: DeQuem,
    papel: Papel,
}

impl Alvo {
    fn novo(c: &Central, p: &Pedido, de: DeQuem, papel: Papel) -> Res<Self> {
        if de == DeQuem::DoServidor {
            let Aqui {
                conta,
                servidor,
                eu,
            } = quem::membro(c, p)?;
            if !eu.pode("gerirServidor") {
                return Err(recusa(
                    403,
                    "Seu cargo não permite mudar a imagem do servidor.",
                ));
            }
            return Ok(Alvo {
                conta,
                servidor: Some(servidor),
                de,
                papel,
            });
        }
        let (conta, aqui) = quem::conta_e_membro(c, p)?;
        Ok(Alvo {
            conta,
            servidor: aqui.map(|a| a.servidor),
            de,
            papel,
        })
    }

    /// Guarda o arquivo. Imagem animada na própria conta é do Berserk; no servidor, de quem o gere.
    async fn guardar(&self, c: &Arc<Central>, bruto: Vec<u8>) -> Res<String> {
        let limite = arquivos::limite_da_imagem(self.papel);
        let nome = c
            .a_parte(move |c| arquivos::salvar_imagem(&c.ajustes.arquivos, &bruto, limite))
            .await?;
        if nome.ends_with(".gif") && self.de == DeQuem::Minha && !self.conta.turbo {
            return Err(recusa_de(
                "turbo",
                403,
                "Imagem animada é do Berserk. Peça ao dono, ou use PNG, JPG ou WEBP.",
            ));
        }
        Ok(nome)
    }

    fn servidor_do_alvo(&self) -> Option<i64> {
        self.servidor.filter(|_| self.de == DeQuem::DoServidor)
    }

    fn enquadramento(&self, db: &Db) -> Res<Option<String>> {
        Ok(match self.servidor_do_alvo() {
            Some(s) => tabela_de_servidores::ler_enquadramento(db, s)?,
            None => usuarios::ler_enquadramento(db, self.conta.id)?,
        })
    }

    /// Como ficou depois da mudança.
    fn ver(&self, c: &Central, db: &Db) -> Res<Value> {
        Ok(match self.servidor_do_alvo() {
            Some(s) => json!({ "servidor": servidores::buscar(db, s)? }),
            None => json!({ "eu": quem::eu_depois(c, db, self.conta.id, self.servidor)? }),
        })
    }
}

/// Corpo vazio tira a imagem. Trocar zera o enquadramento dela: ele é de onde aquela imagem foi
/// arrastada, e na nova mostraria um canto qualquer, aproximado.
pub async fn trocar(c: &Arc<Central>, p: &mut Pedido, de: DeQuem, papel: Papel) -> Res<Value> {
    let alvo = Alvo::novo(c, p, de, papel)?;
    let bruto = p
        .binario(arquivos::limite_da_imagem(papel), "A imagem")
        .await?;
    let nome = if bruto.is_empty() {
        None
    } else {
        Some(alvo.guardar(c, bruto).await?)
    };
    let db = c.db();
    let novo = enquadramento::guardar(alvo.enquadramento(&db)?.as_deref(), papel, None);
    let (nome, novo) = (nome.as_deref(), novo.as_deref());
    match alvo.servidor_do_alvo() {
        Some(s) => tabela_de_servidores::trocar_imagem_e_enquadramento(&db, s, papel, nome, novo)?,
        None => usuarios::trocar_imagem_e_enquadramento(&db, alvo.conta.id, papel, nome, novo)?,
    };
    alvo.ver(c, &db)
}

/// O GIF escolhido na busca vira a imagem. O enquadramento de antes fica, como sempre ficou.
pub async fn usar_gif(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    quem::conta(c, p)?;
    let corpo = p.json().await?;
    let onde = js::texto(corpo.get("onde"));
    let mut partes = onde.split('.');
    let de = match partes.next() {
        Some("usuario") => Some(DeQuem::Minha),
        Some("servidor") => Some(DeQuem::DoServidor),
        _ => None,
    };
    let papel = partes.next().and_then(Papel::de);
    let (Some(de), Some(papel)) = (de, papel) else {
        return Err(recusa(400, "Não sei onde pôr essa imagem."));
    };
    let alvo = Alvo::novo(c, p, de, papel)?;
    let url = js::texto(corpo.get("url"));
    let bruto = c
        .a_parte(move |_| giphy::baixar(&url, arquivos::limite_da_imagem(papel)))
        .await?;
    let nome = alvo.guardar(c, bruto).await?;
    let db = c.db();
    match alvo.servidor_do_alvo() {
        Some(s) => tabela_de_servidores::trocar_imagem(&db, s, papel, &nome)?,
        None => usuarios::trocar_imagem(&db, alvo.conta.id, papel, &nome)?,
    };
    alvo.ver(c, &db)
}

fn papel_do_corpo(corpo: &Value) -> Option<Papel> {
    corpo
        .get("papel")
        .and_then(Value::as_str)
        .and_then(Papel::de)
}

pub async fn enquadrar_minha(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let (conta, aqui) = quem::conta_e_membro(c, p)?;
    let corpo = p.json().await?;
    let papel = papel_do_corpo(&corpo)
        .ok_or_else(|| recusa(400, "Só dá para enquadrar a foto ou o banner."))?;
    let db = c.db();
    let atual = usuarios::ler_enquadramento(&db, conta.id)?;
    let novo = enquadramento::guardar(atual.as_deref(), papel, corpo.get("valor"));
    usuarios::guardar_enquadramento(&db, conta.id, novo.as_deref())?;
    let eu = quem::eu_depois(c, &db, conta.id, aqui.map(|a| a.servidor))?;
    Ok(json!({ "eu": eu }))
}

pub async fn enquadrar_do_servidor(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    let Aqui { servidor, eu, .. } = quem::membro(c, p)?;
    if !eu.pode("gerirServidor") {
        return Err(recusa(
            403,
            "Seu cargo não permite mudar a imagem do servidor.",
        ));
    }
    let corpo = p.json().await?;
    let papel = papel_do_corpo(&corpo)
        .ok_or_else(|| recusa(400, "Só dá para enquadrar a foto ou a capa."))?;
    let db = c.db();
    let atual = tabela_de_servidores::ler_enquadramento(&db, servidor)?;
    let novo = enquadramento::guardar(atual.as_deref(), papel, corpo.get("valor"));
    tabela_de_servidores::guardar_enquadramento(&db, servidor, novo.as_deref())?;
    Ok(json!({ "servidor": servidores::buscar(&db, servidor)? }))
}

/// O ícone do jogo aberto, para quem joga algo que não está na Steam.
pub async fn icone_de_jogo(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    quem::conta(c, p)?;
    let bruto = p.binario(arquivos::LIMITE_DO_ICONE, "O ícone").await?;
    let nome = c
        .a_parte(move |c| arquivos::salvar_icone_de_jogo(&c.ajustes.arquivos, &bruto))
        .await?;
    Ok(json!({ "imagem": nome }))
}

pub async fn buscar_gifs(c: &Arc<Central>, p: &mut Pedido) -> Res<Value> {
    quem::conta(c, p)?;
    let (termo, limite) = (p.consulta("q"), p.consulta("limite"));
    let gifs = c
        .a_parte(move |c| giphy::buscar(&c.ajustes.giphy, termo.as_deref(), limite.as_deref()))
        .await?;
    Ok(json!({ "gifs": gifs }))
}
