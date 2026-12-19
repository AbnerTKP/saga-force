//! O que toda tela tem à mão: os dados, a call e o que abre por cima.

use crate::{
    camadas::Camadas,
    chamada::{Chamada, Cheia, SONS_POR_ENTRADA, SalaDaVoz},
    dados::{Aberto, Dados, Tipo},
    jogando::Jogando,
    menu::Menu,
    musica::Musica,
    sobreposta::Sobreposta,
};
use gpui::{AnyView, App, AppContext, Context, Entity, Pixels, Point, SharedString, Window};
use nucleo::{
    pessoas::{Amizade, Pessoa},
    protocolo::{Cargo, identidade},
    salas::{ao_clicar, mover},
};
use servidor::{Acao, Erro, Quem, Servidor};

#[derive(Clone)]
pub struct Comum {
    pub dados: Entity<Dados>,
    pub chamada: Entity<Chamada>,
    pub camadas: Entity<Camadas>,
    pub musica: Entity<Musica>,
    pub jogando: Entity<Jogando>,
    pub sobreposta: Entity<Sobreposta>,
}

impl Comum {
    pub fn recado(&self, tipo: Tipo, texto: impl Into<SharedString>, cx: &mut App) {
        self.camadas.update(cx, |c, cx| c.recado(tipo, texto, cx));
    }

    pub fn abrir_caixa(&self, vista: impl Into<AnyView>, window: &mut Window, cx: &mut App) {
        self.camadas
            .update(cx, |c, cx| c.abrir_caixa(vista, window, cx));
    }

    /// Fecha o que estiver mais em cima.
    pub fn fechar(&self, window: &mut Window, cx: &mut App) {
        self.camadas.update(cx, |c, cx| {
            c.fechar(window, cx);
        });
    }

    pub fn abrir_menu(&self, onde: Point<Pixels>, menu: Menu, window: &mut Window, cx: &mut App) {
        self.camadas
            .update(cx, |c, cx| c.abrir_menu(onde, menu, window, cx));
    }

