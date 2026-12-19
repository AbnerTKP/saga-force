//! A caixa dos sons que se soltam na call.

use crate::{
    campo::Campo,
    comum::Comum,
    dialogos::miolo,
    icones::{self, NaCorDoTexto, icone},
    pecas::{FORTE, Tom, botao, caixa, dica, explica, recado},
};
use gpui::{
    AnyElement, App, Context, Entity, SharedString, Subscription, Window, div, prelude::*, px, rgb,
};
use nucleo::{permissoes::pode_mexer_nos_sons, protocolo::Som, tema};
use servidor::Erro;

/// O servidor recusa acima disto.
const TETO: u64 = 2 * 1024 * 1024;

struct Soundboard {
    comum: Comum,
    /// `None` enquanto a lista não chega.
    sons: Option<Vec<Som>>,
    nome: Entity<Campo>,
    ocupado: bool,
    erro: Option<String>,
    _ouve: Subscription,
}

/// Que tipo de arquivo mandar, pelo fim do nome.
fn tipo_do_som(nome: &str) -> Option<&'static str> {
    Some(match nome.rsplit_once('.')?.1.to_lowercase().as_str() {
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "m4a" => "audio/mp4",
        "flac" => "audio/flac",
        _ => return None,
    })
}

impl Comum {
    pub fn abrir_soundboard(&self, window: &mut Window, cx: &mut App) {
        let vista = cx.new(|cx| Soundboard::novo(self.clone(), window, cx));
        self.abrir_caixa(vista, window, cx);
    }
}

#[cfg(feature = "foto")]
pub fn de_mentira(comum: &Comum, window: &mut Window, cx: &mut App) {
    let vista = cx.new(|cx| {
        let mut s = Soundboard::novo(comum.clone(), window, cx);
        let nomes = ["buzina", "risada", "grilo", "e agora?", "tambores"];
        let som = |(id, nome): (usize, &&str)| Som {
            id: id as i64,
            nome: (*nome).into(),
            arquivo: format!("{nome}.ogg"),
            ..Default::default()
        };
        s.sons = Some(nomes.iter().enumerate().map(som).collect());
        s
    });
    comum
        .chamada
        .update(cx, |c, _| c.som = Some("risada.ogg".into()));
    comum.abrir_caixa(vista, window, cx);
}

impl Soundboard {
    fn novo(comum: Comum, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let este = Self {
            nome: cx.new(|cx| Campo::novo("Nome do som", cx).ate(40)),
            _ouve: cx.observe(&comum.chamada, |_, _, cx| cx.notify()),
            comum,
            sons: None,
            ocupado: false,
            erro: None,
        };
        este.buscar(window, cx);
        este
    }

    fn buscar(&self, window: &Window, cx: &mut Context<Self>) {
        let chegou = |this: &mut Self,
                      resposta: Result<Vec<Som>, Erro>,
                      _: &mut _,
                      cx: &mut Context<Self>| {
            match resposta {
                Ok(sons) => this.sons = Some(sons),
                // Uma lista já na tela vale mais do que nenhuma.
                Err(erro) if this.sons.is_none() => this.erro = Some(erro.to_string()),
                Err(_) => {}
            }
            cx.notify();
        };
        let comum = self.comum.clone();
        comum.perguntar(|s| s.sons(), chegou, window, cx);
    }

