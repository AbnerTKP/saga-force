//! Cada pedido que o app faz, pelo nome do que ele quer.

use crate::{Erro, Servidor};
use nucleo::{
    musica::{ListaAchada, MusicaAchada},
    protocolo::*,
    salas::{Leituras, Posicao, para_parametro},
};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

/// Uma coisa a fazer com alguém. O que ela leva junto vai no corpo.
#[derive(Debug, Clone, PartialEq)]
pub enum Acao {
    Mutar,
    Desconectar,
    Castigo { minutos: i64 },
    TirarCastigo,
    Expulsar,
    Banir,
    Desbanir,
    Cargo(i64),
    Mover { sala: i64 },
    IdExibido(String),
}

/// Quem chamar para ser amigo: pelo apelido digitado ou por alguém que já está na tela.
#[derive(Debug, Clone, PartialEq)]
pub enum Quem {
    Apelido(String),
    Conta(i64),
}

/// Foto ou capa, minha ou do servidor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Imagem {
    MinhaFoto,
    MeuBanner,
    FotoDoServidor,
    BannerDoServidor,
}

impl Imagem {
    fn rota(self) -> &'static str {
        match self {
            Self::MinhaFoto => "/eu/foto",
            Self::MeuBanner => "/eu/banner",
            Self::FotoDoServidor => "/servidor/foto",
            Self::BannerDoServidor => "/servidor/banner",
        }
    }

    fn onde(self) -> &'static str {
        match self {
            Self::MinhaFoto => "usuario.foto",
            Self::MeuBanner => "usuario.banner",
            Self::FotoDoServidor => "servidor.foto",
            Self::BannerDoServidor => "servidor.banner",
        }
    }

    fn enquadrar(self) -> (&'static str, &'static str) {
        match self {
            Self::MinhaFoto => ("/eu/enquadramento", "foto"),
            Self::MeuBanner => ("/eu/enquadramento", "banner"),
            Self::FotoDoServidor => ("/servidor/enquadramento", "foto"),
            Self::BannerDoServidor => ("/servidor/enquadramento", "banner"),
        }
    }
}

/// Uma música como o servidor quer receber.
fn json_da_musica(m: &MusicaAchada) -> Value {
    json!({ "id": m.id, "titulo": m.titulo, "autor": m.autor,
            "duracao": m.duracao, "origem": m.origem })
}

fn onde(lugar: Onde) -> Value {
    let (campo, id) = lugar.campo();
    json!({ campo: id })
}

fn com(mut a: Value, b: Value) -> Value {
    if let (Value::Object(a), Value::Object(b)) = (&mut a, b) {
        a.extend(b);
    }
    a
}

/// Conta e sessão.
impl Servidor {
    /// Entra na conta e já guarda a sessão para os próximos pedidos.
    pub fn entrar(&mut self, apelido: &str, senha: &str) -> Result<Sessao, Erro> {
        self.abrir_sessao("/entrar", json!({ "apelido": apelido, "senha": senha }))
    }

    pub fn cadastrar(
        &mut self,
        apelido: &str,
        senha: &str,
        repetida: &str,
        email: Option<&str>,
    ) -> Result<Sessao, Erro> {
        self.abrir_sessao(
            "/cadastrar",
            json!({ "apelido": apelido, "senha": senha, "senhaRepetida": repetida, "email": email }),
        )
    }

    /// Com o código que veio do dono ou do e-mail.
    pub fn recuperar(
        &mut self,
        apelido: &str,
        codigo: &str,
        senha: &str,
        repetida: &str,
    ) -> Result<Sessao, Erro> {
        self.abrir_sessao(
            "/recuperar",
            json!({ "apelido": apelido, "codigo": codigo, "senha": senha, "senhaRepetida": repetida }),
        )
    }

    fn abrir_sessao(&mut self, rota: &str, corpo: Value) -> Result<Sessao, Erro> {
        let sessao: Sessao = self.enviar(rota, corpo)?;
        self.sessao.clone_from(&sessao.token);
        self.no_servidor(sessao.servidor.as_ref().map(|s| s.id));
        Ok(sessao)
    }

    pub fn esqueci_a_senha(&self, conta: &str) -> Result<(), Erro> {
        self.mandar("/esqueci", json!({ "conta": conta }))
    }

