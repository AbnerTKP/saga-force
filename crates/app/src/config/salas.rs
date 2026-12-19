//! A página das salas e das categorias, na ordem em que aparecem na barra.

use super::{
    Folha,
    folha::{
        Seletor, apertar, com_nome, da_lista, folha, lado_a_lado, linha, lista_e_detalhe, miudo,
        vazio,
    },
};
use crate::{
    campo::{self, Campo},
    comum::Comum,
    dialogos,
    icones::{self, icone},
    menu::fazer,
    pecas::{Tom, botao_de_icone, explica, rotulo},
};
use gpui::{AnyElement, Context, Div, Entity, Subscription, Window, div, prelude::*, px, rgb};
use nucleo::{
    protocolo::{Categoria, Sala},
    tema,
};

#[derive(Clone, Copy, PartialEq)]
enum Escolha {
    Nada,
    Nova,
    Sala(i64),
    Categoria(i64),
}

pub struct Salas {
    comum: Comum,
    escolha: Escolha,
    /// O nome do que está escolhido, ou o da sala que se está criando.
    nome: Entity<Campo>,
    nova_categoria: Entity<Campo>,
    nova_de_voz: bool,
    apagando: bool,
    _ouve: [Subscription; 3],
}

impl Salas {
    pub fn nova(comum: Comum, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let nome = cx.new(|cx| Campo::novo("Nome da sala", cx).ate(32).de_pagina());
        let nova_categoria = cx.new(|cx| Campo::novo("Nome da categoria", cx).ate(32).de_pagina());
        let primeira = comum.dados.read(cx).salas.first().map(|s| s.id);
        let mut salas = Self {
            _ouve: [
                cx.subscribe_in(&nome, window, |this, _, e, _, cx| match e {
                    campo::Evento::Confirmou => this.confirmar(cx),
                    _ => cx.notify(),
                }),
                cx.subscribe_in(&nova_categoria, window, |this, _, e, _, cx| match e {
                    campo::Evento::Confirmou => this.criar_categoria(cx),
                    _ => cx.notify(),
                }),
                cx.observe(&comum.dados, |_, _, cx| cx.notify()),
            ],
            comum,
            escolha: Escolha::Nada,
            nome,
            nova_categoria,
            nova_de_voz: false,
            apagando: false,
        };
        salas.escolher(primeira.map_or(Escolha::Nada, Escolha::Sala), cx);
        salas
    }

    fn escolher(&mut self, escolha: Escolha, cx: &mut Context<Self>) {
        self.escolha = escolha;
        self.apagando = false;
        let nome = self.nome_de_agora(cx).unwrap_or_default();
        self.nome.update(cx, |c, cx| c.por(nome, cx));
        cx.notify();
    }

    fn nome_de_agora(&self, cx: &gpui::App) -> Option<String> {
        let dados = self.comum.dados.read(cx);
        match self.escolha {
            Escolha::Sala(id) => dados.sala(id).map(|s| s.name.clone()),
            Escolha::Categoria(id) => {
                let categoria = dados.categorias.iter().find(|c| c.id == id);
                categoria.map(|c| c.nome.clone())
            }
            Escolha::Nada | Escolha::Nova => None,
        }
    }

    /// O Enter no nome, ou o botão ao lado dele.
    fn confirmar(&mut self, cx: &mut Context<Self>) {
        let nome = self.nome.read(cx).texto().trim().to_owned();
        if nome.is_empty() || self.nome_de_agora(cx).as_deref() == Some(nome.as_str()) {
            return;
        }
        let comum = self.comum.clone();
        match self.escolha {
            Escolha::Sala(id) => {
                comum.fazer(move |s| s.renomear_sala(id, &nome), "Sala renomeada.", cx);
            }
            Escolha::Categoria(id) => {
                let feito = "Categoria renomeada.";
                comum.fazer(move |s| s.renomear_categoria(id, &nome), feito, cx);
            }
            Escolha::Nova => {
                let de_voz = self.nova_de_voz;
                comum.fazer(
                    move |s| s.criar_sala(&nome, de_voz).map(drop),
                    "Sala criada.",
                    cx,
                );
                self.nome.update(cx, |c, cx| c.por("", cx));
            }
            Escolha::Nada => {}
        }
    }