    /// Faz uma mudança e busca a lista de novo.
    fn mexer<T: Send + 'static>(
        &mut self,
        pedido: impl FnOnce(servidor::Servidor) -> Result<T, Erro> + Send + 'static,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.ocupado = true;
        self.erro = None;
        self.comum.clone().perguntar(
            pedido,
            |this: &mut Self, resposta, window, cx| {
                this.ocupado = false;
                match resposta {
                    Ok(_) => {
                        this.nome.update(cx, |c, cx| c.por("", cx));
                        this.buscar(window, cx);
                    }
                    Err(erro) => this.erro = Some(erro.to_string()),
                }
                cx.notify();
            },
            window,
            cx,
        );
        cx.notify();
    }

    fn escolher(&self, window: &Window, cx: &mut Context<Self>) {
        let escolha = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Escolher arquivo".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(mut caminhos))) = escolha.await else {
                return;
            };
            let Some(caminho) = caminhos.pop() else {
                return;
            };
            let _ = this.update_in(cx, |this, window, cx| {
                let arquivo = caminho.file_name().unwrap_or_default().to_string_lossy();
                let Some(tipo) = tipo_do_som(&arquivo) else {
                    this.erro = Some("Só MP3, WAV, OGG, M4A ou FLAC.".into());
                    return cx.notify();
                };
                if std::fs::metadata(&caminho).is_ok_and(|m| m.len() > TETO) {
                    this.erro = Some("O som passa de 2 MB.".into());
                    return cx.notify();
                }
                let dado = this.nome.read(cx).texto().trim().to_owned();
                let nome = if dado.is_empty() {
                    let sem_fim = caminho.file_stem().unwrap_or_default();
                    sem_fim.to_string_lossy().chars().take(40).collect()
                } else {
                    dado
                };
                let pedido = move |s: servidor::Servidor| {
                    let bytes = std::fs::read(&caminho).map_err(|e| Erro {
                        codigo: None,
                        texto: format!("Não consegui ler o arquivo: {e}"),
                    })?;
                    s.subir_som(&nome, tipo, bytes)
                };
                this.mexer(pedido, window, cx);
            });
        })
        .detach();
    }

    fn som(&self, som: &Som, posso: bool, cx: &Context<Self>) -> AnyElement {
        let chamada = self.comum.chamada.read(cx);
        let na_sala = chamada.dentro();
        let este = chamada.som.as_deref() == Some(&som.arquivo);
        let acabou = chamada.sons_que_faltam(self.souberserk(cx)) == Some(0);
        let livre = na_sala && (este || (chamada.som.is_none() && !acabou));
        let diz = if !na_sala {
            "Entre numa sala primeiro".into()
        } else if este {
            format!("Parar {}", som.nome)
        } else if chamada.som.is_some() {
            "Espere o som que está tocando, ou pare ele".into()
        } else if acabou {
            "Acabaram os sons desta entrada na sala — sem limite é do Berserk".into()
        } else {
            format!("Tocar {}", som.nome)
        };
        let (fundo, sobre) = if este {
            (tema::BOTAO, tema::BOTAO_HOVER)
        } else {
            (tema::REALCE, tema::BORDA)
        };
        let (id, arquivo) = (som.id, som.arquivo.clone());
        div()
            .flex()
            .rounded(px(6.))
            .overflow_hidden()
            .bg(rgb(fundo))
            .child(
                div()
                    .id(("som", id as usize))
                    .flex()
                    .items_center()
                    .gap(px(7.))
                    .max_w(px(180.))
                    .px(px(12.))
                    .py(px(9.))
                    .text_size(px(14.))
                    .font_weight(FORTE)
                    .text_color(rgb(if este { 0xffffff } else { tema::TEXTO }))
                    .tooltip(dica(diz))
                    .child(NaCorDoTexto(
                        if este {
                            icones::PARAR
                        } else {
                            icones::ALTO_FALANTE
                        },
                        16.,
                    ))
                    .child(div().min_w_0().truncate().child(som.nome.clone()))
                    .map(|d| {
                        if !livre {
                            return d.opacity(0.5);
                        }
                        d.cursor_pointer()
                            .tab_index(0)
                            .hover(move |s| s.bg(rgb(sobre)))
                            .focus_visible(move |s| s.bg(rgb(sobre)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.comum.soltar_som(&arquivo, cx);
                            }))
                    }),
            )
            .when(posso, |d| {
                let quem = som.por_quem.as_deref().unwrap_or("?");
                d.child(
                    div()
                        .id(("apagar-som", id as usize))
                        .flex()
                        .items_center()
                        .px(px(8.))
                        .border_l_1()
                        .border_color(rgb(tema::CAIXA))
                        .cursor_pointer()
                        .tooltip(dica(format!("Apagar (subido por {quem})")))
                        .hover(|s| s.bg(rgb(tema::ERRO_FUNDO)))
                        .child(icone(icones::FECHAR, 12.).text_color(rgb(tema::TEXTO_APAGADO)))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if !this.ocupado {
                                this.mexer(move |s| s.apagar_som(id), window, cx);
                            }
                        })),
                )
            })
            .into_any_element()
    }

    fn souberserk(&self, cx: &App) -> bool {
        self.comum.dados.read(cx).sessao.eu.turbo
    }
}