    /// Se o servidor sabe mandar e-mail. Sem resposta, vale que não.
    pub fn manda_email(&self) -> bool {
        self.ler::<Value>("/health")
            .is_ok_and(|v| v["email"] == true)
    }

    /// Uma ida e volta vazia, para medir a demora.
    pub fn respira(&self) -> bool {
        self.ler::<Value>("/health").is_ok()
    }

    pub fn eu(&self) -> Result<Sessao, Erro> {
        self.ler("/eu")
    }

    pub fn sair(&self) -> Result<(), Erro> {
        self.mandar("/sair", json!({}))
    }

    pub fn trocar_senha(&self, atual: &str, nova: &str, repetida: &str) -> Result<i64, Erro> {
        self.campo(
            "/eu/senha",
            json!({ "senhaAtual": atual, "senha": nova, "senhaRepetida": repetida }),
            "encerradas",
        )
    }

    pub fn mudar_meu_nome(&self, nome: &str) -> Result<Membro, Erro> {
        self.remendar("/eu", json!({ "nome": nome }), "eu")
    }

    pub fn pedir_codigo_do_email(&self, email: &str) -> Result<(), Erro> {
        self.mandar("/eu/email", json!({ "email": email }))
    }

    pub fn confirmar_email(&self, codigo: &str) -> Result<EstadoDoEmail, Erro> {
        self.enviar("/eu/email/confirmar", json!({ "codigo": codigo }))
    }

    pub fn desistir_do_email(&self) -> Result<EstadoDoEmail, Erro> {
        self.enviar("/eu/email/desistir", json!({}))
    }

    /// Diz que estou aqui. `atividade`: `None` não fala dela; `Some(None)` diz que não jogo nada.
    pub fn presenca(
        &self,
        status: Option<&str>,
        atividade: Option<Option<&Atividade>>,
    ) -> Result<String, Erro> {
        let mut corpo = json!({});
        if let Some(status) = status {
            corpo["status"] = status.into();
        }
        if let Some(atividade) = atividade {
            corpo["atividade"] = serde_json::to_value(atividade).unwrap_or_default();
        }
        self.campo("/eu/presenca", corpo, "status")
    }

    /// Se algum moderador me mandou para outra sala.
    pub fn movimento(&self) -> Result<Option<Movimento>, Erro> {
        self.campo("/eu/movimento", json!({}), "movimento")
    }

    pub fn relatar(&self, corpo: Value) -> Result<(), Erro> {
        self.mandar("/relatos", corpo)
    }

    /// O código do Pix do cartão "ajude a manter a Saga no ar".
    pub fn pix(&self) -> Result<Option<String>, Erro> {
        self.ler_campo("/pix", "codigo")
    }
}

/// Servidores, salas, cargos e gente.
impl Servidor {
    pub fn dados_do_servidor(&self) -> Result<DadosDoServidor, Erro> {
        self.ler("/servidor")
    }

    pub fn criar_servidor(&self, nome: &str) -> Result<nucleo::protocolo::Servidor, Erro> {
        self.campo("/servidores/criar", json!({ "nome": nome }), "servidor")
    }

    pub fn entrar_com_convite(&self, codigo: &str) -> Result<nucleo::protocolo::Servidor, Erro> {
        self.campo(
            "/servidores/entrar",
            json!({ "codigo": codigo }),
            "servidor",
        )
    }

    pub fn sair_do_servidor(&self) -> Result<(), Erro> {
        self.mandar("/servidores/sair", json!({}))
    }

    pub fn renomear_servidor(&self, nome: &str) -> Result<nucleo::protocolo::Servidor, Erro> {
        self.remendar("/servidor", json!({ "nome": nome }), "servidor")
    }

    pub fn criar_convite(&self, max_usos: Option<i64>) -> Result<Convite, Erro> {
        self.campo(
            "/servidores/convite",
            json!({ "maxUsos": max_usos }),
            "convite",
        )
    }

    pub fn convites(&self) -> Result<Vec<Convite>, Erro> {
        self.ler_campo("/servidores/convites", "convites")
    }

    /// As salas e quem está nelas, e as minhas conversas, que vêm na mesma viagem.
    pub fn salas(&self, lidas: &Leituras, lidas_de_conversa: &Leituras) -> Result<Salas, Erro> {
        self.ler(&rota_com(
            "/rooms",
            &[
                ("lidas", &para_parametro(lidas)),
                ("lidasConversas", &para_parametro(lidas_de_conversa)),
            ],
        ))
    }

