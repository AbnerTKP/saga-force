//! A conversa: as mensagens, a linha de quem transmite e o campo de escrever.

mod bot;
mod selecao;

use crate::{
    campo::{self, Campo},
    comum::Comum,
    dados::Tipo,
    dialogos::{apagar_mensagem, resumo, ver_imagem},
    gifs,
    icones::{self, icone},
    imagens::{self, Acervo, Como, Pedido},
    menu::{Menu, fazer},
    musica::avatar_do_bot,
    pecas::{
        FORTE, NEGRITO, PRETO, TENUE, avatar, botao_de_icone, botao_miudo, dica, explica, nome,
    },
    viva::viva,
};
use gpui::{
    AnyElement, App, ClipboardItem, Context, Div, Entity, ExternalPaths, FollowMode,
    HighlightStyle, ImageSource, ListAlignment, ListState, MouseButton, MouseDownEvent, ObjectFit,
    PathPromptOptions, SharedString, Stateful, StyledImage, StyledText, Subscription, Task, Window,
    div, img, list, prelude::*, px, rgb, rgba,
};
use nucleo::{
    conversa::{self, continua, juntar, mudou_de_dia, quem_digita},
    musica::Comando,
    permissoes::{Lugar, pode_apagar},
    pessoas::{Live, NaLive, Pessoa, lives, plateia_em_texto},
    protocolo::{ConversaAberta, Mensagem, Onde, identidade},
    tema, tempo,
};
use servidor::Erro;
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
    time::{Duration, Instant},
};

const DE_QUANTO_EM_QUANTO: Duration = Duration::from_secs(2);
/// De quanto em quanto se conta que estou digitando.
const DO_DIGITANDO: Duration = Duration::from_secs(3);
const LETRAS: usize = 2000;
/// Quantas mensagens ficam na tela, como na Saga.
const LIMITE: usize = 300;

/// O que espera para ir junto da próxima mensagem.
struct Anexo {
    nome: String,
    bytes: Vec<u8>,
    imagem: bool,
    miniatura: Option<ImageSource>,
    erro: Option<String>,
}

pub struct Chat {
    comum: Comum,
    lugar: Option<Onde>,
    mensagens: Vec<Mensagem>,
    /// A última que uma pergunta trouxe. A minha, que aparece na hora, não conta: a de um amigo gravada
    /// um instante antes dela tem um número menor, e nunca chegaria.
    trazida: i64,
    digitando: Vec<String>,
    apagadas_desde: i64,
    carregou: bool,
    erro: Option<String>,
    lista: ListState,
    lives: Vec<Live>,
    campo: Entity<Campo>,
    anexo: Option<Anexo>,
    /// O que ficou escrito em cada lugar de onde saí sem mandar.
    rascunhos: HashMap<Onde, (String, Option<Anexo>)>,
    selecao: selecao::Selecao,
    enviando: Option<Arc<AtomicU32>>,
    contei: Option<Instant>,
    com_menu: Option<i64>,
    salvando: HashMap<i64, &'static str>,
    comando_escolhido: usize,
    /// Quantas respostas do bot só eu vi: cada uma tem um número negativo só dela.
    locais: i64,
    /// A linha que conta como vai o resto de uma playlist.
    andamento: Option<i64>,
    _pergunta: Option<Task<()>>,
    _envio: Option<Task<()>>,
    _ouve: Vec<Subscription>,
}

impl Chat {
    pub fn novo(comum: Comum, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let campo = cx.new(|cx| {
            Campo::novo("Escolha uma sala", cx)
                .de_varias_linhas(280.)
                .ate(LETRAS)
        });
        let ouve = vec![
            cx.observe_in(&comum.dados, window, |this, _, window, cx| {
                this.conferir_o_lugar(window, cx);
                this.acertar_lives(cx);
                cx.notify();
            }),
            cx.observe(&comum.musica, |_, _, cx| cx.notify()),
            cx.observe(&comum.chamada, |this, _, cx| {
                this.acertar_lives(cx);
                cx.notify();
            }),
            cx.subscribe_in(&campo, window, |this, _, e: &campo::Evento, window, cx| {
                match e {
                    campo::Evento::Confirmou => this.enviar(window, cx),
                    campo::Evento::Mudou => {
                        this.comando_escolhido = 0;
                        this.digitei(cx);
                    }
                    campo::Evento::ColouImagem(imagem) => {
                        this.colar_imagem(imagem.bytes.clone(), cx);
                    }
                    campo::Evento::ColouArquivos(arquivos) => {
                        this.ler_o_arquivo(arquivos.paths().first().cloned(), cx);
                    }
                }
                cx.notify();
            }),
        ];
        Self {
            comum,
            lugar: None,
            mensagens: Vec::new(),
            trazida: 0,
            digitando: Vec::new(),
            apagadas_desde: 0,
            carregou: false,
            erro: None,
            lista: nova_lista(),
            lives: Vec::new(),
            campo,
            anexo: None,
            rascunhos: HashMap::new(),
            selecao: Default::default(),
            enviando: None,
            contei: None,
            com_menu: None,
            salvando: Default::default(),
            comando_escolhido: 0,
            locais: 0,
            andamento: None,
            _pergunta: None,
            _envio: None,
            _ouve: ouve,
        }
    }

    // ---- o lugar ----

