//! O que a Saga lembra neste computador: até onde se leu, que sala estava aberta, os volumes.

use nucleo::{
    flutuante::Pouso,
    jogo::{AjustesDoJogo, Visto},
    qualidade::Qualidade,
    salas::Leituras,
    sobreposta::{ATALHO, Lugar},
    som::{AjustesDoMicrofone, Volumes},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ajustes {
    /// Quem entrou por último, para o campo já vir preenchido.
    pub apelido: String,
    /// Já viu a introdução do FORCE neste computador.
    pub apresentado: bool,
    /// Já soube que o X só esconde a janela, e onde o app fica.
    pub sabe_da_bandeja: bool,
    /// O estado que a pessoa escolheu: online, ausente ou ocupado.
    pub status: String,
    /// Por conta, para duas pessoas no mesmo computador não dividirem as leituras.
    contas: BTreeMap<i64, DaConta>,
    /// O volume de cada um, pela identidade. Quem não está aqui fica em 100%.
    pub volumes: BTreeMap<String, f32>,
    pub volumes_da_live: BTreeMap<String, f32>,
    /// A lista de pessoas ao lado da call. Escondida, sobra espaço para as câmeras e a live.
    pub gente_na_call: bool,
    /// Onde a live flutua sobre o chat.
    pub pouso_da_live: Pouso,
    /// A live cobre o quadro inteiro, cortando as bordas.
    pub preencher_a_live: bool,
    /// A última qualidade em que transmiti, e se o som do computador ficou de fora.
    pub qualidade: Option<Qualidade>,
    pub live_sem_som: bool,
    /// O que eu ouço do soundboard e do bot de música.
    pub volume_dos_sons: f32,
    pub volume_da_musica: f32,
    pub microfone: AjustesDoMicrofone,
    /// Vazias seguem o sistema.
    pub saida: Option<String>,
    pub camera: Option<String>,
    /// Onde ficou a janela da live por cima do jogo, e o atalho que a destrava.
    pub lugar_da_live: Option<Lugar>,
    pub atalho_da_live: String,
    pub jogo: AjustesDoJogo,
    pub jogos_vistos: Vec<Visto>,
    /// O ícone que já subiu de cada jogo fora do Steam: o nome do arquivo no servidor.
    pub icones_de_jogos: BTreeMap<String, String>,
}

impl Default for Ajustes {
    fn default() -> Self {
        Self {
            apelido: String::new(),
            apresentado: false,
            sabe_da_bandeja: false,
            status: "online".into(),
            contas: BTreeMap::new(),
            volumes: BTreeMap::new(),
            volumes_da_live: BTreeMap::new(),
            gente_na_call: false,
            pouso_da_live: Pouso::default(),
            preencher_a_live: false,
            qualidade: None,
            live_sem_som: false,
            volume_dos_sons: 1.,
            volume_da_musica: 0.5,
            microfone: AjustesDoMicrofone::default(),
            saida: None,
            camera: None,
            lugar_da_live: None,
            atalho_da_live: ATALHO.into(),
            jogo: AjustesDoJogo::default(),
            jogos_vistos: Vec::new(),
            icones_de_jogos: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DaConta {
    pub servidor: Option<i64>,
    pub lidas: Leituras,
    pub lidas_de_conversa: Leituras,
    /// A última sala de texto aberta em cada servidor.
    pub ultima_sala: BTreeMap<i64, i64>,
    pub categorias_fechadas: BTreeSet<i64>,
}

impl Ajustes {
    /// Um arquivo estragado não impede ninguém de entrar: recomeça do zero.
    pub fn ler(caminho: &PathBuf) -> Self {
        std::fs::read(caminho)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn gravar(&self, caminho: &PathBuf) -> std::io::Result<()> {
        if let Some(pasta) = caminho.parent() {
            std::fs::create_dir_all(pasta)?;
        }
        // Escreve ao lado e troca: desligar no meio não deixa metade do arquivo.
        let parte = caminho.with_extension("parte");
        std::fs::write(&parte, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(parte, caminho)
    }

    /// Os volumes, do jeito que a call os quer.
    pub fn volumes_da_call(&self) -> Volumes {
        Volumes {
            pessoas: self.volumes.clone(),
            lives: self.volumes_da_live.clone(),
            soundboard: self.volume_dos_sons,
            musica: self.volume_da_musica,
        }
    }

    pub fn da_conta(&self, conta: i64) -> Option<&DaConta> {
        self.contas.get(&conta)
    }

    pub fn da_conta_mut(&mut self, conta: i64) -> &mut DaConta {
        self.contas.entry(conta).or_default()
    }
}

/// O nome do arquivo, dentro da pasta do app.
pub const ARQUIVO: &str = "ajustes.json";

/// A pasta do app, onde cada sistema espera que ela esteja.
pub fn pasta() -> Option<PathBuf> {
    let nome = if cfg!(target_os = "linux") {
        "saga-force"
    } else {
        "SAGA FORCE"
    };
    Some(dos_aplicativos()?.join(nome))
}

/// Onde os aplicativos guardam os ajustes de quem usa. Uma variável vazia é como se não existisse, e é o
/// que o Linux manda: lida ao pé da letra, a pasta seria a de onde o app foi aberto.
pub fn dos_aplicativos() -> Option<PathBuf> {
    let var = |nome| {
        std::env::var_os(nome)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    if cfg!(windows) {
        var("APPDATA")
    } else if cfg!(target_os = "macos") {
        Some(var("HOME")?.join("Library/Application Support"))
    } else {
        var("XDG_CONFIG_HOME").or_else(|| Some(var("HOME")?.join(".config")))
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn vai_e_volta_do_disco() {
        let pasta = std::env::temp_dir().join(format!("saga-force-ajustes-{}", std::process::id()));
        let caminho = pasta.join("ajustes.json");
        assert_eq!(Ajustes::ler(&caminho), Ajustes::default());
        let mut ajustes = Ajustes::default();
        ajustes.da_conta_mut(7).lidas.insert(3, 120);
        ajustes.volumes.insert("u9".into(), 0.4);
        ajustes.gravar(&caminho).unwrap();
        assert_eq!(Ajustes::ler(&caminho), ajustes);
        std::fs::write(&caminho, "{ pela metade").unwrap();
        assert_eq!(Ajustes::ler(&caminho), Ajustes::default());
        std::fs::remove_dir_all(pasta).unwrap();
    }
}
