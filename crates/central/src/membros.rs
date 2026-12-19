//! A pessoa num servidor: o cargo, o nome exibido, o castigo e o banimento.

use serde_json::{Value, json};

use crate::banco::Db;
use crate::cargos;
use crate::contas::{Conta, chave_do_apelido, letra_ou_numero};
use crate::enquadramento;
use crate::erro::{Res, recusa};
use crate::js;
use crate::permissoes::{self, Patente, Quem, pode_agir, pode_dar_cargo};
use crate::plataforma;
use crate::presenca::{Atividades, status_de_verdade};
use crate::relogio::{MINUTO, agora};
use crate::repositorios::membros::{self as tabela, CargoDado, Linha};
use crate::repositorios::{cargos as tabela_de_cargos, servidores as tabela_de_servidores};

/// O nível de quem criou o servidor, com qualquer cargo e até sem nenhum.
const ACIMA_DE_TODOS: i64 = 1000;

#[derive(Debug, Clone)]
pub struct Membro {
    pub id: i64,
    pub apelido: String,
    pub nome: String,
    pub foto: Option<String>,
    pub banner: Option<String>,
    pub enquadramento: Option<String>,
    pub turbo: bool,
    pub dono_da_saga: bool,
    pub status: Option<String>,
    pub visto_em: Option<i64>,
    pub id_exibido: Option<String>,
    pub cargo: Option<Patente>,
    pub banido_em: Option<i64>,
    pub banido_por: Option<String>,
    pub castigo_ate: Option<f64>,
    pub entrou_em: Option<i64>,
}

impl Membro {
    pub fn quem(&self) -> Quem<'_> {
        Quem {
            id: self.id,
            cargo: self.cargo.as_ref(),
        }
    }

    pub fn pode(&self, permissao: &str) -> bool {
        permissoes::tem(self.cargo.as_ref(), permissao)
    }

    /// A pessoa como o app a desenha.
    pub fn ver(&self, atividades: &Atividades) -> Value {
        let agora = agora();
        json!({
            "id": self.id,
            "apelido": self.apelido,
            "nome": self.nome,
            "cargo": self.cargo,
            "cargoNome": self.cargo.as_ref().and_then(|c| c.nome.as_deref()).unwrap_or("Sem cargo"),
            "foto": self.foto,
            "banner": self.banner,
            "enquadramento": enquadramento::ler(self.enquadramento.as_deref()),
            "turbo": self.turbo,
            "donoDaSaga": self.dono_da_saga,
            "status": status_de_verdade(self.status.as_deref(), self.visto_em, agora),
            "atividade": atividades.de(self.id, self.visto_em, agora),
            "idExibido": self.id_exibido,
            "banido": self.banido_em.is_some(),
            "banidoPor": self.banido_por,
            "banidoEm": self.banido_em,
            "castigoAte": self.castigo_ate.map(js::num),
            "entrouEm": self.entrou_em,
        })
    }
}

impl From<Linha> for Membro {
    fn from(l: Linha) -> Self {
        let do_cargo = l.cargo.map(|c| Patente {
            id: Some(c.id),
            nome: c.nome,
            cor: c.cor,
            nivel: c.nivel,
            dono: false,
            permissoes: serde_json::from_str(&c.permissoes).unwrap_or_default(),
        });
        let cargo = if l.criou_o_servidor {
            let base = do_cargo.unwrap_or(Patente {
                id: None,
                nome: None,
                cor: None,
                nivel: 0,
                dono: true,
                permissoes: Vec::new(),
            });
            Some(Patente {
                nivel: ACIMA_DE_TODOS,
                dono: true,
                ..base
            })
        } else {
            do_cargo
        };
        Membro {
            id: l.id,
            apelido: l.apelido,
            nome: l.nome,
            foto: l.foto,
            banner: l.banner,
            enquadramento: l.enquadramento,
            turbo: l.turbo,
            dono_da_saga: l.dono_da_saga,
            status: l.status,
            visto_em: l.visto_em,
            id_exibido: l.id_exibido,
            cargo,
            banido_em: l.banido_em.filter(|em| *em != 0),
            banido_por: l.banido_por,
            castigo_ate: l.silenciado_ate.map(|n| n.0),
            entrou_em: l.entrou_em,
        }
    }
}

