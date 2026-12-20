//! A Saga aberta: as colunas, o que está no meio e o que abre por cima.

use crate::{
    amigos::TelaDeAmigos,
    camadas::{Acao, Camadas},
    chamada::{Chamada, NaCall},
    chat::Chat,
    comum::Comum,
    dados::{Aberto, Aconteceu, Dados, Tipo},
    icones::{self, icone},
    inicio::Inicio,
    jogando::Jogando,
    lateral::Lateral,
    membros::Membros,
    musica::Musica,
    pecas::{avatar, botao_de_icone, cabecalho, com_presenca, explica},
    sobreposta::Sobreposta,
    sons::Aviso,
    trilha::Trilha,
    voz::Voz,
};
use call::Call;
use gpui::{
    AnyElement, AnyView, App, Context, Entity, EventEmitter, Subscription, Window, div, prelude::*,
    rgb,
};
use nucleo::{
    protocolo::{Movimento, Sala, Sessao},
    tema,
};
use servidor::Servidor;
use som::Saida;
use std::{path::PathBuf, rc::Rc};

/// Por que se voltou à tela de entrar.
pub enum Saiu {
    PorVontade,
    SessaoCaiu(String),
}

pub struct Casa {
    comum: Comum,
    trilha: Entity<Trilha>,
    lateral: Entity<Lateral>,
    membros: Entity<Membros>,
    voz: Entity<Voz>,
    chat: Entity<Chat>,
    inicio: Entity<Inicio>,
    /// Existe só enquanto está na tela: ela pergunta ao servidor sozinha.
    amigos: Option<Entity<TelaDeAmigos>>,
    gente_a_vista: bool,
    _ouve: Vec<Subscription>,
}

impl EventEmitter<Saiu> for Casa {}

impl Casa {
    pub fn nova(
        servidor: Servidor,
        sessao: Sessao,
        (call, saida): (Call, Saida),
        pasta: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        crate::imagens::Acervo::abrir(
            servidor.clone(),
            pasta.as_ref().map(|p| p.join("imagens")),
            cx,
        );
        let caminho = pasta.as_ref().map(|p| p.join(crate::ajustes::ARQUIVO));
        let dados = cx.new(|_| Dados::novo(servidor, sessao, caminho));
        let chamada = cx.new(|cx| Chamada::nova(call, saida, window, cx));
        let musica = {
            let (dados, chamada) = (dados.clone(), chamada.clone());
            cx.new(|cx| Musica::nova(dados, chamada, pasta.as_deref(), cx))
        };
        let comum = Comum {
            jogando: cx.new(|_| Jogando::novo(dados.clone())),
            sobreposta: cx.new(|_| Sobreposta::nova()),
            dados,
            chamada,
            camadas: cx.new(Camadas::nova),
            musica,
        };
        let ouve = vec![
            cx.subscribe_in(&comum.dados, window, Self::aconteceu),
            cx.subscribe_in(&comum.chamada, window, Self::na_call),
            cx.observe_window_activation(window, |this, window, cx| {
                let olhando = window.is_window_active();
                this.comum.dados.update(cx, |d, cx| d.olhar(olhando, cx));
                // Depois de dormir ou ficar sem rede, uma pergunta presa seguraria o app do jeito que ficou.
                if olhando {
                    this.comum.dados.update(cx, |d, cx| d.atualizar_salas(cx));
                    this.chat.update(cx, |c, cx| c.perguntar_ja(cx));
                }
            }),
            cx.observe(&comum.dados, |this, _, cx| {
                this.passar_ajustes(cx);
                cx.notify();
            }),
            cx.observe(&comum.chamada, |_, _, cx| cx.notify()),
            cx.observe_keystrokes(|this, e, window, cx| {
                let cheia = this.comum.chamada.read(cx).tela_cheia.clone();
                let Some(oque) = cheia.filter(|_| e.keystroke.key == "escape") else {
                    return;
                };
                if !this.comum.camadas.read(cx).tem_caixa() {
                    this.comum.alternar_tela_cheia(oque, window, cx);
                }
            }),
            cx.observe(&comum.musica, |_, _, cx| cx.notify()),
        ];
        let este = Self {
            trilha: cx.new(|cx| Trilha::nova(comum.clone(), window, cx)),
            lateral: cx.new(|cx| Lateral::nova(comum.clone(), cx)),
            membros: cx.new(|cx| Membros::novo(comum.clone(), cx)),
            voz: cx.new(|cx| Voz::nova(comum.clone(), cx)),
            chat: cx.new(|cx| Chat::novo(comum.clone(), window, cx)),
            inicio: cx.new(|cx| Inicio::novo(comum.clone(), cx)),
            amigos: None,
            gente_a_vista: true,
            comum,
            _ouve: ouve,
        };
        este.passar_ajustes(cx);
        este
    }

