//! A sala das notas de versão, que a própria Saga escreve a partir dos Releases do GitHub.

use std::collections::HashSet;
use std::time::Duration;

use serde_json::Value;

use crate::banco::Db;
use crate::erro::{Erro, Res};
use crate::js;
use crate::rede;
use crate::relogio::{DIA, HORA, MINUTO};
use crate::repositorios::{mensagens as tabela_de_mensagens, salas as tabela_de_salas};

const RELEASES: &str = "https://api.github.com/repos/AbnerTKP/saga/releases?per_page=100";
pub const NOME_DA_SALA: &str = "notas-da-versão";
const PAPEL: &str = "notas";

pub fn garantir_sala(db: &Db, servidor: i64) -> Res<i64> {
    if let Some(id) = tabela_de_salas::com_o_papel(db, servidor, PAPEL)? {
        return Ok(id);
    }
    if let Some(id) = tabela_de_salas::por_nome(db, servidor, NOME_DA_SALA)? {
        tabela_de_salas::virar_sala_de_notas(db, id, PAPEL)?;
        return Ok(id);
    }
    Ok(tabela_de_salas::inserir(
        db,
        servidor,
        NOME_DA_SALA,
        "texto",
        -1,
        Some(PAPEL),
    )?)
}

/// `2026-10-13T18:20:00Z`, o único formato em que o GitHub escreve a hora.
fn ler_data(iso: &str) -> Option<i64> {
    let (data, hora) = iso.strip_suffix('Z')?.split_once('T')?;
    let numeros = |texto: &str, entre: char| -> Option<[i64; 3]> {
        let partes: Vec<i64> = texto
            .split(entre)
            .map(|p| p.split('.').next().unwrap_or("").parse().ok())
            .collect::<Option<_>>()?;
        partes.try_into().ok()
    };
    let [ano, mes, dia] = numeros(data, '-')?;
    let [horas, minutos, segundos] = numeros(hora, ':')?;
    if !(1..=12).contains(&mes) || !(1..=31).contains(&dia) {
        return None;
    }
    Some(dias_desde_1970(ano, mes, dia) * DIA + horas * HORA + minutos * MINUTO + segundos * 1000)
}

/// O calendário gregoriano contado de março, para o dia a mais do ano bissexto cair no fim.
fn dias_desde_1970(ano: i64, mes: i64, dia: i64) -> i64 {
    let ano = if mes <= 2 { ano - 1 } else { ano };
    let seculos = ano.div_euclid(400);
    let no_ciclo = ano.rem_euclid(400);
    let no_ano = (153 * ((mes + 9) % 12) + 2) / 5 + dia - 1;
    seculos * 146_097 + no_ciclo * 365 + no_ciclo / 4 - no_ciclo / 100 + no_ano - 719_468
}

fn data_de(dias: i64) -> (i64, usize, i64) {
    let dias = dias + 719_468;
    let seculos = dias.div_euclid(146_097);
    let d = dias.rem_euclid(146_097);
    let no_ciclo = (d - d / 1460 + d / 36_524 - d / 146_096) / 365;
    let no_ano = d - (365 * no_ciclo + no_ciclo / 4 - no_ciclo / 100);
    let m = (5 * no_ano + 2) / 153;
    let dia = no_ano - (153 * m + 2) / 5 + 1;
    let mes = if m < 10 { m + 3 } else { m - 9 };
    let ano = seculos * 400 + no_ciclo + i64::from(mes <= 2);
    (ano, mes as usize, dia)
}