    fn conferir_o_lugar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let lugar = self.comum.dados.read(cx).lugar();
        if lugar != self.lugar {
            self.trocar_o_rascunho(lugar, cx);
            self.lugar = lugar;
            self.selecao.esquecer();
            self.mensagens.clear();
            self.trazida = 0;
            self.digitando.clear();
            self.salvando.clear();
            self.andamento = None;
            self.apagadas_desde = 0;
            self.carregou = false;
            self.erro = None;
            self.contei = None;
            self.lives.clear();
            self.lista = nova_lista();
            self.perguntar_ja(cx);
            if lugar.is_some() {
                use gpui::Focusable;
                let (foco, camadas) = (self.campo.focus_handle(cx), &self.comum.camadas);
                camadas.update(cx, |c, cx| c.teclado_para(foco, window, cx));
            }
        }
        self.acertar_o_campo(cx);
        // A janela voltou para a frente: o que chegou enquanto isso conta como lido agora.
        self.marcar_lidas(cx);
    }

    /// O que se estava escrevendo fica guardado no lugar dele, e volta com ele.
    fn trocar_o_rascunho(&mut self, para: Option<Onde>, cx: &mut Context<Self>) {
        let anexo = self.anexo.take();
        if let Some(daqui) = self.lugar {
            let texto = self.campo.read(cx).texto().to_owned();
            if !texto.trim().is_empty() || anexo.is_some() {
                self.rascunhos.insert(daqui, (texto, anexo));
            }
        }
        let guardado = para.and_then(|p| self.rascunhos.remove(&p));
        let (texto, anexo) = guardado.unwrap_or_default();
        self.anexo = anexo;
        self.campo.update(cx, |c, cx| c.por(texto, cx));
    }

    fn bloqueada(&self, cx: &App) -> bool {
        let dados = self.comum.dados.read(cx);
        let amigos = &dados.resumo.ids;
        let fechada = |c: &ConversaAberta| !c.pode_escrever || !amigos.contains(&c.com.id);
        dados.conversa.as_ref().is_some_and(fechada)
    }

    fn com_quem(&self, cx: &App) -> Option<String> {
        let dados = self.comum.dados.read(cx);
        match self.lugar? {
            Onde::Sala(id) => dados.sala(id).map(|s| s.name.clone()),
            Onde::Conversa(id) => {
                let aberta = dados.conversa.iter().map(|c| (c.id, &c.com));
                let todas = dados.conversas.iter().map(|c| (c.id, &c.com));
                let mut todas = aberta.chain(todas);
                todas.find(|c| c.0 == id).map(|c| c.1.nome.clone())
            }
        }
    }

    fn acertar_o_campo(&mut self, cx: &mut Context<Self>) {
        let bloqueada = self.bloqueada(cx);
        let nome = self.com_quem(cx);
        let dica = match (&nome, self.lugar) {
            _ if bloqueada => "Vocês não são mais amigos".to_owned(),
            (None, _) | (_, None) if !self.comum.dados.read(cx).carregou => "Carregando…".into(),
            (None, _) | (_, None) => "Escolha uma sala".to_owned(),
            _ if self.anexo.is_some() => "Escreva algo junto, se quiser".to_owned(),
            (Some(nome), Some(Onde::Conversa(_))) => format!("Mensagem para {nome}"),
            (Some(nome), Some(Onde::Sala(_))) => format!("Mensagem em #{nome}"),
        };
        let parar = bloqueada || self.lugar.is_none() || self.enviando.is_some();
        self.campo.update(cx, |c, cx| {
            c.dizer(dica, cx);
            c.parar(parar, cx);
        });
    }

    // ---- as mensagens ----

    pub fn perguntar_ja(&mut self, cx: &mut Context<Self>) {
        self._pergunta = self.lugar.map(|lugar| self.perguntar(lugar, cx));
    }

    /// De dois em dois segundos, como a Saga: só o que chegou depois da última que tenho.
    fn perguntar(&self, lugar: Onde, cx: &Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            loop {
                let Ok((servidor, depois, apagadas)) = this.read_with(cx, |this, cx| {
                    let servidor = this.comum.dados.read(cx).servidor.clone();
                    (servidor, this.trazida, this.apagadas_desde)
                }) else {
                    break;
                };
                let resposta = cx
                    .background_spawn(async move { servidor.mensagens(lugar, depois, apagadas) })
                    .await;
                let seguiu = this.update(cx, |this, cx| {
                    if this.lugar != Some(lugar) {
                        return;
                    }
                    match resposta {
                        Ok(chegou) => {
                            let digitando = chegou.digitando.into_iter().map(|d| d.nome).collect();
                            let tinha_erro = this.erro.take().is_some();
                            let primeira = !std::mem::replace(&mut this.carregou, true);
                            let outros = std::mem::replace(&mut this.digitando, digitando);
                            if tinha_erro || primeira || outros != this.digitando {
                                cx.notify();
                            }
                            this.apagadas_desde = chegou.agora;
                            this.trouxe(chegou.mensagens, &chegou.apagadas, cx);
                        }
                        Err(erro) if erro.sessao_caiu() => {
                            this.comum.dados.update(cx, |d, cx| d.deu_errado(erro, cx));
                        }
                        // Sem rede, o que já está na tela continua valendo.
                        Err(erro) if this.carregou && erro.codigo.is_none() => {}
                        Err(erro) => {
                            this.erro = Some(erro.texto);
                            cx.notify();
                        }
                    }
                });
                if seguiu.is_err() {
                    break;
                }
                cx.background_executor().timer(DE_QUANTO_EM_QUANTO).await;
            }
        })
    }

    fn trouxe(&mut self, novas: Vec<Mensagem>, apagadas: &[i64], cx: &mut Context<Self>) {
        let ate = ultima(&novas).unwrap_or(0);
        self.receber(novas, apagadas, cx);
        if ate > self.trazida {
            self.trazida = ate;
            self.marcar_lidas(cx);
        }
    }

    /// Sem nada de novo, que é o que quase toda pergunta traz, a lista nem se toca: refazê-la é medir a
    /// conversa inteira outra vez.
    fn receber(&mut self, novas: Vec<Mensagem>, apagadas: &[i64], cx: &mut Context<Self>) {
        let eram = self.mensagens.len();
        let sumiu = self.mensagens.iter().any(|m| apagadas.contains(&m.id));
        let no_fim = ultima(&novas) > ultima(&self.mensagens) || self.mensagens.is_empty();
        if !juntar(&mut self.mensagens, novas, LIMITE) && !sumiu {
            return;
        }
        self.mensagens.retain(|m| !apagadas.contains(&m.id));
        let ficaram = self.mensagens.len();
        if sumiu || ficaram <= eram || !no_fim {
            // No limite, a lista anda sem crescer.
            self.acertar_a_lista();
        } else if ficaram > eram {
            self.lista.splice(eram..eram, ficaram - eram);
        }
        cx.notify();
    }

    /// A lista refeita do zero, sem tirar de onde se está lendo.
    fn acertar_a_lista(&mut self) {
        let no_fim = self.lista.is_following_tail();
        let onde = self.lista.logical_scroll_top();
        self.lista.reset(self.mensagens.len() + self.lives.len());
        if no_fim {
            self.lista.scroll_to_end();
        } else {
            self.lista.scroll_to(onde);
        }
    }

    fn acertar_lives(&mut self, cx: &mut Context<Self>) {
        let dados = self.comum.dados.read(cx);
        let novas = match self.lugar {
            Some(Onde::Sala(_)) => lives(&dados.salas),
            _ => Vec::new(),
        };
        if novas.len() != self.lives.len() {
            let de = self.mensagens.len();
            self.lista.splice(de..de + self.lives.len(), novas.len());
        }
        self.lives = novas;
    }

    fn marcar_lidas(&mut self, cx: &mut Context<Self>) {
        let (Some(lugar), trazida @ 1..) = (self.lugar, self.trazida) else {
            return;
        };
        if self.comum.dados.read(cx).olhando() {
            self.comum
                .dados
                .update(cx, |d, cx| d.li(lugar, trazida, cx));
        }
    }

    // ---- escrever ----

    fn digitei(&mut self, cx: &mut Context<Self>) {
        let Some(lugar) = self.lugar else { return };
        let vazio = self.campo.read(cx).texto().trim().is_empty();
        if vazio || self.contei.is_some_and(|t| t.elapsed() < DO_DIGITANDO) {
            return;
        }
        self.contei = Some(Instant::now());
        let servidor = self.comum.dados.read(cx).servidor.clone();
        cx.background_spawn(async move { drop(servidor.estou_digitando(lugar)) })
            .detach();
    }

    fn pode_enviar(&self, cx: &App) -> bool {
        self.lugar.is_some()
            && self.enviando.is_none()
            && !self.bloqueada(cx)
            && (self.anexo.is_some() || !self.campo.read(cx).texto().trim().is_empty())
    }

    fn enviar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(lugar) = self.lugar.filter(|_| self.pode_enviar(cx)) else {
            return;
        };
        let texto = self.campo.read(cx).texto().trim().to_owned();
        self.contei = None;
        self.lista.set_follow_mode(FollowMode::Tail);
        self.lista.scroll_to_end();
        if self.anexo.is_some() {
            return self.enviar_anexo(lugar, texto, window, cx);
        }
        self.campo.update(cx, |c, cx| c.por("", cx));
        if let Some((qual, argumento)) = Comando::ler(&texto) {
            return self.comandar(qual, argumento, cx);
        }
        let volta = texto.clone();
        self.comum.perguntar(
            move |s| s.falar(lugar, &texto),
            move |this: &mut Self, resposta, _, cx| match resposta {
                Ok(mensagem) => this.chegou_a_minha(lugar, mensagem, cx),
                Err(erro) => {
                    // O que a pessoa escreveu volta para o campo, se ela não começou outra.
                    if this.lugar != Some(lugar) {
                        this.rascunhos.entry(lugar).or_insert((volta, None));
                    } else if this.campo.read(cx).vazio() {
                        this.campo.update(cx, |c, cx| c.por(volta, cx));
                    }
                    this.comum.recado(Tipo::Erro, erro.texto, cx);
                }
            },
            window,
            cx,
        );
    }

    fn chegou_a_minha(&mut self, lugar: Onde, mensagem: Mensagem, cx: &mut Context<Self>) {
        if self.lugar == Some(lugar) {
            self.receber(vec![mensagem], &[], cx);
        }
    }

    fn mandar_gif(&mut self, lugar: Onde, url: String, cx: &mut Context<Self>) {
        let eu = cx.entity();
        self.comum.pedir(
            move |s| s.falar_com_gif(lugar, &url),
            move |_, mensagem, cx| {
                eu.update(cx, |this, cx| this.chegou_a_minha(lugar, mensagem, cx));
            },
            cx,
        );
    }

    fn enviar_anexo(
        &mut self,
        lugar: Onde,
        texto: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(anexo) = &self.anexo else { return };
        let (nome, bytes, imagem) = (anexo.nome.clone(), anexo.bytes.clone(), anexo.imagem);
        let quanto = Arc::new(AtomicU32::new(0));
        self.enviando = Some(quanto.clone());
        let servidor = self.comum.dados.read(cx).servidor.clone();
        let envio = cx.background_spawn(async move {
            let avisa = move |parte: f32| quanto.store((parte * 100.) as u32, Ordering::Relaxed);
            let nome = (!imagem).then_some(nome.as_str());
            servidor.falar_com_arquivo(lugar, nome, &texto, bytes, avisa)
        });
        // A barra anda sozinha enquanto os bytes sobem noutra thread.
        self._envio = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        }));
        cx.spawn_in(window, async move |this, cx| {
            let resposta = envio.await;
            let _ = this.update(cx, |this, cx| this.enviou(lugar, resposta, cx));
        })
        .detach();
        self.acertar_o_campo(cx);
        cx.notify();
    }

    fn enviou(&mut self, lugar: Onde, resposta: Result<Mensagem, Erro>, cx: &mut Context<Self>) {
        self.enviando = None;
        self._envio = None;
        match resposta {
            Ok(mensagem) => {
                if self.lugar == Some(lugar) {
                    self.anexo = None;
                    self.campo.update(cx, |c, cx| c.por("", cx));
                } else {
                    self.rascunhos.remove(&lugar);
                }
                self.chegou_a_minha(lugar, mensagem, cx);
            }
            Err(erro) if erro.sessao_caiu() => {
                self.comum.dados.update(cx, |d, cx| d.deu_errado(erro, cx));
            }
            Err(erro) => {
                let anexo = if self.lugar == Some(lugar) {
                    self.anexo.as_mut()
                } else {
                    let guardado = self.rascunhos.get_mut(&lugar);
                    guardado.and_then(|(_, anexo)| anexo.as_mut())
                };
                if let Some(anexo) = anexo {
                    anexo.erro = Some(erro.texto);
                }
            }
        }
        self.acertar_o_campo(cx);
        cx.notify();
    }

    fn escolher_arquivo(&mut self, cx: &mut Context<Self>) {
        let escolha = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Anexar".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(caminhos))) = escolha.await {
                let _ = this.update(cx, |this, cx| {
                    this.ler_o_arquivo(caminhos.into_iter().next(), cx);
                });
            }
        })
        .detach();
    }

    fn ler_o_arquivo(&mut self, caminho: Option<PathBuf>, cx: &mut Context<Self>) {
        let Some(caminho) = caminho.filter(|_| self.lugar.is_some() && !self.bloqueada(cx)) else {
            return;
        };
        let nome = caminho.file_name().unwrap_or_default();
        let nome = nome.to_string_lossy().into_owned();
        cx.spawn(async move |this, cx| {
            let bytes = cx
                .background_spawn(async move { std::fs::read(&caminho) })
                .await;
            let _ = this.update(cx, |this, cx| match bytes {
                Ok(bytes) => this.anexar(nome, bytes, cx),
                Err(_) => this
                    .comum
                    .recado(Tipo::Erro, format!("Não consegui abrir {nome}."), cx),
            });
        })
        .detach();
    }

    /// O PrintScreen do Windows chega como BMP, que ninguém aceita como imagem: vai como PNG.
    fn colar_imagem(&mut self, bytes: Vec<u8>, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let pronta = cx.background_spawn(async move { imagens::para_mandar(bytes) });
            let pronta = pronta.await;
            let _ = this.update(cx, |this, cx| match pronta {
                Some((nome, bytes)) => this.anexar(nome.into(), bytes, cx),
                None => this
                    .comum
                    .recado(Tipo::Erro, "Não consegui abrir a imagem colada.", cx),
            });
        })
        .detach();
    }

    fn anexar(&mut self, nome: String, bytes: Vec<u8>, cx: &mut Context<Self>) {
        if self.lugar.is_none() || self.bloqueada(cx) || self.enviando.is_some() {
            return;
        }
        let tipo = conversa::tipo_de_imagem(&bytes);
        let imagem = conversa::vai_como_imagem(&bytes);
        let miniatura = tipo.filter(|_| imagem).and_then(|tipo| {
            let formato = gpui::ImageFormat::from_mime_type(tipo)?;
            Some(Arc::new(gpui::Image::from_bytes(formato, bytes.clone())).into())
        });
        self.anexo = Some(Anexo {
            nome,
            bytes,
            imagem,
            miniatura,
            erro: None,
        });
        self.acertar_o_campo(cx);
        cx.notify();
    }

    // ---- o que se faz com uma mensagem ----

    fn pode_apagar(&self, m: &Mensagem, cx: &App) -> bool {
        let dados = self.comum.dados.read(cx);
        let cargo = m
            .autor_id
            .and_then(|id| dados.membro(id))
            .and_then(|m| m.cargo.as_ref());
        let lugar = match self.lugar {
            Some(Onde::Conversa(_)) => Lugar::Conversa,
            _ if dados.sala_aberta().is_some_and(|s| s.das_notas()) => Lugar::Notas,
            _ => Lugar::Sala,
        };
        pode_apagar(dados.eu(), m.autor_id, cargo, lugar)
    }

    fn menu_da_mensagem(
        &mut self,
        m: &Mensagem,
        onde: gpui::Point<gpui::Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let marcado = self.selecao.texto(&self.mensagens);
        let copia = match marcado {
            Some(texto) => Some(("Copiar o que marquei", texto)),
            None if m.texto.is_empty() => None,
            None => Some(("Copiar mensagem", m.texto.clone())),
        };
        let apaga = self.pode_apagar(m, cx);
        if copia.is_none() && !apaga {
            return;
        }
        self.com_menu = Some(m.id);
        let comum = self.comum.clone();
        let eu = cx.entity();
        let minha = m.autor_id == Some(comum.dados.read(cx).minha_conta());
        let mensagem = m.clone();
        let quem = if minha { "Sua mensagem" } else { &m.nome };
        let mut menu = Menu::novo(220.)
            .titulo(quem.to_owned())
            .dica(format!("{} · {}", tempo::hora(m.criado_em), resumo(m)))
            .risco();
        if let Some((rotulo, texto)) = copia {
            menu = menu.fazer(
                fazer(rotulo, move |_, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(texto.clone()));
                })
                .com(icones::COPIAR),
            );
        }
        if apaga {
            menu = menu.fazer(
                fazer("Apagar mensagem", move |window, cx| {
                    let eu = eu.clone();
                    apagar_mensagem(&comum, mensagem.clone(), window, cx, move |id, cx| {
                        eu.update(cx, |this, cx| this.receber(Vec::new(), &[id], cx));
                    });
                })
                .com(icones::LIXEIRA)
                .de_perigo(),
            );
        }
        self.comum.abrir_menu(onde, menu, window, cx);
        cx.notify();
    }

    fn autor(&self, m: &Mensagem, cx: &App) -> Option<Pessoa> {
        let conta = m.autor_id?;
        let achada = self.comum.dados.read(cx).pessoa(&identidade(conta));
        Some(achada.unwrap_or_else(|| Pessoa {
            identidade: identidade(conta),
            conta: Some(conta),
            nome: m.nome.clone(),
            foto: m.foto.clone(),
            enquadramento: m.enquadramento,
            turbo: m.turbo,
            ..Default::default()
        }))
    }

    fn salvar(&mut self, m: &Mensagem, cx: &mut Context<Self>) {
        let Some(arquivo) = m.arquivo.clone() else {
            return;
        };
        let id = m.id;
        let pasta = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
        let pasta = pasta
            .map(PathBuf::from)
            .unwrap_or_default()
            .join("Downloads");
        let destino = cx.prompt_for_new_path(&pasta, Some(&arquivo.nome));
        let servidor = self.comum.dados.read(cx).servidor.clone();
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(destino))) = destino.await else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                this.salvando.insert(id, "salvando…");
                cx.notify();
            });
            let baixou = cx
                .background_spawn(async move {
                    let bytes = servidor
                        .baixar(&servidor.url_do_arquivo(&arquivo.url))
                        .map_err(|e| e.texto)?;
                    std::fs::write(destino, bytes).map_err(|e| e.to_string())
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                let deu = if baixou.is_ok() { "salvo" } else { "não deu" };
                this.salvando.insert(id, deu);
                cx.notify();
            });
        })
        .detach();
    }

    // ---- o desenho ----

    fn item(&mut self, i: usize, cx: &mut Context<Self>) -> AnyElement {
        if let Some(live) = i
            .checked_sub(self.mensagens.len())
            .and_then(|n| self.lives.get(n))
        {
            return self.linha_da_live(live, cx);
        }
        let Some(m) = self.mensagens.get(i) else {
            return div().into_any_element();
        };
        let antes = i.checked_sub(1).and_then(|i| self.mensagens.get(i));
        let outro_dia = mudou_de_dia(antes, m);
        let seguida = continua(antes, m);
        let ultima = i + 1 == self.mensagens.len() + self.lives.len();
        div()
            .when(outro_dia, |d| d.child(separa_o_dia(m.criado_em)))
            .child(self.mensagem(m, seguida, cx))
            .when(ultima, |d| d.pb(px(8.)))
            .into_any_element()
    }

    fn mensagem(&self, m: &Mensagem, seguida: bool, cx: &Context<Self>) -> AnyElement {
        let id = m.id;
        let grupo = SharedString::from(format!("mensagem {id}"));
        let minha = m.autor_id == Some(self.comum.dados.read(cx).minha_conta());
        let para_o_menu = m.clone();
        let lado = if m.bot.is_some() {
            avatar_do_bot(38.).mx(px(1.)).into_any_element()
        } else if seguida {
            div()
                .w(px(40.))
                .flex_none()
                .text_center()
                .text_size(px(10.))
                .line_height(px(22.))
                .text_color(rgba(0))
                .group_hover(grupo.clone(), |s| s.text_color(rgb(tema::TEXTO_APAGADO)))
                .child(tempo::hora(m.criado_em))
                .into_any_element()
        } else {
            div()
                .w(px(40.))
                .flex_none()
                .flex()
                .justify_center()
                .child(
                    self.do_autor(m, ("rosto", id as u64), cx)
                        .child(avatar(m, 38., cx)),
                )
                .into_any_element()
        };
        let corpo = div()
            .flex_1()
            .min_w_0()
            .children(m.bot.as_ref().map(|bot| self.do_bot(m, bot, cx)))
            .when(!seguida && m.bot.is_none(), |d| {
                d.child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap(px(8.))
                        .child(
                            self.do_autor(m, ("autor", id as u64), cx)
                                .min_w_0()
                                .text_size(px(15.))
                                .font_weight(NEGRITO)
                                .text_color(rgb(if minha {
                                    tema::ACENTO_TEXTO
                                } else {
                                    tema::TEXTO_FORTE
                                }))
                                .hover(|s| s.underline())
                                .child(nome(&m.nome, m.id_exibido.as_deref(), m.turbo, None)),
                        )
                        .child(
                            div()
                                .flex_none()
                                .text_size(px(11.))
                                .text_color(rgb(tema::TEXTO_APAGADO))
                                .child(tempo::hora(m.criado_em)),
                        ),
                )
            })
            .when(!m.texto.is_empty(), |d| d.child(self.texto_da_mensagem(m)))
            .children(m.imagem.as_deref().map(|i| self.imagem(id, i, cx)))
            .children(m.arquivo.is_some().then(|| self.arquivo(m, cx)));
        let linha = div()
            .id(("mensagem", id as u64))
            .group(grupo)
            .flex()
            .gap(px(12.))
            .px(px(20.))
            .text_size(px(15.))
            .when(seguida, |d| d.py(px(1.)))
            .when(!seguida, |d| d.mt(px(12.)).py(px(3.)))
            .when(self.com_menu == Some(id), |d| d.bg(rgba(0xffffff0a)))
            .hover(|s| s.bg(rgba(0xffffff06)))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    this.menu_da_mensagem(&para_o_menu, e.position, window, cx);
                }),
            )
            .child(lado)
            .child(corpo);
        viva(("viva", id as u64), linha).into_any_element()
    }

    /// O nome e o rosto de quem escreveu: esquerdo abre o perfil, direito abre as ações.
    fn do_autor(&self, m: &Mensagem, id: (&'static str, u64), cx: &Context<Self>) -> Stateful<Div> {
        let d = div().id(id);
        let Some(quem) = self.autor(m, cx) else {
            return d;
        };
        let menu = quem.clone();
        d.cursor_pointer()
            .tooltip(dica(format!("{} — clique para o perfil", m.nome)))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.comum.ver_perfil(quem.clone(), window, cx);
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.comum
                        .menu_da_pessoa(menu.clone(), e.position, window, cx);
                }),
            )
    }

    fn imagem(&self, id: i64, nome: &str, cx: &Context<Self>) -> AnyElement {
        let url = Acervo::url(nome, cx);
        let maior = url.clone();
        let anima = self.comum.dados.read(cx).olhando();
        div()
            .id(("imagem", id as u64))
            .mt(px(4.))
            .flex()
            .cursor_pointer()
            .tooltip(dica("Ver maior"))
            .child(
                img(Pedido {
                    url,
                    como: Como::Caber(320, 240),
                    anima,
                }
                .fonte())
                .id(("figura", id as u64))
                .max_w(px(320.))
                .max_h(px(240.))
                .rounded(px(8.))
                .object_fit(ObjectFit::Contain)
                .with_loading(|| lugar_da_imagem("Carregando…"))
                .with_fallback(|| lugar_da_imagem("A imagem não abriu")),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                ver_imagem(&this.comum, maior.clone(), window, cx);
            }))
            .into_any_element()
    }

    fn arquivo(&self, m: &Mensagem, cx: &Context<Self>) -> AnyElement {
        let Some(arquivo) = &m.arquivo else {
            return div().into_any_element();
        };
        let mut sobre = tempo::peso(arquivo.bytes);
        if let Some(ext) = conversa::extensao(&arquivo.nome) {
            sobre += &format!(" · {ext}");
        }
        if let Some(como) = self.salvando.get(&m.id) {
            sobre += &format!(" · {como}");
        }
        let mensagem = m.clone();
        div()
            .id(("arquivo", m.id as u64))
            .flex()
            .items_center()
            .gap(px(10.))
            .w(px(340.))
            .max_w_full()
            .mt(px(6.))
            .pl(px(10.))
            .pr(px(13.))
            .py(px(9.))
            .rounded(px(10.))
            .bg(rgb(tema::LATERAL))
            .border_1()
            .border_color(rgb(tema::REALCE))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(tema::REALCE)).border_color(rgb(tema::ACENTO)))
            .tooltip(dica(format!("Salvar {}", arquivo.nome)))
            .child(icone_do_anexo())
            .child(nome_e_peso(arquivo.nome.clone(), sobre))
            .child(icone(icones::BAIXAR, 18.).text_color(rgb(tema::TEXTO_APAGADO)))
            .on_click(cx.listener(move |this, _, _, cx| this.salvar(&mensagem, cx)))
            .into_any_element()
    }

    fn linha_da_live(&self, live: &Live, cx: &Context<Self>) -> AnyElement {
        let chamada = self.comum.chamada.read(cx);
        let na_live = NaLive::de(
            &live.identidade,
            &self.comum.dados.read(cx).minha_identidade(),
            live.sala,
            chamada.sala.as_ref().map(|s| s.id),
            chamada.estado.assistindo.as_deref(),
        );
        let vendo = na_live == NaLive::Assistindo;
        let quem = if na_live == NaLive::Minha {
            "Você".to_owned()
        } else {
            live.nome.clone()
        };
        let onde = if chamada.na_sala(live.sala) {
            String::new()
        } else {
            format!(" em {}", live.nome_da_sala)
        };
        let frase = format!("{quem} está compartilhando a tela{onde}");
        let negrito = HighlightStyle {
            font_weight: Some(NEGRITO),
            color: Some(rgb(tema::TEXTO_FORTE).into()),
            ..Default::default()
        };
        let (sala, dono) = (live.sala, live.identidade.clone());
        let plateia = live.plateia.len();
        let mostra = na_live == NaLive::Minha || plateia > 0;
        let linha = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .p(px(8.))
            .pl(px(12.))
            .rounded(px(10.))
            .bg(if vendo {
                rgba(TENUE)
            } else {
                rgb(tema::LATERAL)
            })
            .border_1()
            .border_color(rgb(if vendo { tema::ACENTO } else { tema::REALCE }))
            .text_size(px(14.))
            .child(icone(icones::TELA, 16.).text_color(rgb(tema::ACENTO_TEXTO)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(StyledText::new(frase).with_highlights([(0..quem.len(), negrito)])),
            )
            .when(mostra, |d| {
                d.child(
                    div()
                        .id(SharedString::from(format!("olho {dono}")))
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(5.))
                        .text_size(px(12.))
                        .text_color(rgb(tema::TEXTO_APAGADO))
                        .child(icone(icones::OLHO, 13.).text_color(rgb(tema::TEXTO_APAGADO)))
                        .child(plateia.to_string())
                        .tooltip(dica(if plateia == 0 {
                            plateia_em_texto(0)
                        } else {
                            format!("Assistindo: {}", live.plateia.join(", "))
                        })),
                )
            })
            .when(na_live != NaLive::Minha, |d| {
                let rotulo = if vendo {
                    "Assistindo"
                } else {
                    na_live.rotulo()
                };
                let id = SharedString::from(format!("assistir {dono}"));
                d.child(
                    botao_miudo(id, crate::pecas::Tom::Desligado, rotulo)
                        .when(vendo, |d| d.opacity(0.6))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !vendo {
                                let quem = Some(dono.clone());
                                this.comum.entrar_na_voz(sala, quem, cx);
                            }
                        })),
                )
            });
        // A lista não conta a margem de fora: o respiro tem de ficar dentro do item.
        div().px(px(20.)).py(px(8.)).child(linha).into_any_element()
    }

    fn anexo_pendente(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let a = self.anexo.as_ref()?;
        let quanto = self.enviando.as_ref().map(|q| q.load(Ordering::Relaxed));
        let peso = tempo::peso(a.bytes.len() as u64);
        let sobre = match (&a.erro, quanto) {
            (Some(erro), _) => erro.clone(),
            (None, Some(n)) => format!("{peso} · enviando {n}%"),
            (None, None) if a.imagem => {
                format!("{peso} · aparece na conversa · escreva algo se quiser e clique em enviar")
            }
            (None, None) => format!("{peso} · escreva algo se quiser e clique em enviar"),
        };
        let nome = if a.imagem {
            "Imagem".to_owned()
        } else {
            a.nome.clone()
        };
        let desenho = match &a.miniatura {
            Some(fonte) => img(fonte.clone())
                .size(px(48.))
                .flex_none()
                .rounded(px(8.))
                .object_fit(ObjectFit::Cover)
                .into_any_element(),
            None => icone_do_anexo().into_any_element(),
        };
        let erro = a.erro.is_some();
        Some(
            div()
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(10.))
                .mx(px(20.))
                .mb(px(4.))
                .py(px(9.))
                .pl(px(10.))
                .pr(px(8.))
                .rounded(px(10.))
                .overflow_hidden()
                .bg(rgb(tema::LATERAL))
                .border_1()
                .border_color(rgb(if erro { tema::ERRO_BORDA } else { tema::REALCE }))
                .child(desenho)
                .child(nome_e_peso(nome, sobre))
                .when(quanto.is_none(), |d| {
                    d.child(
                        botao_de_icone(
                            "tirar-o-anexo",
                            icones::FECHAR,
                            28.,
                            if a.imagem {
                                "Tirar a imagem"
                            } else {
                                "Tirar o arquivo"
                            },
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.anexo = None;
                            this.acertar_o_campo(cx);
                            cx.notify();
                        })),
                    )
                })
                .children(quanto.map(|n| {
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom_0()
                        .h(px(3.))
                        .bg(rgb(tema::REALCE))
                        .child(
                            div()
                                .h_full()
                                .w(gpui::relative(n as f32 / 100.))
                                .bg(rgb(tema::ACENTO)),
                        )
                })),
        )
    }

    fn escrever(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let pode = self.pode_enviar(cx);
        let travado = self.lugar.is_none() || self.bloqueada(cx);
        let parado = travado || self.enviando.is_some();
        div()
            .flex()
            .flex_none()
            .items_end()
            .gap(px(4.))
            .mx(px(20.))
            .mt(px(8.))
            .mb(px(16.))
            .p(px(5.))
            .pl(px(6.))
            .rounded(px(14.))
            .bg(rgb(tema::REALCE))
            .border_1()
            .border_color(rgb(tema::REALCE))
            .child(
                botao_de_icone(
                    "anexar",
                    icones::MAIS,
                    36.,
                    "Anexar um arquivo (ou arraste para cá)",
                )
                .mb(px(3.5))
                .when(parado, |d| d.opacity(0.4))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !parado {
                        this.escolher_arquivo(cx);
                    }
                })),
            )
            .child(
                self.teclas_do_menu(div(), cx)
                    .flex_1()
                    .min_w_0()
                    .py(px(10.5))
                    .child(self.campo.clone()),
            )
            .child(
                div()
                    .id("gif")
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(px(36.))
                    .mb(px(3.5))
                    .px(px(10.))
                    .rounded(px(10.))
                    .text_size(px(12.))
                    .font_weight(PRETO)
                    .text_color(rgb(tema::TEXTO_APAGADO))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(tema::BORDA)).text_color(rgb(tema::TEXTO_FORTE)))
                    .when(travado, |d| d.opacity(0.4))
                    .tooltip(dica("Mandar um GIF"))
                    .child("GIF")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let Some(lugar) = this.lugar.filter(|_| !travado) else {
                            return;
                        };
                        let eu = cx.entity();
                        gifs::escolher(&this.comum, window, cx, move |gif, cx| {
                            eu.update(cx, |this, cx| this.mandar_gif(lugar, gif.arquivo, cx));
                        });
                    })),
            )
            .child(
                div()
                    .flex_none()
                    .w(px(1.))
                    .h(px(22.))
                    .mb(px(10.))
                    .bg(rgb(tema::BORDA)),
            )
            .child(
                div()
                    .id("enviar")
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(px(36.))
                    .mb(px(3.5))
                    .rounded(px(10.))
                    .bg(rgb(if pode { tema::BOTAO } else { tema::BORDA }))
                    .when(pode, |d| {
                        d.cursor_pointer().hover(|s| s.bg(rgb(tema::BOTAO_HOVER)))
                    })
                    .tooltip(dica("Enviar"))
                    .child(icone(icones::ENVIAR, 17.).text_color(rgb(if pode {
                        0xffffff
                    } else {
                        tema::TEXTO_APAGADO
                    })))
                    .on_click(cx.listener(|this, _, window, cx| this.enviar(window, cx))),
            )
    }

    fn vazia(&self, cx: &App) -> Option<AnyElement> {
        if let Some(erro) = &self.erro {
            return Some(
                crate::pecas::recado(erro.clone())
                    .mx(px(20.))
                    .my(px(12.))
                    .into_any_element(),
            );
        }
        let texto = match self.lugar {
            None if !self.comum.dados.read(cx).carregou => "Carregando as salas…".to_owned(),
            None => "Escolha uma sala à esquerda.".to_owned(),
            _ if !self.carregou || !self.mensagens.is_empty() => return None,
            Some(Onde::Conversa(_)) => {
                let nome = self.com_quem(cx).unwrap_or_default();
                format!("Ninguém falou nada ainda. Diga oi para {nome}.")
            }
            Some(Onde::Sala(_)) => "Ninguém falou nada aqui ainda.".to_owned(),
        };
        Some(explica(texto).p(px(20.)).into_any_element())
    }
}

