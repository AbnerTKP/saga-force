//! O dono da Saga: o que é só dele, e os números de todos os servidores.

use std::collections::HashMap;

use central::banco::Banco;
use central::membros::{Membro, banir, garantir};
use central::mensagens::{QuemApaga, apagar};
use central::plataforma::{
    definir_berserk, eh_dono_da_saga, emitir_recuperacao, garantir_dono_da_saga, listar_contas,
    listar_servidores, ver_servidor,
};
use central::relogio::{DIA, HORA, MINUTO, agora};
use central::{notas, salas, servidores};
use rusqlite::params;
use serde_json::{Value, json};

use crate::casa::{Casa, escrever, id, nome, recusou};
use crate::contas::{conta, novo, quantas};

#[test]
fn mandar_num_servidor_nao_e_mandar_na_saga() {
    let casa = Casa::nova();
    let (abner, bruno) = (casa.entra("abner"), casa.entra("bruno"));
    let eh = |quem: &Membro| eh_dono_da_saga(&casa.db, quem.id).unwrap();
    garantir_dono_da_saga(&casa.db, "ninguem").unwrap();
    garantir_dono_da_saga(&casa.db, "").unwrap();
    assert!(!eh(&abner));
    recusou(listar_contas(&casa.db, abner.id), 403, "dono da Saga");

    garantir_dono_da_saga(&casa.db, "abner").unwrap();
    // O `.env` trocado depois não tira de quem já é.
    garantir_dono_da_saga(&casa.db, "bruno").unwrap();
    assert!(eh(&abner) && !eh(&bruno));
}

#[test]
fn o_berserk_e_dado_na_conta_pelo_dono_da_saga() {
    let casa = Casa::nova();
    let (abner, bruno) = (casa.entra("abner"), casa.entra("bruno"));
    garantir_dono_da_saga(&casa.db, "abner").unwrap();
    recusou(
        definir_berserk(&casa.db, bruno.id, bruno.id, true),
        403,
        "dono da Saga",
    );
    recusou(definir_berserk(&casa.db, abner.id, 9999, true), 404, "");
    let sem = definir_berserk(&casa.db, abner.id, bruno.id, false).unwrap();
    assert_eq!(sem["berserk"], false);
    assert!(!casa.de_novo(&bruno).turbo);

    let contas = listar_contas(&casa.db, abner.id).unwrap();
    assert_eq!(contas.len(), 2);
    assert!(contas.contains(&sem));
}

// --- o código de senha --------------------------------------------------------------------------

/// O abner é dono da Saga; o bruno e o tava, não.
fn com_dono() -> (Banco, [i64; 3]) {
    let banco = novo();
    let ids = ["abner", "bruno", "tava1"].map(|a| conta(&banco, a).id);
    garantir_dono_da_saga(&banco.usar(), "abner").unwrap();
    (banco, ids)
}

#[test]
fn o_codigo_pede_a_senha_do_dono_e_nao_serve_para_conta_de_dono() {
    let (banco, [abner, bruno, tava]) = com_dono();
    let emitir = |quem, alvo, senha: Value| emitir_recuperacao(&banco, quem, alvo, Some(&senha));
    let certa = || json!("segredo123");
    recusou(emitir(bruno, bruno, certa()), 403, "dono da Saga");
    recusou(emitir(abner, 9999, certa()), 404, "");
    for errada in [
        json!(""),
        json!("naoeessa"),
        json!(12345678),
        json!({ "a": 1 }),
    ] {
        recusou(
            emitir(abner, bruno, errada),
            403,
            "A sua senha não confere.",
        );
    }
    // Usá-lo derrubaria a única sessão capaz de gerar outro.
    recusou(emitir(abner, abner, certa()), 403, "Sua conta");
    banco
        .usar()
        .execute("UPDATE usuarios SET dono = 1 WHERE id = ?", [tava])
        .unwrap();
    recusou(emitir(tava, abner, certa()), 403, "dono da Saga");
    recusou(emitir(abner, tava, certa()), 403, "dono da Saga");
    assert_eq!(quantas(&banco, "recuperacoes"), 0);
    emitir(tava, bruno, certa()).unwrap();
}

#[test]
fn o_codigo_aparece_uma_vez_e_a_lista_so_diz_ate_quando_vale() {
    let (banco, [abner, bruno, _]) = com_dono();
    let emitida = emitir_recuperacao(&banco, abner, bruno, Some(&json!("segredo123"))).unwrap();
    assert_eq!(emitida.apelido, "bruno");
    let codigo = emitida.resposta["codigo"].as_str().unwrap().to_owned();
    assert_eq!((codigo.len(), &codigo[4..5]), (9, "-"));
    let na_resposta = &emitida.resposta["conta"];
    assert_eq!(na_resposta["recuperacaoAte"], emitida.resposta["expiraEm"]);

    let lista = listar_contas(&banco.usar(), abner).unwrap();
    assert!(lista.contains(na_resposta));
    let tudo = json!(lista).to_string();
    for segredo in [codigo.as_str(), &codigo.replace('-', ""), "scrypt$"] {
        assert!(!tudo.contains(segredo), "vazou: {segredo}");
    }
}

