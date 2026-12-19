use central::categorias;
use central::erro::Res;
use central::membros::Membro;
use central::salas::{self, Sala, apagar, criar, editar, listar, renomear, reordenar};
use serde_json::{Value, json};

use crate::casa::{Casa, nome, recusou};

fn nova(casa: &Casa, quem: &Membro, nome: &str, tipo: &str) -> Res<Sala> {
    criar(
        &casa.db,
        casa.id,
        quem,
        &json!({ "nome": nome, "tipo": tipo }),
    )
}

fn nomes(casa: &Casa) -> Vec<String> {
    let todas = listar(&casa.db, casa.id).unwrap();
    todas.into_iter().map(|s| s.nome).collect()
}

/// Põe as salas na ordem dada, cada uma na categoria dela.
fn arrumar(casa: &Casa, quem: &Membro, itens: &[(i64, Option<i64>)]) -> Res<Vec<Sala>> {
    let itens: Vec<Value> = itens
        .iter()
        .map(|(id, categoria)| json!({ "id": id, "categoriaId": categoria }))
        .collect();
    reordenar(&casa.db, casa.id, quem, Some(&json!(itens)))
}

#[test]
fn a_sala_nova_entra_no_fim_com_o_tipo_pedido() {
    let casa = Casa::com(&["Geral", "Jogos"]);
    let dono = casa.entra("abner");
    assert!(listar(&casa.db, casa.id).unwrap().iter().all(Sala::de_voz));
    assert!(nova(&casa, &dono, "Avisos", "texto").unwrap().de_texto());
    assert_eq!(nomes(&casa), ["Geral", "Jogos", "Avisos"]);
    recusou(nova(&casa, &dono, "X", "video"), 400, "voz ou de texto");
}

#[test]
fn so_quem_gere_mexe_em_sala() {
    let casa = Casa::nova();
    let (dono, b, caio) = (casa.entra("abner"), casa.entra("bruno"), casa.entra("caio"));
    let moderador = casa.promove(&dono, &b);
    let geral = listar(&casa.db, casa.id).unwrap()[0].id;
    for quem in [&moderador, &caio] {
        recusou(nova(&casa, quem, "X", "voz"), 403, "permite");
        recusou(apagar(&casa.db, casa.id, quem, geral), 403, "permite");
    }
}

#[test]
fn o_nome_da_sala() {
    let casa = Casa::nova();
    let dono = casa.entra("abner");
    recusou(nova(&casa, &dono, "geral", "voz"), 409, "Já existe");
    for ruim in ["", "   ", "a\nb", &"x".repeat(33)] {
        recusou(nova(&casa, &dono, ruim, "voz"), 400, "nome da sala");
    }
    let geral = listar(&casa.db, casa.id).unwrap()[0].id;
    for bom in ["Geral", "Bate-papo"] {
        let sala = renomear(&casa.db, casa.id, &dono, geral, nome(bom).as_ref()).unwrap();
        assert_eq!(sala.nome, bom);
    }
}

#[test]
fn a_ultima_sala_nao_se_apaga() {
    let casa = Casa::com(&["Geral", "Jogos"]);
    let dono = casa.entra("abner");
    let ids: Vec<i64> = listar(&casa.db, casa.id)
        .unwrap()
        .iter()
        .map(|s| s.id)
        .collect();
    apagar(&casa.db, casa.id, &dono, ids[0]).unwrap();
    recusou(apagar(&casa.db, casa.id, &dono, ids[1]), 409, "única sala");
}

#[test]
fn ordenar_cita_todas_as_salas_uma_vez() {
    let casa = Casa::com(&["Geral", "Jogos"]);
    let dono = casa.entra("abner");
    let ids: Vec<i64> = listar(&casa.db, casa.id)
        .unwrap()
        .iter()
        .map(|s| s.id)
        .collect();
    // A lista só de ids é a forma antiga, e continua valendo.
    let ordem = |ids: Value| reordenar(&casa.db, casa.id, &dono, Some(&ids));
    recusou(ordem(json!([ids[0]])), 400, "todas as salas");
    recusou(ordem(json!([ids[0], ids[0]])), 400, "todas as salas");
    recusou(ordem(json!("tudo")), 400, "");
    ordem(json!([ids[1], ids[0]])).unwrap();
    assert_eq!(nomes(&casa), ["Jogos", "Geral"]);
}