    pub fn cracha(&self, sala: i64) -> Result<Cracha, Erro> {
        self.enviar("/token", json!({ "sala": sala }))
    }

    pub fn criar_sala(&self, nome: &str, de_voz: bool) -> Result<Sala, Erro> {
        let tipo = if de_voz { "voz" } else { "texto" };
        self.campo(
            "/salas/criar",
            json!({ "nome": nome, "tipo": tipo }),
            "sala",
        )
    }

    pub fn renomear_sala(&self, id: i64, nome: &str) -> Result<(), Erro> {
        self.mandar("/salas/renomear", json!({ "id": id, "nome": nome }))
    }

    /// Quem pode ver a sala: todo mundo, ou só estes cargos.
    pub fn trancar_sala(&self, id: i64, privada: bool, cargos: &[i64]) -> Result<(), Erro> {
        self.mandar(
            "/salas/editar",
            json!({ "id": id, "privada": privada, "cargos": cargos }),
        )
    }

    pub fn apagar_sala(&self, id: i64) -> Result<(), Erro> {
        self.mandar("/salas/apagar", json!({ "id": id }))
    }

    pub fn ordenar_salas(&self, ordem: &[Posicao]) -> Result<(), Erro> {
        let salas: Vec<Value> = ordem
            .iter()
            .map(|(id, categoria)| json!({ "id": id, "categoriaId": categoria }))
            .collect();
        self.mandar("/salas/ordem", json!({ "salas": salas }))
    }

    pub fn criar_categoria(&self, nome: &str) -> Result<Categoria, Erro> {
        self.campo("/categorias/criar", json!({ "nome": nome }), "categoria")
    }

    pub fn renomear_categoria(&self, id: i64, nome: &str) -> Result<(), Erro> {
        self.mandar("/categorias/renomear", json!({ "id": id, "nome": nome }))
    }

    pub fn apagar_categoria(&self, id: i64) -> Result<(), Erro> {
        self.mandar("/categorias/apagar", json!({ "id": id }))
    }

    pub fn ordenar_categorias(&self, ids: &[i64]) -> Result<(), Erro> {
        self.mandar("/categorias/ordem", json!({ "ids": ids }))
    }

    /// Sem `id` no cargo, cria; com ele, edita.
    pub fn gravar_cargo(&self, cargo: &Cargo) -> Result<Cargo, Erro> {
        let corpo = json!({ "nome": cargo.nome, "cor": cargo.cor, "nivel": cargo.nivel,
                            "permissoes": cargo.permissoes });
        if cargo.id == 0 {
            self.campo("/cargos/criar", corpo, "cargo")
        } else {
            self.campo(
                "/cargos/editar",
                com(corpo, json!({ "id": cargo.id })),
                "cargo",
            )
        }
    }

    pub fn apagar_cargo(&self, id: i64) -> Result<(), Erro> {
        self.mandar("/cargos/apagar", json!({ "id": id }))
    }

    pub fn moderar(&self, alvo: i64, acao: &Acao) -> Result<(), Erro> {
        let corpo = match acao {
            Acao::Mutar => json!({ "acao": "mutar" }),
            Acao::Desconectar => json!({ "acao": "desconectar" }),
            Acao::Castigo { minutos } => json!({ "acao": "timeout", "minutos": minutos }),
            Acao::TirarCastigo => json!({ "acao": "tirarTimeout" }),
            Acao::Expulsar => json!({ "acao": "expulsar" }),
            Acao::Banir => json!({ "acao": "banir" }),
            Acao::Desbanir => json!({ "acao": "desbanir" }),
            Acao::Cargo(cargo) => json!({ "acao": "cargo", "cargo": cargo }),
            Acao::Mover { sala } => json!({ "acao": "mover", "sala": sala }),
            Acao::IdExibido(id) => json!({ "acao": "id", "idExibido": id }),
        };
        self.mandar("/moderar", com(corpo, json!({ "alvo": alvo })))
    }
}

