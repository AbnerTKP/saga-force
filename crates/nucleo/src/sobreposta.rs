//! A live por cima do jogo: onde a janela dela cabe, como ela estica e o atalho que a destrava.

use serde::{Deserialize, Serialize};

/// Em pontos da tela.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Lugar {
    pub x: f32,
    pub y: f32,
    pub largura: f32,
    pub altura: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quina {
    CimaEsquerda,
    CimaDireita,
    BaixoEsquerda,
    BaixoDireita,
}

impl Quina {
    pub const TODAS: [Self; 4] = [
        Self::CimaEsquerda,
        Self::CimaDireita,
        Self::BaixoEsquerda,
        Self::BaixoDireita,
    ];

    pub fn direita(self) -> bool {
        matches!(self, Self::CimaDireita | Self::BaixoDireita)
    }

    pub fn embaixo(self) -> bool {
        matches!(self, Self::BaixoEsquerda | Self::BaixoDireita)
    }
}

const NASCE: f32 = 384.;
/// Abaixo disto não se vê mais a live; acima, é o jogo que vira a janela pequena.
const LARGURA: std::ops::RangeInclusive<f32> = 192. ..=1920.;
/// A folga até as bordas da tela, ao nascer.
const FOLGA: f32 = 24.;

/// O atalho de fábrica.
pub const ATALHO: &str = "Control+Shift+O";

fn altura_de(largura: f32) -> f32 {
    (largura * 9. / 16.).round()
}

fn com_largura(largura: f32) -> (f32, f32) {
    let largura = largura.clamp(*LARGURA.start(), *LARGURA.end()).round();
    (largura, altura_de(largura))
}

/// Onde a janela abre. O lugar guardado pode ser de um monitor que não existe mais, e uma janela sem
/// moldura fora de toda tela não tem como voltar: nesse caso ela nasce de novo no canto da principal.
pub fn encaixar(guardado: Option<Lugar>, telas: &[Lugar], principal: Lugar) -> Lugar {
    let encosta = |l: &Lugar| {
        telas.iter().any(|t| {
            l.x + l.largura > t.x + 40.
                && l.x < t.x + t.largura - 40.
                && l.y + l.altura > t.y + 24.
                && l.y < t.y + t.altura - 24.
        })
    };
    let guardado = guardado.map(|l| {
        let (largura, altura) = com_largura(l.largura);
        Lugar {
            largura,
            altura,
            ..l
        }
    });
    guardado.filter(encosta).unwrap_or_else(|| {
        let (largura, altura) = com_largura(NASCE);
        Lugar {
            x: principal.x + principal.largura - largura - FOLGA,
            y: principal.y + FOLGA,
            largura,
            altura,
        }
    })
}

/// Puxar uma quina: a oposta fica parada, e a proporção manda.
pub fn esticar(inicio: Lugar, quina: Quina, (dx, dy): (f32, f32)) -> Lugar {
    let por_x = if quina.direita() { dx } else { -dx };
    let por_y = if quina.embaixo() { dy } else { -dy } * 16. / 9.;
    // Na diagonal, manda a direção em que o ponteiro andou mais.
    let cresce = if dy.abs() > dx.abs() { por_y } else { por_x };
    let (largura, altura) = com_largura(inicio.largura + cresce);
    let direita = inicio.x + inicio.largura;
    let embaixo = inicio.y + inicio.altura;
    Lugar {
        x: if quina.direita() {
            inicio.x
        } else {
            direita - largura
        },
        y: if quina.embaixo() {
            inicio.y
        } else {
            embaixo - altura
        },
        largura,
        altura,
    }
}

/// As teclas de apoio que estavam apertadas.
#[derive(Debug, Clone, Copy, Default)]
pub struct Apoio {
    pub control: bool,
    pub alt: bool,
    pub shift: bool,
    /// Win ou Command.
    pub sistema: bool,
}

const COM_NOME: [(&str, &str); 12] = [
    ("space", "Space"),
    ("tab", "Tab"),
    ("home", "Home"),
    ("end", "End"),
    ("insert", "Insert"),
    ("delete", "Delete"),
    ("pageup", "PageUp"),
    ("pagedown", "PageDown"),
    ("up", "Up"),
    ("down", "Down"),
    ("left", "Left"),
    ("right", "Right"),
];

fn nome_da_tecla(tecla: &str) -> Option<String> {
    let tecla = tecla.to_ascii_lowercase();
    let uma_letra = tecla.len() == 1 && tecla.as_bytes()[0].is_ascii_alphanumeric();
    let funcao = tecla.strip_prefix('f').and_then(|n| n.parse().ok());
    if uma_letra || funcao.is_some_and(|n: u8| (1..=24).contains(&n)) {
        return Some(tecla.to_ascii_uppercase());
    }
    let mut com_nome = COM_NOME.iter();
    let achada = com_nome.find(|(nome, _)| *nome == tecla);
    achada.map(|(_, nome)| (*nome).to_owned())
}

