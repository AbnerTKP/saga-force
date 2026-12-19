//! O quadro da live que flutua sobre o chat: onde ele pousa e como estica.

use crate::sobreposta::Quina;
use serde::{Deserialize, Serialize};

/// O espaço de que o quadro dispõe.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Area {
    pub largura: f32,
    pub altura: f32,
}

/// Onde o quadro está, contado do alto à esquerda da área.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Caixa {
    pub x: f32,
    pub y: f32,
    pub largura: f32,
}

/// Onde o quadro fica, contado do canto mais próximo. É isto que se guarda: quem o encostou à direita
/// quis dizer "colado na direita", e não "a 900 pontos da esquerda".
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pouso {
    pub dx: f32,
    pub dy: f32,
    pub de_direita: bool,
    pub de_baixo: bool,
    pub largura: f32,
}

/// Abaixo disto os controles não cabem; acima, já é a live grande, e para ela existe o palco.
const MENOR: f32 = 240.;
const MAIOR: f32 = 760.;
/// A barra dos controles, que não encolhe junto com a imagem.
pub const BARRA: f32 = 44.;
/// A que distância da borda o quadro cola nela ao ser solto.
const IMA: f32 = 28.;
const MARGEM: f32 = 16.;

impl Default for Pouso {
    /// Embaixo à direita, sem tapar o campo de escrever.
    fn default() -> Self {
        Self {
            dx: MARGEM,
            dy: 84.,
            de_direita: true,
            de_baixo: true,
            largura: 320.,
        }
    }
}

/// A imagem em 16:9 mais a barra.
pub fn altura_de(largura: f32) -> f32 {
    (largura * 9. / 16.).round() + BARRA
}

fn com_largura(largura: f32, area: Area) -> f32 {
    let teto = MAIOR.min(area.largura - MARGEM * 2.).max(MENOR);
    largura.clamp(MENOR, teto).round()
}

impl Caixa {
    /// Dentro da área, sem colar em nada: é o que vale enquanto se arrasta.
    pub fn presa(self, area: Area) -> Self {
        let largura = com_largura(self.largura, area);
        let cabe = |v: f32, tamanho: f32, todo: f32| v.min(todo - tamanho).max(0.).round();
        Self {
            x: cabe(self.x, largura, area.largura),
            y: cabe(self.y, altura_de(largura), area.altura),
            largura,
        }
    }

    /// Solto: escolhe o canto mais próximo e cola na borda se parou perto dela.
    pub fn pousar(self, area: Area) -> Pouso {
        let c = self.presa(area);
        let direita = area.largura - (c.x + c.largura);
        let baixo = area.altura - (c.y + altura_de(c.largura));
        let (de_direita, de_baixo) = (direita < c.x, baixo < c.y);
        let cola = |d: f32| if d < MARGEM + IMA { MARGEM } else { d };
        Pouso {
            dx: cola(if de_direita { direita } else { c.x }),
            dy: cola(if de_baixo { baixo } else { c.y }),
            de_direita,
            de_baixo,
            largura: c.largura,
        }
    }

    /// Puxar uma quina: a oposta fica parada, e a proporção manda.
    pub fn esticada(self, quina: Quina, (dx, dy): (f32, f32), area: Area) -> Self {
        let por_x = if quina.direita() { dx } else { -dx };
        let por_y = if quina.embaixo() { dy } else { -dy } * 16. / 9.;
        // Na diagonal, manda a direção em que o ponteiro andou mais.
        let cresce = if dy.abs() > dx.abs() { por_y } else { por_x };
        let largura = com_largura(self.largura + cresce, area);
        let subiu = altura_de(self.largura) - altura_de(largura);
        Self {
            x: if quina.direita() {
                self.x
            } else {
                self.x + self.largura - largura
            },
            y: if quina.embaixo() {
                self.y
            } else {
                self.y + subiu
            },
            largura,
        }
        .presa(area)
    }
}

impl Pouso {
    /// Onde desenhar agora, na área de hoje.
    pub fn na_tela(self, area: Area) -> Caixa {
        // O que veio estragado do disco não pode sumir com o quadro.
        let certo = [self.dx, self.dy, self.largura]
            .iter()
            .all(|v| v.is_finite());
        let p = if certo { self } else { Self::default() };
        let largura = com_largura(p.largura, area);
        let de = |longe: bool, d: f32, tamanho: f32, todo: f32| {
            if longe { todo - tamanho - d } else { d }
        };
        Caixa {
            x: de(p.de_direita, p.dx, largura, area.largura),
            y: de(p.de_baixo, p.dy, altura_de(largura), area.altura),
            largura,
        }
        .presa(area)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    const AREA: Area = Area {
        largura: 1000.,
        altura: 700.,
    };

    #[test]
    fn nasce_no_canto_e_continua_nele_quando_a_janela_muda() {
        let p = Pouso::default();
        let c = p.na_tela(AREA);
        assert_eq!((c.x, c.y, c.largura), (664., 392., 320.));
        let maior = Area {
            largura: 1400.,
            altura: 900.,
        };
        let c = p.na_tela(maior);
        assert_eq!((c.x, c.y), (1064., 592.));
    }

    #[test]
    fn solto_perto_da_borda_cola_e_longe_fica_onde_esta() {
        let solta = |x, y| {
            let largura = 320.;
            Caixa { x, y, largura }.pousar(AREA)
        };
        let p = solta(30., 10.);
        assert_eq!(
            (p.dx, p.dy, p.de_direita, p.de_baixo),
            (16., 16., false, false)
        );
        let p = solta(500., 100.);
        assert_eq!(
            (p.dx, p.dy, p.de_direita, p.de_baixo),
            (180., 100., true, false)
        );
        // Fora da área, volta para dentro dela.
        let p = solta(5000., 5000.);
        assert_eq!(
            (p.dx, p.dy, p.de_direita, p.de_baixo),
            (16., 16., true, true)
        );
        assert_eq!(p.na_tela(AREA).pousar(AREA), p);
    }

    #[test]
    fn puxando_uma_quina_a_oposta_fica_parada() {
        let c = Caixa {
            x: 400.,
            y: 300.,
            largura: 320.,
        };
        let maior = c.esticada(Quina::CimaEsquerda, (-160., 0.), AREA);
        assert_eq!((maior.x, maior.largura), (240., 480.));
        assert_eq!(maior.y + altura_de(480.), c.y + altura_de(320.));
        let maior = c.esticada(Quina::BaixoDireita, (0., 45.), AREA);
        assert_eq!((maior.x, maior.y, maior.largura), (400., 300., 400.));
        // Nem pequeno demais, nem maior que a área.
        let c = Caixa { x: 0., y: 0., ..c };
        let menor = c.esticada(Quina::BaixoDireita, (-900., 0.), AREA);
        assert_eq!(menor.largura, MENOR);
        let maior = c.esticada(Quina::BaixoDireita, (2000., 0.), AREA);
        assert_eq!(maior.largura, MAIOR);
    }

    #[test]
    fn um_pouso_estragado_volta_ao_canto() {
        let p = Pouso {
            dx: f32::NAN,
            ..Pouso::default()
        };
        assert_eq!(p.na_tela(AREA), Pouso::default().na_tela(AREA));
        let da_saga = r#"{"dx":16,"dy":84,"deDireita":true,"deBaixo":true,"largura":320}"#;
        let lido: Pouso = serde_json::from_str(da_saga).unwrap();
        assert_eq!(lido, Pouso::default());
    }
}