    fn criar_categoria(&mut self, cx: &mut Context<Self>) {
        let nome = self.nova_categoria.read(cx).texto().trim().to_owned();
        if nome.is_empty() {
            return;
        }
        self.nova_categoria.update(cx, |c, cx| c.por("", cx));
        self.comum.clone().fazer(
            move |s| s.criar_categoria(&nome).map(drop),
            "Categoria criada.",
            cx,
        );
    }

    fn apagar(&mut self, cx: &mut Context<Self>) {
        if !std::mem::replace(&mut self.apagando, true) {
            return cx.notify();
        }
        let comum = self.comum.clone();
        match self.escolha {
            Escolha::Sala(id) => comum.fazer(move |s| s.apagar_sala(id), "Sala apagada.", cx),
            Escolha::Categoria(id) => {
                comum.fazer(move |s| s.apagar_categoria(id), "Categoria apagada.", cx);
            }
            Escolha::Nada | Escolha::Nova => {}
        }
        self.escolher(Escolha::Nada, cx);
    }

    fn linha(&self, s: &Sala, i: usize, quantas: usize, cx: &Context<Self>) -> AnyElement {
        let (id, categoria) = (s.id, s.categoria_id);
        let numero = id as u64;
        let desenho = if s.de_voz() {
            icones::ALTO_FALANTE
        } else {
            icones::TEXTO
        };
        let seta = |nome: &'static str, desenho, para: usize, vale: bool| {
            let comum = self.comum.clone();
            botao_de_icone((nome, numero), desenho, 24., nome)
                .when(!vale, |d| d.opacity(0.3))
                .when(vale, |d| {
                    d.on_click(move |_, _, cx| {
                        cx.stop_propagation();
                        comum.mover_sala(id, categoria, para, cx);
                    })
                })
        };
        da_lista(("sala", numero), self.escolha == Escolha::Sala(id))
            .child(icone(desenho, 16.).text_color(rgb(tema::TEXTO_APAGADO)))
            .child(div().flex_1().min_w_0().truncate().child(s.name.clone()))
            .when(s.privada, |d| {
                d.child(icone(icones::CADEADO, 14.).text_color(rgb(tema::TEXTO_APAGADO)))
            })
            // A sala das novidades não sai do lugar dela.
            .when(s.papel.is_none(), |d| {
                d.child(seta("Subir", icones::SETA_CIMA, i.saturating_sub(1), i > 0))
                    .child(seta("Descer", icones::SETA, i + 2, i + 1 < quantas))
            })
            .on_click(cx.listener(move |this, _, _, cx| this.escolher(Escolha::Sala(id), cx)))
            .into_any_element()
    }

    fn lista(&self, cx: &Context<Self>) -> Div {
        let dados = self.comum.dados.read(cx);
        let grupo = |categoria: Option<&Categoria>| {
            let id = categoria.map(|c| c.id);
            let daqui: Vec<&Sala> = dados
                .salas
                .iter()
                .filter(|s| s.categoria_id == id)
                .collect();
            let titulo = categoria.map(|c| {
                let id = c.id;
                let escolhida = self.escolha == Escolha::Categoria(id);
                da_lista(("categoria", id as u64), escolhida)
                    .mt(px(8.))
                    .child(rotulo(c.nome.to_uppercase()).truncate())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.escolher(Escolha::Categoria(id), cx);
                    }))
            });
            let salas: Vec<AnyElement> = daqui
                .iter()
                .enumerate()
                .map(|(i, s)| self.linha(s, i, daqui.len(), cx))
                .collect();
            div().flex().flex_col().children(titulo).children(salas)
        };
        div()
            .flex()
            .flex_col()
            .child(div().flex().mb(px(8.)).child(miudo(apertar(
                "nova",
                Tom::Comum,
                "+ Sala ou categoria",
                true,
                cx.listener(|this, _, _, cx| this.escolher(Escolha::Nova, cx)),
            ))))
            .child(grupo(None))
            .children(dados.categorias.iter().map(|c| grupo(Some(c))))
    }

    /// O nome, com o "Salvar" que só acende quando ele mudou.
    fn campo_do_nome(&self, rotulo: &'static str, cx: &Context<Self>) -> Div {
        let nome = self.nome.read(cx).texto().trim();
        let mudou = !nome.is_empty() && self.nome_de_agora(cx).as_deref() != Some(nome);
        let salva = cx.listener(|this: &mut Self, _, _, cx| this.confirmar(cx));
        com_nome(
            rotulo,
            lado_a_lado(self.nome.clone()).child(apertar(
                "salvar-o-nome",
                Tom::Comum,
                "Salvar",
                mudou,
                salva,
            )),
        )
    }

    fn botao_de_apagar(&self, texto: String, mesmo: String, pode: bool, cx: &Context<Self>) -> Div {
        let (tom, texto) = if self.apagando {
            (Tom::Armado, mesmo)
        } else {
            (Tom::Perigo, texto)
        };
        let apaga = cx.listener(|this: &mut Self, _, _, cx| this.apagar(cx));
        div()
            .flex()
            .child(miudo(apertar("apagar", tom, texto, pode, apaga)))
    }

    fn da_sala(&self, s: &Sala, cx: &Context<Self>) -> Div {
        let dados = self.comum.dados.read(cx);
        let nome = &s.name;
        if s.papel.is_some() {
            return div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(rotulo(nome.to_uppercase()))
                .child(explica(
                    "Esta sala é da Saga — as notas de versão chegam por ela. Aqui ela só se lê: \
                     não se renomeia, não muda de lugar e não se apaga.",
                ));
        }
        let id = s.id;
        let onde = s
            .categoria_id
            .and_then(|id| dados.categorias.iter().find(|c| c.id == id))
            .map_or("Sem categoria (no alto)".into(), |c| c.nome.clone());
        let (comum, atual) = (self.comum.clone(), s.categoria_id);
        let categoria = Seletor::novo("categoria", &self.comum, onde, move |cx| {
            let todas = comum.dados.read(cx).categorias.clone();
            let opcoes = todas.into_iter().map(|c| (Some(c.id), c.nome));
            std::iter::once((None, "Sem categoria (no alto)".to_owned()))
                .chain(opcoes)
                .map(|(categoria, nome)| {
                    let comum = comum.clone();
                    fazer(nome, move |_, cx| {
                        comum.mover_sala(id, categoria, usize::MAX, cx);
                    })
                    .escolhido(categoria == atual)
                })
                .collect()
        });
        let (comum, sala) = (self.comum.clone(), s.clone());
        let ver = apertar(
            "quem-ve",
            Tom::Comum,
            "Quem pode ver",
            true,
            move |_, window, cx| dialogos::quem_pode_ver(&comum, &sala, window, cx),
        );
        let quem_ve = if s.privada {
            let cargos = &dados.grupo.cargos;
            let nomes: Vec<&str> = cargos
                .iter()
                .filter(|c| s.cargos.contains(&c.id))
                .map(|c| c.nome.as_str())
                .collect();
            if nomes.is_empty() {
                "Privada: só quem criou o servidor vê.".to_owned()
            } else {
                format!(
                    "Privada. Veem: {}, e quem criou o servidor.",
                    nomes.join(", ")
                )
            }
        } else {
            "Todo mundo do servidor vê esta sala.".to_owned()
        };
        let (rotulo_do_nome, mesmo) = if s.de_voz() {
            ("Nome da sala de voz", format!("Apagar mesmo {nome}"))
        } else {
            (
                "Nome da sala de texto",
                format!("Apagar mesmo {nome} e as mensagens"),
            )
        };
        let sobra = dados.salas.len() > 1;
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(self.campo_do_nome(rotulo_do_nome, cx))
            .when(!dados.categorias.is_empty(), |d| {
                d.child(com_nome("Categoria", categoria))
            })
            .child(linha("Quem vê", quem_ve).child(ver))
            .child(self.botao_de_apagar(format!("Apagar a sala {nome}"), mesmo, sobra, cx))
            .when(!sobra, |d| {
                d.child(explica(
                    "É a única sala: sem sala, ninguém teria para onde ir.",
                ))
            })
    }

    fn da_categoria(&self, c: &Categoria, cx: &Context<Self>) -> Div {
        let nome = &c.nome;
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(self.campo_do_nome("Nome da categoria", cx))
            .child(explica(
                "A categoria é uma gaveta: apagá-la não apaga as salas, que voltam para o alto da \
                 lista.",
            ))
            .child(self.botao_de_apagar(
                format!("Apagar a categoria {nome}"),
                format!("Apagar mesmo {nome}"),
                true,
                cx,
            ))
    }

    fn criar(&self, cx: &Context<Self>) -> Div {
        let de_voz = self.nova_de_voz;
        let este = cx.weak_entity();
        let tipo = |de_voz| {
            if de_voz {
                "Sala de voz"
            } else {
                "Sala de texto"
            }
        };
        let seletor = Seletor::novo("tipo", &self.comum, tipo(de_voz), move |_| {
            [false, true]
                .map(|opcao| {
                    let este = este.clone();
                    fazer(tipo(opcao), move |_, cx| {
                        let _ = este.update(cx, |this, cx| {
                            this.nova_de_voz = opcao;
                            cx.notify();
                        });
                    })
                    .escolhido(opcao == de_voz)
                })
                .into()
        })
        .largura(150.);
        let cria = cx.listener(|this: &mut Self, _, _, cx| this.confirmar(cx));
        let cria_categoria = cx.listener(|this: &mut Self, _, _, cx| this.criar_categoria(cx));
        let tem_nome = !self.nome.read(cx).vazio();
        let tem_categoria = !self.nova_categoria.read(cx).vazio();
        div()
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(
                com_nome(
                    "Sala nova",
                    lado_a_lado(self.nome.clone()).child(seletor).child(apertar(
                        "criar",
                        Tom::Principal,
                        "Criar",
                        tem_nome,
                        cria,
                    )),
                )
                .child(explica(
                    "Sala de voz é onde se conversa; sala de texto guarda o que foi escrito. A \
                     sala nova nasce no alto; mude a categoria depois.",
                )),
            )
            .child(com_nome(
                "Categoria nova",
                lado_a_lado(self.nova_categoria.clone()).child(apertar(
                    "criar-categoria",
                    Tom::Comum,
                    "Criar",
                    tem_categoria,
                    cria_categoria,
                )),
            ))
    }
}

impl Folha for Salas {}

impl Render for Salas {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dados = self.comum.dados.read(cx);
        let categoria = |id| dados.categorias.iter().find(|c| c.id == id);
        let nada = || vazio("Escolha uma sala ou uma categoria na lista.");
        let detalhe = match self.escolha {
            Escolha::Nova => self.criar(cx),
            Escolha::Sala(id) => dados.sala(id).map_or_else(nada, |s| self.da_sala(s, cx)),
            Escolha::Categoria(id) => categoria(id).map_or_else(nada, |c| self.da_categoria(c, cx)),
            Escolha::Nada => nada(),
        };
        folha(
            "Salas e categorias",
            "Na ordem em que aparecem na barra. Arrastar na barra continua valendo; aqui também \
             dá pelas setas.",
        )
        .max_w(px(880.))
        .child(lista_e_detalhe(260., self.lista(cx), detalhe))
    }
}