    fn passar_ajustes(&self, cx: &mut App) {
        let ajustes = self.comum.dados.read(cx).ajustes().clone();
        self.comum
            .chamada
            .update(cx, |c, cx| c.ajustar(&ajustes, cx));
    }

    pub fn avisar_da_versao(&self, aviso: AnyView, cx: &mut App) {
        self.comum
            .camadas
            .update(cx, |c, _| c.por_versao_nova(aviso));
    }

    pub fn ligar(&self, cx: &mut App) {
        self.comum.dados.update(cx, |d, cx| d.ligar(cx));
        self.comum.jogando.update(cx, |j, cx| j.olhar(cx));
        crate::pix::perguntar(&self.comum, cx);
    }

    /// A introdução do FORCE, uma vez só, e só para quem tinha a Saga neste computador.
    pub fn apresentar(&self, window: &mut Window, cx: &mut App) {
        if self.comum.dados.read(cx).ajustes().apresentado {
            return;
        }
        if crate::heranca::pasta_da_saga().is_some_and(|p| p.is_dir()) {
            crate::introducao::abrir(&self.comum, window, cx);
        } else {
            // Não há o que contar a quem nunca teve a Saga, e a próxima abertura já não é a primeira.
            let dados = &self.comum.dados;
            dados.update(cx, |d, cx| d.ajustar(cx).apresentado = true);
        }
    }

    /// Sai da sala antes de a janela acabar, para ninguém ficar vendo um fantasma na call.
    /// Se é a primeira vez que alguém esconde a janela neste computador.
    pub fn estreia_da_bandeja(&self, cx: &mut App) -> bool {
        self.comum.dados.update(cx, |d, cx| {
            let estreia = !d.ajustes().sabe_da_bandeja;
            if estreia {
                d.ajustar(cx).sabe_da_bandeja = true;
            }
            estreia
        })
    }

    pub fn encerrar(&mut self, cx: &mut App) {
        self.comum.dados.update(cx, |d, _| d.gravar_ja());
        self.comum.chamada.update(cx, |c, _| c.encerrar());
        self.comum.musica.read(cx).encerrar();
        self.comum.sobreposta.update(cx, |s, cx| s.fechar(cx));
    }