pub fn buscar(db: &Db, servidor: i64, usuario: i64) -> Res<Option<Membro>> {
    Ok(tabela::buscar(db, servidor, usuario)?.map(Membro::from))
}

pub fn listar(db: &Db, servidor: i64) -> Res<Vec<Membro>> {
    Ok(tabela::listar(db, servidor)?
        .into_iter()
        .map(Membro::from)
        .collect())
}

fn de_volta(db: &Db, servidor: i64, usuario: i64) -> Res<Membro> {
    buscar(db, servidor, usuario)?
        .ok_or_else(|| recusa(404, "Essa pessoa não faz parte do servidor."))
}

/// Põe a conta no servidor, se ainda não está. O primeiro a chegar num servidor sem dono fica sendo
/// o dono; havendo um apelido escolhido no ambiente, só ele.
pub fn garantir(db: &Db, servidor: i64, conta: &Conta, dono: Option<&str>) -> Res<Membro> {
    if let Some(ja) = buscar(db, servidor, conta.id)? {
        return Ok(ja);
    }
    let sem_dono = tabela_de_servidores::quem_criou(db, servidor)?.is_none();
    let eh_o_dono = sem_dono && dono.is_none_or(|d| chave_do_apelido(d) == conta.apelido_chave);
    let cargo = if eh_o_dono {
        tabela_de_servidores::definir_quem_criou(db, servidor, conta.id)?;
        tabela_de_cargos::o_mais_alto(db, servidor)?
    } else {
        tabela_de_cargos::o_mais_baixo(db, servidor)?
    };
    tabela::inserir(db, servidor, conta.id, ou_nenhum(cargo), agora())?;
    de_volta(db, servidor, conta.id)
}

/// Servidor sem cargo nenhum ainda aceita gente: entra sem cargo, no nível de membro.
pub fn ou_nenhum(cargo: Option<CargoDado>) -> CargoDado {
    cargo.unwrap_or(CargoDado {
        id: None,
        nivel: 10,
    })
}

/// Por que a pessoa não pode entrar em call nem escrever agora. Nada quer dizer que pode.
pub fn impedimento(membro: Option<&Membro>, agora: i64) -> Option<String> {
    let Some(membro) = membro else {
        return Some("Você não faz parte deste servidor.".to_owned());
    };
    if membro.banido_em.is_some() {
        return Some("Você foi banido deste servidor.".to_owned());
    }
    let falta = membro.castigo_ate.unwrap_or(0.0) - agora as f64;
    if falta <= 0.0 {
        return None;
    }
    let minutos = (falta / MINUTO as f64).ceil() as i64;
    let s = if minutos > 1 { "s" } else { "" };
    Some(format!(
        "Você está de castigo por mais {minutos} minuto{s}."
    ))
}

/// Vazio volta ao apelido.
pub fn mudar_nome_exibido(
    db: &Db,
    servidor: i64,
    usuario: i64,
    nome: Option<&Value>,
) -> Res<Membro> {
    let limpo = js::limpo(nome);
    if !limpo.is_empty() && !js::letras_numa_linha(&limpo, 2, 32) {
        return Err(recusa(400, "O nome precisa ter de 2 a 32 caracteres."));
    }
    let novo = (!limpo.is_empty()).then_some(limpo.as_str());
    tabela::mudar_nome_exibido(db, servidor, usuario, novo)?;
    de_volta(db, servidor, usuario)
}

/// Curto, porque fica antes do nome e não pode roubar a linha.
fn id_exibido_valido(id: &str) -> bool {
    (1..=8).contains(&id.chars().count())
        && id
            .chars()
            .all(|c| letra_ou_numero(c) || matches!(c, '.' | '_' | '#' | '-'))
}

