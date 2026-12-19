//! O que o servidor da Saga responde. Só os campos que o FORCE usa: o resto é ignorado, e campo
//! que faltar num servidor mais velho cai no valor vazio.

use serde::Deserialize;

/// Os atributos que os apps trocam na call. São protocolo: renomear faz a marca sumir para quem
/// está na Saga.
pub const ASSISTINDO: &str = "assistindo";
pub const SURDO: &str = "surdo";
pub const TOCA_MUSICA: &str = "tocaMusica";
/// O nome da faixa do bot de música, que viaja com a mesma fonte do soundboard.
pub const FAIXA_DE_MUSICA: &str = "musica";

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Membro {
    pub id: i64,
    #[serde(default)]
    pub nome: String,
    /// O Berserk. O campo se chama `turbo` no servidor e assim fica.
    #[serde(default)]
    pub turbo: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Servidor {
    pub id: i64,
    pub nome: String,
}

/// A resposta do `/entrar` e do `/eu`. Só o `/entrar` traz o `token`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Sessao {
    #[serde(default)]
    pub token: Option<String>,
    pub eu: Membro,
    #[serde(default)]
    pub servidor: Option<Servidor>,
    /// Por que esta pessoa não pode entrar na voz (banida, de castigo).
    #[serde(default)]
    pub impedimento: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct NaSala {
    pub identity: String,
    pub name: String,
    #[serde(default)]
    pub screen: bool,
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub surdo: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Sala {
    pub id: i64,
    pub name: String,
    pub tipo: String,
    #[serde(default)]
    pub participants: Vec<NaSala>,
}

impl Sala {
    pub fn de_voz(&self) -> bool {
        self.tipo == "voz"
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Salas {
    pub rooms: Vec<Sala>,
}

/// O crachá da call: onde está o LiveKit e o que mostrar na porta.
#[derive(Clone, PartialEq, Deserialize)]
pub struct Cracha {
    pub url: String,
    pub token: String,
    pub identity: String,
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn le_a_sessao_de_quem_entrou() {
        let s: Sessao = serde_json::from_str(
            r#"{"token":"abc","email":null,"eu":{"id":7,"apelido":"ana","nome":"Ana","turbo":true,"cargo":null},
                "servidor":{"id":1,"nome":"Casa","foto":null},"servidores":[],"salas":[],"impedimento":null}"#,
        )
        .unwrap();
        assert_eq!(s.token.as_deref(), Some("abc"));
        assert_eq!((s.eu.id, s.eu.nome.as_str(), s.eu.turbo), (7, "Ana", true));
        assert_eq!(s.servidor.unwrap().nome, "Casa");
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
            r#"{"servidorId":1,"agora":1,"rooms":[
                {"id":1,"name":"geral","tipo":"texto","papel":null,"participants":[],"naoLidas":3},
                {"id":2,"name":"Geral","tipo":"voz","musica":null,"naoLidas":0,"participants":[
                    {"identity":"u7","name":"Ana","camera":false,"screen":true,"muted":true,"surdo":false,"assistindo":null}]}]}"#,
        )
        .unwrap();
        let voz: Vec<_> = s.rooms.iter().filter(|s| s.de_voz()).collect();
        assert_eq!(voz.len(), 1);
        assert!(voz[0].participants[0].screen && voz[0].participants[0].muted);
    }
}
