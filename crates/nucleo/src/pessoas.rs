//! Quem está aqui, em que grupo aparece e o que dá para fazer com cada um.

use crate::protocolo::{
    Atividade, Cargo, Conversa, Enquadramentos, Membro, NaSala, Sala, identidade,
};
use std::collections::HashMap;

/// O que o menu, o perfil e a call sabem de alguém, venha de onde vier.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Pessoa {
    pub identidade: String,
    /// Ausente num participante que não é conta da Saga.
    pub conta: Option<i64>,
    pub nome: String,
    pub cargo: Option<Cargo>,
    pub foto: Option<String>,
    pub banner: Option<String>,
    pub enquadramento: Enquadramentos,
    pub turbo: bool,
    pub id_exibido: Option<String>,
    pub entrou_em: Option<i64>,
    pub status: Option<String>,
    pub atividade: Option<Atividade>,
}

impl From<&Membro> for Pessoa {
    fn from(m: &Membro) -> Self {
        Self {
            identidade: identidade(m.id),
            conta: Some(m.id),
            nome: m.nome.clone(),
            cargo: m.cargo.clone(),
            foto: m.foto.clone(),
            banner: m.banner.clone(),
            enquadramento: m.enquadramento,
            turbo: m.turbo,
            id_exibido: m.id_exibido.clone(),
            entrou_em: m.entrou_em,
            status: m.status.clone(),
            atividade: m.atividade.clone(),
        }
    }
}

impl From<&NaSala> for Pessoa {
    fn from(p: &NaSala) -> Self {
        Self {
            identidade: p.identity.clone(),
            conta: p.usuario_id,
            nome: p.name.clone(),
            cargo: p.cargo.clone(),
            foto: p.foto.clone(),
            banner: p.banner.clone(),
            enquadramento: p.enquadramento,
            turbo: p.turbo,
            id_exibido: p.id_exibido.clone(),
            entrou_em: p.entrou_em,
            status: p.status.clone(),
            atividade: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Grupo<'a> {
    pub titulo: &'a str,
    pub cor: Option<&'a str>,
    pub gente: Vec<&'a Membro>,
    pub offline: bool,
}

/// A lista da direita: um grupo por cargo, do mais alto ao mais baixo, e quem está fora no fim.
pub fn agrupar<'a>(membros: &'a [Membro], cargos: &'a [Cargo]) -> Vec<Grupo<'a>> {
    let (fora, aqui): (Vec<&Membro>, Vec<&Membro>) = membros
        .iter()
        .filter(|m| !m.banido)
        .partition(|m| m.status.as_deref() == Some("offline"));
    let do_cargo = |id: i64| {
        aqui.iter()
            .filter(|m| m.cargo.as_ref().is_some_and(|c| c.id == id))
            .copied()
            .collect()
    };
    let mut cargos: Vec<&Cargo> = cargos.iter().collect();
    cargos.sort_by_key(|c| std::cmp::Reverse(c.nivel));
    let mut grupos: Vec<Grupo> = cargos
        .iter()
        .map(|c| Grupo {
            titulo: &c.nome,
            cor: c.cor.as_deref(),
            gente: do_cargo(c.id),
            offline: false,
        })
        .collect();
    let sem_cargo = aqui
        .iter()
        .filter(|m| {
            let dele = m.cargo.as_ref().map(|c| c.id);
            !cargos.iter().any(|c| Some(c.id) == dele)
        })
        .copied()
        .collect();
    let mut solto = |titulo, gente, offline| {
        grupos.push(Grupo {
            titulo,
            cor: None,
            gente,
            offline,
        });
    };
    solto("Sem cargo", sem_cargo, false);
    solto("Offline", fora, true);
    grupos.retain(|g| !g.gente.is_empty());
    grupos
}

/// O que se faz com alguém, pela amizade que há.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Amizade {
    EuMesmo,
    Conversar,
    Esperando,
    Responder,
    Adicionar,
}

impl Amizade {
    pub fn com(
        pessoa: i64,
        eu: i64,
        amigos: &[i64],
        enviados: &[i64],
        recebidos: &[i64],
    ) -> Option<Self> {
        Some(match pessoa {
            p if p <= 0 => return None,
            p if p == eu => Self::EuMesmo,
            p if amigos.contains(&p) => Self::Conversar,
            p if recebidos.contains(&p) => Self::Responder,
            p if enviados.contains(&p) => Self::Esperando,
            _ => Self::Adicionar,
        })
    }

