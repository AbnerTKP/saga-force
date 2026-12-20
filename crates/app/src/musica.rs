//! O bot de música: os comandos, o que se sabe da fila de cada sala e, quando o servidor diz que a
//! vez é deste app, quem põe a música na call.

use crate::{
    chamada::{Chamada, SalaDaVoz},
    comum::Comum,
    dados::{Aconteceu, Dados},
    icones::{self, icone},
    menu::{Menu, fazer},
    pecas::selo,
    registro::anotar,
    regua::{Mexeu, Regua},
};
use call::{Situacao, Tocador};
use gpui::{
    App, AsyncApp, Context, Div, Entity, Pixels, Point, Subscription, Task, Window, div,
    prelude::*, px, rgb,
};
use musica::{Achada, Buscador, Resto};
use nucleo::{
    musica::{Comando, Noticia, duracao, mais_nova, nome_da_musica, ponto_de_entrada},
    protocolo::{EstadoDaMusica, ItemDaMusica, Mensagem, Permissao},
    tema,
};
use servidor::Servidor;
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const FORA_DA_CALL: &str = "Entre numa sala de voz primeiro: eu toco na call em que você está.";
const SEM_PERMISSAO: &str =
    "Seu cargo não pode pôr música. Peça ao dono do servidor a permissão \"Tocar música\".";
/// O mesmo passo das salas.
const DE_FORA: Duration = Duration::from_secs(4);
/// Quanto a faixa espera na call, depois de achada a música, pela vez que talvez nem venha para este app.
const ESPERA_A_VEZ: Duration = Duration::from_secs(10);
/// Deixa o app entrar na call primeiro, e só então baixa o que o bot usa.
const DEPOIS_DE_ENTRAR: Duration = Duration::from_secs(5);
/// Quantas músicas da fila cabem no menu do bot.
const NO_MENU: usize = 8;
/// Roxo é só do bot: nenhuma pessoa tem, e ele não se confunde com ninguém.
const DO_BOT: tema::Cor = 0x9333ea;

/// A música que este app toca, ou está para tocar.
struct Vez {
    item: ItemDaMusica,
    servidor: Servidor,
    sala: i64,
    de: Duration,
    comecou: bool,
    acabou: bool,
    /// O vídeo que já se adiantou para depois desta.
    depois: Option<String>,
    _prepara: Task<()>,
}

pub struct Musica {
    dados: Entity<Dados>,
    chamada: Entity<Chamada>,
    buscador: Buscador,
    noticias: HashMap<i64, Noticia>,
    vez: Option<Vez>,
    /// As que já comecei: voltar a uma delas, depois de cair, é continuar do ponto.
    ja_comecei: HashSet<String>,
    /// Quantas buscas minhas estão andando.
    procurando: usize,
    _larga: Option<Task<()>>,
    /// O bot se prepara uma vez por abertura, na primeira call em que eu possa tocar.
    _preparo: Option<Task<()>>,
    tem_pasta: bool,
    /// A sala em que estou, quando ela não é do servidor aberto e as notícias das salas não a trazem.
    de_fora: Option<(i64, Task<()>)>,
    _ouve: Vec<Subscription>,
}

impl Musica {
    pub fn nova(
        dados: Entity<Dados>,
        chamada: Entity<Chamada>,
        pasta: Option<&Path>,
        cx: &mut Context<Self>,
    ) -> Self {
        let buscador = Buscador::em(&pasta.map(|p| p.join("musica")).unwrap_or_default());
        if pasta.is_some() {
            let buscador = buscador.clone();
            cx.background_spawn(async move { buscador.limpar() })
                .detach();
        }
        let ouve = vec![
            cx.subscribe(&dados, |this, dados, oque, cx| {
                if let Aconteceu::SoubeDasSalas(agora) = oque {
                    let salas = dados.read(cx).salas.iter().filter(|s| s.de_voz());
                    let filas: Vec<_> = salas.map(|s| (s.id, s.musica.clone())).collect();
                    for (sala, fila) in filas {
                        this.receber(sala, fila, *agora, cx);
                    }
                }
            }),
            cx.observe(&chamada, |this, _, cx| this.conferir(cx)),
        ];
        Self {
            dados,
            chamada,
            buscador,
            noticias: HashMap::new(),
            vez: None,
            ja_comecei: HashSet::new(),
            procurando: 0,
            _larga: None,
            _preparo: None,
            tem_pasta: pasta.is_some(),
            de_fora: None,
            _ouve: ouve,
        }
    }

    /// Quanto falta para o bot poder procurar, na primeira vez deste computador.
    pub fn preparando(&self) -> Option<u8> {
        self.buscador.preparando()
    }

