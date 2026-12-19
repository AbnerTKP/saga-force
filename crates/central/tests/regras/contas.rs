//! A conta, a sessão e a troca de senha. Aqui o scrypt é o de verdade.

use std::cell::Cell;

use central::banco::{self, Banco, Db};
use central::codigos;
use central::contas::{
    Anotadas, Conta, ERROS_POR_CODIGO, Sessao, VALIDADE_DO_CODIGO, codigos_pendentes,
    conta_da_sessao, criar_conta, criar_conta_e_entrar, emitir_codigo_de_recuperacao, entrar,
    recuperar_senha, sair, senha_confere, trocar_minha_senha,
};
use central::erro::Res;
use central::relogio::agora;
use central::repositorios::usuarios;
use serde_json::{Value, json};

use crate::casa::{recusa, recusou};

const SENHA: &str = "segredo123";
const NOVA: &str = "novasenha789";
const CODIGO_NAO_SERVE: &str = "Código inválido ou vencido. Peça outro.";

pub fn novo() -> Banco {
    Banco::novo(banco::abrir(":memory:").unwrap())
}

pub fn conta(banco: &Banco, apelido: &str) -> Conta {
    let pedido = json!({ "apelido": apelido, "senha": SENHA, "senhaRepetida": SENHA });
    criar_conta(banco, &pedido, false).unwrap()
}

fn tentar_entrar(banco: &Banco, apelido: &str, senha: &str) -> Res<Sessao> {
    entrar(banco, &json!({ "apelido": apelido, "senha": senha }))
}

fn vale(db: &Db, token: &str) -> bool {
    conta_da_sessao(db, &Anotadas::default(), token)
        .unwrap()
        .is_some()
}

pub fn quantas(banco: &Banco, tabela: &str) -> i64 {
    let sql = format!("SELECT count(*) FROM {tabela}");
    banco.usar().query_row(&sql, [], |l| l.get(0)).unwrap()
}

// --- a conta ------------------------------------------------------------------------------------

#[test]
fn a_conta_nasce_com_a_senha_embaralhada_e_se_acha_sem_ligar_para_maiuscula() {
    let banco = novo();
    let u = conta(&banco, "Abner");
    assert_eq!(u.apelido, "Abner");
    assert!(u.senha_hash.starts_with("scrypt$16384$8$1$"));
    assert!(!u.senha_hash.contains(SENHA));
    assert!(senha_confere(SENHA, &u.senha_hash));
    assert!(!senha_confere("segredo124", &u.senha_hash));
    assert_eq!(
        tentar_entrar(&banco, "ABNER", SENHA).unwrap().conta.id,
        u.id
    );
}

#[test]
fn o_hash_torto_nao_confere_com_nada() {
    for torto in ["", "scrypt$", "scrypt$3$8$1$AA$AA", "md5$1$1$1$AA$AA", "x"] {
        assert!(!senha_confere("", torto), "{torto}");
    }
}

#[test]
fn o_que_se_recusa_no_cadastro() {
    let banco = novo();
    conta(&banco, "abner");
    let criar = |apelido: Value, senha: &str, repetida: &str| {
        let pedido = json!({ "apelido": apelido, "senha": senha, "senhaRepetida": repetida });
        criar_conta(&banco, &pedido, false)
    };
    recusou(criar(json!("ABNER"), SENHA, SENHA), 409, "em uso");
    for ruim in [
        json!("ab"),
        json!("com espaço"),
        json!("x".repeat(25)),
        json!(12345),
        json!([["abc"]]),
        Value::Null,
    ] {
        recusou(criar(ruim, SENHA, SENHA), 400, "apelido");
    }
    recusou(criar(json!("bruno"), "curta", "curta"), 400, "pelo menos");
    recusou(criar(json!("bruno"), SENHA, "outra"), 400, "não são iguais");
    criar(json!("joão"), SENHA, SENHA).unwrap();
}