pub fn definir_id_exibido(
    db: &Db,
    servidor: i64,
    quem: i64,
    alvo: i64,
    id: Option<&Value>,
) -> Res<Membro> {
    if !plataforma::eh_dono_da_saga(db, quem)? {
        return Err(recusa(403, "O identificador é do dono da Saga."));
    }
    let alvo = de_volta(db, servidor, alvo)?;
    let limpo = js::limpo(id);
    if !limpo.is_empty() && !id_exibido_valido(&limpo) {
        return Err(recusa(
            400,
            "O identificador precisa ter de 1 a 8 caracteres, sem espaços.",
        ));
    }
    let novo = (!limpo.is_empty()).then_some(limpo.as_str());
    tabela::definir_id_exibido(db, servidor, alvo.id, novo)?;
    de_volta(db, servidor, alvo.id)
}

/// Quem age e sobre quem, já conferidos.
#[derive(Debug)]
pub struct Dupla {
    pub quem: Membro,
    pub alvo: Membro,
}

pub fn exigir_permissao(db: &Db, servidor: i64, quem: i64, acao: &str, alvo: i64) -> Res<Dupla> {
    let quem = buscar(db, servidor, quem)?;
    let alvo = buscar(db, servidor, alvo)?;
    pode_agir(
        quem.as_ref().map(Membro::quem),
        acao,
        alvo.as_ref().map(Membro::quem),
    )
    .map_err(|motivo| recusa(403, motivo))?;
    match (quem, alvo) {
        (Some(quem), Some(alvo)) => Ok(Dupla { quem, alvo }),
        _ => Err(recusa(403, "usuário não encontrado")),
    }
}

pub fn banir(db: &Db, servidor: i64, quem: i64, alvo: i64) -> Res<Membro> {
    let d = exigir_permissao(db, servidor, quem, "banir", alvo)?;
    tabela::banir(db, servidor, d.alvo.id, agora(), &d.quem.apelido)?;
    de_volta(db, servidor, d.alvo.id)
}

pub fn desbanir(db: &Db, servidor: i64, quem: i64, alvo: i64) -> Res<Membro> {
    let d = exigir_permissao(db, servidor, quem, "banir", alvo)?;
    tabela::desbanir(db, servidor, d.alvo.id)?;
    de_volta(db, servidor, d.alvo.id)
}

/// De um minuto a um dia, o que quer que se peça.
pub fn dar_timeout(
    db: &Db,
    servidor: i64,
    quem: i64,
    alvo: i64,
    minutos: Option<&Value>,
) -> Res<Membro> {
    let d = exigir_permissao(db, servidor, quem, "timeout", alvo)?;
    let minutos = js::numero(minutos);
    let minutos = if minutos.is_nan() { 1.0 } else { minutos }.clamp(1.0, 60.0 * 24.0);
    let ate = agora() + (minutos * MINUTO as f64).round() as i64;
    tabela::silenciar_ate(db, servidor, d.alvo.id, Some(ate))?;
    de_volta(db, servidor, d.alvo.id)
}

pub fn tirar_timeout(db: &Db, servidor: i64, quem: i64, alvo: i64) -> Res<Membro> {
    let d = exigir_permissao(db, servidor, quem, "timeout", alvo)?;
    tabela::silenciar_ate(db, servidor, d.alvo.id, None)?;
    de_volta(db, servidor, d.alvo.id)
}

pub fn expulsar(db: &Db, servidor: i64, quem: i64, alvo: i64) -> Res<()> {
    let d = exigir_permissao(db, servidor, quem, "expulsar", alvo)?;
    tabela::apagar(db, servidor, d.alvo.id)?;
    Ok(())
}

pub fn definir_cargo(db: &Db, servidor: i64, quem: i64, alvo: i64, cargo: i64) -> Res<Membro> {
    let quem = buscar(db, servidor, quem)?;
    let alvo = buscar(db, servidor, alvo)?;
    let novo = cargos::buscar(db, servidor, cargo)?;
    pode_dar_cargo(
        quem.as_ref().map(Membro::quem),
        alvo.as_ref().map(Membro::quem),
        novo.as_ref().map(|c| c.nivel),
    )
    .map_err(|motivo| recusa(403, motivo))?;
    let (Some(alvo), Some(novo)) = (alvo, novo) else {
        return Err(recusa(403, "cargo inválido"));
    };
    let dado = CargoDado {
        id: Some(novo.id),
        nivel: novo.nivel,
    };
    tabela::definir_cargo(db, servidor, alvo.id, dado)?;
    de_volta(db, servidor, alvo.id)
}
