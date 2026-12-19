//! A conversa privada entre dois amigos. Deixando de ser amigos, dá para ler e não para escrever.

use std::collections::HashMap;

use serde_json::{Value, json};

use crate::amigos::{self, Cara};
use crate::banco::Db;
use crate::contas::Conta;
use crate::erro::{Res, recusa};
use crate::js;
use crate::mensagens::{self, Conteudo, Onde};
use crate::presenca::Atividades;
use crate::relogio::agora;
use crate::repositorios::conversas::{self as tabela, Linha};
use crate::repositorios::mensagens::{self as tabela_de_mensagens, Nova};
use crate::repositorios::usuarios;

const SEM_AUTOR: &str = "alguém";

/// Conversa de que não faço parte responde como conversa que não existe.
fn exigir_minha(db: &Db, eu: i64, conversa: i64) -> Res<()> {
    if tabela::sou_dela(db, conversa, eu)? {
        Ok(())
    } else {
        Err(recusa(404, "Essa conversa não existe."))
    }
}

/// O outro, e se ainda somos amigos.
fn com_quem(db: &Db, eu: i64, conversa: i64) -> Res<(Option<Conta>, bool)> {
    let outro = match tabela::o_outro(db, conversa, eu)? {
        Some(id) => usuarios::por_id(db, id)?,
        None => None,
    };
    let amigos = match &outro {
        Some(o) => amigos::sao_amigos(db, eu, o.id)?,
        None => false,
    };
    Ok((outro, amigos))
}

pub fn abrir(db: &Db, atividades: &Atividades, eu: i64, alvo: i64) -> Res<Value> {
    let outro = usuarios::por_id(db, alvo)?
        .filter(|o| o.id != eu)
        .ok_or_else(|| recusa(404, "Essa pessoa não existe."))?;
    if !amigos::sao_amigos(db, eu, outro.id)? {
        return Err(recusa(
            403,
            format!(
                "Vocês precisam ser amigos para conversar. Mande um pedido para {}.",
                outro.apelido
            ),
        ));
    }
    let id = match tabela::entre(db, eu, outro.id)? {
        Some(id) => id,
        None => tabela::abrir(db, [eu, outro.id], agora())?,
    };
    Ok(json!({
        "id": id, "com": amigos::ver(Cara::from(&outro), atividades), "podeEscrever": true,
    }))
}

pub fn posso_escrever(db: &Db, eu: i64, conversa: i64) -> Res<bool> {
    exigir_minha(db, eu, conversa)?;
    Ok(com_quem(db, eu, conversa)?.1)
}

/// A linha de baixo na lista de conversas.
fn previa(l: &Linha, eu: i64) -> Option<String> {
    l.ultima_id?;
    let texto = match l.ultima_texto.as_deref() {
        Some(t) if !t.is_empty() => t,
        _ if l.ultima_imagem.is_some() => "GIF",
        _ => l
            .ultima_arquivo
            .as_deref()
            .filter(|a| !a.is_empty())
            .unwrap_or("arquivo"),
    };
    Some(if l.ultima_de == Some(eu) {
        format!("você: {texto}")
    } else {
        texto.to_owned()
    })
}

pub fn minhas(
    db: &Db,
    atividades: &Atividades,
    eu: i64,
    lidas: &HashMap<i64, f64>,
) -> Res<Vec<Value>> {
    tabela::minhas(db, eu)?
        .iter()
        .map(|l| {
            let com = Cara {
                id: l.outro_id,
                nome: &l.outro_nome,
                foto: l.foto.as_deref(),
                enquadramento: l.enquadramento.as_deref(),
                turbo: l.turbo,
                status: l.status.as_deref(),
                visto_em: l.visto_em,
            };
            let lida = lidas.get(&l.id).copied().unwrap_or(0.0);
            Ok(json!({
                "id": l.id,
                "com": amigos::ver(com, atividades),
                "previa": previa(l, eu),
                "ultimaEm": l.ultima_em,
                "ultimaId": l.ultima_id.unwrap_or(0),
                "naoLidas": mensagens::contar_nao_lidas(db, Onde::Conversa(l.id), lida, eu)?,
            }))
        })
        .collect()
}

pub fn listar(db: &Db, eu: i64, conversa: i64, depois_de: Option<f64>) -> Res<Vec<Value>> {
    exigir_minha(db, eu, conversa)?;
    mensagens::ler(db, Onde::Conversa(conversa), depois_de, SEM_AUTOR)
}

pub fn enviar(db: &Db, eu: i64, conversa: i64, conteudo: &Conteudo<'_>) -> Res<Value> {
    exigir_minha(db, eu, conversa)?;
    match com_quem(db, eu, conversa)? {
        (_, true) => {}
        (Some(_), false) => return Err(nao_somos_amigos()),
        (None, false) => return Err(recusa(404, "Essa conversa não existe.")),
    }
    let nova = Nova {
        usuario: eu,
        texto: mensagens::conferir(conteudo)?,
        imagem: conteudo.imagem,
        anexo: conteudo.anexo,
        bot: None,
        criado_em: agora(),
    };
    mensagens::guardar(db, Onde::Conversa(conversa), &nova, SEM_AUTOR)
}

pub fn nao_somos_amigos() -> crate::erro::Erro {
    recusa(
        403,
        "Vocês não são mais amigos. Só dá para mandar mensagem para amigos.",
    )
}

pub fn apagadas_desde(db: &Db, eu: i64, conversa: i64, desde: Option<&str>) -> Res<Vec<i64>> {
    let desde = desde.map_or(0.0, js::numero_do_texto);
    if !tabela::sou_dela(db, conversa, eu)? || desde.is_nan() || desde <= 0.0 {
        return Ok(Vec::new());
    }
    Ok(tabela_de_mensagens::apagadas_desde(
        db,
        Onde::Conversa(conversa),
        desde,
    )?)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_previa_diz_o_que_foi_e_de_quem() {
        let linha = |texto: &str, imagem: Option<&str>, arquivo: Option<&str>| Linha {
            ultima_id: Some(9),
            ultima_de: Some(2),
            ultima_texto: Some(texto.to_owned()),
            ultima_imagem: imagem.map(str::to_owned),
            ultima_arquivo: arquivo.map(str::to_owned),
            ..Linha::default()
        };
        let oi = linha("oi", None, None);
        assert_eq!(previa(&oi, 1).as_deref(), Some("oi"));
        assert_eq!(previa(&oi, 2).as_deref(), Some("você: oi"));
        assert_eq!(
            previa(&linha("", Some("a.gif"), None), 1).as_deref(),
            Some("GIF")
        );
        assert_eq!(
            previa(&linha("", None, Some("conta.pdf")), 1).as_deref(),
            Some("conta.pdf")
        );
        assert_eq!(previa(&Linha::default(), 1), None);
    }
}
