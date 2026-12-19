//! A página dos cargos: o nome, o nível, a cor e o que cada um pode.

use super::{
    Config, Folha, Pendente,
    cor::{EscolheCor, Escolheu},
    folha::{
        apertar, aviso, chave, com_nome, da_lista, folha, linha, linhas, lista_e_detalhe, miudo,
        secao, vazio,
    },
};
use crate::{
    campo::{self, Campo},
    comum::Comum,
    dados::Tipo,
    icones,
    pecas::{Tom, botao_de_icone, cor_do_cargo, explica},
};
use gpui::{
    AnyElement, App, ClickEvent, Context, Div, Entity, Pixels, Point, Subscription, WeakEntity,
    Window, div, prelude::*, px, rgb, rgba,
};
use nucleo::{
    permissoes::{destronados, empatados, nivel_para_cargo_novo, pode},
    protocolo::{Cargo, Permissao},
    tema,
};

const CORES: [&str; 7] = [
    "#e04852", "#e0a233", "#2ea36a", "#4a8fe7", "#c084fc", "#ec4899", "#99a1b0",
];
const COR_DE_NINGUEM: &str = "#99aab5";

/// A permissão, o nome dela no servidor e o que ela quer dizer.
type Explicada = (Permissao, &'static str, &'static str);

/// As permissões, por assunto.
const GRUPOS: [(&str, &[Explicada]); 4] = {
    use Permissao::*;
    [
        (
            "Moderação",
            &[
                (
                    Mutar,
                    "mutar",
                    "Cala para todos quem tem cargo abaixo do seu.",
                ),
                (
                    Desconectar,
                    "desconectar",
                    "Tira da sala de voz. A pessoa pode voltar.",
                ),
                (
                    Timeout,
                    "timeout",
                    "Por um tempo, a pessoa não fala nem escreve. De 1 minuto a 1 dia.",
                ),
                (
                    Expulsar,
                    "expulsar",
                    "Tira do servidor. Volta se tiver um convite.",
                ),
                (
                    Banir,
                    "banir",
                    "Tira do servidor e não deixa voltar. Também dá desbanir.",
                ),
                (
                    ApagarMensagens,
                    "apagarMensagens",
                    "A própria mensagem qualquer um apaga.",
                ),
            ],
        ),
        (
            "Pessoas e cargos",
            &[
                (DefinirCargo, "definirCargo", "Só cargos abaixo do seu."),
                (
                    GerirCargos,
                    "gerirCargos",
                    "Nome, cor, nível e permissões dos cargos.",
                ),
                (Convidar, "convidar", "Vem ligada para todo mundo."),
            ],
        ),
        (
            "Na call",
            &[
                (
                    TocarMusica,
                    "tocarMusica",
                    "O bot de música: /tocar, /pular e /parar no chat. Ver a fila (/fila) é de \
                     todos.",
                ),
                (
                    MoverPessoas,
                    "moverPessoas",
                    "Arrastar alguém de uma sala de voz para outra, na barra. Só quem está abaixo \
                     do seu cargo.",
                ),
            ],
        ),
        (
            "O servidor",
            &[
                (
                    GerirServidor,
                    "gerirServidor",
                    "Nome, foto e capa. Também deixa ver os convites vivos.",
                ),
                (
                    GerirSalas,
                    "gerirSalas",
                    "Inclui categorias e quem pode ver cada sala.",
                ),
                (
                    GerirSons,
                    "gerirSons",
                    "Só vale para o cargo MAIS ALTO do servidor.",
                ),
            ],
        ),
    ]
};

pub struct Cargos {
    comum: Comum,
    casa: WeakEntity<Config>,
    /// O que está na direita, com as mudanças ainda por salvar. `id` zero é um cargo novo.
    editando: Option<Cargo>,
    nome: Entity<Campo>,
    nivel: Entity<Campo>,
    cor: Entity<Campo>,
    ocupado: bool,
    apagando: bool,
    _ouve: Vec<Subscription>,
}

