use central::erro::Res;
use central::membros::Membro;
use central::mensagens::{
    Anexo, Conteudo, Onde, QUANTAS, QuemApaga, apagadas_desde, apagar, contar_nao_lidas, enviar,
    listar,
};
use central::plataforma::garantir_dono_da_saga;
use central::relogio::agora;
use central::{relatos, salas};
use serde_json::{Value, json};

use crate::casa::{Casa, escrever, id, recusou, textos};

/// A casa com uma sala de texto, e quem a criou.
fn cenario() -> (Casa, Membro, i64) {
    let casa = Casa::nova();
    let dono = casa.entra("abner");
    let pedido = json!({ "nome": "papo", "tipo": "texto" });
    let sala = salas::criar(&casa.db, casa.id, &dono, &pedido).unwrap().id;
    (casa, dono, sala)
}

fn dizer(casa: &Casa, quem: &Membro, sala: i64, texto: &str) -> Res<Value> {
    let conteudo = Conteudo {
        texto,
        ..Conteudo::default()
    };
    enviar(&casa.db, casa.id, quem, sala, &conteudo)
}

#[test]
fn a_mensagem_volta_com_quem_escreveu_da_mais_velha_para_a_mais_nova() {
    let (casa, dono, sala) = cenario();
    let primeira = dizer(&casa, &dono, sala, " um ").unwrap();
    assert_eq!(primeira["nome"], "abner");
    assert_eq!(primeira["autorId"], dono.id);
    assert_eq!(primeira["turbo"], true);
    assert_eq!(primeira["imagem"], Value::Null);
    dizer(&casa, &dono, sala, "dois").unwrap();
    dizer(&casa, &dono, sala, "três").unwrap();

    let ler = |depois_de| listar(&casa.db, casa.id, &dono, sala, depois_de).unwrap();
    assert_eq!(textos(&ler(None)), ["um", "dois", "três"]);
    assert_eq!(textos(&ler(Some(id(&primeira) as f64))), ["dois", "três"]);
}

#[test]
fn vazia_comprida_ou_em_sala_que_nao_existe() {
    let (casa, dono, sala) = cenario();
    recusou(dizer(&casa, &dono, sala, "   "), 400, "vazia");
    recusou(
        dizer(&casa, &dono, sala, &"x".repeat(2001)),
        400,
        "passa de",
    );
    recusou(dizer(&casa, &dono, 9999, "oi"), 404, "não existe");
    recusou(
        listar(&casa.db, casa.id, &dono, 9999, None),
        404,
        "não existe",
    );
}

#[test]
fn so_de_imagem_ou_so_de_anexo_vale() {
    let (casa, dono, sala) = cenario();
    let gif = Conteudo {
        imagem: Some("abc.gif"),
        ..Conteudo::default()
    };
    let m = enviar(&casa.db, casa.id, &dono, sala, &gif).unwrap();
    assert_eq!((&m["texto"], &m["imagem"]), (&json!(""), &json!("abc.gif")));

    let anexo = Anexo {
        no_disco: "abc.bin".to_owned(),
        nome: "coisas.zip".to_owned(),
        bytes: 12,
    };
    let com_anexo = Conteudo {
        anexo: Some(&anexo),
        ..Conteudo::default()
    };
    let m = enviar(&casa.db, casa.id, &dono, sala, &com_anexo).unwrap();
    assert_eq!(
        m["arquivo"],
        json!({ "url": "abc.bin", "nome": "coisas.zip", "bytes": 12 })
    );
}

#[test]
fn a_primeira_leitura_traz_so_as_ultimas() {
    let (casa, dono, sala) = cenario();
    for i in 1..=QUANTAS + 20 {
        escrever(&casa.db, sala, Some(dono.id), &format!("n{i}"), i);
    }
    let lidas = listar(&casa.db, casa.id, &dono, sala, None).unwrap();
    assert_eq!(lidas.len() as i64, QUANTAS);
    assert_eq!(
        *textos(&lidas).last().unwrap(),
        format!("n{}", QUANTAS + 20)
    );
}

#[test]
fn nao_lida_e_a_dos_outros_depois_do_marcador() {
    let (casa, dono, sala) = cenario();
    let amigo = casa.entra("bruno");
    let primeira = id(&dizer(&casa, &amigo, sala, "oi").unwrap()) as f64;
    dizer(&casa, &amigo, sala, "tudo bem?").unwrap();
    dizer(&casa, &dono, sala, "tudo").unwrap();

    let onde = Onde::Sala {
        servidor: casa.id,
        sala,
    };
    let contar = |desde| contar_nao_lidas(&casa.db, onde, desde, dono.id).unwrap();
    assert_eq!((contar(0.0), contar(primeira), contar(999.0)), (2, 1, 0));
}

#[test]
fn apagar_a_dos_outros_e_do_cargo_e_so_de_quem_esta_abaixo() {
    let (casa, dono, sala) = cenario();
    let (b, caio) = (casa.entra("bruno"), casa.entra("caio"));
    let b = casa.promove(&dono, &b);
    let apagar_como = |quem: &Membro, mensagem: &Value| {
        let quem = QuemApaga {
            conta: quem.id,
            no_servidor: Some((casa.id, quem)),
        };
        apagar(&casa.db, quem, id(mensagem))
    };
    let antes = agora().to_string();
    let do_dono = dizer(&casa, &dono, sala, "do dono").unwrap();
    let do_caio = dizer(&casa, &caio, sala, "do caio").unwrap();
    let do_moderador = dizer(&casa, &b, sala, "do moderador").unwrap();

    recusou(apagar_como(&caio, &do_moderador), 403, "");
    recusou(apagar_como(&b, &do_dono), 403, "");
    apagar_como(&b, &do_caio).unwrap();
    apagar_como(&b, &do_moderador).unwrap();

    let restou = listar(&casa.db, casa.id, &caio, sala, None).unwrap();
    assert_eq!(textos(&restou), ["do dono"]);
    let sumidas = apagadas_desde(&casa.db, casa.id, &caio, sala, Some(&antes)).unwrap();
    assert_eq!(sumidas, [id(&do_caio), id(&do_moderador)]);
}

