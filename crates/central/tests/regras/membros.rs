use central::membros::{
    banir, buscar, dar_timeout, definir_cargo, definir_id_exibido, desbanir, expulsar, garantir,
    impedimento, listar, mudar_nome_exibido, tirar_timeout,
};
use central::relogio::{MINUTO, agora};
use serde_json::json;

use crate::casa::{Casa, nome, recusou};

#[test]
fn o_primeiro_a_entrar_manda_e_os_seguintes_sao_membros() {
    let casa = Casa::nova();
    let (a, b) = (casa.entra("abner"), casa.entra("bruno"));
    assert!(a.cargo.unwrap().dono);
    assert_eq!(b.cargo.unwrap().nome.as_deref(), Some("Membro"));
}

#[test]
fn com_dono_escolhido_so_aquele_apelido_manda_mesmo_chegando_depois() {
    let casa = Casa::nova();
    let b = casa.entra_com_dono("bruno", Some("abner"));
    let a = casa.entra_com_dono("abner", Some("abner"));
    assert!(!b.cargo.unwrap().dono);
    assert!(a.cargo.unwrap().dono);
}

#[test]
fn entrar_de_novo_nao_duplica_nem_rebaixa() {
    let casa = Casa::nova();
    let conta = casa.conta("abner");
    garantir(&casa.db, casa.id, &conta, None).unwrap();
    let a = garantir(&casa.db, casa.id, &conta, None).unwrap();
    assert_eq!(casa.conta_linhas("membros"), 1);
    assert!(a.cargo.unwrap().dono);
}

#[test]
fn o_nome_exibido_vale_so_aqui_e_vazio_volta_ao_apelido() {
    let casa = Casa::nova();
    let a = casa.entra("abner");
    assert_eq!(a.nome, "abner");
    let mudar = |n: &str| mudar_nome_exibido(&casa.db, casa.id, a.id, nome(n).as_ref());
    assert_eq!(mudar("Abner da Silva").unwrap().nome, "Abner da Silva");
    assert_eq!(mudar("   ").unwrap().nome, "abner");
    recusou(mudar("a\nb"), 400, "");
    recusou(mudar(&"x".repeat(33)), 400, "");
}

#[test]
fn moderador_nao_bane_e_quem_criou_bane() {
    let casa = Casa::nova();
    let (dono, b, c) = (casa.entra("abner"), casa.entra("bruno"), casa.entra("caio"));
    casa.promove(&dono, &b);
    recusou(banir(&casa.db, casa.id, b.id, c.id), 403, "permite");

    let banido = banir(&casa.db, casa.id, dono.id, c.id).unwrap();
    assert!(
        impedimento(Some(&banido), agora())
            .unwrap()
            .contains("banido")
    );
    let solto = desbanir(&casa.db, casa.id, dono.id, c.id).unwrap();
    assert_eq!(impedimento(Some(&solto), agora()), None);
}

#[test]
fn o_castigo_acaba_sozinho() {
    let casa = Casa::nova();
    let (dono, caio) = (casa.entra("abner"), casa.entra("caio"));
    let m = dar_timeout(&casa.db, casa.id, dono.id, caio.id, Some(&json!(10))).unwrap();
    assert!(impedimento(Some(&m), agora()).unwrap().contains("castigo"));
    assert_eq!(impedimento(Some(&m), agora() + 11 * MINUTO), None);
    let m = tirar_timeout(&casa.db, casa.id, dono.id, caio.id).unwrap();
    assert_eq!(impedimento(Some(&m), agora()), None);
}

#[test]
fn expulsar_tira_daqui_e_deixa_voltar() {
    let casa = Casa::nova();
    let dono = casa.entra("abner");
    let conta = casa.conta("caio");
    garantir(&casa.db, casa.id, &conta, None).unwrap();
    expulsar(&casa.db, casa.id, dono.id, conta.id).unwrap();
    assert!(buscar(&casa.db, casa.id, conta.id).unwrap().is_none());

    let voltou = garantir(&casa.db, casa.id, &conta, None).unwrap();
    assert_eq!(impedimento(Some(&voltou), agora()), None);
}

