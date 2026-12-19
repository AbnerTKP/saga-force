//! Lê o `localStorage` que a Saga deixou no computador, para ninguém entrar de novo nem refazer os
//! ajustes. É o formato do LevelDB, que o Chromium usa: um registro do que se escreveu (`.log`) e
//! tabelas ordenadas (`.ldb`). Só se lê: abrir com uma biblioteca de LevelDB escreveria na pasta da
//! Saga.

use std::collections::{BTreeMap, HashMap};

/// O valor de cada chave com o número da escrita. Sem valor, foi apagada.
type Escritas = HashMap<Vec<u8>, (u64, Option<Vec<u8>>)>;

/// De onde o Electron abre a tela da Saga.
const ORIGEM: &[u8] = b"_file://\0";

/// O que a Saga guardou, a partir dos arquivos da pasta: o nome e o conteúdo de cada um. Arquivo
/// estragado conta até onde dá para ler.
pub fn ler<'a>(
    arquivos: impl IntoIterator<Item = (&'a str, &'a [u8])>,
) -> BTreeMap<String, String> {
    let mut escritas = Escritas::new();
    for (nome, bytes) in arquivos {
        match nome.rsplit_once('.').map(|(_, fim)| fim) {
            Some("log") => do_registro(bytes, &mut escritas),
            Some("ldb" | "sst") => {
                let _ = da_tabela(bytes, &mut escritas);
            }
            _ => {}
        }
    }
    escritas
        .iter()
        .filter_map(|(chave, (_, valor))| {
            let chave = texto(chave.strip_prefix(ORIGEM)?)?;
            Some((chave, texto(valor.as_deref()?)?))
        })
        .collect()
}

/// O primeiro byte diz como o texto está escrito: 1 é um byte por letra, 0 é UTF-16.
fn texto(bytes: &[u8]) -> Option<String> {
    let (jeito, resto) = bytes.split_first()?;
    match jeito {
        1 => Some(resto.iter().map(|&b| char::from(b)).collect()),
        0 => {
            let (pares, sobra) = resto.as_chunks::<2>();
            let letras: Vec<u16> = pares.iter().map(|p| u16::from_le_bytes(*p)).collect();
            sobra.is_empty().then(|| String::from_utf16(&letras).ok())?
        }
        _ => None,
    }
}

fn anotar(escritas: &mut Escritas, chave: &[u8], numero: u64, valor: Option<&[u8]>) {
    let nova = (numero, valor.map(<[u8]>::to_vec));
    let atual = escritas.entry(chave.to_vec()).or_default();
    if numero >= atual.0 {
        *atual = nova;
    }
}

/// Vai andando por um pedaço de bytes. Passar do fim é `None`, e não um pânico.
struct Leitor<'a>(&'a [u8]);

impl<'a> Leitor<'a> {
    fn bytes(&mut self, n: usize) -> Option<&'a [u8]> {
        let (lido, resto) = self.0.split_at_checked(n)?;
        self.0 = resto;
        Some(lido)
    }

    fn fixo<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.bytes(N)?.try_into().ok()
    }

    /// Sete bits por byte, do menos para o mais importante.
    fn numero(&mut self) -> Option<usize> {
        let mut valor = 0_u64;
        for casa in (0..64).step_by(7) {
            let [byte] = self.fixo()?;
            valor |= u64::from(byte & 0x7f) << casa;
            if byte < 0x80 {
                return valor.try_into().ok();
            }
        }
        None
    }

    fn com_tamanho(&mut self) -> Option<&'a [u8]> {
        let n = self.numero()?;
        self.bytes(n)
    }
}

/// O registro vem em blocos de 32 KB, e uma escrita grande se reparte entre eles.
fn do_registro(bytes: &[u8], escritas: &mut Escritas) {
    const BLOCO: usize = 32 * 1024;
    const CABECALHO: usize = 7;
    let mut inteira = Vec::new();
    for bloco in bytes.chunks(BLOCO) {
        let mut leitor = Leitor(bloco);
        while leitor.0.len() >= CABECALHO {
            let Some([_, _, _, _, baixo, alto, tipo]) = leitor.fixo() else {
                break;
            };
            let tamanho = usize::from(u16::from_le_bytes([baixo, alto]));
            let Some(pedaco) = leitor.bytes(tamanho) else {
                // Desligou no meio da escrita: o que veio antes vale.
                return;
            };
            match tipo {
                1 => {
                    inteira.clear();
                    let _ = do_lote(pedaco, escritas);
                }
                2 => inteira = pedaco.to_vec(),
                3 => inteira.extend_from_slice(pedaco),
                4 => {
                    inteira.extend_from_slice(pedaco);
                    let _ = do_lote(&inteira, escritas);
                    inteira.clear();
                }
                _ => break,
            }
        }
    }
}

