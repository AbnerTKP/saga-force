//! Os microfones e as saídas do computador.

#[cfg(windows)]
mod windows;

use crate::{BLOCO, CANAIS, TAXA, reamostra::Reamostra};
use cpal::{
    BufferSize, Device, DeviceId, ErrorKind, Stream, StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use std::time::Duration;

/// Quanto esperar o sistema abrir um aparelho.
const PACIENCIA: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Aparelho {
    /// Não muda de uma abertura do app para outra: dá para guardar.
    pub id: String,
    pub nome: String,
    /// É o que o sistema usa quando ninguém escolhe.
    pub padrao: bool,
}

fn lista(aparelhos: impl Iterator<Item = Device>, padrao: Option<Device>) -> Vec<Aparelho> {
    let padrao = padrao.and_then(|a| a.id().ok());
    aparelhos
        .filter_map(|a| {
            let id = a.id().ok()?;
            Some(Aparelho {
                nome: a.description().ok()?.name().to_owned(),
                padrao: padrao.as_ref() == Some(&id),
                id: id.to_string(),
            })
        })
        .collect()
}

/// Os microfones. Só pergunta quais são; nenhum é aberto.
pub fn entradas() -> Vec<Aparelho> {
    let sistema = cpal::default_host();
    match sistema.input_devices() {
        Ok(todos) => lista(todos, sistema.default_input_device()),
        Err(_) => Vec::new(),
    }
}

pub fn saidas() -> Vec<Aparelho> {
    let sistema = cpal::default_host();
    match sistema.output_devices() {
        Ok(todos) => lista(todos, sistema.default_output_device()),
        Err(_) => Vec::new(),
    }
}

/// O aparelho, se estiver ligado.
fn ligado(sistema: &cpal::Host, id: &str) -> Option<Device> {
    sistema.device_by_id(&id.parse::<DeviceId>().ok()?)
}

pub(crate) fn esta_ligado(id: &str) -> bool {
    ligado(&cpal::default_host(), id).is_some()
}

/// O escolhido, se estiver ligado; senão, o do sistema.
#[cfg(not(windows))]
fn escolher(
    id: Option<&str>,
    do_sistema: impl Fn(&cpal::Host) -> Option<Device>,
) -> Option<Device> {
    let sistema = cpal::default_host();
    id.and_then(|id| ligado(&sistema, id))
        .or_else(|| do_sistema(&sistema))
}

/// O aparelho acabou, ou só avisou alguma coisa?
fn acabou(erro: &cpal::Error) -> bool {
    !matches!(
        erro.kind(),
        ErrorKind::DeviceChanged | ErrorKind::RealtimeDenied | ErrorKind::Xrun
    )
}

pub(crate) struct SaidaAberta {
    _fluxo: Stream,
    /// O escolhido não está ligado, e toca no do sistema enquanto ele não volta.
    pub(crate) de_reserva: bool,
}

/// Abre a saída. `encher` recebe pedaços estéreo a 48 kHz; `caiu` é chamado se o aparelho sumir.
pub(crate) fn abrir_saida(
    id: Option<&str>,
    mut encher: impl FnMut(&mut [f32]) + Send + 'static,
    caiu: impl Fn() + Send + 'static,
) -> Result<SaidaAberta, String> {
    let sistema = cpal::default_host();
    let escolhida = id.and_then(|id| ligado(&sistema, id));
    let de_reserva = id.is_some() && escolhida.is_none();
    let aparelho = escolhida
        .or_else(|| sistema.default_output_device())
        .ok_or("nenhuma saída de som")?;
    let jeito = StreamConfig {
        channels: CANAIS as u16,
        sample_rate: TAXA,
        buffer_size: BufferSize::Default,
    };
    let fluxo = aparelho
        .build_output_stream(
            jeito,
            move |saida: &mut [f32], _| encher(saida),
            move |erro| {
                if acabou(&erro) {
                    caiu();
                }
            },
            Some(PACIENCIA),
        )
        .map_err(|e| e.to_string())?;
    fluxo.play().map_err(|e| e.to_string())?;
    Ok(SaidaAberta {
        _fluxo: fluxo,
        de_reserva,
    })
}

#[cfg(not(windows))]
type Fluxo = Stream;
#[cfg(windows)]
type Fluxo = windows::Fluxo;

/// Um microfone aberto. Largá-lo o fecha.
pub struct Captura {
    _fluxo: Fluxo,
    /// O nome do aparelho que abriu, que pode não ser o pedido.
    pub nome: String,
    /// O som vem sem os filtros que o sistema põe no caminho.
    pub cru: bool,
}

impl Captura {
    /// `entregar` recebe um canal só, dez milissegundos por vez.
    #[cfg(windows)]
    pub fn abrir(
        id: Option<&str>,
        entregar: impl FnMut(&[f32; BLOCO]) + Send + 'static,
        caiu: impl Fn(String) + Send + 'static,
    ) -> Result<Self, String> {
        let montar = |taxa, canais| {
            let mut blocos = EmBlocos::novo(taxa, canais, entregar);
            move |som: &[f32]| blocos.chegou(som)
        };
        let aberto = windows::abrir(id, montar, caiu)?;
        Ok(Self {
            _fluxo: aberto.fluxo,
            nome: aberto.nome,
            cru: aberto.cru,
        })
    }

    /// `entregar` recebe um canal só, dez milissegundos por vez.
    #[cfg(not(windows))]
    pub fn abrir(
        id: Option<&str>,
        entregar: impl FnMut(&[f32; BLOCO]) + Send + 'static,
        caiu: impl Fn(String) + Send + 'static,
    ) -> Result<Self, String> {
        let aparelho =
            escolher(id, |s| s.default_input_device()).ok_or("nenhum microfone encontrado")?;
        let nome = match aparelho.description() {
            Ok(descricao) => descricao.name().to_owned(),
            Err(_) => "microfone".into(),
        };
        // Cada aparelho fala no jeito dele: pedir outro deixa a conversão por conta do sistema, e
        // nem todo sistema converte.
        let jeito = aparelho.default_input_config().map_err(|e| e.to_string())?;
        let canais = usize::from(jeito.channels());
        let mut blocos = EmBlocos::novo(jeito.sample_rate(), canais, entregar);
        let fluxo = aparelho
            .build_input_stream(
                StreamConfig {
                    channels: jeito.channels(),
                    sample_rate: jeito.sample_rate(),
                    buffer_size: BufferSize::Default,
                },
                move |som: &[f32], _| blocos.chegou(som),
                move |erro| {
                    if acabou(&erro) {
                        caiu(erro.to_string());
                    }
                },
                Some(PACIENCIA),
            )
            .map_err(|e| e.to_string())?;
        fluxo.play().map_err(|e| e.to_string())?;
        Ok(Self {
            _fluxo: fluxo,
            nome,
            cru: false,
        })
    }
}

/// Junta os canais do microfone num só e corta em blocos de dez milissegundos.
struct EmBlocos<F> {
    canais: usize,
    reamostra: Reamostra,
    um_canal: Vec<f32>,
    estereo: Vec<f32>,
    bloco: [f32; BLOCO],
    cheio: usize,
    entregar: F,
}

impl<F: FnMut(&[f32; BLOCO])> EmBlocos<F> {
    fn novo(taxa: u32, canais: usize, entregar: F) -> Self {
        Self {
            canais: canais.max(1),
            reamostra: Reamostra::de(taxa),
            um_canal: Vec::new(),
            estereo: Vec::new(),
            bloco: [0.; BLOCO],
            cheio: 0,
            entregar,
        }
    }

    fn chegou(&mut self, som: &[f32]) {
        // A média, e não só um lado: muito microfone USB grava de um lado só.
        self.um_canal.clear();
        let quadros = som.chunks_exact(self.canais);
        let media = |q: &[f32]| q.iter().sum::<f32>() / q.len() as f32;
        self.um_canal.extend(quadros.map(media));
        self.estereo.clear();
        self.reamostra.passar(&self.um_canal, 1, &mut self.estereo);
        for amostra in self.estereo.iter().step_by(CANAIS) {
            self.bloco[self.cheio] = *amostra;
            self.cheio += 1;
            if self.cheio == BLOCO {
                self.cheio = 0;
                (self.entregar)(&self.bloco);
            }
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn aparelho_que_nao_existe_nao_esta_ligado() {
        assert!(!esta_ligado("wasapi:{0.0.0.00000000}.{nenhum}"));
        assert!(!esta_ligado("isto não é um aparelho"));
    }

    #[test]
    fn o_microfone_sai_em_blocos_iguais_venha_como_vier() {
        let mut blocos = Vec::new();
        let mut junta = EmBlocos::novo(44_100, 2, |b| blocos.push(*b));
        // Um segundo, em pedaços de tamanho torto, com voz só do lado esquerdo.
        let som: Vec<f32> = std::iter::repeat_n([0.5, 0.], 44_100).flatten().collect();
        som.chunks(882 - 100).for_each(|p| junta.chegou(p));
        assert!((99..=100).contains(&blocos.len()), "{}", blocos.len());
        assert!((blocos[50][0] - 0.25).abs() < 1e-3);
    }
}
