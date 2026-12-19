//! As mensagens das salas: ler, mandar, apagar e contar as não lidas.

use std::collections::HashMap;

use serde_json::{Value, json};

use crate::banco::Db;
use crate::enquadramento;
use crate::erro::{Res, recusa};
use crate::js;
use crate::membros::{self, Membro};
use crate::permissoes::pode_apagar_mensagem;
use crate::relogio::agora;
use crate::repositorios::conversas as tabela_de_conversas;
use crate::repositorios::mensagens::{self as tabela, Linha, Nova};
pub use crate::repositorios::mensagens::{Anexo, Onde};
use crate::salas::{self, Sala};

const TAMANHO_MAXIMO: usize = 2000;
/// Quantas mensagens vão de cada vez.
pub const QUANTAS: i64 = 100;

pub fn ver(m: &Linha, sem_autor: &str) -> Value {
    json!({
        "id": m.id,
        "texto": m.texto,
        "imagem": m.imagem,
        "arquivo": m.arquivo.as_ref().map(|url| json!({
            "url": url,
            "nome": m.arquivo_nome.as_deref().unwrap_or("arquivo"),
            "bytes": m.arquivo_bytes.unwrap_or(0),
        })),
        "bot": m.bot.as_deref().and_then(|b| serde_json::from_str::<Value>(b).ok()),
        "criadoEm": m.criado_em,
        "autorId": m.usuario,
        "nome": m.nome.as_deref().unwrap_or(sem_autor),
        "foto": m.foto,
        "enquadramento": enquadramento::ler(m.enquadramento.as_deref()),
        "turbo": m.turbo,
        "idExibido": m.id_exibido,
    })
}

/// O `depoisDe` do pedido. Zero e o que não é número pedem as últimas.
pub fn marcador(texto: Option<&str>) -> Option<f64> {
    texto
        .map(js::numero_do_texto)
        .filter(|n| !n.is_nan() && *n != 0.0)
}

pub fn ler(db: &Db, onde: Onde, depois_de: Option<f64>, sem_autor: &str) -> Res<Vec<Value>> {
    let linhas = match depois_de {
        Some(id) => tabela::depois_de(db, onde, id, QUANTAS)?,
        None => tabela::ultimas(db, onde, QUANTAS)?,
    };
    Ok(linhas.iter().map(|m| ver(m, sem_autor)).collect())
}

fn exigir_sala(db: &Db, servidor: i64, quem: &Membro, sala: i64) -> Res<Sala> {
    salas::visivel(db, servidor, quem, sala)?.ok_or_else(|| recusa(404, "Essa sala não existe."))
}

fn sem_autor(sala: &Sala) -> &'static str {
    if sala.de_notas() { "Saga" } else { "alguém" }
}

pub fn listar(
    db: &Db,
    servidor: i64,
    quem: &Membro,
    sala: i64,
    depois_de: Option<f64>,
) -> Res<Vec<Value>> {
    let sala = exigir_sala(db, servidor, quem, sala)?;
    let onde = Onde::Sala {
        servidor,
        sala: sala.id,
    };
    ler(db, onde, depois_de, sem_autor(&sala))
}

/// O que se manda numa mensagem: texto, ou uma imagem, ou um anexo, ou texto com um dos dois.
#[derive(Debug, Default)]
pub struct Conteudo<'a> {
    pub texto: &'a str,
    pub imagem: Option<&'a str>,
    pub anexo: Option<&'a Anexo>,
}

/// O texto pronto para guardar, se a mensagem tem o que dizer e cabe.
pub fn conferir<'a>(conteudo: &Conteudo<'a>) -> Res<&'a str> {
    let limpo = js::aparar(conteudo.texto);
    if limpo.is_empty() && conteudo.imagem.is_none() && conteudo.anexo.is_none() {
        return Err(recusa(400, "Mensagem vazia."));
    }
    if js::tamanho(limpo) > TAMANHO_MAXIMO {
        return Err(recusa(
            400,
            format!("A mensagem passa de {TAMANHO_MAXIMO} caracteres."),
        ));
    }
    Ok(limpo)
}

/// Guarda e devolve a mensagem como todo mundo vai lê-la.
pub fn guardar(db: &Db, onde: Onde, nova: &Nova<'_>, sem_autor: &str) -> Res<Value> {
    let id = tabela::inserir(db, onde, nova)?;
    let linhas = tabela::depois_de(db, onde, (id - 1) as f64, 1)?;
    Ok(linhas.first().map_or(Value::Null, |m| ver(m, sem_autor)))
}

