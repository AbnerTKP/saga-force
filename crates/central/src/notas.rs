//! A sala das notas de versão, que o próprio servidor escreve a partir da lista de versões.

use std::collections::HashSet;

use crate::banco::Db;
use crate::erro::Res;
use crate::js;
use crate::relogio::{DIA, HORA};
use crate::repositorios::{mensagens as tabela_de_mensagens, salas as tabela_de_salas};
use crate::versoes::Versao;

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

/// O calendário gregoriano contado de março, para o dia a mais do ano bissexto cair no fim.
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

/// Como a Saga escrevia: "v1.0.0 — 13 de out. de 2026", e uma linha por mudança.
fn texto(v: &Versao) -> String {
    let mudancas: Vec<String> = v.notas.iter().map(|n| format!("• {n}")).collect();
    let quando = por_extenso(v.em);
    format!("v{} — {quando}\n\n{}", v.versao, mudancas.join("\n"))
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

/// Escreve na sala as que faltam, e diz quantas. Versão sem nota não é notícia.
pub fn publicar(db: &Db, servidor: i64, versoes: &[Versao]) -> Res<usize> {
    let sala = garantir_sala(db, servidor)?;
    let ja = ja_publicadas(db, sala)?;
    let faltam: Vec<_> = versoes
        .iter()
        .filter(|v| !v.notas.is_empty() && !ja.contains(&format!("v{}", v.versao)))
        .collect();
    for v in &faltam {
        tabela_de_mensagens::inserir_da_saga(db, sala, &texto(v), v.em)?;
    }
    Ok(faltam.len())
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::relogio::MINUTO;

    fn versao(versao: &str, em: i64, notas: &[&str]) -> Versao {
        Versao {
            versao: versao.into(),
            em,
            notas: notas.iter().map(|n| (*n).to_owned()).collect(),
            arquivos: Default::default(),
        }
    }

    #[test]
    fn a_data_e_a_de_sao_paulo() {
        const DE_1_DE_MARCO: i64 = 1_772_334_000_000;
        assert_eq!(por_extenso(1_791_915_600_000), "13 de out. de 2026");
        assert_eq!(por_extenso(DE_1_DE_MARCO), "1 de mar. de 2026");
        let ainda_ontem = DE_1_DE_MARCO - MINUTO;
        assert_eq!(por_extenso(ainda_ontem), "28 de fev. de 2026");
        assert_eq!(por_extenso(1_835_438_400_000), "29 de fev. de 2028");
        assert_eq!(por_extenso(0), "31 de dez. de 1969");
    }

    #[test]
    fn publicar_de_novo_nao_repete() {
        let db = crate::banco::abrir(":memory:").unwrap();
        let servidor = crate::banco::garantir_servidor(&db, "Saga", &["Geral".to_owned()]).unwrap();
        let mut todas = vec![
            versao("1.0.0", 1_791_915_600_000, &["Chegou", "Outra coisa"]),
            versao("1.0.1", 1_791_915_600_001, &[]),
        ];
        assert_eq!(publicar(&db, servidor, &todas).unwrap(), 1);
        assert_eq!(publicar(&db, servidor, &todas).unwrap(), 0);
        todas.push(versao("1.1.0", 1_791_915_600_002, &["Mais uma"]));
        assert_eq!(publicar(&db, servidor, &todas).unwrap(), 1);
        let sala = garantir_sala(&db, servidor).unwrap();
        let textos = tabela_de_mensagens::textos_da_sala(&db, sala).unwrap();
        assert_eq!(textos.len(), 2);
        assert_eq!(
            textos[0],
            "v1.0.0 — 13 de out. de 2026\n\n• Chegou\n• Outra coisa"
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