    pub fn rotulo(self) -> Option<&'static str> {
        match self {
            Self::EuMesmo => None,
            Self::Conversar => Some("Mandar mensagem"),
            Self::Esperando => Some("Pedido enviado"),
            Self::Responder => Some("Responder pedido"),
            Self::Adicionar => Some("Adicionar amigo"),
        }
    }
}

/// As conversas que ganharam mensagem desde a última olhada. Na primeira, nenhuma: avisar do que
/// já estava lá ao abrir o app seria barulho.
pub fn com_novidade<'a>(
    vistas: Option<&HashMap<i64, i64>>,
    agora: &'a [Conversa],
    aberta: Option<i64>,
) -> Vec<&'a Conversa> {
    let Some(vistas) = vistas else {
        return Vec::new();
    };
    agora
        .iter()
        .filter(|c| {
            Some(c.id) != aberta
                && c.nao_lidas > 0
                && c.ultima_id > vistas.get(&c.id).copied().unwrap_or(0)
        })
        .collect()
}

/// Quem está numa sala segundo o servidor. Ele demora a saber que saí: de mim, quem sabe é a call.
pub fn ocupantes(sala: &Sala, eu: i64) -> impl Iterator<Item = &NaSala> {
    let minha = identidade(eu);
    sala.participants
        .iter()
        .filter(move |p| p.identity != minha)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Live {
    pub identidade: String,
    pub nome: String,
    pub sala: i64,
    pub nome_da_sala: String,
    pub plateia: Vec<String>,
}

pub fn lives(salas: &[Sala]) -> Vec<Live> {
    let mut achadas = Vec::new();
    for sala in salas.iter().filter(|s| s.de_voz()) {
        for p in sala.participants.iter().filter(|p| p.screen) {
            let mut plateia: Vec<String> = sala
                .participants
                .iter()
                .filter(|q| {
                    q.assistindo.as_deref() == Some(&p.identity) && q.identity != p.identity
                })
                .map(|q| q.name.clone())
                .collect();
            plateia.sort_by_key(|n| n.to_lowercase());
            achadas.push(Live {
                identidade: p.identity.clone(),
                nome: p.name.clone(),
                sala: sala.id,
                nome_da_sala: sala.name.clone(),
                plateia,
            });
        }
    }
    achadas
}

/// O que clicar na live de alguém faz.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NaLive {
    Minha,
    Assistindo,
    Assistir,
    EntrarEAssistir,
}

impl NaLive {
    pub fn de(
        dono: &str,
        eu: &str,
        sala: i64,
        na_voz: Option<i64>,
        assistindo: Option<&str>,
    ) -> Self {
        if dono == eu {
            return Self::Minha;
        }
        // Noutra sala, assistir é entrar na call: a imagem só chega para quem está dentro.
        if na_voz != Some(sala) {
            return Self::EntrarEAssistir;
        }
        if assistindo == Some(dono) {
            Self::Assistindo
        } else {
            Self::Assistir
        }
    }

    pub fn rotulo(self) -> &'static str {
        match self {
            Self::Minha => "Você está transmitindo",
            Self::Assistindo => "Sair da live",
            Self::Assistir => "Assistir",
            Self::EntrarEAssistir => "Entrar e assistir",
        }
    }
}

