//! O bot de música na conversa: o menu dos comandos, o que ele responde e os cartões dele.

use super::Chat;
use crate::{
    campo,
    icones::{self, icone},
    imagens::{Como, Pedido},
    musica::{avatar_do_bot, selo_do_bot},
    pecas::{FORTE, NEGRITO, PRETO, TENUE, dica},
};
use futures::future::Either;
use gpui::{
    AnyElement, App, Context, Div, KeyDownEvent, MouseButton, ObjectFit, SharedString, Stateful,
    StyledImage, div, img, prelude::*, px, rgb, rgba,
};
use nucleo::{
    musica::{
        Comando, NoMenu, Situacao, SituacaoDaLista, aviso_de_corte, duracao, parece_playlist,
        quantas_musicas, situacao, situacao_da_lista,
    },
    protocolo::{ItemDaMusica, Mensagem, MensagemDoBot, Onde, PlaylistDoBot, SalaDoBot},
    tema, tempo,
};
use std::time::Duration;

/// De quanto em quanto se olha se o bot ainda se prepara neste computador.
const OLHAR: Duration = Duration::from_millis(500);
const SO_NAS_SALAS: &str = "O bot de música só atende nas salas de texto de um servidor.";

impl Chat {
    // ---- os comandos ----

    pub(super) fn comandar(&mut self, qual: Comando, argumento: String, cx: &mut Context<Self>) {
        let Some(lugar) = self.lugar else { return };
        let Onde::Sala(sala) = lugar else {
            self.dizer_so_a_mim(SO_NAS_SALAS.into(), qual, cx);
            return;
        };
        let procurando = (qual == Comando::Tocar && !argumento.is_empty()).then(|| {
            let diz = if parece_playlist(&argumento) {
                "Abrindo a playlist…".to_owned()
            } else {
                format!("Procurando \"{argumento}\"…")
            };
            (self.dizer_so_a_mim(diz.clone(), qual, cx), diz)
        });
        let (eu, musica) = (cx.weak_entity(), self.comum.musica.clone());
        let andou = move |texto: Option<String>, cx: &mut App| {
            let _ = eu.update(cx, |this, cx| {
                if let Some(antes) = this.andamento.take() {
                    this.tirar_local(antes, cx);
                }
                // Uma linha só para quem pediu, na sala em que pediu.
                if let Some(texto) = texto.filter(|_| this.lugar == Some(lugar)) {
                    this.andamento = Some(this.dizer_so_a_mim(texto, qual, cx));
                }
            });
        };
        let mut faz = musica.update(cx, |m, cx| m.comandar(sala, (qual, argumento), andou, cx));
        cx.spawn(async move |this, cx| {
            let resposta = loop {
                let olha = cx.background_executor().timer(OLHAR);
                match futures::future::select(faz, olha).await {
                    Either::Left((resposta, _)) => break resposta,
                    Either::Right(((), ainda)) => faz = ainda,
                }
                let _ = this.update(cx, |this, cx| {
                    let veio = this.comum.musica.read(cx).preparando();
                    if let Some((local, diz)) = &procurando {
                        let prepara = |veio| {
                            format!(
                                "Preparando o bot neste computador, só na primeira vez: {veio}%"
                            )
                        };
                        this.trocar_local(*local, veio.map_or_else(|| diz.clone(), prepara), cx);
                    }
                });
            };
            let _ = this.update(cx, |this, cx| {
                if let Some((procurando, _)) = procurando {
                    this.tirar_local(procurando, cx);
                }
                match resposta {
                    Ok(mensagem) => this.chegou_a_minha(lugar, mensagem, cx),
                    // Quem trocou de sala na espera não a recebe no meio de outra conversa.
                    Err(erro) if this.lugar == Some(lugar) => {
                        this.dizer_so_a_mim(erro, qual, cx);
                    }
                    Err(_) => {}
                }
            });
        })
        .detach();
    }

    /// Uma resposta do bot que só eu vejo. Devolve o número dela, para tirar depois.
    fn dizer_so_a_mim(&mut self, texto: String, qual: Comando, cx: &mut Context<Self>) -> i64 {
        self.locais += 1;
        let id = -self.locais;
        let eu = self.comum.dados.read(cx).eu();
        let mensagem = Mensagem {
            id,
            criado_em: tempo::agora(),
            autor_id: Some(eu.id),
            nome: eu.nome.clone(),
            bot: Some(MensagemDoBot::Texto {
                cmd: Some(qual.nome().into()),
                texto,
                playlist: None,
            }),
            ..Default::default()
        };
        self.receber(vec![mensagem], &[], cx);
        id
    }

