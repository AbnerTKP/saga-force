//! Que páginas existem, quem vê cada uma e por que palavras alguém as procura.

use crate::{icones, sobreposta};
use nucleo::{
    busca,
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
    Perfil,
    Conta,
    Voz,
    Atividade,
    Atalhos,
    Inicializacao,
    /// Daqui para baixo não são páginas: cada uma faz uma coisa.
    Relatar,
    Registro,
    Administracao,
    Sair,
}

pub struct Ficha {
    pub titulo: &'static str,
    pub icone: &'static str,
    pub grupo: &'static str,
    /// Por que outras palavras alguém a procuraria.
    busca: &'static [&'static str],
}

const PESSOAS: &str = "Pessoas e cargos";
const SUA_CONTA: &str = "Sua conta";
const COMPUTADOR: &str = "Este computador";
const A_SAGA: &str = "A Saga";

impl Pagina {
    pub fn ficha(self) -> Ficha {
        let (titulo, icone, grupo, busca): (_, _, _, &[&str]) = match self {
            Self::DoServidor => (
                "Perfil do servidor",
                icones::GIF,
                "",
                &["nome", "foto", "capa", "banner", "ícone", "imagem"],
            ),
            Self::Pessoas => (
                "Pessoas",
                icones::PESSOAS,
                PESSOAS,
                &["membros", "castigo", "expulsar", "mutar", "identificador"],
            ),
            Self::Cargos => (
                "Cargos",
                icones::ESCUDO,
                PESSOAS,
                &["permissões", "nível", "hierarquia", "cor"],
            ),
            Self::Convites => (
                "Convites",
                icones::LINK,
                PESSOAS,
                &["convidar", "código", "chamar"],
            ),
            Self::Banidos => ("Banidos", icones::BANIR, PESSOAS, &["banir", "desbanir"]),
            Self::Salas => (
                "Salas e categorias",
                icones::LISTA,
                "Salas",
                &["canal", "privada", "quem pode ver", "renomear", "apagar"],
            ),
            Self::Perfil => (
                "Seu perfil",
                icones::PERFIL,
                SUA_CONTA,
                &["foto", "capa", "banner", "nome", "enquadrar", "gif"],
            ),
            Self::Conta => (
                "Conta e segurança",
                icones::CADEADO,
                SUA_CONTA,
                &["senha", "e-mail", "email", "apelido"],
            ),
            Self::Voz => (
                "Voz e vídeo",
                icones::MICROFONE,
                COMPUTADOR,
                &[
                    "microfone",
                    "câmera",
                    "saída de som",
                    "fone",
                    "supressão de ruído",
                    "sensibilidade",
                    "qualidade da tela",
                    "transmissão",
                    "soundboard",
                ],
            ),
            Self::Atividade => (
                "Atividade",
                icones::CONTROLE,
                COMPUTADOR,
                &["jogo", "o que estou jogando", "steam", "esconder jogo"],
            ),
            Self::Atalhos => (
                "Atalhos",
                icones::TECLADO,
                COMPUTADOR,
                &["teclado", "overlay", "live por cima do jogo", "travar"],
            ),
            Self::Inicializacao => (
                "Inicialização",
                icones::ATUALIZAR,
                COMPUTADOR,
                &["abrir com o sistema", "windows", "versão", "atualização"],
            ),
            Self::Relatar => (
                "Relatar um problema",
                icones::RELATAR,
                A_SAGA,
                &["erro", "bug", "ideia", "sugestão"],
            ),
            Self::Registro => (
                "Registro de erros",
                icones::DOCUMENTO,
                A_SAGA,
                &["log", "diagnóstico"],
            ),
            Self::Administracao => (
                "Administração da Saga",
                icones::GRADE,
                A_SAGA,
                &[
                    "berserk",
                    "servidores",
                    "contas",
                    "código de senha",
                    "relatos",
                    "sugestões",
                ],
            ),
            Self::Sair => ("Sair", icones::SAIR, "", &[]),
        };
        Ficha {
            titulo,
            icone,
            grupo,
            busca,
        }
    }

    /// O nome da página na linha de comando das fotos.
    #[cfg(feature = "foto")]
    pub fn da_foto(qual: &str) -> Option<Self> {
        Some(match qual {
            "cfg-servidor" => Self::DoServidor,
            "cfg-pessoas" => Self::Pessoas,
            "cfg-cargos" => Self::Cargos,
            "cfg-convites" => Self::Convites,
            "cfg-banidos" => Self::Banidos,
            "cfg-salas" => Self::Salas,
            "cfg-perfil" => Self::Perfil,
            "cfg-conta" => Self::Conta,
            "cfg-voz" => Self::Voz,
            "cfg-atividade" => Self::Atividade,
            "cfg-atalhos" => Self::Atalhos,
            "cfg-inicio" => Self::Inicializacao,
            _ => return None,
        })
    }

    pub fn titulo(self) -> &'static str {
        self.ficha().titulo
    }

    pub fn icone(self) -> &'static str {
        self.ficha().icone
    }

    pub fn do_servidor(self) -> bool {
        (self as u8) < Self::Perfil as u8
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

pub fn da_conta(dono_da_saga: bool) -> Vec<Pagina> {
    use Pagina::*;
    let mut paginas = vec![Perfil, Conta, Voz, Atividade, Atalhos, Inicializacao];
    // O único atalho é o da live por cima do jogo.
    paginas.retain(|p| *p != Atalhos || sobreposta::DA);
    paginas.extend([Relatar, Registro]);
    if dono_da_saga {
        paginas.push(Administracao);
    }
    paginas
}

/// Primeiro as que têm a busca no título, depois as que a conhecem por outro nome.
pub fn buscar(paginas: &[Pagina], busca: &str) -> Vec<Pagina> {
    let no_titulo = |p: &&Pagina| busca::tem(p.titulo(), busca);
    let no_resto = |p: &&Pagina| p.ficha().busca.iter().any(|s| busca::tem(s, busca));
    let titulo = paginas.iter().filter(no_titulo);
    let resto = paginas.iter().filter(|p| !no_titulo(p) && no_resto(p));
    titulo.chain(resto).copied().collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_busca_acha_pelo_titulo_antes_do_sinonimo() {
        let todas = da_conta(true);
        assert_eq!(buscar(&todas, "seguranca"), [Pagina::Conta]);
        assert_eq!(buscar(&todas, "erro"), [Pagina::Registro, Pagina::Relatar]);
        assert_eq!(buscar(&todas, "microfone"), [Pagina::Voz]);
        assert!(buscar(&todas, "").is_empty());
    }

    #[test]
    fn a_administracao_e_so_do_dono_da_saga() {
        assert!(da_conta(true).contains(&Pagina::Administracao));
        assert!(!da_conta(false).contains(&Pagina::Administracao));
    }
}