#[test]
fn a_privada_aparece_para_os_cargos_dela_e_para_quem_criou() {
    let casa = Casa::nova();
    let (dono, b, caio) = (casa.entra("abner"), casa.entra("bruno"), casa.entra("caio"));
    let b = casa.promove(&dono, &b);
    let bunker = nova(&casa, &dono, "Bunker", "voz").unwrap().id;
    let trancar = |cargos: Value| {
        let pedido = json!({ "id": bunker, "privada": true, "cargos": cargos });
        editar(&casa.db, casa.id, &dono, &pedido).unwrap()
    };
    let ve = |quem: &Membro| {
        let vista = salas::visivel(&casa.db, casa.id, quem, bunker).unwrap();
        let na_lista = salas::de(&casa.db, casa.id, quem).unwrap();
        assert_eq!(vista.is_some(), na_lista.iter().any(|s| s.id == bunker));
        vista.is_some()
    };

    let moderador = casa.cargo("Moderador");
    assert_eq!(trancar(json!([moderador]))["cargos"], json!([moderador]));
    assert!(ve(&dono) && ve(&b) && !ve(&caio));
    // Sem cargo nenhum escolhido, ninguém vê, e quem criou ainda alcança para consertar.
    trancar(json!([]));
    assert!(ve(&dono) && !ve(&b) && !ve(&caio));
}

// --- categorias ---------------------------------------------------------------------------------

#[test]
fn o_nome_da_categoria_e_quem_pode_criar() {
    let casa = Casa::nova();
    let (dono, b) = (casa.entra("abner"), casa.entra("bruno"));
    let criar =
        |quem: &Membro, n: &str| categorias::criar(&casa.db, casa.id, quem, nome(n).as_ref());
    let um = criar(&dono, "Um").unwrap();
    criar(&dono, "Dois").unwrap();
    recusou(criar(&b, "Outra"), 403, "permite");
    recusou(criar(&dono, "dois"), 409, "Já existe");
    for ruim in ["", "   ", "a\nb"] {
        recusou(criar(&dono, ruim), 400, "1 a 32");
    }
    let renomear =
        |n: &str| categorias::renomear(&casa.db, casa.id, &dono, um.id, nome(n).as_ref());
    assert_eq!(renomear("Três").unwrap().nome, "Três");
    recusou(renomear("Dois"), 409, "Já existe");
}

#[test]
fn as_salas_soltas_vem_antes_e_as_outras_na_ordem_das_categorias() {
    let casa = Casa::nova();
    let dono = casa.entra("abner");
    let geral = listar(&casa.db, casa.id).unwrap()[0].id;
    let categoria = |n: &str| {
        categorias::criar(&casa.db, casa.id, &dono, nome(n).as_ref())
            .unwrap()
            .id
    };
    let (um, dois) = (categoria("Um"), categoria("Dois"));
    let a = nova(&casa, &dono, "A", "voz").unwrap().id;
    let b = nova(&casa, &dono, "B", "voz").unwrap().id;

    arrumar(
        &casa,
        &dono,
        &[(b, Some(dois)), (a, Some(um)), (geral, None)],
    )
    .unwrap();
    assert_eq!(nomes(&casa), ["Geral", "A", "B"]);

    let ordem = |ids: Value| categorias::reordenar(&casa.db, casa.id, &dono, Some(&ids));
    recusou(ordem(json!([um])), 400, "uma vez cada");
    recusou(ordem(json!([um, um])), 400, "uma vez cada");
    ordem(json!([dois, um])).unwrap();
    assert_eq!(nomes(&casa), ["Geral", "B", "A"]);

    recusou(
        arrumar(&casa, &dono, &[(a, Some(9999)), (b, None), (geral, None)]),
        404,
        "categoria não existe",
    );
}

#[test]
fn apagar_a_categoria_devolve_as_salas_e_a_ordem_antiga_nao_as_tira_dela() {
    let casa = Casa::nova();
    let dono = casa.entra("abner");
    let geral = listar(&casa.db, casa.id).unwrap()[0].id;
    let jogos = categorias::criar(&casa.db, casa.id, &dono, nome("Jogos").as_ref()).unwrap();
    let lobby = nova(&casa, &dono, "Lobby", "voz").unwrap().id;
    arrumar(&casa, &dono, &[(geral, None), (lobby, Some(jogos.id))]).unwrap();

    let gaveta = || {
        salas::buscar(&casa.db, casa.id, lobby)
            .unwrap()
            .unwrap()
            .categoria
    };
    reordenar(&casa.db, casa.id, &dono, Some(&json!([lobby, geral]))).unwrap();
    assert_eq!(gaveta(), Some(jogos.id));
    categorias::apagar(&casa.db, casa.id, &dono, jogos.id).unwrap();
    assert_eq!(gaveta(), None);
}
