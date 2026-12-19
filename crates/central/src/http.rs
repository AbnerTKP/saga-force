//! A porta: ouvir, ler o pedido, responder. O que cada endereço faz está em `rotas`.

use std::net::SocketAddr;
use std::path::Path;
use std::pin::{Pin, pin};
use std::sync::Arc;
use std::task::{Context, Poll, ready};
use std::time::Duration;

use bytes::Bytes;
use http_body_util::BodyExt;
use hyper::body::{Body, Frame, Incoming, SizeHint};
use hyper::header::{HeaderMap, HeaderValue};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::{TokioIo, TokioTimer};
use serde_json::{Value, json};
use tokio::io::{AsyncRead, ReadBuf};
use tokio::net::TcpListener;
use tokio::time::Instant;

use crate::arquivos;
use crate::central::Central;
use crate::erro::{Erro, Res, malformado};
use crate::js;
use crate::registro::avisar;
use crate::rotas;
use crate::versoes;

/// Corpo JSON acima disto não é pedido de ninguém. Conta em unidades UTF-16, como o Node contava.
const JSON_MAXIMO: usize = 100_000;
/// Cada unidade dessas ocupa no máximo três bytes: passou disto, já passou do limite.
const JSON_MAXIMO_EM_BYTES: usize = 3 * JSON_MAXIMO;

/// Cobre o cabeçalho que não chega e a conexão parada entre dois pedidos.
const ESPERA_DO_CABECALHO: Duration = Duration::from_secs(65);
/// Um anexo de 500 MB numa internet ruim demora; uma hora é o teto.
const PRAZO_DO_PEDIDO: Duration = Duration::from_secs(60 * 60);
/// Por quanto tempo se joga fora o resto de um corpo que ninguém vai ler.
const PRAZO_PARA_ESCOAR: Duration = Duration::from_secs(30);

const PEDACO_DO_ARQUIVO: usize = 64 * 1024;

// --- o pedido -----------------------------------------------------------------------------------

pub struct Pedido {
    consulta: String,
    cabecalhos: HeaderMap,
    corpo: Option<Incoming>,
    prazo: Instant,
}

impl Pedido {
    /// O primeiro valor daquele nome no endereço.
    pub fn consulta(&self, nome: &str) -> Option<String> {
        form_urlencoded::parse(self.consulta.as_bytes())
            .find(|(n, _)| n == nome)
            .map(|(_, valor)| valor.into_owned())
    }

    pub fn cabecalho(&self, nome: &str) -> Option<&str> {
        self.cabecalhos.get(nome)?.to_str().ok()
    }

    /// Se a pessoa chegou por HTTPS. Quem tira a cifra é o Caddy, e é ele que conta.
    pub fn por_https(&self) -> bool {
        self.cabecalho("x-forwarded-proto")
            .and_then(|p| p.split(',').next())
            .is_some_and(|p| p.trim() == "https")
    }

    /// O próximo pedaço do corpo, ou nada quando acabou.
    pub async fn pedaco(&mut self) -> Res<Option<Bytes>> {
        let Some(corpo) = &mut self.corpo else {
            return Ok(None);
        };
        loop {
            // Quem caiu no meio, ou passou de uma hora mandando, não está esperando resposta.
            let quadro = match tokio::time::timeout_at(self.prazo, corpo.frame()).await {
                Ok(None) => {
                    self.corpo = None;
                    return Ok(None);
                }
                Ok(Some(Ok(quadro))) => quadro,
                Ok(Some(Err(_))) | Err(_) => return Err(Erro::Derrubar),
            };
            if let Ok(pedaco) = quadro.into_data() {
                return Ok(Some(pedaco));
            }
        }
    }

    pub async fn json(&mut self) -> Res<Value> {
        let mut bytes = Vec::new();
        while let Some(pedaco) = self.pedaco().await? {
            bytes.extend_from_slice(&pedaco);
            if bytes.len() > JSON_MAXIMO_EM_BYTES {
                return Err(Erro::Derrubar);
            }
        }
        let texto = String::from_utf8_lossy(&bytes);
        if js::tamanho(&texto) > JSON_MAXIMO {
            return Err(Erro::Derrubar);
        }
        ler_json(&texto)
    }