impl Cargos {
    pub fn nova(
        comum: Comum,
        casa: WeakEntity<Config>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let nome = cx.new(|cx| Campo::novo("Nome do cargo", cx).ate(24).de_pagina());
        let so_numero = |t: &str| t.chars().filter(char::is_ascii_digit).collect();
        let nivel = cx.new(|cx| Campo::novo("", cx).ate(2).com_filtro(so_numero).de_pagina());
        let so_hexa = |t: &str| {
            let t = t.trim().to_lowercase();
            t.chars()
                .filter(|c| *c == '#' || c.is_ascii_hexdigit())
                .collect()
        };
        let cor = cx.new(|cx| {
            Campo::novo("#rrggbb", cx)
                .ate(7)
                .com_filtro(so_hexa)
                .de_pagina()
        });
        let mut ouve: Vec<Subscription> = [&nome, &nivel, &cor]
            .map(|campo| {
                cx.subscribe_in(campo, window, |this, _, e, window, cx| match e {
                    campo::Evento::Confirmou => this.salvar(window, cx),
                    _ => this.leu_os_campos(cx),
                })
            })
            .into();
        ouve.push(cx.observe(&comum.dados, |_, _, cx| cx.notify()));
        let primeiro = comum.dados.read(cx).grupo.cargos.first().cloned();
        let mut pagina = Self {
            comum,
            casa,
            editando: None,
            nome,
            nivel,
            cor,
            ocupado: false,
            apagando: false,
            _ouve: ouve,
        };
        pagina.editar(primeiro, cx);
        pagina
    }

    fn editar(&mut self, cargo: Option<Cargo>, cx: &mut Context<Self>) {
        let c = cargo.clone().unwrap_or_default();
        self.nome.update(cx, |f, cx| f.por(c.nome, cx));
        self.nivel
            .update(cx, |f, cx| f.por(c.nivel.to_string(), cx));
        let cor = c.cor.unwrap_or_else(|| COR_DE_NINGUEM.into());
        self.cor.update(cx, |f, cx| f.por(cor, cx));
        let travado = cargo.as_ref().is_some_and(|c| self.travado(c, cx));
        for campo in [&self.nome, &self.nivel, &self.cor] {
            campo.update(cx, |f, cx| f.parar(travado, cx));
        }
        self.editando = cargo;
        self.apagando = false;
        cx.notify();
    }

    /// Trocar de cargo com alterações por salvar faz a barra tremer.
    fn escolher(&mut self, cargo: Option<Cargo>, cx: &mut Context<Self>) {
        if self.pendente(cx).is_some() {
            let casa = self.casa.clone();
            return cx.defer(move |cx| {
                let _ = casa.update(cx, |casa, cx| casa.tremer(cx));
            });
        }
        self.editar(cargo, cx);
    }

    fn leu_os_campos(&mut self, cx: &mut Context<Self>) {
        let nome = self.nome.read(cx).texto().to_owned();
        let nivel = self.nivel.read(cx).texto().parse().ok();
        let cor = self.cor.read(cx).texto().to_owned();
        if let Some(cargo) = &mut self.editando {
            cargo.nome = nome;
            cargo.nivel = nivel.unwrap_or(cargo.nivel);
            if cor_do_cargo(Some(&cor)).is_some() {
                cargo.cor = Some(cor);
            }
        }
        cx.notify();
    }

    fn escolher_cor(&mut self, onde: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let atual = self.editando.as_ref().and_then(|c| c.cor.as_deref());
        let atual = cor_do_cargo(atual.or(Some(COR_DE_NINGUEM))).unwrap_or_default();
        let cartao = cx.new(|_| EscolheCor::nova(atual));
        cx.subscribe(&cartao, |this, _, Escolheu(cor), cx| {
            this.cor.update(cx, |c, cx| c.por(cor, cx));
            this.leu_os_campos(cx);
        })
        .detach();
        self.comum
            .camadas
            .update(cx, |c, cx| c.abrir_cartao(onde, cartao, window, cx));
    }

