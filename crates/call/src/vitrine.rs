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
    espaco: [AtomicU32; 2],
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
    pub fn cabe_em(&self, largura: u32, altura: u32) {
        self.espaco[0].store(largura, Ordering::Relaxed);
        self.espaco[1].store(altura, Ordering::Relaxed);
    }

    /// Saiu da tela.
    pub fn sumiu(&self) {
        self.cabe_em(0, 0);
    }

    pub fn a_vista(&self) -> bool {
        let (largura, altura) = self.espaco();
        largura > 0 && altura > 0
    }

    pub(crate) fn espaco(&self) -> (u32, u32) {
        (
            self.espaco[0].load(Ordering::Relaxed),
            self.espaco[1].load(Ordering::Relaxed),
        )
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
        vitrine.cabe_em(792, 458);
        assert_eq!(vitrine.medida((1920, 1080)), (792, 444));
        vitrine.cabe_em(3840, 2160);
        assert_eq!(vitrine.medida((1920, 1080)), (1920, 1080), "não aumenta");
    }
}
