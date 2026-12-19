//! A amizade e a conversa privada, que é só entre amigos.

use std::collections::HashMap;

use central::amigos::{desfazer, listar, pedir, responder, sao_amigos};
use central::conversas;
use central::mensagens::{self, Conteudo, QuemApaga};
use central::presenca::Atividades;
use central::relogio::agora;
use serde_json::{Value, json};

use crate::casa::{Casa, id, recusou, textos};

/// Três contas, sem servidor nenhum entre elas.
fn cenario() -> (Casa, Atividades, [i64; 3]) {
    let casa = Casa::nova();
    let contas = ["tkp", "Juninho", "blankito"].map(|a| casa.conta(a).id);
    (casa, Atividades::default(), contas)
}

fn chamar(apelido: &str) -> Value {
    json!({ "apelido": apelido })
}

fn nomes(pessoas: &[Value]) -> Vec<&str> {
    pessoas
        .iter()
        .map(|p| p["nome"].as_str().unwrap())
        .collect()
}

#[test]
fn o_pedido_aceito_vira_amizade_dos_dois_lados() {
    let (casa, at, [tkp, juninho, _]) = cenario();
    let pediu = pedir(&casa.db, &at, tkp, &chamar("JUNINHO")).unwrap();
    assert_eq!(pediu["estado"], "pedido");
    assert!(!sao_amigos(&casa.db, tkp, juninho).unwrap());
    recusou(responder(&casa.db, tkp, juninho, true), 403, "");

    responder(&casa.db, juninho, tkp, true).unwrap();
    assert!(sao_amigos(&casa.db, tkp, juninho).unwrap());
    assert!(sao_amigos(&casa.db, juninho, tkp).unwrap());
    recusou(pedir(&casa.db, &at, tkp, &chamar("juninho")), 409, "");

    desfazer(&casa.db, juninho, tkp).unwrap();
    assert!(listar(&casa.db, &at, tkp).unwrap().amigos.is_empty());
}

#[test]
fn pedidos_cruzados_viram_amizade_na_hora() {
    let (casa, at, [tkp, juninho, _]) = cenario();
    pedir(&casa.db, &at, juninho, &chamar("tkp")).unwrap();
    let pediu = pedir(&casa.db, &at, tkp, &chamar("juninho")).unwrap();
    assert_eq!(pediu["estado"], "amigos");
    assert_eq!(listar(&casa.db, &at, tkp).unwrap().amigos.len(), 1);
    assert_eq!(listar(&casa.db, &at, juninho).unwrap().amigos.len(), 1);
}

#[test]
fn a_quem_nao_se_pode_pedir() {
    let (casa, at, [tkp, juninho, _]) = cenario();
    recusou(pedir(&casa.db, &at, tkp, &chamar("ninguem")), 404, "");
    recusou(pedir(&casa.db, &at, tkp, &json!({ "alvo": 9999 })), 404, "");
    recusou(
        pedir(&casa.db, &at, tkp, &chamar("tkp")),
        400,
        "se adicionar",
    );
    // Pelo menu da pessoa o que se tem na mão é o id.
    let pediu = pedir(&casa.db, &at, tkp, &json!({ "alvo": juninho })).unwrap();
    assert_eq!(pediu["amigo"]["nome"], "Juninho");
    recusou(pedir(&casa.db, &at, tkp, &chamar("juninho")), 409, "");
}

#[test]
fn a_lista_separa_amigos_recebidos_e_enviados() {
    let (casa, at, [tkp, juninho, blankito]) = cenario();
    casa.conta("tava1");
    pedir(&casa.db, &at, tkp, &chamar("juninho")).unwrap();
    responder(&casa.db, juninho, tkp, true).unwrap();
    pedir(&casa.db, &at, tkp, &chamar("tava1")).unwrap();
    pedir(&casa.db, &at, blankito, &chamar("tkp")).unwrap();

    let minha = listar(&casa.db, &at, tkp).unwrap();
    assert_eq!(nomes(&minha.amigos), ["Juninho"]);
    assert_eq!(nomes(&minha.enviados), ["tava1"]);
    assert_eq!(nomes(&minha.recebidos), ["blankito"]);

    // Recusar apaga o pedido, e o outro pode pedir de novo.
    responder(&casa.db, tkp, blankito, false).unwrap();
    assert!(listar(&casa.db, &at, tkp).unwrap().recebidos.is_empty());
    pedir(&casa.db, &at, blankito, &chamar("tkp")).unwrap();
}