pub fn enviar(
    db: &Db,
    servidor: i64,
    quem: &Membro,
    sala: i64,
    conteudo: &Conteudo<'_>,
) -> Res<Value> {
    let sala = exigir_sala(db, servidor, quem, sala)?;
    let texto = conferir(conteudo)?;
    let nova = Nova {
        usuario: quem.id,
        texto,
        imagem: conteudo.imagem,
        anexo: conteudo.anexo,
        bot: None,
        criado_em: agora(),
    };
    let onde = Onde::Sala {
        servidor,
        sala: sala.id,
    };
    guardar(db, onde, &nova, sem_autor(&sala))
}

/// O cartão do bot de música, em nome de quem deu o comando. O `texto` é o que lê quem tem uma Saga
/// de antes do bot.
pub fn enviar_do_bot(
    db: &Db,
    servidor: i64,
    quem: &Membro,
    sala: i64,
    texto: &str,
    bot: &Value,
) -> Res<Value> {
    let sala = exigir_sala(db, servidor, quem, sala)?;
    let bot = bot.to_string();
    let nova = Nova {
        usuario: quem.id,
        texto: js::comeco(texto, TAMANHO_MAXIMO),
        bot: Some(&bot),
        criado_em: agora(),
        ..Nova::default()
    };
    let onde = Onde::Sala {
        servidor,
        sala: sala.id,
    };
    guardar(db, onde, &nova, sem_autor(&sala))
}

/// Quem apaga: a conta, e o membro se o pedido veio de dentro de um servidor.
#[derive(Debug, Clone, Copy)]
pub struct QuemApaga<'a> {
    pub conta: i64,
    pub no_servidor: Option<(i64, &'a Membro)>,
}

pub fn apagar(db: &Db, quem: QuemApaga<'_>, id: i64) -> Res<Value> {
    let nao_existe = || recusa(404, "Essa mensagem não existe.");
    let msg = tabela::buscar(db, id)?.ok_or_else(nao_existe)?;
    let pronto = json!({ "ok": true, "id": msg.id });
    if msg.apagada {
        return Ok(pronto);
    }
    let minha = msg.usuario == Some(quem.conta);
    if let Some(conversa) = msg.conversa {
        if !tabela_de_conversas::sou_dela(db, conversa, quem.conta)? {
            return Err(nao_existe());
        }
        if !minha {
            return Err(recusa(
                403,
                "Não dá para apagar: numa conversa privada, cada um apaga só o que disse.",
            ));
        }
    } else {
        let (servidor, membro) = quem.no_servidor.ok_or_else(nao_existe)?;
        let sala =
            salas::visivel(db, servidor, membro, msg.sala.unwrap_or(0))?.ok_or_else(nao_existe)?;
        let autor = match msg.usuario {
            Some(id) => membros::buscar(db, servidor, id)?,
            None => None,
        };
        pode_apagar_mensagem(
            membro.quem(),
            autor.as_ref().map(Membro::quem),
            minha,
            sala.de_notas(),
        )
        .map_err(|motivo| recusa(403, format!("Não dá para apagar: {motivo}.")))?;
    }
    tabela::apagar(db, msg.id, quem.conta, agora())?;
    Ok(pronto)
}

/// Os ids apagados desde a última leitura, para sumirem também da tela dos outros.
pub fn apagadas_desde(
    db: &Db,
    servidor: i64,
    quem: &Membro,
    sala: i64,
    desde: Option<&str>,
) -> Res<Vec<i64>> {
    let desde = desde.map_or(0.0, js::numero_do_texto);
    match salas::visivel(db, servidor, quem, sala)? {
        Some(sala) if desde > 0.0 => {
            let onde = Onde::Sala {
                servidor,
                sala: sala.id,
            };
            Ok(tabela::apagadas_desde(db, onde, desde)?)
        }
        _ => Ok(Vec::new()),
    }
}

pub fn contar_nao_lidas(db: &Db, onde: Onde, desde: f64, exceto: i64) -> Res<i64> {
    Ok(tabela::contar_depois_de(db, onde, desde, exceto)?)
}

/// `"3:120,7:0"`: até onde li, sala por sala. O que não se entende fica de fora.
pub fn ler_marcadores(texto: Option<&str>) -> HashMap<i64, f64> {
    texto
        .unwrap_or("")
        .split(',')
        .filter_map(|parte| {
            let mut campos = parte.split(':');
            let sala = js::id_do_texto(campos.next());
            let lida = js::numero_do_texto(campos.next()?);
            (sala > 0 && lida >= 0.0).then_some((sala, lida))
        })
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn marcadores_tortos_ficam_de_fora() {
        let lidos = ler_marcadores(Some("3:120,7:0,x:5,9,4:-1,0:3"));
        assert_eq!(lidos, HashMap::from([(3, 120.0), (7, 0.0)]));
        assert!(ler_marcadores(None).is_empty());
    }

    #[test]
    fn o_marcador_zero_pede_as_ultimas() {
        assert_eq!(marcador(Some("0")), None);
        assert_eq!(marcador(Some("abc")), None);
        assert_eq!(marcador(Some("12")), Some(12.0));
    }
}
