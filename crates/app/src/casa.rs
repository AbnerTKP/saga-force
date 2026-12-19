//! Depois de entrar: as salas de voz, a call e os controles dela.

use crate::{
    escolha::Escolha,
    icones::{self, icone},
    palco::Palco,
    pecas::{Tom, botao, inicial, recado, rotulo},
};
use call::{Call, Estado, Pessoa, Situacao, fontes};
use gpui::{
    AnyElement, Context, Div, Entity, EventEmitter, FontWeight, SharedString, Stateful, Task,
    Window, deferred, div, prelude::*, px, rgb, rgba,
};
use nucleo::{
    protocolo::{Sala, Sessao},
    tema,
};
use servidor::Servidor;
use std::time::Duration;

/// O mesmo passo da Saga.
const DE_QUANTO_EM_QUANTO: Duration = Duration::from_secs(4);

/// Por que se volta à tela de entrar.
pub enum Saiu {
    PorVontade,
    SessaoCaiu(String),
}

pub struct Casa {
    servidor: Servidor,
    sessao: Sessao,
    salas: Vec<Sala>,
    /// A sala em que estou ou estou entrando.
    sala: Option<i64>,
    pub(crate) call: Call,
    estado: Estado,
    palco: Entity<Palco>,
    pub(crate) escolha: Option<Escolha>,
    erro: Option<String>,
    entrando: Option<Task<()>>,
    _tarefas: Vec<Task<()>>,
}

impl EventEmitter<Saiu> for Casa {}

impl Casa {
    pub fn nova(
        servidor: Servidor,
        sessao: Sessao,
        call: Call,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut casa = Self::parada(servidor, sessao, call, window, cx);
        casa._tarefas = vec![
            Self::acompanhar_a_call(&casa.call, window, cx),
            Self::acompanhar_as_salas(cx),
        ];
        casa
    }

    /// Sem rede e sem ouvir a call: é o que a foto usa.
    fn parada(
        servidor: Servidor,
        sessao: Sessao,
        call: Call,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let palco = cx.new(|cx| Palco::novo(call.vitrine(), window, cx));
        let estado = call.estado().borrow().clone();
        Self {
            servidor,
            sessao,
            salas: Vec::new(),
            sala: None,
            call,
            estado,
            palco,
            escolha: None,
            erro: None,
            entrando: None,
            _tarefas: Vec::new(),
        }
    }

    pub fn berserk(&self) -> bool {
        self.sessao.eu.turbo
    }

    /// Sai da sala antes de a janela acabar, para ninguém ficar vendo um fantasma na call.
    pub fn encerrar(&mut self) {
        self.call.encerrar();
    }

    fn acompanhar_a_call(call: &Call, window: &Window, cx: &Context<Self>) -> Task<()> {
        let mut estado = call.estado();
        cx.spawn_in(window, async move |this, cx| {
            while estado.changed().await.is_ok() {
                let novo = estado.borrow_and_update().clone();
                let seguiu = this.update_in(cx, |this, window, cx| {
                    if novo.situacao == Situacao::Fora && this.estado.situacao != Situacao::Fora {
                        this.sala = None;
                        this.escolha = None;
                    }
                    if novo.assistindo != this.estado.assistindo {
                        this.palco.update(cx, |p, cx| p.esvaziar(window, cx));
                    }
                    this.estado = novo;
                    cx.notify();
                });
                if seguiu.is_err() {
                    break;
                }
            }
        })
    }

