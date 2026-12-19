//! As versões do app que este servidor entrega. Ficam numa pasta ao lado do banco: os instaladores e
//! um `versoes.json`, que `saga-central publicar-versao` escreve. A última da lista é a que vale.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::codigos::hexadecimal;
use crate::erro::{Erro, Res};

const LISTA: &str = "versoes.json";

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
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

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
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

/// Como o instalador de cada sistema termina.
const SISTEMAS: [(&str, &str); 3] = [("windows", "exe"), ("mac", "dmg"), ("linux", "AppImage")];
/// De quantas versões os instaladores ficam no disco. Da de antes ainda pode haver alguém baixando.
const NO_DISCO: usize = 2;

/// Põe na lista uma versão cujos instaladores já estão na pasta, e diz para quais sistemas ela saiu.
/// Só daqui em diante ela existe para o app: um envio pela metade não chega a ninguém.
pub fn publicar(pasta: &Path, versao: &str, notas: &[String], em: i64) -> Res<Vec<&'static str>> {
    let recusar = |porque: String| Err(Erro::Interno(porque));
    let Some(numeros) = numeros(versao) else {
        return recusar(format!(
            "\"{versao}\" não é uma versão: diga algo como 1.2.0"
        ));
    };
    if notas.iter().all(|n| n.trim().is_empty()) {
        return recusar("diga o que mudou, numa frase que um amigo entenda".to_owned());
    }
    let mut versoes = todas(pasta)?;
    if let Some(ultima) = versoes.last()
        && self::numeros(&ultima.versao) >= Some(numeros)
    {
        return recusar(format!("a {} já saiu: a próxima é maior", ultima.versao));
    }
    let mut arquivos = BTreeMap::new();
    for (sistema, fim) in SISTEMAS {
        let nome = format!("SAGA-FORCE-{versao}.{fim}");
        if let Ok(bytes) = std::fs::read(pasta.join(&nome)) {
            let tamanho = bytes.len() as u64;
            let sha256 = hexadecimal(&Sha256::digest(&bytes));
            let pronto = Arquivo {
                nome,
                tamanho,
                sha256,
            };
            arquivos.insert(sistema.to_owned(), pronto);
        }
    }
    let saiu: Vec<_> = SISTEMAS
        .iter()
        .map(|(sistema, _)| *sistema)
        .filter(|s| arquivos.contains_key(*s))
        .collect();
    if saiu.is_empty() {
        return recusar(format!(
            "não há instalador da {versao} em {}",
            pasta.display()
        ));
    }
    versoes.push(Versao {
        versao: versao.to_owned(),
        em,
        notas: notas.to_vec(),
        arquivos,
    });
    let velhos = esquecer_os_velhos(&mut versoes);

    // Ao lado e depois por cima: quem perguntar no meio lê a lista de antes, inteira.
    let nova = pasta.join(format!("{LISTA}.nova"));
    let lista =
        serde_json::to_vec_pretty(&versoes).map_err(|e| Erro::Interno(format!("{LISTA}: {e}")))?;
    std::fs::write(&nova, lista)?;
    std::fs::rename(nova, pasta.join(LISTA))?;
    for nome in velhos {
        let _ = std::fs::remove_file(pasta.join(nome));
    }
    Ok(saiu)
}

/// Tira da lista os instaladores que já não vale guardar. A versão fica, com as notas.
fn esquecer_os_velhos(versoes: &mut [Versao]) -> Vec<String> {
    let mut velhos = Vec::new();
    for (sistema, _) in SISTEMAS {
        let com_arquivo = versoes
            .iter_mut()
            .rev()
            .filter(|v| v.arquivos.contains_key(sistema));
        for v in com_arquivo.skip(NO_DISCO) {
            velhos.extend(v.arquivos.remove(sistema).map(|a| a.nome));
        }
    }
    velhos
}

fn numeros(versao: &str) -> Option<[u32; 3]> {
    let partes: Option<Vec<u32>> = versao.split('.').map(|p| p.parse().ok()).collect();
    partes?.try_into().ok()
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
    fn publicar_soma_confere_e_esquece_os_velhos() {
        let p = Pasta::com("publicar", "[]");
        let nota = ["Conserta uma coisa".to_owned()];
        let por = |nome: &str| std::fs::write(p.0.join(nome), "hi").unwrap();
        assert!(publicar(&p.0, "1.0.0", &nota, 1).is_err(), "sem instalador");
        for v in ["1.0.0", "1.1.0", "1.10.0"] {
            por(&format!("SAGA-FORCE-{v}.exe"));
        }
        por("SAGA-FORCE-1.0.0.AppImage");
        assert_eq!(
            publicar(&p.0, "1.0.0", &nota, 1).unwrap(),
            ["windows", "linux"]
        );
        publicar(&p.0, "1.1.0", &nota, 2).unwrap();
        publicar(&p.0, "1.10.0", &nota, 3).unwrap();
        for nao in ["1.10.0", "1.9.0", "1.10", "v2.0.0"] {
            por(&format!("SAGA-FORCE-{nao}.exe"));
            assert!(publicar(&p.0, nao, &nota, 4).is_err(), "{nao}");
        }
        assert!(publicar(&p.0, "2.0.0", &[" ".to_owned()], 4).is_err());

        let windows = ver(&p.0, "windows").unwrap();
        assert_eq!(windows["versao"], "1.10.0");
        assert_eq!(windows["arquivo"]["tamanho"], 2);
        let oi = "8f434346648f6b96df89dda901c5176b10a6d83961dd3c1ac88b59b2dc327aa4";
        assert_eq!(windows["arquivo"]["sha256"], oi);
        assert_eq!(ver(&p.0, "linux").unwrap()["versao"], "1.0.0");
        assert!(!p.0.join("SAGA-FORCE-1.0.0.exe").exists());
        assert!(p.0.join("SAGA-FORCE-1.1.0.exe").exists());
        let lista = todas(&p.0).unwrap();
        assert_eq!(lista.len(), 3);
        assert_eq!((lista[0].notas.len(), lista[0].arquivos.len()), (1, 1));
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