    fn trocar_local(&mut self, id: i64, diz: String, cx: &mut Context<Self>) {
        let dela = self.mensagens.iter_mut().find(|m| m.id == id);
        if let Some(MensagemDoBot::Texto { texto, .. }) = dela.and_then(|m| m.bot.as_mut())
            && *texto != diz
        {
            *texto = diz;
            self.acertar_a_lista();
            cx.notify();
        }
    }

    fn tirar_local(&mut self, id: i64, cx: &mut Context<Self>) {
        self.receber(Vec::new(), &[id], cx);
    }

    // ---- o menu ----

    fn no_menu(&self, cx: &App) -> Vec<&'static NoMenu> {
        match self.lugar {
            Some(Onde::Sala(_)) if self.anexo.is_none() => {
                Comando::que_comecam(self.campo.read(cx).texto())
            }
            _ => Vec::new(),
        }
    }

    fn escolhido_no_menu(&self, cx: &App) -> Option<&'static NoMenu> {
        let todos = self.no_menu(cx);
        let i = self.comando_escolhido.min(todos.len().checked_sub(1)?);
        todos.get(i).copied()
    }

    fn completar(&mut self, qual: Comando, cx: &mut Context<Self>) {
        self.comando_escolhido = 0;
        let texto = format!("/{} ", qual.nome());
        self.campo.update(cx, |c, cx| c.por(&texto, cx));
        cx.notify();
    }

    /// Com o menu aberto, as setas, o Tab, o Enter e o Esc são dele.
    pub(super) fn teclas_do_menu(&self, d: Div, cx: &Context<Self>) -> Div {
        let quantos = self.no_menu(cx).len();
        if quantos == 0 {
            return d;
        }
        let anda = move |this: &mut Self, passo: usize, cx: &mut Context<Self>| {
            this.comando_escolhido = (this.comando_escolhido + passo) % quantos;
            cx.stop_propagation();
            cx.notify();
        };
        d.capture_action(cx.listener(move |this, _: &campo::Cima, _, cx| {
            anda(this, quantos - 1, cx);
        }))
        .capture_action(cx.listener(move |this, _: &campo::Baixo, _, cx| anda(this, 1, cx)))
        .capture_action(cx.listener(|this, _: &crate::janela::Adiante, _, cx| {
            if let Some(este) = this.escolhido_no_menu(cx) {
                this.completar(este.qual, cx);
                cx.stop_propagation();
            }
        }))
        .capture_action(cx.listener(|this, _: &campo::Confirmar, _, cx| {
            let Some(este) = this.escolhido_no_menu(cx) else {
                return;
            };
            // O nome já inteiro de um comando que não pede nada vai direto.
            let inteiro = this.campo.read(cx).texto()[1..].eq_ignore_ascii_case(este.qual.nome());
            if !inteiro || este.argumento.is_some() {
                this.completar(este.qual, cx);
                cx.stop_propagation();
            }
        }))
        .capture_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| {
            if e.keystroke.key == "escape" {
                this.campo.update(cx, |c, cx| c.por("", cx));
                cx.stop_propagation();
                cx.notify();
            }
        }))
    }

    pub(super) fn menu_de_comandos(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let escolhido = self.escolhido_no_menu(cx)?.qual;
        let linhas = self.no_menu(cx).into_iter().enumerate().map(|(i, c)| {
            let qual = c.qual;
            div()
                .id(("comando", i))
                .flex()
                .items_center()
                .gap(px(12.))
                .px(px(10.))
                .py(px(9.))
                .rounded(px(8.))
                .cursor_pointer()
                .when(qual == escolhido, |d| d.bg(rgba(TENUE)))
                .on_hover(cx.listener(move |this, dentro: &bool, _, cx| {
                    if *dentro && this.comando_escolhido != i {
                        this.comando_escolhido = i;
                        cx.notify();
                    }
                }))
                // Antes do clique, que tiraria o cursor do campo.
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        window.prevent_default();
                        cx.stop_propagation();
                        this.completar(qual, cx);
                    }),
                )
                .child(
                    div()
                        .min_w(px(64.))
                        .font_weight(NEGRITO)
                        .text_color(rgb(tema::TEXTO_FORTE))
                        .child(format!("/{}", qual.nome())),
                )
                .children(c.argumento.map(|a| {
                    sub()
                        .text_size(px(12.))
                        .px(px(6.))
                        .py(px(2.))
                        .rounded(px(5.))
                        .bg(rgb(tema::REALCE))
                        .child(a)
                }))
                .child(
                    sub()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_right()
                        .child(c.descricao),
                )
        });
        let menu = div()
            .occlude()
            .absolute()
            .left_0()
            .right_0()
            .bottom(px(8.))
            .flex()
            .flex_col()
            .p(px(6.))
            .rounded(px(12.))
            .bg(rgb(tema::CAIXA))
            .border_1()
            .border_color(rgb(tema::BORDA))
            .shadow_lg()
            .text_size(px(15.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .px(px(10.))
                    .pt(px(6.))
                    .pb(px(8.))
                    .text_size(px(11.))
                    .font_weight(PRETO)
                    .text_color(rgb(tema::TEXTO_APAGADO))
                    .child(avatar_do_bot(18.))
                    .child("MÚSICA"),
            )
            .children(linhas);
        // Um ponto sem altura logo acima do campo, de onde o menu cresce para cima.
        Some(
            div()
                .relative()
                .flex_none()
                .mx(px(20.))
                .child(gpui::deferred(menu))
                .into_any_element(),
        )
    }

    // ---- a resposta ----

    /// Quem usou o comando, o nome do bot e o que ele respondeu.
    pub(super) fn do_bot(
        &self,
        m: &Mensagem,
        bot: &MensagemDoBot,
        cx: &Context<Self>,
    ) -> AnyElement {
        let em_cor = || div().font_weight(FORTE).text_color(rgb(tema::ACENTO_TEXTO));
        div()
            .children(bot.comando().map(|comando| {
                sub()
                    .flex()
                    .gap(px(4.))
                    .child(
                        em_cor().child(
                            self.do_autor(m, ("pediu", m.id as u64), cx)
                                .hover(|s| s.underline())
                                .child(m.nome.clone()),
                        ),
                    )
                    .child("usou")
                    .child(em_cor().child(format!("/{comando}")))
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .font_weight(NEGRITO)
                            .text_color(rgb(tema::TEXTO_FORTE))
                            .child("Música"),
                    )
                    .child(selo_do_bot())
                    .child(sub().text_size(px(11.)).child(tempo::hora(m.criado_em))),
            )
            .child(self.resposta(m, bot, cx))
            .into_any_element()
    }

    fn resposta(&self, m: &Mensagem, bot: &MensagemDoBot, cx: &Context<Self>) -> AnyElement {
        match bot {
            MensagemDoBot::Texto {
                playlist: Some(p), ..
            } => self.cartao_da_lista(m.id, p, cx),
            MensagemDoBot::Texto { texto, .. } => {
                let id = m.id;
                let apaga = || {
                    elo(("apagar", id as u64), "apagar")
                        .on_click(cx.listener(move |this, _, _, cx| this.tirar_local(id, cx)))
                };
                div()
                    .child(div().line_height(px(21.75)).child(texto.clone()))
                    .when(id < 0, |d| {
                        let aviso = sub().flex().mt(px(4.)).text_size(px(12.));
                        d.child(aviso.child("Só você vê isto · ").child(apaga()))
                    })
                    .into_any_element()
            }
            MensagemDoBot::Fila {
                tocando,
                fila,
                mais,
                tocou_segundos,
                ..
            } => a_fila(tocando, fila, *mais, *tocou_segundos),
            MensagemDoBot::Tocando {
                item, sala, pulou, ..
            } => {
                let nasceu = Situacao::Tocando { botoes: false };
                div()
                    .children(
                        pulou
                            .as_ref()
                            .map(|pulou| sub().mt(px(2.)).child(format!("Pulou \"{pulou}\"."))),
                    )
                    .child(self.cartao(m.id, item, nasceu, sala, cx))
                    .into_any_element()
            }
            MensagemDoBot::NaFila {
                item,
                posicao,
                sala,
                ..
            } => self.cartao(m.id, item, Situacao::NaFila(*posicao), sala, cx),
        }
    }

    /// Só o cartão mais novo de uma música é o principal: os outros contam a história e encolhem.
    fn principal(&self, mensagem: i64, uid: &str) -> bool {
        let mut cartoes = self.mensagens.iter().rev().filter(|m| match &m.bot {
            Some(MensagemDoBot::Tocando { item, .. } | MensagemDoBot::NaFila { item, .. }) => {
                item.uid == uid
            }
            _ => false,
        });
        cartoes.next().is_some_and(|m| m.id == mensagem)
    }

    fn cartao(
        &self,
        mensagem: i64,
        item: &ItemDaMusica,
        nasceu: Situacao,
        sala: &SalaDoBot,
        cx: &Context<Self>,
    ) -> AnyElement {
        let principal = self.principal(mensagem, &item.uid);
        let agora = situacao(item, nasceu, self.comum.musica.read(cx).estado(sala.id, cx));
        let (rotulo, cor) = match agora {
            Situacao::Tocando { .. } => {
                (format!("Tocando agora{}", na_sala(sala)), tema::VERDE_TEXTO)
            }
            Situacao::NaFila(1) => ("Na fila — é a próxima".into(), tema::ACENTO_TEXTO),
            Situacao::NaFila(n) => (format!("Na fila — {n}ª"), tema::ACENTO_TEXTO),
            Situacao::Tocou => ("Tocou".into(), tema::TEXTO_APAGADO),
        };
        let botoes = principal && agora == (Situacao::Tocando { botoes: true });
        let passou = !principal || agora == Situacao::Tocou;
        moldura(&item.capa, passou)
            .child(
                info()
                    .child(o_rotulo(&rotulo, cor))
                    .child(o_titulo(mensagem, &item.titulo))
                    .child(sobre(item, &item.pediu.nome, &item.origem))
                    .when(botoes, |d| d.child(self.botoes(mensagem, cx))),
            )
            .into_any_element()
    }

    fn cartao_da_lista(&self, mensagem: i64, p: &PlaylistDoBot, cx: &Context<Self>) -> AnyElement {
        let musica = self.comum.musica.read(cx);
        let agora = situacao_da_lista(p, musica.estado(p.sala.id, cx));
        let corte = aviso_de_corte(p);
        let tirar = || {
            let id = p.id.clone();
            elo(("tirar", mensagem as u64), "tirar da fila").on_click(
                cx.listener(move |this, _, _, cx| this.comandar(Comando::Tirar, id.clone(), cx)),
            )
        };
        match agora {
            SituacaoDaLista::Tocando { item, n, botoes } => {
                let rotulo = format!("Tocando {n} de {}{}", p.quantas, na_sala(&p.sala));
                let corte = corte.map(|c| format!(" · {c}")).unwrap_or_default();
                let de_onde = div().min_w_0().truncate();
                moldura(&item.capa, false).child(
                    info()
                        .child(o_rotulo(&rotulo, tema::VERDE_TEXTO))
                        .child(o_titulo(mensagem, &item.titulo))
                        .child(sobre(item, &p.pediu.nome, &p.origem))
                        .child(
                            sub()
                                .flex()
                                .child(de_onde.child(format!("{}{corte}", p.nome)))
                                .when(botoes, |d| d.child(" · ").child(tirar())),
                        )
                        .when(botoes, |d| d.child(self.botoes(mensagem, cx))),
                )
            }
            SituacaoDaLista::NaFila {
                depois_de,
                continua,
            } => {
                let verbo = if continua { "continua" } else { "começa" };
                let rotulo = format!("Playlist na fila — {verbo} depois de {depois_de}");
                let quantas = corte.unwrap_or_else(|| quantas_musicas(p.quantas));
                let mut quantas = maiuscula(&quantas);
                if p.duracao > 0. {
                    quantas += &format!(" · {}", duracao(p.duracao));
                }
                let linha = sub().flex().flex_wrap();
                moldura(&p.primeira.capa, false).child(
                    info()
                        .child(o_rotulo(&rotulo, tema::ACENTO_TEXTO))
                        .child(o_titulo(mensagem, &p.nome))
                        .child(
                            linha
                                .child(format!("{quantas} · pediu "))
                                .child(quem_pediu(&p.pediu.nome))
                                .child(" · ")
                                .child(tirar()),
                        ),
                )
            }
            SituacaoDaLista::Tocou => {
                let quantas = quantas_musicas(p.quantas);
                moldura(&p.primeira.capa, true).child(
                    info()
                        .child(o_rotulo("Tocou", tema::TEXTO_APAGADO))
                        .child(o_titulo(mensagem, &p.nome))
                        .child(
                            sub()
                                .flex()
                                .child(format!("{quantas} · pediu "))
                                .child(quem_pediu(&p.pediu.nome)),
                        ),
                )
            }
        }
        .into_any_element()
    }

    fn botoes(&self, mensagem: i64, cx: &Context<Self>) -> Div {
        let botao = |qual: Comando, desenho, texto: &'static str| {
            div()
                .id(SharedString::from(format!("{} {mensagem}", qual.nome())))
                .flex()
                .items_center()
                .gap(px(6.))
                .h(px(32.))
                .px(px(12.))
                .rounded(px(8.))
                .bg(rgb(tema::REALCE))
                .text_size(px(13.))
                .font_weight(FORTE)
                .cursor_pointer()
                .hover(|s| s.bg(rgb(tema::BORDA)).text_color(rgb(tema::TEXTO_FORTE)))
                .child(icone(desenho, 16.).text_color(rgb(tema::TEXTO)))
                .child(texto)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.comandar(qual, String::new(), cx);
                }))
        };
        div()
            .flex()
            .flex_wrap()
            .gap(px(8.))
            .mt(px(5.))
            .child(botao(Comando::Pular, icones::PULAR, "Pular"))
            .child(botao(Comando::Parar, icones::PARAR, "Parar"))
            .child(botao(Comando::Fila, icones::FILA, "Fila"))
    }
}