/// Conversa.
impl Servidor {
    pub fn mensagens(
        &self,
        lugar: Onde,
        depois_de: i64,
        apagadas_desde: i64,
    ) -> Result<Mensagens, Erro> {
        let (campo, id) = lugar.campo();
        let numero = |n: i64| if n > 0 { n.to_string() } else { String::new() };
        self.ler(&rota_com(
            "/mensagens",
            &[
                (campo, &id.to_string()),
                ("depoisDe", &numero(depois_de)),
                ("apagadasDesde", &numero(apagadas_desde)),
            ],
        ))
    }

    pub fn estou_digitando(&self, lugar: Onde) -> Result<(), Erro> {
        self.mandar("/digitando", onde(lugar))
    }

    pub fn falar(&self, lugar: Onde, texto: &str) -> Result<Mensagem, Erro> {
        self.campo(
            "/mensagens",
            com(onde(lugar), json!({ "texto": texto })),
            "mensagem",
        )
    }

    pub fn falar_com_gif(&self, lugar: Onde, url: &str) -> Result<Mensagem, Erro> {
        self.campo(
            "/mensagens/gif",
            com(onde(lugar), json!({ "url": url })),
            "mensagem",
        )
    }

    /// Com `nome` vai como arquivo a baixar; sem, como imagem na conversa.
    pub fn falar_com_arquivo(
        &self,
        lugar: Onde,
        nome: Option<&str>,
        texto: &str,
        bytes: Vec<u8>,
        progresso: impl Fn(f32) + Send + Sync + 'static,
    ) -> Result<Mensagem, Erro> {
        let (campo, id) = lugar.campo();
        let rota = if nome.is_some() {
            "/mensagens/arquivo"
        } else {
            "/mensagens/imagem"
        };
        let rota = rota_com(
            rota,
            &[
                (campo, &id.to_string()),
                ("nome", nome.unwrap_or_default()),
                ("texto", texto),
            ],
        );
        self.subir(&rota, "application/octet-stream", bytes, progresso)
            .and_then(|v| tirar(v, "mensagem"))
    }

    pub fn apagar_mensagem(&self, id: i64) -> Result<(), Erro> {
        self.mandar("/mensagens/apagar", json!({ "id": id }))
    }

    pub fn gifs(&self, busca: &str) -> Result<Vec<Gif>, Erro> {
        // Aqui o termo vazio também vai: é ele que traz os GIFs do momento.
        self.ler_campo(&format!("/giphy?q={}", escapar(busca)), "gifs")
    }

    pub fn amigos(&self) -> Result<Amizades, Erro> {
        self.ler("/amigos")
    }

    /// Devolve o amigo e se já ficaram amigos na hora.
    pub fn pedir_amizade(&self, quem: &Quem) -> Result<(Conta, bool), Erro> {
        let corpo = match quem {
            Quem::Apelido(a) => json!({ "apelido": a }),
            Quem::Conta(id) => json!({ "alvo": id }),
        };
        let v: Value = self.enviar("/amigos/pedir", corpo)?;
        let ja = v["estado"] == "amigos";
        Ok((tirar(v, "amigo")?, ja))
    }

    pub fn responder_amizade(&self, alvo: i64, aceitar: bool) -> Result<(), Erro> {
        self.mandar(
            "/amigos/responder",
            json!({ "alvo": alvo, "aceitar": aceitar }),
        )
    }

    pub fn desfazer_amizade(&self, alvo: i64) -> Result<(), Erro> {
        self.mandar("/amigos/desfazer", json!({ "alvo": alvo }))
    }

    pub fn abrir_conversa(&self, alvo: i64) -> Result<ConversaAberta, Erro> {
        self.campo("/conversas/abrir", json!({ "alvo": alvo }), "conversa")
    }
}

/// Fotos, capas, sons e o bot de música.
impl Servidor {
    /// Vazio tira a imagem.
    pub fn trocar_imagem(&self, qual: Imagem, bytes: Vec<u8>) -> Result<(), Erro> {
        let tipo = nucleo::conversa::tipo_de_imagem(&bytes).unwrap_or("application/octet-stream");
        self.subir(qual.rota(), tipo, bytes, |_| ()).map(drop)
    }

    pub fn usar_gif(&self, qual: Imagem, url: &str) -> Result<(), Erro> {
        self.mandar("/giphy/usar", json!({ "onde": qual.onde(), "url": url }))
    }