fn nova_lista() -> ListState {
    let lista = ListState::new(0, ListAlignment::Top, px(600.));
    lista.set_follow_mode(FollowMode::Tail);
    lista
}

/// A última que veio do servidor. As de número negativo só existem aqui.
fn ultima(mensagens: &[Mensagem]) -> Option<i64> {
    mensagens.iter().rev().map(|m| m.id).find(|id| *id > 0)
}

fn separa_o_dia(ms: i64) -> Div {
    let linha = || div().flex_1().h(px(1.)).bg(rgb(tema::REALCE));
    div()
        .flex()
        .items_center()
        .gap(px(12.))
        .mx(px(20.))
        .mt(px(16.))
        .mb(px(8.))
        .text_size(px(10.5))
        .font_weight(PRETO)
        .text_color(rgb(tema::TEXTO_APAGADO))
        .child(linha())
        .child(tempo::rotulo_do_dia(tempo::dia(ms), tempo::dia(tempo::agora())).to_uppercase())
        .child(linha())
}

/// Cobre a conversa enquanto um arquivo passa por cima dela.
fn solte_para_anexar() -> impl IntoElement {
    div()
        .invisible()
        .absolute()
        .inset(px(6.))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(9.))
        .rounded(px(12.))
        .border_2()
        .border_dashed()
        .border_color(rgb(tema::ACENTO))
        .bg(rgba(TENUE))
        .font_weight(FORTE)
        .text_color(rgb(tema::ACENTO_TEXTO))
        .group_drag_over::<ExternalPaths>("chat", |s| s.visible())
        .child(icone(icones::ANEXO, 22.).text_color(rgb(tema::ACENTO_TEXTO)))
        .child("Solte para anexar")
}