fn na_sala(sala: &SalaDoBot) -> String {
    let nome = sala.nome.as_ref();
    nome.map(|n| format!(" na {n}")).unwrap_or_default()
}

fn maiuscula(texto: &str) -> String {
    let mut letras = texto.chars();
    let primeira = letras.next().into_iter().flat_map(char::to_uppercase);
    primeira.chain(letras).collect()
}

fn sub() -> Div {
    div()
        .text_size(px(13.))
        .text_color(rgb(tema::TEXTO_APAGADO))
}

/// Uma ação que se usa de vez em quando, sem cara de botão.
fn elo(id: (&'static str, u64), texto: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .underline()
        .cursor_pointer()
        .hover(|s| s.text_color(rgb(tema::TEXTO)))
        .child(texto)
}

fn info() -> Div {
    div().flex().flex_col().flex_1().min_w_0().gap(px(3.))
}

fn o_rotulo(texto: &str, cor: tema::Cor) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .text_size(px(11.))
        .font_weight(PRETO)
        .text_color(rgb(cor))
        .child(icone(icones::NOTA, 13.).text_color(rgb(cor)))
        .child(div().min_w_0().truncate().child(texto.to_uppercase()))
}

fn o_titulo(mensagem: i64, texto: &str) -> Stateful<Div> {
    div()
        .id(("titulo", mensagem as u64))
        .truncate()
        .font_weight(NEGRITO)
        .text_color(rgb(tema::TEXTO_FORTE))
        .tooltip(dica(texto.to_owned()))
        .child(texto.to_owned())
}

