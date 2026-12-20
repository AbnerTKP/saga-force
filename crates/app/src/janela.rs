//! A janela: a faixa do alto e, embaixo dela, a tela da vez.

use crate::{
    ajustes::{self, Ajustes},
    atualiza::{Atualiza, Fase, barra, em_porcento},
    bandeja::{Bandeja, Pedido},
    camadas::Camadas,
    casa::{Casa, Saiu},
    entrar::{Entrou, TelaDeEntrar, do_registro},
    estreia::{Estreia, Passou},
    falta_email::{FaltaEmail, Resolveu},
    heranca::{self, Heranca},
    icones::{self, icone},
    imagens::logo,
    pecas::{Tom, botao, elo, recado},
    sistema::{self, Depois},
};
use call::{Aparelhos, Call};
use futures::StreamExt;
use gpui::{
    App, Context, Entity, FontWeight, IntoElement, KeyBinding, MouseButton, Render, Subscription,
    Task, Window, WindowControlArea, actions, deferred, div, prelude::*, px, rgb,
};
use nucleo::{protocolo::Sessao, tema};
use servidor::Servidor;
use som::Saida;
use std::{path::PathBuf, time::Duration};

/// A altura da faixa da Saga, para quem vier dela não estranhar.
const FAIXA: f32 = 34.;

/// No Linux a faixa é a do sistema: cada ambiente trata de um jeito a janela sem moldura.
const TEM_FAIXA: bool = !cfg!(target_os = "linux");
const NO_MAC: bool = cfg!(target_os = "macos");

actions!(janela, [Adiante, Atras]);

pub fn teclas() -> [KeyBinding; 2] {
    [
        KeyBinding::new("tab", Adiante, None),
        KeyBinding::new("shift-tab", Atras, None),
    ]
}

enum Tela {
    /// Conferindo a sessão guardada. Com erro, foi a rede que não deixou.
    Abrindo {
        erro: Option<String>,
    },
    /// Baixando a versão nova, antes de entrar. Demorando, dá para entrar sem ela.
    Atualizando {
        demorou: bool,
    },
    Entrar(Entity<TelaDeEntrar>),
    FaltaEmail(Entity<FaltaEmail>),
    Casa(Entity<Casa>),
}

/// Quanto se espera para saber se há versão nova. Passou disto, entra-se, e o aviso vem depois.
const PELA_VERSAO: Duration = Duration::from_secs(3);
/// O bastante para ler "pronta, reiniciando" antes de a janela sumir.
const PARA_LER: Duration = Duration::from_millis(1500);
/// Um download que trava não pode deixar ninguém de fora.
const PACIENCIA: Duration = Duration::from_secs(20);

pub struct Janela {
    endereco: String,
    tela: Tela,
    /// Ao abrir: cobre a tela até a logo azul queimar e ficar a vermelha.
    estreia: Option<Entity<Estreia>>,
    /// O que abre por cima enquanto não se entra. Dentro da conta, a casa tem as suas.
    camadas: Entity<Camadas>,
    /// O que a Saga deixou aqui, até alguém entrar.
    heranca: Option<Heranca>,
    atualiza: Entity<Atualiza>,
    aposentou: bool,
    /// O ícone ao lado do relógio, para onde o X manda a janela.
    bandeja: Option<Bandeja>,
    _ve_a_versao: Subscription,
    _ouve: Option<Subscription>,
    _tarefa: Option<Task<()>>,
    /// A pasta dos ajustes da bancada.
    #[cfg(feature = "foto")]
    bancada: Option<Option<PathBuf>>,
}

impl Janela {
    fn vazia(pasta: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let endereco = endereco();
        let atualiza = cx.new(|_| Atualiza::nova(Servidor::novo(&endereco), pasta));
        Self {
            endereco,
            tela: Tela::Abrindo { erro: None },
            estreia: None,
            camadas: cx.new(Camadas::nova),
            heranca: None,
            aposentou: false,
            bandeja: None,
            _ve_a_versao: cx.observe_in(&atualiza, window, Self::andou_a_versao),
            atualiza,
            _ouve: None,
            _tarefa: None,
            #[cfg(feature = "foto")]
            bancada: None,
        }
    }

