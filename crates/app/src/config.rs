//! As configurações: do servidor, da minha conta e deste computador.

use crate::{comum::Comum, dados::Tipo, icones};
use gpui::{App, Window};
use nucleo::{
    permissoes::pode,
    protocolo::{Cargo, Permissao},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pagina {
    DoServidor,
    Pessoas,
    Cargos,
    Convites,
    Banidos,
    Salas,
}

impl Pagina {
    pub fn titulo(self) -> &'static str {
        match self {
            Self::DoServidor => "Perfil do servidor",
            Self::Pessoas => "Pessoas",
            Self::Cargos => "Cargos",
            Self::Convites => "Convites",
            Self::Banidos => "Banidos",
            Self::Salas => "Salas e categorias",
        }
    }

    pub fn icone(self) -> &'static str {
        match self {
            Self::DoServidor => icones::ENGRENAGEM,
            Self::Pessoas => icones::PESSOAS,
            Self::Cargos => icones::ESCUDO,
            Self::Convites => icones::LINK,
            Self::Banidos => icones::BANIR,
            Self::Salas => icones::LISTA,
        }
    }
}

/// As páginas que este cargo usa. Quem não pode, não vê.
pub fn paginas_do_servidor(cargo: Option<&Cargo>) -> Vec<Pagina> {
    use Permissao as P;
    let pode = |p| pode(cargo, p);
    let modera = [
        P::Mutar,
        P::Desconectar,
        P::Timeout,
        P::Expulsar,
        P::Banir,
        P::DefinirCargo,
    ];
    [
        (pode(P::GerirServidor), Pagina::DoServidor),
        (modera.into_iter().any(pode), Pagina::Pessoas),
        (pode(P::GerirCargos), Pagina::Cargos),
        (pode(P::Convidar), Pagina::Convites),
        (pode(P::Banir), Pagina::Banidos),
        (pode(P::GerirSalas), Pagina::Salas),
    ]
    .into_iter()
    .filter_map(|(vale, pagina)| vale.then_some(pagina))
    .collect()
}

impl Comum {
    pub fn abrir_config(&self, pagina: Pagina, _: &mut Window, cx: &mut App) {
        self.recado(Tipo::Info, pagina.titulo(), cx);
    }

    pub fn abrir_minha_conta(&self, _: &mut Window, cx: &mut App) {
        self.recado(Tipo::Info, "Sua conta", cx);
    }

    pub fn administrar(&self, _: &mut Window, cx: &mut App) {
        self.recado(Tipo::Info, "Administração da Saga", cx);
    }
}