    pub fn enquadrar(&self, qual: Imagem, valor: Option<Enquadramento>) -> Result<(), Erro> {
        let (rota, papel) = qual.enquadrar();
        let corpo = json!({ "papel": papel, "valor": valor });
        self.pedir::<Value>("PATCH", rota, Some(corpo)).map(drop)
    }

    /// Guarda o ícone de um jogo que o Steam não conhece e devolve o nome do arquivo.
    pub fn icone_do_jogo(&self, png: Vec<u8>) -> Result<String, Erro> {
        self.subir("/eu/atividade/icone", "image/png", png, |_| ())
            .and_then(|v| tirar(v, "imagem"))
    }

    pub fn sons(&self) -> Result<Vec<Som>, Erro> {
        self.ler_campo("/sons", "sons")
    }

    pub fn subir_som(&self, nome: &str, tipo: &str, bytes: Vec<u8>) -> Result<Som, Erro> {
        self.subir(&rota_com("/sons", &[("nome", nome)]), tipo, bytes, |_| ())
            .and_then(|v| tirar(v, "som"))
    }

    pub fn apagar_som(&self, id: i64) -> Result<(), Erro> {
        self.mandar("/sons/apagar", json!({ "id": id }))
    }

    pub fn musica(&self, sala: i64) -> Result<MusicaDaSala, Erro> {
        self.ler(&format!("/musica?sala={sala}"))
    }

    /// Um comando do bot, dito na sala de texto. `uid` diz qual música eu via ao pedir.
    pub fn comandar_musica(
        &self,
        sala: i64,
        comando: &str,
        musica: Option<&MusicaAchada>,
        lista: Option<&ListaAchada>,
        uid: Option<&str>,
        playlist: Option<&str>,
    ) -> Result<RespostaDoComando, Erro> {
        let mut corpo = json!({ "sala": sala, "comando": comando });
        if let Some(m) = musica {
            corpo["musica"] = json_da_musica(m);
        }
        if let Some(l) = lista {
            corpo["lista"] = json!({ "nome": l.nome, "total": l.total, "maisDe": l.mais_de,
                "quantas": l.quantas, "duracao": l.duracao, "origem": l.origem,
                "musicas": l.musicas.iter().map(json_da_musica).collect::<Vec<_>>() });
        }
        if let Some(uid) = uid {
            corpo["uid"] = uid.into();
        }
        if let Some(p) = playlist {
            corpo["playlist"] = p.into();
        }
        self.enviar("/musica", corpo)
    }

    /// O resto de uma playlist, que chega em partes. Devolve se ela ainda está valendo.
    pub fn acrescentar_na_playlist(
        &self,
        sala: i64,
        playlist: &str,
        musicas: &[MusicaAchada],
    ) -> Result<bool, Erro> {
        let musicas: Vec<Value> = musicas.iter().map(json_da_musica).collect();
        self.campo(
            "/musica/playlist",
            json!({ "sala": sala, "playlist": playlist, "musicas": musicas }),
            "ativa",
        )
    }

    pub fn musica_comecou(&self, sala: i64, uid: &str, posicao: f64) -> Result<(), Erro> {
        self.mandar(
            "/musica/comecou",
            json!({ "sala": sala, "uid": uid, "posicao": posicao }),
        )
    }

    pub fn musica_acabou(&self, sala: i64, uid: &str, erro: bool) -> Result<MusicaDaSala, Erro> {
        self.enviar(
            "/musica/acabou",
            json!({ "sala": sala, "uid": uid, "erro": erro }),
        )
    }

    /// `pular` ou `parar`, pelo menu do bot.
    pub fn agir_na_musica(
        &self,
        sala: i64,
        acao: &str,
        uid: Option<&str>,
    ) -> Result<MusicaDaSala, Erro> {
        self.enviar(
            "/musica/acao",
            json!({ "sala": sala, "acao": acao, "uid": uid }),
        )
    }
}

/// Só o dono da Saga.
impl Servidor {
    pub fn contas_da_saga(&self) -> Result<Vec<ContaDaSaga>, Erro> {
        self.ler_campo("/saga/contas", "contas")
    }

    pub fn definir_berserk(&self, alvo: i64, berserk: bool) -> Result<ContaDaSaga, Erro> {
        self.campo(
            "/saga/berserk",
            json!({ "alvo": alvo, "berserk": berserk }),
            "conta",
        )
    }