    pub fn encerrar(&self) {
        self.buscador.encerrar();
    }

    /// A fila de uma sala, ou `None` quando ainda não se sabe nada dela.
    pub fn estado<'a>(&'a self, sala: i64, cx: &'a App) -> Option<&'a Option<EstadoDaMusica>> {
        match self.noticias.get(&sala) {
            Some(noticia) => Some(&noticia.estado),
            None => self.dados.read(cx).sala(sala).map(|s| &s.musica),
        }
    }

    pub fn tocando<'a>(&'a self, sala: i64, cx: &'a App) -> Option<&'a ItemDaMusica> {
        Some(&self.estado(sala, cx)?.as_ref()?.tocando)
    }

    fn receber(
        &mut self,
        sala: i64,
        estado: Option<EstadoDaMusica>,
        agora: i64,
        cx: &mut Context<Self>,
    ) {
        let velha = self.noticias.get(&sala);
        // A mesma fila de novo não muda nada, e a conta da posição da velha continua certa.
        if velha.is_some_and(|v| v.agora <= agora && v.estado == estado) {
            return;
        }
        let nova = Noticia {
            estado,
            agora,
            chegou: Instant::now(),
        };
        if mais_nova(velha, &nova) {
            self.noticias.insert(sala, nova);
            self.conferir(cx);
            cx.notify();
        }
    }

    // ---- quem toca ----

    fn servidor_de(&self, sala: &SalaDaVoz, cx: &App) -> Servidor {
        let mut servidor = self.dados.read(cx).servidor.clone();
        servidor.no_servidor(Some(sala.servidor));
        servidor
    }

    fn conferir(&mut self, cx: &mut Context<Self>) {
        let chamada = self.chamada.read(cx);
        let sala = chamada.sala.clone();
        // Numa conexão que pisca, a música segue: calá-la a pararia para a call inteira. Quem cai de vez
        // não toca, e ao voltar a pega no ponto em que ela estiver.
        let situacao = &chamada.estado.situacao;
        let dentro = matches!(situacao, Situacao::Dentro | Situacao::Voltando);
        let tocador = chamada.estado.musica.clone();
        self.perguntar_de_fora(sala.as_ref(), cx);
        if dentro {
            self.preparar_o_bot(cx);
        }
        let eu = self.dados.read(cx).minha_identidade();
        let minha = sala.filter(|_| dentro).and_then(|sala| {
            let noticia = self.noticias.get(&sala.id)?;
            let estado = noticia.estado.as_ref().filter(|e| e.anfitriao == eu)?;
            Some((sala, estado.clone(), noticia.clone()))
        });
        let Some((sala, estado, noticia)) = minha else {
            if self.vez.take().is_some() {
                self.chamada.read(cx).call.parar_musica();
            }
            return;
        };
        let item = &estado.tocando;
        let Some(vez) = self.vez.as_mut().filter(|v| v.item.uid == item.uid) else {
            let servidor = self.servidor_de(&sala, cx);
            return self.comecar(sala.id, servidor, item.clone(), noticia, cx);
        };
        match tocador {
            Tocador::Tocando(uid) if uid == item.uid && !vez.comecou => {
                vez.comecou = true;
                let (servidor, sala, de) = (vez.servidor.clone(), vez.sala, vez.de.as_secs_f64());
                // O relógio da música passa a ser o do som de verdade: a espera do download não
                // conta como música tocada.
                cx.background_spawn(async move {
                    if let Err(erro) = servidor.musica_comecou(sala, &uid, de) {
                        anotar("música", &format!("avisar que começou: {}", erro.texto));
                    }
                })
                .detach();
            }
            Tocador::Acabou { uid, erro } if uid == item.uid => self.acabou(erro, cx),
            _ => {}
        }
        self.adiantar_a_proxima(estado.fila.first(), cx);
    }

    fn comecar(
        &mut self,
        sala: i64,
        servidor: Servidor,
        item: ItemDaMusica,
        noticia: Noticia,
        cx: &mut Context<Self>,
    ) {
        self.chamada.read(cx).call.calar_musica();
        let (buscador, id) = (self.buscador.clone(), item.id.clone());
        let prepara = cx.spawn(async move |this, cx| {
            let pronta = cx.background_spawn(async move { buscador.preparar(&id) });
            let pronta = pronta.await;
            let _ = this.update(cx, |this, cx| match pronta {
                Ok(arquivo) => this.tocar(arquivo, &noticia, cx),
                Err(erro) => {
                    anotar("música", &format!("preparar: {erro:?}"));
                    this.acabou(true, cx);
                }
            });
        });
        self.vez = Some(Vez {
            item,
            servidor,
            sala,
            de: Duration::ZERO,
            comecou: false,
            acabou: false,
            depois: None,
            _prepara: prepara,
        });
    }

