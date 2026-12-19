//! Como vai a conexão da voz: o que se guarda do último minuto e como isso vira cor e frase.
//! Um sinal que mente é pior que sinal nenhum, porque manda procurar problema onde não há.

use crate::tema::{self, Cor};
use std::time::Duration;

pub const INTERVALO: Duration = Duration::from_secs(2);
/// Um minuto de leituras.
pub const AMOSTRAS: usize = 30;

/// O que se leu de uma vez. Os pacotes são contados desde o começo da call.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Leitura {
    /// Ida e volta até o servidor da voz, em milissegundos.
    pub ping: Option<u32>,
    pub enviados: Option<u64>,
    pub perdidos: Option<i64>,
}

/// O que o LiveKit acha da conexão. Ele enxerga pacote perdido; o ping enxerga distância.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Julgada {
    #[default]
    NaoSeSabe,
    Boa,
    Fraca,
    Perdida,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Conexao {
    leituras: Vec<Leitura>,
    pub julgada: Julgada,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Estado {
    Medindo,
    Boa,
    Instavel,
    Ruim,
}

impl Estado {
    pub fn nome(self) -> &'static str {
        match self {
            Self::Medindo => "Medindo",
            Self::Boa => "Boa",
            Self::Instavel => "Instável",
            Self::Ruim => "Ruim",
        }
    }

    pub fn cor(self) -> Cor {
        match self {
            Self::Medindo => tema::TEXTO_APAGADO,
            Self::Boa => tema::VERDE_TEXTO,
            Self::Instavel => tema::AMBAR,
            Self::Ruim => tema::ACENTO,
        }
    }

    /// Quantas das três barrinhas acendem.
    pub fn barras(self) -> usize {
        match self {
            Self::Medindo => 0,
            Self::Ruim => 1,
            Self::Instavel => 2,
            Self::Boa => 3,
        }
    }
}

impl Conexao {
    pub fn guardar(&mut self, nova: Leitura) {
        self.leituras.push(nova);
        // Uma a mais: a perda é a diferença entre a primeira e a última.
        let sobra = self.leituras.len().saturating_sub(AMOSTRAS + 1);
        self.leituras.drain(..sobra);
    }

    /// Os pings do último minuto, do mais velho ao mais novo.
    pub fn pings(&self) -> Vec<u32> {
        let todos: Vec<_> = self.leituras.iter().filter_map(|l| l.ping).collect();
        todos[todos.len().saturating_sub(AMOSTRAS)..].to_vec()
    }

    pub fn agora(&self) -> Option<u32> {
        self.leituras.last()?.ping
    }

    pub fn media(&self) -> Option<u32> {
        let pings = self.pings();
        let quantos = pings.len() as f32;
        (quantos > 0.).then(|| (pings.iter().sum::<u32>() as f32 / quantos).round() as u32)
    }

    pub fn pior(&self) -> Option<u32> {
        self.pings().into_iter().max()
    }

    /// Que parte do meu som se perdeu neste minuto. A perda de meia hora atrás não diz nada de
    /// agora, e por isso se conta só o que andou dentro da janela.
    pub fn perda(&self) -> Option<f32> {
        let contadas = self
            .leituras
            .iter()
            .filter_map(|l| l.enviados.zip(l.perdidos));
        let contadas: Vec<_> = contadas.collect();
        let [primeira, .., ultima] = contadas[..] else {
            return None;
        };
        let enviados = ultima.0.saturating_sub(primeira.0) as f32;
        let perdidos = (ultima.1 - primeira.1).max(0) as f32;
        Some(if enviados + perdidos > 0. {
            perdidos / (enviados + perdidos)
        } else {
            0.
        })
    }

