//! Os sons que avisam: alguém entrou, alguém saiu, começou uma live, chegou mensagem.

use call::{Estado, Situacao};
use som::{Saida, Som};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

/// O mesmo som duas vezes seguidas é ruído: três pessoas entrando juntas são um toque só.
const INTERVALO: Duration = Duration::from_millis(400);
/// Quem sai e volta à minha live não toca a campainha de novo tão cedo.
const PLATEIA_DE_NOVO: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Aviso {
    Entrou,
    Saiu,
    /// Alguém começou a transmitir.
    Live,
    /// Eu entrei numa live, ou saí dela.
    LiveEntrou,
    LiveSaiu,
    MicLigou,
    MicMutou,
    Mensagem,
    /// Alguém começou a assistir à minha live.
    Plateia,
}

impl Aviso {
    fn arquivo(self) -> &'static [u8] {
        match self {
            Self::Entrou => include_bytes!("../assets/sons/entrou.ogg"),
            Self::Saiu => include_bytes!("../assets/sons/saiu.ogg"),
            Self::Live => include_bytes!("../assets/sons/live.ogg"),
            Self::LiveEntrou => include_bytes!("../assets/sons/live-entrou.ogg"),
            Self::LiveSaiu => include_bytes!("../assets/sons/live-saiu.ogg"),
            Self::MicLigou => include_bytes!("../assets/sons/mic-ligou.ogg"),
            Self::MicMutou => include_bytes!("../assets/sons/mic-mutou.ogg"),
            Self::Mensagem => include_bytes!("../assets/sons/mensagem.ogg"),
            Self::Plateia => include_bytes!("../assets/sons/plateia.ogg"),
        }
    }

    /// O que é dirigido a você toca mais alto que o movimento da sala.
    fn volume(self) -> f32 {
        match self {
            Self::Mensagem | Self::Plateia => 0.9,
            Self::Entrou => 0.8,
            _ => 0.45,
        }
    }
}

pub struct Sons {
    saida: Saida,
    prontos: HashMap<Aviso, Option<Som>>,
    tocou: HashMap<Aviso, Instant>,
    /// Quando cada pessoa foi anunciada na minha plateia.
    plateia: HashMap<String, Instant>,
}

impl Sons {
    pub fn novos(saida: Saida) -> Self {
        Self {
            saida,
            prontos: HashMap::new(),
            tocou: HashMap::new(),
            plateia: HashMap::new(),
        }
    }

    pub fn saida(&self) -> &Saida {
        &self.saida
    }

    pub fn tocar(&mut self, aviso: Aviso) {
        let agora = Instant::now();
        let antes = self.tocou.insert(aviso, agora);
        if antes.is_some_and(|antes| agora - antes < INTERVALO) {
            return;
        }
        let pronto = self.prontos.entry(aviso);
        let som = pronto.or_insert_with(|| Som::de_arquivo(aviso.arquivo().to_vec()).ok());
        if let Some(som) = som {
            self.saida.tocar(som, aviso.volume());
        }
    }

    /// Toca o que a mudança da call pede. Sem fone, nada.
    pub fn na_call(&mut self, antes: &Estado, agora: &Estado) {
        let chegou = self.chegou_na_plateia(antes, agora, Instant::now());
        if agora.surdo {
            return;
        }
        for aviso in o_que_toca(antes, agora) {
            self.tocar(aviso);
        }
        if chegou {
            self.tocar(Aviso::Plateia);
        }
    }

    fn chegou_na_plateia(&mut self, antes: &Estado, agora: &Estado, hora: Instant) -> bool {
        let plateia = |e: &Estado| -> Vec<String> {
            let eu = e.pessoas.iter().find(|p| p.eu && p.transmitindo);
            let Some(eu) = eu else { return Vec::new() };
            e.pessoas
                .iter()
                .filter(|p| !p.eu && p.assistindo.as_ref() == Some(&eu.identidade))
                .map(|p| p.identidade.clone())
                .collect()
        };
        let la = plateia(antes);
        let mut toca = false;
        for quem in plateia(agora) {
            if la.contains(&quem) {
                continue;
            }
            let anunciada = self.plateia.insert(quem, hora);
            toca |= anunciada.is_none_or(|antes| hora - antes >= PLATEIA_DE_NOVO);
        }
        toca
    }
}