pub fn plateia_em_texto(quantos: usize) -> String {
    match quantos {
        0 => "ninguém assistindo ainda".into(),
        n => format!("{n} assistindo"),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn membro(id: i64, cargo: Option<i64>, status: &str) -> Membro {
        Membro {
            id,
            cargo: cargo.map(|id| Cargo {
                id,
                ..Default::default()
            }),
            status: Some(status.into()),
            ..Default::default()
        }
    }

    #[test]
    fn a_lista_vai_por_cargo_com_quem_esta_fora_no_fim() {
        let cargo = |id, nivel, nome: &str| Cargo {
            id,
            nivel,
            nome: nome.into(),
            ..Default::default()
        };
        let cargos = [
            cargo(1, 10, "Amigo"),
            cargo(2, 90, "Dono"),
            cargo(3, 5, "Vazio"),
        ];
        let mut banido = membro(6, Some(1), "online");
        banido.banido = true;
        let membros = [
            membro(1, Some(1), "online"),
            membro(2, Some(2), "ocupado"),
            membro(3, None, "ausente"),
            membro(4, Some(77), "online"),
            membro(5, Some(2), "offline"),
            banido,
        ];
        let vi: Vec<(&str, Vec<i64>)> = agrupar(&membros, &cargos)
            .iter()
            .map(|g| (g.titulo, g.gente.iter().map(|m| m.id).collect()))
            .collect();
        assert_eq!(
            vi,
            [
                ("Dono", vec![2]),
                ("Amigo", vec![1]),
                ("Sem cargo", vec![3, 4]),
                ("Offline", vec![5]),
            ]
        );
    }

    #[test]
    fn o_que_fazer_com_cada_um() {
        let com = |p| Amizade::com(p, 1, &[2], &[3], &[4]);
        assert_eq!(com(0), None);
        assert_eq!(com(1), Some(Amizade::EuMesmo));
        assert_eq!(com(2), Some(Amizade::Conversar));
        assert_eq!(com(3), Some(Amizade::Esperando));
        assert_eq!(com(4), Some(Amizade::Responder));
        assert_eq!(com(5), Some(Amizade::Adicionar));
    }

    #[test]
    fn so_avisa_de_mensagem_que_chegou_depois() {
        let c = |id, ultima_id, nao_lidas| Conversa {
            id,
            ultima_id,
            nao_lidas,
            ..Default::default()
        };
        let agora = [c(1, 10, 1), c(2, 20, 1), c(3, 30, 0), c(4, 40, 2)];
        assert!(com_novidade(None, &agora, None).is_empty());
        let vistas = HashMap::from([(1, 10), (2, 19), (3, 29)]);
        let ids: Vec<_> = com_novidade(Some(&vistas), &agora, Some(4))
            .iter()
            .map(|c| c.id)
            .collect();
        assert_eq!(ids, [2]);
    }

    #[test]
    fn as_lives_levam_a_plateia() {
        let p = |id: &str, screen| NaSala {
            identity: id.into(),
            name: id.to_uppercase(),
            screen,
            assistindo: Some("u1".into()),
            ..Default::default()
        };
        let sala = Sala {
            id: 2,
            tipo: "voz".into(),
            participants: vec![p("u1", true), p("u3", false), p("u2", false)],
            ..Default::default()
        };
        assert_eq!(ocupantes(&sala, 1).count(), 2);
        let l = lives(&[sala]);
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].plateia, ["U2", "U3"]);
    }

    #[test]
    fn assistir_noutra_sala_e_entrar() {
        let de = |dono, sala, assistindo| NaLive::de(dono, "u1", sala, Some(7), assistindo);
        assert_eq!(de("u1", 7, None), NaLive::Minha);
        assert_eq!(de("u2", 7, None), NaLive::Assistir);
        assert_eq!(de("u2", 7, Some("u2")), NaLive::Assistindo);
        assert_eq!(de("u2", 8, Some("u2")), NaLive::EntrarEAssistir);
    }
}
