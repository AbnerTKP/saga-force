//! Os GIFs que estão se mexendo. Cada um se abre quadro a quadro, só com o próximo já pronto: inteiro na
//! memória, um GIF comum da conversa passa de cem megas.

use crate::imagens::{Acervo, Chave, animados, preparar};
use futures::{SinkExt, StreamExt, channel::mpsc};
use gpui::{App, EntityId, RenderImage, Task, Window};
use image::{DynamicImage, Frame, RgbaImage};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::{Duration, Instant},
};

/// Quanto um GIF que saiu da tela ainda espera, aberto, por quem passou o mouse e já volta.
const ESPERA: Duration = Duration::from_secs(3);

struct Quadro {
    imagem: RgbaImage,
    demora: Duration,
}

struct Filme {
    agora: Option<Arc<RenderImage>>,
    /// A hora do quadro seguinte.
    troca: Instant,
    /// De onde vêm os quadros. Vazio enquanto se espera pelo próximo, ou se não há mais nenhum.
    rolo: Option<mpsc::Receiver<Quadro>>,
    espera: Option<Task<()>>,
    /// As telas que o mostram, a redesenhar quando ele muda.
    quem: HashSet<EntityId>,
    visto: Instant,
    /// Não é animado, ou não abriu: vale a imagem parada.
    nao_e: bool,
}

#[derive(Default)]
pub struct Filmes(HashMap<Chave, Filme>);

impl Filmes {
    /// Fecha os que o último desenho não mostrou.
    pub fn largar(&mut self, ultimo: Instant, agora: Instant) {
        self.0
            .retain(|_, f| f.visto >= ultimo || agora - f.visto < ESPERA);
    }
}

/// O quadro de agora. `None` se não há filme nenhum aqui, e `Some(None)` enquanto ele abre. Sem `anda`, ele
/// fica parado onde está.
pub fn quadro(
    chave: &Chave,
    anda: bool,
    window: &Window,
    cx: &App,
) -> Option<Option<Arc<RenderImage>>> {
    let acervo = cx.try_global::<Acervo>()?;
    let mut filmes = acervo.filmes.borrow_mut();
    let agora = Instant::now();
    if anda && !filmes.0.contains_key(chave) {
        let novo = Filme {
            agora: None,
            troca: agora,
            rolo: Some(abrir(acervo, chave.clone())),
            espera: None,
            quem: HashSet::new(),
            visto: agora,
            nao_e: false,
        };
        filmes.0.insert(chave.clone(), novo);
    }
    let filme = filmes.0.get_mut(chave)?;
    filme.visto = agora;
    if anda && !filme.nao_e {
        filme.quem.insert(window.current_view());
        if let Some(rolo) = filme.rolo.take() {
            filme.espera = Some(esperar(chave.clone(), rolo, filme.troca, cx));
        }
    }
    (!filme.nao_e).then(|| filme.agora.clone())
}

/// Espera o próximo quadro e a hora dele. Quem o mostra se redesenha e pede outro: sem ninguém olhando, ele
/// para sozinho.
fn esperar(chave: Chave, mut rolo: mpsc::Receiver<Quadro>, hora: Instant, cx: &App) -> Task<()> {
    cx.spawn(async move |cx| {
        let proximo = rolo.next().await;
        let falta = hora.saturating_duration_since(Instant::now());
        if !falta.is_zero() {
            cx.background_executor().timer(falta).await;
        }
        cx.update(|cx| {
            let quem = {
                let Some(acervo) = cx.try_global::<Acervo>() else {
                    return;
                };
                let mut filmes = acervo.filmes.borrow_mut();
                let Some(filme) = filmes.0.get_mut(&chave) else {
                    return;
                };
                if let Some(Quadro { imagem, demora }) = proximo {
                    filme.agora = Some(Arc::new(RenderImage::new([Frame::new(imagem)])));
                    // Depois de uma pausa ele segue daqui, em vez de correr atrás do atraso.
                    let agora = Instant::now();
                    let atrasou = agora - hora > demora;
                    filme.troca = if atrasou { agora } else { hora } + demora;
                    filme.rolo = Some(rolo);
                } else {
                    filme.nao_e = filme.agora.is_none();
                }
                std::mem::take(&mut filme.quem)
            };
            for tela in quem {
                cx.notify(tela);
            }
        });
    })
}

/// Cada GIF se abre numa linha de execução só dele, que passa quase todo o tempo parada e termina quando
/// ninguém mais quer os quadros.
fn abrir(acervo: &Acervo, chave: Chave) -> mpsc::Receiver<Quadro> {
    let (mut manda, rolo) = mpsc::channel(0);
    let buscar = acervo.buscar(&chave.url);
    let linha = std::thread::Builder::new().name("gif".into());
    let _ = linha.spawn(move || {
        let bytes = buscar().ok()?;
        rodar(&bytes, &chave, &mut manda)
    });
    rolo
}

/// Os quadros, um por vez, recomeçando no fim. Só volta quando não os querem mais.
fn rodar(bytes: &[u8], chave: &Chave, manda: &mut mpsc::Sender<Quadro>) -> Option<()> {
    // Um quadro só não é filme: o primeiro espera o segundo.
    let mut anterior = None;
    loop {
        let mut vieram = 0;
        for quadro in animados(bytes).ok()??.map_while(Result::ok) {
            vieram += 1;
            let demora = Duration::from(quadro.delay());
            let imagem = DynamicImage::ImageRgba8(quadro.into_buffer());
            let quadro = Quadro {
                imagem: preparar(imagem, chave.como),
                // Como os navegadores: quem não diz a demora, ou pede uma impossível, leva um décimo.
                demora: if demora <= Duration::from_millis(10) {
                    Duration::from_millis(100)
                } else {
                    demora
                },
            };
            if let Some(pronto) = anterior.replace(quadro) {
                futures::executor::block_on(manda.send(pronto)).ok()?;
            }
        }
        if vieram < 2 {
            return None;
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::imagens::{Como, testes::gif};

    fn chave() -> Chave {
        Chave {
            url: "a.gif".into(),
            como: Como::Caber(8, 8),
        }
    }

    #[test]
    fn o_filme_recomeca_e_para_quando_ninguem_o_quer() {
        let (mut manda, rolo) = mpsc::channel(0);
        let linha = std::thread::spawn(move || rodar(&gif(3), &chave(), &mut manda));
        let vermelho = |q: Quadro| q.imagem.get_pixel(4, 4).0 == [0, 0, 255, 255];
        let vistos: Vec<bool> =
            futures::executor::block_on(rolo.take(7).map(vermelho).collect::<Vec<_>>());
        assert_eq!(vistos, [false, true, false, false, true, false, false]);
        assert_eq!(linha.join().unwrap(), None);
    }

    #[test]
    fn um_quadro_so_nao_e_filme() {
        let (mut manda, mut rolo) = mpsc::channel(0);
        assert_eq!(rodar(&gif(1), &chave(), &mut manda), None);
        drop(manda);
        assert!(futures::executor::block_on(rolo.next()).is_none());
    }
}