// --- todos os servidores ------------------------------------------------------------------------

/// Uma Saga com o que a administração conta: gente online, offline e banida, salas abertas e
/// privadas, mensagens velhas, novas, apagadas e da Saga, convites de todo tipo, e um servidor de que
/// o dono da Saga não faz parte.
struct Saga {
    casa: Casa,
    agora: i64,
    abner: Membro,
    bruno: Membro,
    bunker: i64,
    avisos: i64,
    reservada: i64,
    notas: i64,
    toca: i64,
    em_call: HashMap<i64, i64>,
}

impl Saga {
    fn nova() -> Self {
        let casa = Casa::nova();
        let agora = agora();
        let [abner, bruno, caio, duda] = ["abner", "bruno", "caio", "duda"].map(|a| casa.entra(a));
        garantir_dono_da_saga(&casa.db, "abner").unwrap();
        casa.promove(&abner, &bruno);
        for (quem, visto_em, status) in [
            (&abner, agora - 10_000, "online"),
            (&bruno, agora - 30_000, "ocupado"),
            (&caio, agora - 10 * MINUTO, "online"),
            (&duda, agora - 5_000, "online"),
        ] {
            casa.db
                .execute(
                    "UPDATE usuarios SET status = ?, visto_em = ? WHERE id = ?",
                    params![status, visto_em, quem.id],
                )
                .unwrap();
        }
        banir(&casa.db, casa.id, abner.id, duda.id).unwrap();

        let geral = salas::listar(&casa.db, casa.id).unwrap()[0].id;
        let sala = |nome: &str, tipo: &str| {
            let pedido = json!({ "nome": nome, "tipo": tipo });
            salas::criar(&casa.db, casa.id, &abner, &pedido).unwrap().id
        };
        let bunker = sala("Bunker", "voz");
        let avisos = sala("Avisos", "texto");
        let reservada = sala("Reservada", "texto");
        for (sala, cargos) in [(bunker, vec![]), (reservada, vec![casa.cargo("Moderador")])] {
            let pedido = json!({ "id": sala, "privada": true, "cargos": cargos });
            salas::editar(&casa.db, casa.id, &abner, &pedido).unwrap();
        }
        let notas = notas::garantir_sala(&casa.db, casa.id).unwrap();

        let dizer = |sala, quem: Option<&Membro>, texto, em| {
            escrever(&casa.db, sala, quem.map(|q| q.id), texto, em)
        };
        dizer(avisos, Some(&abner), "lá de dez dias", agora - 10 * DIA);
        dizer(avisos, Some(&bruno), "mensagem de ontem", agora - DIA);
        dizer(
            reservada,
            Some(&bruno),
            "da sala trancada",
            agora - 2 * HORA,
        );
        // As duas mais novas não contam: uma foi apagada, e a outra é a Saga falando.
        let errada = dizer(avisos, Some(&abner), "mandei errado", agora - MINUTO);
        let quem = QuemApaga {
            conta: abner.id,
            no_servidor: Some((casa.id, &abner)),
        };
        apagar(&casa.db, quem, errada).unwrap();
        dizer(notas, None, "nota de versão", agora - 30_000);

        for (codigo, expira_em, usos, max_usos) in [
            ("ABERTO22", Some(agora + DIA), 0, None),
            ("SEMPRAZO", None, 1, Some(3)),
            ("VENCIDO2", Some(agora - 1), 0, None),
            ("ESGOTADO", None, 2, Some(2)),
        ] {
            casa.db
                .execute(
                    "INSERT INTO convites (codigo, servidor_id, criado_por, criado_em, expira_em, usos, max_usos)
                     VALUES (?, ?, ?, ?, ?, ?, ?)",
                    params![codigo, casa.id, abner.id, agora - DIA, expira_em, usos, max_usos],
                )
                .unwrap();
        }

        let toca = servidores::criar(&casa.db, bruno.id, nome("Toca do Bruno").as_ref()).unwrap();
        let toca = id(&toca);
        let da_toca = salas::listar(&casa.db, toca).unwrap();
        let na_toca = |nome: &str| da_toca.iter().find(|s| s.nome == nome).unwrap().id;
        dizer(
            na_toca("Avisos"),
            Some(&bruno),
            "lá na toca",
            agora - 5 * MINUTO,
        );
        let em_call = HashMap::from([(geral, 2), (bunker, 1), (na_toca("Geral"), 4)]);
        Saga {
            casa,
            agora,
            abner,
            bruno,
            bunker,
            avisos,
            reservada,
            notas,
            toca,
            em_call,
        }
    }

    fn lista(&self) -> Vec<Value> {
        listar_servidores(&self.casa.db, self.abner.id, &self.em_call).unwrap()
    }

    fn por_dentro(&self, servidor: i64) -> Value {
        ver_servidor(&self.casa.db, self.abner.id, servidor, &self.em_call).unwrap()
    }
}

