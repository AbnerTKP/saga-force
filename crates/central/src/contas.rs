//! A conta: senha, sessão, e-mail e recuperação.
//!
//! O que calcula scrypt recebe o `Banco` e só o segura entre uma conta e outra, nunca durante ela:
//! são uns 50 ms, e o resto do servidor continua respondendo. Quem chama garante que só uma dessas
//! operações ande por vez (`Central::com_senha`): é o que o Node dava de graça por ter uma linha de
//! execução só, e sem isso um código de 5 tentativas aceitaria dezenas chegando juntas.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use serde_json::Value;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use unicode_properties::{GeneralCategoryGroup, UnicodeGeneralCategory};

use crate::banco::{Banco, Db};
use crate::codigos;
use crate::erro::{Res, recusa};
use crate::js;
use crate::relogio::{HORA, MINUTO, agora};
pub use crate::repositorios::usuarios::Conta;
use crate::repositorios::{emails_pendentes, recuperacoes, sessoes, usuarios};

const SENHA_MINIMA: usize = 6;
const LOG_N: u8 = 14;
const R: u32 = 8;
const P: u32 = 1;
const TAMANHO_DA_CHAVE: usize = 64;

pub const VALIDADE_DO_CODIGO: i64 = HORA;
pub const ERROS_POR_CODIGO: i64 = 5;
pub const INTERVALO_ENTRE_CODIGOS: i64 = 2 * MINUTO;
const EMAIL_MAXIMO: usize = 254;

/// De 3 a 24 letras, números, ponto, hífen ou sublinhado. Sem espaço: é com ele que se entra.
fn apelido_valido(apelido: &str) -> bool {
    (3..=24).contains(&apelido.chars().count())
        && apelido
            .chars()
            .all(|c| letra_ou_numero(c) || matches!(c, '.' | '_' | '-'))
}

/// `\p{L}\p{N}`. O `is_alphanumeric` do Rust aceita mais: sinais combinados e letras em bolinha.
pub fn letra_ou_numero(c: char) -> bool {
    matches!(
        c.general_category_group(),
        GeneralCategoryGroup::Letter | GeneralCategoryGroup::Number
    )
}

fn derivar(senha: &str, sal: &[u8], log_n: u8, r: u32, p: u32, tamanho: usize) -> Option<Vec<u8>> {
    let ajuste = scrypt::Params::new(log_n, r, p).ok()?;
    let mut chave = vec![0; tamanho];
    scrypt::scrypt(senha.as_bytes(), sal, &ajuste, &mut chave).ok()?;
    Some(chave)
}

/// `scrypt$N$r$p$sal$chave`, com sal e chave em base64. O mesmo serve para senha e para código.
pub fn hash_da_senha(senha: &str) -> String {
    let sal = codigos::acaso::<16>();
    let chave = derivar(senha, &sal, LOG_N, R, P, TAMANHO_DA_CHAVE)
        .expect("os parâmetros do scrypt são fixos e válidos");
    format!(
        "scrypt${}${R}${P}${}${}",
        1_u32 << LOG_N,
        STANDARD.encode(sal),
        STANDARD.encode(chave)
    )
}

pub fn senha_confere(senha: &str, guardado: &str) -> bool {
    let partes: Vec<&str> = guardado.split('$').collect();
    let ["scrypt", n, r, p, sal, chave] = partes[..] else {
        return false;
    };
    let (Ok(n), Ok(r), Ok(p)) = (n.parse::<u32>(), r.parse(), p.parse()) else {
        return false;
    };
    let (Ok(sal), Ok(esperado)) = (STANDARD.decode(sal), STANDARD.decode(chave)) else {
        return false;
    };
    if !n.is_power_of_two() || esperado.is_empty() {
        return false;
    }
    derivar(senha, &sal, n.trailing_zeros() as u8, r, p, esperado.len())
        .is_some_and(|calculado| calculado.ct_eq(&esperado).into())
}

/// Senha que não é texto não confere com nada, e não gasta scrypt.
fn confere(senha: Option<&Value>, guardado: &str) -> bool {
    senha
        .and_then(Value::as_str)
        .is_some_and(|s| senha_confere(s, guardado))
}

fn exigir_tamanho(senha: Option<&Value>) -> Res<&str> {
    match senha.and_then(Value::as_str) {
        Some(s) if js::tamanho(s) >= SENHA_MINIMA => Ok(s),
        _ => Err(recusa(
            400,
            format!("A senha precisa ter pelo menos {SENHA_MINIMA} caracteres."),
        )),
    }
}

fn exigir_senha_nova(pedido: &Value) -> Res<&str> {
    let senha = exigir_tamanho(pedido.get("senha"))?;
    if pedido.get("senhaRepetida").and_then(Value::as_str) != Some(senha) {
        return Err(recusa(400, "As duas senhas não são iguais."));
    }
    Ok(senha)
}

