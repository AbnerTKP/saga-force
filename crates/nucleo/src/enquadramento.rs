//! Que pedaço da foto ou da capa aparece.

use crate::protocolo::Enquadramento;

pub const ZOOM_MAXIMO: f32 = 4.;

impl Default for Enquadramento {
    fn default() -> Self {
        Self {
            x: 50.,
            y: 50.,
            zoom: 1.,
        }
    }
}

impl Enquadramento {
    pub fn limpo(self) -> Self {
        let ou = |v: f32, padrao| if v.is_finite() { v } else { padrao };
        Self {
            x: ou(self.x, 50.).clamp(0., 100.),
            y: ou(self.y, 50.).clamp(0., 100.),
            zoom: ou(self.zoom, 1.).clamp(1., ZOOM_MAXIMO),
        }
    }

    /// Onde desenhar a imagem inteira para o pedaço certo cair dentro da caixa: canto e tamanho,
    /// em relação à caixa.
    pub fn na_caixa(self, imagem: (f32, f32), caixa: (f32, f32)) -> ((f32, f32), (f32, f32)) {
        let e = self.limpo();
        let escala = (caixa.0 / imagem.0).max(caixa.1 / imagem.1) * e.zoom;
        let tamanho = (imagem.0 * escala, imagem.1 * escala);
        let canto = (
            (caixa.0 - tamanho.0) * e.x / 100.,
            (caixa.1 - tamanho.1) * e.y / 100.,
        );
        (canto, tamanho)
    }

    /// Arrastar a imagem para a direita mostra o que estava à esquerda.
    pub fn arrastado(self, delta: (f32, f32), caixa: (f32, f32)) -> Self {
        if caixa.0 <= 0. || caixa.1 <= 0. {
            return self;
        }
        Self {
            x: self.x - delta.0 / caixa.0 * 100.,
            y: self.y - delta.1 / caixa.1 * 100.,
            zoom: self.zoom,
        }
        .limpo()
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_imagem_cobre_a_caixa_no_ponto_escolhido() {
        let na_caixa =
            |x, y, zoom| Enquadramento { x, y, zoom }.na_caixa((400., 200.), (100., 100.));
        assert_eq!(na_caixa(50., 50., 1.), ((-50., 0.), (200., 100.)));
        assert_eq!(na_caixa(0., 50., 1.).0, (0., 0.));
        assert_eq!(na_caixa(100., 100., 2.), ((-300., -100.), (400., 200.)));
    }

    #[test]
    fn valor_estragado_vira_o_do_meio() {
        let e = Enquadramento {
            x: f32::NAN,
            y: 900.,
            zoom: 0.,
        };
        let limpo = e.limpo();
        assert_eq!((limpo.x, limpo.y, limpo.zoom), (50., 100., 1.));
        let arrastado = Enquadramento::default().arrastado((50., 0.), (100., 100.));
        assert_eq!(arrastado.x, 0.);
    }
}
