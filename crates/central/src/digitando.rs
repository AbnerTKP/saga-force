//! Quem está digitando. Só na memória, e cada aviso vale sete segundos: quem fechou o app no meio de
//! uma frase não digita para sempre.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::Serialize;
use unicode_normalization::UnicodeNormalization;

const VALIDADE: i64 = 7_000;

/// Sala e conversa numeram cada uma do seu jeito, e os números se repetem.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lugar {
    Sala(i64),
    Conversa(i64),
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Digitando {
    pub id: i64,
    pub nome: String,
}

/// Em cada lugar, quem avisou, com que nome e até quando vale.
type Avisos = HashMap<Lugar, HashMap<i64, (String, i64)>>;

#[derive(Debug, Default)]
pub struct Registro(Mutex<Avisos>);

impl Registro {
    fn todos(&self) -> MutexGuard<'_, Avisos> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn avisar(&self, lugar: Lugar, usuario: i64, nome: &str, agora: i64) {
        self.todos()
            .entry(lugar)
            .or_default()
            .insert(usuario, (nome.to_owned(), agora + VALIDADE));
    }

    pub fn parou(&self, lugar: Lugar, usuario: i64) {
        if let Some(aqui) = self.todos().get_mut(&lugar) {
            aqui.remove(&usuario);
        }
    }

    /// Em ordem de nome, sem quem pergunta.
    pub fn quem_esta(&self, lugar: Lugar, exceto: i64, agora: i64) -> Vec<Digitando> {
        let mut todos = self.todos();
        let Some(aqui) = todos.get_mut(&lugar) else {
            return Vec::new();
        };
        aqui.retain(|_, (_, ate)| *ate > agora);
        if aqui.is_empty() {
            todos.remove(&lugar);
            return Vec::new();
        }
        let mut quem: Vec<Digitando> = aqui
            .iter()
            .filter(|(id, _)| **id != exceto)
            .map(|(id, (nome, _))| Digitando {
                id: *id,
                nome: nome.clone(),
            })
            .collect();
        quem.sort_by(|a, b| em_ordem(&a.nome, &b.nome).then(a.id.cmp(&b.id)));
        quem
    }
}

/// Alfabética de gente: "Ágata" antes de "Bruno", sem ligar para maiúscula nem acento.
fn em_ordem(a: &str, b: &str) -> Ordering {
    let chave = |nome: &str| -> Vec<(u8, char)> {
        nome.nfd()
            .filter(|c| !unicode_normalization::char::is_combining_mark(*c))
            .flat_map(char::to_lowercase)
            .map(|c| match c {
                c if c.is_numeric() => (1, c),
                c if c.is_alphabetic() => (2, c),
                c => (0, c),
            })
            .collect()
    };
    chave(a).cmp(&chave(b)).then_with(|| a.cmp(b))
}

#[cfg(test)]
mod testes {
    use super::*;

    const SALA: Lugar = Lugar::Sala(3);

    fn nomes(registro: &Registro, lugar: Lugar, exceto: i64, agora: i64) -> Vec<String> {
        registro
            .quem_esta(lugar, exceto, agora)
            .into_iter()
            .map(|d| d.nome)
            .collect()
    }

    #[test]
    fn o_aviso_vence_sozinho_e_some_ao_parar() {
        let r = Registro::default();
        r.avisar(SALA, 1, "Ana", 0);
        r.avisar(SALA, 2, "Bruno", 5_000);
        assert_eq!(nomes(&r, SALA, 0, 6_999), ["Ana", "Bruno"]);
        assert_eq!(nomes(&r, SALA, 0, 7_000), ["Bruno"]);
        r.parou(SALA, 2);
        assert!(nomes(&r, SALA, 0, 7_001).is_empty());
        assert!(
            r.todos().is_empty(),
            "lugar sem ninguém não fica na memória"
        );
    }

    #[test]
    fn quem_pergunta_nao_se_ve_e_conversa_nao_se_mistura_com_sala() {
        let r = Registro::default();
        r.avisar(SALA, 1, "Ana", 0);
        assert!(nomes(&r, SALA, 1, 1).is_empty());
        assert!(nomes(&r, Lugar::Conversa(3), 0, 1).is_empty());
    }

    #[test]
    fn a_ordem_e_a_do_portugues() {
        let r = Registro::default();
        for (id, nome) in [
            (1, "zeca"),
            (2, "Ágata"),
            (3, "bruno"),
            (4, "Átila"),
            (5, "7belo"),
        ] {
            r.avisar(SALA, id, nome, 0);
        }
        assert_eq!(
            nomes(&r, SALA, 0, 1),
            ["7belo", "Ágata", "Átila", "bruno", "zeca"]
        );
    }
}
