//! A versão nova: perguntar por ela, baixar e trocar. Quem entrega é o servidor, que já se conhece e
//! com quem já se fala por HTTPS. No Windows e no Linux o app se troca sozinho; no Mac ele avisa e abre
//! o download.

use crate::{
    VERSAO,
    icones::{self, icone},
    pecas::{Tom, botao_miudo, elo},
    registro::anotar,
    sistema::{self, Depois},
};
use futures::{StreamExt, channel::mpsc};
use gpui::{Context, Task, Window, div, prelude::*, px, relative, rgb};
use nucleo::{tema, versao::mais_nova};
use servidor::{Nova, Servidor};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

const DE_QUANTO_EM_QUANTO: Duration = Duration::from_secs(15 * 60);
/// De quanto em quanto se olha o relógio. Dormindo, o computador não conta o tempo: quem o acorda de
/// manhã esperaria os quinze minutos inteiros.
const OLHADA: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, PartialEq)]
pub enum Fase {
    Nada,
    Baixando {
        versao: String,
        /// De 0 a 1.
        quanto: f32,
    },
    Pronta {
        versao: String,
        instalador: PathBuf,
    },
    /// Aqui o app não se troca: só diz que há outra.
    Aviso {
        versao: String,
        url: String,
    },
}

impl Fase {
    /// O app se troca sozinho por esta versão.
    pub fn baixa_sozinha(&self) -> bool {
        matches!(self, Self::Baixando { .. } | Self::Pronta { .. })
    }

    pub fn versao(&self) -> Option<&str> {
        match self {
            Self::Nada => None,
            Self::Baixando { versao, .. }
            | Self::Pronta { versao, .. }
            | Self::Aviso { versao, .. } => Some(versao),
        }
    }
}

pub struct Atualiza {
    servidor: Servidor,
    /// Onde o instalador baixado espera.
    pasta: Option<PathBuf>,
    pub fase: Fase,
    /// O servidor sabe de atualização: é o do FORCE, e a troca já aconteceu.
    pub servidor_novo: bool,
    /// Já se mandou instalar esta versão, e o app continua na de antes. Tentar de novo sozinho seria
    /// abrir e fechar para sempre: daqui em diante, só se a pessoa pedir.
    ja_tentou: bool,
    /// A versão que a pessoa deixou para depois.
    depois: Option<String>,
    mandou_instalar: bool,
    _ronda: Option<Task<()>>,
}

impl Atualiza {
    pub fn nova(servidor: Servidor, pasta: Option<PathBuf>) -> Self {
        Self {
            servidor,
            pasta: pasta.map(|p| p.join("atualizacao")),
            fase: Fase::Nada,
            servidor_novo: false,
            ja_tentou: false,
            depois: None,
            mandou_instalar: false,
            _ronda: None,
        }
    }

    /// Pergunta agora e continua perguntando. Uma versão de desenvolvimento não tem o que trocar.
    pub fn ligar(&mut self, cx: &mut Context<Self>) -> Task<()> {
        if !sistema::instalado() {
            return Task::ready(());
        }
        let primeira = self.perguntar(cx);
        let (olhada, intervalo) = match sistema::ensaio() {
            Some(_) => (OLHADA / 60, DE_QUANTO_EM_QUANTO / 180),
            None => (OLHADA, DE_QUANTO_EM_QUANTO),
        };
        self._ronda = Some(cx.spawn(async move |this, cx| {
            let mut ultima = nucleo::tempo::agora();
            loop {
                cx.background_executor().timer(olhada).await;
                let agora = nucleo::tempo::agora();
                if agora - ultima < intervalo.as_millis() as i64 {
                    continue;
                }
                ultima = agora;
                let Ok(pergunta) = this.update(cx, |this, cx| this.perguntar(cx)) else {
                    return;
                };
                pergunta.await;
            }
        }));
        primeira
    }

    /// Achou uma versão nova, e dá para entrar já nela.
    pub fn entra_ja_nela(&self) -> bool {
        self.fase.baixa_sozinha() && !self.ja_tentou
    }

    /// Onde fica escrita a última versão que se mandou instalar.
    fn tentativa(&self) -> Option<PathBuf> {
        Some(self.pasta.as_ref()?.with_extension("txt"))
    }

    fn chamar_o_instalador(&mut self, instalador: &Path, depois: Depois) -> Result<(), String> {
        self.mandou_instalar = true;
        if let (Some(onde), Some(versao)) = (self.tentativa(), self.fase.versao()) {
            let _ = std::fs::write(onde, versao);
        }
        sistema::trocar(instalador, depois)
    }

    /// Termina quando se sabe se há versão nova. Havendo, o download segue sozinho.
    fn perguntar(&mut self, cx: &mut Context<Self>) -> Task<()> {
        // Baixando ou já baixada, perguntar de novo só faria o aviso piscar.
        if self.fase.baixa_sozinha() {
            return Task::ready(());
        }
        let servidor = self.servidor.clone();
        let pergunta = cx.background_spawn(async move { servidor.atualizacao(sistema::QUAL) });
        cx.spawn(async move |this, cx| {
            let resposta = pergunta.await;
            let _ = this.update(cx, |this, cx| {
                this.servidor_novo |= resposta.is_ok();
                match resposta {
                    Ok(Some(nova)) if mais_nova(&nova.versao, VERSAO) => this.chegou(nova, cx),
                    Ok(_) => {}
                    // O servidor de antes da troca não conhece a pergunta.
                    Err(erro) if erro.codigo == Some(404) => {}
                    Err(erro) => anotar("versão nova", &erro.texto),
                }
                cx.notify();
            });
        })
    }