    /// Uma imagem ou um som inteiro na memória. `o_que` é como a recusa o chama.
    pub async fn binario(&mut self, limite: usize, o_que: &str) -> Res<Vec<u8>> {
        let mut bytes = Vec::new();
        while let Some(pedaco) = self.pedaco().await? {
            if bytes.len() + pedaco.len() > limite {
                return Err(arquivos::passou_do_limite(o_que, limite));
            }
            bytes.extend_from_slice(&pedaco);
        }
        Ok(bytes)
    }

    /// Recusado com o corpo ainda chegando, a resposta já pode ir, mas alguém precisa continuar
    /// lendo: fechar com bytes na porta faz o sistema cortar a conexão, e a recusa se perde.
    fn escoar(self) {
        let Some(mut corpo) = self.corpo.filter(|c| !c.is_end_stream()) else {
            return;
        };
        tokio::spawn(tokio::time::timeout(PRAZO_PARA_ESCOAR, async move {
            while let Some(Ok(_)) = corpo.frame().await {}
        }));
    }
}

fn ler_json(texto: &str) -> Res<Value> {
    if texto.is_empty() {
        return Ok(json!({}));
    }
    match serde_json::from_str(&amansar(texto)) {
        Ok(Value::Object(campos)) => Ok(Value::Object(campos)),
        _ => Err(malformado()),
    }
}

/// O leitor de JSON daqui recusa o que o do JavaScript aceita: aninhamento fundo e meio emoji solto.
/// O primeiro vira `null`, que nenhuma rota aceita no lugar de um objeto, e o segundo vira `�`, que é
/// como o Node acabava por guardá-lo.
fn amansar(texto: &str) -> String {
    const FUNDO_DEMAIS: usize = 100;
    let bytes = texto.as_bytes();
    let mut saida = String::with_capacity(texto.len());
    let (mut fundo, mut na_frase, mut i, mut copiado) = (0_usize, false, 0, 0);
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if na_frase => {
                let (pula, meio) = escape(&bytes[i..]);
                if meio {
                    saida.push_str(&texto[copiado..i]);
                    saida.push_str("\\ufffd");
                    copiado = i + pula;
                }
                i += pula;
                continue;
            }
            b'"' => na_frase = !na_frase,
            b'{' | b'[' if !na_frase => {
                fundo += 1;
                if fundo == FUNDO_DEMAIS {
                    saida.push_str(&texto[copiado..i]);
                    saida.push_str("null");
                    i = fim_do_bloco(bytes, i);
                    copiado = i;
                    fundo -= 1;
                    continue;
                }
            }
            b'}' | b']' if !na_frase => fundo = fundo.saturating_sub(1),
            _ => {}
        }
        i += 1;
    }
    saida.push_str(&texto[copiado..]);
    saida
}

/// Quantos bytes tem o escape que começa aqui, e se ele é metade de um par que não veio inteiro.
fn escape(bytes: &[u8]) -> (usize, bool) {
    let unidade = |de: usize| -> Option<u16> {
        let (b'\\', b'u') = (*bytes.get(de)?, *bytes.get(de + 1)?) else {
            return None;
        };
        let hex = std::str::from_utf8(bytes.get(de + 2..de + 6)?).ok()?;
        u16::from_str_radix(hex, 16).ok()
    };
    match unidade(0) {
        Some(0xd800..=0xdbff) => match unidade(6) {
            Some(0xdc00..=0xdfff) => (12, false),
            _ => (6, true),
        },
        Some(0xdc00..=0xdfff) => (6, true),
        Some(_) => (6, false),
        // Barra e mais um; a última do texto é erro, que o leitor acusa.
        None => (bytes.len().min(2), false),
    }
}

