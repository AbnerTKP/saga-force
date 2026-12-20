//! O microfone: do aparelho até a call, passando pelo cancelamento de eco, pelo filtro de voz e
//! pelo corte. Mora numa thread só dele, porque cada bloco tem dez milissegundos para ficar pronto.

use crate::{camera::Destino, diario, eco::Eco, fala::Fala};
use livekit::webrtc::{
    audio_frame::AudioFrame, audio_source::native::NativeAudioSource,
    native::apm::AudioProcessingModule,
};
use nucleo::som::{AjustesDoMicrofone, Supressao};
use som::{BLOCO, CANAIS, Captura, Filtro, Portao, Saida, TAXA};
use std::{
    sync::mpsc::{self, RecvTimeoutError},
    time::{Duration, Instant},
};
use tokio::sync::{mpsc as tokio_mpsc, watch};

/// Quando o aparelho some (o fone Bluetooth piscou, o cabo soltou), quanto esperar a cada tentativa.
/// Depois da última, continua tentando nesse passo: ficar mudo é escolha da pessoa, e não do fone.
const DE_NOVO: [Duration; 4] = [
    Duration::from_millis(500),
    Duration::from_secs(2),
    Duration::from_secs(5),
    Duration::from_secs(10),
];
/// Quantas vezes se tenta o microfone escolhido antes de falar pelo do sistema. Ligado e sem abrir, ele
/// costuma estar preso por outro programa, e esperar por ele seria ficar mudo.
const INSISTE: usize = 2;
/// Uns vinte desenhos por segundo, que é o que o medidor mostra.
const BLOCOS_POR_MEDIDA: u32 = 5;

/// O que o medidor da tela de ajustes mostra.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Medida {
    /// Em decibéis, já filtrado: é o que se compara com o corte.
    pub nivel: f32,
    /// A voz está passando para a call.
    pub passando: bool,
}

/// O que os aparelhos contam a quem cuida da call.
pub(crate) enum Noticia {
    Abriu,
    NaoAbre(String),
    /// Comecei a falar, ou parei.
    Falo(bool),
    /// Alguém da call começou a falar, ou parou.
    AlguemFalou,
    /// O som de número tal do soundboard chegou ao fim.
    SomAcabou(u32),
    MusicaComecou(u32),
    MusicaAcabou {
        vez: u32,
        erro: bool,
    },
    /// A câmera que se pediu abriu, ou disse por que não.
    Camera {
        destino: Destino,
        abriu: Result<(), String>,
    },
}

enum Ordem {
    Ajustar(AjustesDoMicrofone),
    Para(Option<NativeAudioSource>),
    Falar(bool),
    Medir(bool),
    Bloco(Box<[f32; BLOCO]>),
    /// O que saiu nos alto-falantes, para descontar do que o microfone ouve.
    Retorno(Vec<f32>),
    /// A captura de número tal acabou sozinha.
    Caiu(u32, String),
    Fim,
}

#[derive(Clone)]
pub(crate) struct Microfone(mpsc::Sender<Ordem>);

impl Microfone {
    /// Não abre nada: o aparelho só é aberto numa call ou com o medidor na tela.
    pub(crate) fn novo(
        saida: Saida,
        noticias: tokio_mpsc::UnboundedSender<Noticia>,
        medida: watch::Sender<Option<Medida>>,
    ) -> std::io::Result<Self> {
        let (ordens, recebidas) = mpsc::channel();
        let este = Self(ordens);
        let mut voz = Voz::nova(este.0.clone(), saida, noticias, medida);
        std::thread::Builder::new()
            .name("microfone".into())
            .spawn(move || voz.rodar(&recebidas))?;
        Ok(este)
    }

    pub(crate) fn ajustar(&self, ajustes: AjustesDoMicrofone) {
        self.mandar(Ordem::Ajustar(ajustes));
    }

    /// Para que faixa a voz vai. Sem nenhuma, o aparelho fecha.
    pub(crate) fn para(&self, faixa: Option<NativeAudioSource>) {
        self.mandar(Ordem::Para(faixa));
    }

    pub(crate) fn falar(&self, falando: bool) {
        self.mandar(Ordem::Falar(falando));
    }

    pub(crate) fn medir(&self, medindo: bool) {
        self.mandar(Ordem::Medir(medindo));
    }

