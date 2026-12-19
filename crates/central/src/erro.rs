//! O que dá errado num pedido. A `Recusa` é resposta para quem usa; o resto é defeito nosso, vai
//! para o registro e quem pediu só recebe "erro no servidor".

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recusa {
    pub mensagem: String,
    pub status: u16,
    /// O app pinta a recusa por este campo: `turbo` é "isso é do Berserk", `musica` é do bot.
    pub tipo: &'static str,
}

#[derive(Debug)]
pub enum Erro {
    Recusa(Recusa),
    Banco(rusqlite::Error),
    Interno(String),
    /// Corpo grande demais para ser um pedido de verdade: a conexão cai sem resposta.
    Derrubar,
}

pub type Res<T> = Result<T, Erro>;

pub fn recusa(status: u16, mensagem: impl Into<String>) -> Erro {
    Erro::Recusa(Recusa {
        mensagem: mensagem.into(),
        status,
        tipo: "erro",
    })
}

pub fn recusa_de(tipo: &'static str, status: u16, mensagem: impl Into<String>) -> Erro {
    Erro::Recusa(Recusa {
        mensagem: mensagem.into(),
        status,
        tipo,
    })
}

pub fn malformado() -> Erro {
    recusa(400, "O pedido veio malformado.")
}

impl fmt::Display for Erro {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Erro::Recusa(r) => f.write_str(&r.mensagem),
            Erro::Banco(e) => write!(f, "banco: {e}"),
            Erro::Interno(e) => f.write_str(e),
            Erro::Derrubar => f.write_str("pedido grande demais"),
        }
    }
}

impl std::error::Error for Erro {}

impl From<rusqlite::Error> for Erro {
    fn from(e: rusqlite::Error) -> Self {
        Erro::Banco(e)
    }
}

impl From<std::io::Error> for Erro {
    fn from(e: std::io::Error) -> Self {
        Erro::Interno(format!("disco: {e}"))
    }
}
