//! O que o servidor da Saga responde. Só os campos que o FORCE usa: o resto é ignorado, e campo
//! que faltar num servidor mais velho cai no valor vazio.

use serde::{Deserialize, Deserializer, Serialize, de::DeserializeOwned};
use std::collections::BTreeMap;

/// Os atributos que os apps trocam na call. São protocolo: renomear faz a marca sumir para quem
/// está na Saga.
pub const ASSISTINDO: &str = "assistindo";
pub const SURDO: &str = "surdo";
pub const TOCA_MUSICA: &str = "tocaMusica";
/// O nome da faixa do bot de música, que viaja com a mesma fonte do soundboard.
pub const FAIXA_DE_MUSICA: &str = "musica";

/// Um campo que este app não entende vira vazio, em vez de derrubar a resposta inteira: servidor e
/// app sobem separados.
fn ou_vazio<'de, D: Deserializer<'de>, T: DeserializeOwned + Default>(d: D) -> Result<T, D::Error> {
    let cru = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(cru).unwrap_or_default())
}

/// Umas rotas respondem `true`, e outras o 0 ou 1 que saiu do banco.
fn sim_ou_nao<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    let cru = serde_json::Value::deserialize(d)?;
    Ok(cru == true || cru.as_i64().is_some_and(|n| n != 0))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Permissao {
    Mutar,
    Desconectar,
    Timeout,
    Expulsar,
    Banir,
    DefinirCargo,
    GerirCargos,
    GerirSalas,
    GerirSons,
    GerirServidor,
    Convidar,
    DefinirId,
    ApagarMensagens,
    TocarMusica,
    MoverPessoas,
    /// De um servidor mais novo que este app.
    #[serde(other)]
    Desconhecida,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Cargo {
    pub id: i64,
    pub nome: String,
    pub cor: Option<String>,
    pub nivel: i64,
    pub dono: bool,
    pub permissoes: Vec<Permissao>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Enquadramento {
    pub x: f32,
    pub y: f32,
    pub zoom: f32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Enquadramentos {
    #[serde(deserialize_with = "ou_vazio")]
    pub foto: Option<Enquadramento>,
    #[serde(deserialize_with = "ou_vazio")]
    pub banner: Option<Enquadramento>,
}

/// O "Jogando…".
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Atividade {
    pub nome: String,
    pub desde: i64,
    pub steam: Option<i64>,
    pub icone: Option<String>,
    pub imagem: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Membro {
    pub id: i64,
    pub apelido: String,
    pub nome: String,
    pub cargo: Option<Cargo>,
    pub foto: Option<String>,
    pub banner: Option<String>,
    #[serde(deserialize_with = "ou_vazio")]
    pub enquadramento: Enquadramentos,
    /// O Berserk. O campo se chama `turbo` no servidor e assim fica.
    pub turbo: bool,
    pub dono_da_saga: bool,
    pub status: Option<String>,
    #[serde(deserialize_with = "ou_vazio")]
    pub atividade: Option<Atividade>,
    pub id_exibido: Option<String>,
    pub banido: bool,
    pub banido_por: Option<String>,
    pub banido_em: Option<i64>,
    pub castigo_ate: Option<i64>,
    pub entrou_em: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Servidor {
    pub id: i64,
    pub nome: String,
    pub foto: Option<String>,
    pub banner: Option<String>,
    #[serde(deserialize_with = "ou_vazio")]
    pub enquadramento: Enquadramentos,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct EstadoDoEmail {
    pub email_ligado: bool,
    pub email: Option<String>,
    pub email_pendente: Option<String>,
    pub precisa_de_email: bool,
}

/// A resposta do `/entrar` e do `/eu`. Só o `/entrar` traz o `token`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Sessao {
    pub token: Option<String>,
    #[serde(deserialize_with = "ou_vazio")]
    pub eu: Membro,
    pub servidor: Option<Servidor>,
    pub servidores: Vec<Servidor>,
    /// Por que esta pessoa não pode entrar na voz (banida, de castigo).
    pub impedimento: Option<String>,
    pub email_erro: Option<String>,
    #[serde(flatten)]
    pub email: EstadoDoEmail,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct NaSala {
    pub identity: String,
    pub name: String,
    pub camera: bool,
    pub screen: bool,
    pub muted: bool,
    pub surdo: bool,
    /// A identidade de quem esta pessoa está assistindo.
    pub assistindo: Option<String>,
    pub usuario_id: Option<i64>,
    pub cargo: Option<Cargo>,
    pub foto: Option<String>,
    pub banner: Option<String>,
    #[serde(deserialize_with = "ou_vazio")]
    pub enquadramento: Enquadramentos,
    pub turbo: bool,
    pub id_exibido: Option<String>,
    pub entrou_em: Option<i64>,
    pub status: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Sala {
    pub id: i64,
    /// O `/rooms` diz `name`; as rotas que mexem em salas dizem `nome`.
    #[serde(alias = "nome")]
    pub name: String,
    pub tipo: String,
    pub participants: Vec<NaSala>,
    /// `notas` é a sala das novidades da Saga, onde ninguém apaga nada.
    pub papel: Option<String>,
    #[serde(deserialize_with = "sim_ou_nao")]
    pub privada: bool,
    pub cargos: Vec<i64>,
    pub nao_lidas: i64,
    pub categoria_id: Option<i64>,
    #[serde(deserialize_with = "ou_vazio")]
    pub musica: Option<EstadoDaMusica>,
}

impl Sala {
    pub fn de_voz(&self) -> bool {
        self.tipo == "voz"
    }

    pub fn das_notas(&self) -> bool {
        self.papel.as_deref() == Some("notas")
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Categoria {
    pub id: i64,
    pub nome: String,
    pub ordem: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct ResumoDosAmigos {
    /// Quantos pedidos esperam a minha resposta.
    pub pedidos: i64,
    pub ids: Vec<i64>,
}

/// O `/rooms`, que se pergunta de poucos em poucos segundos.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Salas {
    pub servidor_id: Option<i64>,
    pub rooms: Vec<Sala>,
    pub categorias: Vec<Categoria>,
    pub agora: i64,
    pub conversas: Vec<Conversa>,
    pub amigos: ResumoDosAmigos,
}

/// O `/servidor`: quem faz parte e o que cada um pode.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct DadosDoServidor {
    pub servidor: Servidor,
    pub membros: Vec<Membro>,
    pub cargos: Vec<Cargo>,
    pub servidores: Vec<Servidor>,
    pub categorias: Vec<Categoria>,
    pub salas: Vec<Sala>,
    /// A explicação de cada permissão, escrita pelo servidor.
    pub permissoes: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Anexo {
    pub url: String,
    pub nome: String,
    pub bytes: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Mensagem {
    /// Negativo é só desta tela: a resposta de um comando que o servidor não guardou.
    pub id: i64,
    pub texto: String,
    pub imagem: Option<String>,
    pub arquivo: Option<Anexo>,
    pub criado_em: i64,
    pub autor_id: Option<i64>,
    pub nome: String,
    pub foto: Option<String>,
    #[serde(deserialize_with = "ou_vazio")]
    pub enquadramento: Enquadramentos,
    pub turbo: bool,
    pub id_exibido: Option<String>,
    #[serde(deserialize_with = "ou_vazio")]
    pub bot: Option<MensagemDoBot>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Digitando {
    pub id: i64,
    pub nome: String,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Mensagens {
    pub mensagens: Vec<Mensagem>,
    pub digitando: Vec<Digitando>,
    pub apagadas: Vec<i64>,
    pub agora: i64,
}

/// Uma sala de texto ou uma conversa privada: o chat é o mesmo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Onde {
    Sala(i64),
    Conversa(i64),
}

impl Onde {
    pub fn campo(self) -> (&'static str, i64) {
        match self {
            Self::Sala(id) => ("sala", id),
            Self::Conversa(id) => ("conversa", id),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Conta {
    pub id: i64,
    pub nome: String,
    pub foto: Option<String>,
    #[serde(deserialize_with = "ou_vazio")]
    pub enquadramento: Enquadramentos,
    pub turbo: bool,
    pub status: Option<String>,
    #[serde(deserialize_with = "ou_vazio")]
    pub atividade: Option<Atividade>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Amizades {
    pub amigos: Vec<Conta>,
    pub recebidos: Vec<Conta>,
    pub enviados: Vec<Conta>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Conversa {
    pub id: i64,
    pub com: Conta,
    pub previa: Option<String>,
    pub ultima_em: Option<i64>,
    pub ultima_id: i64,
    pub nao_lidas: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ConversaAberta {
    pub id: i64,
    pub com: Conta,
    pub pode_escrever: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Convite {
    pub codigo: String,
    pub criado_em: i64,
    pub expira_em: Option<i64>,
    pub usos: i64,
    pub max_usos: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Gif {
    pub id: String,
    pub titulo: String,
    pub previa: Option<String>,
    pub arquivo: String,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Som {
    pub id: i64,
    pub nome: String,
    pub arquivo: String,
    pub por_quem: Option<String>,
}

/// Para onde um moderador me levou.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Movimento {
    pub sala: i64,
    pub sala_nome: String,
    pub servidor_id: i64,
    pub por: String,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct QuemPediu {
    pub id: i64,
    pub nome: String,
}

/// O lugar de uma música na playlist de onde ela veio.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Lote {
    pub id: String,
    pub n: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct ItemDaMusica {
    /// Único na fila; a mesma música pedida duas vezes tem dois.
    pub uid: String,
    /// O vídeo do YouTube.
    pub id: String,
    pub titulo: String,
    pub autor: String,
    pub duracao: f64,
    pub capa: String,
    pub origem: String,
    pub pediu: QuemPediu,
    pub lote: Option<Lote>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct EstadoDaMusica {
    pub tocando: ItemDaMusica,
    pub fila: Vec<ItemDaMusica>,
    pub comecou_em: i64,
    /// A identidade de quem toca para os outros.
    pub anfitriao: String,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct SalaDoBot {
    pub id: i64,
    pub nome: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PlaylistDoBot {
    pub id: String,
    pub nome: String,
    pub quantas: i64,
    pub total: i64,
    pub mais_de: bool,
    pub duracao: f64,
    pub origem: String,
    pub primeira: ItemDaMusica,
    pub posicao: i64,
    pub sala: SalaDoBot,
    pub pediu: QuemPediu,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "tipo", rename_all = "kebab-case")]
pub enum MensagemDoBot {
    Tocando {
        cmd: Option<String>,
        item: ItemDaMusica,
        sala: SalaDoBot,
        pulou: Option<String>,
    },
    NaFila {
        cmd: Option<String>,
        item: ItemDaMusica,
        posicao: i64,
        sala: SalaDoBot,
    },
    #[serde(rename_all = "camelCase")]
    Fila {
        cmd: Option<String>,
        tocando: ItemDaMusica,
        fila: Vec<ItemDaMusica>,
        #[serde(default)]
        mais: i64,
        #[serde(default)]
        tocou_segundos: f64,
        sala: SalaDoBot,
    },
    Texto {
        cmd: Option<String>,
        texto: String,
        playlist: Option<Box<PlaylistDoBot>>,
    },
}

impl MensagemDoBot {
    pub fn comando(&self) -> Option<&str> {
        match self {
            Self::Tocando { cmd, .. }
            | Self::NaFila { cmd, .. }
            | Self::Fila { cmd, .. }
            | Self::Texto { cmd, .. } => cmd.as_deref(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct MusicaDaSala {
    #[serde(deserialize_with = "ou_vazio")]
    pub musica: Option<EstadoDaMusica>,
    pub agora: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct RespostaDoComando {
    pub mensagem: Mensagem,
    #[serde(deserialize_with = "ou_vazio")]
    pub musica: Option<EstadoDaMusica>,
    pub sala: Option<SalaDoBot>,
    pub agora: i64,
    pub playlist: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ContaDaSaga {
    pub id: i64,
    pub apelido: String,
    pub foto: Option<String>,
    pub berserk: bool,
    pub dono: bool,
    pub criado_em: i64,
    pub servidores: i64,
    pub recuperacao_ate: Option<i64>,
}

/// O que o dono da Saga decidiu sobre um relato.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EstadoDoRelato {
    #[default]
    Novo,
    Aceito,
    Feito,
    Recusado,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct ContextoDoRelato {
    pub versao: Option<String>,
    pub sistema: Option<String>,
    pub servidor: Option<String>,
    pub tela: Option<String>,
}

/// Um erro ou uma ideia, mandado pelo botão "Relatar".
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct RelatoDaSaga {
    pub id: i64,
    pub tipo: String,
    pub texto: String,
    pub contexto: ContextoDoRelato,
    pub estado: EstadoDoRelato,
    pub tem_registro: bool,
    pub criado_em: i64,
    pub decidido_em: Option<i64>,
    pub quem: Option<ContaDaSaga>,
}

impl RelatoDaSaga {
    pub fn e_ideia(&self) -> bool {
        self.tipo == "melhoria"
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ContagemDeSalas {
    pub voz: i64,
    pub texto: i64,
    pub privadas: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ContagemDeMensagens {
    pub total: i64,
    #[serde(rename = "ultimos7Dias")]
    pub na_semana: i64,
    pub ultima_em: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ServidorDaSaga {
    pub id: i64,
    pub nome: String,
    pub foto: Option<String>,
    pub criado_em: i64,
    pub criador: Option<ContaDaSaga>,
    pub pessoas: i64,
    pub banidos: i64,
    pub online: i64,
    pub em_call: i64,
    pub salas: ContagemDeSalas,
    pub mensagens: ContagemDeMensagens,
    pub sou_membro: bool,
    pub convites_ativos: i64,
    pub sons: i64,
}

impl ServidorDaSaga {
    pub fn como_servidor(&self) -> Servidor {
        Servidor {
            id: self.id,
            nome: self.nome.clone(),
            foto: self.foto.clone(),
            ..Default::default()
        }
    }
}

/// O servidor escolhido, por inteiro. Aqui `salas` são as salas, e não a contagem delas.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DetalheDoServidor {
    pub categorias: Vec<Categoria>,
    pub salas: Vec<SalaDaSaga>,
    pub cargos: Vec<CargoDaSaga>,
    pub membros: Vec<Membro>,
    #[serde(flatten)]
    pub resumo: ServidorDaSaga,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SalaDaSaga {
    pub id: i64,
    pub nome: String,
    pub tipo: String,
    pub papel: Option<String>,
    pub privada: bool,
    pub categoria_id: Option<i64>,
    pub cargos: Vec<i64>,
    pub mensagens: ContagemDeMensagens,
    pub na_call: Vec<NaSala>,
}

impl SalaDaSaga {
    pub fn de_voz(&self) -> bool {
        self.tipo == "voz"
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct CargoDaSaga {
    pub id: i64,
    pub nome: String,
    pub cor: Option<String>,
    pub nivel: i64,
    pub pessoas: i64,
    pub permissoes: Vec<String>,
}

/// O crachá da call: onde está o LiveKit e o que mostrar na porta.
#[derive(Clone, PartialEq, Deserialize)]
pub struct Cracha {
    pub url: String,
    pub token: String,
    pub identity: String,
}

/// A identidade de uma conta na call.
pub fn identidade(conta: i64) -> String {
    format!("u{conta}")
}

/// A conta por trás de uma identidade da call.
pub fn conta_da_identidade(identidade: &str) -> Option<i64> {
    let id = identidade.strip_prefix('u')?.parse().ok()?;
    (id > 0).then_some(id)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn le_a_sessao_de_quem_entrou() {
        let s: Sessao = serde_json::from_str(
            r#"{"token":"abc","email":null,"emailLigado":true,
                "eu":{"id":7,"apelido":"ana","nome":"Ana","turbo":true,"cargo":null,"enquadramento":{"foto":{"x":10,"y":20,"zoom":1.5}}},
                "servidor":{"id":1,"nome":"Casa","foto":null},"servidores":[{"id":1,"nome":"Casa"}],"salas":[],"impedimento":null}"#,
        )
        .unwrap();
        assert_eq!(s.token.as_deref(), Some("abc"));
        assert_eq!((s.eu.id, s.eu.nome.as_str(), s.eu.turbo), (7, "Ana", true));
        assert_eq!(s.eu.enquadramento.foto.unwrap().zoom, 1.5);
        assert_eq!(s.servidor.unwrap().nome, "Casa");
        assert!(s.email.email_ligado);
    }

    #[test]
    fn quem_nao_tem_servidor_entra_mesmo_assim() {
        let s: Sessao =
            serde_json::from_str(r#"{"eu":{"id":7,"nome":"Ana"},"servidor":null,"salas":[]}"#)
                .unwrap();
        assert_eq!(s.servidor, None);
        assert!(!s.eu.turbo);
    }

    #[test]
    fn le_as_salas_e_separa_as_de_voz() {
        let s: Salas = serde_json::from_str(
            r#"{"servidorId":1,"agora":1,"categorias":[{"id":4,"nome":"Jogos","ordem":0}],
                "amigos":{"pedidos":2,"ids":[3]},
                "conversas":[{"id":9,"com":{"id":3,"nome":"Bia"},"previa":"oi","ultimaId":12,"naoLidas":1}],
                "rooms":[
                {"id":1,"name":"geral","tipo":"texto","papel":"notas","participants":[],"naoLidas":3,"categoriaId":4},
                {"id":2,"name":"Geral","tipo":"voz","musica":null,"naoLidas":0,"participants":[
                    {"identity":"u7","name":"Ana","camera":false,"screen":true,"muted":true,"surdo":false,"assistindo":null,"usuarioId":7}]}]}"#,
        )
        .unwrap();
        assert!(s.rooms[0].das_notas() && s.rooms[0].nao_lidas == 3);
        let voz: Vec<_> = s.rooms.iter().filter(|s| s.de_voz()).collect();
        assert_eq!(voz.len(), 1);
        assert!(voz[0].participants[0].screen && voz[0].participants[0].muted);
        assert_eq!(voz[0].participants[0].usuario_id, Some(7));
        assert_eq!(s.conversas[0].com.nome, "Bia");
        assert_eq!(s.amigos.pedidos, 2);
    }

    #[test]
    fn le_a_resposta_do_bot() {
        let m: Mensagem = serde_json::from_str(
            r#"{"id":5,"texto":"","criadoEm":1,"autorId":7,"nome":"Ana","bot":
                {"tipo":"na-fila","cmd":"tocar","posicao":2,"sala":{"id":2,"nome":"Geral"},
                 "item":{"uid":"a","id":"b","titulo":"T","autor":"A","duracao":61,"capa":"c","origem":"busca","pediu":{"id":7,"nome":"Ana"}}}}"#,
        )
        .unwrap();
        assert!(matches!(
            m.bot,
            Some(MensagemDoBot::NaFila { posicao: 2, .. })
        ));
        assert_eq!(m.bot.unwrap().comando(), Some("tocar"));
    }

    #[test]
    fn o_que_um_servidor_mais_novo_inventar_nao_derruba_a_resposta() {
        let m: Mensagem = serde_json::from_str(
            r#"{"id":5,"texto":"oi","criadoEm":1,"nome":"Ana","bot":{"tipo":"novidade"},"enquadramento":null}"#,
        )
        .unwrap();
        assert_eq!((m.bot, m.texto.as_str()), (None, "oi"));
        let c: Cargo = serde_json::from_str(r#"{"id":1,"permissoes":["banir","voar"]}"#).unwrap();
        assert_eq!(c.permissoes, [Permissao::Banir, Permissao::Desconhecida]);
    }

    #[test]
    fn a_identidade_da_call_leva_a_conta() {
        assert_eq!(conta_da_identidade(&identidade(7)), Some(7));
        for outra in ["u0", "bot", "u", "usuario7", "u-3"] {
            assert_eq!(conta_da_identidade(outra), None, "{outra}");
        }
    }
}
