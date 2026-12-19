//! Quem pode o quê. O servidor confere tudo de novo: aqui é só para não mostrar botão que vai ser
//! recusado.

use crate::protocolo::{Cargo, Membro, Permissao};

/// As que se usam contra uma pessoa, e por isso dependem da hierarquia.
const SOBRE_ALGUEM: [Permissao; 7] = [
    Permissao::Mutar,
    Permissao::Desconectar,
    Permissao::Timeout,
    Permissao::Expulsar,
    Permissao::Banir,
    Permissao::DefinirCargo,
    Permissao::MoverPessoas,
];

pub fn pode(cargo: Option<&Cargo>, p: Permissao) -> bool {
    cargo.is_some_and(|c| c.dono || c.permissoes.contains(&p))
}

fn nivel(cargo: Option<&Cargo>) -> i64 {
    cargo.map_or(0, |c| c.nivel)
}

pub fn pode_sobre(eu: &Membro, p: Permissao, alvo: i64, cargo_do_alvo: Option<&Cargo>) -> bool {
    pode(eu.cargo.as_ref(), p)
        && (!SOBRE_ALGUEM.contains(&p)
            || (eu.id != alvo && nivel(cargo_do_alvo) < nivel(eu.cargo.as_ref())))
}

/// Mexer nos sons é do cargo mais alto do servidor.
pub fn pode_mexer_nos_sons(eu: &Membro, cargos: &[Cargo]) -> bool {
    let meu = eu.cargo.as_ref();
    pode(meu, Permissao::GerirSons)
        && (meu.is_some_and(|c| c.dono) || cargos.iter().all(|c| nivel(meu) >= c.nivel))
}

/// Se há alguma página para mostrar nas configurações do servidor.
pub fn pode_configurar(cargo: Option<&Cargo>) -> bool {
    use Permissao::*;
    [
        GerirServidor,
        GerirSalas,
        GerirCargos,
        DefinirCargo,
        GerirSons,
        Banir,
        Expulsar,
        Timeout,
        Mutar,
        Desconectar,
    ]
    .into_iter()
    .any(|p| pode(cargo, p))
}

/// Os outros cargos do mesmo nível: entre eles, um não age sobre o outro.
pub fn empatados(nivel: i64, cargos: &[Cargo], exceto: i64) -> Vec<&str> {
    cargos
        .iter()
        .filter(|c| c.id != exceto && c.nivel == nivel)
        .map(|c| c.nome.as_str())
        .collect()
}

/// Quem deixa de ser o cargo mais alto, e perde o soundboard, se este passar para `nivel`.
pub fn destronados(nivel: i64, cargos: &[Cargo], exceto: i64) -> Vec<&str> {
    let topo = cargos.iter().map(|c| c.nivel).max().unwrap_or(0);
    if nivel <= topo {
        return Vec::new();
    }
    empatados(topo, cargos, exceto)
}

/// De onde é a mensagem que se quer apagar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lugar {
    Sala,
    /// A sala das novidades, que o servidor escreve sozinho.
    Notas,
    Conversa,
}

pub fn pode_apagar(
    eu: &Membro,
    autor: Option<i64>,
    cargo_do_autor: Option<&Cargo>,
    lugar: Lugar,
) -> bool {
    let minha = autor == Some(eu.id);
    match lugar {
        Lugar::Notas => false,
        Lugar::Conversa => minha,
        Lugar::Sala => {
            minha
                || (pode(eu.cargo.as_ref(), Permissao::ApagarMensagens)
                    && nivel(cargo_do_autor) < nivel(eu.cargo.as_ref()))
        }
    }
}