// --- a sessão -----------------------------------------------------------------------------------

#[test]
fn a_sessao_vale_e_o_banco_nao_guarda_o_cracha() {
    let banco = novo();
    let pedido = json!({ "apelido": "ana", "senha": SENHA, "senhaRepetida": SENHA });
    let a = criar_conta_e_entrar(&banco, &pedido, false).unwrap();
    assert_eq!(quantas(&banco, "sessoes"), 1);
    let b = tentar_entrar(&banco, "ana", SENHA).unwrap();
    // O mesmo motivo nos dois: dizer qual foi contaria quem tem conta.
    let sem_senha = recusa(tentar_entrar(&banco, "ana", "errada123"));
    assert_eq!(sem_senha, recusa(tentar_entrar(&banco, "ninguem", SENHA)));
    assert_eq!(sem_senha.status, 401);

    let db = banco.usar();
    assert!(vale(&db, &a.token) && vale(&db, &b.token));
    assert!(!vale(&db, "inventado") && !vale(&db, ""));
    let guardado: String = db
        .query_row("SELECT token_hash FROM sessoes LIMIT 1", [], |l| l.get(0))
        .unwrap();
    assert_ne!(guardado, a.token);

    sair(&db, &a.token).unwrap();
    assert!(!vale(&db, &a.token) && vale(&db, &b.token));
}

/// O app pede algo a cada dois segundos, e gravar em todos fazia a VPS passar metade do tempo
/// esperando o disco.
#[test]
fn a_ultima_visita_e_anotada_uma_vez_por_minuto() {
    let banco = novo();
    conta(&banco, "ana");
    let token = tentar_entrar(&banco, "ana", SENHA).unwrap().token;
    let db = banco.usar();
    let anotadas = Anotadas::default();
    let ver = || conta_da_sessao(&db, &anotadas, &token).unwrap().unwrap();
    ver();
    db.execute_batch("UPDATE sessoes SET vista_em = 1").unwrap();
    for _ in 0..50 {
        ver();
    }
    let vista: i64 = db
        .query_row("SELECT vista_em FROM sessoes", [], |l| l.get(0))
        .unwrap();
    assert_eq!(vista, 1);
}

#[test]
fn trocar_a_senha_encerra_as_outras_sessoes_e_o_codigo_pendente() {
    let banco = novo();
    let ana = conta(&banco, "ana");
    let [minha, outra] = [0, 1].map(|_| tentar_entrar(&banco, "ana", SENHA).unwrap().token);
    emitir_codigo_de_recuperacao(&banco, ana.id, None, agora()).unwrap();
    let trocar = |token: &str, atual: Value, nova: &str| {
        let pedido = json!({ "senhaAtual": atual, "senha": nova, "senhaRepetida": nova });
        trocar_minha_senha(&banco, &Anotadas::default(), token, &pedido)
    };

    // 403, e não 401: o app lê 401 como sessão caída e deslogaria quem só errou a senha.
    let errada = "A senha atual não confere.";
    recusou(trocar(&minha, json!("naoeessa"), NOVA), 403, errada);
    recusou(trocar(&minha, json!([[]]), NOVA), 403, errada);
    recusou(trocar("inventado", json!(SENHA), NOVA), 401, "");
    recusou(trocar(&minha, json!(SENHA), "curta"), 400, "pelo menos");
    assert!(vale(&banco.usar(), &outra));

    assert_eq!(trocar(&minha, json!(SENHA), NOVA).unwrap(), 1);
    assert!(vale(&banco.usar(), &minha) && !vale(&banco.usar(), &outra));
    assert!(
        codigos_pendentes(&banco.usar(), agora())
            .unwrap()
            .is_empty()
    );
    recusou(tentar_entrar(&banco, "ana", SENHA), 401, "");
    tentar_entrar(&banco, "ana", NOVA).unwrap();
}

