//! As imagens, os sons e os anexos, em disco. O nome é o hash do conteúdo: o mesmo arquivo mandado
//! duas vezes ocupa um lugar só, e o endereço pode ficar no cache para sempre.
//!
//! O tipo sai dos primeiros bytes, e nunca do nome nem do que o navegador diz.

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;

use crate::codigos::{acaso, hexadecimal};
use crate::erro::{Res, recusa};
use crate::js;
use crate::repositorios::Papel;

const MB: usize = 1024 * 1024;

pub const LIMITE_DA_FOTO: usize = 3 * MB;
pub const LIMITE_DO_BANNER: usize = 8 * MB;
pub const LIMITE_DO_SOM: usize = 2 * MB;
pub const LIMITE_DO_GIF: usize = 5 * MB;
pub const LIMITE_DA_IMAGEM_DO_CHAT: usize = 15 * MB;
pub const LIMITE_DO_ICONE: usize = 64 * 1024;
pub const LIMITE_DO_ARQUIVO: usize = 500 * MB;

pub fn limite_da_imagem(papel: Papel) -> usize {
    match papel {
        Papel::Foto => LIMITE_DA_FOTO,
        Papel::Banner => LIMITE_DO_BANNER,
    }
}

pub fn passou_do_limite(o_que: &str, limite: usize) -> crate::erro::Erro {
    let mb = (limite as f64 / MB as f64).round();
    recusa(413, format!("{o_que} passa de {mb} MB."))
}

pub fn tipo_da_imagem(b: &[u8]) -> Option<&'static str> {
    if b.len() < 12 {
        return None;
    }
    match b {
        [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n', ..] => Some("png"),
        [0xff, 0xd8, 0xff, ..] => Some("jpg"),
        [b'G', b'I', b'F', b'8', ..] => Some("gif"),
        _ if &b[..4] == b"RIFF" && &b[8..12] == b"WEBP" => Some("webp"),
        _ => None,
    }
}

pub fn tipo_do_audio(b: &[u8]) -> Option<&'static str> {
    if b.len() < 12 {
        return None;
    }
    match b {
        [b'I', b'D', b'3', ..] => Some("mp3"),
        [b'O', b'g', b'g', b'S', ..] => Some("ogg"),
        [b'f', b'L', b'a', b'C', ..] => Some("flac"),
        // MP3 sem etiqueta começa direto no quadro de som: onze bits ligados.
        [0xff, segundo, ..] if segundo & 0xe0 == 0xe0 => Some("mp3"),
        _ if &b[..4] == b"RIFF" && &b[8..12] == b"WAVE" => Some("wav"),
        _ if &b[4..8] == b"ftyp" => Some("m4a"),
        _ => None,
    }
}

fn lados_do_png(b: &[u8]) -> Option<(u32, u32)> {
    if tipo_da_imagem(b) != Some("png") {
        return None;
    }
    let lado = |de: usize| Some(u32::from_be_bytes(b.get(de..de + 4)?.try_into().ok()?));
    Some((lado(16)?, lado(20)?))
}

fn nome_pelo_conteudo(hash: &[u8], ext: &str) -> String {
    format!("{}.{ext}", &hexadecimal(hash)[..32])
}

/// Como se fala de cada coisa quando ela não serve.
struct Falas {
    o_que: &'static str,
    nada: &'static str,
    tipo_ruim: &'static str,
}

fn guardar(
    pasta: &Path,
    bytes: &[u8],
    limite: usize,
    reconhecer: impl Fn(&[u8]) -> Option<&'static str>,
    falas: &Falas,
) -> Res<String> {
    if bytes.is_empty() {
        return Err(recusa(400, falas.nada));
    }
    if bytes.len() > limite {
        return Err(passou_do_limite(falas.o_que, limite));
    }
    let ext = reconhecer(bytes).ok_or_else(|| recusa(400, falas.tipo_ruim))?;
    let nome = nome_pelo_conteudo(&Sha256::digest(bytes), ext);
    std::fs::create_dir_all(pasta)?;
    let destino = pasta.join(&nome);
    if !destino.exists() {
        std::fs::write(destino, bytes)?;
    }
    Ok(nome)
}

pub fn salvar_imagem(pasta: &Path, bytes: &[u8], limite: usize) -> Res<String> {
    let falas = Falas {
        o_que: "A imagem",
        nada: "Nenhuma imagem foi enviada.",
        tipo_ruim: "Só aceito PNG, JPG, GIF ou WEBP.",
    };
    guardar(pasta, bytes, limite, tipo_da_imagem, &falas)
}

