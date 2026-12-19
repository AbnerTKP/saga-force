//! O que se anota da call, para depois se saber por que algo não foi ouvido nem visto. Vai pelo `log`, com
//! o alvo `call`, e onde guardar é com o app. Nunca leva o nome de ninguém nem o título de uma janela.

use crate::{Estado, Situacao, conexao};
use livekit::webrtc::stats::{QualityLimitationReason, RtcStats};
use nucleo::conexao::porcento;
use std::time::{Duration, Instant};

/// Quando medir cada faixa: logo que ela começa, a cada minuto no começo, e depois de vez em quando. O
/// registro é curto, e uma tarde de call não pode empurrar para fora o que deu errado.
const PRIMEIRA: Duration = Duration::from_secs(10);
const NO_COMECO: Duration = Duration::from_secs(60);
const DEPOIS: Duration = Duration::from_secs(300);
const VEZES_NO_COMECO: usize = 5;

pub(crate) fn anotar(texto: impl std::fmt::Display) {
    log::info!(target: "call", "{texto}");
}

/// Uma linha para cada coisa que mudou entre dois estados da call.
pub(crate) fn mudancas(antes: &Estado, agora: &Estado) -> Vec<String> {
    let mut linhas = Vec::new();
    let estava = matches!(antes.situacao, Situacao::Dentro | Situacao::Voltando);
    if agora.situacao != antes.situacao {
        match agora.situacao {
            Situacao::Dentro if estava => linhas.push("voltou".into()),
            Situacao::Dentro => linhas.push("entrou".into()),
            Situacao::Voltando => linhas.push("a conexão caiu, e ele tenta voltar".into()),
            Situacao::Fora if estava => linhas.push("saiu".into()),
            Situacao::Fora | Situacao::Entrando => {}
        }
    }
    let (eram, sao) = (antes.pessoas.len(), agora.pessoas.len());
    if sao != eram && sao > 0 {
        linhas.push(format!("pessoas na call: {sao}"));
    }
    for (o_que, era, e) in [
        ("microfone aberto", antes.microfone, agora.microfone),
        ("sem fone", antes.surdo, agora.surdo),
        ("transmitindo", antes.transmitindo, agora.transmitindo),
        ("câmera ligada", antes.camera, agora.camera),
        (
            "assistindo a uma live",
            antes.assistindo.is_some(),
            agora.assistindo.is_some(),
        ),
    ] {
        if e != era {
            linhas.push(format!("{o_que}: {}", if e { "sim" } else { "não" }));
        }
    }
    // Da entrada que não deu certo quem fala é quem tentou, que sabe quantas vezes já foram.
    let nao_entrou = agora.situacao == Situacao::Fora && agora.tentativas != antes.tentativas;
    if let Some(aviso) = agora.aviso.as_ref().filter(|_| !nao_entrou)
        && agora.aviso != antes.aviso
    {
        linhas.push(format!("aviso: {aviso}"));
    }
    linhas
}

/// Sem rede, tenta-se a noite inteira: anotam-se a primeira, a segunda, a quarta, a oitava.
pub(crate) fn vale_anotar(vez: u32) -> bool {
    vez.is_power_of_two()
}

/// O que uma faixa já mandou ou recebeu desde que começou.
#[derive(Debug, Clone, Default, PartialEq)]
struct Andamento {
    ping: Option<u32>,
    /// O tamanho da imagem. O som não tem.
    imagem: Option<(u32, u32)>,
    quadros: u64,
    /// Os que a captura entregou, e quanto se gastou comprimindo os que saíram, em segundos.
    capturados: u64,
    comprimidos: u64,
    comprimindo: f64,
    travadas: u32,
    bytes: u64,
    pacotes: u64,
    perdidos: i64,
    /// A soma do quadrado do som, e por quanto tempo.
    energia: f64,
    duracao: f64,
    amostras: u64,
    remendadas: u64,
    /// O que impede a imagem de sair melhor, e quem a comprime.
    segura: Option<&'static str>,
    codificador: String,
}