// --- o código do dono ---------------------------------------------------------------------------

/// A ana, com um código emitido.
fn com_codigo() -> (Banco, i64, String) {
    let banco = novo();
    let ana = conta(&banco, "ana").id;
    let codigo = emitir(&banco, ana);
    (banco, ana, codigo)
}

fn emitir(banco: &Banco, id: i64) -> String {
    let (emitido, _) = emitir_codigo_de_recuperacao(banco, id, None, agora()).unwrap();
    emitido.codigo
}

fn recuperar(banco: &Banco, codigo: &str) -> Res<Sessao> {
    recuperar_como(banco, json!("ana"), json!(codigo), NOVA)
}

fn recuperar_como(banco: &Banco, apelido: Value, codigo: Value, senha: &str) -> Res<Sessao> {
    let pedido = json!({
        "apelido": apelido, "codigo": codigo, "senha": senha, "senhaRepetida": senha,
    });
    recuperar_senha(banco, &pedido, |_| {})
}

/// Um que não é o emitido.
fn outro_que(codigo: &str) -> &'static str {
    if codigo == "AAAAAAAA" {
        "BBBBBBBB"
    } else {
        "AAAAAAAA"
    }
}

fn erros(banco: &Banco) -> i64 {
    banco
        .usar()
        .query_row("SELECT erros FROM recuperacoes", [], |l| l.get(0))
        .unwrap()
}

#[test]
fn o_codigo_troca_a_senha_uma_vez_e_derruba_as_sessoes_de_antes() {
    let (banco, ana, codigo) = com_codigo();
    let antiga = tentar_entrar(&banco, "ana", SENHA).unwrap().token;
    let sessao = recuperar(&banco, &codigo).unwrap();
    assert_eq!(sessao.conta.id, ana);
    assert!(senha_confere(NOVA, &sessao.conta.senha_hash));
    assert!(vale(&banco.usar(), &sessao.token) && !vale(&banco.usar(), &antiga));
    recusou(tentar_entrar(&banco, "ana", SENHA), 401, "");
    recusou(recuperar(&banco, &codigo), 400, CODIGO_NAO_SERVE);
}

#[test]
fn o_codigo_vale_uma_hora_e_o_novo_mata_o_anterior() {
    let (banco, ana, primeiro) = com_codigo();
    recusou(
        recuperar(&banco, outro_que(&primeiro)),
        400,
        CODIGO_NAO_SERVE,
    );
    assert_eq!(erros(&banco), 1);
    let segundo = emitir(&banco, ana);
    assert_eq!((quantas(&banco, "recuperacoes"), erros(&banco)), (1, 0));
    recusou(recuperar(&banco, &primeiro), 400, CODIGO_NAO_SERVE);
    recuperar(&banco, &segundo).unwrap();

    let antes = agora() - VALIDADE_DO_CODIGO;
    let (vencido, ate) = emitir_codigo_de_recuperacao(&banco, ana, None, antes).unwrap();
    assert_eq!(ate, antes + 3_600_000);
    recusou(recuperar(&banco, &vencido.codigo), 400, CODIGO_NAO_SERVE);
    assert_eq!(quantas(&banco, "recuperacoes"), 0, "a linha vencida ficou");
    tentar_entrar(&banco, "ana", NOVA).unwrap();
}

/// O freio é do código, e não da conta: errar não tranca o login de ninguém.
#[test]
fn cinco_erros_matam_o_codigo_e_quem_anota_fica_sabendo_uma_vez() {
    let (banco, _, codigo) = com_codigo();
    let mortes = Cell::new(0);
    let chutar = |codigo: &str| {
        let pedido =
            json!({ "apelido": "ana", "codigo": codigo, "senha": NOVA, "senhaRepetida": NOVA });
        let r = recuperar_senha(&banco, &pedido, |conta| {
            assert_eq!(conta.apelido, "ana");
            mortes.set(mortes.get() + 1);
        });
        recusou(r, 400, CODIGO_NAO_SERVE);
    };
    for _ in 1..ERROS_POR_CODIGO {
        chutar(outro_que(&codigo));
    }
    assert_eq!((erros(&banco), mortes.get()), (4, 0));
    chutar(outro_que(&codigo));
    chutar(&codigo);
    assert_eq!((quantas(&banco, "recuperacoes"), mortes.get()), (0, 1));
    tentar_entrar(&banco, "ana", SENHA).unwrap();
}

