//! O e-mail da conta: o endereço só entra nela depois que o código volta certo.

use central::banco::Banco;
use central::contas::{
    Conta, ERROS_POR_CODIGO, INTERVALO_ENTRE_CODIGOS, confirmar_email, criar_conta,
    criar_conta_e_entrar, desistir_do_email, email_pendente, pedir_codigo_de_senha, pedir_email,
    recuperar_senha,
};
use central::relogio::agora;
use central::repositorios::usuarios;
use serde_json::{Value, json};

use crate::casa::recusou;
use crate::contas::{conta, novo, quantas};

fn pedir(banco: &Banco, conta: &Conta, email: &str) -> central::erro::Res<String> {
    Ok(pedir_email(banco, conta.id, Some(&json!(email)))?.codigo)
}

/// Pede e confirma: a conta sai com o e-mail valendo.
fn com_email(banco: &Banco, conta: &Conta, email: &str) {
    let codigo = pedir(banco, conta, email).unwrap();
    confirmar_email(banco, conta.id, Some(&json!(codigo))).unwrap();
}

fn email_de(banco: &Banco, conta: &Conta) -> Option<String> {
    usuarios::por_id(&banco.usar(), conta.id)
        .unwrap()
        .unwrap()
        .email
}

#[test]
fn o_endereco_e_limpo_e_so_vale_confirmado() {
    let banco = novo();
    let u = conta(&banco, "abner");
    let emitido = pedir_email(&banco, u.id, Some(&json!("  Abner@Gmail.COM "))).unwrap();
    assert_eq!(emitido.email, "abner@gmail.com");
    assert_eq!(email_de(&banco, &u), None);
    let pendente = email_pendente(&banco.usar(), u.id, agora()).unwrap();
    assert_eq!(pendente.as_deref(), Some("abner@gmail.com"));
    let hash: String = banco
        .usar()
        .query_row("SELECT codigo_hash FROM emails_pendentes", [], |l| l.get(0))
        .unwrap();
    assert!(hash.starts_with("scrypt$"));

    let digitado = json!(central::codigos::com_hifen(&emitido.codigo).to_lowercase());
    let confirmada = confirmar_email(&banco, u.id, Some(&digitado)).unwrap();
    assert_eq!(confirmada.email.as_deref(), Some("abner@gmail.com"));
    assert_eq!(quantas(&banco, "emails_pendentes"), 0);
    // Pedir de novo o próprio endereço não é "de outra conta".
    pedir(&banco, &u, "abner@gmail.com").unwrap();
}

#[test]
fn o_que_nao_tem_cara_de_email() {
    let banco = novo();
    let u = conta(&banco, "abner");
    for ruim in [
        json!("abner"),
        json!("abner@"),
        json!("@gmail.com"),
        json!("a b@gmail.com"),
        json!("abner@gmail"),
        json!("abner@gmail.c"),
        json!("a@b@c.com"),
        json!(format!("{}@gmail.com", "a".repeat(250))),
        json!(""),
        json!(42),
        Value::Null,
    ] {
        recusou(pedir_email(&banco, u.id, Some(&ruim)), 400, "e-mail");
    }
    assert_eq!(quantas(&banco, "emails_pendentes"), 0);
}

#[test]
fn cinco_erros_matam_o_codigo_do_email() {
    let banco = novo();
    let u = conta(&banco, "abner");
    let codigo = pedir(&banco, &u, "abner@gmail.com").unwrap();
    let confirmar = |codigo: &str| confirmar_email(&banco, u.id, Some(&json!(codigo)));
    for _ in 0..ERROS_POR_CODIGO {
        recusou(confirmar("ZZZZZZZ2"), 400, "Código inválido");
    }
    recusou(confirmar(&codigo), 400, "Código inválido");
    assert_eq!(email_de(&banco, &u), None);
}

#[test]
fn pedir_de_novo_ou_desistir_mata_o_codigo_anterior() {
    let banco = novo();
    let u = conta(&banco, "abner");
    let velho = pedir(&banco, &u, "errado@gmail.com").unwrap();
    let novo = pedir(&banco, &u, "certo@gmail.com").unwrap();
    let confirmar = |codigo: &str| confirmar_email(&banco, u.id, Some(&json!(codigo)));
    recusou(confirmar(&velho), 400, "");
    assert_eq!(
        confirmar(&novo).unwrap().email.as_deref(),
        Some("certo@gmail.com")
    );

    let outro = pedir(&banco, &u, "outro@gmail.com").unwrap();
    desistir_do_email(&banco.usar(), u.id).unwrap();
    recusou(confirmar(&outro), 400, "");
    assert_eq!(email_de(&banco, &u).as_deref(), Some("certo@gmail.com"));
}