    fn aconteceu(
        &mut self,
        _: &Entity<Dados>,
        oque: &Aconteceu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match oque {
            Aconteceu::SessaoCaiu(erro) => cx.emit(Saiu::SessaoCaiu(erro.clone())),
            Aconteceu::QueroSair => cx.emit(Saiu::PorVontade),
            Aconteceu::SoubeDasSalas(_) => {}
            Aconteceu::Recado(tipo, texto) => self.comum.recado(*tipo, texto.clone(), cx),
            Aconteceu::Movido(m) => self.fui_movido(m, cx),
            Aconteceu::Chamaram(conversa) => {
                self.comum
                    .chamada
                    .update(cx, |c, _| c.avisar(Aviso::Mensagem));
                let id = conversa.id;
                let comum = self.comum.clone();
                let texto = format!("{} te mandou uma mensagem.", conversa.com.nome);
                let abre: Acao = Rc::new(move |_, cx| {
                    comum
                        .dados
                        .update(cx, |d, cx| d.abrir(Aberto::Conversa(id), cx));
                });
                self.comum.camadas.update(cx, |c, cx| {
                    c.recado_com(Tipo::Info, texto, Some(("Abrir".into(), abre)), cx);
                });
                if !window.is_window_active() {
                    window.request_attention();
                }
            }
            Aconteceu::Abriu => {
                let em_amigos = self.comum.dados.read(cx).aberto == Aberto::Amigos;
                if !em_amigos {
                    self.amigos = None;
                } else if self.amigos.is_none() {
                    let comum = self.comum.clone();
                    self.amigos = Some(cx.new(|cx| TelaDeAmigos::nova(comum, window, cx)));
                }
                cx.notify();
            }
        }
    }

    /// Um moderador me levou para outra sala, que pode ser de outro servidor.
    fn fui_movido(&self, m: &Movimento, cx: &mut Context<Self>) {
        self.comum.recado(
            Tipo::Aviso,
            format!("{} moveu você para {}.", m.por, m.sala_nome),
            cx,
        );
        let dados = self.comum.dados.read(cx);
        let grupo = dados
            .sessao
            .servidores
            .iter()
            .find(|s| s.id == m.servidor_id);
        let sala = crate::chamada::SalaDaVoz {
            id: m.sala,
            nome: m.sala_nome.clone(),
            servidor: m.servidor_id,
            nome_do_servidor: grupo.map(|s| s.nome.clone()).unwrap_or_default(),
        };
        let servidor = dados.servidor.clone();
        self.comum
            .chamada
            .update(cx, |c, cx| c.entrar(sala, servidor, None, cx));
    }

    fn na_call(
        &mut self,
        _: &Entity<Chamada>,
        oque: &NaCall,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match oque {
            NaCall::Voltei(sala) => self.comum.recado(
                Tipo::Info,
                format!("A conexão caiu e você voltou para {sala}."),
                cx,
            ),
            NaCall::Chegou(quem) => {
                let texto = format!("{quem} entrou na sala.");
                self.comum.recado(Tipo::Info, texto, cx);
                self.comum.dados.update(cx, |d, cx| d.atualizar_salas(cx));
            }
            NaCall::Recado(texto) => self.comum.recado(Tipo::Aviso, texto.clone(), cx),
            NaCall::Erro(erro) => {
                let erro = erro.clone();
                self.comum.dados.update(cx, |d, cx| d.deu_errado(erro, cx));
            }
            // Quem entrou ou saiu aparece já na lista, sem esperar a próxima pergunta. E é junto com as
            // salas que se pergunta se alguém me moveu.
            NaCall::Entrei | NaCall::Sai | NaCall::Chamado => {
                self.comum.dados.update(cx, |d, cx| d.atualizar_salas(cx));
            }
        }
    }

    pub fn relatar(&self, window: &mut Window, cx: &mut App) {
        crate::saga::relatar(&self.comum, window, cx);
    }

    /// Estou numa call, e é ela que se vê no meio.
    fn no_palco(&self, cx: &App) -> bool {
        let aberta = self.comum.dados.read(cx).sala_aberta();
        aberta.is_some_and(Sala::de_voz) && self.comum.chamada.read(cx).sala.is_some()
    }

    fn mostra_gente(&self, cx: &App) -> bool {
        if self.no_palco(cx) {
            self.comum.dados.read(cx).ajustes().gente_na_call
        } else {
            self.gente_a_vista
        }
    }