#[test]
fn a_recusa_nao_conta_quem_existe_nem_quem_tem_codigo() {
    let (banco, _, codigo) = com_codigo();
    conta(&banco, "bia");
    for (apelido, codigo) in [
        (json!("ninguem"), json!(codigo)),
        (json!("bia"), json!(codigo)),
        (json!("ana"), json!(12345678)),
        (json!("ana"), json!({ "codigo": codigo })),
        (json!({ "ana": true }), json!(codigo)),
        (json!("ana"), Value::Null),
    ] {
        let r = recuperar_como(&banco, apelido, codigo, NOVA);
        recusou(r, 400, CODIGO_NAO_SERVE);
    }
    // A senha nova é conferida antes do código, e errá-la não gasta tentativa.
    let antes = erros(&banco);
    let curta = recuperar_como(&banco, json!("ana"), json!("AAAAAAAA"), "curta");
    recusou(curta, 400, "pelo menos");
    assert_eq!(erros(&banco), antes);
}

#[test]
fn o_codigo_aceita_como_a_pessoa_digita_e_o_banco_so_tem_o_hash() {
    let (banco, ana, codigo) = com_codigo();
    let hash: String = banco
        .usar()
        .query_row("SELECT codigo_hash FROM recuperacoes", [], |l| l.get(0))
        .unwrap();
    assert!(hash.starts_with("scrypt$") && !hash.contains(&codigo));
    let com_hifen = codigos::com_hifen(&codigo).to_lowercase();
    recuperar(&banco, &format!(" {com_hifen} ")).unwrap();
    let separado = codigos::com_hifen(&emitir(&banco, ana)).replace('-', " ");
    recuperar(&banco, &separado).unwrap();
}

#[test]
fn so_o_codigo_que_ainda_serve_conta_como_pendente() {
    let banco = novo();
    let [ana, bia, caio] = ["ana", "bia", "caio"].map(|a| conta(&banco, a).id);
    let (_, ate) = emitir_codigo_de_recuperacao(&banco, ana, Some(bia), agora()).unwrap();
    emitir(&banco, bia);
    emitir(&banco, caio);
    let db = banco.usar();
    db.execute_batch(&format!(
        "UPDATE recuperacoes SET expira_em = 1 WHERE usuario_id = {bia};
         UPDATE recuperacoes SET erros = 5 WHERE usuario_id = {caio}"
    ))
    .unwrap();
    let pendentes: Vec<_> = codigos_pendentes(&db, agora())
        .unwrap()
        .into_iter()
        .collect();
    assert_eq!(pendentes, [(ana, ate)]);
    assert!(codigos_pendentes(&db, ate).unwrap().is_empty());

    // Apagar quem gerou só esquece quem foi; apagar a conta leva o código dela.
    db.execute_batch(&format!("DELETE FROM usuarios WHERE id = {bia}"))
        .unwrap();
    assert_eq!(codigos_pendentes(&db, agora()).unwrap().len(), 1);
    db.execute_batch(&format!("DELETE FROM usuarios WHERE id = {ana}"))
        .unwrap();
    assert!(codigos_pendentes(&db, agora()).unwrap().is_empty());
    assert!(usuarios::por_id(&db, ana).unwrap().is_none());
    drop(db);
    recusou(
        emitir_codigo_de_recuperacao(&banco, 9999, None, agora()),
        404,
        "",
    );
}
