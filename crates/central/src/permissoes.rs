//! Quem pode o quê. Contas de permissão sem banco e sem rede, e por isso fáceis de testar.

use serde::Serialize;

/// A ordem é a da tela de cargos.
pub const PERMISSOES: [(&str, &str); 15] = [
    ("mutar", "Mutar o microfone de alguém"),
    ("desconectar", "Tirar alguém da call"),
    ("timeout", "Dar castigo"),
    ("expulsar", "Expulsar (a pessoa pode voltar)"),
    ("banir", "Banir para sempre"),
    ("definirCargo", "Dar e tirar cargos"),
    ("gerirCargos", "Criar e editar cargos"),
    ("gerirSalas", "Criar, renomear e apagar salas"),
    ("gerirSons", "Subir e apagar sons do soundboard"),
    ("gerirServidor", "Mudar nome e imagens do servidor"),
    ("convidar", "Convidar gente para o servidor"),
    ("definirId", "Definir o identificador de alguém"),
    ("apagarMensagens", "Apagar mensagens dos outros"),
    ("tocarMusica", "Tocar música"),
    ("moverPessoas", "Mover pessoas entre salas"),
];

/// As que se exercem sobre alguém, e por isso pedem um nível acima do dela.
const SOBRE_ALGUEM: [&str; 7] = [
    "mutar",
    "desconectar",
    "timeout",
    "expulsar",
    "banir",
    "definirCargo",
    "moverPessoas",
];

/// O cargo de alguém num servidor. Quem criou o servidor tem `dono` e fica acima de todos, com ou
/// sem cargo de verdade.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Patente {
    pub id: Option<i64>,
    pub nome: Option<String>,
    pub cor: Option<String>,
    pub nivel: i64,
    pub dono: bool,
    pub permissoes: Vec<String>,
}

/// O que as contas daqui precisam saber de uma pessoa.
#[derive(Debug, Clone, Copy)]
pub struct Quem<'a> {
    pub id: i64,
    pub cargo: Option<&'a Patente>,
}

impl Quem<'_> {
    fn nivel(&self) -> i64 {
        self.cargo.map_or(0, |c| c.nivel)
    }

    fn manda(&self) -> bool {
        self.cargo.is_some_and(|c| c.dono)
    }
}

/// A recusa traz o motivo, que vai inteiro para a tela.
pub type Veredito = Result<(), &'static str>;

const SEM_PERMISSAO: &str = "seu cargo não permite isso";
const NIVEL: &str = "essa pessoa está no mesmo nível ou acima do seu";

pub fn conhecida(permissao: &str) -> bool {
    PERMISSOES.iter().any(|(nome, _)| *nome == permissao)
}

/// Só as que existem, sem repetir, na ordem em que vieram.
pub fn limpar<'a>(lista: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut limpas: Vec<String> = Vec::new();
    for p in lista {
        if conhecida(p) && !limpas.iter().any(|l| l == p) {
            limpas.push(p.to_owned());
        }
    }
    limpas
}

pub fn tem(cargo: Option<&Patente>, permissao: &str) -> bool {
    cargo.is_some_and(|c| c.dono || c.permissoes.iter().any(|p| p == permissao))
}

pub fn pode_agir(quem: Option<Quem<'_>>, acao: &str, alvo: Option<Quem<'_>>) -> Veredito {
    if !conhecida(acao) {
        return Err("ação desconhecida");
    }
    let (Some(quem), Some(alvo)) = (quem, alvo) else {
        return Err("usuário não encontrado");
    };
    if !tem(quem.cargo, acao) {
        return Err(SEM_PERMISSAO);
    }
    if SOBRE_ALGUEM.contains(&acao) {
        if quem.id == alvo.id {
            // Quem criou o servidor escolhe o próprio cargo: ninguém mais poderia.
            return if acao == "definirCargo" && quem.manda() {
                Ok(())
            } else {
                Err("não dá para fazer isso consigo mesmo")
            };
        }
        if alvo.nivel() >= quem.nivel() {
            return Err(NIVEL);
        }
    }
    Ok(())
}