fn ler(tudo: &[RtcStats]) -> Andamento {
    let mut a = Andamento {
        ping: conexao::ler(tudo).ping,
        ..Default::default()
    };
    for medida in tudo {
        match medida {
            RtcStats::OutboundRtp(s) => {
                a.bytes += s.sent.bytes_sent;
                a.pacotes += s.sent.packets_sent;
                let o = &s.outbound;
                // A câmera vai em mais de um tamanho: conta-se o maior.
                let tamanho = (o.frame_width, o.frame_height);
                if s.stream.kind == "video" && a.imagem.is_none_or(|i| tamanho > i) {
                    a.imagem = Some(tamanho);
                    a.quadros = o.frames_sent.into();
                    a.comprimidos = o.frames_encoded.into();
                    a.comprimindo = o.total_encode_time;
                    a.codificador.clone_from(&o.encoder_implementation);
                    a.segura = match o.quality_limitation_reason {
                        QualityLimitationReason::Cpu => Some("pelo processador"),
                        QualityLimitationReason::Bandwidth => Some("pela internet"),
                        QualityLimitationReason::Other => Some("por outra coisa"),
                        QualityLimitationReason::None => None,
                    };
                }
            }
            RtcStats::RemoteInboundRtp(r) => a.perdidos += r.received.packets_lost,
            RtcStats::MediaSource(m) if m.source.kind == "audio" => {
                a.energia = m.audio.total_audio_energy;
                a.duracao = m.audio.total_samples_duration;
            }
            RtcStats::MediaSource(m) if m.source.kind == "video" => {
                a.capturados = m.video.frames.into();
            }
            RtcStats::InboundRtp(r) => {
                let i = &r.inbound;
                a.bytes += i.bytes_received;
                a.pacotes += r.received.packets_received;
                a.perdidos += r.received.packets_lost;
                if r.stream.kind == "video" {
                    a.imagem = Some((i.frame_width, i.frame_height));
                    a.quadros = i.frames_decoded.into();
                    a.travadas = i.freeze_count;
                } else {
                    a.energia = i.total_audio_energy;
                    a.duracao = i.total_samples_duration;
                    a.amostras = i.total_samples_received;
                    // O silêncio que o outro lado nem manda também se conta como remendo.
                    a.remendadas = i
                        .concealed_samples
                        .saturating_sub(i.silent_concealed_samples);
                }
            }
            _ => {}
        }
    }
    a
}

impl Andamento {
    /// Como foi daquela leitura até esta.
    fn desde(&self, antes: &Self, tempo: Duration) -> String {
        let segundos = tempo.as_secs_f64().max(0.001);
        let mut partes = Vec::new();
        if let Some((largura, altura)) = self.imagem {
            let quadros = self.quadros.saturating_sub(antes.quadros) as f64 / segundos;
            partes.push(format!("{largura}x{altura} a {quadros:.0} quadros"));
        }
        let capturados = self.capturados.saturating_sub(antes.capturados);
        if capturados > 0 {
            let passo = capturados as f64 / segundos;
            partes.push(format!("capturados {passo:.0}"));
        }
        let comprimidos = self.comprimidos.saturating_sub(antes.comprimidos);
        if comprimidos > 0 {
            let gasto = (self.comprimindo - antes.comprimindo) / comprimidos as f64;
            partes.push(format!("{:.0} ms para comprimir cada um", gasto * 1_000.));
        }
        let bits = self.bytes.saturating_sub(antes.bytes) as f64 * 8. / segundos;
        partes.push(format!("{:.0} kb/s", bits / 1_000.));
        let andou = self.pacotes.saturating_sub(antes.pacotes);
        let perdidos = (self.perdidos - antes.perdidos).max(0) as u64;
        if andou + perdidos > 0 {
            let perda = perdidos as f32 / (andou + perdidos) as f32;
            partes.push(format!("perda {}", porcento(perda)));
        }
        let duracao = self.duracao - antes.duracao;
        if self.imagem.is_none() && duracao > 0. {
            let forca = (self.energia - antes.energia) / duracao;
            partes.push(if forca > 1e-9 {
                format!("som em {:.0} dB", 10. * forca.log10())
            } else {
                "em silêncio".into()
            });
        }
        let amostras = self.amostras.saturating_sub(antes.amostras);
        if amostras > 0 {
            let remendadas = self.remendadas.saturating_sub(antes.remendadas);
            let parte = remendadas as f32 / amostras as f32;
            partes.push(format!("remendado {}", porcento(parte)));
        }
        let travadas = self.travadas.saturating_sub(antes.travadas);
        if travadas > 0 {
            partes.push(format!("travou {travadas} vez(es)"));
        }
        if let Some(segura) = self.segura {
            partes.push(format!("segurada {segura}"));
        }
        if !self.codificador.is_empty() {
            partes.push(format!("por {}", self.codificador));
        }
        if let Some(ping) = self.ping {
            partes.push(format!("ping {ping} ms"));
        }
        partes.join(", ")
    }
}