    /// O alto do meio da tela.
    fn cabeca(&self, cx: &Context<Self>) -> AnyElement {
        let dados = self.comum.dados.read(cx);
        if let Some(conversa) = &dados.conversa {
            let com = &conversa.com;
            return cabecalho()
                .child(com_presenca(
                    avatar(com, 26., cx),
                    com.status.as_deref(),
                    tema::FUNDO,
                ))
                .child(div().min_w_0().truncate().child(com.nome.clone()))
                .child(explica("só vocês dois"))
                .into_any_element();
        }
        let sala = dados.sala_aberta();
        let desenho = match sala {
            Some(s) if s.das_notas() => icones::BERSERK,
            Some(s) if s.de_voz() => icones::ALTO_FALANTE,
            _ => icones::TEXTO,
        };
        let nome = match sala {
            Some(sala) => &sala.name,
            None if !dados.carregou => "Carregando…",
            None => "Escolha uma sala",
        };
        let a_vista = self.mostra_gente(cx);
        cabecalho()
            .child(icone(desenho, 20.).text_color(rgb(tema::TEXTO_APAGADO)))
            .child(div().flex_1().min_w_0().truncate().child(nome.to_owned()))
            .child(
                botao_de_icone(
                    "mostrar-gente",
                    icones::PESSOAS,
                    32.,
                    if a_vista {
                        "Esconder as pessoas"
                    } else {
                        "Mostrar as pessoas"
                    },
                )
                .when(a_vista, |d| d.text_color(rgb(tema::TEXTO_FORTE)))
                .on_click(cx.listener(|this, _, _, cx| {
                    if this.no_palco(cx) {
                        this.comum.dados.update(cx, |d, cx| {
                            let ajustes = d.ajustar(cx);
                            ajustes.gente_na_call = !ajustes.gente_na_call;
                        });
                    } else {
                        this.gente_a_vista = !this.gente_a_vista;
                    }
                    cx.notify();
                })),
            )
            .into_any_element()
    }

    fn meio(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let dados = self.comum.dados.read(cx);
        if let (Aberto::Amigos, Some(amigos)) = (dados.aberto, &self.amigos) {
            let amigos = amigos.clone().into_any_element();
            self.voz.update(cx, |v, cx| v.largar_cameras(window, cx));
            return amigos;
        }
        let de_voz = dados.sala_aberta().is_some_and(|s| s.de_voz());
        if de_voz {
            let voz = self.voz.clone();
            return div()
                .flex()
                .flex_col()
                .size_full()
                .child(self.cabeca(cx))
                .child(div().flex_1().min_h_0().child(voz))
                .into_any_element();
        }
        self.voz.update(cx, |v, cx| v.largar_cameras(window, cx));
        let (faixa, flutuante) = self.voz.update(cx, |v, cx| (v.faixa(cx), v.flutuante(cx)));
        if flutuante.is_some() {
            let ocupado = self.voz.read(cx).canto_ocupado(cx);
            self.comum
                .camadas
                .update(cx, |c, _| c.canto_ocupado = ocupado);
        }
        let corpo = div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(self.chat.clone())
            .children(flutuante);
        let corpo = self.voz.update(cx, |v, cx| v.arrastavel(corpo, cx));
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(self.cabeca(cx))
            .children(faixa)
            .child(corpo)
            .into_any_element()
    }
}

impl Render for Casa {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.comum.camadas.update(cx, |c, _| c.canto_ocupado = None);
        let chamada = self.comum.chamada.read(cx);
        if chamada.tela_cheia.is_some() {
            return div()
                .relative()
                .size_full()
                .child(self.voz.clone())
                .child(self.comum.camadas.clone());
        }
        let dados = self.comum.dados.read(cx);
        let sem_servidor = dados.sessao.servidores.is_empty() && !dados.em_conversas();
        let com_gente = self.mostra_gente(cx) && !dados.em_conversas();
        div()
            .relative()
            .flex()
            .size_full()
            .child(self.trilha.clone())
            .map(|d| {
                if sem_servidor {
                    return d.child(div().flex_1().min_w_0().child(self.inicio.clone()));
                }
                d.child(self.lateral.clone())
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .child(self.meio(window, cx)),
                    )
                    .when(com_gente, |d| d.child(self.membros.clone()))
            })
            .child(self.comum.camadas.clone())
    }
}

