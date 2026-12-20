//! O que chegou pelo botão "Relatar", na administração: só o dono da Saga lê, e é ele quem decide o que
//! entra.

use crate::{
    comum::Comum,
    config::folha::{
        apertar, da_lista, lado_a_lado, lista_e_detalhe, miudo, segmento, segmentos, vazio,
    },
    dados::Tipo,
    icones::{self, icone},
    pecas::{FORTE, NEGRITO, Tom, avatar, explica, recado, rotulo, selo},
    saga::{folha_do_registro, numero, sem_quadro},
};
use gpui::{
    ClipboardItem, Context, Div, SharedString, Stateful, Task, Window, div, prelude::*, px, rgb,
};
use nucleo::{
    protocolo::{EstadoDoRelato, RelatoDaSaga},
    tema, tempo,
};
use std::time::Duration;

/// De quanto em quanto tempo se pergunta se chegou outro.
const VOLTA: Duration = Duration::from_secs(10);

const DECISOES: [(EstadoDoRelato, &str, &str); 4] = [
    (EstadoDoRelato::Novo, "Novo", "NOVOS"),
    (EstadoDoRelato::Aceito, "Aceito", "ACEITOS"),
    (EstadoDoRelato::Feito, "Feito", "FEITOS"),
    (EstadoDoRelato::Recusado, "Recusado", "RECUSADOS"),
];

pub struct Relatos {
    comum: Comum,
    todos: Option<Vec<RelatoDaSaga>>,
    escolhido: Option<i64>,
    /// O registro de erros do escolhido, depois de pedido. `None` dentro é enquanto ele vem.
    registro: Option<Option<SharedString>>,
    /// Quantas decisões já tomei. Uma lista pedida antes da última a desfaria na tela.
    decisoes: usize,
    ocupado: bool,
    erro: Option<String>,
    _de_novo: Task<()>,
}

impl Relatos {
    pub fn novos(comum: Comum, window: &Window, cx: &mut Context<Self>) -> Self {
        let de_novo = cx.spawn_in(window, async move |this, cx| {
            while this
                .update_in(cx, |this, window, cx| this.ler(window, cx))
                .is_ok()
            {
                cx.background_executor().timer(VOLTA).await;
            }
        });
        Self {
            comum,
            todos: None,
            escolhido: None,
            registro: None,
            decisoes: 0,
            ocupado: false,
            erro: None,
            _de_novo: de_novo,
        }
    }

    /// Quantos ainda esperam uma decisão.
    pub fn por_decidir(&self) -> usize {
        let todos = self.todos.iter().flatten();
        todos.filter(|r| r.estado == EstadoDoRelato::Novo).count()
    }

    fn ler(&self, window: &Window, cx: &mut Context<Self>) {
        let decisoes = self.decisoes;
        self.comum.perguntar(
            |s| s.relatos_da_saga(),
            move |this: &mut Self, resposta, _, cx| {
                match resposta {
                    Ok(_) if this.decisoes != decisoes => return,
                    Ok(todos) => {
                        this.erro = None;
                        this.escolhido = this.escolhido.or_else(|| todos.first().map(|r| r.id));
                        this.todos = Some(todos);
                    }
                    Err(erro) => this.erro = Some(erro.texto),
                }
                cx.notify();
            },
            window,
            cx,
        );
    }

    fn escolher(&mut self, id: i64, cx: &mut Context<Self>) {
        if self.escolhido != Some(id) {
            self.escolhido = Some(id);
            self.registro = None;
            cx.notify();
        }
    }

    fn decidir(
        &mut self,
        id: i64,
        estado: EstadoDoRelato,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if self.ocupado {
            return;
        }
        self.ocupado = true;
        self.decisoes += 1;
        self.comum.perguntar(
            move |s| s.decidir_relato(id, estado),
            |this: &mut Self, resposta, _, cx| {
                this.ocupado = false;
                this.decisoes += 1;
                match resposta {
                    Ok(novo) => {
                        this.erro = None;
                        let mut todos = this.todos.iter_mut().flatten();
                        if let Some(r) = todos.find(|r| r.id == novo.id) {
                            *r = novo;
                        }
                    }
                    Err(erro) => this.erro = Some(erro.texto),
                }
                cx.notify();
            },
            window,
            cx,
        );
        cx.notify();
    }

    fn abrir_registro(&mut self, id: i64, window: &Window, cx: &mut Context<Self>) {
        self.registro = Some(None);
        self.comum.perguntar(
            move |s| s.registro_do_relato(id),
            move |this: &mut Self, resposta, _, cx| {
                // Quem já abriu outro relato não vê o registro deste nele.
                if this.escolhido != Some(id) {
                    return;
                }
                this.registro = match resposta {
                    Ok(texto) => Some(Some(texto.into())),
                    Err(erro) => {
                        this.erro = Some(erro.texto);
                        None
                    }
                };
                cx.notify();
            },
            window,
            cx,
        );
        cx.notify();
    }

    // ---- a lista ----

    fn lista(&self, cx: &Context<Self>) -> Div {
        let todos = self.todos.as_deref().unwrap_or_default();
        let grupos = DECISOES.iter().filter_map(|(estado, _, titulo)| {
            let daqui: Vec<_> = todos
                .iter()
                .filter(|r| r.estado == *estado)
                .map(|r| self.na_lista(r, cx))
                .collect();
            (!daqui.is_empty()).then(|| {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(rotulo(format!("{titulo} · {}", daqui.len())).mb(px(4.)))
                    .children(daqui)
            })
        });
        div().flex().flex_col().gap(px(16.)).children(grupos)
    }