    /// A thread tem uma cópia do próprio canal, então é preciso dizer que acabou.
    pub(crate) fn encerrar(&self) {
        self.mandar(Ordem::Fim);
    }

    fn mandar(&self, ordem: Ordem) {
        let _ = self.0.send(ordem);
    }
}

struct Voz {
    eu: mpsc::Sender<Ordem>,
    saida: Saida,
    noticias: tokio_mpsc::UnboundedSender<Noticia>,
    medida: watch::Sender<Option<Medida>>,
    ajustes: AjustesDoMicrofone,
    para: Option<NativeAudioSource>,
    falando: bool,
    medindo: bool,
    captura: Option<Captura>,
    /// Um aviso atrasado da captura de antes não pode derrubar a de agora.
    geracao: u32,
    tentativas: usize,
    ja_abriu: bool,
    de_novo: Option<Instant>,
    tratamento: Option<Tratamento>,
    fala: Fala,
}

impl Voz {
    fn nova(
        eu: mpsc::Sender<Ordem>,
        saida: Saida,
        noticias: tokio_mpsc::UnboundedSender<Noticia>,
        medida: watch::Sender<Option<Medida>>,
    ) -> Self {
        Self {
            eu,
            saida,
            noticias,
            medida,
            ajustes: AjustesDoMicrofone::default(),
            para: None,
            falando: true,
            medindo: false,
            captura: None,
            geracao: 0,
            tentativas: 0,
            ja_abriu: false,
            de_novo: None,
            tratamento: None,
            fala: Fala::default(),
        }
    }