/// Gente, salas e mensagens inventadas, para ver cada tela sem servidor nenhum.
#[cfg(feature = "foto")]
pub mod de_mentira {
    use super::*;
    use call::{Estado, Pessoa, Situacao};
    use gpui::px;
    use nucleo::conexao::Leitura;
    use nucleo::protocolo::{
        Amizades, Cargo, Categoria, Conta, Conversa, ConversaAberta, DadosDoServidor, Membro,
        NaSala, Sala, Servidor as Grupo,
    };

    fn grupo(id: i64, nome: &str) -> Grupo {
        Grupo {
            id,
            nome: nome.into(),
            ..Default::default()
        }
    }

    fn cargos() -> Vec<Cargo> {
        let cargo = |id, nome: &str, cor: &str, nivel, dono, permissoes: &[&str]| {
            let json = serde_json::json!({
                "id": id, "nome": nome, "cor": cor, "nivel": nivel, "dono": dono,
                "permissoes": permissoes,
            });
            serde_json::from_value(json).expect("o cargo de mentira está certo")
        };
        vec![
            cargo(1, "Dono", "#e0a233", 100, true, &[]),
            cargo(
                2,
                "Moderação",
                "#4a8fe7",
                50,
                false,
                &["mutar", "desconectar"],
            ),
            cargo(3, "Membro", "#99a1b0", 1, false, &[]),
        ]
    }

    fn membro(id: i64, nome: &str, cargo: usize, status: &str) -> Membro {
        Membro {
            id,
            nome: nome.into(),
            apelido: nome.to_lowercase(),
            cargo: cargos().get(cargo).cloned(),
            status: Some(status.into()),
            entrou_em: Some(1_788_000_000_000),
            ..Default::default()
        }
    }

    fn sala(id: i64, nome: &str, tipo: &str, categoria: Option<i64>) -> Sala {
        Sala {
            id,
            name: nome.into(),
            tipo: tipo.into(),
            categoria_id: categoria,
            ..Default::default()
        }
    }

    fn na_sala(id: i64, nome: &str) -> NaSala {
        NaSala {
            identity: format!("u{id}"),
            name: nome.into(),
            ..Default::default()
        }
    }

    fn conta(id: i64, nome: &str, status: &str) -> Conta {
        Conta {
            id,
            nome: nome.into(),
            status: Some(status.into()),
            ..Default::default()
        }
    }

    fn na_call(id: i64, nome: &str) -> Pessoa {
        Pessoa {
            identidade: format!("u{id}"),
            nome: nome.into(),
            eu: id == 1,
            ..Default::default()
        }
    }

