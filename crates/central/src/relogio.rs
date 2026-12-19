//! A hora como a Saga a guarda: milissegundos desde 1970.

use std::time::{SystemTime, UNIX_EPOCH};

pub const MINUTO: i64 = 60_000;
pub const HORA: i64 = 60 * MINUTO;
pub const DIA: i64 = 24 * HORA;

pub fn agora() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}
