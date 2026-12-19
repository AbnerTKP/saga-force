//! O que se recebe e o que se ouve na call. A mesma regra da Saga (`audivel.ts`).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Som {
    Microfone,
    Soundboard,
    Musica,
    Tela,
}

/// Se a faixa deve chegar até aqui. O som da tela só vem de quem se escolheu assistir: com duas
/// pessoas transmitindo, ouvir as duas juntas é uma sopa em que não se entende nenhuma.
pub fn recebe_som(som: Som, dono: &str, assistindo: Option<&str>) -> bool {
    match som {
        // O soundboard e o bot de música são de todos na call.
        Som::Microfone | Som::Soundboard | Som::Musica => true,
        Som::Tela => recebe_tela(dono, assistindo),
    }
}

/// Se a imagem da tela deve chegar até aqui. Sem ninguém escolhido, nenhuma vem.
pub fn recebe_tela(dono: &str, assistindo: Option<&str>) -> bool {
    assistindo == Some(dono)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn voz_e_som_avulso_chegam_sempre() {
        for som in [Som::Microfone, Som::Soundboard, Som::Musica] {
            assert!(recebe_som(som, "u1", None));
            assert!(recebe_som(som, "u1", Some("u2")));
        }
    }

    #[test]
    fn a_tela_so_chega_de_quem_se_escolheu() {
        assert!(recebe_som(Som::Tela, "u1", Some("u1")));
        assert!(recebe_tela("u1", Some("u1")));
        for assistindo in [None, Some("u2")] {
            assert!(!recebe_som(Som::Tela, "u1", assistindo));
            assert!(!recebe_tela("u1", assistindo));
        }
    }
}