    fn acompanhar_as_salas(cx: &Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            let mut falhas = 0;
            loop {
                let Ok(servidor) = this.read_with(cx, |this, _| this.servidor.clone()) else {
                    break;
                };
                let resposta = cx.background_spawn(async move { servidor.salas() }).await;
                let seguiu = this.update(cx, |this, cx| {
                    match resposta {
                        Ok(salas) => {
                            if falhas > 1 {
                                this.erro = None;
                            }
                            falhas = 0;
                            this.salas = salas.rooms.into_iter().filter(Sala::de_voz).collect();
                        }
                        Err(erro) if erro.sessao_caiu() => cx.emit(Saiu::SessaoCaiu(erro.texto)),
                        // Uma falha solta é a rede piscando; a lista que já está na tela serve.
                        Err(erro) => {
                            falhas += 1;
                            if falhas > 1 {
                                this.erro = Some(erro.texto);
                            }
                        }
                    }
                    cx.notify();
                });
                if seguiu.is_err() {
                    break;
                }
                cx.background_executor().timer(DE_QUANTO_EM_QUANTO).await;
            }
        })
    }

    fn entrar_na_sala(&mut self, sala: i64, cx: &mut Context<Self>) {
        if self.sala == Some(sala) {
            return;
        }
        if let Some(motivo) = &self.sessao.impedimento {
            self.erro = Some(motivo.clone());
            cx.notify();
            return;
        }
        let antes = self.sala.replace(sala);
        self.erro = None;
        self.escolha = None;
        let servidor = self.servidor.clone();
        let pedido = cx.background_spawn(async move { servidor.cracha(sala) });
        self.entrando = Some(cx.spawn(async move |this, cx| {
            let resposta = pedido.await;
            let _ = this.update(cx, |this, cx| {
                match resposta {
                    Ok(cracha) => this.call.entrar(&cracha.url, &cracha.token),
                    Err(erro) if erro.sessao_caiu() => cx.emit(Saiu::SessaoCaiu(erro.texto)),
                    Err(erro) => {
                        // Recusado numa sala, continuo na outra em que já estava.
                        this.sala = antes.filter(|_| this.estado.situacao != Situacao::Fora);
                        this.erro = Some(erro.texto);
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn sair_da_call(&mut self, cx: &mut Context<Self>) {
        self.entrando = None;
        self.sala = None;
        self.escolha = None;
        self.call.sair();
        cx.notify();
    }

    fn escolher(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let foco = cx.focus_handle();
        foco.focus(window, cx);
        let achadas = cx.background_spawn(async { fontes() });
        let procura = cx.spawn(async move |this, cx| {
            let achadas = achadas.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(escolha) = &mut this.escolha {
                    escolha.fontes = Some(achadas);
                }
                cx.notify();
            });
        });
        self.escolha = Some(Escolha::nova(self.berserk(), foco, Some(procura)));
        cx.notify();
    }

    fn lateral(&self, cx: &Context<Self>) -> impl IntoElement {
        let servidor = self.sessao.servidor.as_ref().map(|s| s.nome.clone());
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(240.))
            .h_full()
            .bg(rgb(tema::LATERAL))
            .child(
                div()
                    .flex_none()
                    .px(px(20.))
                    .pt(px(18.))
                    .pb(px(14.))
                    .text_size(px(16.))
                    .font_weight(FontWeight::EXTRA_BOLD)
                    .text_color(rgb(tema::TEXTO_FORTE))
                    .truncate()
                    .child(servidor.unwrap_or_else(|| "Nenhum servidor".into())),
            )
            .child(
                div()
                    .id("salas")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .px(px(12.))
                    .gap(px(2.))
                    .overflow_y_scroll()
                    .child(rotulo("SALAS DE VOZ").px(px(8.)).pb(px(6.)))
                    .children(self.salas.iter().map(|sala| self.sala(sala, cx))),
            )
            .child(self.rodape(cx))
    }

    fn sala(&self, sala: &Sala, cx: &Context<Self>) -> impl IntoElement {
        let id = sala.id;
        let aqui = self.sala == Some(id);
        // Na minha sala, quem sabe primeiro é a própria call; nas outras, a lista do servidor.
        let pessoas: Vec<Pessoa> = if aqui && !self.estado.pessoas.is_empty() {
            self.estado.pessoas.clone()
        } else {
            sala.participants
                .iter()
                .map(|p| Pessoa {
                    identidade: p.identity.clone(),
                    nome: p.name.clone(),
                    mudo: p.muted,
                    surdo: p.surdo,
                    transmitindo: p.screen,
                    ..Default::default()
                })
                .collect()
        };
        let cor = if aqui {
            tema::TEXTO_FORTE
        } else {
            tema::TEXTO_APAGADO
        };
        let cor_do_icone = if aqui {
            tema::ACENTO_TEXTO
        } else {
            tema::TEXTO_APAGADO
        };
        div()
            .flex_none()
            .child(
                div()
                    .id(("sala", id as usize))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .h(px(38.))
                    .px(px(8.))
                    .rounded(px(8.))
                    .border_2()
                    .border_color(rgba(0x00000000))
                    .cursor_pointer()
                    .tab_index(0)
                    .text_size(px(14.))
                    .font_weight(if aqui {
                        FontWeight::BOLD
                    } else {
                        FontWeight::SEMIBOLD
                    })
                    .text_color(rgb(cor))
                    .when(aqui, |d| d.bg(rgb(tema::REALCE)))
                    .hover(|s| s.bg(rgb(tema::REALCE)).text_color(rgb(tema::TEXTO_FORTE)))
                    .focus_visible(|s| s.border_color(rgb(tema::FOCO)))
                    .on_click(cx.listener(move |this, _, _, cx| this.entrar_na_sala(id, cx)))
                    .child(icone(icones::ALTO_FALANTE, 16.).text_color(rgb(cor_do_icone)))
                    .child(div().flex_1().truncate().child(sala.name.clone())),
            )
            .children(pessoas.iter().map(|p| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .h(px(30.))
                    .pl(px(26.))
                    .pr(px(8.))
                    .text_size(px(13.))
                    .text_color(rgb(if p.falando {
                        tema::TEXTO_FORTE
                    } else {
                        tema::TEXTO
                    }))
                    .child(
                        inicial(&p.nome, 20., cor_do_circulo(p))
                            .when(p.falando, |d| d.border_2().border_color(rgb(tema::ACENTO))),
                    )
                    .child(div().flex_1().truncate().child(p.nome.clone()))
                    .children(marcas(p))
            }))
    }

    fn rodape(&self, cx: &Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.))
            .h(px(56.))
            .px(px(14.))
            .border_t_1()
            .border_color(rgb(tema::REALCE))
            .child(inicial(&self.sessao.eu.nome, 30., tema::BOTAO))
            .child(
                div()
                    .flex_1()
                    .truncate()
                    .text_size(px(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(tema::TEXTO_FORTE))
                    .child(self.sessao.eu.nome.clone()),
            )
            .child(
                div()
                    .id("trocar-conta")
                    .flex_none()
                    .px(px(8.))
                    .py(px(4.))
                    .rounded(px(6.))
                    .border_2()
                    .border_color(rgba(0x00000000))
                    .cursor_pointer()
                    .tab_index(0)
                    .text_size(px(13.))
                    .text_color(rgb(tema::TEXTO_APAGADO))
                    .hover(|s| s.bg(rgb(tema::REALCE)).text_color(rgb(tema::TEXTO_FORTE)))
                    .focus_visible(|s| s.border_color(rgb(tema::FOCO)))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(Saiu::PorVontade)))
                    .child("Trocar conta"),
            )
    }

    fn cartao(&self, pessoa: &Pessoa, pequeno: bool, cx: &Context<Self>) -> Stateful<Div> {
        let quem = pessoa.identidade.clone();
        div()
            .id(SharedString::from(quem.clone()))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(if pequeno { 6. } else { 10. }))
            .overflow_hidden()
            .rounded(px(12.))
            .bg(rgb(tema::CAIXA))
            .border_2()
            .border_color(rgb(if pessoa.falando {
                tema::ACENTO
            } else {
                tema::REALCE
            }))
            .child(inicial(
                &pessoa.nome,
                if pequeno { 36. } else { 84. },
                cor_do_circulo(pessoa),
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(6.))
                    .max_w_full()
                    .px(px(10.))
                    .text_size(px(if pequeno { 13. } else { 16. }))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(tema::TEXTO_FORTE))
                    .child(div().min_w_0().truncate().child(pessoa.nome.clone()))
                    .children(marcas(pessoa)),
            )
            .when(pessoa.transmitindo && !pessoa.eu && !pequeno, |d| {
                d.child(
                    botao(
                        SharedString::from(format!("assistir-{quem}")),
                        Tom::Principal,
                        Some(icones::OLHO),
                        "Assistir",
                    )
                    .h(px(38.))
                    .on_click(
                        cx.listener(move |this, _, _, _| this.call.assistir(Some(quem.clone()))),
                    ),
                )
            })
            .when(pessoa.transmitindo && pessoa.eu && !pequeno, |d| {
                d.child(
                    div()
                        .text_size(px(13.))
                        .text_color(rgb(tema::ACENTO_TEXTO))
                        .child("transmitindo a tela"),
                )
            })
    }

    fn meio(&self, cx: &Context<Self>) -> AnyElement {
        if self.sala.is_none() {
            let explica = if self.salas.is_empty() {
                "As salas de voz aparecem ao lado."
            } else {
                "Escolha uma sala de voz ao lado para entrar."
            };
            return vazio("Você não está em nenhuma call", explica).into_any_element();
        }
        if self.estado.pessoas.is_empty() {
            return vazio("Entrando na call…", "").into_any_element();
        }
        let pessoas = &self.estado.pessoas;
        if let Some(quem) = &self.estado.assistindo {
            let dono = pessoas.iter().find(|p| p.identidade == *quem);
            return self.live(dono, cx).into_any_element();
        }
        // Até quatro, duas colunas; daí em diante três, que é o grupo inteiro sem rolar.
        let colunas = match pessoas.len() {
            0 | 1 => 1,
            2..=4 => 2,
            _ => 3,
        };
        div()
            .grid()
            .grid_cols(colunas)
            .grid_rows((pessoas.len() as u16).div_ceil(colunas))
            .flex_1()
            .min_h_0()
            .gap(px(16.))
            .children(pessoas.iter().map(|p| self.cartao(p, false, cx)))
            .into_any_element()
    }

    fn live(&self, dono: Option<&Pessoa>, cx: &Context<Self>) -> impl IntoElement {
        let dono = dono.map(|p| p.nome.as_str()).unwrap_or_default();
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(px(14.))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(self.palco.clone())
                    .child(
                        div()
                            .absolute()
                            .top(px(12.))
                            .left(px(12.))
                            .px(px(10.))
                            .py(px(5.))
                            .rounded(px(8.))
                            .bg(rgba(0x110d0dd9))
                            .text_size(px(13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(tema::TEXTO_FORTE))
                            .child(format!("Tela de {dono}")),
                    )
                    .child(
                        div().absolute().top(px(12.)).right(px(12.)).child(
                            botao(
                                "parar-de-assistir",
                                Tom::Comum,
                                Some(icones::FECHAR),
                                "Parar de assistir",
                            )
                            .h(px(36.))
                            .px(px(12.))
                            .on_click(cx.listener(|this, _, _, _| this.call.assistir(None))),
                        ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .justify_center()
                    .gap(px(10.))
                    .children(
                        self.estado
                            .pessoas
                            .iter()
                            .map(|p| self.cartao(p, true, cx).w(px(150.)).h(px(84.))),
                    ),
            )
    }

    fn controles(&self, cx: &Context<Self>) -> impl IntoElement {
        let e = &self.estado;
        let fala = e.microfone && !e.surdo;
        let surdo = e.surdo;
        let dentro = e.situacao == Situacao::Dentro;
        let microfone = if fala {
            botao(
                "microfone",
                Tom::Comum,
                Some(icones::MICROFONE),
                "Microfone",
            )
        } else {
            botao(
                "microfone",
                Tom::Desligado,
                Some(icones::MICROFONE_MUDO),
                "Mudo",
            )
        };
        let fone = if surdo {
            botao(
                "fone",
                Tom::Desligado,
                Some(icones::FONE_DESLIGADO),
                "Sem som",
            )
        } else {
            botao("fone", Tom::Comum, Some(icones::FONE), "Fone")
        };
        let tela = if e.transmitindo {
            botao(
                "tela",
                Tom::Desligado,
                Some(icones::TELA),
                "Parar de transmitir",
            )
            .on_click(cx.listener(|this, _, _, _| this.call.parar_de_transmitir()))
        } else {
            botao("tela", Tom::Comum, Some(icones::TELA), "Transmitir tela")
                .on_click(cx.listener(|this, _, window, cx| this.escolher(window, cx)))
        };
        div()
            .flex()
            .flex_none()
            .justify_center()
            .gap(px(10.))
            .child(microfone.on_click(cx.listener(move |this, _, _, _| this.call.microfone(!fala))))
            .child(fone.on_click(cx.listener(move |this, _, _, _| this.call.surdo(!surdo))))
            .when(dentro, |d| d.child(tela))
            .child(
                botao(
                    "sair-da-call",
                    Tom::Principal,
                    Some(icones::DESLIGAR),
                    "Sair da call",
                )
                .on_click(cx.listener(|this, _, _, cx| this.sair_da_call(cx))),
            )
    }
}

impl Render for Casa {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let aviso = match self.estado.situacao {
            Situacao::Voltando => Some("A conexão caiu. Voltando para a call…".to_owned()),
            _ => self.erro.clone().or_else(|| self.estado.aviso.clone()),
        };
        div()
            .relative()
            .flex()
            .flex_1()
            .min_h_0()
            .child(self.lateral(cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .p(px(24.))
                    .gap(px(18.))
                    .child(self.meio(cx))
                    .children(aviso.map(|a| recado(a).flex_none()))
                    .when(self.sala.is_some(), |d| d.child(self.controles(cx))),
            )
            .children(
                self.escolha
                    .as_ref()
                    .map(|e| deferred(e.desenhar(self.berserk(), cx))),
            )
    }
}

fn cor_do_circulo(p: &Pessoa) -> tema::Cor {
    if p.eu { tema::BOTAO } else { tema::BORDA }
}

/// O microfone e o fone desligados, e a tela no ar.
fn marcas(p: &Pessoa) -> Vec<AnyElement> {
    let marca = |nome, cor| icone(nome, 14.).text_color(rgb(cor)).into_any_element();
    let mut marcas = Vec::new();
    if p.transmitindo {
        marcas.push(marca(icones::TELA, tema::ACENTO_TEXTO));
    }
    if p.mudo {
        marcas.push(marca(icones::MICROFONE_MUDO, tema::TEXTO_APAGADO));
    }
    if p.surdo {
        marcas.push(marca(icones::FONE_DESLIGADO, tema::TEXTO_APAGADO));
    }
    marcas
}

fn vazio(titulo: &'static str, explica: &'static str) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .child(
            div()
                .text_size(px(20.))
                .font_weight(FontWeight::EXTRA_BOLD)
                .text_color(rgb(tema::TEXTO_FORTE))
                .child(titulo),
        )
        .child(
            div()
                .text_size(px(15.))
                .text_color(rgb(tema::TEXTO_APAGADO))
                .child(explica),
        )
}

