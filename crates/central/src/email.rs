//! O correio da Saga, pelo Resend. Sem a chave ou sem o remetente ele fica desligado, e aí a Saga não
//! pede e-mail a ninguém.

use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde_json::{Value, json};

use crate::codigos::com_hifen;
use crate::erro::{Res, recusa};
use crate::rede;
use crate::relogio::HORA;

/// O plano gratuito dá cem por dia: sem teto, qualquer um de fora gastaria todos numa tarde.
const TETO_POR_HORA: usize = 30;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Carta {
    pub assunto: &'static str,
    pub texto: String,
}

impl Carta {
    pub fn de_confirmacao(apelido: &str, codigo: &str) -> Self {
        Carta {
            assunto: "Saga: confirme o seu e-mail",
            texto: format!(
                "Oi, {apelido}.\n\n\
                 O código para confirmar este e-mail na Saga é:\n\n    {}\n\n\
                 Ele vale uma hora e serve uma vez só.\n\n\
                 Se não foi você que pediu, ignore: sem o código, nada muda na sua conta.\n\nSaga",
                com_hifen(codigo)
            ),
        }
    }

    pub fn de_senha(apelido: &str, codigo: &str) -> Self {
        Carta {
            assunto: "Saga: recuperar a senha",
            texto: format!(
                "Oi, {apelido}.\n\n\
                 Alguém pediu para trocar a senha da conta {apelido} na Saga. O código é:\n\n    {}\n\n\
                 Ele vale uma hora e serve uma vez só. Com ele, escolhe-se a senha nova na própria\n\
                 tela de entrar da Saga.\n\n\
                 Se não foi você, ignore: sem o código, a senha continua a mesma.\n\nSaga",
                com_hifen(codigo)
            ),
        }
    }
}

pub struct Correio {
    chave: String,
    remetente: String,
    url: String,
    /// A hora de cada envio da última hora.
    saidos: Mutex<VecDeque<i64>>,
}

impl Correio {
    pub fn novo(chave: &str, remetente: &str, url: &str) -> Self {
        Correio {
            chave: chave.to_owned(),
            remetente: remetente.to_owned(),
            url: url.to_owned(),
            saidos: Mutex::default(),
        }
    }

    pub fn ligado(&self) -> bool {
        !self.chave.is_empty() && !self.remetente.is_empty()
    }

    fn saidos(&self) -> MutexGuard<'_, VecDeque<i64>> {
        self.saidos.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn tem_vaga(&self, agora: i64) -> bool {
        let mut saidos = self.saidos();
        while saidos.front().is_some_and(|em| agora - em >= HORA) {
            saidos.pop_front();
        }
        saidos.len() < TETO_POR_HORA
    }

    /// Conta antes de mandar: o que falhou também gastou a vez.
    pub fn anotar(&self, agora: i64) {
        self.saidos().push_back(agora);
    }

    pub fn mandar(&self, para: &str, carta: &Carta) -> Res<()> {
        if !self.ligado() {
            return Err(recusa(503, "Este servidor ainda não manda e-mail."));
        }
        let corpo = json!({
            "from": self.remetente, "to": [para], "subject": carta.assunto, "text": carta.texto,
        });
        let resposta = rede::mandar_json(&self.url, &self.chave, &corpo, Duration::from_secs(10))
            .map_err(|_| recusa(502, "Não consegui falar com quem manda os e-mails."))?;
        let disse = resposta.json().unwrap_or_default();
        let mensagem = disse.get("message").and_then(Value::as_str).unwrap_or("");
        match resposta.status {
            200..300 => Ok(()),
            403 if mensagem.contains("your own email address") => Err(recusa(
                502,
                "O envio de e-mail deste servidor ainda está em modo de teste: só entrega no \
                 endereço do dono. Falta verificar um domínio.",
            )),
            401 | 403 => Err(recusa(
                502,
                "A chave de e-mail deste servidor foi recusada.",
            )),
            422 => Err(recusa(
                400,
                "Esse endereço de e-mail não foi aceito. Confira se está certo.",
            )),
            status => Err(recusa(
                502,
                format!("Quem manda os e-mails respondeu {status}."),
            )),
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn so_liga_com_as_duas_metades() {
        assert!(Correio::novo("k", "Saga <a@b.c>", "").ligado());
        assert!(!Correio::novo("k", "", "").ligado());
        assert!(!Correio::novo("", "Saga <a@b.c>", "").ligado());
    }

    #[test]
    fn trinta_por_hora() {
        let correio = Correio::novo("k", "r", "");
        for minuto in 0..30 {
            assert!(correio.tem_vaga(minuto));
            correio.anotar(minuto);
        }
        assert!(!correio.tem_vaga(HORA - 1));
        assert!(correio.tem_vaga(HORA), "a primeira saiu da conta");
    }

    #[test]
    fn a_carta_diz_o_codigo_de_um_jeito_que_da_para_copiar() {
        let carta = Carta::de_confirmacao("Ana", "ABCDEF23");
        assert!(carta.texto.contains("\n    ABCD-EF23\n"), "{}", carta.texto);
        let carta = Carta::de_senha("Ana", "ABCDEF23");
        assert!(
            carta.texto.contains("da conta Ana na Saga"),
            "{}",
            carta.texto
        );
        assert!(carta.texto.contains("na própria\ntela de entrar"));
    }
}