    fn tocar(&mut self, arquivo: PathBuf, noticia: &Noticia, cx: &mut Context<Self>) {
        let eu = self.dados.read(cx).minha_conta();
        let Some(vez) = &mut self.vez else { return };
        let item = &vez.item;
        // Quem pediu ouve do começo, porque a espera do download foi dele. Quem assume a vez de
        // outro, ou cai e volta, continua do ponto em que os outros estão.
        let nova = self.ja_comecei.insert(item.uid.clone());
        if !(nova && item.pediu.id == eu) {
            vez.de = ponto_de_entrada(noticia.posicao(Instant::now()), item.duracao);
        }
        let (uid, de) = (item.uid.clone(), vez.de);
        self.chamada.read(cx).call.tocar_musica(arquivo, uid, de);
    }

    /// Conta ao servidor, uma vez só, que a minha música chegou ao fim ou não tocou.
    fn acabou(&mut self, erro: bool, cx: &mut Context<Self>) {
        let Some(vez) = self.vez.as_mut().filter(|v| !v.acabou) else {
            return;
        };
        vez.acabou = true;
        let (servidor, sala, uid) = (vez.servidor.clone(), vez.sala, vez.item.uid.clone());
        cx.spawn(async move |this, cx| {
            let avisa =
                cx.background_spawn(async move { servidor.musica_acabou(sala, &uid, erro) });
            match avisa.await {
                Ok(r) => {
                    let _ = this.update(cx, |this, cx| this.receber(sala, r.musica, r.agora, cx));
                }
                Err(erro) => anotar("música", &format!("avisar que acabou: {}", erro.texto)),
            }
        })
        .detach();
    }

    /// Sem isto, cada troca de música seria um silêncio de segundos.
    fn adiantar_a_proxima(&mut self, proxima: Option<&ItemDaMusica>, cx: &Context<Self>) {
        let (Some(vez), Some(proxima)) = (&mut self.vez, proxima) else {
            return;
        };
        if vez.comecou && vez.depois.as_ref() != Some(&proxima.id) {
            vez.depois = Some(proxima.id.clone());
            let (buscador, id) = (self.buscador.clone(), proxima.id.clone());
            cx.background_spawn(async move {
                if let Err(erro) = buscador.preparar(&id) {
                    anotar("música", &format!("adiantar a próxima: {erro:?}"));
                }
            })
            .detach();
        }
    }

    fn perguntar_de_fora(&mut self, sala: Option<&SalaDaVoz>, cx: &mut Context<Self>) {
        let aberto = self.dados.read(cx).servidor.grupo();
        let Some(sala) = sala.filter(|s| Some(s.servidor) != aberto) else {
            self.de_fora = None;
            return;
        };
        if self.de_fora.as_ref().is_some_and(|f| f.0 == sala.id) {
            return;
        }
        let (id, servidor) = (sala.id, self.servidor_de(sala, cx));
        let pergunta = cx.spawn(async move |this, cx| {
            loop {
                let servidor = servidor.clone();
                let resposta = cx.background_spawn(async move { servidor.musica(id) });
                if let Ok(r) = resposta.await
                    && this
                        .update(cx, |this, cx| this.receber(id, r.musica, r.agora, cx))
                        .is_err()
                {
                    break;
                }
                cx.background_executor().timer(DE_FORA).await;
            }
        });
        self.de_fora = Some((id, pergunta));
    }

    // ---- os comandos ----

    /// Sem isto, a primeira música de cada computador esperaria o bot inteiro baixar.
    fn preparar_o_bot(&mut self, cx: &Context<Self>) {
        let posso = self.dados.read(cx).posso(Permissao::TocarMusica);
        if self._preparo.is_some() || !posso || !self.tem_pasta {
            return;
        }
        let buscador = self.buscador.clone();
        self._preparo = Some(cx.spawn(async move |_, cx| {
            cx.background_executor().timer(DEPOIS_DE_ENTRAR).await;
            cx.background_spawn(async move { buscador.deixar_pronto() })
                .await;
        }));
    }

    /// A faixa entra na call enquanto se procura a música: quem ouve só a recebe um instante depois
    /// de saber dela, e perderia o começo.
    fn adiantar_a_faixa(&mut self, cx: &Context<Self>) {
        self.procurando += 1;
        self.chamada.read(cx).call.preparar_musica();
    }

