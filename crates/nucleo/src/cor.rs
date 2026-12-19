//! A cor escolhida à mão: matiz, saturação e brilho, e a ida e volta para o `#rrggbb`.

/// O matiz em voltas, de 0 a 1; a saturação e o brilho, também de 0 a 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cor {
    pub matiz: f32,
    pub saturacao: f32,
    pub brilho: f32,
}

impl Cor {
    pub fn de_rgb(rgb: u32) -> Self {
        let [_, r, g, b] = rgb.to_be_bytes().map(|c| f32::from(c) / 255.);
        let (maior, menor) = (r.max(g).max(b), r.min(g).min(b));
        let vao = maior - menor;
        let matiz = if vao == 0. {
            0.
        } else if maior == r {
            ((g - b) / vao).rem_euclid(6.)
        } else if maior == g {
            (b - r) / vao + 2.
        } else {
            (r - g) / vao + 4.
        };
        Self {
            matiz: matiz / 6.,
            saturacao: if maior == 0. { 0. } else { vao / maior },
            brilho: maior,
        }
    }

    pub fn rgb(self) -> u32 {
        let canal = |volta: f32| {
            let k = (volta + self.matiz * 6.).rem_euclid(6.);
            let tira = k.min(4. - k).clamp(0., 1.);
            let v = self.brilho * (1. - self.saturacao * tira);
            (v * 255.).round() as u32
        };
        canal(5.) << 16 | canal(3.) << 8 | canal(1.)
    }

    /// A cor do matiz, cheia.
    pub fn pura(self) -> u32 {
        Self {
            saturacao: 1.,
            brilho: 1.,
            ..self
        }
        .rgb()
    }

    pub fn texto(self) -> String {
        format!("#{:06x}", self.rgb())
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn vai_e_volta_sem_mudar_a_cor() {
        for rgb in [
            0xff0000, 0x00ff00, 0x0000ff, 0xffffff, 0x000000, 0xe0a233, 0x4a8fe7, 0xec4899,
            0x99aab5, 0x010203,
        ] {
            let volta = Cor::de_rgb(rgb).rgb();
            assert_eq!(volta, rgb, "{rgb:06x} virou {volta:06x}");
        }
        assert_eq!(Cor::de_rgb(0x4a8fe7).texto(), "#4a8fe7");
    }

    #[test]
    fn o_matiz_da_a_volta() {
        let com = |matiz| Cor {
            matiz,
            saturacao: 1.,
            brilho: 1.,
        };
        assert_eq!(com(0.).rgb(), 0xff0000);
        assert_eq!(com(1.).rgb(), 0xff0000);
        assert_eq!(com(1. / 3.).rgb(), 0x00ff00);
        assert_eq!(com(0.5).rgb(), 0x00ffff);
        assert_eq!(Cor::de_rgb(0x800000).pura(), 0xff0000);
    }
}