fn do_lote(bytes: &[u8], escritas: &mut Escritas) -> Option<()> {
    let mut leitor = Leitor(bytes);
    let primeira = u64::from_le_bytes(leitor.fixo()?);
    let quantas = u32::from_le_bytes(leitor.fixo()?);
    for i in 0..quantas {
        let [tipo] = leitor.fixo()?;
        let chave = leitor.com_tamanho()?;
        let valor = match tipo {
            0 => None,
            _ => Some(leitor.com_tamanho()?),
        };
        anotar(escritas, chave, primeira + u64::from(i), valor);
    }
    Some(())
}

/// No fim da tabela está onde fica o índice, e o índice diz onde fica cada bloco.
fn da_tabela(bytes: &[u8], escritas: &mut Escritas) -> Option<()> {
    const RODAPE: usize = 48;
    const MARCA: u64 = 0xdb47_7524_8b80_fb57;
    let rodape = bytes.get(bytes.len().checked_sub(RODAPE)?..)?;
    let (onde, marca) = rodape.split_at(RODAPE - 8);
    if u64::from_le_bytes(marca.try_into().ok()?) != MARCA {
        return None;
    }
    let mut leitor = Leitor(onde);
    let _metadados = (leitor.numero()?, leitor.numero()?);
    let indice = bloco(bytes, &mut leitor)?;
    for (_, valor) in entradas(&indice)? {
        let Some(dados) = bloco(bytes, &mut Leitor(&valor)) else {
            continue;
        };
        for (chave, valor) in entradas(&dados).into_iter().flatten() {
            // Nos últimos oito bytes da chave vão o número da escrita e se é valor ou apagamento.
            let Some((chave, fim)) = chave.split_last_chunk::<8>() else {
                continue;
            };
            let fim = u64::from_le_bytes(*fim);
            let valor = (fim & 0xff != 0).then_some(valor.as_slice());
            anotar(escritas, chave, fim >> 8, valor);
        }
    }
    Some(())
}

/// Depois do conteúdo vem um byte que diz se ele está comprimido.
fn bloco(tabela: &[u8], onde: &mut Leitor) -> Option<Vec<u8>> {
    let (comeco, tamanho) = (onde.numero()?, onde.numero()?);
    let fim = comeco.checked_add(tamanho)?;
    let conteudo = tabela.get(comeco..fim)?;
    match tabela.get(fim)? {
        0 => Some(conteudo.to_vec()),
        1 => snap::raw::Decoder::new().decompress_vec(conteudo).ok(),
        _ => None,
    }
}