/// "13 de out. de 2026", no horário de São Paulo, que não tem horário de verão desde 2019.
fn por_extenso(ms: i64) -> String {
    const MESES: [&str; 12] = [
        "jan.", "fev.", "mar.", "abr.", "mai.", "jun.", "jul.", "ago.", "set.", "out.", "nov.",
        "dez.",
    ];
    let (ano, mes, dia) = data_de((ms - 3 * HORA).div_euclid(DIA));
    format!("{dia} de {} de {ano}", MESES[mes - 1])
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Versao {
    pub tag: String,
    /// Nada quando o GitHub não diz a data.
    pub em: Option<i64>,
    pub mudancas: Vec<String>,
}

impl Versao {
    pub fn texto(&self) -> String {
        let cabeca = match self.em {
            Some(em) => format!("{} — {}", self.tag, por_extenso(em)),
            None => self.tag.clone(),
        };
        let mudancas: Vec<String> = self.mudancas.iter().map(|m| format!("• {m}")).collect();
        format!("{cabeca}\n\n{}", mudancas.join("\n"))
    }
}

/// O que está entre `<!-- nome -->`, com os espaços que houver.
fn marca(texto: &str, nome: &str) -> Option<(usize, usize)> {
    let mut de = 0;
    while let Some(abre) = texto[de..].find("<!--").map(|i| i + de) {
        let dentro = abre + 4;
        let fecha = texto[dentro..].find("-->")? + dentro;
        if js::aparar(&texto[dentro..fecha]) == nome {
            return Some((abre, fecha + 3));
        }
        de = dentro;
    }
    None
}

/// Só o que está entre as marcas: o resto do Release é como instalar, igual em toda versão.
pub fn mudancas_do_corpo(corpo: &str) -> Vec<String> {
    let Some((_, comeco)) = marca(corpo, "mudancas") else {
        return Vec::new();
    };
    let Some((fim, _)) = marca(&corpo[comeco..], "/mudancas") else {
        return Vec::new();
    };
    corpo[comeco..comeco + fim]
        .split('\n')
        .map(|linha| {
            let linha = js::aparar(linha);
            js::aparar(linha.strip_prefix(['-', '*']).unwrap_or(linha)).to_owned()
        })
        .filter(|l| !l.is_empty())
        .collect()
}

/// As que ainda não foram contadas, da mais velha para a mais nova.
pub fn versoes_que_faltam(lancamentos: &[Value], ja: &HashSet<String>) -> Vec<Versao> {
    let texto = |r: &Value, chave: &str| r.get(chave).and_then(Value::as_str).map(str::to_owned);
    let mut faltam: Vec<Versao> = lancamentos
        .iter()
        .filter(|r| !js::verdade(r.get("draft")) && !js::verdade(r.get("prerelease")))
        .filter_map(|r| {
            let tag = texto(r, "tag_name").filter(|t| !t.is_empty() && !ja.contains(t))?;
            let mudancas = mudancas_do_corpo(&texto(r, "body").unwrap_or_default());
            (!mudancas.is_empty()).then(|| Versao {
                tag,
                em: texto(r, "published_at").as_deref().and_then(ler_data),
                mudancas,
            })
        })
        .collect();
    faltam.reverse();
    faltam
}

/// As versões que já têm mensagem na sala, lidas do começo de cada uma.
fn ja_publicadas(db: &Db, sala: i64) -> Res<HashSet<String>> {
    Ok(tabela_de_mensagens::textos_da_sala(db, sala)?
        .iter()
        .filter_map(|texto| texto.split(|c: char| c == '—' || js::espaco(c)).next())
        .filter(|t| {
            t.strip_prefix('v')
                .is_some_and(|n| n.starts_with(|c: char| c.is_ascii_digit()))
        })
        .map(str::to_owned)
        .collect())
}

pub fn buscar_lancamentos() -> Res<Vec<Value>> {
    let resposta = rede::buscar(RELEASES, Duration::from_secs(30), None).map_err(Erro::Interno)?;
    if !resposta.deu_certo() {
        return Err(Erro::Interno(format!(
            "GitHub respondeu {}",
            resposta.status
        )));
    }
    match resposta.json() {
        Some(Value::Array(lancamentos)) => Ok(lancamentos),
        _ => Err(Erro::Interno("o GitHub não mandou uma lista".to_owned())),
    }
}

/// Quantas versões entraram na sala.
pub fn publicar(db: &Db, servidor: i64, lancamentos: &[Value], agora: i64) -> Res<usize> {
    let sala = garantir_sala(db, servidor)?;
    let faltam = versoes_que_faltam(lancamentos, &ja_publicadas(db, sala)?);
    for v in &faltam {
        tabela_de_mensagens::inserir_da_saga(db, sala, &v.texto(), v.em.unwrap_or(agora))?;
    }
    Ok(faltam.len())
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    const CORPO: &str = "## O que mudou\n<!-- mudancas -->\n- A call não cai mais\n*  Outra coisa\n\n\
                         <!-- /mudancas -->\n---\n- Baixe o instalador";

    fn lancamento(tag: &str, quando: &str) -> Value {
        json!({"tag_name": tag, "published_at": quando, "body": CORPO})
    }

    #[test]
    fn so_conta_o_que_esta_entre_as_marcas() {
        assert_eq!(
            mudancas_do_corpo(CORPO),
            ["A call não cai mais", "Outra coisa"]
        );
        assert!(mudancas_do_corpo("- sem marca").is_empty());
        assert!(mudancas_do_corpo("<!-- mudancas -->\n- sem fim").is_empty());
        assert!(mudancas_do_corpo("").is_empty());
    }

    #[test]
    fn a_data_e_a_de_sao_paulo() {
        let dia = |iso: &str| ler_data(iso).map(por_extenso);
        assert_eq!(
            dia("2026-10-13T18:20:00Z").as_deref(),
            Some("13 de out. de 2026")
        );
        assert_eq!(
            dia("2026-03-01T02:59:59Z").as_deref(),
            Some("28 de fev. de 2026"),
            "ainda é ontem lá"
        );
        assert_eq!(
            dia("2028-02-29T12:00:00.5Z").as_deref(),
            Some("29 de fev. de 2028")
        );
        assert_eq!(
            dia("2027-01-01T03:00:00Z").as_deref(),
            Some("1 de jan. de 2027")
        );
        assert_eq!(dia("ontem"), None);
        assert_eq!(ler_data("1970-01-01T00:00:01Z"), Some(1000));
        assert_eq!(ler_data("2026-10-13T18:20:00Z"), Some(1_791_915_600_000));
    }

    #[test]
    fn da_mais_velha_para_a_mais_nova_e_sem_rascunho() {
        let mut rascunho = lancamento("v9.9.9", "2026-01-01T00:00:00Z");
        rascunho["draft"] = json!(true);
        let todos = [
            lancamento("v0.3.0", "2026-03-03T12:00:00Z"),
            rascunho,
            json!({"tag_name": "v0.2.1", "body": "sem marcas"}),
            lancamento("v0.2.0", "2026-02-02T12:00:00Z"),
            lancamento("v0.1.0", "2026-01-01T12:00:00Z"),
        ];
        let ja = HashSet::from(["v0.1.0".to_owned()]);
        let tags: Vec<String> = versoes_que_faltam(&todos, &ja)
            .into_iter()
            .map(|v| v.tag)
            .collect();
        assert_eq!(tags, ["v0.2.0", "v0.3.0"]);
    }

    #[test]
    fn publicar_de_novo_nao_repete() {
        let db = crate::banco::abrir(":memory:").unwrap();
        let servidor = crate::banco::garantir_servidor(&db, "Saga", &["Geral".to_owned()]).unwrap();
        let todos = [
            lancamento("v0.2.0", "2026-02-02T12:00:00Z"),
            lancamento("v0.1.0", "2026-01-01T12:00:00Z"),
        ];
        assert_eq!(publicar(&db, servidor, &todos, 0).unwrap(), 2);
        assert_eq!(publicar(&db, servidor, &todos, 0).unwrap(), 0);
        let sala = garantir_sala(&db, servidor).unwrap();
        let textos = tabela_de_mensagens::textos_da_sala(&db, sala).unwrap();
        assert_eq!(
            textos[0],
            "v0.1.0 — 1 de jan. de 2026\n\n• A call não cai mais\n• Outra coisa"
        );
    }

    #[test]
    fn a_sala_de_mesmo_nome_vira_a_das_notas() {
        let db = crate::banco::abrir(":memory:").unwrap();
        let servidor = crate::banco::garantir_servidor(&db, "Saga", &[]).unwrap();
        let antes =
            tabela_de_salas::inserir(&db, servidor, NOME_DA_SALA, "texto", 4, None).unwrap();
        assert_eq!(garantir_sala(&db, servidor).unwrap(), antes);
        assert_eq!(garantir_sala(&db, servidor).unwrap(), antes);
        let sala = tabela_de_salas::buscar(&db, servidor, antes)
            .unwrap()
            .unwrap();
        assert!(sala.de_notas() && sala.ordem == -1);
    }
}