// --- relatos ------------------------------------------------------------------------------------

#[test]
fn o_relato_guarda_so_o_que_se_espera() {
    let casa = Casa::nova();
    let quem = casa.conta("juninho").id;
    let grande = format!("{}o que acabou de acontecer", "a".repeat(60_000));
    let pedido = json!({
        "tipo": "erro", "texto": "  o som sumiu  ", "registro": grande,
        "contexto": { "versao": "0.50.0", "sistema": 42, "tela": "x".repeat(500), "lixo": "x" },
    });
    relatos::relatar(&casa.db, Some(quem), &pedido, 1000).unwrap();
    let (texto, registro, contexto, estado): (String, String, String, String) = casa
        .db
        .query_row(
            "SELECT texto, registro, contexto, estado FROM relatos",
            [],
            |l| Ok((l.get(0)?, l.get(1)?, l.get(2)?, l.get(3)?)),
        )
        .unwrap();
    assert_eq!((texto.as_str(), estado.as_str()), ("o som sumiu", "novo"));
    assert_eq!(registro.len(), 60_000);
    assert!(registro.ends_with("o que acabou de acontecer"));
    let contexto: Value = serde_json::from_str(&contexto).unwrap();
    assert_eq!(
        contexto,
        json!({ "versao": "0.50.0", "sistema": null, "servidor": null, "tela": "x".repeat(80) })
    );

    for (tipo, texto) in [
        ("elogio", "oi oi oi".to_owned()),
        ("erro", "  ".to_owned()),
        ("erro", "x".repeat(4001)),
    ] {
        let torto = json!({ "tipo": tipo, "texto": texto });
        recusou(
            relatos::relatar(&casa.db, Some(quem), &torto, 1000),
            400,
            "",
        );
    }
}

#[test]
fn cada_um_tem_o_seu_teto_de_relatos_por_hora() {
    let casa = Casa::nova();
    let quem = Some(casa.conta("juninho").id);
    let relatar = |quem, em| {
        let pedido = json!({ "tipo": "erro", "texto": "não consigo entrar" });
        relatos::relatar(&casa.db, quem, &pedido, em)
    };
    for i in 0..10 {
        relatar(quem, 10_000 + i).unwrap();
    }
    recusou(relatar(quem, 20_000), 429, "");
    relatar(quem, 10_000 + 3_600_000 + 10).unwrap();
    for i in 0..30 {
        relatar(None, 20_000 + i).unwrap();
    }
    recusou(relatar(None, 30_000), 429, "");
}

#[test]
fn so_o_dono_da_saga_le_os_relatos_e_decide() {
    let casa = Casa::nova();
    let (abner, juninho) = (casa.conta("abner").id, casa.conta("juninho").id);
    garantir_dono_da_saga(&casa.db, "abner").unwrap();
    let relatar = |quem, texto: &str, registro: Option<&str>, em| {
        let pedido = json!({ "tipo": "erro", "texto": texto, "registro": registro,
            "contexto": { "versao": "FORCE 1.0.1" } });
        relatos::relatar(&casa.db, quem, &pedido, em).unwrap()
    };
    let velho = relatar(
        Some(juninho),
        "o som sumiu",
        Some("linha do registro"),
        1000,
    );
    let sem_conta = relatar(None, "não consigo entrar", None, 2000);

    let de_fora = "dono da Saga";
    let decide =
        |quem, id, estado: &str| relatos::decidir(&casa.db, quem, id, Some(&json!(estado)), 5000);
    recusou(relatos::listar(&casa.db, juninho), 403, de_fora);
    recusou(relatos::registro(&casa.db, juninho, velho), 403, de_fora);
    recusou(decide(juninho, velho, "feito"), 403, de_fora);

    let todos = || relatos::listar(&casa.db, abner).unwrap();
    let ids = || -> Vec<i64> { todos().iter().map(id).collect() };
    assert_eq!(ids(), [sem_conta, velho], "o mais novo em cima");
    let lidos = todos();
    assert_eq!(lidos[0]["quem"], Value::Null);
    assert_eq!(lidos[0]["temRegistro"], false);
    assert_eq!(lidos[1]["quem"]["apelido"], "juninho");
    assert_eq!(lidos[1]["contexto"]["versao"], "FORCE 1.0.1");
    assert_eq!(lidos[1]["temRegistro"], true);
    assert!(lidos[1].get("registro").is_none(), "só vem quando se pede");
    let registro = relatos::registro(&casa.db, abner, velho).unwrap();
    assert_eq!(registro, "linha do registro");
    recusou(relatos::registro(&casa.db, abner, sem_conta), 404, "");

    let decidido = decide(abner, sem_conta, "feito").unwrap();
    assert_eq!(decidido["estado"], "feito");
    assert_eq!(decidido["decididoEm"], 5000);
    assert_eq!(ids(), [velho, sem_conta], "o que falta decidir vem antes");
    let de_volta = decide(abner, sem_conta, "novo").unwrap();
    assert_eq!(de_volta["decididoEm"], Value::Null);
    recusou(decide(abner, velho, "talvez"), 400, "");
    recusou(decide(abner, 9999, "feito"), 404, "");
}