fn lugar_da_imagem(texto: &'static str) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_center()
        .w(px(200.))
        .h(px(120.))
        .rounded(px(8.))
        .bg(rgb(tema::LATERAL))
        .text_size(px(12.5))
        .text_color(rgb(tema::TEXTO_APAGADO))
        .child(texto)
        .into_any_element()
}

fn icone_do_anexo() -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(34.))
        .rounded(px(8.))
        .bg(rgba(TENUE))
        .child(icone(icones::ANEXO, 18.).text_color(rgb(tema::ACENTO_TEXTO)))
}

fn nome_e_peso(nome: String, sobre: String) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .child(
            div()
                .truncate()
                .text_size(px(13.5))
                .font_weight(FORTE)
                .text_color(rgb(tema::TEXTO_FORTE))
                .child(nome),
        )
        .child(explica(sobre).text_size(px(12.5)).truncate())
}

impl Render for Chat {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.com_menu.is_some() && !self.comum.camadas.read(cx).tem_menu() {
            self.com_menu = None;
        }
        self.selecao.redesenhar();
        let eu = cx.entity();
        let nomes: Vec<_> = self.digitando.iter().map(String::as_str).collect();
        let frase = quem_digita(&nomes);
        let bloqueada = self.bloqueada(cx);
        let pode_soltar = self.lugar.is_some() && !bloqueada;
        div()
            .id("chat")
            .group("chat")
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .when(pode_soltar, |d| {
                d.on_drop(cx.listener(|this, arquivos: &ExternalPaths, _, cx| {
                    this.ler_o_arquivo(arquivos.paths().first().cloned(), cx);
                }))
            })
            .on_action(cx.listener(Self::copiar_o_marcado))
            .child(
                self.que_marca(div(), cx)
                    .relative()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .children(self.vazia(cx))
                    .child(
                        list(self.lista.clone(), move |i, _, cx| {
                            eu.update(cx, |this, cx| this.item(i, cx))
                        })
                        .flex_1()
                        .min_h_0(),
                    ),
            )
            .children(frase.map(|frase| {
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(8.))
                    .h(px(20.))
                    .px(px(20.))
                    .child(div().flex().gap(px(3.)).children((0..3).map(|_| {
                        div()
                            .size(px(4.))
                            .rounded_full()
                            .bg(rgb(tema::TEXTO_APAGADO))
                    })))
                    .child(explica(frase).text_size(px(12.5)))
            }))
            .when(bloqueada, |d| {
                d.child(
                    div()
                        .flex_none()
                        .mx(px(20.))
                        .mb(px(8.))
                        .px(px(10.))
                        .py(px(8.))
                        .rounded(px(10.))
                        .bg(rgba(0xe0a2331a))
                        .border_1()
                        .border_color(rgba(0xe0a23352))
                        .text_size(px(12.5))
                        .text_color(rgb(tema::AMBAR))
                        .child(
                            "Vocês não são mais amigos. Só dá para mandar mensagem para amigos.",
                        ),
                )
            })
            .children(self.anexo_pendente(cx))
            .children(self.menu_de_comandos(cx))
            .child(self.escrever(cx))
            .when(pode_soltar, |d| d.child(solte_para_anexar()))
    }
}