    fn chegou(&mut self, nova: Nova, cx: &mut Context<Self>) {
        let versao = nova.versao.clone();
        let Some(pasta) = self.pasta.clone().filter(|_| sistema::SE_TROCA) else {
            let url = self.servidor.url_da_atualizacao(&nova);
            self.fase = Fase::Aviso { versao, url };
            return;
        };
        let tentada = self
            .tentativa()
            .and_then(|t| std::fs::read_to_string(t).ok());
        self.ja_tentou = tentada.as_deref() == Some(&versao);
        self.fase = Fase::Baixando {
            versao: versao.clone(),
            quanto: 0.,
        };
        let servidor = self.servidor.clone();
        let (avisa, mut andou) = mpsc::unbounded();
        let baixando = cx.background_spawn(async move {
            servidor.baixar_atualizacao(&nova, &pasta, move |quanto| {
                let _ = avisa.unbounded_send(quanto);
            })
        });
        cx.spawn(async move |this, cx| {
            while let Some(novo) = andou.next().await {
                let _ = this.update(cx, |this, cx| {
                    if let Fase::Baixando { quanto, .. } = &mut this.fase {
                        *quanto = novo;
                        cx.notify();
                    }
                });
            }
            let baixou = baixando.await;
            let _ = this.update(cx, |this, cx| {
                this.fase = match baixou {
                    Ok(instalador) => Fase::Pronta { versao, instalador },
                    Err(erro) => {
                        // Daqui a quinze minutos tenta de novo. Ninguém fica sem usar por isso.
                        anotar("versão nova", &format!("{versao} não baixou: {erro}"));
                        Fase::Nada
                    }
                };
                cx.notify();
            });
        })
        .detach();
    }

    /// Chama o instalador e fecha o app, que volta já trocado.
    pub fn instalar(&mut self, depois: Depois, cx: &mut Context<Self>) {
        let Fase::Pronta { instalador, .. } = self.fase.clone() else {
            return;
        };
        if self.mandou_instalar {
            return;
        }
        match self.chamar_o_instalador(&instalador, depois) {
            Ok(()) => cx.quit(),
            Err(erro) => {
                anotar("versão nova", &format!("o instalador não abriu: {erro}"));
                self.fase = Fase::Nada;
                self.mandou_instalar = false;
                cx.notify();
            }
        }
    }

    /// Fechando com uma versão já baixada, ela entra agora, e a próxima abertura já é a nova.
    pub fn ao_fechar(&mut self) {
        let Fase::Pronta { instalador, .. } = self.fase.clone() else {
            return;
        };
        if self.mandou_instalar || self.ja_tentou {
            return;
        }
        // Desligando, o Windows mataria o instalador no meio, e a versão contaria como já tentada. Ao
        // ligar de novo, o app entra nela sozinho.
        if sistema::desligando() {
            return;
        }
        if let Err(erro) = self.chamar_o_instalador(&instalador, Depois::Nada) {
            anotar("versão nova", &format!("o instalador não abriu: {erro}"));
        }
    }

    /// Inventada, para a foto.
    #[cfg(feature = "foto")]
    pub fn de_mentira(fase: Fase) -> Self {
        Self {
            fase,
            ..Self::nova(Servidor::novo("http://localhost:1"), None)
        }
    }
}

/// A barra do download, na abertura e no aviso.
pub fn barra(quanto: f32) -> impl IntoElement {
    div()
        .w_full()
        .h(px(6.))
        .rounded(px(3.))
        .overflow_hidden()
        .bg(rgb(tema::REALCE))
        .child(
            div()
                .h_full()
                .w(relative(quanto.clamp(0., 1.)))
                .bg(rgb(tema::ACENTO)),
        )
}

pub fn em_porcento(quanto: f32) -> u32 {
    (quanto.clamp(0., 1.) * 100.).floor() as u32
}

/// O aviso do canto, para quem já está usando o app.
impl Render for Atualiza {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(versao) = self.fase.versao() else {
            return div().into_any_element();
        };
        if self.depois.as_deref() == Some(versao) {
            return div().into_any_element();
        }
        let texto = match &self.fase {
            Fase::Baixando { quanto, .. } => {
                format!("Baixando a versão {versao}… {}%", em_porcento(*quanto))
            }
            Fase::Pronta { .. } => format!("Versão {versao} pronta."),
            _ => format!("Versão {versao} disponível."),
        };
        let acao = match &self.fase {
            Fase::Pronta { .. } => Some(
                botao_miudo("reiniciar", Tom::Principal, "Reiniciar e atualizar")
                    .on_click(cx.listener(|this, _, _, cx| this.instalar(Depois::Abre, cx))),
            ),
            Fase::Aviso { url, .. } => {
                let url = url.clone();
                Some(
                    botao_miudo("baixar", Tom::Principal, "Baixar")
                        .on_click(move |_, _, cx| cx.open_url(&url)),
                )
            }
            _ => None,
        };
        let versao = versao.to_owned();
        div()
            .id("versao-nova")
            .occlude()
            .flex()
            .items_center()
            .gap(px(12.))
            .px(px(14.))
            .py(px(10.))
            .rounded(px(8.))
            .border_1()
            .border_color(rgb(tema::BORDA))
            .bg(rgb(tema::CAIXA))
            .shadow_lg()
            .text_size(px(14.))
            .text_color(rgb(tema::TEXTO))
            .child(icone(icones::BAIXAR, 16.).text_color(rgb(tema::TEXTO_APAGADO)))
            .child(texto)
            .children(acao)
            .child(
                elo("depois", "depois").on_click(cx.listener(move |this, _, _, cx| {
                    this.depois = Some(versao.clone());
                    cx.notify();
                })),
            )
            .into_any_element()
    }
}
