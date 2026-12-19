//! A versão nova do app: perguntar qual é e baixar, conferindo que chegou inteira.

use crate::{Erro, Servidor};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};

/// Uma internet ruim leva minutos. Uma conexão que morreu calada não pode prender para sempre.
const PRAZO: Duration = Duration::from_secs(30 * 60);

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Nova {
    pub versao: String,
    arquivo: Arquivo,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
struct Arquivo {
    nome: String,
    tamanho: u64,
    sha256: String,
}

impl Servidor {
    /// A última versão para um sistema, ou `None` se ainda não saiu nenhuma.
    pub fn atualizacao(&self, sistema: &str) -> Result<Option<Nova>, Erro> {
        let resposta: serde_json::Value =
            self.pedir("GET", &format!("/atualizacao?sistema={sistema}"), None)?;
        if resposta["versao"].is_null() {
            return Ok(None);
        }
        serde_json::from_value(resposta)
            .map(Some)
            .map_err(|_| Erro::pela_metade())
    }

    pub fn url_da_atualizacao(&self, nova: &Nova) -> String {
        format!("{}/atualizacao/{}", self.base, nova.arquivo.nome)
    }

    /// Baixa para uma pasta que é só disto, e diz onde ficou. O que já estiver lá inteiro não se
    /// baixa de novo, e o que for de outra versão sai.
    pub fn baixar_atualizacao(
        &self,
        nova: &Nova,
        pasta: &Path,
        progresso: impl Fn(f32),
    ) -> Result<PathBuf, Erro> {
        let arquivo = &nova.arquivo;
        let nome = &arquivo.nome;
        // O nome vira caminho no disco: nada de pasta, nem de subir por ela.
        let limpo = |c: char| c.is_ascii_alphanumeric() || "-_.".contains(c);
        if nome.is_empty() || nome.starts_with('.') || !nome.chars().all(limpo) {
            return Err(Erro::pela_metade());
        }
        let destino = pasta.join(nome);
        if File::open(&destino).is_ok_and(|f| confere(f, arquivo, io::sink(), |_| ()).is_ok()) {
            return Ok(destino);
        }
        let no_disco = |e: io::Error| Erro {
            codigo: None,
            texto: format!("Não consegui guardar a versão nova: {e}"),
        };
        if pasta.exists() {
            fs::remove_dir_all(pasta).map_err(no_disco)?;
        }
        fs::create_dir_all(pasta).map_err(no_disco)?;

        let pedido = self.agente.get(self.url_da_atualizacao(nova)).config();
        let pedido = pedido.timeout_recv_body(Some(PRAZO)).build();
        let mut resposta = pedido.call().map_err(|_| Erro::sem_rede())?;
        let codigo = resposta.status().as_u16();
        if codigo != 200 {
            return Err(Erro {
                codigo: Some(codigo),
                texto: format!("O servidor respondeu {codigo}."),
            });
        }
        let parte = destino.with_extension("parte");
        let guarda = File::create(&parte).map_err(no_disco)?;
        confere(resposta.body_mut().as_reader(), arquivo, guarda, progresso).map_err(|e| Erro {
            codigo: None,
            texto: format!("A versão nova não chegou inteira: {e}"),
        })?;
        fs::rename(parte, &destino).map_err(no_disco)?;
        Ok(destino)
    }
}

/// Copia de um lado para o outro, e só aceita se o tamanho e a soma forem os prometidos.
fn confere(
    mut de: impl Read,
    esperado: &Arquivo,
    mut para: impl Write,
    progresso: impl Fn(f32),
) -> io::Result<()> {
    let mut soma = Sha256::new();
    let (mut lidos, mut contados) = (0_u64, 0);
    let mut pedaco = vec![0; 64 * 1024];
    loop {
        let n = de.read(&mut pedaco)?;
        if n == 0 {
            break;
        }
        lidos += n as u64;
        if lidos > esperado.tamanho {
            return Err(io::Error::other("veio mais do que devia"));
        }
        soma.update(&pedaco[..n]);
        para.write_all(&pedaco[..n])?;
        // Um aviso por centésimo basta: a tela não mostra mais que isso.
        let centesimos = lidos * 100 / esperado.tamanho.max(1);
        if centesimos != contados {
            contados = centesimos;
            progresso(centesimos as f32 / 100.);
        }
    }
    para.flush()?;
    let soma: String = soma.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if lidos != esperado.tamanho || !soma.eq_ignore_ascii_case(&esperado.sha256) {
        return Err(io::Error::other("a soma não confere"));
    }
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::{cell::RefCell, net::TcpListener, thread};

    const OI: &str = "8f434346648f6b96df89dda901c5176b10a6d83961dd3c1ac88b59b2dc327aa4";

    fn arquivo(nome: &str, tamanho: u64) -> Arquivo {
        Arquivo {
            nome: nome.into(),
            tamanho,
            sha256: OI.into(),
        }
    }

    #[test]
    fn so_aceita_o_que_foi_prometido() {
        let vezes = RefCell::new(Vec::new());
        let certo = arquivo("a", 2);
        confere(&b"hi"[..], &certo, io::sink(), |q| {
            vezes.borrow_mut().push(q)
        })
        .unwrap();
        assert_eq!(*vezes.borrow(), [1.]);
        for torto in [&b"ho"[..], b"h", b"hii", b""] {
            assert!(confere(torto, &certo, io::sink(), |_| ()).is_err());
        }
    }

    /// Um servidor de uma resposta só, na própria máquina.
    fn que_responde(corpo: &'static [u8], vezes: usize) -> (Servidor, thread::JoinHandle<()>) {
        let porta = TcpListener::bind("127.0.0.1:0").unwrap();
        let onde = format!("http://{}", porta.local_addr().unwrap());
        let atende = thread::spawn(move || {
            for _ in 0..vezes {
                let (mut quem, _) = porta.accept().unwrap();
                let mut pedido = [0; 2048];
                let _ = quem.read(&mut pedido).unwrap();
                let cabeca = format!(
                    "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                    corpo.len()
                );
                quem.write_all(cabeca.as_bytes()).unwrap();
                quem.write_all(corpo).unwrap();
            }
        });
        (Servidor::novo(&onde), atende)
    }

    #[test]
    fn baixa_uma_vez_so_e_tira_a_versao_velha() {
        let pasta = std::env::temp_dir().join(format!("saga-nova-{}", std::process::id()));
        fs::create_dir_all(&pasta).unwrap();
        fs::write(pasta.join("velha.exe"), "velha").unwrap();
        let (servidor, atende) = que_responde(b"hi", 1);
        let nova = Nova {
            versao: "1.0.1".into(),
            arquivo: arquivo("nova-1.0.1.exe", 2),
        };
        let onde = servidor.baixar_atualizacao(&nova, &pasta, |_| ()).unwrap();
        assert_eq!(fs::read(&onde).unwrap(), b"hi");
        assert_eq!(pasta.read_dir().unwrap().count(), 1);
        atende.join().unwrap();
        // O servidor já não responde, e não precisa: o arquivo está aqui.
        let de_novo = servidor.baixar_atualizacao(&nova, &pasta, |_| ()).unwrap();
        assert_eq!(de_novo, onde);

        let (servidor, atende) = que_responde(b"ho", 1);
        fs::write(&onde, "mexido").unwrap();
        assert!(servidor.baixar_atualizacao(&nova, &pasta, |_| ()).is_err());
        assert!(!onde.exists(), "o que não confere não fica com o nome bom");
        atende.join().unwrap();
        fs::remove_dir_all(pasta).unwrap();
    }

    #[test]
    fn nome_com_caminho_nao_vira_arquivo() {
        let servidor = Servidor::novo("http://127.0.0.1:1");
        for nome in [
            "../fora.exe",
            "a/b.exe",
            "a\\b.exe",
            ".escondido",
            "",
            "C:x",
        ] {
            let nova = Nova {
                versao: "1.0.1".into(),
                arquivo: arquivo(nome, 2),
            };
            let pasta = std::env::temp_dir().join("saga-que-nao-nasce");
            assert!(servidor.baixar_atualizacao(&nova, &pasta, |_| ()).is_err());
            assert!(!pasta.exists(), "{nome}");
        }
    }
}
