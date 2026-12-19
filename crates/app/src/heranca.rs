//! O que a Saga deixou neste computador e passa para cá na primeira abertura: quem estava dentro, os
//! volumes, o microfone, até onde se leu. Nada dela é mexido.

use crate::ajustes::Ajustes;
use nucleo::{guardado, jogo::AjustesDoJogo, qualidade::Qualidade, som::Supressao};
use serde::de::DeserializeOwned;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

pub struct Heranca(BTreeMap<String, String>);

/// A pasta de dados da Saga, onde o Electron a põe em cada sistema.
pub fn pasta_da_saga() -> Option<PathBuf> {
    let var = |nome| std::env::var_os(nome).map(PathBuf::from);
    if cfg!(windows) {
        Some(var("APPDATA")?.join("Saga"))
    } else if cfg!(target_os = "macos") {
        Some(var("HOME")?.join("Library/Application Support/Saga"))
    } else {
        let base = var("XDG_CONFIG_HOME").or_else(|| Some(var("HOME")?.join(".config")))?;
        Some(base.join("Saga"))
    }
}

impl Heranca {
    /// `None` quando a Saga nunca foi aberta aqui.
    pub fn procurar(pasta: &Path) -> Option<Self> {
        let arquivos: Vec<(String, Vec<u8>)> = pasta
            .join("Local Storage/leveldb")
            .read_dir()
            .ok()?
            .flatten()
            .filter_map(|arquivo| {
                let nome = arquivo.file_name().into_string().ok()?;
                let interessa = [".log", ".ldb", ".sst"].iter().any(|f| nome.ends_with(f));
                let bytes = interessa.then(|| std::fs::read(arquivo.path()))?;
                Some((nome, bytes.ok()?))
            })
            .collect();
        let guardado = guardado::ler(arquivos.iter().map(|(n, b)| (n.as_str(), b.as_slice())));
        let mut da_saga = BTreeMap::new();
        for (chave, valor) in guardado {
            if let Some(nome) = chave.strip_prefix("cantinho.") {
                da_saga.insert(nome.to_owned(), valor);
            }
        }
        (!da_saga.is_empty()).then_some(Self(da_saga))
    }

    fn texto(&self, nome: &str) -> Option<&str> {
        let valor = self.0.get(nome).map(|v| v.trim());
        valor.filter(|v| !v.is_empty())
    }

    fn json<T: DeserializeOwned>(&self, nome: &str) -> Option<T> {
        serde_json::from_str(self.texto(nome)?).ok()
    }

    /// Cada item que servir. Um torto não leva os outros junto.
    fn mapa<T: DeserializeOwned>(&self, nome: &str) -> BTreeMap<String, T> {
        let itens: serde_json::Map<String, serde_json::Value> = self.json(nome).unwrap_or_default();
        itens
            .into_iter()
            .filter_map(|(k, v)| Some((k, serde_json::from_value(v).ok()?)))
            .collect()
    }

    pub fn sessao(&self) -> Option<&str> {
        self.texto("sessao")
    }

    pub fn apelido(&self) -> Option<&str> {
        self.texto("apelido")
    }