    fn rodar(&mut self, ordens: &mpsc::Receiver<Ordem>) {
        loop {
            let ordem = match self.de_novo {
                Some(quando) => {
                    ordens.recv_timeout(quando.saturating_duration_since(Instant::now()))
                }
                None => ordens.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match ordem {
                Ok(Ordem::Bloco(voz)) => {
                    self.bloco(voz);
                    continue;
                }
                Ok(Ordem::Retorno(som)) => {
                    if let Some(tratamento) = &mut self.tratamento {
                        tratamento.retorno.extend(som);
                    }
                    continue;
                }
                Ok(Ordem::Ajustar(ajustes)) => {
                    if ajustes.aparelho != self.ajustes.aparelho {
                        self.largar();
                    }
                    if ajustes.supressao != self.ajustes.supressao {
                        self.tratamento = None;
                    }
                    if let Some(tratamento) = &mut self.tratamento {
                        tratamento.portao.corte = ajustes.corte;
                    }
                    self.ajustes = ajustes;
                }
                Ok(Ordem::Para(faixa)) => self.para = faixa,
                Ok(Ordem::Falar(falando)) => self.falando = falando,
                Ok(Ordem::Medir(medindo)) => self.medindo = medindo,
                Ok(Ordem::Caiu(qual, _)) if qual != self.geracao => continue,
                Ok(Ordem::Caiu(_, erro)) => {
                    self.fechar();
                    self.falhou(erro);
                }
                Err(RecvTimeoutError::Timeout) => self.de_novo = None,
                Ok(Ordem::Fim) | Err(RecvTimeoutError::Disconnected) => {
                    self.fechar();
                    return;
                }
            }
            self.acertar();
        }
    }

    /// Abre ou fecha o aparelho, conforme alguém precise dele.
    fn acertar(&mut self) {
        if !self.medindo {
            self.medida.send_if_modified(|m| m.take().is_some());
        }
        if self.para.is_none() && !self.medindo {
            self.largar();
            return;
        }
        if self.captura.is_some() || self.de_novo.is_some() {
            return;
        }
        self.geracao += 1;
        #[cfg(target_os = "macos")]
        if let Err(erro) = crate::licenca::pedir(crate::licenca::Aparelho::Microfone) {
            return self.falhou(erro);
        }
        let (geracao, entrega, avisa) = (self.geracao, self.eu.clone(), self.eu.clone());
        let escolhido = self.ajustes.aparelho.as_deref();
        let qual = escolhido.filter(|_| self.tentativas < INSISTE);
        let abriu = Captura::abrir(
            qual,
            move |voz| {
                let _ = entrega.send(Ordem::Bloco(Box::new(*voz)));
            },
            move |erro| {
                let _ = avisa.send(Ordem::Caiu(geracao, erro));
            },
        );
        match abriu {
            Ok(captura) => {
                let qual = match (qual, escolhido) {
                    (Some(_), _) => "o escolhido",
                    (None, Some(_)) => "o do sistema, porque o escolhido não abre",
                    (None, None) => "o do sistema",
                };
                let filtros = if captura.cru { "sem" } else { "com" };
                diario::anotar(format!(
                    "microfone aberto: {qual}, {filtros} os filtros do sistema"
                ));
                self.captura = Some(captura);
                self.tentativas = 0;
                self.ja_abriu = true;
                let retorno = self.eu.clone();
                self.saida.escutar(Some(Box::new(move |som| {
                    let _ = retorno.send(Ordem::Retorno(som.to_vec()));
                })));
                let _ = self.noticias.send(Noticia::Abriu);
            }
            Err(erro) => self.falhou(erro),
        }
    }

    fn falhou(&mut self, erro: String) {
        if self.tentativas == 0 {
            diario::anotar(format!("microfone: {erro}"));
        }
        let espera = DE_NOVO[self.tentativas.min(DE_NOVO.len() - 1)];
        // Um fone que pisca volta antes da última, e ninguém precisa saber.
        let de_primeira = self.tentativas == 0 && !self.ja_abriu;
        if self.tentativas == DE_NOVO.len() - 1 || de_primeira {
            let _ = self.noticias.send(Noticia::NaoAbre(erro));
        }
        self.tentativas += 1;
        self.de_novo = Some(Instant::now() + espera);
    }

    fn fechar(&mut self) {
        self.de_novo = None;
        if self.captura.take().is_some() {
            self.saida.escutar(None);
            self.tratamento = None;
        }
        if self.fala.calar() {
            let _ = self.noticias.send(Noticia::Falo(false));
        }
    }

    /// Fecha sem guardar o que já deu errado: da próxima vez, a primeira falha se diz de novo.
    fn largar(&mut self) {
        self.fechar();
        self.tentativas = 0;
        self.ja_abriu = false;
    }

    fn bloco(&mut self, mut voz: Box<[f32; BLOCO]>) {
        let para = self.para.as_ref().filter(|_| self.falando);
        if self.captura.is_none() || (para.is_none() && !self.medindo) {
            // Mudo não gasta o processador, e a cópia do que tocou não se acumula.
            if let Some(tratamento) = &mut self.tratamento {
                tratamento.retorno.clear();
            }
            return;
        }
        let tratamento = self
            .tratamento
            .get_or_insert_with(|| Tratamento::novo(&self.ajustes));
        tratamento.passar(&mut voz);
        if let Some(para) = para {
            // Depois do corte: a TV da sala, que não sai para a call, também não acende o anel.
            if let Some(agora) = self.fala.ouvir(som::nivel(&voz[..])) {
                let _ = self.noticias.send(Noticia::Falo(agora));
            }
            let quadro = AudioFrame {
                data: voz
                    .iter()
                    .map(|a| em_16_bits(*a))
                    .collect::<Vec<_>>()
                    .into(),
                sample_rate: TAXA,
                num_channels: 1,
                samples_per_channel: BLOCO as u32,
            };
            // Sem fila, a entrega acaba na hora: não há o que esperar.
            let _ = futures_util::FutureExt::now_or_never(para.capture_frame(&quadro));
        }
        if self.medindo && tratamento.blocos.is_multiple_of(BLOCOS_POR_MEDIDA) {
            self.medida.send_replace(Some(Medida {
                nivel: tratamento.portao.nivel(),
                passando: tratamento.portao.aberto(),
            }));
        }
    }
}

struct Tratamento {
    /// O cancelamento de eco, à parte: de fone ele continua aprendendo, mas não mexe na voz.
    sem_eco: AudioProcessingModule,
    eco: Eco,
    /// Quanto da voz vem do cancelamento, de 0 a 1. A passagem de um para o outro leva um bloco.
    mistura: f32,
    /// O resto do WebRTC: nivela o volume e, com a supressão ligada, tira o chiado.
    webrtc: AudioProcessingModule,
    filtro: Option<Filtro>,
    portao: Portao,
    /// O que saiu nos alto-falantes e ainda não foi contado ao cancelamento de eco.
    retorno: Vec<f32>,
    blocos: u32,
}

impl Tratamento {
    fn novo(ajustes: &AjustesDoMicrofone) -> Self {
        let tira_chiado = ajustes.supressao != Supressao::Desligada;
        Self {
            sem_eco: AudioProcessingModule::new(true, false, false, false),
            eco: Eco::default(),
            mistura: 1.,
            webrtc: AudioProcessingModule::new(false, true, true, tira_chiado),
            filtro: (ajustes.supressao == Supressao::Forte).then(Filtro::default),
            portao: Portao::novo(ajustes.corte),
            retorno: Vec::new(),
            blocos: 0,
        }
    }