pub fn pode_dar_cargo(
    quem: Option<Quem<'_>>,
    alvo: Option<Quem<'_>>,
    nivel_novo: Option<i64>,
) -> Veredito {
    pode_agir(quem, "definirCargo", alvo)?;
    let nivel = nivel_novo.ok_or("cargo inválido")?;
    match (quem, alvo) {
        (Some(quem), Some(alvo)) if quem.id != alvo.id && nivel >= quem.nivel() => {
            Err("não dá para dar um cargo do seu nível ou acima")
        }
        _ => Ok(()),
    }
}

/// O soundboard é do cargo mais alto do servidor, e não de todo cargo que tenha a permissão.
pub fn pode_mexer_nos_sons(
    cargo: Option<&Patente>,
    niveis: impl IntoIterator<Item = i64>,
) -> Veredito {
    if !tem(cargo, "gerirSons") {
        return Err(SEM_PERMISSAO);
    }
    match (cargo, niveis.into_iter().max()) {
        (Some(c), Some(teto)) if !c.dono && c.nivel < teto => {
            Err("o soundboard é do cargo mais alto do servidor")
        }
        _ => Ok(()),
    }
}

/// `autor` vazio é de quem já saiu do servidor, e conta como nível zero.
pub fn pode_apagar_mensagem(
    quem: Quem<'_>,
    autor: Option<Quem<'_>>,
    minha: bool,
    da_saga: bool,
) -> Veredito {
    if da_saga {
        return Err("as notas de versão são da Saga");
    }
    if minha {
        return Ok(());
    }
    if !tem(quem.cargo, "apagarMensagens") {
        return Err("seu cargo não permite apagar mensagem dos outros");
    }
    if autor.map_or(0, |a| a.nivel()) >= quem.nivel() {
        return Err(NIVEL);
    }
    Ok(())
}