    /// A busca acabou, e a vez pode não ter vindo para este app.
    fn largar_a_faixa(&mut self, cx: &Context<Self>) {
        self.procurando = self.procurando.saturating_sub(1);
        self._larga = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(ESPERA_A_VEZ).await;
            let _ = this.update(cx, |this, cx| {
                if this.vez.is_none() && this.procurando == 0 {
                    this.chamada.read(cx).call.parar_musica();
                }
            });
        }));
    }

    /// Faz o que se pediu numa sala de texto. A resposta é a mensagem do bot, ou uma frase só para
    /// quem pediu. `andou` conta como vai o resto de uma playlist, que chega depois da resposta.
    pub fn comandar(
        &mut self,
        sala: i64,
        (qual, argumento): (Comando, String),
        andou: impl Fn(Option<String>, &mut App) + 'static,
        cx: &mut Context<Self>,
    ) -> Task<Result<Mensagem, String>> {
        let Some(voz) = self.chamada.read(cx).sala.as_ref().map(|s| s.id) else {
            return Task::ready(Err(FORA_DA_CALL.into()));
        };
        let dados = self.dados.read(cx);
        if qual != Comando::Fila && !dados.posso(Permissao::TocarMusica) {
            return Task::ready(Err(SEM_PERMISSAO.into()));
        }
        // Guardado agora: a busca leva segundos, e dá tempo de trocar de servidor.
        let servidor = dados.servidor.clone();
        // O servidor só pula a música que eu via: dois /pular juntos não pulam duas.
        let vendo = self.tocando(voz, cx).map(|i| i.uid.clone());
        if qual == Comando::Tocar {
            self.adiantar_a_faixa(cx);
        }
        let buscador = self.buscador.clone();
        cx.spawn(async move |this, cx| {
            let pede = servidor.clone();
            let resposta = cx.background_spawn(async move {
                let achada = match qual {
                    Comando::Tocar => {
                        let achada = buscador.achar(&argumento);
                        Some(achada.map_err(|e| {
                            anotar("música", &format!("procurar: {e}"));
                            buscador.explicar(&e)
                        })?)
                    }
                    _ => None,
                };
                let (musica, lista, resto) = match achada {
                    Some(Achada::Uma(musica)) => (Some(musica), None, None),
                    Some(Achada::Lista(lista, resto)) => (None, Some(lista), resto),
                    None => (None, None, None),
                };
                let uid = vendo.as_deref().filter(|_| qual == Comando::Pular);
                let tira = (qual == Comando::Tirar).then_some(argumento.as_str());
                let (musica, lista) = (musica.as_ref(), lista.as_ref());
                let r = pede.comandar_musica(sala, qual.nome(), musica, lista, uid, tira);
                r.map(|r| (r, resto)).map_err(|e| {
                    anotar("música", &format!("pedir ao servidor: {}", e.texto));
                    e.texto
                })
            });
            let resposta = resposta.await;
            if qual == Comando::Tocar {
                let _ = this.update(cx, |this, cx| this.largar_a_faixa(cx));
            }
            let (r, resto) = resposta?;
            if let Some(voz) = r.sala.map(|s| s.id) {
                let _ = this.update(cx, |this, cx| {
                    this.receber(voz, r.musica, r.agora, cx);
                    if let (Some(resto), Some(playlist)) = (resto, r.playlist) {
                        cx.spawn(async move |_, cx| {
                            seguir((voz, playlist), resto, servidor, andou, cx).await;
                        })
                        .detach();
                    }
                });
            }
            Ok(r.mensagem)
        })
    }

    /// `pular` ou `parar`, pelo menu do bot.
    fn agir(&self, sala: i64, acao: &'static str, uid: Option<String>, cx: &Context<Self>) {
        let servidor = self.dados.read(cx).servidor.clone();
        cx.spawn(async move |this, cx| {
            let pede =
                cx.background_spawn(
                    async move { servidor.agir_na_musica(sala, acao, uid.as_deref()) },
                );
            let resposta = pede.await;
            let _ = this.update(cx, |this, cx| match resposta {
                Ok(r) => this.receber(sala, r.musica, r.agora, cx),
                Err(erro) => this.dados.update(cx, |d, cx| d.deu_errado(erro, cx)),
            });
        })
        .detach();
    }
}