/// Anota, de tempos em tempos, como vai uma faixa. Acaba quando quem a tem larga a tarefa.
pub(crate) async fn acompanhar<F, E>(o_que: String, medir: impl Fn() -> F)
where
    F: Future<Output = Result<Vec<RtcStats>, E>>,
{
    let mut antes = Andamento::default();
    let mut quando = Instant::now();
    let no_comeco = std::iter::repeat_n(NO_COMECO, VEZES_NO_COMECO);
    let esperas = std::iter::once(PRIMEIRA).chain(no_comeco);
    for espera in esperas.chain(std::iter::repeat(DEPOIS)) {
        tokio::time::sleep(espera).await;
        let Ok(tudo) = medir().await else { continue };
        let agora = ler(&tudo);
        anotar(format!(
            "{o_que}: {}",
            agora.desde(&antes, quando.elapsed())
        ));
        (antes, quando) = (agora, Instant::now());
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::Pessoa;
    use livekit::webrtc::stats::{InboundRtpStats, MediaSourceStats, OutboundRtpStats};

    #[test]
    fn cada_mudanca_vira_uma_linha_sem_nome_de_ninguem() {
        let fora = Estado {
            microfone: true,
            ..Default::default()
        };
        let pessoa = |nome: &str| Pessoa {
            nome: nome.into(),
            ..Default::default()
        };
        let dentro = Estado {
            situacao: Situacao::Dentro,
            pessoas: vec![pessoa("Ana"), pessoa("Beto")],
            tentativas: 1,
            ..fora.clone()
        };
        assert_eq!(mudancas(&fora, &dentro), ["entrou", "pessoas na call: 2"]);
        assert!(mudancas(&dentro, &dentro).is_empty());
        let mudo = Estado {
            microfone: false,
            assistindo: Some("u2".into()),
            aviso: Some("Transmitindo, mas sem o som".into()),
            ..dentro.clone()
        };
        assert_eq!(
            mudancas(&dentro, &mudo),
            [
                "microfone aberto: não",
                "assistindo a uma live: sim",
                "aviso: Transmitindo, mas sem o som"
            ]
        );
        let caindo = Estado {
            situacao: Situacao::Voltando,
            ..dentro.clone()
        };
        assert_eq!(
            mudancas(&dentro, &caindo),
            ["a conexão caiu, e ele tenta voltar"]
        );
        assert_eq!(mudancas(&caindo, &dentro), ["voltou"]);
        assert_eq!(mudancas(&dentro, &fora), ["saiu"]);
    }

    #[test]
    fn a_entrada_que_falha_nao_se_anota_duas_vezes() {
        let entrando = Estado {
            situacao: Situacao::Entrando,
            ..Default::default()
        };
        let falhou = Estado {
            tentativas: 1,
            aviso: Some("Não consegui entrar na call: sem rede".into()),
            ..Default::default()
        };
        assert!(mudancas(&Estado::default(), &entrando).is_empty());
        assert!(mudancas(&entrando, &falhou).is_empty());
        let anotadas: Vec<u32> = (1..20).filter(|v| vale_anotar(*v)).collect();
        assert_eq!(anotadas, [1, 2, 4, 8, 16]);
    }

    #[test]
    fn a_live_que_sai_diz_tamanho_passo_e_o_que_a_segura() {
        let mut tela = OutboundRtpStats::default();
        tela.stream.kind = "video".into();
        tela.sent.bytes_sent = 7_500_000;
        tela.sent.packets_sent = 6_000;
        tela.outbound.frame_width = 1920;
        tela.outbound.frame_height = 1080;
        tela.outbound.frames_sent = 580;
        tela.outbound.frames_encoded = 580;
        tela.outbound.total_encode_time = 8.7;
        tela.outbound.encoder_implementation = "OpenH264".into();
        tela.outbound.quality_limitation_reason = QualityLimitationReason::Cpu;
        let mut fonte = MediaSourceStats::default();
        fonte.source.kind = "video".into();
        fonte.video.frames = 600;
        let lida = ler(&[RtcStats::OutboundRtp(tela), RtcStats::MediaSource(fonte)]);
        assert_eq!(
            lida.desde(&Andamento::default(), Duration::from_secs(10)),
            "1920x1080 a 58 quadros, capturados 60, 15 ms para comprimir cada um, 6000 kb/s, \
             perda 0,0%, segurada pelo processador, por OpenH264"
        );
    }

    #[test]
    fn da_voz_se_sabe_se_havia_som() {
        let mut fonte = MediaSourceStats::default();
        fonte.source.kind = "audio".into();
        fonte.audio.total_samples_duration = 10.;
        let calada = ler(&[RtcStats::MediaSource(fonte.clone())]);
        let tempo = Duration::from_secs(10);
        let nada = Andamento::default();
        assert_eq!(calada.desde(&nada, tempo), "0 kb/s, em silêncio");
        fonte.audio.total_audio_energy = 0.01;
        let falando = ler(&[RtcStats::MediaSource(fonte)]);
        assert_eq!(falando.desde(&nada, tempo), "0 kb/s, som em -30 dB");

        let mut chega = InboundRtpStats::default();
        chega.stream.kind = "audio".into();
        chega.received.packets_received = 95;
        chega.received.packets_lost = 5;
        chega.inbound.bytes_received = 40_000;
        chega.inbound.total_samples_received = 1_000;
        chega.inbound.concealed_samples = 120;
        chega.inbound.silent_concealed_samples = 100;
        let lida = ler(&[RtcStats::InboundRtp(chega)]);
        assert_eq!(
            lida.desde(&nada, tempo),
            "32 kb/s, perda 5,0%, remendado 2,0%"
        );
        // Da segunda vez em diante conta-se só o que andou.
        assert_eq!(lida.desde(&lida, tempo), "0 kb/s");
    }
}