    fn encher(d: &mut Dados) {
        let eu = Membro {
            turbo: true,
            id_exibido: Some("TESTE".into()),
            ..membro(1, "Você", 0, "online")
        };
        let mut bia = membro(2, "Ana", 1, "online");
        bia.atividade = Some(
            serde_json::from_value(serde_json::json!({
                "nome": "Um jogo qualquer", "desde": nucleo::tempo::agora() - 4_000_000,
            }))
            .expect("a atividade de mentira está certa"),
        );
        d.sessao.eu = eu.clone();
        d.sessao.servidores = vec![grupo(1, "Servidor de teste"), grupo(2, "Outro lugar")];
        d.grupo = DadosDoServidor {
            servidor: grupo(1, "Servidor de teste"),
            cargos: cargos(),
            membros: vec![
                eu,
                bia,
                membro(3, "Caio", 2, "ocupado"),
                membro(4, "Duda com um nome bem comprido mesmo", 2, "ausente"),
                membro(5, "Beto", 2, "online"),
                membro(6, "Edu", 2, "offline"),
                Membro {
                    castigo_ate: Some(nucleo::tempo::agora() + 600_000),
                    ..membro(7, "Fabi", 2, "offline")
                },
                Membro {
                    banido: true,
                    banido_por: Some("Ana".into()),
                    banido_em: Some(nucleo::tempo::agora() - 90_000_000),
                    ..membro(8, "Íris", 2, "offline")
                },
            ],
            permissoes: [
                ("mutar", "Mutar para todos"),
                ("desconectar", "Tirar da call"),
                ("timeout", "Colocar de castigo"),
                ("expulsar", "Expulsar"),
                ("banir", "Banir"),
                ("definirCargo", "Dar e tirar cargos"),
                ("gerirCargos", "Criar e editar cargos"),
                ("convidar", "Convidar gente"),
                ("gerirServidor", "Editar o servidor"),
                ("gerirSalas", "Criar e editar salas"),
            ]
            .map(|(nome, titulo)| (nome.into(), titulo.into()))
            .into(),
            ..Default::default()
        };
        d.servidor.no_servidor(Some(1));
        d.categorias = vec![
            Categoria {
                id: 1,
                nome: "Conversa".into(),
                ..Default::default()
            },
            Categoria {
                id: 2,
                nome: "Voz".into(),
                ..Default::default()
            },
        ];
        d.salas = vec![
            sala(10, "geral", "texto", Some(1)),
            Sala {
                nao_lidas: 3,
                ..sala(11, "fotos", "texto", Some(1))
            },
            Sala {
                privada: true,
                ..sala(12, "moderação", "texto", Some(1))
            },
            sala(1, "Geral", "voz", Some(2)),
            Sala {
                participants: vec![
                    NaSala {
                        screen: true,
                        ..na_sala(5, "Beto")
                    },
                    NaSala {
                        muted: true,
                        camera: true,
                        ..na_sala(3, "Caio")
                    },
                ],
                ..sala(2, "Jogando", "voz", Some(2))
            },
            sala(3, "Só música", "voz", Some(2)),
        ];
        d.amizades = Some(Amizades {
            amigos: vec![conta(2, "Ana", "online"), conta(6, "Edu", "offline")],
            recebidos: vec![conta(20, "Gil", "online")],
            enviados: vec![conta(21, "Helô", "offline")],
        });
        d.conversas = vec![
            Conversa {
                id: 1,
                com: conta(2, "Ana", "online"),
                previa: Some("vamos jogar hoje?".into()),
                nao_lidas: 2,
                ..Default::default()
            },
            Conversa {
                id: 2,
                com: conta(6, "Edu", "offline"),
                previa: Some("Você: até amanhã".into()),
                ..Default::default()
            },
        ];
        d.resumo.pedidos = 1;
        d.resumo.ids = vec![2, 6];
        d.carregou = true;
    }