fn quem_pediu(nome: &str) -> Div {
    div()
        .font_weight(FORTE)
        .text_color(rgb(tema::TEXTO))
        .child(nome.to_owned())
}

fn sobre(item: &ItemDaMusica, pediu: &str, origem: &str) -> Div {
    let tempo = duracao(item.duracao);
    let antes = if item.autor.is_empty() {
        format!("{tempo} · pediu ")
    } else {
        format!("{} · {tempo} · pediu ", item.autor)
    };
    sub()
        .flex()
        .flex_wrap()
        .child(antes)
        .child(quem_pediu(pediu))
        .when(origem == "spotify", |d| d.child(" · veio do Spotify"))
}

fn capa(url: &str, (largura, altura): (f32, f32), raio: f32) -> impl IntoElement + use<> {
    let sem = move || {
        div()
            .w(px(largura))
            .h(px(altura))
            .rounded(px(raio))
            .bg(rgb(tema::REALCE))
            .into_any_element()
    };
    let pedido = Pedido {
        url: url.to_owned().into(),
        como: Como::encher(largura, altura, None),
        anima: false,
    };
    img(pedido.fonte())
        .flex_none()
        .w(px(largura))
        .h(px(altura))
        .rounded(px(raio))
        .object_fit(ObjectFit::Fill)
        .with_loading(sem)
        .with_fallback(sem)
}