pub fn pode_mexer_no_cargo(quem: Option<&Patente>, nivel_do_cargo: Option<i64>) -> Veredito {
    if !tem(quem, "gerirCargos") {
        return Err(SEM_PERMISSAO);
    }
    let nivel = nivel_do_cargo.ok_or("cargo não encontrado")?;
    match quem {
        Some(q) if !q.dono && nivel >= q.nivel => Err("esse cargo está no seu nível ou acima"),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn cargo(nivel: i64, permissoes: &[&str]) -> Patente {
        Patente {
            id: Some(nivel),
            nome: Some(format!("nível {nivel}")),
            cor: None,
            nivel,
            dono: false,
            permissoes: permissoes.iter().map(|p| (*p).to_owned()).collect(),
        }
    }

    fn dono() -> Patente {
        Patente {
            dono: true,
            nivel: 1000,
            ..cargo(1000, &[])
        }
    }

    fn pessoa(id: i64, cargo: &Patente) -> Option<Quem<'_>> {
        Some(Quem {
            id,
            cargo: Some(cargo),
        })
    }

    #[test]
    fn so_sobra_permissao_que_existe_e_uma_vez() {
        assert_eq!(
            limpar(["mutar", "voar", "banir", "mutar"]),
            ["mutar", "banir"]
        );
        for antiga in ["transmitir", "sabe-se lá"] {
            assert!(!conhecida(antiga));
        }
    }

    #[test]
    fn quem_criou_o_servidor_pode_tudo_e_sem_cargo_nao_se_pode_nada() {
        let (dono, vazio) = (dono(), cargo(90, &[]));
        for (p, _) in PERMISSOES {
            assert!(tem(Some(&dono), p), "{p}");
            assert!(!tem(Some(&vazio), p), "{p}");
            assert!(!tem(None, p), "{p}");
        }
    }

    #[test]
    fn so_se_age_sobre_quem_esta_abaixo() {
        let moderador = cargo(50, &["mutar", "banir"]);
        let membro = cargo(10, &[]);
        assert_eq!(
            pode_agir(pessoa(1, &moderador), "mutar", pessoa(2, &membro)),
            Ok(())
        );
        assert_eq!(
            pode_agir(pessoa(1, &moderador), "mutar", pessoa(2, &moderador)),
            Err(NIVEL)
        );
        assert_eq!(
            pode_agir(pessoa(2, &membro), "mutar", pessoa(1, &moderador)),
            Err(SEM_PERMISSAO)
        );
        assert!(pode_agir(pessoa(1, &moderador), "mutar", pessoa(1, &moderador)).is_err());
        assert!(pode_agir(pessoa(1, &moderador), "explodir", pessoa(2, &membro)).is_err());
        assert!(pode_agir(pessoa(1, &moderador), "mutar", None).is_err());
        assert!(
            pode_agir(pessoa(1, &moderador), "banir", pessoa(9, &dono())).is_err(),
            "ninguém bane quem criou"
        );
    }

    #[test]
    fn ninguem_da_um_cargo_do_proprio_nivel_mas_o_dono_escolhe_o_seu() {
        let chefe = cargo(50, &["definirCargo"]);
        let membro = cargo(10, &[]);
        let (dele, dela) = (pessoa(1, &chefe), pessoa(2, &membro));
        assert_eq!(pode_dar_cargo(dele, dela, Some(49)), Ok(()));
        assert!(pode_dar_cargo(dele, dela, Some(50)).is_err());
        assert!(pode_dar_cargo(dele, dela, None).is_err());
        assert!(pode_dar_cargo(dele, dele, Some(10)).is_err());
        let dono = dono();
        assert_eq!(
            pode_dar_cargo(pessoa(1, &dono), pessoa(1, &dono), Some(99)),
            Ok(())
        );
    }

    #[test]
    fn o_soundboard_e_do_cargo_mais_alto() {
        let alto = cargo(50, &["gerirSons"]);
        let baixo = cargo(20, &["gerirSons"]);
        assert_eq!(pode_mexer_nos_sons(Some(&alto), [50, 10]), Ok(()));
        assert!(pode_mexer_nos_sons(Some(&baixo), [50, 20]).is_err());
        assert!(pode_mexer_nos_sons(Some(&cargo(50, &[])), [50]).is_err());
        assert_eq!(pode_mexer_nos_sons(Some(&dono()), [50, 10]), Ok(()));
        assert_eq!(pode_mexer_nos_sons(Some(&baixo), []), Ok(()));
    }

    #[test]
    fn apagar_mensagem() {
        let chefe = cargo(50, &["apagarMensagens"]);
        let membro = cargo(10, &[]);
        let eu = Quem {
            id: 1,
            cargo: Some(&chefe),
        };
        let comum = Quem {
            id: 2,
            cargo: Some(&membro),
        };
        assert_eq!(pode_apagar_mensagem(comum, None, true, false), Ok(()));
        assert!(pode_apagar_mensagem(comum, Some(eu), false, false).is_err());
        assert_eq!(pode_apagar_mensagem(eu, Some(comum), false, false), Ok(()));
        assert_eq!(pode_apagar_mensagem(eu, None, false, false), Ok(()));
        assert!(pode_apagar_mensagem(eu, Some(eu), false, false).is_err());
        assert!(pode_apagar_mensagem(eu, None, true, true).is_err(), "notas");
    }

    #[test]
    fn mexer_num_cargo() {
        let chefe = cargo(50, &["gerirCargos"]);
        assert_eq!(pode_mexer_no_cargo(Some(&chefe), Some(49)), Ok(()));
        assert!(pode_mexer_no_cargo(Some(&chefe), Some(50)).is_err());
        assert!(pode_mexer_no_cargo(Some(&chefe), None).is_err());
        assert_eq!(pode_mexer_no_cargo(Some(&dono()), Some(99)), Ok(()));
        assert!(pode_mexer_no_cargo(Some(&cargo(50, &[])), Some(1)).is_err());
    }
}