/// O que se ouve quando a call passa de um estado ao outro.
fn o_que_toca(antes: &Estado, agora: &Estado) -> Vec<Aviso> {
    let na_sala = |e: &Estado| matches!(e.situacao, Situacao::Dentro | Situacao::Voltando);
    match (na_sala(antes), na_sala(agora)) {
        (false, true) => return vec![Aviso::Entrou],
        // A queda não toca: ela costuma voltar sozinha.
        (true, false) if !agora.caiu => return vec![Aviso::Saiu],
        (true, true) => {}
        _ => return Vec::new(),
    }
    let mut toca = Vec::new();
    let tinha = |id: &str| antes.pessoas.iter().find(|p| p.identidade == id);
    let tem = |id: &str| agora.pessoas.iter().any(|p| p.identidade == id);
    if agora.pessoas.iter().any(|p| tinha(&p.identidade).is_none()) {
        toca.push(Aviso::Entrou);
    }
    if antes.pessoas.iter().any(|p| !tem(&p.identidade)) {
        toca.push(Aviso::Saiu);
    }
    let comecou = |p: &&call::Pessoa| {
        p.transmitindo && tinha(&p.identidade).is_some_and(|antes| !antes.transmitindo)
    };
    if agora.pessoas.iter().any(|p| comecou(&p)) {
        toca.push(Aviso::Live);
    }
    if agora.assistindo != antes.assistindo {
        toca.push(if agora.assistindo.is_some() {
            Aviso::LiveEntrou
        } else {
            Aviso::LiveSaiu
        });
    }
    if agora.microfone != antes.microfone {
        toca.push(if agora.microfone {
            Aviso::MicLigou
        } else {
            Aviso::MicMutou
        });
    }
    toca
}

#[cfg(test)]
mod testes {
    use super::*;
    use call::Pessoa;

    fn pessoa(id: &str) -> Pessoa {
        Pessoa {
            identidade: id.into(),
            eu: id == "eu",
            ..Default::default()
        }
    }

    fn call(quem: &[&str]) -> Estado {
        Estado {
            situacao: Situacao::Dentro,
            microfone: true,
            pessoas: quem.iter().map(|id| pessoa(id)).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn entrar_numa_sala_cheia_e_um_toque_so() {
        let fora = Estado::default();
        assert_eq!(o_que_toca(&fora, &call(&["eu", "a", "b"])), [Aviso::Entrou]);
        assert_eq!(o_que_toca(&call(&["eu", "a"]), &fora), [Aviso::Saiu]);
        let caiu = Estado {
            caiu: true,
            ..Default::default()
        };
        assert!(o_que_toca(&call(&["eu", "a"]), &caiu).is_empty());
    }

    #[test]
    fn quem_chega_sai_transmite_e_se_muta() {
        let (so_eu, dois) = (call(&["eu"]), call(&["eu", "a"]));
        assert_eq!(o_que_toca(&so_eu, &dois), [Aviso::Entrou]);
        assert_eq!(o_que_toca(&dois, &so_eu), [Aviso::Saiu]);
        assert!(o_que_toca(&dois, &dois).is_empty());

        let mut no_ar = dois.clone();
        no_ar.pessoas[1].transmitindo = true;
        assert_eq!(o_que_toca(&dois, &no_ar), [Aviso::Live]);
        // Quem já chegou transmitindo é só alguém chegando.
        assert_eq!(o_que_toca(&so_eu, &no_ar), [Aviso::Entrou]);

        let mut mudo = no_ar.clone();
        mudo.microfone = false;
        mudo.assistindo = Some("a".into());
        assert_eq!(
            o_que_toca(&no_ar, &mudo),
            [Aviso::LiveEntrou, Aviso::MicMutou]
        );
        assert_eq!(
            o_que_toca(&mudo, &no_ar),
            [Aviso::LiveSaiu, Aviso::MicLigou]
        );
    }

    #[test]
    fn a_plateia_toca_uma_vez_por_pessoa_e_por_minuto() {
        let mut sons = Sons::novos(Saida::muda());
        let mut sozinho = call(&["eu", "a"]);
        sozinho.pessoas[0].transmitindo = true;
        let mut com_plateia = sozinho.clone();
        com_plateia.pessoas[1].assistindo = Some("eu".into());
        let comeco = Instant::now();
        assert!(sons.chegou_na_plateia(&sozinho, &com_plateia, comeco));
        assert!(!sons.chegou_na_plateia(&com_plateia, &com_plateia, comeco));
        let logo = comeco + Duration::from_secs(20);
        assert!(!sons.chegou_na_plateia(&sozinho, &com_plateia, logo));
        let depois = comeco + Duration::from_secs(90);
        assert!(sons.chegou_na_plateia(&sozinho, &com_plateia, depois));
    }

    #[test]
    fn todo_aviso_tem_um_som_que_abre() {
        use Aviso::*;
        for aviso in [
            Entrou, Saiu, Live, LiveEntrou, LiveSaiu, MicLigou, MicMutou, Mensagem, Plateia,
        ] {
            let som = Som::de_arquivo(aviso.arquivo().to_vec()).unwrap();
            let dura = som.duracao();
            assert!(
                dura > Duration::from_millis(40) && dura < Duration::from_secs(4),
                "{aviso:?} dura {dura:?}"
            );
        }
    }
}
