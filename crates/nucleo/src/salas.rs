//! Abrir, entrar, arrastar e lembrar das salas.

use crate::protocolo::Sala;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Clique {
    /// Mostra a sala no meio da tela.
    pub abrir: bool,
    /// Entra na voz.
    pub entrar: bool,
}

/// Clicar numa sala de voz lendo um chat entra na call sem tirar o chat da frente; clicar de novo
/// nela abre o palco.
pub fn ao_clicar(clicada: &Sala, lendo: Option<&Sala>, na_voz: Option<i64>) -> Clique {
    if !clicada.de_voz() || na_voz == Some(clicada.id) {
        return Clique {
            abrir: true,
            entrar: false,
        };
    }
    Clique {
        abrir: lendo.is_none_or(Sala::de_voz),
        entrar: true,
    }
}

/// Uma sala e a categoria em que ela está: é assim que a ordem viaja para o servidor.
pub type Posicao = (i64, Option<i64>);

/// A ordem das salas depois de soltar `id` antes da sala de número `indice` daquela categoria.
pub fn mover(
    salas: &[Posicao],
    grupos: &[Option<i64>],
    id: i64,
    destino: Option<i64>,
    indice: usize,
) -> Vec<Posicao> {
    let Some(&(_, origem)) = salas.iter().find(|s| s.0 == id) else {
        return salas.to_vec();
    };
    let mut ordem = grupos.to_vec();
    for g in salas.iter().map(|s| s.1).chain([destino]) {
        if !ordem.contains(&g) {
            ordem.push(g);
        }
    }
    let mut nova = Vec::with_capacity(salas.len());
    for g in ordem {
        let mut daqui: Vec<i64> = salas.iter().filter(|s| s.1 == g).map(|s| s.0).collect();
        let estava = daqui.iter().position(|&s| s == id);
        daqui.retain(|&s| s != id);
        if g == destino {
            // Saindo do mesmo grupo, tudo que vinha depois dela andou uma casa.
            let andou = origem == destino && estava.is_some_and(|i| indice > i);
            daqui.insert((indice - usize::from(andou)).min(daqui.len()), id);
        }
        nova.extend(daqui.into_iter().map(|s| (s, g)));
    }
    nova
}

/// Até onde se leu em cada lugar: `sala → id da última mensagem`.
pub type Leituras = BTreeMap<i64, i64>;

/// Como as leituras viajam para o servidor: `3:120,8:97`.
pub fn para_parametro(lidas: &Leituras) -> String {
    lidas
        .iter()
        .filter(|(s, m)| **s > 0 && **m > 0)
        .map(|(s, m)| format!("{s}:{m}"))
        .collect::<Vec<_>>()
        .join(",")
}

/// Anota a leitura; devolve se mudou alguma coisa.
pub fn marcar_lido(lidas: &mut Leituras, lugar: i64, mensagem: i64) -> bool {
    if lugar <= 0 || mensagem <= lidas.get(&lugar).copied().unwrap_or(0) {
        return false;
    }
    lidas.insert(lugar, mensagem);
    true
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn entrar_na_voz_nao_tira_o_chat_da_frente() {
        let sala = |id, tipo: &str| Sala {
            id,
            tipo: tipo.into(),
            ..Default::default()
        };
        let (texto, voz, outra) = (sala(1, "texto"), sala(2, "voz"), sala(3, "voz"));
        let c = |abrir, entrar| Clique { abrir, entrar };
        assert_eq!(ao_clicar(&texto, Some(&voz), Some(2)), c(true, false));
        assert_eq!(ao_clicar(&voz, Some(&texto), None), c(false, true));
        assert_eq!(ao_clicar(&voz, Some(&texto), Some(2)), c(true, false));
        assert_eq!(ao_clicar(&voz, None, None), c(true, true));
        assert_eq!(ao_clicar(&outra, Some(&voz), Some(2)), c(true, true));
    }

    #[test]
    fn arrastar_dentro_e_entre_categorias() {
        const J: Option<i64> = Some(9);
        let salas = [(1, None), (2, None), (3, J), (4, J)];
        let m = |id, destino, i| mover(&salas, &[None, J], id, destino, i);
        assert_eq!(m(1, None, 2), [(2, None), (1, None), (3, J), (4, J)]);
        assert_eq!(m(1, None, 0), salas);
        assert_eq!(m(1, J, 1), [(2, None), (3, J), (1, J), (4, J)]);
        assert_eq!(m(4, None, 99), [(1, None), (2, None), (4, None), (3, J)]);
        assert_eq!(m(77, None, 0), salas);
    }

    #[test]
    fn a_leitura_so_anda_para_a_frente() {
        let mut l = Leituras::new();
        assert!(marcar_lido(&mut l, 3, 10));
        assert!(!marcar_lido(&mut l, 3, 9));
        assert!(!marcar_lido(&mut l, 0, 9));
        assert!(marcar_lido(&mut l, 1, 5));
        assert_eq!(para_parametro(&l), "1:5,3:10");
    }
}
