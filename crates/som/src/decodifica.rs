//! De um arquivo de som para amostras: MP3, WAV, FLAC, M4A, OGG e WebM, com Opus.

use crate::{CANAIS, TAXA, reamostra::Reamostra};
use std::{fmt, sync::Arc, time::Duration};
use symphonia::core::{
    codecs::audio::{AudioDecoder, AudioDecoderOptions, well_known::CODEC_ID_OPUS},
    errors::Error as DeLa,
    formats::{FormatOptions, FormatReader, TrackType, probe::Hint},
    io::{MediaSource, MediaSourceStream},
    meta::MetadataOptions,
    packet::Packet,
};

#[derive(Debug)]
pub enum Erro {
    /// Não é um arquivo de som, ou é de um tipo que não conheço.
    Desconhecido(String),
    /// Começou bem e parou no meio.
    Quebrado(String),
}

impl fmt::Display for Erro {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Desconhecido(por_que) => write!(f, "não consigo ler este som ({por_que})"),
            Self::Quebrado(por_que) => write!(f, "o som parou no meio ({por_que})"),
        }
    }
}

impl std::error::Error for Erro {}

/// Um som inteiro na memória, pronto para tocar.
#[derive(Clone)]
pub struct Som(Arc<[f32]>);

impl Som {
    /// Um arquivo curto de uma vez. Para o que é longo, o [`Leitor`] lê aos poucos.
    pub fn de_arquivo(bytes: Vec<u8>) -> Result<Self, Erro> {
        let mut leitor = Leitor::novo(std::io::Cursor::new(bytes))?;
        let mut tudo = Vec::new();
        while let Some(pedaco) = leitor.proximo()? {
            tudo.extend_from_slice(pedaco);
        }
        Ok(Self::de_amostras(tudo))
    }

    pub fn de_amostras(amostras: Vec<f32>) -> Self {
        Self(amostras.into())
    }

    pub fn amostras(&self) -> &[f32] {
        &self.0
    }

    pub fn duracao(&self) -> Duration {
        Duration::from_secs_f64((self.0.len() / CANAIS) as f64 / f64::from(TAXA))
    }
}

impl fmt::Debug for Som {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Som({:?})", self.duracao())
    }
}

enum Decodificador {
    Comum(Box<dyn AudioDecoder>),
    Opus(Opus),
}

/// Lê um som aos poucos, já a 48 kHz e estéreo.
pub struct Leitor {
    arquivo: Box<dyn FormatReader>,
    faixa: u32,
    decodificador: Decodificador,
    /// Com a taxa de que ela parte: alguns arquivos só a contam no primeiro pedaço.
    reamostra: Option<(u32, Reamostra)>,
    /// Lido ao avançar, e ainda por tocar.
    guardado: Option<Packet>,
    cru: Vec<f32>,
    pronto: Vec<f32>,
}

impl Leitor {
    pub fn novo(fonte: impl MediaSource + 'static) -> Result<Self, Erro> {
        let desconhecido = |e: DeLa| Erro::Desconhecido(e.to_string());
        let fluxo = MediaSourceStream::new(Box::new(fonte), Default::default());
        let arquivo = symphonia::default::get_probe()
            .probe(
                &Hint::new(),
                fluxo,
                FormatOptions::default(),
                MetadataOptions::default(),
            )
            .map_err(desconhecido)?;
        let faixa = arquivo
            .default_track(TrackType::Audio)
            .ok_or_else(|| Erro::Desconhecido("não tem som dentro".into()))?;
        let jeito = faixa.codec_params.as_ref().and_then(|p| p.audio());
        let jeito = jeito.ok_or_else(|| Erro::Desconhecido("formato sem descrição".into()))?;
        let decodificador = if jeito.codec == CODEC_ID_OPUS {
            let canais = jeito.extra_data.as_deref().and_then(|d| d.get(9));
            Decodificador::Opus(Opus::novo(canais.copied().unwrap_or(2))?)
        } else {
            let de_la = symphonia::default::get_codecs()
                .make_audio_decoder(jeito, &AudioDecoderOptions::default());
            Decodificador::Comum(de_la.map_err(desconhecido)?)
        };
        Ok(Self {
            faixa: faixa.id,
            arquivo,
            decodificador,
            reamostra: None,
            guardado: None,
            cru: Vec::new(),
            pronto: Vec::new(),
        })
    }

    /// Passa à frente até este ponto, sem decodificar. O próximo pedaço é o que toca nessa hora.
    pub fn avancar(&mut self, ate: Duration) -> Result<(), Erro> {
        if ate.is_zero() {
            return Ok(());
        }
        let faixas = self.arquivo.tracks().iter();
        let passo = faixas
            .filter(|f| f.id == self.faixa)
            .find_map(|f| f.time_base);
        let passo = passo.ok_or_else(|| Erro::Quebrado("arquivo sem relógio".into()))?;
        while let Some(pacote) = self.pacote()? {
            let fim = passo.calc_time_saturating(pacote.pts.saturating_add(pacote.dur));
            if fim.as_secs_f64() > ate.as_secs_f64() {
                self.guardado = Some(pacote);
                break;
            }
        }
        Ok(())
    }

