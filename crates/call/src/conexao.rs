//! Lê, de tempos em tempos, como vai o caminho até o servidor da voz.

use livekit::{
    participant::ConnectionQuality,
    prelude::{LocalAudioTrack, LocalParticipant},
    webrtc::stats::{IceCandidatePairState, RtcStats},
};
use nucleo::conexao::{Conexao, INTERVALO, Julgada, Leitura};
use tokio::sync::watch;

pub(crate) async fn acompanhar(
    voz: LocalAudioTrack,
    eu: LocalParticipant,
    conta: watch::Sender<Conexao>,
) {
    let mut relogio = tokio::time::interval(INTERVALO);
    loop {
        relogio.tick().await;
        let leitura = match voz.get_stats().await {
            Ok(tudo) => ler(&tudo),
            Err(_) => Leitura::default(),
        };
        let julgada = match eu.connection_quality() {
            ConnectionQuality::Excellent | ConnectionQuality::Good => Julgada::Boa,
            ConnectionQuality::Poor => Julgada::Fraca,
            ConnectionQuality::Lost => Julgada::Perdida,
        };
        conta.send_modify(|c| {
            c.guardar(leitura);
            c.julgada = julgada;
        });
    }
}

pub(crate) fn ler(tudo: &[RtcStats]) -> Leitura {
    let em_uso = tudo.iter().find_map(|e| match e {
        RtcStats::Transport(t) if !t.transport.selected_candidate_pair_id.is_empty() => {
            Some(t.transport.selected_candidate_pair_id.as_str())
        }
        _ => None,
    });
    let par = tudo.iter().find_map(|e| match e {
        RtcStats::CandidatePair(p) => {
            let vale = match em_uso {
                Some(id) => p.rtc.id == id,
                None => p.candidate_pair.state == Some(IceCandidatePairState::Succeeded),
            };
            let ida_e_volta = p.candidate_pair.current_round_trip_time;
            (vale && ida_e_volta > 0.).then_some(ida_e_volta)
        }
        _ => None,
    });
    let retorno = tudo.iter().find_map(|e| match e {
        RtcStats::RemoteInboundRtp(r) => Some(r),
        _ => None,
    });
    let enviados = tudo.iter().find_map(|e| match e {
        RtcStats::OutboundRtp(s) => Some(s.sent.packets_sent),
        _ => None,
    });
    let segundos = par.or_else(|| {
        let r = retorno?.remote_inbound.round_trip_time;
        (r > 0.).then_some(r)
    });
    Leitura {
        ping: segundos.map(|s| (s * 1_000.).round() as u32),
        enviados,
        perdidos: retorno.map(|r| r.received.packets_lost),
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use livekit::webrtc::stats::{CandidatePairStats, TransportStats};

    #[test]
    fn o_ping_e_o_do_caminho_em_uso() {
        let caminho = |id: &str, segundos| {
            let mut p = CandidatePairStats::default();
            p.rtc.id = id.into();
            p.candidate_pair.state = Some(IceCandidatePairState::Succeeded);
            p.candidate_pair.current_round_trip_time = segundos;
            RtcStats::CandidatePair(p)
        };
        let mut transporte = TransportStats::default();
        transporte.transport.selected_candidate_pair_id = "b".into();
        let tudo = [
            caminho("a", 0.4),
            caminho("b", 0.0215),
            RtcStats::Transport(transporte),
        ];
        assert_eq!(ler(&tudo).ping, Some(22));
        assert_eq!(ler(&tudo[..1]).ping, Some(400));
        assert_eq!(ler(&[]), Leitura::default());
    }
}