impl Render for Soundboard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dados = self.comum.dados.read(cx);
        let posso = pode_mexer_nos_sons(dados.eu(), &dados.grupo.cargos);
        let chamada = self.comum.chamada.read(cx);
        let na_sala = chamada.dentro();
        let faltam = chamada
            .sons_que_faltam(self.souberserk(cx))
            .filter(|_| na_sala);
        let diz = match &self.sons {
            None if self.erro.is_none() => Some("Carregando…"),
            Some(sons) if sons.is_empty() && posso => {
                Some("Nenhum som ainda. Suba o primeiro aí embaixo.")
            }
            Some(sons) if sons.is_empty() => Some("Nenhum som ainda. Peça a quem pode subir."),
            _ => None,
        };
        let sons = self.sons.iter().flatten();
        let sons: Vec<_> = sons.map(|s| self.som(s, posso, cx)).collect();
        let comum = self.comum.clone();
        caixa("Soundboard", 560., move |_, window, cx| {
            comum.fechar(window, cx);
        })
        .child(
            miolo()
                .id("sons")
                .overflow_y_scroll()
                .children(self.erro.clone().map(recado))
                .when(!na_sala, |d| {
                    d.child(explica(
                        "Entre numa sala para os outros ouvirem o que você tocar.",
                    ))
                })
                .children(diz.map(explica))
                .when(!sons.is_empty(), |d| {
                    d.child(div().flex().flex_wrap().gap(px(8.)).children(sons))
                })
                .children(faltam.map(|faltam| {
                    let quantos = match faltam {
                        0 => "Acabaram os sons desta entrada na sala.".into(),
                        1 => "Falta 1 som nesta entrada na sala.".into(),
                        n => format!("Faltam {n} sons nesta entrada na sala."),
                    };
                    explica(format!("{quantos} Soltar à vontade é do Berserk."))
                }))
                .when(posso, |d| {
                    d.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .pt(px(16.))
                            .border_t_1()
                            .border_color(rgb(tema::BORDA))
                            .child(
                                div()
                                    .text_size(px(14.))
                                    .font_weight(FORTE)
                                    .text_color(rgb(tema::TEXTO_FORTE))
                                    .child("Subir um som"),
                            )
                            .child(explica(
                                "Até 2 MB. MP3, WAV, OGG, M4A ou FLAC. Sem nome, uso o do arquivo.",
                            ))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(div().flex_1().min_w_0().child(self.nome.clone()))
                                    .child(
                                        botao(
                                            "escolher-som",
                                            Tom::Comum,
                                            None,
                                            SharedString::from(if self.ocupado {
                                                "Enviando…"
                                            } else {
                                                "Escolher arquivo"
                                            }),
                                        )
                                        .when(self.ocupado, |d| d.opacity(0.5))
                                        .on_click(
                                            cx.listener(|this, _, window, cx| {
                                                if !this.ocupado {
                                                    this.escolher(window, cx);
                                                }
                                            }),
                                        ),
                                    ),
                            ),
                    )
                }),
        )
    }
}

#[cfg(test)]
mod testes {
    use super::tipo_do_som;

    #[test]
    fn so_sobe_o_que_o_servidor_toca() {
        assert_eq!(tipo_do_som("Buzina.MP3"), Some("audio/mpeg"));
        assert_eq!(tipo_do_som("a.b.m4a"), Some("audio/mp4"));
        assert_eq!(tipo_do_som("foto.png"), None);
        assert_eq!(tipo_do_som("mp3"), None);
    }
}
