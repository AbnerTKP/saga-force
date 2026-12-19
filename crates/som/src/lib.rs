//! O som do computador: decodificar arquivos, misturar o que toca e falar com os aparelhos. Não sabe
//! de call nem de janela.
//!
//! Aqui dentro tudo é a 48 kHz, estéreo, com as amostras dos dois lados intercaladas.

mod aparelhos;
mod decodifica;
mod filtro;
mod mesa;
mod portao;
mod reamostra;
mod saida;

pub use aparelhos::{Aparelho, Captura, entradas, saidas};
pub use decodifica::{Erro, Leitor, Som};
pub use filtro::Filtro;
pub use portao::{PISO, Portao, db_do_porcento, nivel, porcento_do_db};
pub use saida::{Fonte, Saida, Tocando};

pub const TAXA: u32 = 48_000;
pub const CANAIS: usize = 2;
/// Quantas amostras de cada lado cabem em dez milissegundos, que é o passo de tudo aqui.
pub const BLOCO: usize = TAXA as usize / 100;