    fn meu<'a>(&self, cx: &'a App) -> Option<&'a Cargo> {
        self.comum.dados.read(cx).eu().cargo.as_ref()
    }

    /// Os do meu nível para cima eu vejo, mas não mexo.
    fn travado(&self, cargo: &Cargo, cx: &App) -> bool {
        let (dono, nivel) = self.meu(cx).map_or((false, 0), |c| (c.dono, c.nivel));
        cargo.id != 0
            && !dono
            && self
                .original(cargo.id, cx)
                .is_some_and(|c| c.nivel >= nivel)
    }

    fn original<'a>(&self, id: i64, cx: &'a App) -> Option<&'a Cargo> {
        let cargos = &self.comum.dados.read(cx).grupo.cargos;
        cargos.iter().find(|c| c.id == id)
    }

    fn novo(&self, cx: &App) -> Cargo {
        let cargos = &self.comum.dados.read(cx).grupo.cargos;
        let niveis: Vec<i64> = cargos.iter().map(|c| c.nivel).collect();
        let (dono, nivel) = self.meu(cx).map_or((false, 0), |c| (c.dono, c.nivel));
        Cargo {
            nivel: nivel_para_cargo_novo(&niveis, nivel, dono),
            cor: Some(COR_DE_NINGUEM.into()),
            ..Default::default()
        }
    }

    fn quantos(&self, cargo: i64, cx: &App) -> usize {
        let membros = &self.comum.dados.read(cx).grupo.membros;
        membros
            .iter()
            .filter(|m| !m.banido && m.cargo.as_ref().is_some_and(|c| c.id == cargo))
            .count()
    }

    fn apagar(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(id) = self.editando.as_ref().map(|c| c.id) else {
            return;
        };
        if !std::mem::replace(&mut self.apagando, true) {
            return cx.notify();
        }
        self.ocupado = true;
        self.comum.clone().perguntar(
            move |s| s.apagar_cargo(id),
            |this: &mut Self, resposta, _, cx| {
                this.ocupado = false;
                match resposta {
                    Ok(()) => {
                        this.comum.atualizar(cx);
                        this.comum.recado(Tipo::Sucesso, "Cargo apagado.", cx);
                        this.editar(None, cx);
                    }
                    Err(erro) => this.comum.recado(Tipo::Erro, erro.texto, cx),
                }
                cx.notify();
            },
            window,
            cx,
        );
        cx.notify();
    }

    fn lista(&self, cx: &Context<Self>) -> Div {
        let cargos = &self.comum.dados.read(cx).grupo.cargos;
        let escolhido = self.editando.as_ref().map(|c| c.id);
        let linhas = cargos.iter().map(|c| {
            let cor = cor_do_cargo(c.cor.as_deref()).unwrap_or(tema::TEXTO_APAGADO);
            let cargo = c.clone();
            da_lista(("cargo", c.id as u64), escolhido == Some(c.id))
                .child(div().flex_none().size(px(12.)).rounded_full().bg(rgb(cor)))
                .child(div().flex_1().min_w_0().truncate().child(c.nome.clone()))
                .child(explica(self.quantos(c.id, cx).to_string()).text_size(px(12.)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.editando.as_ref().map(|c| c.id) != Some(cargo.id) {
                        this.escolher(Some(cargo.clone()), cx);
                    }
                }))
        });
        div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(2.))
            .children(linhas)
            .child(
                miudo(apertar(
                    "novo",
                    Tom::Fantasma,
                    "+ Criar cargo",
                    true,
                    cx.listener(|this, _, _, cx| {
                        let novo = this.novo(cx);
                        this.escolher(Some(novo), cx);
                    }),
                ))
                .mt(px(8.)),
            )
    }

    fn cores(&self, atual: Option<&str>, travado: bool, cx: &Context<Self>) -> Div {
        let amostras = CORES.iter().enumerate().map(|(i, &cor)| {
            let escolhida = atual.is_some_and(|a| a.eq_ignore_ascii_case(cor));
            div()
                .id(("cor", i))
                .size(px(28.))
                .rounded(px(6.))
                .border_2()
                .border_color(if escolhida {
                    rgb(tema::TEXTO_FORTE)
                } else {
                    rgba(0)
                })
                .bg(rgb(cor_do_cargo(Some(cor)).unwrap_or_default()))
                .when(!travado, |d| {
                    d.cursor_pointer()
                        .tab_index(0)
                        .focus_visible(|s| s.border_color(rgb(tema::FOCO)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.cor.update(cx, |c, cx| c.por(cor, cx));
                            this.leu_os_campos(cx);
                        }))
                })
        });
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.))
            .children(amostras)
            .when(!travado, |d| {
                let outra = cor_do_cargo(atual).filter(|_| {
                    let mut prontas = CORES.iter();
                    !prontas.any(|c| atual.is_some_and(|a| a.eq_ignore_ascii_case(c)))
                });
                d.child(
                    botao_de_icone("outra-cor", icones::LAPIS, 28., "Outra cor")
                        .rounded(px(6.))
                        .bg(rgb(outra.unwrap_or(tema::REALCE)))
                        .border_color(outra.map_or(rgba(0), |_| rgb(tema::TEXTO_FORTE)))
                        .on_click(cx.listener(|this, e: &ClickEvent, window, cx| {
                            this.escolher_cor(e.position(), window, cx);
                        })),
                )
            })
            .child(div().w(px(104.)).ml(px(6.)).child(self.cor.clone()))
    }

    fn permissao(
        &self,
        cargo: &Cargo,
        (p, nome, detalhe): (Permissao, &'static str, &'static str),
        travado: bool,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        // O nome quem diz é o servidor; a que ele não conhece não aparece.
        let dados = self.comum.dados.read(cx);
        let titulo = dados.grupo.permissoes.get(nome)?.clone();
        let tenho = pode(self.meu(cx), p);
        let livre = !travado && tenho;
        let detalhe = if tenho {
            detalhe.to_owned()
        } else {
            format!("{detalhe} Você não pode dar uma permissão que não tem.")
        };
        let este = cx.weak_entity();
        let liga = chave(
            nome,
            cargo.permissoes.contains(&p),
            livre,
            move |ligada, _, cx| {
                let _ = este.update(cx, |this, cx| {
                    if let Some(cargo) = &mut this.editando {
                        cargo.permissoes.retain(|outra| *outra != p);
                        if ligada {
                            cargo.permissoes.push(p);
                        }
                    }
                    cx.notify();
                });
            },
        );
        Some(linha(titulo, detalhe).child(liga).into_any_element())
    }

    fn detalhe(&self, cargo: &Cargo, cx: &Context<Self>) -> Div {
        let travado = self.travado(cargo, cx);
        let cargos = &self.comum.dados.read(cx).grupo.cargos;
        let iguais = empatados(cargo.nivel, cargos, cargo.id);
        let perdem = destronados(cargo.nivel, cargos, cargo.id);
        let grupos = GRUPOS.iter().map(|(titulo, permissoes)| {
            let quais = permissoes
                .iter()
                .filter_map(|&p| self.permissao(cargo, p, travado, cx));
            secao(titulo).child(linhas(quais))
        });
        div()
            .when(travado, |d| {
                let texto = "Este cargo está no seu nível ou acima dele: você vê, mas não mexe.";
                d.child(aviso(texto, tema::AMBAR))
            })
            .child(
                div()
                    .flex()
                    .gap(px(12.))
                    .child(com_nome("Nome", self.nome.clone()).flex_1())
                    .child(com_nome("Nível", self.nivel.clone()).w(px(96.))),
            )
            .when(!iguais.is_empty(), |d| {
                d.child(
                    explica(format!(
                        "Nível {} é o mesmo de {}: empatados, um não age sobre o outro, e na lista \
                         fica em cima quem foi criado antes.",
                        cargo.nivel,
                        iguais.join(", ")
                    ))
                    .mt(px(8.)),
                )
            })
            .when(!perdem.is_empty(), |d| {
                d.child(
                    explica(format!(
                        "Isto passa a ser o cargo mais alto — e o soundboard é sempre do mais \
                         alto. Quem está em {} deixa de subir e apagar sons.",
                        perdem.join(", ")
                    ))
                    .mt(px(8.)),
                )
            })
            .child(
                com_nome("Cor do nome", self.cores(cargo.cor.as_deref(), travado, cx)).my(px(16.)),
            )
            .children(grupos)
            .when(!travado && cargo.id != 0, |d| {
                let (tom, texto) = if self.apagando {
                    let descem = self.quantos(cargo.id, cx);
                    let texto = format!("Apagar mesmo ({descem} descem para o mais baixo)");
                    (Tom::Armado, texto)
                } else {
                    (Tom::Perigo, "Apagar cargo".into())
                };
                let apaga = cx.listener(|this: &mut Self, _, window, cx| this.apagar(window, cx));
                let botao = apertar("apagar", tom, texto, !self.ocupado, apaga);
                d.child(div().flex().justify_end().child(botao))
            })
    }
}

