//! O que o LiveKit sabe de quem está numa call, traduzido para a barra.
//!
//! O LiveKit de verdade responde no JSON do protobuf: `num_participants`, fonte pelo nome e número
//! grande como texto. A biblioteca do Node aceitava isso e também a forma curta, e aqui é igual.

use std::collections::HashMap;

use serde_json::{Value, json};

use crate::js;

const ATRIBUTO_SURDO: &str = "surdo";
const ATRIBUTO_ASSISTINDO: &str = "assistindo";
const ATRIBUTO_TOCA_MUSICA: &str = "tocaMusica";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fonte {
    Camera,
    Microfone,
    Tela,
    Outra,
}

#[derive(Debug, Clone)]
pub struct Faixa {
    pub sid: String,
    pub fonte: Fonte,
    pub muda: bool,
}

#[derive(Debug, Clone)]
pub struct Participante {
    pub identidade: String,
    pub nome: String,
    pub faixas: Vec<Faixa>,
    surdo: bool,
    assistindo: Option<String>,
    pub toca_musica: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SalaViva {
    pub nome: String,
    /// Atrasa segundos em relação a quem entrou de verdade: serve para somar, nunca para decidir.
    pub contagem: i64,
}

fn campo<'a>(valor: &'a Value, curto: &str, com_traco: &str) -> Option<&'a Value> {
    valor.get(curto).or_else(|| valor.get(com_traco))
}

fn texto(valor: &Value, chave: &str) -> String {
    js::texto(valor.get(chave))
}

impl SalaViva {
    pub fn ler(r: &Value) -> Self {
        let contagem = js::numero(campo(r, "numParticipants", "num_participants"));
        SalaViva {
            nome: texto(r, "name"),
            contagem: js::inteiro(contagem),
        }
    }
}

impl Faixa {
    fn ler(t: &Value) -> Self {
        let fonte = match t.get("source") {
            Some(Value::String(nome)) => match nome.as_str() {
                "CAMERA" => Fonte::Camera,
                "MICROPHONE" => Fonte::Microfone,
                "SCREEN_SHARE" => Fonte::Tela,
                _ => Fonte::Outra,
            },
            numero => match js::id(numero) {
                1 => Fonte::Camera,
                2 => Fonte::Microfone,
                3 => Fonte::Tela,
                _ => Fonte::Outra,
            },
        };
        Faixa {
            sid: texto(t, "sid"),
            fonte,
            muda: js::verdade(t.get("muted")),
        }
    }
}

impl Participante {
    pub fn ler(p: &Value) -> Self {
        let atributo = |chave: &str| {
            p.get("attributes")
                .and_then(|a| a.get(chave))
                .and_then(Value::as_str)
                .filter(|v| !v.is_empty())
        };
        let faixas = p.get("tracks").and_then(Value::as_array);
        Participante {
            identidade: texto(p, "identity"),
            nome: texto(p, "name"),
            faixas: faixas.into_iter().flatten().map(Faixa::ler).collect(),
            surdo: atributo(ATRIBUTO_SURDO) == Some("1"),
            assistindo: atributo(ATRIBUTO_ASSISTINDO).map(str::to_owned),
            toca_musica: atributo(ATRIBUTO_TOCA_MUSICA) == Some("1"),
        }
    }

    pub fn ver(&self) -> Value {
        let ligada = |fonte| self.faixas.iter().any(|t| t.fonte == fonte && !t.muda);
        let nome = if self.nome.is_empty() {
            &self.identidade
        } else {
            &self.nome
        };
        json!({
            "identity": self.identidade,
            "name": nome,
            "camera": ligada(Fonte::Camera),
            "screen": ligada(Fonte::Tela),
            // Sem microfone publicado também é mudo: ninguém ouve.
            "muted": !ligada(Fonte::Microfone),
            "surdo": self.surdo,
            "assistindo": self.assistindo,
            "tocaMusica": self.toca_musica,
        })
    }

    pub fn microfones(&self) -> impl Iterator<Item = &Faixa> {
        self.faixas.iter().filter(|t| t.fonte == Fonte::Microfone)
    }

    pub fn usuario(&self) -> i64 {
        js::id_do_texto(Some(self.identidade.trim_start_matches('u')))
    }
}

/// A identidade na call é o id da conta: entrar de dois lugares derruba o primeiro.
pub fn identidade(usuario: i64) -> String {
    format!("u{usuario}")
}

/// O id, e não o nome: renomear a sala não pode derrubar a call.
pub fn sala_no_livekit(sala: i64) -> String {
    format!("sala-{sala}")
}

fn sala_do_livekit(nome: &str) -> Option<i64> {
    let numero = nome.strip_prefix("sala-")?;
    let canonico = !numero.starts_with('0') && numero.bytes().all(|b| b.is_ascii_digit());
    numero.parse().ok().filter(|_| canonico)
}

pub fn em_call_por_sala(vivas: &[SalaViva]) -> HashMap<i64, i64> {
    vivas
        .iter()
        .filter_map(|r| Some((sala_do_livekit(&r.nome)?, r.contagem)))
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn as_duas_formas_do_livekit_dizem_a_mesma_coisa() {
        let curta = Participante::ler(&json!({
            "identity": "u7", "name": "Ana", "attributes": {"tocaMusica": "1", "assistindo": "u3"},
            "tracks": [{"sid": "TR_1", "source": 2}, {"sid": "TR_2", "source": 3, "muted": true}],
        }));
        let comprida = Participante::ler(&json!({
            "identity": "u7", "name": "Ana", "attributes": {"tocaMusica": "1", "assistindo": "u3"},
            "tracks": [{"sid": "TR_1", "source": "MICROPHONE", "muted": false},
                       {"sid": "TR_2", "source": "SCREEN_SHARE", "muted": true}],
        }));
        assert_eq!(curta.ver(), comprida.ver());
        assert_eq!(
            curta.ver(),
            json!({"identity": "u7", "name": "Ana", "camera": false, "screen": false, "muted": false,
                   "surdo": false, "assistindo": "u3", "tocaMusica": true})
        );
        assert_eq!(curta.usuario(), 7);
        assert_eq!(curta.microfones().count(), 1);
        assert_eq!(
            SalaViva::ler(&json!({"name": "sala-3", "num_participants": 4})),
            SalaViva::ler(&json!({"name": "sala-3", "numParticipants": "4"}))
        );
    }

    #[test]
    fn sem_microfone_e_sem_nome() {
        let p = Participante::ler(&json!({"identity": "u9"}));
        assert_eq!(p.ver()["muted"], true);
        assert_eq!(p.ver()["name"], "u9");
        assert_eq!(p.ver()["assistindo"], Value::Null);
    }

    #[test]
    fn so_conta_sala_da_saga() {
        let vivas = ["sala-3", "sala-03", "sala-x", "outra", "sala-"].map(|nome| SalaViva {
            nome: nome.to_owned(),
            contagem: 2,
        });
        assert_eq!(em_call_por_sala(&vivas), HashMap::from([(3, 2)]));
    }
}