/// Onde acaba o bloco que abre em `de`.
fn fim_do_bloco(bytes: &[u8], de: usize) -> usize {
    let (mut fundo, mut na_frase, mut i) = (0_usize, false, de);
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if na_frase => i += 1,
            b'"' => na_frase = !na_frase,
            b'{' | b'[' if !na_frase => fundo += 1,
            b'}' | b']' if !na_frase => {
                fundo -= 1;
                if fundo == 0 {
                    return i + 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    bytes.len()
}

// --- a resposta ---------------------------------------------------------------------------------

/// O corpo de uma resposta: pronto, ou um arquivo lido aos poucos.
pub enum Corpo {
    Pronto(Bytes),
    Arquivo {
        arquivo: tokio::fs::File,
        falta: u64,
        pedaco: Vec<u8>,
    },
}

impl Body for Corpo {
    type Data = Bytes;
    type Error = std::io::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Self::Error>>> {
        match &mut *self {
            Corpo::Pronto(bytes) if bytes.is_empty() => Poll::Ready(None),
            Corpo::Pronto(bytes) => Poll::Ready(Some(Ok(Frame::data(std::mem::take(bytes))))),
            Corpo::Arquivo { falta: 0, .. } => Poll::Ready(None),
            Corpo::Arquivo {
                arquivo,
                falta,
                pedaco,
            } => {
                if pedaco.is_empty() {
                    pedaco.resize((*falta).min(PEDACO_DO_ARQUIVO as u64) as usize, 0);
                }
                let mut lido = ReadBuf::new(pedaco);
                ready!(pin!(arquivo).poll_read(cx, &mut lido))?;
                let quantos = lido.filled().len();
                if quantos == 0 {
                    return Poll::Ready(Some(Err(std::io::ErrorKind::UnexpectedEof.into())));
                }
                *falta -= quantos as u64;
                let mut pronto = std::mem::take(pedaco);
                pronto.truncate(quantos);
                Poll::Ready(Some(Ok(Frame::data(pronto.into()))))
            }
        }
    }

    fn is_end_stream(&self) -> bool {
        self.size_hint().exact() == Some(0)
    }

    fn size_hint(&self) -> SizeHint {
        SizeHint::with_exact(match self {
            Corpo::Pronto(bytes) => bytes.len() as u64,
            Corpo::Arquivo { falta, .. } => *falta,
        })
    }
}

fn responder(status: StatusCode, corpo: Corpo) -> Response<Corpo> {
    let mut resposta = Response::new(corpo);
    *resposta.status_mut() = status;
    // O app de mesa pede de `file://` e o do navegador de outro endereço: os dois são "de fora".
    let cabecalhos = resposta.headers_mut();
    for (nome, valor) in [
        ("access-control-allow-origin", "*"),
        (
            "access-control-allow-headers",
            "content-type, x-sessao, x-servidor",
        ),
        ("access-control-allow-methods", "GET, POST, PATCH, OPTIONS"),
    ] {
        cabecalhos.insert(nome, HeaderValue::from_static(valor));
    }
    resposta
}

fn em_json(status: StatusCode, valor: &Value) -> Response<Corpo> {
    let mut resposta = responder(status, Corpo::Pronto(valor.to_string().into()));
    let cabecalhos = resposta.headers_mut();
    cabecalhos.insert("content-type", HeaderValue::from_static("application/json"));
    if status == StatusCode::PAYLOAD_TOO_LARGE {
        cabecalhos.insert("connection", HeaderValue::from_static("close"));
    }
    resposta
}

fn nao_encontrado() -> Response<Corpo> {
    em_json(StatusCode::NOT_FOUND, &json!({ "error": "não encontrado" }))
}

async fn entregar_arquivo(central: &Central, nome: &str) -> Response<Corpo> {
    let nome = percent_encoding::percent_decode_str(nome).decode_utf8_lossy();
    let Some(tipo) = arquivos::tipo_do_nome(&nome) else {
        return nao_encontrado();
    };
    // O nome é o hash do conteúdo: o que está neste endereço nunca muda.
    let guarda = "public, max-age=31536000, immutable";
    entregar(&central.ajustes.arquivos.join(&*nome), tipo, guarda).await
}

/// Um instalador da lista de versões.
async fn entregar_instalador(central: &Arc<Central>, nome: &str) -> Response<Corpo> {
    let nome = percent_encoding::percent_decode_str(nome)
        .decode_utf8_lossy()
        .into_owned();
    let achado = central
        .a_parte(move |c| Ok(versoes::instalador(&c.ajustes.atualizacoes, &nome)))
        .await;
    match achado {
        Ok(Some(caminho)) => entregar(&caminho, arquivos::OCTETOS, "no-cache").await,
        _ => nao_encontrado(),
    }
}

/// `/baixar`, para mandar a quem ainda não tem o app: leva ao instalador do sistema da pessoa.
async fn mandar_baixar(central: &Arc<Central>, cabecalhos: &HeaderMap) -> Response<Corpo> {
    let navegador = cabecalhos
        .get("user-agent")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_owned();
    let nome = central
        .a_parte(move |c| {
            Ok(versoes::para_o_navegador(
                &c.ajustes.atualizacoes,
                &navegador,
            ))
        })
        .await;
    let onde = nome.ok().flatten().map(|n| {
        let n = percent_encoding::utf8_percent_encode(&n, percent_encoding::NON_ALPHANUMERIC);
        HeaderValue::from_str(&format!("/atualizacao/{n}"))
    });
    let Some(Ok(onde)) = onde else {
        let aviso = "O SAGA FORCE é para computador: abra este endereço num Windows.";
        let mut resposta = responder(StatusCode::OK, Corpo::Pronto(aviso.into()));
        resposta.headers_mut().insert(
            "content-type",
            HeaderValue::from_static("text/plain; charset=utf-8"),
        );
        return resposta;
    };
    let mut resposta = responder(StatusCode::FOUND, Corpo::Pronto(Bytes::new()));
    resposta.headers_mut().insert("location", onde);
    resposta
}

async fn entregar(caminho: &Path, tipo: &'static str, guarda: &'static str) -> Response<Corpo> {
    let Ok(arquivo) = tokio::fs::File::open(caminho).await else {
        return nao_encontrado();
    };
    let tamanho = match arquivo.metadata().await {
        Ok(dados) if dados.is_file() => dados.len(),
        _ => return nao_encontrado(),
    };
    let corpo = Corpo::Arquivo {
        arquivo,
        falta: tamanho,
        pedaco: Vec::new(),
    };
    let mut resposta = responder(StatusCode::OK, corpo);
    let cabecalhos = resposta.headers_mut();
    cabecalhos.insert("content-length", HeaderValue::from(tamanho));
    cabecalhos.insert("content-type", HeaderValue::from_static(tipo));
    cabecalhos.insert("cache-control", HeaderValue::from_static(guarda));
    if tipo == arquivos::OCTETOS {
        cabecalhos.insert(
            "content-disposition",
            HeaderValue::from_static("attachment"),
        );
    }
    resposta
}

// --- a conversa ---------------------------------------------------------------------------------

async fn atender(
    central: Arc<Central>,
    pedido: Request<Incoming>,
) -> Result<Response<Corpo>, Erro> {
    let (partes, corpo) = pedido.into_parts();
    let caminho = partes.uri.path();
    if partes.method == Method::OPTIONS {
        return Ok(responder(
            StatusCode::NO_CONTENT,
            Corpo::Pronto(Bytes::new()),
        ));
    }
    if caminho == "/health" {
        let vivo = json!({ "ok": true, "email": central.correio.ligado() });
        return Ok(em_json(StatusCode::OK, &vivo));
    }
    if let Some(nome) = caminho
        .strip_prefix("/arquivos/")
        .filter(|_| partes.method == Method::GET)
    {
        return Ok(entregar_arquivo(&central, nome).await);
    }
    if let Some(nome) = caminho
        .strip_prefix("/atualizacao/")
        .filter(|_| partes.method == Method::GET)
    {
        return Ok(entregar_instalador(&central, nome).await);
    }
    if caminho == "/baixar" && partes.method == Method::GET {
        return Ok(mandar_baixar(&central, &partes.headers).await);
    }

    let chave = format!("{} {caminho}", partes.method);
    let mut pedido = Pedido {
        consulta: partes.uri.query().unwrap_or("").to_owned(),
        cabecalhos: partes.headers,
        corpo: Some(corpo),
        prazo: Instant::now() + PRAZO_DO_PEDIDO,
    };
    let resposta = match rotas::chamar(&chave, &central, &mut pedido).await {
        Ok(Some(valor)) => em_json(StatusCode::OK, &valor),
        Ok(None) => nao_encontrado(),
        Err(Erro::Recusa(r)) => em_json(
            StatusCode::from_u16(r.status).unwrap_or(StatusCode::BAD_REQUEST),
            &json!({ "error": r.mensagem, "tipo": r.tipo }),
        ),
        Err(Erro::Derrubar) => return Err(Erro::Derrubar),
        Err(e) => {
            avisar(&format!("{chave} {e}"));
            em_json(
                StatusCode::INTERNAL_SERVER_ERROR,
                &json!({ "error": "erro no servidor" }),
            )
        }
    };
    pedido.escoar();
    Ok(resposta)
}

/// Atende para sempre, uma tarefa por conexão.
pub async fn servir(porta: TcpListener, central: Arc<Central>) {
    loop {
        let Ok((conexao, _)) = porta.accept().await else {
            // Acabaram os descritores, ou a pessoa desistiu no meio: tentar de novo em seguida.
            tokio::time::sleep(Duration::from_millis(50)).await;
            continue;
        };
        let _ = conexao.set_nodelay(true);
        let central = central.clone();
        tokio::spawn(async move {
            let servico = service_fn(move |pedido| atender(central.clone(), pedido));
            // O erro daqui é de quem fechou o app no meio de um pedido, e não diz nada a ninguém.
            let _ = http1::Builder::new()
                .timer(TokioTimer::new())
                .header_read_timeout(ESPERA_DO_CABECALHO)
                .serve_connection(TokioIo::new(conexao), servico)
                .await;
        });
    }
}

pub async fn abrir_porta(escuta: &str, porta: u16) -> std::io::Result<(TcpListener, SocketAddr)> {
    let aberta = TcpListener::bind((escuta, porta)).await?;
    let endereco = aberta.local_addr()?;
    Ok((aberta, endereco))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn corpo_vazio_vale_um_objeto_vazio_e_so_objeto_serve() {
        assert_eq!(ler_json("").unwrap(), json!({}));
        assert_eq!(
            ler_json(r#"{"a":[1,{"b":"]"}]}"#).unwrap()["a"][1]["b"],
            "]"
        );
        for torto in ["null", "[]", "5", "\"a\"", "{", "{\"a\":}", "{\"a\":\"\\"] {
            assert!(ler_json(torto).is_err(), "{torto}");
        }
    }

    #[test]
    fn o_fundo_demais_vira_nada_e_o_resto_fica() {
        let fundo = "[".repeat(20_000) + &"]".repeat(20_000);
        let lido = ler_json(&format!(r#"{{"a":{fundo},"b":"[["}}"#)).unwrap();
        assert_eq!(lido["b"], "[[");
        let raso = "[".repeat(98) + &"]".repeat(98);
        let texto = format!(r#"{{"a":{raso}}}"#);
        assert_eq!(amansar(&texto), texto);
        assert!(ler_json(&format!(r#"{{"a":{}"#, "[".repeat(300))).is_err());
    }

    #[test]
    fn meio_emoji_nao_derruba_o_pedido() {
        let lido = ler_json(r#"{"a":"x\ud83dy","b":"\ud83d\ude00","c":"\ude00","d":"\\ud83d"}"#);
        assert_eq!(
            lido.unwrap(),
            json!({"a": "x\u{fffd}y", "b": "😀", "c": "\u{fffd}", "d": "\\ud83d"})
        );
    }
}