pub fn chave_do_apelido(apelido: &str) -> String {
    js::aparar(apelido).to_lowercase()
}

fn exigir_conta(db: &Db, id: i64) -> Res<Conta> {
    usuarios::por_id(db, id)?.ok_or_else(|| recusa(404, "Essa conta não existe."))
}

pub fn criar_conta(banco: &Banco, pedido: &Value, pede_email: bool) -> Res<Conta> {
    let nome = js::aparar(pedido.get("apelido").and_then(Value::as_str).unwrap_or(""));
    if !apelido_valido(nome) {
        return Err(recusa(
            400,
            "O apelido precisa ter de 3 a 24 caracteres, sem espaços.",
        ));
    }
    if pede_email {
        exigir_email(&banco.usar(), pedido.get("email"), 0)?;
    }
    let senha = exigir_senha_nova(pedido)?;
    let chave = chave_do_apelido(nome);
    if usuarios::apelido_existe(&banco.usar(), &chave)? {
        return Err(recusa(409, "Esse apelido já está em uso."));
    }
    let hash = hash_da_senha(senha);
    let db = banco.usar();
    let id = usuarios::inserir(&db, nome, &chave, &hash, agora())?;
    exigir_conta(&db, id)
}

fn trocar_senha(banco: &Banco, id: i64, senha: &str) -> Res<Conta> {
    let hash = hash_da_senha(senha);
    let db = banco.usar();
    usuarios::trocar_senha(&db, id, &hash)?;
    exigir_conta(&db, id)
}

// --- sessão -------------------------------------------------------------------------------------

fn hash_do_token(token: &str) -> String {
    codigos::hexadecimal(&Sha256::digest(token.as_bytes()))
}

/// Quem entrou, e o crachá que o app passa a mandar em todo pedido.
#[derive(Debug)]
pub struct Sessao {
    pub conta: Conta,
    pub token: String,
}

fn abrir_sessao(db: &Db, conta: Conta) -> Res<Sessao> {
    let token = URL_SAFE_NO_PAD.encode(codigos::acaso::<32>());
    sessoes::inserir(db, &hash_do_token(&token), conta.id, agora())?;
    Ok(Sessao { conta, token })
}

pub fn entrar(banco: &Banco, pedido: &Value) -> Res<Sessao> {
    let apelido = pedido.get("apelido").and_then(Value::as_str);
    let conta = match apelido {
        Some(a) => usuarios::por_chave(&banco.usar(), &chave_do_apelido(a))?,
        None => None,
    };
    match conta {
        Some(conta) if confere(pedido.get("senha"), &conta.senha_hash) => {
            abrir_sessao(&banco.usar(), conta)
        }
        _ => Err(recusa(401, "Apelido ou senha incorretos.")),
    }
}

pub fn criar_conta_e_entrar(banco: &Banco, pedido: &Value, pede_email: bool) -> Res<Sessao> {
    let conta = criar_conta(banco, pedido, pede_email)?;
    abrir_sessao(&banco.usar(), conta)
}

/// Quando cada sessão foi anotada pela última vez. Anotar a cada pedido era uma escrita em disco por
/// leitura do chat; uma por minuto diz o mesmo.
#[derive(Debug, Default)]
pub struct Anotadas(Mutex<HashMap<String, i64>>);

const ANOTAR_A_CADA: i64 = MINUTO;
const ANOTADAS_DEMAIS: usize = 500;

pub fn conta_da_sessao(db: &Db, anotadas: &Anotadas, token: &str) -> Res<Option<Conta>> {
    if token.is_empty() {
        return Ok(None);
    }
    let hash = hash_do_token(token);
    let Some(id) = sessoes::usuario_do_token(db, &hash)? else {
        return Ok(None);
    };
    let agora = agora();
    let mut vistas = anotadas.0.lock().unwrap_or_else(PoisonError::into_inner);
    if agora - vistas.get(&hash).copied().unwrap_or(0) >= ANOTAR_A_CADA {
        sessoes::anotar_vista(db, &hash, agora)?;
        vistas.insert(hash, agora);
        if vistas.len() > ANOTADAS_DEMAIS {
            vistas.retain(|_, quando| agora - *quando < ANOTAR_A_CADA);
        }
    }
    drop(vistas);
    Ok(usuarios::por_id(db, id)?)
}

pub fn sair(db: &Db, token: &str) -> Res<()> {
    sessoes::apagar(db, &hash_do_token(token))?;
    Ok(())
}

// --- e-mail -------------------------------------------------------------------------------------

pub fn normalizar_email(email: Option<&Value>) -> String {
    js::aparar(email.and_then(Value::as_str).unwrap_or("")).to_lowercase()
}