#[cfg(feature = "foto")]
impl Chat {
    pub fn de_mentira(&mut self, cx: &mut Context<Self>) {
        let agora = tempo::agora();
        let mensagem = |id: i64, autor: i64, nome: &str, ha: i64, texto: &str| Mensagem {
            id,
            autor_id: Some(autor),
            nome: nome.into(),
            texto: texto.into(),
            criado_em: agora - ha * 60_000,
            ..Default::default()
        };
        self.lugar = self.comum.dados.read(cx).lugar();
        self.carregou = true;
        self.digitando = vec!["Caio".into()];
        let mut arquivo = mensagem(9, 3, "Caio", 3, "");
        arquivo.arquivo = serde_json::from_value(serde_json::json!({
            "url": "x", "nome": "planilha do mês com um nome comprido.xlsx", "bytes": 482_133,
        }))
        .ok();
        let mut turbo = mensagem(4, 1, "Você", 58, "cheguei");
        turbo.turbo = true;
        turbo.id_exibido = Some("TESTE".into());
        let mensagens = vec![
            mensagem(1, 2, "Ana", 1500, "boa noite, alguém vai jogar amanhã?"),
            mensagem(2, 3, "Caio", 1490, "eu vou"),
            mensagem(3, 2, "Ana", 60, "bom dia"),
            turbo,
            mensagem(
                5,
                1,
                "Você",
                57,
                "olha isso aqui: https://exemplo.com.br/um/caminho e me diz o que acha, porque o texto é comprido o bastante para quebrar a linha",
            ),
            mensagem(
                6,
                2,
                "Ana",
                40,
                "lista de compras:\n- pão\n- café\n  - moído\n- leite",
            ),
            arquivo,
        ];
        self.receber(mensagens, &[], cx);
        self.acertar_lives(cx);
        self.acertar_o_campo(cx);
    }
}