    /// O código para alguém trocar a senha. Pede a minha senha, porque vale por uma conta.
    pub fn emitir_recuperacao(&self, alvo: i64, minha_senha: &str) -> Result<String, Erro> {
        self.campo(
            "/saga/recuperacao",
            json!({ "alvo": alvo, "senha": minha_senha }),
            "codigo",
        )
    }

    pub fn relatos_da_saga(&self) -> Result<Vec<RelatoDaSaga>, Erro> {
        self.ler_campo("/saga/relatos", "relatos")
    }

    pub fn registro_do_relato(&self, id: i64) -> Result<String, Erro> {
        self.ler_campo(&format!("/saga/relato/registro?id={id}"), "registro")
    }

    pub fn decidir_relato(&self, id: i64, estado: EstadoDoRelato) -> Result<RelatoDaSaga, Erro> {
        let corpo = json!({ "id": id, "estado": estado });
        self.campo("/saga/relato", corpo, "relato")
    }

    pub fn servidores_da_saga(&self) -> Result<Vec<ServidorDaSaga>, Erro> {
        self.ler_campo("/saga/servidores", "servidores")
    }

    pub fn servidor_da_saga(&self, id: i64) -> Result<DetalheDoServidor, Erro> {
        self.ler_campo(&format!("/saga/servidor?id={id}"), "servidor")
    }
}

impl Servidor {
    fn ler<T: DeserializeOwned>(&self, rota: &str) -> Result<T, Erro> {
        self.pedir("GET", rota, None)
    }

    fn ler_campo<T: DeserializeOwned>(&self, rota: &str, campo: &str) -> Result<T, Erro> {
        self.ler(rota).and_then(|v| tirar(v, campo))
    }

    fn enviar<T: DeserializeOwned>(&self, rota: &str, corpo: Value) -> Result<T, Erro> {
        self.pedir("POST", rota, Some(corpo))
    }

    fn mandar(&self, rota: &str, corpo: Value) -> Result<(), Erro> {
        self.enviar::<Value>(rota, corpo).map(drop)
    }

    fn campo<T: DeserializeOwned>(&self, rota: &str, corpo: Value, campo: &str) -> Result<T, Erro> {
        self.enviar(rota, corpo).and_then(|v| tirar(v, campo))
    }

    fn remendar<T: DeserializeOwned>(
        &self,
        rota: &str,
        corpo: Value,
        campo: &str,
    ) -> Result<T, Erro> {
        self.pedir("PATCH", rota, Some(corpo))
            .and_then(|v| tirar(v, campo))
    }
}

fn tirar<T: DeserializeOwned>(mut v: Value, campo: &str) -> Result<T, Erro> {
    serde_json::from_value(v[campo].take()).map_err(|_| Erro::pela_metade())
}

/// Junta os parâmetros que não estão vazios.
fn rota_com(rota: &str, campos: &[(&str, &str)]) -> String {
    let campos: Vec<String> = campos
        .iter()
        .filter(|(_, v)| !v.is_empty())
        .map(|(c, v)| format!("{c}={}", escapar(v)))
        .collect();
    if campos.is_empty() {
        rota.to_owned()
    } else {
        format!("{rota}?{}", campos.join("&"))
    }
}

fn escapar(texto: &str) -> String {
    let mut saida = String::with_capacity(texto.len());
    for b in texto.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~:,".contains(&b) {
            saida.push(b as char);
        } else {
            saida.push_str(&format!("%{b:02X}"));
        }
    }
    saida
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn os_parametros_vao_escapados_e_os_vazios_ficam() {
        assert_eq!(rota_com("/rooms", &[("lidas", "")]), "/rooms");
        assert_eq!(
            rota_com("/x", &[("nome", "são & cia.png"), ("sala", "3")]),
            "/x?nome=s%C3%A3o%20%26%20cia.png&sala=3"
        );
    }

    #[test]
    fn resposta_sem_o_campo_esperado_e_erro() {
        assert!(tirar::<Vec<Som>>(json!({ "sons": [] }), "sons").is_ok());
        assert!(tirar::<Vec<Som>>(json!({}), "sons").is_err());
        assert_eq!(
            tirar::<Option<Movimento>>(json!({ "movimento": null }), "movimento").unwrap(),
            None
        );
    }
}