#[test]
fn um_endereco_e_de_uma_conta_so() {
    let banco = novo();
    let (a, b) = (conta(&banco, "abner"), conta(&banco, "tava1"));
    let de_a = pedir(&banco, &a, "mesmo@gmail.com").unwrap();
    recusou(pedir(&banco, &b, "MESMO@gmail.com"), 409, "outra conta");

    // Com o pedido de A vencido, B consegue pedir; A volta a valer, e a segunda a confirmar ouve um
    // não com motivo, em vez de um erro de banco.
    let vence = |em: i64| {
        let sql = format!(
            "UPDATE emails_pendentes SET expira_em = {em} WHERE usuario_id = {}",
            a.id
        );
        banco.usar().execute_batch(&sql).unwrap();
    };
    vence(1);
    let de_b = pedir(&banco, &b, "mesmo@gmail.com").unwrap();
    vence(agora() + 1_000_000);
    confirmar_email(&banco, b.id, Some(&json!(de_b))).unwrap();
    recusou(
        confirmar_email(&banco, a.id, Some(&json!(de_a))),
        409,
        "outra conta",
    );
    assert_eq!(email_de(&banco, &a), None);
}

#[test]
fn o_cadastro_so_olha_o_email_com_o_envio_ligado() {
    let banco = novo();
    let pedido = |apelido: &str, email: Value| json!({ "apelido": apelido, "email": email, "senha": "segredo123", "senhaRepetida": "segredo123" });
    let sem_envio = criar_conta(&banco, &pedido("abner", json!("torto")), false).unwrap();
    assert_eq!(sem_envio.email, None);

    let com_envio = |p: Value| criar_conta_e_entrar(&banco, &p, true);
    recusou(com_envio(pedido("bruno", Value::Null)), 400, "e-mail");
    recusou(com_envio(pedido("b", json!("torto"))), 400, "apelido");
    com_email(&banco, &sem_envio, "abner@gmail.com");
    recusou(
        com_envio(pedido("bruno", json!("abner@gmail.com"))),
        409,
        "outra conta",
    );
    assert_eq!(quantas(&banco, "usuarios"), 1);
    com_envio(pedido("bruno", json!("bruno@gmail.com"))).unwrap();
}

// --- esqueci a senha ----------------------------------------------------------------------------

#[test]
fn o_codigo_de_senha_sai_pelo_apelido_ou_pelo_email_confirmado() {
    let banco = novo();
    let u = conta(&banco, "abner");
    let outra = conta(&banco, "sem_email");
    let pedir_senha =
        |quem: Value, agora| pedir_codigo_de_senha(&banco, Some(&quem), agora).unwrap();
    pedir(&banco, &u, "abner@gmail.com").unwrap();
    let agora = agora();
    // Pendente ainda não provou que é da pessoa.
    for quem in ["abner", "abner@gmail.com", "ninguem", "sem_email", ""] {
        assert!(pedir_senha(json!(quem), agora).is_none(), "{quem}");
    }
    assert!(pedir_senha(json!([["abner"]]), agora).is_none());

    com_email(&banco, &u, "abner@gmail.com");
    let primeiro = pedir_senha(json!(" ABNER@gmail.com "), agora).unwrap();
    assert_eq!(
        (primeiro.email.as_str(), primeiro.conta.id),
        ("abner@gmail.com", u.id)
    );
    // Dois pedidos seguidos mandam um só.
    let cedo = agora + INTERVALO_ENTRE_CODIGOS - 1;
    assert!(pedir_senha(json!("abner"), cedo).is_none());
    let segundo = pedir_senha(json!("abner"), agora + INTERVALO_ENTRE_CODIGOS).unwrap();
    assert_ne!(primeiro.codigo, segundo.codigo);
    let quem_gerou: Option<i64> = banco
        .usar()
        .query_row("SELECT criado_por FROM recuperacoes", [], |l| l.get(0))
        .unwrap();
    assert_eq!(quem_gerou, None, "não foi o dono da Saga");

    let pedido = json!({
        "apelido": " ABNER@gmail.com ", "codigo": segundo.codigo,
        "senha": "nova-senha", "senhaRepetida": "nova-senha",
    });
    assert_eq!(
        recuperar_senha(&banco, &pedido, |_| {}).unwrap().conta.id,
        u.id
    );
    assert_ne!(outra.id, u.id);
}