    impl Casa {
        pub fn de_mentira(qual: &str, window: &mut Window, cx: &mut Context<Self>) -> Self {
            let call = Call::nova(call::Aparelhos::DeMentira).expect("a thread da call abre");
            let som = (call, Saida::muda());
            let sessao = Sessao::default();
            let servidor = Servidor::novo("http://127.0.0.1:9");
            let mut casa = Self::nova(servidor, sessao, som, None, window, cx);
            let comum = casa.comum.clone();
            comum.dados.update(cx, |d, _| {
                encher(d);
                d.aberto = match qual {
                    "amigos" => Aberto::Amigos,
                    "conversa" => Aberto::Conversa(1),
                    "casa" | "salas" | "flutuante" | "bot" | "bot-fila" | "bot-comandos"
                    | "bot-menu" => Aberto::Sala(10),
                    _ => Aberto::Sala(1),
                };
                match qual {
                    "conversa" => {
                        d.conversa = Some(ConversaAberta {
                            id: 1,
                            com: conta(2, "Ana", "online"),
                            pode_escrever: true,
                        });
                    }
                    "inicio" => {
                        d.sessao.servidores.clear();
                        d.aberto = Aberto::Nada;
                    }
                    _ => {}
                }
            });
            match qual {
                "amigos" => {
                    let comum = comum.clone();
                    casa.amigos = Some(cx.new(|cx| TelaDeAmigos::nova(comum, window, cx)));
                }
                "perfil" | "perfil-meu" => {
                    let id = if qual == "perfil" { "u2" } else { "u1" };
                    let quem = comum.dados.read(cx).pessoa(id);
                    comum.ver_perfil(quem.expect("ela está na lista"), window, cx);
                }
                "convidar" => crate::dialogos::convidar_de_mentira(&comum, window, cx),
                "novo-servidor" => {
                    crate::dialogos::novo_servidor(&comum, true, window, cx);
                }
                "menu" => {
                    let quem = comum.dados.read(cx).pessoa("u3");
                    let onde = gpui::point(px(700.), px(150.));
                    comum.menu_da_pessoa(quem.expect("ele está na lista"), onde, window, cx);
                }
                "soundboard" => crate::soundboard::de_mentira(&comum, window, cx),
                "conexao" => {
                    let cartao = crate::conexao::cartao(&comum, cx);
                    comum.camadas.update(cx, |c, cx| {
                        c.abrir_cartao(gpui::point(px(250.), px(400.)), cartao, window, cx);
                    });
                }
                "microfone" => {
                    comum.ajustar_microfone(gpui::point(px(170.), px(700.)), window, cx);
                }
                "relatar" => crate::saga::relatar(&comum, window, cx),
                "pix" => {
                    let codigo = "00020126360014br.gov.bcb.pix0114112223330001815204000053039865802BR\
                                  5910Saga Teste6008Campinas62070503***6304ABCD";
                    crate::pix::mostrar(&comum, codigo.into(), cx);
                    comum.recado(Tipo::Sucesso, "Um recado embaixo dele", cx);
                }
                // "introducao-1-900" é a segunda tela dela, aos 900 milissegundos.
                q if q.starts_with("introducao-") => {
                    let mut n = q.split('-').skip(1).filter_map(|n| n.parse().ok());
                    let (tela, ms) = (n.next().unwrap_or(0), n.next().unwrap_or(0));
                    crate::introducao::de_mentira(&comum, tela, ms as f32, window, cx);
                }
                "registro" => crate::saga::registro(&comum.camadas, window, cx),
                "cor" => {
                    comum.abrir_config(crate::config::Pagina::Cargos, window, cx);
                    let cartao = cx.new(|_| crate::config::EscolheCor::nova(0x4a8fe7));
                    let onde = gpui::point(px(560.), px(330.));
                    let camadas = comum.camadas.clone();
                    camadas.update(cx, |c, cx| c.abrir_cartao(onde, cartao, window, cx));
                }
                _ if let Some(pagina) = crate::config::Pagina::da_foto(qual) => {
                    if qual == "cfg-atividade" {
                        comum.jogando.update(cx, |j, cx| j.de_mentira(cx));
                    }
                    comum.abrir_config(pagina, window, cx);
                }
                "menu-servidor" => {
                    comum.menu_do_servidor(gpui::point(px(90.), px(60.)), window, cx);
                }
                _ => {}
            }
            let sobreposta = qual.starts_with("sobreposta");
            let live = sobreposta || matches!(qual, "live" | "flutuante" | "camera-e-live");
            if live
                || matches!(
                    qual,
                    "call"
                        | "escolher"
                        | "escolher-mac"
                        | "aviso"
                        | "escolher-live"
                        | "soundboard"
                        | "microfone"
                        | "cameras"
                        | "conexao"
                        | "camera-e-live"
                        | "bot"
                        | "bot-fila"
                        | "bot-menu"
                        | "bot-comandos"
                        | "bot-palco"
                )
            {
                Self::por_na_call(&comum, qual, window, cx);
            }
            if sobreposta {
                comum.alternar_sobreposta(cx);
            }
            casa.chat.update(cx, |c, cx| c.de_mentira(cx));
            if qual.starts_with("bot") {
                comum.dados.update(cx, |d, _| {
                    let geral = d.salas.iter_mut().find(|s| s.id == 1);
                    geral.expect("a sala está na lista").musica = Some(crate::musica::de_mentira());
                });
                casa.chat.update(cx, |c, cx| c.bot_de_mentira(qual, cx));
            }
            if qual == "bot-menu" {
                let onde = gpui::point(px(250.), px(300.));
                comum.menu_do_bot(1, onde, window, cx);
            }
            casa
        }

