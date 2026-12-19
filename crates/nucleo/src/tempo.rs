//! Datas, durações e tamanhos como o app os escreve.

use chrono::{DateTime, Datelike, Days, Local, NaiveDate};

const MESES: [&str; 12] = [
    "jan.", "fev.", "mar.", "abr.", "mai.", "jun.", "jul.", "ago.", "set.", "out.", "nov.", "dez.",
];

const MINUTO: i64 = 60_000;
const HORA: i64 = 60 * MINUTO;

pub fn agora() -> i64 {
    Local::now().timestamp_millis()
}

fn local(ms: i64) -> DateTime<Local> {
    DateTime::from_timestamp_millis(ms)
        .unwrap_or_default()
        .with_timezone(&Local)
}

/// O dia no calendário deste computador.
pub fn dia(ms: i64) -> NaiveDate {
    local(ms).date_naive()
}

pub fn hora(ms: i64) -> String {
    local(ms).format("%H:%M").to_string()
}

pub fn data(ms: i64) -> String {
    local(ms).format("%d/%m/%Y").to_string()
}

/// "Hoje", "Ontem" ou "8 de set.", com o ano quando não é este.
pub fn rotulo_do_dia(quando: NaiveDate, hoje: NaiveDate) -> String {
    if quando == hoje {
        return "Hoje".into();
    }
    if Some(quando) == hoje.checked_sub_days(Days::new(1)) {
        return "Ontem".into();
    }
    let mes = MESES[quando.month0() as usize];
    let dia = quando.day();
    if quando.year() == hoje.year() {
        format!("{dia} de {mes}")
    } else {
        format!("{dia} de {mes} de {}", quando.year())
    }
}

/// "8 de set. de 2026".
pub fn por_extenso(ms: i64) -> String {
    let dia = dia(ms);
    let mes = MESES[dia.month0() as usize];
    format!("{} de {mes} de {}", dia.day(), dia.year())
}

pub fn ha_quanto_tempo(desde: i64, agora: i64) -> String {
    let passou = agora - desde;
    if passou < MINUTO {
        return "agora há pouco".into();
    }
    if passou < HORA {
        return format!("há {} min", passou / MINUTO);
    }
    let (horas, minutos) = (passou / HORA, passou % HORA / MINUTO);
    if horas < 10 && minutos > 0 {
        format!("há {horas} h {minutos} min")
    } else if horas < 48 {
        format!("há {horas} h")
    } else {
        format!("há {} dias", horas / 24)
    }
}

/// "há 5 min", "ontem": quando foi uma coisa que já passou.
pub fn faz_quanto(quando: i64, agora: i64) -> String {
    let passou = agora - quando;
    let rotulo = rotulo_do_dia(dia(quando), dia(agora));
    if passou < MINUTO {
        "agora há pouco".into()
    } else if passou < HORA {
        format!("há {} min", passou / MINUTO)
    } else if rotulo == "Hoje" {
        format!("há {} h", passou / HORA)
    } else {
        rotulo.to_lowercase()
    }
}

/// `3:07` ou `1:02:03`.
pub fn duracao(segundos: f64) -> String {
    let s = segundos.max(0.) as u64;
    let (h, m, s) = (s / 3600, s % 3600 / 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

pub fn peso(bytes: u64) -> String {
    const UNIDADES: [&str; 4] = ["B", "KB", "MB", "GB"];
    let (mut n, mut i) = (bytes as f64, 0);
    while n >= 1024. && i < UNIDADES.len() - 1 {
        n /= 1024.;
        i += 1;
    }
    let casas = usize::from(i > 0 && n < 10.);
    format!("{n:.casas$} {}", UNIDADES[i]).replace('.', ",")
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_dia_se_le_como_se_fala() {
        let d = |a, m, d| NaiveDate::from_ymd_opt(a, m, d).unwrap();
        let hoje = d(2026, 1, 1);
        assert_eq!(rotulo_do_dia(hoje, hoje), "Hoje");
        assert_eq!(rotulo_do_dia(d(2025, 12, 31), hoje), "Ontem");
        assert_eq!(rotulo_do_dia(d(2025, 12, 30), hoje), "30 de dez. de 2025");
        assert_eq!(rotulo_do_dia(d(2026, 9, 8), d(2026, 12, 18)), "8 de set.");
    }

    #[test]
    fn tempos_e_tamanhos() {
        assert_eq!(ha_quanto_tempo(0, 30_000), "agora há pouco");
        assert_eq!(ha_quanto_tempo(0, 12 * MINUTO), "há 12 min");
        assert_eq!(ha_quanto_tempo(0, 2 * HORA + 5 * MINUTO), "há 2 h 5 min");
        assert_eq!(ha_quanto_tempo(0, 72 * HORA), "há 3 dias");
        assert_eq!(duracao(187.), "3:07");
        assert_eq!(duracao(3723.), "1:02:03");
        assert_eq!(peso(900), "900 B");
        assert_eq!(peso(1536), "1,5 KB");
        assert_eq!(peso(20 * 1024 * 1024), "20 MB");
    }
}