    /// Os ajustes da Saga, escritos como os daqui. O microfone escolhido não vem: ela o conhece por
    /// um código que só vale no Chromium.
    pub fn ajustes(&self, conta: i64) -> Ajustes {
        let volume = |v: f32| v.clamp(0., 2.);
        let volumes = |nome| {
            let todos = self.mapa::<f32>(nome).into_iter();
            todos.map(|(quem, v)| (quem, volume(v))).collect()
        };
        let mut a = Ajustes::default();
        a.volumes = volumes("volumes");
        a.volumes_da_live = volumes("volumesDaTela");
        if let Some(pouso) = self.json("minilive") {
            a.pouso_da_live = pouso;
        }
        a.gente_na_call = self.texto("pessoasNaCall") == Some("1");
        a.preencher_a_live = self.texto("preencherDaLive") == Some("1");
        a.qualidade = self.texto("qualidade").and_then(|q| match q {
            "720p30" => Some(Qualidade::P720Q30),
            "1080p30" => Some(Qualidade::P1080Q30),
            "720p60" => Some(Qualidade::P720Q60),
            "1080p60" => Some(Qualidade::P1080Q60),
            _ => None,
        });
        a.icones_de_jogos = self.mapa("iconesDosJogos");
        if let Some(v) = self.json("volumeSoundboard") {
            a.volume_dos_sons = volume(v);
        }
        if let Some(v) = self.json("volumeMusica") {
            a.volume_da_musica = volume(v);
        }
        if let Some(status) = self.texto("status") {
            a.status = status.to_owned();
        }

        let microfone = self.mapa::<serde_json::Value>("microfone");
        if let Some(corte) = microfone.get("corte").and_then(serde_json::Value::as_f64) {
            a.microfone.corte = (corte as f32).clamp(-100., 0.);
        }
        let supressao = microfone.get("supressao").cloned();
        if let Some(s) = supressao.and_then(|v| serde_json::from_value::<Supressao>(v).ok()) {
            a.microfone.supressao = s;
        }

        let atividade = self.mapa::<serde_json::Value>("atividade");
        let de = |nome: &str| atividade.get(nome).cloned();
        let padrao = AjustesDoJogo::default();
        a.jogo = AjustesDoJogo {
            mostrar: de("mostrar").and_then(|v| v.as_bool()).unwrap_or(true),
            escondidos: de("escondidos")
                .and_then(|v| serde_json::from_value(v).ok())
                .unwrap_or(padrao.escondidos),
            meus: de("meus")
                .and_then(|v| serde_json::from_value(v).ok())
                .unwrap_or(padrao.meus),
        };

        let leituras = |nome| {
            let todas = self.mapa::<i64>(nome).into_iter();
            todas
                .filter_map(|(lugar, ate)| Some((lugar.parse().ok()?, ate)))
                .filter(|(lugar, ate)| *lugar > 0 && *ate > 0)
                .collect()
        };
        let (lidas, de_conversa) = (leituras("leituras"), leituras("leiturasConversas"));
        let da_conta = a.da_conta_mut(conta);
        da_conta.servidor = self.json("servidor");
        da_conta.lidas = lidas;
        da_conta.lidas_de_conversa = de_conversa;
        for (onde, sala) in self.mapa::<i64>("ultimaSala") {
            // "conta:servidor", porque duas pessoas podiam dividir o computador.
            let Some((dona, servidor)) = onde.split_once(':') else {
                continue;
            };
            if let (Ok(dona), Ok(servidor)) = (dona.parse(), servidor.parse()) {
                a.da_conta_mut(dona).ultima_sala.insert(servidor, sala);
            }
        }
        a
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn de(itens: &[(&str, &str)]) -> Heranca {
        Heranca(
            itens
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect(),
        )
    }

    #[test]
    fn os_ajustes_da_saga_viram_os_daqui() {
        let h = de(&[
            ("sessao", "abc"),
            ("servidor", "1"),
            ("status", "ocupado"),
            ("leituras", r#"{"3":120,"7":45,"x":9,"8":"torto"}"#),
            ("leiturasConversas", r#"{"9":12}"#),
            ("ultimaSala", r#"{"4:1":7,"5:1":8}"#),
            ("volumes", r#"{"u9":0.4,"u8":9}"#),
            ("volumeMusica", "0.25"),
            ("qualidade", "1080p60"),
            (
                "microfone",
                r#"{"supressao":"padrao","corte":-42,"auto":true}"#,
            ),
            (
                "atividade",
                r#"{"mostrar":false,"escondidos":["steam:730"],"meus":[{"exe":"jogo.exe","nome":"Meu Jogo","janela":"x"}]}"#,
            ),
        ]);
        assert_eq!(h.sessao(), Some("abc"));
        let mut a = h.ajustes(4);
        assert_eq!((a.volumes["u9"], a.volumes["u8"]), (0.4, 2.));
        assert_eq!((a.volume_da_musica, a.volume_dos_sons), (0.25, 1.));
        assert_eq!(a.qualidade, Some(Qualidade::P1080Q60));
        assert_eq!(a.status, "ocupado");
        assert_eq!(a.microfone.supressao, Supressao::Padrao);
        assert_eq!(a.microfone.corte, -42.);
        assert!(!a.jogo.mostrar && a.jogo.escondidos.contains("steam:730"));
        assert_eq!(a.jogo.meus[0].nome, "Meu Jogo");
        let eu = a.da_conta_mut(4).clone();
        assert_eq!(eu.lidas, BTreeMap::from([(3, 120), (7, 45)]));
        assert_eq!(eu.lidas_de_conversa, BTreeMap::from([(9, 12)]));
        assert_eq!((eu.servidor, eu.ultima_sala[&1]), (Some(1), 7));
        assert_eq!(a.da_conta_mut(5).ultima_sala[&1], 8);
    }

    #[test]
    fn lixo_vira_o_padrao() {
        let torta = de(&[
            ("sessao", "  "),
            ("volumes", "[1,2]"),
            ("volumeMusica", "alto"),
            ("microfone", "{"),
            ("atividade", r#"{"meus":"x"}"#),
            ("qualidade", "4k"),
        ]);
        assert_eq!(torta.sessao(), None);
        let mut esperado = Ajustes::default();
        esperado.da_conta_mut(4);
        assert_eq!(torta.ajustes(4), esperado);
    }

    #[test]
    fn le_a_pasta_da_saga_e_nao_acha_nada_onde_nao_ha() {
        let pasta = std::env::temp_dir().join(format!("saga-force-heranca-{}", std::process::id()));
        assert!(Heranca::procurar(&pasta).is_none());
        let leveldb = pasta.join("Local Storage/leveldb");
        std::fs::create_dir_all(&leveldb).unwrap();
        assert!(Heranca::procurar(&pasta).is_none());
        let daqui = Path::new(env!("CARGO_MANIFEST_DIR")).join("../nucleo/testes/guardado");
        for nome in ["000005.ldb", "000008.ldb"] {
            std::fs::copy(daqui.join(nome), leveldb.join(nome)).unwrap();
        }
        let h = Heranca::procurar(&pasta).unwrap();
        assert_eq!(h.sessao(), Some("token-de-mentira-fedcba9876543210"));
        assert_eq!(h.apelido(), Some("Zé"));
        assert_eq!(h.ajustes(4).volume_da_musica, 0.3);
        std::fs::remove_dir_all(pasta).unwrap();
    }
}