    fn passar(&mut self, voz: &mut [f32; BLOCO]) {
        const DOIS_LADOS: usize = BLOCO * CANAIS;
        let (pedacos, _) = self.retorno.as_chunks::<DOIS_LADOS>();
        let inteiros = pedacos.len() * DOIS_LADOS;
        for pedaco in pedacos {
            self.eco.tocou(pedaco);
            let mut tocou: Vec<i16> = pedaco.iter().map(|a| em_16_bits(*a)).collect();
            let _ = self
                .sem_eco
                .process_reverse_stream(&mut tocou, TAXA as i32, CANAIS as i32);
        }
        self.retorno.drain(..inteiros);

        let havia = self.eco.existe();
        self.eco.ouviu(voz);
        let ha = self.eco.existe();
        if ha != havia {
            diario::anotar(if ha {
                "o que toca pode voltar pelo microfone: cancelamento de eco ligado"
            } else {
                "o que toca não volta pelo microfone: a voz passa sem o cancelamento de eco"
            });
        }
        let mut limpa = *voz;
        passar_por(&mut self.sem_eco, &mut limpa);
        let (alvo, passo) = (f32::from(u8::from(ha)), 1. / BLOCO as f32);
        for (amostra, limpa) in voz.iter_mut().zip(&limpa) {
            self.mistura += (alvo - self.mistura).clamp(-passo, passo);
            *amostra += (limpa - *amostra) * self.mistura;
        }
        passar_por(&mut self.webrtc, voz);
        if let Some(filtro) = &mut self.filtro {
            filtro.passar(voz);
        }
        self.portao.passar(voz);
        self.blocos = self.blocos.wrapping_add(1);
    }
}

fn passar_por(webrtc: &mut AudioProcessingModule, voz: &mut [f32; BLOCO]) {
    let mut em_16: Vec<i16> = voz.iter().map(|a| em_16_bits(*a)).collect();
    if webrtc.process_stream(&mut em_16, TAXA as i32, 1).is_ok() {
        for (para, de) in voz.iter_mut().zip(&em_16) {
            *para = f32::from(*de) / 32_768.;
        }
    }
}

fn em_16_bits(amostra: f32) -> i16 {
    (amostra.clamp(-1., 1.) * 32_767.) as i16
}

#[cfg(test)]
mod testes {
    use super::*;
    use som::nivel;

    /// Um barulho que muda o tempo todo, como fala: é nele que o cancelamento de eco aprende.
    struct Fala(u32, f32);

    impl Fala {
        fn bloco(&mut self, n: usize) -> [f32; BLOCO] {
            // Sílabas: um quarto de segundo alto, um quarto baixo.
            let forca = if (n / 25).is_multiple_of(2) {
                0.5
            } else {
                0.05
            };
            std::array::from_fn(|_| {
                self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let chiado = (self.0 >> 16) as f32 / 32_768. - 1.;
                self.1 += (chiado - self.1) * 0.2;
                self.1 * forca
            })
        }
    }

    /// O que sai na caixa de som volta no microfone, atrasado e mais baixo. Não pode ir para a call.
    #[test]
    fn o_que_toca_na_caixa_nao_volta_para_a_call() {
        let ajustes = AjustesDoMicrofone {
            supressao: Supressao::Desligada,
            corte: som::PISO,
            ..Default::default()
        };
        let mut tratamento = Tratamento::novo(&ajustes);
        let (mut fala, mut atras) = (Fala(7, 0.), std::collections::VecDeque::new());
        let (mut entrou, mut saiu) = (0., 0.);
        for n in 0..1_000 {
            let tocou = fala.bloco(n);
            tratamento
                .retorno
                .extend(tocou.iter().flat_map(|a| [*a, *a]));
            atras.push_back(tocou);
            // 50 ms da caixa até o microfone.
            let mut microfone = [0.; BLOCO];
            if atras.len() > 5 {
                microfone = atras.pop_front().unwrap().map(|a| a * 0.3);
            }
            let eco = nivel(&microfone);
            tratamento.passar(&mut microfone);
            if n >= 600 {
                entrou += eco / 400.;
                saiu += nivel(&microfone) / 400.;
            }
        }
        println!("eco: de {entrou:.1} para {saiu:.1} dB");
        assert!(saiu < entrou - 20., "de {entrou} para {saiu}");
    }