fn caixa() -> Div {
    div()
        .mt(px(6.))
        .max_w(px(520.))
        .rounded(px(10.))
        .bg(rgb(tema::LATERAL))
        .border_1()
        .border_color(rgb(tema::REALCE))
}

fn moldura(a_capa: &str, passou: bool) -> Div {
    let tamanho = if passou { (88., 50.) } else { (132., 74.) };
    caixa()
        .flex()
        .gap(px(14.))
        .p(px(12.))
        .when(passou, |d| d.opacity(0.7))
        .child(capa(a_capa, tamanho, 6.))
}

fn a_fila(tocando: &ItemDaMusica, fila: &[ItemDaMusica], mais: i64, tocou: f64) -> AnyElement {
    let de = format!("{} de {}", duracao(tocou), duracao(tocando.duracao));
    let diz = |texto: String| sub().px(px(8.)).py(px(6.)).child(texto);
    let linhas = fila.iter().enumerate();
    caixa()
        .p(px(6.))
        .child(linha_da_fila(tocando, None, &de))
        .children(linhas.map(|(i, f)| linha_da_fila(f, Some(i + 1), &duracao(f.duracao))))
        .when(fila.is_empty(), |d| {
            d.child(diz("Depois desta, nada. Ponha mais com /tocar.".into()))
        })
        .when(mais > 0, |d| {
            d.child(diz(format!("E mais {mais} depois dessas.")))
        })
        .into_any_element()
}