        fn por_na_call(comum: &Comum, qual: &str, window: &mut Window, cx: &mut Context<Self>) {
            comum.chamada.update(cx, |c, cx| {
                c.sala = Some(crate::chamada::SalaDaVoz {
                    id: 1,
                    nome: "Geral".into(),
                    servidor: 1,
                    nome_do_servidor: "Servidor de teste".into(),
                });
                c.estado = Estado {
                    situacao: Situacao::Dentro,
                    microfone: true,
                    pessoas: vec![
                        Pessoa {
                            falando: true,
                            assistindo: (qual != "escolher-live").then(|| "u2".into()),
                            ..na_call(1, "Você")
                        },
                        Pessoa {
                            transmitindo: qual != "call",
                            ..na_call(2, "Ana")
                        },
                        Pessoa {
                            mudo: true,
                            assistindo: Some("u2".into()),
                            ..na_call(3, "Caio")
                        },
                        Pessoa {
                            mudo: true,
                            surdo: true,
                            ..na_call(4, "Duda com um nome bem comprido mesmo")
                        },
                    ],
                    ..Default::default()
                };
                let sobreposta = qual.starts_with("sobreposta");
                if sobreposta || matches!(qual, "live" | "flutuante" | "camera-e-live") {
                    c.estado.assistindo = Some("u2".into());
                    c.palco
                        .update(cx, |p, cx| p.trocar(quadro_de_cores(), window, cx));
                }
                for i in 0..20 {
                    c.conexao.guardar(Leitura {
                        ping: Some([22, 25, 21, 34, 28][i % 5] + if i == 13 { 120 } else { 0 }),
                        enviados: Some(i as u64 * 100),
                        perdidos: Some(0),
                    });
                }
                if qual.starts_with("camera") {
                    c.estado.pessoas[1].transmitindo = qual == "camera-e-live";
                    for p in &mut c.estado.pessoas[..3] {
                        p.camera = true;
                        c.call
                            .camera(&p.identidade)
                            .mostrar_de_mentira(quadro_de_cores());
                    }
                }
                cx.notify();
            });
            match qual {
                "escolher" => comum.escolher_de_mentira(window, cx),
                "escolher-mac" => comum.escolher_sem_licenca(window, cx),
                "flutuante" => comum.recado(Tipo::Info, "Ana entrou na sala.", cx),
                "aviso" => comum.recado(
                    Tipo::Aviso,
                    "Você está na call, mas sem microfone: nenhum aparelho encontrado",
                    cx,
                ),
                _ => {}
            }
        }

        pub fn sobreposta(&self, solta: bool, cx: &mut App) -> Option<gpui::AnyWindowHandle> {
            let sobreposta = self.comum.sobreposta.clone();
            sobreposta.update(cx, |s, cx| s.de_mentira(solta, cx))
        }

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
            let palco = self.comum.chamada.read(cx).palco.clone();
            palco.update(cx, |p, cx| p.trocar(quadro, window, cx));
        }
    }

    /// Azul à esquerda, vermelho à direita, verde embaixo: cor trocada ou imagem virada se vê.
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
}