/// O nível que um cargo novo recebe: logo acima dos que existem, sem passar do meu.
pub fn nivel_para_cargo_novo(usados: &[i64], meu: i64, sou_dono: bool) -> i64 {
    let teto = if sou_dono { 99 } else { (meu - 1).min(99) };
    if teto < 1 {
        return 1;
    }
    let Some(maior) = usados.iter().max() else {
        return teto.min(20);
    };
    if maior < &teto {
        return maior + 1;
    }
    (1..=teto)
        .rev()
        .find(|n| !usados.contains(n))
        .unwrap_or(teto)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn mudar_um_nivel_diz_quem_empata_e_quem_cai() {
        let cargo = |id, nome: &str, nivel| Cargo {
            id,
            nome: nome.into(),
            nivel,
            ..Default::default()
        };
        let cargos = [
            cargo(1, "Chefe", 50),
            cargo(2, "Vice", 50),
            cargo(3, "Gente", 1),
        ];
        assert_eq!(empatados(50, &cargos, 1), ["Vice"]);
        assert!(empatados(10, &cargos, 3).is_empty());
        assert_eq!(destronados(60, &cargos, 3), ["Chefe", "Vice"]);
        assert_eq!(destronados(60, &cargos, 1), ["Vice"]);
        assert!(destronados(50, &cargos, 3).is_empty());
    }

    fn cargo(nivel: i64, permissoes: &[Permissao]) -> Cargo {
        Cargo {
            id: nivel,
            nivel,
            permissoes: permissoes.to_vec(),
            ..Default::default()
        }
    }

    fn pessoa(id: i64, cargo: Option<Cargo>) -> Membro {
        Membro {
            id,
            cargo,
            ..Default::default()
        }
    }

    #[test]
    fn ninguem_age_sobre_quem_esta_igual_ou_acima_nem_sobre_si() {
        let eu = pessoa(1, Some(cargo(50, &[Permissao::Banir])));
        assert!(pode_sobre(&eu, Permissao::Banir, 2, None));
        assert!(pode_sobre(&eu, Permissao::Banir, 2, Some(&cargo(49, &[]))));
        assert!(!pode_sobre(&eu, Permissao::Banir, 2, Some(&cargo(50, &[]))));
        assert!(!pode_sobre(&eu, Permissao::Banir, 1, None));
        assert!(!pode_sobre(&eu, Permissao::Mutar, 2, None));
    }

    #[test]
    fn o_dono_pode_tudo_sem_precisar_de_lista() {
        let dono = Cargo {
            dono: true,
            nivel: 100,
            ..Default::default()
        };
        assert!(pode(Some(&dono), Permissao::GerirCargos));
        assert!(pode_configurar(Some(&dono)));
        assert!(!pode(None, Permissao::Convidar));
        assert!(!pode_configurar(Some(&cargo(1, &[Permissao::Convidar]))));
    }

    #[test]
    fn apagar_mensagem() {
        let comum = pessoa(1, None);
        let modera = pessoa(2, Some(cargo(50, &[Permissao::ApagarMensagens])));
        assert!(pode_apagar(&comum, Some(1), None, Lugar::Sala));
        assert!(!pode_apagar(&comum, Some(3), None, Lugar::Sala));
        assert!(pode_apagar(&modera, Some(3), None, Lugar::Sala));
        assert!(pode_apagar(&modera, None, None, Lugar::Sala));
        let chefe = cargo(60, &[]);
        assert!(!pode_apagar(&modera, Some(3), Some(&chefe), Lugar::Sala));
        assert!(!pode_apagar(&modera, Some(3), None, Lugar::Conversa));
        assert!(!pode_apagar(&modera, Some(2), None, Lugar::Notas));
    }

    #[test]
    fn o_cargo_novo_nasce_acima_dos_outros_e_abaixo_de_mim() {
        assert_eq!(nivel_para_cargo_novo(&[], 100, true), 20);
        assert_eq!(nivel_para_cargo_novo(&[], 10, false), 9);
        assert_eq!(nivel_para_cargo_novo(&[10, 30], 100, true), 31);
        assert_eq!(nivel_para_cargo_novo(&[99, 98], 100, true), 97);
        assert_eq!(nivel_para_cargo_novo(&[49, 10], 50, false), 48);
        assert_eq!(nivel_para_cargo_novo(&[], 1, false), 1);
    }

    #[test]
    fn os_sons_sao_do_cargo_mais_alto() {
        let cargos = [cargo(50, &[Permissao::GerirSons]), cargo(80, &[])];
        let eu = pessoa(1, Some(cargos[0].clone()));
        assert!(!pode_mexer_nos_sons(&eu, &cargos));
        assert!(pode_mexer_nos_sons(&eu, &cargos[..1]));
    }
}