    /// Vale a pior das duas leituras: mostrar verde porque um dos lados está bom seria mentir.
    pub fn estado(&self) -> Estado {
        match (self.julgada, self.agora()) {
            (Julgada::Perdida, _) => Estado::Ruim,
            (Julgada::NaoSeSabe, None) => Estado::Medindo,
            (_, Some(250..)) => Estado::Ruim,
            (Julgada::Fraca, _) | (_, Some(100..)) => Estado::Instavel,
            _ => Estado::Boa,
        }
    }

    /// Onde procurar o problema, quando dá para saber.
    pub fn conselho(&self, servidor: Option<u32>) -> Option<&'static str> {
        let voz = self.agora();
        if servidor.is_some_and(|s| s >= 250 && voz.is_none_or(|voz| s >= 2 * voz)) {
            return Some(
                "O servidor está demorando mais que a sua internet: o aperto é do lado de lá, \
                 não aí.",
            );
        }
        self.perda().filter(|p| *p >= 0.02).map(|_| {
            "Parte do seu som está se perdendo no caminho. Costuma ser Wi-Fi fraco ou a internet \
             daí."
        })
    }
}

/// Quanto vale o alto do gráfico, com folga e em número redondo.
pub fn topo_do_grafico(pings: &[u32]) -> u32 {
    let maior = pings.iter().max().copied().unwrap_or_default() as f32 * 1.15;
    ((maior / 50.).ceil() as u32 * 50).max(150)
}

pub fn porcento(fracao: f32) -> String {
    format!("{:.1}%", fracao * 100.).replace('.', ",")
}

#[cfg(test)]
mod testes {
    use super::*;

    fn com(pings: &[Option<u32>]) -> Conexao {
        let mut c = Conexao::default();
        for ping in pings {
            c.guardar(Leitura {
                ping: *ping,
                ..Default::default()
            });
        }
        c
    }

    #[test]
    fn a_pior_das_duas_leituras_manda() {
        assert_eq!(com(&[]).estado(), Estado::Medindo);
        assert_eq!(com(&[Some(20)]).estado(), Estado::Boa);
        assert_eq!(com(&[Some(100)]).estado(), Estado::Instavel);
        assert_eq!(com(&[Some(250)]).estado(), Estado::Ruim);
        let mut c = com(&[Some(20)]);
        c.julgada = Julgada::Fraca;
        assert_eq!(c.estado(), Estado::Instavel);
        c.julgada = Julgada::Perdida;
        assert_eq!(c.estado(), Estado::Ruim);
        // Sem ping ainda, mas o LiveKit já disse que vai bem.
        let mut sem = com(&[None]);
        sem.julgada = Julgada::Boa;
        assert_eq!(sem.estado(), Estado::Boa);
    }

    #[test]
    fn so_o_ultimo_minuto_conta() {
        let mut c = com(&vec![Some(900); 40]);
        for _ in 0..AMOSTRAS {
            c.guardar(Leitura {
                ping: Some(30),
                ..Default::default()
            });
        }
        assert_eq!((c.media(), c.pior()), (Some(30), Some(30)));
        assert_eq!(c.pings().len(), AMOSTRAS);
    }

    #[test]
    fn a_perda_e_a_do_que_andou() {
        let mut c = Conexao::default();
        assert_eq!(c.perda(), None);
        for (enviados, perdidos) in [(1_000, 500), (1_490, 510)] {
            c.guardar(Leitura {
                enviados: Some(enviados),
                perdidos: Some(perdidos),
                ..Default::default()
            });
        }
        assert_eq!(c.perda(), Some(0.02));
        assert_eq!(porcento(0.02), "2,0%");
        assert!(c.conselho(None).unwrap().contains("Wi-Fi"));
        // O servidor lento vem antes: mexer no Wi-Fi não adiantaria nada.
        assert!(c.conselho(Some(300)).unwrap().contains("lado de lá"));
    }

    #[test]
    fn o_grafico_tem_folga_em_cima() {
        assert_eq!(topo_do_grafico(&[20, 30]), 150);
        assert_eq!(topo_do_grafico(&[200]), 250);
    }
}
