//! As versões do app que este servidor entrega. Ficam numa pasta ao lado do banco: os instaladores e
//! um `versoes.json`, que o `ferramentas/publicar-app.sh` escreve. A última da lista é a que vale.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::{Value, json};

use crate::erro::{Erro, Res};

const LISTA: &str = "versoes.json";

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Versao {
    pub versao: String,
    /// Quando saiu, em milissegundos.
    pub em: i64,
    /// O que mudou, uma frase por linha, como vai para a sala das notas.
    #[serde(default)]
    pub notas: Vec<String>,
    /// Por sistema: `windows`, `mac` e `linux`.
    #[serde(default)]
    pub arquivos: BTreeMap<String, Arquivo>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Arquivo {
    pub nome: String,
    pub tamanho: u64,
    pub sha256: String,
}

/// Da mais velha para a mais nova. Sem a lista, nenhuma saiu ainda.
pub fn todas(pasta: &Path) -> Res<Vec<Versao>> {
    let texto = match std::fs::read(pasta.join(LISTA)) {
        Ok(texto) => texto,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    serde_json::from_slice(&texto).map_err(|e| Erro::Interno(format!("{LISTA}: {e}")))
}

/// A que vale para um sistema: a última que tem arquivo para ele.
fn para<'a>(versoes: &'a [Versao], sistema: &str) -> Option<(&'a Versao, &'a Arquivo)> {
    versoes
        .iter()
        .rev()
        .find_map(|v| Some((v, v.arquivos.get(sistema)?)))
}

/// O que o app pergunta ao abrir e de tempos em tempos.
pub fn ver(pasta: &Path, sistema: &str) -> Res<Value> {
    let versoes = todas(pasta)?;
    Ok(match para(&versoes, sistema) {
        Some((v, a)) => json!({
            "versao": v.versao,
            "arquivo": { "nome": a.nome, "tamanho": a.tamanho, "sha256": a.sha256 },
        }),
        None => json!({ "versao": null }),
    })
}

/// Onde está um instalador da lista. Só os dela saem daqui: é o que impede `/atualizacao/../dados`.
pub fn instalador(pasta: &Path, nome: &str) -> Option<PathBuf> {
    let versoes = todas(pasta).ok()?;
    let mut arquivos = versoes.iter().flat_map(|v| v.arquivos.values());
    arquivos
        .any(|a| a.nome == nome && !nome.contains(['/', '\\']))
        .then(|| pasta.join(nome))
}

/// O instalador que serve a quem abriu o endereço de baixar num navegador.
pub fn para_o_navegador(pasta: &Path, navegador: &str) -> Option<String> {
    let sistema = if navegador.contains("Windows") {
        "windows"
    } else if navegador.contains("Mac OS X") && !navegador.contains("iPhone") {
        "mac"
    } else if navegador.contains("Linux") && !navegador.contains("Android") {
        "linux"
    } else {
        return None;
    };
    Some(para(&todas(pasta).ok()?, sistema)?.1.nome.clone())
}

#[cfg(test)]
mod testes {
    use super::*;

    struct Pasta(PathBuf);

    impl Pasta {
        fn com(nome: &str, lista: &str) -> Self {
            let pasta =
                std::env::temp_dir().join(format!("saga-versoes-{nome}-{}", std::process::id()));
            std::fs::create_dir_all(&pasta).unwrap();
            std::fs::write(pasta.join(LISTA), lista).unwrap();
            Self(pasta)
        }
    }

    impl Drop for Pasta {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const DUAS: &str = r#"[
        {"versao":"1.0.0","em":1,"notas":["Chegou"],"arquivos":{
            "windows":{"nome":"SAGA-FORCE-1.0.0.exe","tamanho":3,"sha256":"aa"},
            "linux":{"nome":"SAGA-FORCE-1.0.0.AppImage","tamanho":4,"sha256":"bb"}}},
        {"versao":"1.0.1","em":2,"arquivos":{
            "windows":{"nome":"SAGA-FORCE-1.0.1.exe","tamanho":5,"sha256":"cc"},
            "mac":{"nome":"../cantinho.db","tamanho":5,"sha256":"cc"}}}]"#;

    #[test]
    fn vale_a_ultima_de_cada_sistema() {
        let p = Pasta::com("ultima", DUAS);
        assert_eq!(ver(&p.0, "windows").unwrap()["versao"], "1.0.1");
        let linux = ver(&p.0, "linux").unwrap();
        assert_eq!(linux["versao"], "1.0.0");
        assert_eq!(linux["arquivo"]["nome"], "SAGA-FORCE-1.0.0.AppImage");
        assert!(ver(&p.0, "bsd").unwrap()["versao"].is_null());
    }

    #[test]
    fn so_entrega_o_que_esta_na_lista() {
        let p = Pasta::com("lista", DUAS);
        let velho = instalador(&p.0, "SAGA-FORCE-1.0.0.exe").unwrap();
        assert_eq!(velho, p.0.join("SAGA-FORCE-1.0.0.exe"));
        for nao in ["versoes.json", "../cantinho.db", "", "SAGA-FORCE-9.exe"] {
            assert_eq!(instalador(&p.0, nao), None, "{nao}");
        }
    }

    #[test]
    fn o_navegador_recebe_o_do_sistema_dele() {
        let p = Pasta::com("navegador", DUAS);
        let de = |navegador| para_o_navegador(&p.0, navegador);
        let windows = "Mozilla/5.0 (Windows NT 10.0; Win64; x64)";
        assert_eq!(de(windows).as_deref(), Some("SAGA-FORCE-1.0.1.exe"));
        let linux = "Mozilla/5.0 (X11; Linux x86_64)";
        assert_eq!(de(linux).as_deref(), Some("SAGA-FORCE-1.0.0.AppImage"));
        for celular in [
            "Mozilla/5.0 (Linux; Android 15)",
            "Mozilla/5.0 (iPhone; CPU iPhone OS 19_0 like Mac OS X)",
        ] {
            assert_eq!(de(celular), None);
        }
    }

    #[test]
    fn sem_lista_nada_saiu_e_lista_torta_e_erro() {
        let p = Pasta::com("torta", "[{");
        assert!(todas(&p.0).is_err());
        assert!(todas(&p.0.join("nao-existe")).unwrap().is_empty());
    }
}