/// Cada chave diz só em que difere da anterior.
fn entradas(bloco: &[u8]) -> Option<Vec<(Vec<u8>, Vec<u8>)>> {
    let (resto, recomecos) = bloco.split_last_chunk::<4>()?;
    let recomecos = usize::try_from(u32::from_le_bytes(*recomecos)).ok()?;
    let fim = resto.len().checked_sub(recomecos.checked_mul(4)?)?;
    let mut leitor = Leitor(&resto[..fim]);
    let (mut chave, mut todas) = (Vec::new(), Vec::new());
    while !leitor.0.is_empty() {
        let (igual, novo, valor) = (leitor.numero()?, leitor.numero()?, leitor.numero()?);
        if igual > chave.len() {
            return None;
        }
        chave.truncate(igual);
        chave.extend_from_slice(leitor.bytes(novo)?);
        todas.push((chave.clone(), leitor.bytes(valor)?.to_vec()));
    }
    Some(todas)
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Escritas por um Chromium de verdade, com dados inventados: a primeira tabela é da primeira
    /// abertura, a segunda muda o volume da música e apaga o status.
    const PRIMEIRA: &[u8] = include_bytes!("../testes/guardado/000005.ldb");
    const SEGUNDA: &[u8] = include_bytes!("../testes/guardado/000008.ldb");

    #[test]
    fn le_o_que_a_saga_guardou() {
        let guardado = ler([
            ("000005.ldb", PRIMEIRA),
            ("LOCK", b""),
            ("CURRENT", b"MANIFEST"),
        ]);
        let tem = |chave: &str| guardado.get(chave).map(String::as_str);
        assert_eq!(
            tem("cantinho.sessao"),
            Some("token-de-mentira-fedcba9876543210")
        );
        assert_eq!(tem("cantinho.apelido"), Some("Zé"));
        assert_eq!(tem("cantinho.status"), Some("ausente"));
        assert_eq!(tem("cantinho.volumes"), Some(r#"{"u9":0.4}"#));
        assert!(tem("cantinho.atividade").unwrap().contains("Meu Jogo ★"));
    }

    #[test]
    fn vale_a_ultima_escrita_venha_em_que_ordem_vier() {
        for arquivos in [
            [("5.ldb", PRIMEIRA), ("8.ldb", SEGUNDA)],
            [("8.ldb", SEGUNDA), ("5.ldb", PRIMEIRA)],
        ] {
            let guardado = ler(arquivos);
            assert_eq!(guardado["cantinho.volumeMusica"], "0.3");
            assert!(!guardado.contains_key("cantinho.status"));
            assert_eq!(guardado["cantinho.servidor"], "1");
            assert!(guardado["outra.399"].ends_with("repetido 399"));
        }
    }

    fn registro(lote: &[u8]) -> Vec<u8> {
        let mut saida = Vec::new();
        let mut resto = lote;
        let mut primeiro = true;
        loop {
            let cabe = 32 * 1024 - saida.len() % (32 * 1024);
            if cabe < 7 {
                saida.resize(saida.len() + cabe, 0);
                continue;
            }
            let (agora, depois) = resto.split_at(resto.len().min(cabe - 7));
            let tipo = match (primeiro, depois.is_empty()) {
                (true, true) => 1,
                (true, false) => 2,
                (false, false) => 3,
                (false, true) => 4,
            };
            saida.extend([0; 4]);
            saida.extend((agora.len() as u16).to_le_bytes());
            saida.push(tipo);
            saida.extend(agora);
            (resto, primeiro) = (depois, false);
            if resto.is_empty() {
                return saida;
            }
        }
    }

    fn lote(numero: u64, escritas: &[(&str, Option<&str>)]) -> Vec<u8> {
        fn com_tamanho(saida: &mut Vec<u8>, partes: [&[u8]; 2]) {
            let mut n = partes[0].len() + partes[1].len();
            while n >= 0x80 {
                saida.push((n & 0x7f) as u8 | 0x80);
                n >>= 7;
            }
            saida.push(n as u8);
            saida.extend(partes.concat());
        }
        let mut saida = numero.to_le_bytes().to_vec();
        saida.extend((escritas.len() as u32).to_le_bytes());
        for (chave, valor) in escritas {
            saida.push(u8::from(valor.is_some()));
            com_tamanho(&mut saida, [b"_file://\0\x01", chave.as_bytes()]);
            if let Some(valor) = valor {
                com_tamanho(&mut saida, [b"\x01", valor.as_bytes()]);
            }
        }
        saida
    }

    #[test]
    fn o_registro_junta_a_escrita_repartida_e_para_onde_foi_cortado() {
        let grande = "x".repeat(70_000);
        let mut bytes = registro(&lote(1, &[("a", Some("1")), ("b", Some(&grande))]));
        let guardado = ler([("3.log", bytes.as_slice())]);
        assert_eq!((guardado["a"].as_str(), guardado["b"].len()), ("1", 70_000));

        bytes = registro(&lote(1, &[("a", Some("1")), ("b", Some("2"))]));
        bytes.extend(registro(&lote(3, &[("a", None)])));
        let inteiro = ler([("3.log", bytes.as_slice())]);
        assert_eq!(inteiro.keys().collect::<Vec<_>>(), ["b"]);
        let cortado = ler([("3.log", &bytes[..bytes.len() - 2])]);
        assert_eq!(cortado["a"], "1");
    }

    #[test]
    fn arquivo_estragado_nao_derruba_ninguem() {
        for corte in (0..SEGUNDA.len()).step_by(97) {
            ler([("8.ldb", &SEGUNDA[..corte])]);
            ler([("8.log", &SEGUNDA[..corte])]);
            let mut torto = SEGUNDA.to_vec();
            torto[corte] ^= 0xff;
            ler([("8.ldb", torto.as_slice())]);
        }
    }
}