#[test]
fn o_promovido_passa_a_poder_moderar() {
    let casa = Casa::nova();
    let (dono, b, c) = (casa.entra("abner"), casa.entra("bruno"), casa.entra("caio"));
    let castigar = || dar_timeout(&casa.db, casa.id, b.id, c.id, Some(&json!(5)));
    recusou(castigar(), 403, "permite");
    casa.promove(&dono, &b);
    assert!(castigar().unwrap().castigo_ate.is_some());
}

#[test]
fn ninguem_se_promove_nem_encosta_em_quem_criou() {
    let casa = Casa::nova();
    let (dono, b) = (casa.entra("abner"), casa.entra("bruno"));
    let moderador = casa.cargo("Moderador");
    recusou(
        definir_cargo(&casa.db, casa.id, b.id, b.id, moderador),
        403,
        "",
    );
    casa.promove(&dono, &b);
    recusou(banir(&casa.db, casa.id, b.id, dono.id), 403, "");
}

/// Mandar é de quem criou, e não de um cargo: é o que impede um servidor de ficar sem conserto.
#[test]
fn quem_criou_manda_com_qualquer_cargo_ou_sem_nenhum() {
    let casa = Casa::nova();
    let dono = casa.entra("abner");
    let membro = casa.cargo("Membro");
    let cargo = definir_cargo(&casa.db, casa.id, dono.id, dono.id, membro)
        .unwrap()
        .cargo
        .unwrap();
    assert_eq!((cargo.nome.as_deref(), cargo.dono), (Some("Membro"), true));

    casa.faz("UPDATE membros SET cargo_id = NULL");
    let cargo = casa.de_novo(&dono).cargo.unwrap();
    assert_eq!((cargo.nome, cargo.dono), (None, true));
}

#[test]
fn a_lista_vai_do_cargo_mais_alto_ao_mais_baixo() {
    let casa = Casa::nova();
    let (dono, _, caio) = (casa.entra("abner"), casa.entra("bruno"), casa.entra("caio"));
    casa.promove(&dono, &caio);
    let nomes: Vec<String> = listar(&casa.db, casa.id)
        .unwrap()
        .into_iter()
        .map(|m| m.nome)
        .collect();
    assert_eq!(nomes, ["abner", "caio", "bruno"]);
    assert!(
        impedimento(None, agora())
            .unwrap()
            .contains("não faz parte")
    );
}

/// O identificador aparece em todo servidor, e por isso é do dono da Saga, como o Berserk.
#[test]
fn o_identificador_e_so_do_dono_da_saga() {
    let casa = Casa::nova();
    let (dono, b, c) = (casa.entra("abner"), casa.entra("bruno"), casa.entra("caio"));
    casa.promove(&dono, &b);
    let definir =
        |quem: i64, id: &str| definir_id_exibido(&casa.db, casa.id, quem, c.id, nome(id).as_ref());
    recusou(definir(b.id, "1"), 403, "dono da Saga");
    recusou(definir(dono.id, "1"), 403, "dono da Saga");

    casa.faz("UPDATE usuarios SET dono = 1 WHERE apelido = 'abner'");
    for bom in ["007", "42", "A7", "#9", "zé"] {
        let m = definir(dono.id, bom).unwrap();
        assert_eq!(m.id_exibido.as_deref(), Some(bom));
    }
    for ruim in ["com espaço", "123456789", "a/b"] {
        recusou(definir(dono.id, ruim), 400, "identificador");
    }
    assert_eq!(definir(dono.id, "  ").unwrap().id_exibido, None);
}

#[test]
fn toda_conta_nasce_berserk() {
    let casa = Casa::nova();
    assert!(casa.entra("abner").turbo);
}