    /// O cancelamento tomava a minha voz pelo eco da do outro, e engolia metade dela.
    #[test]
    fn de_fone_falar_junto_com_o_outro_nao_engole_a_minha_voz() {
        let ajustes = AjustesDoMicrofone {
            supressao: Supressao::Desligada,
            corte: som::PISO,
            ..Default::default()
        };
        // Seis segundos de silêncio, dois só do outro, e então eu, com ele ainda falando ou não.
        let a_minha_voz = |ele_continua: bool| {
            let mut tratamento = Tratamento::novo(&ajustes);
            let (mut minha, mut dele) = (Fala(7, 0.), Fala(91, 0.));
            let mut saiu = 0.;
            for n in 0..1_200 {
                // Mais alta, porque a fala de verdade não tem buracos de um quarto de segundo.
                let fala = (600..800).contains(&n) || (ele_continua && n >= 800);
                let tocou = dele.bloco(n).map(|a| if fala { a * 3. } else { 0. });
                tratamento
                    .retorno
                    .extend(tocou.iter().flat_map(|a| [*a, *a]));
                let mut voz = if n < 800 {
                    [0.; BLOCO]
                } else {
                    minha.bloco(n * 3 / 5)
                };
                tratamento.passar(&mut voz);
                if n >= 900 {
                    saiu += nivel(&voz) / 300.;
                }
            }
            saiu
        };
        let (sozinha, junto) = (a_minha_voz(false), a_minha_voz(true));
        println!("a minha voz: sozinha {sozinha:.1} dB, junto com a do outro {junto:.1} dB");
        assert!(junto > sozinha - 1., "de {sozinha} para {junto}");
    }

    #[test]
    fn o_microfone_que_pisca_nao_vira_erro_na_tela() {
        let avisos = |ja_abriu, falhas| {
            let (eu, _) = mpsc::channel();
            let (noticias, mut recebidas) = tokio_mpsc::unbounded_channel();
            let mut voz = Voz::nova(eu, Saida::muda(), noticias, watch::channel(None).0);
            voz.ja_abriu = ja_abriu;
            (0..falhas).for_each(|_| voz.falhou("sumiu".into()));
            std::iter::from_fn(|| recebidas.try_recv().ok()).count()
        };
        assert_eq!(avisos(false, 1), 1, "o que nunca abriu se diz logo");
        assert_eq!(avisos(true, DE_NOVO.len() - 1), 0);
        assert_eq!(avisos(true, DE_NOVO.len()), 1, "o que não volta se diz");
    }

    /// Sem isto, quem ficou sem microfone numa call não era avisado na seguinte.
    #[test]
    fn na_proxima_call_a_falha_se_diz_de_novo() {
        let (eu, _) = mpsc::channel();
        let (noticias, mut recebidas) = tokio_mpsc::unbounded_channel();
        let mut voz = Voz::nova(eu, Saida::muda(), noticias, watch::channel(None).0);
        (0..6).for_each(|_| voz.falhou("sumiu".into()));
        while recebidas.try_recv().is_ok() {}
        voz.acertar();
        voz.falhou("sumiu".into());
        assert!(matches!(recebidas.try_recv(), Ok(Noticia::NaoAbre(_))));
    }

    #[test]
    fn sem_ninguem_precisando_o_microfone_nao_abre() {
        let (noticias, mut recebidas) = tokio_mpsc::unbounded_channel();
        let (medida, ve) = watch::channel(None);
        let microfone = Microfone::novo(Saida::muda(), noticias, medida).unwrap();
        microfone.ajustar(AjustesDoMicrofone::default());
        microfone.falar(false);
        microfone.encerrar();
        std::thread::sleep(Duration::from_millis(100));
        assert!(recebidas.try_recv().is_err(), "tentou abrir o aparelho");
        assert_eq!(*ve.borrow(), None);
    }
}
