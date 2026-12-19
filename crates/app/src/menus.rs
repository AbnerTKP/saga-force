//! O que cada botão direito oferece.

use crate::{
    comum::Comum,
    config::{de_castigo, paginas_do_servidor},
    dados::Aconteceu,
    dialogos::{self, Nova, PedirNome},
    icones,
    menu::{Menu, fazer},
    pecas::cor_do_cargo,
    regua::{Mexeu, Regua},
};
use gpui::{App, Entity, Pixels, Point, Window, prelude::*};
use nucleo::{
    pessoas::{Amizade, Pessoa},
    protocolo::{Categoria, Permissao, Sala},
};
use servidor::Acao;

/// Quanto pode durar o castigo, em minutos.
const CASTIGOS: [(&str, i64); 4] = [
    ("1 minuto", 1),
    ("10 minutos", 10),
    ("1 hora", 60),
    ("1 dia", 1440),
];

impl Comum {
    pub fn menu_da_pessoa(
        &self,
        quem: Pessoa,
        onde: Point<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let dados = self.dados.read(cx);
        let eu = quem.conta == Some(dados.minha_conta());
        // Quem está na minha call pode ser de outro servidor: lá é que se modera.
        let de_fora = self
            .chamada
            .read(cx)
            .sala
            .as_ref()
            .filter(|s| dados.servidor.grupo() != Some(s.servidor))
            .filter(|_| quem.conta.is_some_and(|c| dados.membro(c).is_none()))
            .map(|s| s.nome_do_servidor.clone());
        let cargo = quem.cargo.as_ref();
        let [mutar, tirar, castigar, expulsar, banir, dar_cargo] = [
            Permissao::Mutar,
            Permissao::Desconectar,
            Permissao::Timeout,
            Permissao::Expulsar,
            Permissao::Banir,
            Permissao::DefinirCargo,
        ]
        .map(|p| de_fora.is_none() && quem.conta.is_some_and(|c| dados.posso_sobre(p, c, cargo)));
        let cargos = self.cargos_que_dou(cx);
        let membro = quem.conta.and_then(|c| dados.membro(c));
        let de_castigo = membro.is_some_and(de_castigo);
        let id_exibido = membro.map(|m| m.id_exibido.clone().unwrap_or_default());
        let da_saga = dados.sessao.eu.dono_da_saga;
        let amizade = quem.conta.and_then(|c| dados.amizade_com(c));

        let mut menu = Menu::novo(232.).pessoa(self, quem.clone());
        menu = if eu {
            menu.dica("Ajuste o próprio volume em Sua conta, na engrenagem.")
        } else {
            menu.volume(self.regua_de_volume(&quem.identidade, cx))
        };
        if let Some(servidor) = de_fora.filter(|_| !eu) {
            menu = menu.dica(format!(
                "Esta call é de {servidor}. Para moderar, abra {servidor}."
            ));
        }
        if let Some((amizade, rotulo)) = amizade.and_then(|a| Some((a, a.rotulo()?))) {
            let (comum, alvo) = (self.clone(), quem.clone());
            let linha = fazer(rotulo, move |_, cx| {
                comum.agir_na_amizade(amizade, &alvo, cx);
            });
            menu = menu
                .risco()
                .fazer(linha.parado(amizade == Amizade::Esperando));
        }
        if let Some(conta) = quem.conta {
            let agir = |texto: &'static str, acao: Acao| {
                let comum = self.clone();
                fazer(texto, move |_, cx| {
                    let acao = acao.clone();
                    comum.mudar(move |s| s.moderar(conta, &acao), cx);
                })
            };
            let nome = &quem.nome;
            let atual = cargo.map(|c| c.id);
            menu = menu
                .risco()
                .fazer_se(mutar, || agir("Mutar para todos", Acao::Mutar))
                .fazer_se(tirar, || agir("Tirar da call", Acao::Desconectar))
                .fazer_se(castigar && de_castigo, || {
                    agir("Tirar o castigo", Acao::TirarCastigo)
                })
                .fazer_se(castigar && !de_castigo, || {
                    let tempos =
                        CASTIGOS.map(|(nome, minutos)| agir(nome, Acao::Castigo { minutos }));
                    fazer("Castigo", |_, _| {})
                        .e_fica()
                        .com_submenu(tempos.into())
                })
                .fazer_se(dar_cargo && !cargos.is_empty(), || {
                    let linhas = cargos.iter().map(|c| {
                        let (comum, cargo) = (self.clone(), c.id);
                        fazer(c.nome.clone(), move |_, cx| {
                            comum.mudar(move |s| s.moderar(conta, &Acao::Cargo(cargo)), cx);
                        })
                        .marcado(atual == Some(c.id))
                        .na_cor(cor_do_cargo(c.cor.as_deref()))
                    });
                    fazer("Cargo", |_, _| {})
                        .e_fica()
                        .com_submenu(linhas.collect())
                })
                .fazer_se(da_saga && id_exibido.is_some(), || {
                    let (comum, atual) = (self.clone(), id_exibido.clone().unwrap_or_default());
                    fazer("Identificador", move |window, cx| {
                        comum.dar_identificador(conta, atual.clone(), window, cx);
                    })
                })
                .fazer_se(expulsar, || {
                    agir("Expulsar", Acao::Expulsar)
                        .de_perigo()
                        .confirmando(format!("Expulsar {nome} mesmo"))
                })
                .fazer_se(banir, || {
                    agir("Banir", Acao::Banir)
                        .de_perigo()
                        .confirmando(format!("Banir {nome} mesmo"))
                });
        }
        self.abrir_menu(onde, menu, window, cx);
    }

    /// As letras que aparecem ao lado do nome de alguém neste servidor.
    fn dar_identificador(&self, conta: i64, atual: String, window: &mut Window, cx: &mut App) {
        PedirNome {
            titulo: "Identificador",
            rotulo: "Até 8 letras ou números",
            exemplo: "Vazio tira o de agora",
            atual,
            confirmar: "Salvar",
        }
        .abrir_ate(8, self, window, cx, move |comum, id, cx| {
            comum.mudar(move |s| s.moderar(conta, &Acao::IdExibido(id)), cx);
        });
    }

    /// A régua do volume de alguém, que já grava e já muda a call.
    pub fn regua_de_volume(&self, identidade: &str, cx: &mut App) -> Entity<Regua> {
        let volume = self.dados.read(cx).volume(identidade);
        let regua = cx.new(|cx| Regua::nova(volume, cx));
        let (comum, quem) = (self.clone(), identidade.to_owned());
        cx.subscribe(&regua, move |_, Mexeu(v), cx| {
            comum.mudar_volume(&quem, *v, cx);
        })
        .detach();
        regua
    }

    pub fn menu_do_servidor(&self, onde: Point<Pixels>, window: &mut Window, cx: &mut App) {
        let dados = self.dados.read(cx);
        let Some(nome) = dados.atual().map(|s| s.nome.clone()) else {
            return;
        };
        let cargo = dados.eu().cargo.clone();
        let convida = dados.posso(Permissao::Convidar);
        let gere = dados.posso(Permissao::GerirSalas);
        let dono = cargo.as_ref().is_some_and(|c| c.dono);
        let paginas = paginas_do_servidor(cargo.as_ref());

        let mut menu = Menu::novo(250.).titulo(nome.clone());
        if let Some(&primeira) = paginas.first() {
            let comum = self.clone();
            let linha = fazer("Configurações do servidor", move |window, cx| {
                comum.abrir_config(primeira, window, cx);
            });
            let outras = paginas.iter().filter(|_| paginas.len() > 1);
            let outras = outras.map(|&pagina| {
                let comum = self.clone();
                fazer(pagina.titulo(), move |window, cx| {
                    comum.abrir_config(pagina, window, cx);
                })
                .com(pagina.icone())
            });
            menu = menu.fazer(linha.com(icones::ENGRENAGEM).com_submenu(outras.collect()));
        }
        menu = menu.fazer_se(convida, || {
            let comum = self.clone();
            fazer("Convidar gente", move |window, cx| {
                dialogos::convidar(&comum, window, cx);
            })
            .com(icones::CONVIDAR)
            .em_destaque()
        });
        if gere {
            menu = self.criar_salas(menu.risco());
        }
        menu = menu.risco().fazer_se(!dono, || {
            let comum = self.clone();
            fazer("Sair do servidor", move |_, cx| comum.sair_do_servidor(cx))
                .com(icones::SAIR)
                .de_perigo()
                .confirmando(format!("Sair mesmo de {nome}"))
        });
        self.abrir_menu(onde, menu, window, cx);
    }

    pub fn sair_do_servidor(&self, cx: &mut App) {
        self.pedir(
            |s| s.sair_do_servidor(),
            |comum, (), cx| {
                comum.dados.update(cx, |d, cx| {
                    d.servidor.no_servidor(None);
                    d.esvaziar();
                    d.recarregar_sessao(cx);
                });
            },
            cx,
        );
    }

    fn criar_salas(&self, menu: Menu) -> Menu {
        [
            ("Criar sala de voz", icones::ALTO_FALANTE, Nova::SalaDeVoz),
            ("Criar sala de texto", icones::TEXTO, Nova::SalaDeTexto),
            ("Criar categoria", icones::PASTA, Nova::Categoria),
        ]
        .into_iter()
        .fold(menu, |menu, (texto, desenho, nova)| {
            let comum = self.clone();
            let linha = fazer(texto, move |window, cx| {
                dialogos::criar(&comum, nova, window, cx);
            });
            menu.fazer(linha.com(desenho))
        })
    }

    /// O botão direito no vazio da lista de salas, ou numa categoria.
    pub fn menu_de_salas(
        &self,
        categoria: Option<Categoria>,
        onde: Point<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let mut menu = Menu::novo(232.);
        if let Some(c) = &categoria {
            menu = menu.titulo(c.nome.clone());
        }
        menu = self.criar_salas(menu);
        if let Some(Categoria { id, nome, .. }) = categoria {
            let (comum, outro, atual) = (self.clone(), self.clone(), nome.clone());
            let renomear = fazer("Renomear categoria", move |window, cx| {
                let pedido = dialogos::PedirNome {
                    titulo: "Renomear categoria",
                    rotulo: "Nome da categoria",
                    exemplo: "",
                    atual: atual.clone(),
                    confirmar: "Renomear",
                };
                pedido.abrir(&comum, window, cx, move |comum, nome, cx| {
                    comum.mudar(move |s| s.renomear_categoria(id, &nome), cx);
                });
            });
            let apagar = fazer("Apagar categoria", move |_, cx| {
                outro.mudar(move |s| s.apagar_categoria(id), cx);
            });
            menu = menu
                .risco()
                .fazer(renomear.com(icones::DOCUMENTO))
                .fazer(
                    apagar
                        .com(icones::FECHAR)
                        .de_perigo()
                        .confirmando(format!("Apagar “{nome}” mesmo")),
                )
                .dica("As salas de dentro voltam para o topo, sem sumir.");
        }
        self.abrir_menu(onde, menu, window, cx);
    }

    pub fn menu_da_sala(&self, sala: Sala, onde: Point<Pixels>, window: &mut Window, cx: &mut App) {
        let mut menu = Menu::novo(240.).titulo(sala.name.clone());
        if sala.das_notas() {
            menu = menu
                .dica("A sala de notas é da Saga: ela não se renomeia, não se apaga e não tranca.");
            return self.abrir_menu(onde, menu, window, cx);
        }
        let (id, privada, nome) = (sala.id, sala.privada, sala.name.clone());
        let (comum, atual) = (self.clone(), nome.clone());
        let renomear = fazer("Renomear", move |window, cx| {
            let pedido = dialogos::PedirNome {
                titulo: "Renomear sala",
                rotulo: "Nome da sala",
                exemplo: "",
                atual: atual.clone(),
                confirmar: "Renomear",
            };
            pedido.abrir(&comum, window, cx, move |comum, nome, cx| {
                comum.mudar(move |s| s.renomear_sala(id, &nome), cx);
            });
        });
        let comum = self.clone();
        let quem_ve = fazer("Quem pode ver…", move |window, cx| {
            dialogos::quem_pode_ver(&comum, &sala, window, cx);
        });
        let comum = self.clone();
        let apagar = fazer("Apagar sala", move |_, cx| {
            comum.mudar(move |s| s.apagar_sala(id), cx);
        });
        menu = menu
            .fazer(renomear.com(icones::DOCUMENTO))
            .fazer(quem_ve.com(icones::CADEADO));
        if privada {
            menu = menu.dica("Hoje só alguns cargos veem esta sala.");
        }
        menu = menu
            .risco()
            .fazer(
                apagar
                    .com(icones::FECHAR)
                    .de_perigo()
                    .confirmando(format!("Apagar “{nome}” mesmo")),
            )
            .dica("Some com as mensagens que estão dentro.");
        self.abrir_menu(onde, menu, window, cx);
    }

    pub fn menu_do_status(&self, onde: Point<Pixels>, window: &mut Window, cx: &mut App) {
        let atual = self.dados.read(cx).status;
        let opcoes = [
            (
                "online",
                "Online",
                "Some sozinho para Ausente quando você larga a máquina.",
            ),
            (
                "ausente",
                "Ausente",
                "Volta para Online quando você escolher.",
            ),
            (
                "ocupado",
                "Ocupado",
                "Fica assim mesmo que você saia de perto.",
            ),
        ];
        let menu = opcoes
            .into_iter()
            .fold(Menu::novo(224.), |menu, (status, nome, explica)| {
                let comum = self.clone();
                let linha = fazer(nome, move |_, cx| {
                    comum
                        .dados
                        .update(cx, |d, cx| d.escolher_status(status, cx));
                });
                menu.fazer(
                    linha
                        .com_bolinha(status)
                        .explicando(explica)
                        .escolhido(atual == status),
                )
            });
        let comum = self.clone();
        let sair = fazer("Sair da conta", move |_, cx| {
            comum
                .dados
                .update(cx, |_, cx| cx.emit(Aconteceu::QueroSair));
        });
        let menu = menu.risco().fazer(
            sair.com(icones::SAIR)
                .de_perigo()
                .confirmando("Sair da conta mesmo"),
        );
        self.abrir_menu(onde, menu, window, cx);
    }
}