/// O resto de uma playlist do Spotify: cada música é uma busca, e elas chegam por quase um minuto.
async fn seguir(
    (sala, playlist): (i64, String),
    mut resto: Resto,
    servidor: Servidor,
    andou: impl Fn(Option<String>, &mut App),
    cx: &mut AsyncApp,
) {
    let conta = |resto: &Resto| {
        let (achadas, de) = (resto.achadas, resto.de);
        Some(format!("Achando as outras no YouTube: {achadas} de {de}…"))
    };
    cx.update(|cx| andou(conta(&resto), cx));
    loop {
        let (servidor, playlist) = (servidor.clone(), playlist.clone());
        let leva = cx.background_spawn(async move {
            let Some(leva) = resto.mais() else {
                return (resto, false);
            };
            let manda = || servidor.acrescentar_na_playlist(sala, &playlist, &leva);
            let continua = leva.is_empty()
                || manda().unwrap_or_else(|_| {
                    // A rede piscou: uma leva perdida não pode acabar com a playlist inteira.
                    std::thread::sleep(Duration::from_millis(1_500));
                    manda().unwrap_or(false)
                });
            (resto, continua)
        });
        let (volta, continua) = leva.await;
        resto = volta;
        if !continua {
            break;
        }
        cx.update(|cx| andou(conta(&resto), cx));
    }
    cx.update(|cx| andou(None, cx));
}

pub fn avatar_do_bot(tamanho: f32) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(tamanho))
        .rounded_full()
        .bg(rgb(DO_BOT))
        .child(icone(icones::NOTA, tamanho * 0.55).text_color(rgb(0xffffff)))
}

pub fn selo_do_bot() -> Div {
    selo("BOT", 0xffffff, (tema::BOTAO << 8) | 0xff)
        .px(px(5.))
        .py(px(1.))
        .rounded(px(4.))
        .text_size(px(10.))
}

impl Comum {
    /// O que se faz com o bot de uma sala: volume, pular, ver a fila e tirar da call.
    pub fn menu_do_bot(&self, sala: i64, onde: Point<Pixels>, window: &mut Window, cx: &mut App) {
        let Some(Some(estado)) = self.musica.read(cx).estado(sala, cx) else {
            return;
        };
        let (agora, uid) = (nome_da_musica(&estado.tocando), estado.tocando.uid.clone());
        let nome = |i: &ItemDaMusica| {
            let quem = format!("{} · {}", duracao(i.duracao), i.pediu.nome);
            (nome_da_musica(i).into(), quem.into())
        };
        let fila: Vec<_> = estado.fila.iter().take(NO_MENU).map(nome).collect();
        let sobra = estado.fila.len().saturating_sub(NO_MENU);
        let dados = self.dados.read(cx);
        let pula = dados.posso(Permissao::TocarMusica);
        let tira = pula || dados.posso(Permissao::Desconectar);
        let volume = dados.ajustes().volume_da_musica;
        let regua = cx.new(|cx| Regua::nova(volume, cx));
        let dados = self.dados.clone();
        cx.subscribe(&regua, move |_, Mexeu(v), cx| {
            dados.update(cx, |d, cx| {
                d.ajustar(cx).volume_da_musica = *v;
                cx.notify();
            });
        })
        .detach();
        let faz = |acao, uid: Option<String>| {
            let musica = self.musica.clone();
            move |_: &mut Window, cx: &mut App| {
                musica.update(cx, |m, cx| m.agir(sala, acao, uid.clone(), cx));
            }
        };
        let menu = Menu::novo(250.)
            .bot(agora)
            .volume(regua)
            .risco()
            .fazer_se(pula, || {
                fazer("Pular esta música", faz("pular", Some(uid))).com(icones::PULAR)
            })
            .fila(fila, sobra)
            .fazer_se(tira, || {
                fazer("Tirar da call", faz("parar", None))
                    .com(icones::DESLIGAR)
                    .de_perigo()
            });
        self.abrir_menu(onde, menu, window, cx);
    }
}

/// Uma fila inventada, para as fotos.
#[cfg(feature = "foto")]
pub fn de_mentira() -> EstadoDaMusica {
    let item = |uid: &str, titulo: &str, duracao: f64, quem: &str| {
        serde_json::json!({
            "uid": uid, "id": "aaaaaaaaaaa", "titulo": titulo, "autor": "Banda de teste",
            "duracao": duracao, "capa": "", "origem": "youtube",
            "pediu": { "id": 2, "nome": quem },
        })
    };
    let estado = serde_json::json!({
        "tocando": item("a", "Uma música com o nome comprido o bastante para não caber no cartão", 187., "Ana"),
        "fila": [item("b", "A segunda", 241., "Caio"), item("c", "A terceira", 3_725., "Você")],
        "comecouEm": nucleo::tempo::agora() - 63_000,
        "anfitriao": "u2",
    });
    serde_json::from_value(estado).expect("a fila de mentira está certa")
}