/// Sem número é a que toca agora.
fn linha_da_fila(item: &ItemDaMusica, numero: Option<usize>, detalhe: &str) -> Div {
    let agora = numero.is_none();
    let numero = match numero {
        Some(n) => n.to_string().into_any_element(),
        None => icone(icones::TOCAR, 12.)
            .text_color(rgb(tema::VERDE_TEXTO))
            .into_any_element(),
    };
    div()
        .flex()
        .items_center()
        .gap(px(12.))
        .px(px(8.))
        .py(px(6.))
        .rounded(px(8.))
        .when(agora, |d| d.bg(rgba(0x2ea36a29)))
        .child(
            div()
                .flex()
                .flex_none()
                .justify_end()
                .w(px(18.))
                .font_weight(NEGRITO)
                .text_color(rgb(tema::TEXTO_APAGADO))
                .child(numero),
        )
        .child(capa(&item.capa, (64., 36.), 4.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .truncate()
                        .font_weight(NEGRITO)
                        .text_color(rgb(tema::TEXTO_FORTE))
                        .child(item.titulo.clone()),
                )
                .child(sub().child(format!("{detalhe} · pediu {}", item.pediu.nome))),
        )
}

#[cfg(feature = "foto")]
impl Chat {
    pub fn bot_de_mentira(&mut self, qual: &str, cx: &mut Context<Self>) {
        use serde_json::json;
        if qual == "bot-comandos" {
            return self.campo.update(cx, |c, cx| c.por("/", cx));
        }
        let estado = crate::musica::de_mentira();
        let (tocando, fila) = (estado.tocando, estado.fila);
        let sala = SalaDoBot {
            id: 1,
            nome: Some("Geral".into()),
        };
        let cmd = |c: &str| Some(c.to_owned());
        let lista = json!({
            "id": "p", "nome": "As de sempre", "quantas": 100, "total": 240, "maisDe": false,
            "duracao": 24_000., "origem": "spotify", "posicao": 2, "primeira": { "capa": "" },
            "sala": { "id": 1, "nome": "Geral" }, "pediu": { "id": 3, "nome": "Caio" },
        });
        let mut velha = tocando.clone();
        velha.uid = "z".into();
        velha.titulo = "A que já passou".into();
        let bots = if qual == "bot-fila" {
            vec![
                MensagemDoBot::Fila {
                    cmd: cmd("fila"),
                    tocando,
                    fila,
                    mais: 3,
                    tocou_segundos: 63.,
                    sala,
                },
                MensagemDoBot::Texto {
                    cmd: cmd("tocar"),
                    texto: String::new(),
                    playlist: serde_json::from_value(lista).ok(),
                },
            ]
        } else {
            vec![
                MensagemDoBot::Tocando {
                    cmd: cmd("tocar"),
                    item: velha,
                    sala: sala.clone(),
                    pulou: None,
                },
                MensagemDoBot::NaFila {
                    cmd: cmd("tocar"),
                    item: fila[0].clone(),
                    posicao: 1,
                    sala: sala.clone(),
                },
                MensagemDoBot::Tocando {
                    cmd: cmd("pular"),
                    item: tocando,
                    sala,
                    pulou: Some("A que já passou".into()),
                },
            ]
        };
        let agora = tempo::agora();
        let mensagens = bots.into_iter().zip(20..).map(|(bot, id)| Mensagem {
            id,
            criado_em: agora,
            autor_id: Some(2),
            nome: "Ana".into(),
            bot: Some(bot),
            ..Default::default()
        });
        self.receber(mensagens.collect(), &[], cx);
        self.dizer_so_a_mim("Procurando \"a terceira\"…".into(), Comando::Tocar, cx);
    }
}