    fn na_lista(&self, r: &RelatoDaSaga, cx: &Context<Self>) -> Stateful<Div> {
        let id = r.id;
        let comeco = r.texto.lines().next().unwrap_or_default().to_owned();
        let quando = tempo::faz_quanto(r.criado_em, tempo::agora());
        let (desenho, cor) = do_tipo(r);
        da_lista(("relato", id as u64), self.escolhido == Some(id))
            .py(px(6.))
            .child(icone(desenho, 18.).text_color(rgb(cor)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().child(comeco))
                    .child(
                        explica(format!("{} · {quando}", de_quem(r)))
                            .truncate()
                            .text_size(px(12.)),
                    ),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.escolher(id, cx)))
    }

    // ---- o relato ----

    fn detalhe(&self, cx: &Context<Self>) -> Div {
        let mut todos = self.todos.iter().flatten();
        let Some(r) = todos.find(|r| Some(r.id) == self.escolhido) else {
            return vazio("Escolha um relato na lista.");
        };
        let foto = r.quem.as_ref().and_then(|q| q.foto.as_deref());
        let (_, cor) = do_tipo(r);
        let tipo = if r.e_ideia() { "IDEIA" } else { "ERRO" };
        let topo = div()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(avatar(sem_quadro(&de_quem(r), foto), 44., cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(16.))
                            .font_weight(NEGRITO)
                            .text_color(rgb(tema::TEXTO_FORTE))
                            .child(de_quem(r)),
                    )
                    .child(explica(format!(
                        "{} às {}",
                        tempo::por_extenso(r.criado_em),
                        tempo::hora(r.criado_em)
                    ))),
            )
            .child(selo(tipo, cor, cor << 8 | 0x29));
        let onde = [
            ("Versão", &r.contexto.versao),
            ("Sistema", &r.contexto.sistema),
            ("Servidor", &r.contexto.servidor),
            ("Onde estava", &r.contexto.tela),
        ];
        let onde = onde.map(|(nome, valor)| {
            let valor = valor.clone().filter(|v| !v.is_empty());
            numero(nome, valor.unwrap_or_else(|| "—".into()), String::new())
        });
        div()
            .flex()
            .flex_col()
            .gap(px(20.))
            .child(topo)
            .child(
                div()
                    .p(px(14.))
                    .rounded(px(10.))
                    .bg(rgb(tema::LATERAL))
                    .text_size(px(14.))
                    .line_height(px(21.))
                    .child(r.texto.clone()),
            )
            .child(self.decisao(r, cx))
            .child(div().flex().flex_wrap().gap(px(8.)).children(onde))
            .when(r.tem_registro, |d| d.child(self.registro(r.id, cx)))
    }

    fn decisao(&self, r: &RelatoDaSaga, cx: &Context<Self>) -> Div {
        let id = r.id;
        let escolhas = DECISOES.map(|(estado, nome, _)| {
            let decide = cx.listener(move |this: &mut Self, _, window, cx| {
                this.decidir(id, estado, window, cx);
            });
            segmento(nome, nome, r.estado == estado, decide)
        });
        let quando = r.decidido_em.map(|q| {
            let quando = tempo::faz_quanto(q, tempo::agora());
            format!(" Decidido {quando}.")
        });
        div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(8.))
            .child(segmentos("decisao").children(escolhas))
            .child(explica(format!(
                "Só você vê isto: quem mandou não é avisado da decisão.{}",
                quando.unwrap_or_default()
            )))
    }

    fn registro(&self, id: i64, cx: &Context<Self>) -> Div {
        let titulo = div()
            .font_weight(FORTE)
            .text_size(px(14.))
            .text_color(rgb(tema::TEXTO_FORTE))
            .child("Registro de erros");
        let Some(texto) = &self.registro else {
            return lado_a_lado(titulo).child(miudo(apertar(
                "ver-registro",
                Tom::Comum,
                "Ver",
                true,
                cx.listener(move |this: &mut Self, _, window, cx| {
                    this.abrir_registro(id, window, cx);
                }),
            )));
        };
        let (comum, copia) = (self.comum.clone(), texto.clone().unwrap_or_default());
        let copiar = miudo(apertar(
            "copiar-registro",
            Tom::Comum,
            "Copiar tudo",
            texto.is_some(),
            move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(copia.to_string()));
                comum.recado(Tipo::Sucesso, "Registro copiado.", cx);
            },
        ));
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(lado_a_lado(titulo).child(copiar))
            .child(folha_do_registro(texto.as_deref(), "Veio vazio."))
    }
}

fn do_tipo(r: &RelatoDaSaga) -> (&'static str, tema::Cor) {
    if r.e_ideia() {
        (icones::LAMPADA, tema::AMBAR)
    } else {
        (icones::ALERTA, tema::ERRO_TEXTO)
    }
}

/// Relata até quem não conseguiu entrar, e a conta pode ter sido apagada depois.
fn de_quem(r: &RelatoDaSaga) -> String {
    let quem = r.quem.as_ref().map(|q| q.apelido.clone());
    quem.unwrap_or_else(|| "Alguém sem conta".into())
}

impl Render for Relatos {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let erro = self.erro.clone();
        let erro = erro.map(|erro| recado(format!("Não deu certo agora. {erro}")).mb(px(16.)));
        div().children(erro).map(|d| match self.todos.as_deref() {
            None if self.erro.is_some() => d,
            None => d.child(vazio("Carregando…")),
            Some([]) => d.child(vazio(
                "Ninguém relatou nada ainda. O que chegar pelo botão Relatar aparece aqui.",
            )),
            Some(_) => d.child(lista_e_detalhe(300., self.lista(cx), self.detalhe(cx))),
        })
    }
}
