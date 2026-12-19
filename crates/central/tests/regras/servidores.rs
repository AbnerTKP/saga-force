//! Criar, convidar, entrar e sair; e os cargos que cada servidor desenha.

use central::membros::{self, Membro, banir};
use central::{cargos, servidores};
use serde_json::{Value, json};

use crate::casa::{Casa, nome, recusou};

fn convidar(casa: &Casa, quem: &Membro, max_usos: Value) -> Option<Value> {
    let convite = servidores::criar_convite(&casa.db, casa.id, quem, Some(&max_usos)).unwrap();
    Some(convite["codigo"].clone())
}

#[test]
fn o_convite_e_a_porta() {
    let casa = Casa::nova();
    let dono = casa.entra("abner");
    let [bruno, caio, duda] = ["bruno", "caio", "duda"].map(|a| casa.conta(a).id);
    let usar =
        |quem, codigo: &Option<Value>| servidores::usar_convite(&casa.db, quem, codigo.as_ref());
    let codigo = convidar(&casa, &dono, json!(2));
    assert_eq!(usar(bruno, &codigo).unwrap()["id"], casa.id);
    // Quem já está dentro não gasta uso; quem chega depois do último ouve um não.
    usar(bruno, &codigo).unwrap();
    usar(caio, &codigo).unwrap();
    recusou(usar(duda, &codigo), 404, "Convite inválido");
    recusou(usar(duda, &nome("INVENTAD")), 404, "Convite inválido");

    let aberto = convidar(&casa, &dono, Value::Null);
    banir(&casa.db, casa.id, dono.id, bruno).unwrap();
    recusou(usar(bruno, &aberto), 403, "banido");
    let minusculo = aberto.as_ref().unwrap().as_str().unwrap().to_lowercase();
    usar(duda, &nome(&minusculo)).unwrap();
}

#[test]
fn sem_convidar_no_cargo_nao_sai_convite() {
    let casa = Casa::nova();
    casa.entra("abner");
    let bruno = casa.entra("bruno");
    convidar(&casa, &bruno, Value::Null);
    casa.faz(r#"UPDATE cargos SET permissoes = '["banir"]' WHERE nome = 'Membro'"#);
    let bruno = casa.de_novo(&bruno);
    recusou(
        servidores::criar_convite(&casa.db, casa.id, &bruno, None),
        403,
        "convidar",
    );
}

#[test]
fn da_para_sair_menos_de_quem_se_criou() {
    let casa = Casa::nova();
    let (dono, bruno) = (casa.entra("abner"), casa.entra("bruno"));
    recusou(servidores::sair(&casa.db, casa.id, dono.id), 409, "criou");
    servidores::sair(&casa.db, casa.id, bruno.id).unwrap();
    recusou(servidores::sair(&casa.db, casa.id, bruno.id), 404, "");

    let toca = servidores::criar(&casa.db, bruno.id, nome("Toca").as_ref()).unwrap();
    let na_toca = membros::buscar(&casa.db, toca["id"].as_i64().unwrap(), bruno.id)
        .unwrap()
        .unwrap();
    assert!(na_toca.cargo.unwrap().dono);
    assert_eq!(servidores::meus(&casa.db, bruno.id).unwrap().len(), 1);
    for ruim in ["", "x", &"x".repeat(41)] {
        recusou(
            servidores::criar(&casa.db, bruno.id, nome(ruim).as_ref()),
            400,
            "2 a 40",
        );
    }
}

#[test]
fn o_cargo_apagado_devolve_a_gente_dele_ao_mais_baixo() {
    let casa = Casa::nova();
    let (dono, bruno) = (casa.entra("abner"), casa.entra("bruno"));
    let pedido = json!({ "nome": "Xerife", "nivel": 60, "permissoes": ["banir", "voar"] });
    let xerife = cargos::criar(&casa.db, casa.id, &dono, &pedido)
        .unwrap()
        .unwrap();
    assert_eq!(xerife.permissoes, ["banir"]);
    membros::definir_cargo(&casa.db, casa.id, dono.id, bruno.id, xerife.id).unwrap();
    recusou(
        cargos::apagar(&casa.db, casa.id, &bruno, xerife.id),
        403,
        "",
    );
    cargos::apagar(&casa.db, casa.id, &dono, xerife.id).unwrap();
    let cargo = casa.de_novo(&bruno).cargo.unwrap();
    assert_eq!(cargo.nome.as_deref(), Some("Membro"));

    for nivel in [json!(0), json!(100), json!("alto")] {
        let pedido = json!({ "nome": "Torto", "nivel": nivel });
        recusou(cargos::criar(&casa.db, casa.id, &dono, &pedido), 400, "");
    }
}