/// Gente e telas inventadas, para ver a tela sem entrar em call nenhuma.
#[cfg(feature = "foto")]
impl Casa {
    pub fn de_mentira(qual: &str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        use nucleo::protocolo::{Membro, NaSala, Servidor as Grupo};

        let call = Call::nova(call::Aparelhos::DeMentira).expect("a thread da call abre");
        let sessao = Sessao {
            eu: Membro {
                id: 1,
                nome: "Você".into(),
                turbo: true,
            },
            servidor: Some(Grupo {
                id: 1,
                nome: "Servidor de teste".into(),
            }),
            ..Default::default()
        };
        let mut casa = Self::parada(
            Servidor::novo("http://127.0.0.1:9"),
            sessao,
            call,
            window,
            cx,
        );
        let sala = |id, nome: &str, participants| Sala {
            id,
            name: nome.into(),
            tipo: "voz".into(),
            participants,
        };
        let beto = NaSala {
            identity: "u9".into(),
            name: "Beto".into(),
            muted: true,
            ..Default::default()
        };
        casa.salas = vec![
            sala(1, "Geral", vec![]),
            sala(2, "Jogando", vec![beto]),
            sala(3, "Só música", vec![]),
        ];
        if qual == "casa" {
            return casa;
        }
        let pessoa = |id: &str, nome: &str| Pessoa {
            identidade: id.into(),
            nome: nome.into(),
            ..Default::default()
        };
        casa.sala = Some(1);
        casa.estado = Estado {
            situacao: Situacao::Dentro,
            microfone: true,
            pessoas: vec![
                Pessoa {
                    eu: true,
                    falando: true,
                    ..pessoa("u1", "Você")
                },
                Pessoa {
                    transmitindo: true,
                    ..pessoa("u2", "Ana")
                },
                Pessoa {
                    mudo: true,
                    ..pessoa("u3", "Caio")
                },
                Pessoa {
                    mudo: true,
                    surdo: true,
                    ..pessoa("u4", "Duda com um nome bem comprido mesmo")
                },
            ],
            ..Default::default()
        };
        match qual {
            "live" => {
                casa.estado.assistindo = Some("u2".into());
                casa.palco
                    .update(cx, |p, cx| p.trocar(quadro_de_cores(), window, cx));
            }
            "escolher" => casa.escolha = Some(Escolha::de_mentira(cx)),
            "aviso" => {
                casa.estado.aviso =
                    Some("Você está na call, mas sem microfone: nenhum aparelho encontrado".into());
            }
            _ => {}
        }
        casa
    }
}

#[cfg(feature = "foto")]
impl Casa {
    pub fn trocar_quadro(
        &mut self,
        i: u32,
        largura: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let altura = largura * 9 / 16;
        let quadro = call::Quadro {
            largura,
            altura,
            bgra: vec![(i % 251) as u8; (largura * altura * 4) as usize],
        };
        self.palco.update(cx, |p, cx| p.trocar(quadro, window, cx));
    }
}

/// Azul à esquerda, vermelho à direita, verde embaixo: cor trocada ou imagem virada se vê.
#[cfg(feature = "foto")]
fn quadro_de_cores() -> call::Quadro {
    let (largura, altura) = (1280u32, 720u32);
    let mut bgra = Vec::with_capacity((largura * altura * 4) as usize);
    for y in 0..altura {
        for x in 0..largura {
            let vermelho = (x * 255 / largura) as u8;
            bgra.extend([255 - vermelho, (y * 255 / altura) as u8, vermelho, 255]);
        }
    }
    call::Quadro {
        largura,
        altura,
        bgra,
    }
}
