//! A tabela de rotas e o que cada uma faz: conferir quem pede, ler o corpo, chamar a regra, montar a
//! resposta. Nenhum SQL mora aqui.
//!
//! A ordem das conferências é parte da API: quase toda rota confere a sessão antes de ler o corpo, e
//! as que não conferem estão assim porque o app de hoje conta com a recusa que vem primeiro.

mod call;
mod chat;
mod conta;
mod imagens;
mod musica;
mod quem;
mod saga;
mod salas;
mod servidor;

use std::sync::Arc;

use serde_json::Value;

use crate::central::Central;
use crate::erro::Res;
use crate::http::Pedido;
use crate::repositorios::Papel;

use imagens::DeQuem::{DoServidor, Minha};

/// Nada quer dizer que não há essa rota.
pub async fn chamar(chave: &str, c: &Arc<Central>, p: &mut Pedido) -> Res<Option<Value>> {
    let resposta = match chave {
        "POST /cadastrar" => conta::cadastrar(c, p).await,
        "POST /entrar" => conta::entrar(c, p).await,
        "POST /recuperar" => conta::recuperar(c, p).await,
        "POST /esqueci" => conta::esqueci(c, p).await,
        "POST /sair" => conta::sair(c, p),
        "GET /eu" => conta::eu(c, p),
        "PATCH /eu" => conta::mudar_nome(c, p).await,
        "POST /eu/senha" => conta::trocar_senha(c, p).await,
        "POST /eu/presenca" => conta::presenca(c, p).await,
        "POST /eu/email" => conta::pedir_email(c, p).await,
        "POST /eu/email/confirmar" => conta::confirmar_email(c, p).await,
        "POST /eu/email/desistir" => conta::desistir_do_email(c, p),
        "POST /relatos" => conta::relatar(c, p).await,
        "GET /pix" => conta::pix(c, p),
        "GET /atualizacao" => conta::atualizacao(c, p).await,

        "GET /servidor" => servidor::ver(c, p),
        "PATCH /servidor" => servidor::renomear(c, p).await,
        "GET /servidores" => servidor::meus(c, p),
        "POST /servidores/criar" => servidor::criar(c, p).await,
        "POST /servidores/entrar" => servidor::entrar(c, p).await,
        "POST /servidores/sair" => servidor::sair(c, p),
        "POST /servidores/convite" => servidor::convidar(c, p).await,
        "GET /servidores/convites" => servidor::convites(c, p),
        "POST /cargos/criar" => servidor::criar_cargo(c, p).await,
        "POST /cargos/editar" => servidor::editar_cargo(c, p).await,
        "POST /cargos/apagar" => servidor::apagar_cargo(c, p).await,
        "GET /sons" => servidor::sons(c, p),
        "POST /sons" => servidor::subir_som(c, p).await,
        "POST /sons/apagar" => servidor::apagar_som(c, p).await,

        "GET /rooms" => salas::todas(c, p).await,
        "POST /salas/criar" => salas::criar(c, p).await,
        "POST /salas/renomear" => salas::renomear(c, p).await,
        "POST /salas/editar" => salas::editar(c, p).await,
        "POST /salas/apagar" => salas::apagar(c, p).await,
        "POST /salas/ordem" => salas::ordenar(c, p).await,
        "POST /categorias/criar" => salas::criar_categoria(c, p).await,
        "POST /categorias/renomear" => salas::renomear_categoria(c, p).await,
        "POST /categorias/apagar" => salas::apagar_categoria(c, p).await,
        "POST /categorias/ordem" => salas::ordenar_categorias(c, p).await,

        "GET /mensagens" => chat::ler(c, p),
        "POST /mensagens" => chat::escrever(c, p).await,
        "POST /mensagens/apagar" => chat::apagar(c, p).await,
        "POST /mensagens/gif" => chat::mandar_gif(c, p).await,
        "POST /mensagens/imagem" => chat::mandar_imagem(c, p).await,
        "POST /mensagens/arquivo" => chat::mandar_arquivo(c, p).await,
        "POST /digitando" => chat::digitando(c, p).await,
        "GET /amigos" => chat::amigos(c, p),
        "POST /amigos/pedir" => chat::pedir_amizade(c, p).await,
        "POST /amigos/responder" => chat::responder_amizade(c, p).await,
        "POST /amigos/desfazer" => chat::desfazer_amizade(c, p).await,
        "POST /conversas/abrir" => chat::abrir_conversa(c, p).await,

        "POST /token" => call::entrar(c, p).await,
        "POST /eu/movimento" => call::movimento(c, p),
        "POST /moderar" => call::moderar(c, p).await,

        "GET /musica" => musica::ver(c, p).await,
        "POST /musica" => musica::comandar(c, p).await,
        "POST /musica/playlist" => musica::acrescentar(c, p).await,
        "POST /musica/acabou" => musica::acabou(c, p).await,
        "POST /musica/acao" => musica::agir(c, p).await,
        "POST /musica/comecou" => musica::comecou(c, p).await,

        "POST /eu/foto" => imagens::trocar(c, p, Minha, Papel::Foto).await,
        "POST /eu/banner" => imagens::trocar(c, p, Minha, Papel::Banner).await,
        "POST /servidor/foto" => imagens::trocar(c, p, DoServidor, Papel::Foto).await,
        "POST /servidor/banner" => imagens::trocar(c, p, DoServidor, Papel::Banner).await,
        "PATCH /eu/enquadramento" => imagens::enquadrar_minha(c, p).await,
        "PATCH /servidor/enquadramento" => imagens::enquadrar_do_servidor(c, p).await,
        "POST /eu/atividade/icone" => imagens::icone_de_jogo(c, p).await,
        "GET /giphy" => imagens::buscar_gifs(c, p).await,
        "POST /giphy/usar" => imagens::usar_gif(c, p).await,

        "GET /saga/contas" => saga::contas(c, p),
        "POST /saga/berserk" => saga::berserk(c, p).await,
        "POST /saga/recuperacao" => saga::recuperacao(c, p).await,
        "GET /saga/relatos" => saga::relatos(c, p),
        "GET /saga/relato/registro" => saga::registro_do_relato(c, p),
        "POST /saga/relato" => saga::decidir_relato(c, p).await,
        "GET /saga/servidores" => saga::servidores(c, p).await,
        "GET /saga/servidor" => saga::servidor(c, p).await,
        _ => return Ok(None),
    };
    resposta.map(Some)
}

/// `{ ...base, ...mais }`.
fn juntar(mut base: Value, mais: Value) -> Value {
    if let (Value::Object(base), Value::Object(mais)) = (&mut base, mais) {
        base.extend(mais);
    }
    base
}
