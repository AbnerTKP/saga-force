use std::sync::{Mutex, MutexGuard, PoisonError};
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

    pub(crate) fn por(&self, quadro: Quadro) {
        *self.trancar() = Some(quadro);
        self.chegou.notify_one();
    }

    pub(crate) fn esvaziar(&self) {
        self.trancar().take();
    }

    fn trancar(&self) -> MutexGuard<'_, Option<Quadro>> {
        self.quadro.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