/// Algo antes do arroba, um domínio com ponto e pelo menos duas letras no fim. Quem prova que o
/// endereço existe é o código que chega nele.
fn email_valido(email: &str) -> bool {
    let Some((antes, dominio)) = email.split_once('@') else {
        return false;
    };
    // O ponto não pode ser a primeira letra do domínio.
    let Some((ponto, _)) = dominio.char_indices().skip(1).find(|(_, c)| *c == '.') else {
        return false;
    };
    !antes.is_empty()
        && js::tamanho(&dominio[ponto + 1..]) >= 2
        && !dominio.contains('@')
        && !email.contains(js::espaco)
}

fn exigir_email(db: &Db, email: Option<&Value>, conta: i64) -> Res<String> {
    let limpo = normalizar_email(email);
    if limpo.is_empty() {
        return Err(recusa(400, "Falta o e-mail."));
    }
    if js::tamanho(&limpo) > EMAIL_MAXIMO || !email_valido(&limpo) {
        return Err(recusa(400, "Esse e-mail não parece um e-mail."));
    }
    if usuarios::email_de_outra_conta(db, &limpo, conta)?
        || emails_pendentes::de_outra_conta(db, &limpo, conta, agora())?
    {
        return Err(recusa(409, "Esse e-mail já é de outra conta."));
    }
    Ok(limpo)
}

/// Um código recém-feito, com o que é preciso para mandá-lo. Só existe na memória: no banco fica o
/// hash.
#[derive(Debug)]
pub struct Emitido {
    pub codigo: String,
    pub email: String,
    pub conta: Conta,
}

pub fn pedir_email(banco: &Banco, id: i64, email: Option<&Value>) -> Res<Emitido> {
    let (conta, email) = {
        let db = banco.usar();
        let conta = exigir_conta(&db, id)?;
        let email = exigir_email(&db, email, conta.id)?;
        (conta, email)
    };
    let codigo = codigos::gerar();
    let hash = hash_da_senha(&codigo);
    let agora = agora();
    emails_pendentes::guardar(
        &banco.usar(),
        conta.id,
        &email,
        &hash,
        agora,
        agora + VALIDADE_DO_CODIGO,
    )?;
    Ok(Emitido {
        codigo,
        email,
        conta,
    })
}

/// O endereço que espera código, se o código ainda vale.
pub fn email_pendente(db: &Db, id: i64, agora: i64) -> Res<Option<String>> {
    Ok(emails_pendentes::da_conta(db, id)?
        .filter(|p| p.expira_em > agora && p.erros < ERROS_POR_CODIGO)
        .map(|p| p.email))
}

pub fn desistir_do_email(db: &Db, id: i64) -> Res<()> {
    emails_pendentes::apagar(db, id)?;
    Ok(())
}

fn codigo_recusado() -> crate::erro::Erro {
    // Uma resposta só para errado, vencido e inexistente: distinguir ensinaria quem está chutando.
    recusa(400, "Código inválido ou vencido. Peça outro.")
}

fn codigo_do_pedido(codigo: Option<&Value>) -> String {
    codigos::limpar(codigo.and_then(Value::as_str).unwrap_or(""))
}

pub fn confirmar_email(banco: &Banco, id: i64, codigo: Option<&Value>) -> Res<Conta> {
    let pendente = {
        let db = banco.usar();
        exigir_conta(&db, id)?;
        let pendente = emails_pendentes::da_conta(&db, id)?.ok_or_else(codigo_recusado)?;
        if pendente.expira_em <= agora() || pendente.erros >= ERROS_POR_CODIGO {
            emails_pendentes::apagar(&db, id)?;
            return Err(codigo_recusado());
        }
        pendente
    };
    let certo = senha_confere(&codigo_do_pedido(codigo), &pendente.codigo_hash);
    let db = banco.usar();
    if !certo {
        if emails_pendentes::contar_erro(&db, id)? >= ERROS_POR_CODIGO {
            emails_pendentes::apagar(&db, id)?;
        }
        return Err(codigo_recusado());
    }
    emails_pendentes::apagar(&db, id)?;
    if usuarios::email_de_outra_conta(&db, &pendente.email, id)? {
        return Err(recusa(409, "Esse e-mail já é de outra conta."));
    }
    usuarios::definir_email(&db, id, &pendente.email)?;
    exigir_conta(&db, id)
}

// --- recuperação --------------------------------------------------------------------------------

/// Faz o código de trocar a senha de uma conta. `criado_por` vazio é a própria pessoa, por e-mail.
pub fn emitir_codigo_de_recuperacao(
    banco: &Banco,
    id: i64,
    criado_por: Option<i64>,
    agora: i64,
) -> Res<(Emitido, i64)> {
    let conta = exigir_conta(&banco.usar(), id)?;
    let codigo = codigos::gerar();
    let hash = hash_da_senha(&codigo);
    let expira_em = agora + VALIDADE_DO_CODIGO;
    recuperacoes::guardar(&banco.usar(), conta.id, &hash, criado_por, agora, expira_em)?;
    let email = conta.email.clone().unwrap_or_default();
    Ok((
        Emitido {
            codigo,
            email,
            conta,
        },
        expira_em,
    ))
}