pub fn salvar_icone_de_jogo(pasta: &Path, bytes: &[u8]) -> Res<String> {
    let falas = Falas {
        o_que: "O ícone",
        nada: "Nenhum ícone foi enviado.",
        tipo_ruim: "O ícone do jogo tem de ser um PNG de até 256 px.",
    };
    let pequeno = |b: &[u8]| {
        lados_do_png(b)
            .filter(|(largura, altura)| *largura <= 256 && *altura <= 256)
            .map(|_| "png")
    };
    guardar(pasta, bytes, LIMITE_DO_ICONE, pequeno, &falas)
}

pub fn salvar_som(pasta: &Path, bytes: &[u8]) -> Res<String> {
    let falas = Falas {
        o_que: "O som",
        nada: "Nenhum som foi enviado.",
        tipo_ruim: "Só aceito MP3, WAV, OGG, M4A ou FLAC.",
    };
    guardar(pasta, bytes, LIMITE_DO_SOM, tipo_do_audio, &falas)
}

/// Um anexo chegando, direto para o disco: 500 MB não cabem na memória da VPS. Largado no meio, por
/// erro ou porque a conexão caiu, leva o pedaço já escrito embora.
pub struct Chegando {
    pasta: PathBuf,
    parcial: PathBuf,
    arquivo: Option<tokio::fs::File>,
    hash: Sha256,
    limite: usize,
    total: usize,
}

impl Chegando {
    pub async fn comecar(pasta: &Path, limite: usize) -> Res<Self> {
        tokio::fs::create_dir_all(pasta).await?;
        let parcial = pasta.join(format!(".parcial-{}", hexadecimal(&acaso::<16>())));
        let arquivo = tokio::fs::File::create_new(&parcial).await?;
        Ok(Chegando {
            pasta: pasta.to_owned(),
            parcial,
            arquivo: Some(arquivo),
            hash: Sha256::new(),
            limite,
            total: 0,
        })
    }

    pub async fn juntar(&mut self, pedaco: &[u8]) -> Res<()> {
        self.total += pedaco.len();
        if self.total > self.limite {
            return Err(passou_do_limite("O arquivo", self.limite));
        }
        self.hash.update(pedaco);
        if let Some(arquivo) = &mut self.arquivo {
            arquivo.write_all(pedaco).await?;
        }
        Ok(())
    }

    /// O nome no disco e quantos bytes vieram.
    pub async fn terminar(mut self) -> Res<(String, i64)> {
        if let Some(mut arquivo) = self.arquivo.take() {
            arquivo.flush().await?;
            // O Windows não renomeia um arquivo que ainda está aberto.
            drop(arquivo.into_std().await);
        }
        if self.total == 0 {
            return Err(recusa(400, "Nenhum arquivo foi enviado."));
        }
        let nome = nome_pelo_conteudo(&std::mem::take(&mut self.hash).finalize(), "bin");
        let destino = self.pasta.join(&nome);
        if !tokio::fs::try_exists(&destino).await? {
            tokio::fs::rename(&self.parcial, &destino).await?;
        }
        Ok((nome, self.total as i64))
    }
}

impl Drop for Chegando {
    fn drop(&mut self) {
        drop(self.arquivo.take());
        // Depois de renomeado não há o que apagar, e esse erro é o esperado.
        let _ = std::fs::remove_file(&self.parcial);
    }
}

/// O nome que a pessoa vê no anexo. Sem barra nem caractere de controle: ele volta a ser nome de
/// arquivo no computador de quem baixa.
pub fn nome_limpo(nome: &str) -> String {
    let cru: String = nome
        .chars()
        .filter(|c| !matches!(c, '\0'..='\u{1f}'))
        .map(|c| if matches!(c, '/' | '\\') { '_' } else { c })
        .collect();
    match js::comeco(js::aparar(&cru), 120) {
        "" => "arquivo".to_owned(),
        limpo => limpo.to_owned(),
    }
}

/// O tipo de um arquivo nosso, ou nada se o nome não é dos que a Saga dá. É o que impede
/// `/arquivos/../cantinho.db`.
pub fn tipo_do_nome(nome: &str) -> Option<&'static str> {
    let (hash, ext) = nome.split_once('.')?;
    if hash.len() != 32 || !hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        return None;
    }
    Some(match ext {
        "png" => "image/png",
        "jpg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "m4a" => "audio/mp4",
        "flac" => "audio/flac",
        "bin" => OCTETOS,
        _ => return None,
    })
}

/// Anexo qualquer, que o navegador baixa em vez de abrir.
pub const OCTETOS: &str = "application/octet-stream";

#[cfg(test)]
mod testes {
    use super::*;

    fn com_cabeca(cabeca: &[u8]) -> Vec<u8> {
        let mut b = cabeca.to_vec();
        b.resize(b.len().max(40), 0);
        b
    }

    fn png(largura: u32, altura: u32) -> Vec<u8> {
        let mut b = com_cabeca(b"\x89PNG\r\n\x1a\n");
        b[16..20].copy_from_slice(&largura.to_be_bytes());
        b[20..24].copy_from_slice(&altura.to_be_bytes());
        b
    }