    pub fn nova(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let ensaio = sistema::ensaio().map(|p| p.join("dados"));
        let pasta = ensaio.clone().or_else(ajustes::pasta);
        // Na primeira vez ninguém pula a abertura nem a introdução: foi o que o dono pediu.
        let ajustes = pasta.as_ref().map(|p| p.join(ajustes::ARQUIVO));
        let ja_viu = ajustes.is_some_and(|a| Ajustes::ler(&a).apresentado);
        let mut janela = Self::vazia(pasta, window, cx);
        janela.estrear(Estreia::nova(None, ja_viu), cx);
        janela.por_na_bandeja(window, cx);
        #[cfg(feature = "foto")]
        if ensaio.is_some() {
            assert_ne!(janela.endereco, servidor::PRODUCAO, "diga o SAGA_SERVIDOR");
            janela.bancada = Some(ensaio);
        }
        let resposta = janela.atualiza.update(cx, |a, cx| a.ligar(cx));
        let limite = cx.background_executor().timer(PELA_VERSAO);
        janela._tarefa = Some(cx.spawn_in(window, async move |this, cx| {
            futures::future::select(resposta, limite).await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.atualiza.read(cx).entra_ja_nela() {
                    this.atualizar_antes(window, cx);
                } else {
                    this.abrir(window, cx);
                }
            });
        }));
        // Fechar a janela a desfaz antes de o app acabar; mandar o app acabar não desfaz a janela.
        cx.on_release(Self::despedir).detach();
        cx.on_app_quit(|this, cx| {
            this.despedir(cx);
            async {}
        })
        .detach();
        janela
    }

    fn por_na_bandeja(&mut self, window: &Window, cx: &mut Context<Self>) {
        let (pede, mut pedidos) = futures::channel::mpsc::unbounded();
        self.bandeja = Bandeja::nova(pede);
        cx.spawn_in(window, async move |_, cx| {
            while let Some(pedido) = pedidos.next().await {
                let _ = cx.update(|window, cx| match pedido {
                    Pedido::Abrir => sistema::trazer(window),
                    Pedido::Sair => cx.quit(),
                });
            }
        })
        .detach();
        let este = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            este.update(cx, |this, cx| this.fechar(window, cx))
                .unwrap_or(true)
        });
    }

    /// O X, o Alt+F4 e o "Fechar janela" da barra de tarefas só escondem a janela, como no Discord.
    /// Devolve se é para fechar de verdade.
    fn fechar(&mut self, window: &Window, cx: &mut Context<Self>) -> bool {
        if NO_MAC {
            cx.hide();
            return false;
        }
        // Sem o ícone, esconder seria sumir com o app.
        let Some(bandeja) = self.bandeja.as_ref().filter(|b| b.a_vista()) else {
            return true;
        };
        sistema::esconder(window);
        if let Tela::Casa(casa) = &self.tela
            && casa.update(cx, |casa, cx| casa.estreia_da_bandeja(cx))
        {
            bandeja.avisar();
        }
        false
    }

    fn estrear(&mut self, estreia: Estreia, cx: &mut Context<Self>) {
        let estreia = cx.new(|_| estreia);
        cx.subscribe(&estreia, |this, _, _: &Passou, cx| {
            this.estreia = None;
            cx.notify();
        })
        .detach();
        self.estreia = Some(estreia);
    }

    /// A despedida da call não cabe no prazo que o GPUI dá para encerrar: acontece aqui, com ele à espera.
    fn despedir(&mut self, cx: &mut App) {
        if let Tela::Casa(casa) = &self.tela {
            casa.update(cx, |casa, cx| casa.encerrar(cx));
        }
        self.atualiza.update(cx, |a, _| a.ao_fechar());
        self.bandeja = None;
    }

    /// Achou versão nova logo ao abrir: entra-se já nela.
    fn atualizar_antes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tela = Tela::Atualizando { demorou: false };
        self._tarefa = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(PACIENCIA).await;
            let _ = this.update(cx, |this, cx| {
                if let Tela::Atualizando { demorou } = &mut this.tela {
                    *demorou = true;
                    cx.notify();
                }
            });
        }));
        self.andou_a_versao(self.atualiza.clone(), window, cx);
    }

    fn andou_a_versao(
        &mut self,
        atualiza: Entity<Atualiza>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(self.tela, Tela::Atualizando { .. }) {
            match atualiza.read(cx).fase {
                Fase::Pronta { .. } => cx
                    .spawn_in(window, async move |this, cx| {
                        cx.background_executor().timer(PARA_LER).await;
                        let _ = this.update_in(cx, |this: &mut Self, window, cx| {
                            if matches!(this.tela, Tela::Atualizando { .. }) {
                                let depois = match sistema::fora_da_vista(window) {
                                    true => Depois::AbreEncolhido,
                                    false => Depois::Abre,
                                };
                                this.atualiza.update(cx, |a, cx| a.instalar(depois, cx));
                            }
                        });
                    })
                    .detach(),
                // Não baixou, ou o instalador não abriu: entra com a de agora.
                Fase::Nada => self.abrir(window, cx),
                _ => {}
            }
        }
        self.aposentar_a_saga(cx);
        cx.notify();
    }

    /// Depois da troca, e só quando já se entrou aqui: até lá, a Saga é a garantia de alguém
    /// conseguir conversar.
    fn aposentar_a_saga(&mut self, cx: &mut Context<Self>) {
        let dentro = matches!(self.tela, Tela::Casa(_));
        // A bancada, contra um servidor novo, tiraria a Saga de verdade de quem a roda.
        if dentro && self.no_cofre() && self.atualiza.read(cx).servidor_novo && !self.aposentou {
            self.aposentou = true;
            cx.background_spawn(async { sistema::aposentar_a_saga() })
                .detach();
        }
    }

    fn no_cofre(&self) -> bool {
        // Um ensaio usa o cofre de verdade: o nome guardado leva o endereço do servidor de teste.
        #[cfg(feature = "foto")]
        let de_teste = self.bancada.is_some() && sistema::ensaio().is_none();
        #[cfg(not(feature = "foto"))]
        let de_teste = false;
        !de_teste
    }

    /// Onde a sessão fica no cofre do sistema. Um servidor de teste tem a sua.
    fn cofre(&self) -> String {
        format!("SAGA FORCE {}", self.endereco)
    }

    fn pasta(&self) -> Option<PathBuf> {
        #[cfg(feature = "foto")]
        if let Some(pasta) = &self.bancada {
            return pasta.clone();
        }
        ajustes::pasta()
    }

    fn caminho_dos_ajustes(&self) -> Option<PathBuf> {
        Some(self.pasta()?.join(ajustes::ARQUIVO))
    }

    /// Com uma sessão guardada, entra direto. Na primeira vez, vale a da Saga; sem nenhuma, pede a
    /// conta.
    fn abrir(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tela = Tela::Abrindo { erro: None };
        let guardada = cx.read_credentials(&self.cofre());
        // Depois da primeira vez há um arquivo de ajustes, e o que a Saga guardou já não manda: quem
        // saiu da conta aqui não volta a entrar por ela.
        let primeira = self.caminho_dos_ajustes().is_some_and(|c| !c.exists());
        let da_saga = match sistema::ensaio() {
            Some(pasta) => Some(pasta.join("saga")),
            None => heranca::pasta_da_saga(),
        };
        let da_saga = da_saga.filter(|_| primeira);
        let da_saga = cx.background_spawn(async move { Heranca::procurar(&da_saga?) });
        self._tarefa = Some(cx.spawn_in(window, async move |this, cx| {
            let token = guardada.await.ok().flatten();
            let token = token.and_then(|(_, t)| String::from_utf8(t).ok());
            let da_saga = da_saga.await;
            let _ = this.update_in(cx, |this, window, cx| {
                let token = token.or_else(|| Some(da_saga.as_ref()?.sessao()?.to_owned()));
                this.heranca = da_saga;
                match token {
                    Some(token) => this.conferir(token, window, cx),
                    None => this.pedir_conta(None, window, cx),
                }
            });
        }));
        cx.notify();
    }

    fn conferir(&mut self, token: String, window: &mut Window, cx: &mut Context<Self>) {
        let servidor = Servidor::novo(&self.endereco).com_sessao(&token);
        self._tarefa = Some(cx.spawn_in(window, async move |this, cx| {
            let pergunta = servidor.clone();
            let resposta = cx.background_spawn(async move { pergunta.eu() }).await;
            let _ = this.update_in(cx, |this, window, cx| match resposta {
                Ok(sessao) => {
                    if this.heranca.is_some() {
                        this.lembrar(&token, &sessao, cx);
                    }
                    this.entrou(servidor, sessao, window, cx);
                }
                Err(erro) if erro.sessao_caiu() => {
                    this.esquecer(cx);
                    // A sessão velha era a da Saga: aqui ninguém saiu de conta nenhuma.
                    let erro = this.heranca.is_none().then_some(erro.texto);
                    this.pedir_conta(erro, window, cx);
                }
                // Sem rede a sessão continua boa: pedir a senha de novo seria à toa.
                Err(erro) => {
                    this.tela = Tela::Abrindo {
                        erro: Some(erro.texto),
                    };
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    fn pedir_conta(&mut self, erro: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let servidor = Servidor::novo(&self.endereco);
        let camadas = self.camadas.clone();
        let quem = match &self.heranca {
            Some(h) => h.apelido().unwrap_or_default().to_owned(),
            None => {
                let caminho = self.caminho_dos_ajustes();
                caminho
                    .map(|c| Ajustes::ler(&c).apelido)
                    .unwrap_or_default()
            }
        };
        let tela = cx.new(|cx| TelaDeEntrar::nova(camadas, servidor, &quem, erro, window, cx));
        self._ouve =
            Some(
                cx.subscribe_in(&tela, window, |this, _, entrou: &Entrou, window, cx| {
                    if let Some(token) = &entrou.sessao.token {
                        this.lembrar(token, &entrou.sessao, cx);
                    }
                    this.entrou(entrou.servidor.clone(), entrou.sessao.clone(), window, cx);
                }),
            );
        self.tela = Tela::Entrar(tela);
        cx.notify();
    }

    /// Guarda a sessão no cofre do sistema. Sem cofre, a pessoa só terá de entrar de novo da próxima
    /// vez.
    fn lembrar(&self, token: &str, sessao: &Sessao, cx: &Context<Self>) {
        if self.no_cofre() {
            let guarda = cx.write_credentials(&self.cofre(), &sessao.eu.nome, token.as_bytes());
            cx.background_spawn(async move { drop(guarda.await) })
                .detach();
        }
    }

    /// Os ajustes de quem entrou: os daqui, ou os da Saga na primeira vez.
    fn preparar_ajustes(&mut self, sessao: &Sessao) {
        let Some(caminho) = self.caminho_dos_ajustes() else {
            return;
        };
        let mut ajustes = match self.heranca.take() {
            Some(h) => h.ajustes(sessao.eu.id),
            None => Ajustes::ler(&caminho),
        };
        ajustes.apelido.clone_from(&sessao.eu.apelido);
        if let Err(erro) = ajustes.gravar(&caminho) {
            crate::registro::anotar("ajustes", &format!("não foram guardados: {erro}"));
        }
    }

    /// A conta está certa; falta saber se o servidor quer um e-mail dela antes.
    fn entrou(
        &mut self,
        servidor: Servidor,
        sessao: Sessao,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !sessao.email.precisa_de_email {
            return self.mostrar_a_casa(servidor, sessao, window, cx);
        }
        let camadas = self.camadas.clone();
        let tela = cx.new(|cx| FaltaEmail::nova(camadas, servidor, sessao, window, cx));
        self._ouve = Some(cx.subscribe_in(
            &tela,
            window,
            |this, _, resolveu: &Resolveu, window, cx| match resolveu {
                Resolveu::Segue(servidor, sessao) => {
                    this.mostrar_a_casa(servidor.clone(), (**sessao).clone(), window, cx);
                }
                Resolveu::Sair(servidor) => {
                    this.sair(servidor.clone(), cx);
                    this.pedir_conta(None, window, cx);
                }
            },
        ));
        self.tela = Tela::FaltaEmail(tela);
        cx.notify();
    }

    /// Esquece a conta aqui e encerra a sessão dela no servidor.
    fn sair(&self, servidor: Servidor, cx: &Context<Self>) {
        self.esquecer(cx);
        cx.background_spawn(async move { drop(servidor.sair()) })
            .detach();
    }

    fn mostrar_a_casa(
        &mut self,
        servidor: Servidor,
        sessao: Sessao,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.preparar_ajustes(&sessao);
        let (saida, pasta) = (Saida::nova(), self.pasta());
        let aparelhos = Aparelhos::DoComputador(saida.clone());
        #[cfg(feature = "foto")]
        let (aparelhos, saida) = if self.bancada.is_some() {
            (Aparelhos::DeMentira, Saida::muda())
        } else {
            (aparelhos, saida)
        };
        let call = match Call::nova(aparelhos) {
            Ok(call) => call,
            Err(erro) => {
                self.tela = Tela::Abrindo {
                    erro: Some(format!("Não consegui preparar a call: {erro}")),
                };
                cx.notify();
                return;
            }
        };
        let despedida = servidor.clone();

        let casa = cx.new(|cx| Casa::nova(servidor, sessao, (call, saida), pasta, window, cx));
        let aviso = self.atualiza.clone().into();
        casa.update(cx, |casa, cx| {
            casa.avisar_da_versao(aviso, cx);
            casa.ligar(cx);
            casa.apresentar(window, cx);
        });
        self._ouve = Some(
            cx.subscribe_in(&casa, window, move |this, _, saiu, window, cx| {
                let erro = match saiu {
                    Saiu::PorVontade => {
                        this.sair(despedida.clone(), cx);
                        None
                    }
                    Saiu::SessaoCaiu(erro) => {
                        this.esquecer(cx);
                        Some(erro.clone())
                    }
                };
                this.pedir_conta(erro, window, cx);
            }),
        );
        self.tela = Tela::Casa(casa);
        self.aposentar_a_saga(cx);
        cx.notify();
    }

    fn esquecer(&self, cx: &Context<Self>) {
        if !self.no_cofre() {
            return;
        }
        let apaga = cx.delete_credentials(&self.cofre());
        cx.background_spawn(async move { drop(apaga.await) })
            .detach();
    }

    fn faixa(&self, window: &Window) -> impl IntoElement + use<> {
        // Relatar precisa de uma conta: fora dela, há o registro de erros.
        let estreando = self.estreia.is_some();
        let relata = match &self.tela {
            Tela::Casa(casa) if !estreando => Some(casa.clone()),
            _ => None,
        };
        div()
            .flex()
            .flex_none()
            .h(px(FAIXA))
            .w_full()
            .bg(rgb(tema::CAIXA))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .items_center()
                    .gap(px(9.))
                    // No Mac, os botões do sistema ficam à esquerda.
                    .pl(px(if NO_MAC { 82. } else { 12. }))
                    .window_control_area(WindowControlArea::Drag)
                    .when(NO_MAC, |d| {
                        d.on_mouse_down(MouseButton::Left, |e, window, _| match e.click_count {
                            2 => window.titlebar_double_click(),
                            _ => window.start_window_move(),
                        })
                    })
                    // A logo vermelha aqui contaria o fim da estreia antes da hora.
                    .when(estreando, |d| d.opacity(0.))
                    .child(logo(18.))
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(tema::TEXTO_FORTE))
                            .child("SAGA FORCE"),
                    ),
            )
            .children(relata.map(|casa| {
                div()
                    .id("relatar")
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(6.))
                    .h(px(24.))
                    .my(px(5.))
                    .mr(px(6.))
                    .px(px(10.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .text_size(px(12.5))
                    .text_color(rgb(tema::TEXTO_APAGADO))
                    .hover(|s| s.bg(rgb(tema::REALCE)).text_color(rgb(tema::TEXTO_FORTE)))
                    .child(icone(icones::RELATAR, 14.).text_color(rgb(tema::TEXTO_APAGADO)))
                    .child("Relatar")
                    .on_click(move |_, window, cx| {
                        casa.update(cx, |casa, cx| casa.relatar(window, cx));
                    })
            }))
            .when(!NO_MAC, |d| {
                let do_meio = if window.is_maximized() {
                    "\u{e923}"
                } else {
                    "\u{e922}"
                };
                d.children([
                    botao_da_janela("minimizar", "\u{e921}", WindowControlArea::Min),
                    botao_da_janela("maximizar", do_meio, WindowControlArea::Max),
                    botao_da_janela("fechar", "\u{e8bb}", WindowControlArea::Close),
                ])
            })
    }

    /// O meio da janela vazia, com a logo em cima do que houver a dizer.
    fn so_a_logo(&self) -> gpui::Div {
        div()
            .flex()
            .flex_1()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(18.))
            .child(logo(96.))
    }

    fn atualizando(&self, demorou: bool, cx: &Context<Self>) -> impl IntoElement {
        let (texto, quanto, explica) = match &self.atualiza.read(cx).fase {
            Fase::Baixando { versao, quanto } => (
                format!("Baixando a versão {versao}: {}%", em_porcento(*quanto)),
                *quanto,
                "Pode deixar aberto. O app reinicia sozinho quando terminar.",
            ),
            fase => (
                format!(
                    "Versão {} pronta. Reiniciando…",
                    fase.versao().unwrap_or_default()
                ),
                1.,
                "",
            ),
        };
        self.so_a_logo().child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(10.))
                .w(px(320.))
                .text_size(px(15.))
                .text_color(rgb(tema::TEXTO))
                .child(texto)
                .child(barra(quanto))
                .child(
                    div()
                        .h(px(18.))
                        .whitespace_nowrap()
                        .text_size(px(13.))
                        .text_color(rgb(tema::TEXTO_APAGADO))
                        .child(explica),
                )
                .when(demorou, |d| {
                    d.child(
                        elo("sem-atualizar", "Entrar sem atualizar")
                            .on_click(cx.listener(|this, _, window, cx| this.abrir(window, cx))),
                    )
                }),
        )
    }

    fn abrindo(&self, erro: Option<&String>, cx: &Context<Self>) -> impl IntoElement {
        let registro = || do_registro(&self.camadas);
        self.so_a_logo().map(|d| match erro {
            None => d.child(
                div()
                    .text_size(px(15.))
                    .text_color(rgb(tema::TEXTO_APAGADO))
                    .child("Abrindo…"),
            ),
            Some(erro) => d
                .child(recado(erro.clone()))
                .child(
                    botao("tentar", Tom::Principal, None, "Tentar de novo")
                        .on_click(cx.listener(|this, _, window, cx| this.abrir(window, cx))),
                )
                .child(registro()),
        })
    }
}

/// Um servidor de teste só se escolhe numa versão de desenvolvimento: na que se instala, uma
/// variável perdida no computador mandaria a senha de alguém para outro lugar.
fn endereco() -> String {
    let outro = if cfg!(any(debug_assertions, feature = "foto")) {
        std::env::var("SAGA_SERVIDOR").ok()
    } else {
        None
    };
    outro.unwrap_or_else(|| servidor::PRODUCAO.into())
}

/// Um botão da janela. Quem minimiza, maximiza e fecha é o Windows, pela área declarada.
fn botao_da_janela(
    id: &'static str,
    icone: &'static str,
    area: WindowControlArea,
) -> impl IntoElement {
    let fecha = matches!(area, WindowControlArea::Close);
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .w(px(46.))
        .h_full()
        .font_family("Segoe MDL2 Assets")
        .text_size(px(10.))
        .text_color(rgb(tema::TEXTO))
        .hover(move |s| {
            s.bg(rgb(if fecha { tema::BOTAO } else { tema::REALCE }))
                .text_color(rgb(tema::TEXTO_FORTE))
        })
        .window_control_area(area)
        .child(icone)
}

impl Render for Janela {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::imagens::desenhando(cx);
        div()
            .flex()
            .flex_col()
            .size_full()
            .font_family("Figtree")
            .bg(rgb(tema::FUNDO))
            .text_color(rgb(tema::TEXTO))
            .on_action(|_: &Adiante, window, cx| window.focus_next(cx))
            .on_action(|_: &Atras, window, cx| window.focus_prev(cx))
            .when(TEM_FAIXA && !window.is_fullscreen(), |d| {
                d.child(self.faixa(window))
            })
            .map(|d| {
                let meio = div().relative().flex().flex_1().min_h_0();
                // Por cima até do que abre por cima de tudo: o Pix, os recados, os menus.
                let estreia = self.estreia.clone().map(|e| deferred(e).with_priority(4));
                let meio = match &self.tela {
                    Tela::Abrindo { erro } => meio.child(self.abrindo(erro.as_ref(), cx)),
                    Tela::Atualizando { demorou } => meio.child(self.atualizando(*demorou, cx)),
                    Tela::Entrar(tela) => meio.child(tela.clone()),
                    Tela::FaltaEmail(tela) => meio.child(tela.clone()),
                    Tela::Casa(casa) => {
                        return d.child(meio.child(casa.clone()).children(estreia));
                    }
                };
                d.child(meio.child(self.camadas.clone()).children(estreia))
            })
    }
}