fn conta_por_apelido_ou_email(db: &Db, texto: Option<&Value>) -> Res<Option<Conta>> {
    let Some(texto) = texto
        .and_then(Value::as_str)
        .filter(|t| !js::aparar(t).is_empty())
    else {
        return Ok(None);
    };
    Ok(if texto.contains('@') {
        usuarios::por_email(db, &js::aparar(texto).to_lowercase())?
    } else {
        usuarios::por_chave(db, &chave_do_apelido(texto))?
    })
}

/// Nada quando a conta não existe, não tem e-mail confirmado ou pediu há pouco. Quem chama responde
/// igual nos quatro casos, para a tela não virar um jeito de descobrir quem tem conta.
pub fn pedir_codigo_de_senha(
    banco: &Banco,
    quem: Option<&Value>,
    agora: i64,
) -> Res<Option<Emitido>> {
    let id = {
        let db = banco.usar();
        let Some(conta) = conta_por_apelido_ou_email(&db, quem)?.filter(|c| c.email.is_some())
        else {
            return Ok(None);
        };
        if recuperacoes::da_conta(&db, conta.id)?
            .is_some_and(|r| agora - r.criado_em < INTERVALO_ENTRE_CODIGOS)
        {
            return Ok(None);
        }
        conta.id
    };
    Ok(Some(
        emitir_codigo_de_recuperacao(banco, id, None, agora)?.0,
    ))
}

pub fn esquecer_codigo_de_senha(db: &Db, id: i64) -> Res<()> {
    recuperacoes::apagar(db, id)?;
    Ok(())
}

/// Troca a senha com o código. `ao_esgotar` avisa de quem era o código que morreu de tanto errar.
pub fn recuperar_senha(
    banco: &Banco,
    pedido: &Value,
    ao_esgotar: impl FnOnce(&Conta),
) -> Res<Sessao> {
    let senha = exigir_senha_nova(pedido)?;
    let (conta, pendente) = {
        let db = banco.usar();
        let conta =
            conta_por_apelido_ou_email(&db, pedido.get("apelido"))?.ok_or_else(codigo_recusado)?;
        let pendente = recuperacoes::da_conta(&db, conta.id)?.ok_or_else(codigo_recusado)?;
        if pendente.expira_em <= agora() || pendente.erros >= ERROS_POR_CODIGO {
            recuperacoes::apagar(&db, conta.id)?;
            return Err(codigo_recusado());
        }
        (conta, pendente)
    };
    let certo = senha_confere(
        &codigo_do_pedido(pedido.get("codigo")),
        &pendente.codigo_hash,
    );
    {
        let db = banco.usar();
        if !certo {
            if recuperacoes::contar_erro(&db, conta.id)? >= ERROS_POR_CODIGO {
                recuperacoes::apagar(&db, conta.id)?;
                ao_esgotar(&conta);
            }
            return Err(codigo_recusado());
        }
        recuperacoes::apagar(&db, conta.id)?;
    }
    let conta = trocar_senha(banco, conta.id, senha)?;
    let db = banco.usar();
    // Quem recupera pode estar tirando alguém de dentro: nenhuma sessão antiga sobrevive.
    sessoes::apagar_da_conta(&db, conta.id)?;
    abrir_sessao(&db, conta)
}

/// Troca a própria senha e derruba as outras sessões. Devolve quantas caíram.
pub fn trocar_minha_senha(
    banco: &Banco,
    anotadas: &Anotadas,
    token: &str,
    pedido: &Value,
) -> Res<usize> {
    let conta = conta_da_sessao(&banco.usar(), anotadas, token)?
        .ok_or_else(|| recusa(401, "Faça login novamente."))?;
    if !confere(pedido.get("senhaAtual"), &conta.senha_hash) {
        return Err(recusa(403, "A senha atual não confere."));
    }
    let senha = exigir_senha_nova(pedido)?;
    trocar_senha(banco, conta.id, senha)?;
    let db = banco.usar();
    recuperacoes::apagar(&db, conta.id)?;
    Ok(sessoes::apagar_outras_da_conta(
        &db,
        conta.id,
        &hash_do_token(token),
    )?)
}

/// Até quando vale o código de cada conta que tem um.
pub fn codigos_pendentes(db: &Db, agora: i64) -> Res<HashMap<i64, i64>> {
    Ok(recuperacoes::validas(db, agora)?
        .into_iter()
        .filter(|(_, _, erros)| *erros < ERROS_POR_CODIGO)
        .map(|(conta, expira_em, _)| (conta, expira_em))
        .collect())
}