    /// Uma pasta só do teste, apagada no fim.
    struct Pasta(PathBuf);

    impl Pasta {
        fn nova() -> Self {
            let nome = format!("central-arquivos-{}", hexadecimal(&acaso::<8>()));
            Pasta(std::env::temp_dir().join(nome))
        }

        fn quantos(&self) -> usize {
            std::fs::read_dir(&self.0).map_or(0, Iterator::count)
        }
    }

    impl Drop for Pasta {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn o_tipo_sai_dos_bytes() {
        assert_eq!(tipo_da_imagem(&png(1, 1)), Some("png"));
        assert_eq!(tipo_da_imagem(&com_cabeca(b"GIF89a")), Some("gif"));
        assert_eq!(
            tipo_da_imagem(&com_cabeca(b"RIFF\0\0\0\0WEBP")),
            Some("webp")
        );
        assert_eq!(tipo_da_imagem(&com_cabeca(b"RIFF\0\0\0\0WAVE")), None);
        assert_eq!(tipo_da_imagem(b"GIF89a"), None, "curto demais");
        assert_eq!(tipo_da_imagem(&com_cabeca(b"<svg onload=")), None);
        assert_eq!(tipo_do_audio(&com_cabeca(b"RIFF\0\0\0\0WAVE")), Some("wav"));
        assert_eq!(
            tipo_do_audio(&com_cabeca(b"\0\0\0\x20ftypM4A ")),
            Some("m4a")
        );
        assert_eq!(tipo_do_audio(&com_cabeca(&[0xff, 0xfb])), Some("mp3"));
        assert_eq!(tipo_do_audio(&png(1, 1)), None);
    }

    #[test]
    fn o_mesmo_conteudo_ocupa_um_lugar_so() {
        let pasta = Pasta::nova();
        let a = salvar_imagem(&pasta.0, &png(1, 1), LIMITE_DA_FOTO).unwrap();
        let b = salvar_imagem(&pasta.0, &png(1, 1), LIMITE_DA_FOTO).unwrap();
        assert_eq!(a, b);
        assert_eq!(pasta.quantos(), 1);
        assert_eq!(tipo_do_nome(&a), Some("image/png"));
    }

    #[test]
    fn o_icone_tem_de_ser_pequeno() {
        let pasta = Pasta::nova();
        assert!(salvar_icone_de_jogo(&pasta.0, &png(256, 256)).is_ok());
        assert!(salvar_icone_de_jogo(&pasta.0, &png(257, 16)).is_err());
        assert!(salvar_icone_de_jogo(&pasta.0, &com_cabeca(b"GIF89a")).is_err());
    }

    #[test]
    fn nome_que_nao_e_nosso_nao_abre_nada() {
        let hash = "a".repeat(32);
        assert_eq!(tipo_do_nome(&format!("{hash}.bin")), Some(OCTETOS));
        for torto in [
            "../cantinho.db".to_owned(),
            format!("{hash}.exe"),
            format!("{hash}.png/.."),
            format!("{}.png", "A".repeat(32)),
            hash.clone(),
        ] {
            assert_eq!(tipo_do_nome(&torto), None, "{torto}");
        }
    }

    #[test]
    fn o_nome_do_anexo_nao_vira_caminho() {
        assert_eq!(nome_limpo("..\\a/b\n.pdf"), ".._a_b.pdf");
        assert_eq!(nome_limpo(" \t "), "arquivo");
        assert_eq!(nome_limpo(&"a".repeat(300)).len(), 120);
    }

    #[tokio::test]
    async fn o_anexo_chega_em_pedacos_e_o_que_falha_nao_deixa_resto() {
        let pasta = Pasta::nova();
        let mut a = Chegando::comecar(&pasta.0, 10).await.unwrap();
        a.juntar(b"ola ").await.unwrap();
        a.juntar(b"mundo").await.unwrap();
        let (nome, bytes) = a.terminar().await.unwrap();
        assert_eq!(bytes, 9);
        assert_eq!(
            nome,
            nome_pelo_conteudo(&Sha256::digest(b"ola mundo"), "bin")
        );
        assert_eq!(std::fs::read(pasta.0.join(&nome)).unwrap(), b"ola mundo");

        let mut grande = Chegando::comecar(&pasta.0, 10).await.unwrap();
        grande.juntar(b"123456").await.unwrap();
        assert!(grande.juntar(b"123456").await.is_err());
        drop(grande);
        let vazio = Chegando::comecar(&pasta.0, 10).await.unwrap();
        assert!(vazio.terminar().await.is_err());
        assert_eq!(pasta.quantos(), 1, "só o que chegou inteiro");
    }
}