/// O atalho que se apertou, ou `None` enquanto não está inteiro. Sem tecla de apoio não vale: ele é do
/// sistema todo, e roubaria aquela tecla de qualquer programa.
pub fn atalho(apoio: Apoio, tecla: &str) -> Option<String> {
    let apoios = [
        (apoio.control, "Control"),
        (apoio.sistema, "Command"),
        (apoio.alt, "Alt"),
        (apoio.shift, "Shift"),
    ];
    let apoios = apoios.iter().filter(|(sim, _)| *sim).map(|(_, n)| *n);
    let apoios: Vec<_> = apoios.collect();
    if apoios.is_empty() {
        return None;
    }
    Some(format!("{}+{}", apoios.join("+"), nome_da_tecla(tecla)?))
}

pub fn como_se_le(atalho: &str) -> String {
    let mac = cfg!(target_os = "macos");
    let nomes = atalho.split('+').map(|p| match (p, mac) {
        ("Control", false) => "Ctrl",
        ("Control", true) => "⌃",
        ("Command", false) => "Win",
        ("Command", true) => "⌘",
        ("Alt", true) => "⌥",
        ("Shift", true) => "⇧",
        _ => p,
    });
    let nomes: Vec<_> = nomes.collect();
    nomes.join(if mac { "" } else { " + " })
}

#[cfg(test)]
mod testes {
    use super::*;

    const TELA: Lugar = Lugar {
        x: 0.,
        y: 0.,
        largura: 1920.,
        altura: 1080.,
    };

    fn lugar(x: f32, y: f32, largura: f32) -> Lugar {
        Lugar {
            x,
            y,
            largura,
            altura: altura_de(largura),
        }
    }

    #[test]
    fn nasce_no_canto_e_volta_onde_estava() {
        let canto = encaixar(None, &[TELA], TELA);
        assert_eq!(canto, lugar(1512., 24., 384.));
        let guardado = lugar(100., 200., 640.);
        assert_eq!(encaixar(Some(guardado), &[TELA], TELA), guardado);
        // Meio para fora da tela é de propósito.
        let meio_fora = lugar(-500., 200., 640.);
        assert_eq!(encaixar(Some(meio_fora), &[TELA], TELA), meio_fora);
    }

    #[test]
    fn de_um_monitor_que_sumiu_ela_volta_para_a_tela() {
        let sumido = lugar(2500., 100., 640.);
        assert_eq!(
            encaixar(Some(sumido), &[TELA], TELA),
            lugar(1512., 24., 384.)
        );
        let enorme = encaixar(Some(lugar(0., 0., 9000.)), &[TELA], TELA);
        assert_eq!((enorme.largura, enorme.altura), (1920., 1080.));
    }

    #[test]
    fn a_quina_oposta_fica_parada() {
        let inicio = lugar(100., 100., 640.);
        let maior = esticar(inicio, Quina::BaixoDireita, (160., 10.));
        assert_eq!(maior, lugar(100., 100., 800.));
        let puxada = esticar(inicio, Quina::CimaEsquerda, (-160., -10.));
        assert_eq!(puxada.largura, 800.);
        assert_eq!(puxada.x + puxada.largura, 740.);
        assert_eq!(puxada.y + puxada.altura, 460.);
        let menor = esticar(inicio, Quina::CimaEsquerda, (5000., 0.));
        assert_eq!(menor.largura, 192.);
        assert_eq!(menor.x + menor.largura, 740.);
    }

    #[test]
    fn o_atalho_precisa_de_uma_tecla_de_apoio() {
        let ctrl_shift = Apoio {
            control: true,
            shift: true,
            ..Default::default()
        };
        assert_eq!(atalho(ctrl_shift, "o").as_deref(), Some(ATALHO));
        assert_eq!(
            atalho(ctrl_shift, "f12").as_deref(),
            Some("Control+Shift+F12")
        );
        assert_eq!(
            atalho(ctrl_shift, "pageup").as_deref(),
            Some("Control+Shift+PageUp")
        );
        assert_eq!(atalho(Apoio::default(), "o"), None);
        assert_eq!(atalho(ctrl_shift, "shift"), None);
        assert_eq!(atalho(ctrl_shift, "f25"), None);
        assert_eq!(atalho(ctrl_shift, "ç"), None);
        if !cfg!(target_os = "macos") {
            assert_eq!(como_se_le(ATALHO), "Ctrl + Shift + O");
        }
    }
}