#[cfg(feature = "foto")]
fn fase_de_mentira(tela: &str) -> Option<Fase> {
    let versao = "1.2.0".to_owned();
    match tela {
        "atualizando" | "versao-baixando" => Some(Fase::Baixando {
            versao,
            quanto: 0.42,
        }),
        "atualizando-pronta" | "versao-pronta" => Some(Fase::Pronta {
            versao,
            instalador: PathBuf::new(),
        }),
        _ => None,
    }
}

#[cfg(feature = "foto")]
impl Janela {
    /// A janela de verdade contra um servidor de teste, sem tocar no cofre nem nos aparelhos de
    /// som de quem a roda.
    pub fn da_bancada(
        sessao: Option<String>,
        pasta: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut janela = Self::vazia(None, window, cx);
        assert_ne!(janela.endereco, servidor::PRODUCAO, "diga o SAGA_SERVIDOR");
        janela.bancada = Some(pasta);
        match sessao {
            Some(token) => janela.conferir(token, window, cx),
            None => janela.pedir_conta(None, window, cx),
        }
        janela
    }

    /// A janela com uma tela inventada, sem rede nem cofre.
    pub fn de_mentira(qual: &str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut janela = Self::vazia(None, window, cx);
        janela.bancada = Some(None);
        if let Some(fase) = fase_de_mentira(qual) {
            janela.atualiza = cx.new(|_| Atualiza::de_mentira(fase));
        }
        match qual {
            "atualizando" | "atualizando-pronta" => {
                janela.tela = Tela::Atualizando {
                    demorou: qual == "atualizando",
                };
            }
            "abrindo" => {}
            "sem-rede" => {
                janela.tela = Tela::Abrindo {
                    erro: Some("Não consegui falar com o servidor. Confira sua internet.".into()),
                };
            }
            "entrar" => janela.pedir_conta(None, window, cx),
            "entrar-erro" => {
                janela.pedir_conta(Some("Apelido ou senha incorretos.".into()), window, cx);
                if let Tela::Entrar(tela) = &janela.tela {
                    tela.update(cx, |t, cx| t.preencher("um apelido", "segredo", cx));
                }
            }
            "entrar-registro" => {
                janela.pedir_conta(None, window, cx);
                crate::saga::registro(&janela.camadas, window, cx);
            }
            "falta-email" | "confirmar-email" | "email-fora" => {
                let mut sessao = Sessao::default();
                sessao.email.precisa_de_email = true;
                if qual == "confirmar-email" {
                    sessao.email.email_pendente = Some("voce@exemplo.com".into());
                }
                sessao.email_erro = (qual == "email-fora")
                    .then(|| "Não consegui mandar o e-mail agora. Tente mais tarde.".into());
                let servidor = Servidor::novo(&janela.endereco);
                janela.entrou(servidor, sessao, window, cx);
            }
            "criar-conta" | "recuperar" => {
                janela.pedir_conta(None, window, cx);
                if let Tela::Entrar(tela) = &janela.tela {
                    tela.update(cx, |t, cx| t.mostrar(qual, window, cx));
                }
            }
            outra => {
                // "estreia-1500" é a estreia em um segundo e meio, com a casa e o cartão do Pix por baixo.
                let instante = outra
                    .strip_prefix("estreia-")
                    .and_then(|ms| ms.parse().ok());
                if instante.is_some() {
                    janela.estrear(Estreia::nova(instante, true), cx);
                }
                let outra = if instante.is_some() { "pix" } else { outra };
                let casa = cx.new(|cx| Casa::de_mentira(outra, window, cx));
                let aviso = janela.atualiza.clone().into();
                casa.update(cx, |casa, cx| casa.avisar_da_versao(aviso, cx));
                janela.tela = Tela::Casa(casa);
            }
        }
        janela
    }

    /// A janela da live por cima do jogo, quando ela já abriu.
    pub fn sobreposta(&self, solta: bool, cx: &mut gpui::App) -> Option<gpui::AnyWindowHandle> {
        match &self.tela {
            Tela::Casa(casa) => casa.clone().update(cx, |c, cx| c.sobreposta(solta, cx)),
            _ => None,
        }
    }

    pub fn trocar_quadro(
        &mut self,
        i: u32,
        largura: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Tela::Casa(casa) = &self.tela {
            casa.update(cx, |casa, cx| casa.trocar_quadro(i, largura, window, cx));
        }
    }

    /// Se o que a janela mostra já foi desenhado.
    pub fn pronta(&self, cx: &gpui::App) -> bool {
        let estreia = self.estreia.as_ref();
        estreia.is_none_or(|e| e.read(cx).desenhou())
    }
}
