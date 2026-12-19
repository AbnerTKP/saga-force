//! O "Jogando…" e o ausente sozinho: de tempos em tempos olha o computador e conta aos outros.

use crate::{
    ajustes::Ajustes,
    computador::{icone_do_programa, jogo_aberto, parado_ha},
    dados::Dados,
};
use gpui::{Context, Entity, Task, prelude::*};
use nucleo::{
    jogo::{AjustesDoJogo, Jogo, anotar_visto, para_os_outros},
    tempo::agora,
};
use std::{collections::HashSet, time::Duration};

const A_CADA: Duration = Duration::from_secs(15);
/// Cinco minutos sem mexer em nada é estar ausente.
const AUSENTE: Duration = Duration::from_secs(5 * 60);

pub struct Jogando {
    dados: Entity<Dados>,
    /// O jogo aberto, e desde quando.
    pub agora: Option<(Jogo, i64)>,
    /// Os jogos cujo ícone já se tentou mandar nesta vez.
    tentados: HashSet<String>,
    roda: Option<Task<()>>,
}

impl Jogando {
    pub fn novo(dados: Entity<Dados>) -> Self {
        Self {
            dados,
            agora: None,
            tentados: HashSet::new(),
            roda: None,
        }
    }

    /// Começa a olhar, ou olha já: a pessoa acabou de mudar alguma coisa.
    pub fn olhar(&mut self, cx: &mut Context<Self>) {
        self.roda = Some(cx.spawn(async move |this, cx| {
            loop {
                let Ok(ajustes) = this.update(cx, |this, cx| this.ajustes(cx).jogo.clone()) else {
                    return;
                };
                let olha = cx.background_spawn(async move {
                    let jogo = ajustes.mostrar.then(|| jogo_aberto(&ajustes)).flatten();
                    (jogo, parado_ha().is_some_and(|p| p >= AUSENTE))
                });
                let (jogo, longe) = olha.await;
                let seguiu = this.update(cx, |this, cx| {
                    this.dados.update(cx, |d, cx| d.ficou_longe(longe, cx));
                    this.achou(jogo, cx);
                });
                if seguiu.is_err() {
                    return;
                }
                cx.background_executor().timer(A_CADA).await;
            }
        }));
    }

    fn ajustes<'a>(&self, cx: &'a gpui::App) -> &'a Ajustes {
        self.dados.read(cx).ajustes()
    }

    /// Muda o que a pessoa decidiu e confere de novo, sem esperar a volta.
    pub fn mudar(&mut self, muda: impl FnOnce(&mut AjustesDoJogo), cx: &mut Context<Self>) {
        self.dados.update(cx, |d, cx| {
            muda(&mut d.ajustar(cx).jogo);
            cx.notify();
        });
        self.contar(cx);
        if self.roda.is_some() {
            self.olhar(cx);
        }
        cx.notify();
    }

    fn achou(&mut self, jogo: Option<Jogo>, cx: &mut Context<Self>) {
        let antes = self.agora.as_ref().map(|(j, _)| &j.chave);
        if antes == jogo.as_ref().map(|j| &j.chave) {
            // O mesmo de antes continua desde quando abriu.
            if let (Some((velho, _)), Some(novo)) = (&mut self.agora, jogo) {
                *velho = novo;
            }
        } else {
            let quando = agora();
            // O que fechou fica na lista com a hora em que fechou.
            let velho = self.agora.take().map(|(j, _)| j);
            self.agora = jogo.map(|j| (j, quando));
            let novo = self.agora.as_ref().map(|(j, _)| j.clone());
            self.dados.update(cx, |d, cx| {
                for jogo in velho.iter().chain(&novo) {
                    anotar_visto(&mut d.ajustar(cx).jogos_vistos, jogo, quando);
                }
            });
            cx.notify();
        }
        self.contar(cx);
        self.mandar_o_icone(cx);
    }

    /// Põe no sinal de vida o que os outros veem.
    fn contar(&self, cx: &mut Context<Self>) {
        let ajustes = self.ajustes(cx);
        let atividade = self.agora.as_ref().and_then(|(jogo, desde)| {
            let imagem = ajustes.icones_de_jogos.get(&jogo.chave);
            para_os_outros(jogo, *desde, &ajustes.jogo, imagem)
        });
        self.dados
            .update(cx, |d, cx| d.mudar_atividade(atividade, cx));
    }

    /// O ícone de um jogo fora do Steam só existe neste computador: vai para o servidor uma vez.
    fn mandar_o_icone(&mut self, cx: &mut Context<Self>) {
        let Some((jogo, _)) = &self.agora else { return };
        let dados = self.dados.read(cx);
        let ajustes = dados.ajustes();
        let ja = ajustes.icones_de_jogos.contains_key(&jogo.chave);
        let some = !ajustes.jogo.mostrar || ajustes.jogo.escondidos.contains(&jogo.chave);
        if jogo.steam.is_some() || ja || some || !self.tentados.insert(jogo.chave.clone()) {
            return;
        }
        let (jogo, servidor) = (jogo.clone(), dados.servidor.clone());
        cx.spawn(async move |this, cx| {
            let chave = jogo.chave.clone();
            let manda = cx.background_spawn(async move {
                let png = icone_do_programa(&jogo)?;
                servidor.icone_do_jogo(png).ok()
            });
            // Sem ícone, os outros veem o desenho de um controle.
            let Some(nome) = manda.await else { return };
            let _ = this.update(cx, |this, cx| {
                this.dados.update(cx, |d, cx| {
                    d.ajustar(cx).icones_de_jogos.insert(chave, nome);
                });
                this.contar(cx);
                cx.notify();
            });
        })
        .detach();
    }

    #[cfg(feature = "foto")]
    pub fn de_mentira(&mut self, cx: &mut Context<Self>) {
        use nucleo::jogo::Origem;
        let jogo = |chave: &str, nome: &str, steam, origem| Jogo {
            chave: chave.into(),
            nome: nome.into(),
            steam,
            icone: None,
            origem,
        };
        let valheim = jogo("steam:892970", "Valheim", Some(892_970), Origem::Steam);
        let hora = 3_600_000;
        self.dados.update(cx, |d, cx| {
            let ajustes = d.ajustar(cx);
            for (jogo, ha) in [
                (
                    jogo("exe:aoe.exe", "O jogo do Caio", None, Origem::Seu),
                    26 * hora,
                ),
                (
                    jogo("exe:cod.exe", "Call of Duty", None, Origem::Conhecido),
                    3 * hora,
                ),
                (valheim.clone(), 0),
            ] {
                anotar_visto(&mut ajustes.jogos_vistos, &jogo, agora() - ha);
            }
            ajustes.jogo.apontar("aoe.exe", "O jogo do Caio");
            ajustes.jogo.esconder_ou_mostrar("exe:cod.exe");
        });
        self.agora = Some((valheim, agora() - hora - 720_000));
        cx.notify();
    }
}