    /// Pede ao servidor; o erro vira recado no canto.
    pub fn pedir<T: Send + 'static>(
        &self,
        pedido: impl FnOnce(Servidor) -> Result<T, Erro> + Send + 'static,
        depois: impl FnOnce(&Self, T, &mut App) + 'static,
        cx: &mut App,
    ) {
        let comum = self.clone();
        let servidor = self.dados.read(cx).servidor.clone();
        cx.spawn(async move |cx| {
            let resposta = cx.background_spawn(async move { pedido(servidor) }).await;
            cx.update(|cx| match resposta {
                Ok(certo) => depois(&comum, certo, cx),
                Err(erro) => comum.dados.update(cx, |d, cx| d.deu_errado(erro, cx)),
            });
        })
        .detach();
    }

    /// Pede ao servidor de dentro de uma vista, que decide o que fazer com a resposta.
    pub fn perguntar<V: 'static, T: Send + 'static>(
        &self,
        pedido: impl FnOnce(Servidor) -> Result<T, Erro> + Send + 'static,
        depois: impl FnOnce(&mut V, Result<T, Erro>, &mut Window, &mut Context<V>) + 'static,
        window: &Window,
        cx: &mut Context<V>,
    ) {
        let dados = self.dados.clone();
        let servidor = dados.read(cx).servidor.clone();
        cx.spawn_in(window, async move |this, cx| {
            let resposta = cx.background_spawn(async move { pedido(servidor) }).await;
            let _ = this.update_in(cx, |this, window, cx| match resposta {
                Err(erro) if erro.sessao_caiu() => {
                    dados.update(cx, |d, cx| d.deu_errado(erro, cx));
                }
                resposta => depois(this, resposta, window, cx),
            });
        })
        .detach();
    }

    /// Muda uma coisa no servidor e mostra o resultado já, sem esperar a próxima pergunta.
    pub fn mudar<T: Send + 'static>(
        &self,
        pedido: impl FnOnce(Servidor) -> Result<T, Erro> + Send + 'static,
        cx: &mut App,
    ) {
        self.pedir(pedido, |comum, _, cx| comum.atualizar(cx), cx);
    }

    /// Muda uma coisa no servidor e conta que deu certo.
    pub fn fazer(
        &self,
        pedido: impl FnOnce(Servidor) -> Result<(), Erro> + Send + 'static,
        feito: impl Into<SharedString>,
        cx: &mut App,
    ) {
        let feito = feito.into();
        self.pedir(
            pedido,
            |comum, (), cx| {
                comum.recado(Tipo::Sucesso, feito, cx);
                comum.atualizar(cx);
            },
            cx,
        );
    }

    /// Os cargos que eu posso dar: os abaixo do meu, menos o de quem criou o servidor.
    pub fn cargos_que_dou(&self, cx: &App) -> Vec<Cargo> {
        let dados = self.dados.read(cx);
        let meu = dados.eu().cargo.as_ref();
        let (nivel, dono) = meu.map_or((0, false), |c| (c.nivel, c.dono));
        let cargos = dados.grupo.cargos.iter();
        cargos
            .filter(|c| !c.dono && (dono || c.nivel < nivel))
            .cloned()
            .collect()
    }

    /// Põe a sala numa categoria, antes da que está no lugar `indice`.
    pub fn mover_sala(&self, id: i64, categoria: Option<i64>, indice: usize, cx: &mut App) {
        self.dados.update(cx, |d, cx| {
            let salas: Vec<_> = d.salas.iter().map(|s| (s.id, s.categoria_id)).collect();
            let categorias = d.categorias.iter().map(|c| Some(c.id));
            let grupos: Vec<_> = std::iter::once(None).chain(categorias).collect();
            let nova = mover(&salas, &grupos, id, categoria, indice);
            if nova != salas {
                d.ordenar_salas(nova, cx);
            }
        });
    }

    pub fn atualizar(&self, cx: &mut App) {
        self.dados.update(cx, |d, cx| {
            d.atualizar_salas(cx);
            d.atualizar_grupo(cx);
        });
    }

    /// Entra na sala e assiste à live de alguém. Quem está lendo um chat continua nele, com a live no
    /// quadro que flutua.
    pub fn assistir_da_lista(&self, id: i64, dono: &str, cx: &mut App) {
        let dados = self.dados.read(cx);
        let Some(sala) = dados.sala(id) else { return };
        let na_voz = self.chamada.read(cx).sala.as_ref().map(|s| s.id);
        let abrir = ao_clicar(sala, dados.sala_aberta(), na_voz).abrir;
        self.entrar_na_voz(id, Some(dono.into()), cx);
        if abrir {
            self.dados.update(cx, |d, cx| d.abrir(Aberto::Sala(id), cx));
        }
    }

    pub fn clicar_na_sala(&self, id: i64, cx: &mut App) {
        let dados = self.dados.read(cx);
        let Some(sala) = dados.sala(id) else { return };
        let na_voz = self.chamada.read(cx).sala.as_ref().map(|s| s.id);
        let clique = ao_clicar(sala, dados.sala_aberta(), na_voz);
        if clique.entrar {
            self.entrar_na_voz(id, None, cx);
        }
        if clique.abrir {
            self.dados.update(cx, |d, cx| d.abrir(Aberto::Sala(id), cx));
        }
    }

    pub fn entrar_na_voz(&self, id: i64, assistir: Option<String>, cx: &mut App) {
        let dados = self.dados.read(cx);
        if let Some(motivo) = dados.sessao.impedimento.clone() {
            return self.recado(Tipo::Erro, motivo, cx);
        }
        let (Some(sala), Some(grupo)) = (dados.sala(id), dados.atual()) else {
            return;
        };
        let sala = SalaDaVoz {
            id,
            nome: sala.name.clone(),
            servidor: grupo.id,
            nome_do_servidor: grupo.nome.clone(),
        };
        let servidor = dados.servidor.clone();
        self.chamada
            .update(cx, |c, cx| c.entrar(sala, servidor, assistir, cx));
    }

    /// Volta à sala da voz, no servidor em que ela estiver.
    pub fn abrir_o_palco(&self, cx: &mut App) {
        let Some(sala) = self.chamada.read(cx).sala.clone() else {
            return;
        };
        self.dados.update(cx, |d, cx| {
            if d.servidor.grupo() != Some(sala.servidor) {
                d.trocar_servidor(sala.servidor, cx);
            }
            d.abrir(Aberto::Sala(sala.id), cx);
        });
    }

    pub fn alternar_microfone(&self, cx: &App) {
        let c = self.chamada.read(cx);
        c.call.microfone(!c.estado.microfone);
    }

    pub fn alternar_fone(&self, cx: &App) {
        let c = self.chamada.read(cx);
        c.call.surdo(!c.estado.surdo);
    }

    pub fn alternar_camera(&self, cx: &App) {
        let c = self.chamada.read(cx);
        if c.estado.camera {
            c.call.desligar_camera();
        } else {
            let qual = self.dados.read(cx).ajustes().camera.clone();
            c.call.ligar_camera(qual);
        }
    }

    /// Solta um som para a call, ou para o que já está tocando.
    pub fn soltar_som(&self, arquivo: &str, cx: &mut App) {
        let dados = self.dados.read(cx);
        let (servidor, berserk) = (dados.servidor.clone(), dados.sessao.eu.turbo);
        let c = self.chamada.read(cx);
        if c.som.as_deref() == Some(arquivo) {
            return self.chamada.update(cx, |c, cx| c.parar_som(cx));
        }
        let recusa = if !c.dentro() {
            Some((Tipo::Aviso, "Entre numa sala antes de tocar um som.".into()))
        } else if c.som.is_some() {
            let diz = "Um som por vez. Pare o que está tocando para soltar outro.";
            Some((Tipo::Aviso, diz.into()))
        } else if c.sons_que_faltam(berserk) == Some(0) {
            let diz = format!(
                "São {SONS_POR_ENTRADA} sons por entrada na sala. Soltar à vontade é do Berserk."
            );
            Some((Tipo::Berserk, diz))
        } else {
            None
        };
        if let Some((tipo, diz)) = recusa {
            return self.recado(tipo, diz, cx);
        }
        let (arquivo, url) = (arquivo.to_owned(), servidor.url_do_arquivo(arquivo));
        self.chamada
            .update(cx, |c, cx| c.soltar_som(arquivo, url, servidor, cx));
    }

    /// Põe a live por cima do jogo, ou a tira de lá.
    pub fn alternar_sobreposta(&self, cx: &mut App) {
        self.sobreposta.update(cx, |s, cx| {
            if s.aberta() {
                s.fechar(cx);
            } else {
                s.abrir(self, cx);
            }
        });
    }

    pub fn alternar_tela_cheia(&self, oque: Cheia, window: &mut Window, cx: &mut App) {
        self.chamada.update(cx, |c, cx| {
            c.tela_cheia = c.tela_cheia.is_none().then_some(oque);
            cx.notify();
        });
        window.toggle_fullscreen();
    }

    /// A live cobrindo o quadro, com as bordas cortadas, ou inteira com faixas pretas.
    pub fn alternar_preencher(&self, cx: &mut App) {
        let preencher = self.dados.update(cx, |d, cx| {
            let ajustes = d.ajustar(cx);
            ajustes.preencher_a_live = !ajustes.preencher_a_live;
            cx.notify();
            d.ajustes().preencher_a_live
        });
        let palco = self.chamada.read(cx).palco.clone();
        palco.update(cx, |p, cx| p.preencher(preencher, cx));
    }

    pub fn mudar_volume(&self, identidade: &str, volume: f32, cx: &mut App) {
        self.dados.update(cx, |d, cx| {
            let volumes = &mut d.ajustar(cx).volumes;
            if volume >= 1. {
                volumes.remove(identidade);
            } else {
                volumes.insert(identidade.into(), volume);
            }
            cx.notify();
        });
    }

    pub fn volume_da_live(&self, identidade: &str, cx: &App) -> f32 {
        let volumes = &self.dados.read(cx).ajustes().volumes_da_live;
        volumes.get(identidade).copied().unwrap_or(1.)
    }

    /// Tira o som da live ou o devolve, no volume de antes.
    pub fn alternar_som_da_live(&self, identidade: &str, cx: &mut App) {
        let antes = self.chamada.read(cx).antes_do_mudo.get(identidade).copied();
        let mudo = self.volume_da_live(identidade, cx) <= 0.;
        let volume = if mudo { antes.unwrap_or(1.) } else { 0. };
        self.mudar_volume_da_live(identidade, volume, cx);
    }

    pub fn mudar_volume_da_live(&self, identidade: &str, volume: f32, cx: &mut App) {
        let antes = self.volume_da_live(identidade, cx);
        if antes > 0. {
            self.chamada.update(cx, |c, _| {
                c.antes_do_mudo.insert(identidade.into(), antes);
            });
        }
        self.dados.update(cx, |d, cx| {
            let volumes = &mut d.ajustar(cx).volumes_da_live;
            volumes.insert(identidade.into(), volume);
            cx.notify();
        });
    }

    pub fn mover(&self, conta: i64, nome: String, sala: i64, cx: &mut App) {
        let destino = self.dados.read(cx).sala(sala).map(|s| s.name.clone());
        self.pedir(
            move |s| s.moderar(conta, &Acao::Mover { sala }),
            move |comum, (), cx| {
                let destino = destino.unwrap_or_default();
                comum.recado(Tipo::Sucesso, format!("{nome} foi para {destino}."), cx);
                comum.dados.update(cx, |d, cx| {
                    d.mandei_para(identidade(conta), nome, sala, cx);
                });
            },
            cx,
        );
    }

    /// O botão de amizade do menu, do perfil e da lista.
    pub fn agir_na_amizade(&self, amizade: Amizade, quem: &Pessoa, cx: &mut App) {
        let Some(conta) = quem.conta else { return };
        match amizade {
            Amizade::Conversar => self
                .dados
                .update(cx, |d, cx| d.abrir_conversa_com(conta, cx)),
            Amizade::Responder => self.dados.update(cx, |d, cx| d.abrir(Aberto::Amigos, cx)),
            Amizade::Adicionar => self.pedir_amizade(Quem::Conta(conta), cx),
            Amizade::EuMesmo | Amizade::Esperando => {}
        }
    }

    pub fn pedir_amizade(&self, quem: Quem, cx: &mut App) {
        self.pedir(
            move |s| s.pedir_amizade(&quem),
            |comum, (amigo, ja_e), cx| comum.pediu_amizade(&amigo.nome, ja_e, cx),
            cx,
        );
    }

    pub fn pediu_amizade(&self, nome: &str, ja_e: bool, cx: &mut App) {
        let texto = if ja_e {
            format!("{nome} já tinha te chamado: vocês agora são amigos.")
        } else {
            format!("Pedido enviado para {nome}.")
        };
        self.recado(Tipo::Sucesso, texto, cx);
        self.dados.update(cx, |d, cx| d.atualizar_amizades(cx));
    }

    /// Está em alguma sala de voz que eu vejo.
    pub fn na_voz(&self, identidade: &str, cx: &App) -> bool {
        self.chamada.read(cx).pessoa(identidade).is_some() || self.dados.read(cx).na_voz(identidade)
    }
}