    /// O próximo pedaço do arquivo que é desta faixa, ou `None` no fim.
    fn pacote(&mut self) -> Result<Option<Packet>, Erro> {
        if let Some(guardado) = self.guardado.take() {
            return Ok(Some(guardado));
        }
        loop {
            match self.arquivo.next_packet() {
                Ok(Some(pacote)) if pacote.track_id == self.faixa => return Ok(Some(pacote)),
                Ok(Some(_)) => {}
                Ok(None) | Err(DeLa::ResetRequired) => return Ok(None),
                Err(DeLa::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                    return Ok(None);
                }
                Err(erro) => return Err(Erro::Quebrado(erro.to_string())),
            }
        }
    }

    /// O próximo pedaço, ou `None` no fim.
    pub fn proximo(&mut self) -> Result<Option<&[f32]>, Erro> {
        loop {
            let Some(pacote) = self.pacote()? else {
                return Ok(None);
            };
            let (taxa, canais) = match &mut self.decodificador {
                Decodificador::Comum(de_la) => match de_la.decode(&pacote) {
                    Ok(som) => {
                        self.cru.resize(som.samples_interleaved(), 0.);
                        som.copy_to_slice_interleaved(&mut self.cru);
                        (som.spec().rate(), som.spec().channels().count())
                    }
                    // Um pedaço estragado é um estalo, e não o fim da música.
                    Err(DeLa::DecodeError(_)) => continue,
                    Err(erro) => return Err(Erro::Quebrado(erro.to_string())),
                },
                Decodificador::Opus(opus) => {
                    if !opus.decodificar(&pacote.data, &mut self.cru) {
                        continue;
                    }
                    // O arquivo diz quanto do começo é só o aquecimento do codificador.
                    let fora = pacote.trim_start.get() as usize * CANAIS;
                    self.cru.drain(..fora.min(self.cru.len()));
                    let fora = pacote.trim_end.get() as usize * CANAIS;
                    self.cru.truncate(self.cru.len().saturating_sub(fora));
                    (TAXA, CANAIS)
                }
            };
            if self.cru.is_empty() {
                continue;
            }
            let reamostra = match &mut self.reamostra {
                Some((de, reamostra)) if *de == taxa => reamostra,
                outra => &mut outra.insert((taxa, Reamostra::de(taxa))).1,
            };
            self.pronto.clear();
            reamostra.passar(&self.cru, canais, &mut self.pronto);
            return Ok(Some(&self.pronto));
        }
    }
}

/// A libopus traduzida para Rust. O único `unsafe` daqui, e só ele toca no ponteiro.
struct Opus(*mut unsafe_libopus::OpusDecoder);

// SAFETY: o decodificador é de quem o tem e só se mexe por `&mut`.
unsafe impl Send for Opus {}
// SAFETY: nada se lê por `&self`.
unsafe impl Sync for Opus {}

impl Opus {
    /// O mais comprido que um pacote pode ser: 120 ms.
    const MAIOR: usize = TAXA as usize * 120 / 1000;

    /// Sempre devolve dois canais: mono, a própria libopus põe nos dois lados.
    fn novo(canais: u8) -> Result<Self, Erro> {
        if canais > 2 {
            return Err(Erro::Desconhecido("Opus com mais de dois canais".into()));
        }
        let mut erro = 0;
        // SAFETY: a taxa e os canais são dos que ela aceita, e `erro` vive até o fim da chamada.
        let este = unsafe {
            unsafe_libopus::opus_decoder_create(TAXA as i32, CANAIS as i32, &raw mut erro)
        };
        if este.is_null() || erro != 0 {
            return Err(Erro::Desconhecido(format!("Opus recusou ({erro})")));
        }
        Ok(Self(este))
    }

    /// `false` quando o pacote está estragado.
    fn decodificar(&mut self, pacote: &[u8], saida: &mut Vec<f32>) -> bool {
        saida.resize(Self::MAIOR * CANAIS, 0.);
        // SAFETY: `saida` tem lugar para o maior pacote que existe, e os tamanhos são os dos dois.
        let quadros = unsafe {
            unsafe_libopus::opus_decode_float(
                self.0,
                pacote.as_ptr(),
                pacote.len() as i32,
                saida.as_mut_ptr(),
                Self::MAIOR as i32,
                0,
            )
        };
        saida.truncate(quadros.max(0) as usize * CANAIS);
        quadros > 0
    }
}