#[test]
fn a_lista_conta_gente_presenca_call_e_mensagens_de_cada_servidor() {
    let saga = Saga::nova();
    let lista = saga.lista();
    assert_eq!(
        lista.iter().map(id).collect::<Vec<_>>(),
        [saga.casa.id, saga.toca]
    );
    let (casa, toca) = (&lista[0], &lista[1]);
    assert_eq!((&casa["pessoas"], &casa["banidos"]), (&json!(3), &json!(1)));
    assert_eq!((&casa["online"], &casa["emCall"]), (&json!(2), &json!(3)));
    assert_eq!(
        casa["salas"],
        json!({ "voz": 2, "texto": 3, "privadas": 2 })
    );
    assert_eq!(
        casa["mensagens"],
        json!({ "total": 3, "ultimos7Dias": 2, "ultimaEm": saga.agora - 2 * HORA })
    );
    assert_eq!(casa["souMembro"], true);

    assert_eq!(toca["souMembro"], false);
    assert_eq!(
        toca["criador"],
        json!({ "id": saga.bruno.id, "apelido": "bruno", "foto": null })
    );
    assert_eq!((&toca["pessoas"], &toca["emCall"]), (&json!(1), &json!(4)));
}

#[test]
fn por_dentro_aparecem_as_privadas_os_cargos_e_os_convites_que_abrem() {
    let saga = Saga::nova();
    let visto = saga.por_dentro(saga.casa.id);
    let sala = |id: i64| {
        let todas = visto["salas"].as_array().unwrap();
        todas.iter().find(|s| s["id"] == id).unwrap()
    };
    assert_eq!(visto["salas"][0]["id"], saga.notas);
    assert_eq!(sala(saga.notas)["papel"], "notas");
    let moderador = saga.casa.cargo("Moderador");
    assert_eq!(sala(saga.reservada)["cargos"], json!([moderador]));
    assert_eq!(sala(saga.bunker)["cargos"], json!([]));
    assert_eq!(
        sala(saga.avisos)["mensagens"],
        json!({ "total": 2, "ultimaEm": saga.agora - DIA })
    );
    let cargos: Vec<_> = visto["cargos"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| (c["nome"].as_str().unwrap(), c["pessoas"].as_i64().unwrap()))
        .collect();
    assert_eq!(cargos, [("Moderador", 2), ("Membro", 1)]);
    assert_eq!(visto["convitesAtivos"], 2);

    // Os mesmos números da lista. `salas` é a exceção: por dentro é a lista inteira delas.
    let lista = saga.lista();
    for (campo, valor) in lista[0].as_object().unwrap() {
        if campo != "salas" {
            assert_eq!(&visto[campo], valor, "{campo}");
        }
    }
}

#[test]
fn so_o_dono_da_saga_ve_e_ninguem_ve_o_que_foi_escrito() {
    let saga = Saga::nova();
    let Saga { casa, bruno, .. } = &saga;
    recusou(
        listar_servidores(&casa.db, bruno.id, &saga.em_call),
        403,
        "dono da Saga",
    );
    // Dizer "não existe" a quem não é dono ensinaria quais números existem.
    for servidor in [casa.id, 999_999] {
        let r = ver_servidor(&casa.db, bruno.id, servidor, &saga.em_call);
        recusou(r, 403, "dono da Saga");
    }
    let r = ver_servidor(&casa.db, saga.abner.id, 999_999, &saga.em_call);
    recusou(r, 404, "não existe");

    let antes = saga.lista();
    casa.db
        .execute_batch(&format!(
            "INSERT INTO conversas (id, criada_em) VALUES (1, 1);
             INSERT INTO mensagens (conversa_id, usuario_id, texto, criado_em)
             VALUES (1, {}, 'só entre nós dois', {})",
            bruno.id, saga.agora
        ))
        .unwrap();
    assert_eq!(saga.lista(), antes, "conversa privada não é de servidor");
    let tudo = json!([antes, saga.por_dentro(casa.id), saga.por_dentro(saga.toca)]).to_string();
    for segredo in [
        "dez dias",
        "mensagem de ontem",
        "da sala trancada",
        "lá na toca",
        "nota de versão",
        "só entre nós dois",
        "ABERTO22",
        "SEMPRAZO",
        "VENCIDO2",
        "ESGOTADO",
    ] {
        assert!(!tudo.contains(segredo), "vazou: {segredo}");
    }
}

/// Dizer "você faz parte" ofereceria "Abrir" num servidor que, pedido, devolve outro.
#[test]
fn o_vinculo_banido_nao_e_fazer_parte() {
    let saga = Saga::nova();
    let db = &saga.casa.db;
    let abner = central::repositorios::usuarios::por_id(db, saga.abner.id)
        .unwrap()
        .unwrap();
    garantir(db, saga.toca, &abner, None).unwrap();
    assert_eq!(saga.por_dentro(saga.toca)["souMembro"], true);
    banir(db, saga.toca, saga.bruno.id, abner.id).unwrap();
    let toca = &saga.lista()[1];
    assert_eq!(
        (&toca["souMembro"], &toca["pessoas"], &toca["banidos"]),
        (&json!(false), &json!(1), &json!(1))
    );
}