/// Cargo, nome exibido e identificador são de um servidor, e aqui não há servidor.
#[test]
fn o_amigo_aparece_como_conta() {
    let (casa, at, [tkp, ..]) = cenario();
    let pediu = pedir(&casa.db, &at, tkp, &chamar("juninho")).unwrap();
    let mut campos: Vec<&str> = pediu["amigo"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    campos.sort_unstable();
    let esperados = "atividade enquadramento foto id nome status turbo";
    assert_eq!(campos.join(" "), esperados);
}

// --- a conversa privada -------------------------------------------------------------------------

fn dizer(casa: &Casa, quem: i64, conversa: i64, texto: &str) -> central::erro::Res<Value> {
    let conteudo = Conteudo {
        texto,
        ..Conteudo::default()
    };
    conversas::enviar(&casa.db, quem, conversa, &conteudo)
}

fn amigos(casa: &Casa, at: &Atividades, a: i64, b: i64) -> i64 {
    pedir(&casa.db, at, a, &json!({ "alvo": b })).unwrap();
    responder(&casa.db, b, a, true).unwrap();
    id(&conversas::abrir(&casa.db, at, a, b).unwrap())
}

#[test]
fn sem_amizade_nao_ha_conversa_e_para_os_outros_ela_nao_existe() {
    let (casa, at, [tkp, juninho, blankito]) = cenario();
    recusou(conversas::abrir(&casa.db, &at, tkp, juninho), 403, "amigos");
    let conversa = amigos(&casa, &at, tkp, juninho);
    let do_outro_lado = conversas::abrir(&casa.db, &at, juninho, tkp).unwrap();
    assert_eq!(id(&do_outro_lado), conversa);

    recusou(
        conversas::listar(&casa.db, blankito, conversa, None),
        404,
        "",
    );
    recusou(dizer(&casa, blankito, conversa, "oi"), 404, "");
}

#[test]
fn a_mensagem_e_da_conta_e_a_lista_traz_a_previa() {
    let (casa, at, [tkp, juninho, _]) = cenario();
    let conversa = amigos(&casa, &at, tkp, juninho);
    let mandada = dizer(&casa, tkp, conversa, "to subindo").unwrap();
    assert_eq!(mandada["nome"], "tkp");
    assert_eq!(mandada["idExibido"], Value::Null);
    let ultima = id(&dizer(&casa, juninho, conversa, "te espero no Geral").unwrap());

    let minhas = |quem, lidas: &[(i64, f64)]| {
        let lidas: HashMap<i64, f64> = lidas.iter().copied().collect();
        conversas::minhas(&casa.db, &at, quem, &lidas)
            .unwrap()
            .remove(0)
    };
    let do_tkp = minhas(tkp, &[]);
    assert_eq!(do_tkp["com"]["nome"], "Juninho");
    assert_eq!(do_tkp["previa"], "te espero no Geral");
    assert_eq!(do_tkp["naoLidas"], 1);
    let lida = minhas(tkp, &[(conversa, ultima as f64)]);
    assert_eq!(lida["naoLidas"], 0);
    assert_eq!(minhas(juninho, &[])["previa"], "você: te espero no Geral");
}

#[test]
fn desfazer_a_amizade_fecha_o_campo_e_guarda_o_que_foi_dito() {
    let (casa, at, [tkp, juninho, _]) = cenario();
    let conversa = amigos(&casa, &at, tkp, juninho);
    dizer(&casa, tkp, conversa, "combinado").unwrap();
    desfazer(&casa.db, juninho, tkp).unwrap();

    recusou(dizer(&casa, tkp, conversa, "e aí?"), 403, "");
    let lidas = conversas::listar(&casa.db, tkp, conversa, None).unwrap();
    assert_eq!(textos(&lidas), ["combinado"]);
    amigos(&casa, &at, tkp, juninho);
    dizer(&casa, tkp, conversa, "e aí?").unwrap();
}

#[test]
fn na_conversa_cada_um_apaga_so_o_que_disse() {
    let (casa, at, [tkp, juninho, blankito]) = cenario();
    let conversa = amigos(&casa, &at, tkp, juninho);
    let mensagem = id(&dizer(&casa, tkp, conversa, "esquece isso").unwrap());
    let antes = agora().to_string();
    let apagar = |conta| {
        let quem = QuemApaga {
            conta,
            no_servidor: None,
        };
        mensagens::apagar(&casa.db, quem, mensagem)
    };
    recusou(apagar(juninho), 403, "");
    apagar(tkp).unwrap();

    let sumidas = |quem| conversas::apagadas_desde(&casa.db, quem, conversa, Some(&antes)).unwrap();
    assert_eq!(sumidas(juninho), [mensagem]);
    assert!(sumidas(blankito).is_empty());
}
