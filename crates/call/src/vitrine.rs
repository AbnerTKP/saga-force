use nucleo::qualidade::caber;
use std::sync::{
    Mutex, MutexGuard, PoisonError,
    atomic::{AtomicU32, Ordering},
};
use tokio::sync::Notify;

/// Um quadro da live, pronto para a placa de vídeo: BGRA, sem folga no fim da linha.
pub struct Quadro {
    pub largura: u32,
    pub altura: u32,
    pub bgra: Vec<u8>,
}

/// O quadro mais novo, e só ele. Quem desenha devagar pula quadros em vez de acumular atraso.
#[derive(Default)]
pub struct Vitrine {
    quadro: Mutex<Option<Quadro>>,
    chegou: Notify,
    /// O espaço em cada lugar onde ela aparece.
    espaco: [[AtomicU32; 2]; 2],
}

/// A mesma imagem pode estar em dois lugares: na janela do app e por cima do jogo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Onde {
    NoApp,
    PorCima,
}

impl Vitrine {
    pub async fn proximo(&self) -> Quadro {
        loop {
            if let Some(quadro) = self.trancar().take() {
                return quadro;
            }
            self.chegou.notified().await;
        }
    }

    /// Em quantos pontos da tela a live aparece. O quadro já chega desse tamanho: mandar 1920 para
    /// a placa de vídeo e mostrar 800 custaria quase seis vezes a memória e a cópia.
    pub fn cabe_em(&self, onde: Onde, largura: u32, altura: u32) {
        let espaco = &self.espaco[onde as usize];
        espaco[0].store(largura, Ordering::Relaxed);
        espaco[1].store(altura, Ordering::Relaxed);
    }

    /// Saiu dali.
    pub fn sumiu(&self, onde: Onde) {
        self.cabe_em(onde, 0, 0);
    }

    pub fn a_vista(&self) -> bool {
        let (largura, altura) = self.espaco();
        largura > 0 && altura > 0
    }

    /// O maior dos dois lugares.
    pub(crate) fn espaco(&self) -> (u32, u32) {
        let de = |e: &[AtomicU32; 2]| {
            let [largura, altura] = e;
            (
                largura.load(Ordering::Relaxed),
                altura.load(Ordering::Relaxed),
            )
        };
        let (a, b) = (de(&self.espaco[0]), de(&self.espaco[1]));
        (a.0.max(b.0), a.1.max(b.1))
    }

    /// O tamanho em que um quadro deve ser entregue. Sem saber o espaço, o dele mesmo.
    pub fn medida(&self, original: (u32, u32)) -> (u32, u32) {
        if self.a_vista() {
            caber(original, self.espaco())
        } else {
            original
        }
    }

    pub(crate) fn por(&self, quadro: Quadro) {
        *self.trancar() = Some(quadro);
        self.chegou.notify_one();
    }

    /// Para ver a tela sem câmera nenhuma.
    pub fn mostrar_de_mentira(&self, quadro: Quadro) {
        self.por(quadro);
    }

    pub(crate) fn esvaziar(&self) {
        self.trancar().take();
    }

    fn trancar(&self) -> MutexGuard<'_, Option<Quadro>> {
        self.quadro.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_quadro_chega_do_tamanho_em_que_aparece() {
        let vitrine = Vitrine::default();
        assert_eq!(
            vitrine.medida((1920, 1080)),
            (1920, 1080),
            "antes de saber o espaço"
        );
        vitrine.cabe_em(Onde::NoApp, 792, 458);
        assert_eq!(vitrine.medida((1920, 1080)), (792, 444));
        vitrine.cabe_em(Onde::PorCima, 384, 216);
        assert_eq!(
            vitrine.medida((1920, 1080)),
            (792, 444),
            "vale o maior lugar"
        );
        vitrine.cabe_em(Onde::PorCima, 3840, 2160);
        assert_eq!(vitrine.medida((1920, 1080)), (1920, 1080), "não aumenta");
        vitrine.sumiu(Onde::PorCima);
        assert_eq!(vitrine.medida((1920, 1080)), (792, 444));
    }
}