/// As mesmas permissões em outra ordem não são uma mudança.
fn iguais(a: &Cargo, b: &Cargo) -> bool {
    (a.nome.trim(), a.nivel, &a.cor) == (b.nome.trim(), b.nivel, &b.cor)
        && a.permissoes.len() == b.permissoes.len()
        && a.permissoes.iter().all(|p| b.permissoes.contains(p))
}

impl Folha for Cargos {
    fn pendente(&self, cx: &App) -> Option<Pendente> {
        let cargo = self.editando.as_ref()?;
        let base = Pendente {
            pode: !cargo.nome.trim().is_empty(),
            ocupado: self.ocupado,
            ..Default::default()
        };
        if cargo.id == 0 {
            let comecou = !cargo.nome.trim().is_empty() || !cargo.permissoes.is_empty();
            return comecou.then_some(Pendente {
                frase: "Este cargo ainda não foi criado",
                desfazer: "Descartar",
                salvar: "Criar cargo",
                ..base
            });
        }
        let original = self.original(cargo.id, cx)?;
        (!iguais(original, cargo)).then_some(base)
    }

    fn salvar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pode = self.pendente(cx).is_some_and(|p| p.pode && !p.ocupado);
        let Some(cargo) = self.editando.clone().filter(|_| pode) else {
            return;
        };
        self.ocupado = true;
        self.comum.clone().perguntar(
            move |s| {
                let salvo = s.gravar_cargo(&cargo)?;
                // A lista nova vem junto, para a página não mostrar a velha por um instante.
                Ok((salvo, s.dados_do_servidor()?))
            },
            |this: &mut Self, resposta, _, cx| {
                this.ocupado = false;
                match resposta {
                    Ok((salvo, grupo)) => {
                        this.comum
                            .dados
                            .update(cx, |d, cx| d.chegou_o_grupo(grupo, cx));
                        this.comum.recado(Tipo::Sucesso, "Cargo salvo.", cx);
                        let cargo = this.original(salvo.id, cx).cloned();
                        this.editar(cargo, cx);
                    }
                    Err(erro) => this.comum.recado(Tipo::Erro, erro.texto, cx),
                }
                cx.notify();
            },
            window,
            cx,
        );
        cx.notify();
    }

    fn desfazer(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let id = self.editando.as_ref().map_or(0, |c| c.id);
        let original = self.original(id, cx).cloned();
        let primeiro = || self.comum.dados.read(cx).grupo.cargos.first().cloned();
        let volta = original.or_else(primeiro);
        self.editar(volta, cx);
    }
}

impl Render for Cargos {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let detalhe = match &self.editando {
            Some(cargo) => self.detalhe(cargo, cx),
            None => vazio("Escolha um cargo na lista, ou crie um."),
        };
        folha(
            "Cargos",
            "Cada pessoa tem um cargo neste servidor. Quem tem nível maior age sobre quem tem \
             nível menor; quem criou o servidor fica acima de todos sem ocupar nenhum.",
        )
        .max_w(px(880.))
        .child(lista_e_detalhe(208., self.lista(cx), detalhe))
    }
}