impl Drop for Opus {
    fn drop(&mut self) {
        // SAFETY: veio do `opus_decoder_create` e ninguém mais o tem.
        unsafe { unsafe_libopus::opus_decoder_destroy(self.0) }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn wav(taxa: u32, canais: u16, amostras: &[i16]) -> Vec<u8> {
        let corpo: Vec<u8> = amostras.iter().flat_map(|a| a.to_le_bytes()).collect();
        let mut w = b"RIFF".to_vec();
        w.extend((36 + corpo.len() as u32).to_le_bytes());
        w.extend(b"WAVEfmt ");
        w.extend(16u32.to_le_bytes());
        w.extend(1u16.to_le_bytes());
        w.extend(canais.to_le_bytes());
        w.extend(taxa.to_le_bytes());
        w.extend((taxa * u32::from(canais) * 2).to_le_bytes());
        w.extend((canais * 2).to_le_bytes());
        w.extend(16u16.to_le_bytes());
        w.extend(b"data");
        w.extend((corpo.len() as u32).to_le_bytes());
        w.extend(corpo);
        w
    }

    #[test]
    fn um_wav_de_meio_segundo_dura_meio_segundo() {
        let som = Som::de_arquivo(wav(44_100, 1, &[8_000; 22_050])).unwrap();
        assert!((som.duracao().as_secs_f32() - 0.5).abs() < 0.001);
        assert!((som.amostras()[1_000] - 8_000. / 32_768.).abs() < 0.001);
    }

    #[test]
    fn avancar_cai_no_ponto_pedido() {
        let taxa = 48_000;
        let rampa: Vec<i16> = (0..taxa).map(|n| (n / 4) as i16).collect();
        let mut leitor = Leitor::novo(std::io::Cursor::new(wav(taxa, 1, &rampa))).unwrap();
        leitor.avancar(Duration::from_millis(500)).unwrap();
        let mut resto = Vec::new();
        while let Some(pedaco) = leitor.proximo().unwrap() {
            resto.extend_from_slice(pedaco);
        }
        let falta = resto.len() as f32 / CANAIS as f32 / taxa as f32;
        // O ponto cai no pedaço que o contém, e um pedaço dura alguns centésimos.
        assert!((0.5..0.55).contains(&falta), "sobraram {falta} s");
        let n = taxa as f32 * (1. - falta) / 4. / 32_768.;
        assert!((resto[0] - n).abs() < 0.001);
        leitor.avancar(Duration::from_secs(9)).unwrap();
        assert!(leitor.proximo().unwrap().is_none());
    }

    #[test]
    fn o_que_nao_e_som_e_recusado_com_motivo() {
        let erro = Som::de_arquivo(b"isto e um texto, e nao um som".to_vec()).unwrap_err();
        assert!(
            erro.to_string().starts_with("não consigo ler este som"),
            "{erro}"
        );
    }

    /// Os sons de aviso do app são Opus em Ogg, e são a prova de que ele sai certo.
    #[test]
    fn os_avisos_do_app_abrem_e_tem_o_volume_da_familia() {
        let pasta = concat!(env!("CARGO_MANIFEST_DIR"), "/../app/assets/sons");
        let mut quantos = 0;
        for arquivo in std::fs::read_dir(pasta).unwrap() {
            let caminho = arquivo.unwrap().path();
            let som = Som::de_arquivo(std::fs::read(&caminho).unwrap()).unwrap();
            let pico = som.amostras().iter().fold(0f32, |p, a| p.max(a.abs()));
            let segundos = som.duracao().as_secs_f32();
            assert!((0.05..4.).contains(&segundos), "{caminho:?}: {segundos} s");
            assert!((0.2..1.1).contains(&pico), "{caminho:?}: pico {pico}");
            quantos += 1;
        }
        assert!(quantos >= 9, "{quantos}");
    }

    /// O que o bot baixa, do começo ao fim. Não toca nada.
    ///
    ///     SAGA_MUSICAS=<a pasta> cargo test -p som -- --ignored --nocapture toda_musica
    #[test]
    #[ignore = "precisa de músicas baixadas"]
    fn toda_musica_baixada_vira_som() {
        let pasta = std::env::var_os("SAGA_MUSICAS").expect("falta SAGA_MUSICAS");
        for musica in std::fs::read_dir(pasta).unwrap() {
            let onde = musica.unwrap().path();
            for de in [0, 90] {
                let mut leitor = Leitor::novo(std::fs::File::open(&onde).unwrap()).unwrap();
                leitor.avancar(Duration::from_secs(de)).unwrap();
                let (mut quantas, mut soma) = (0_usize, 0_f64);
                while let Some(pedaco) = leitor.proximo().unwrap() {
                    quantas += pedaco.len();
                    soma += pedaco.iter().map(|a| f64::from(a * a)).sum::<f64>();
                }
                let segundos = quantas as f64 / f64::from(TAXA) / CANAIS as f64;
                let volume = 10. * (soma / quantas.max(1) as f64).log10();
                println!(
                    "{}: de {de} s, {segundos:.1} s a {volume:.1} dB",
                    onde.display()
                );
                assert!(segundos > 60. && volume > -40.);
            }
        }
    }
}
