//! Onde o SAGA FORCE mora num Windows, e como ele entra, se atualiza e sai. Quem usa é o instalador,
//! e também o app: para abrir junto com o computador, para se desinstalar e para tirar a Saga antiga.
//!
//! Vale só para a conta de quem instala, como a Saga: ninguém precisa de senha de administrador.

#[cfg(windows)]
mod janelas;
#[cfg(windows)]
mod saga;
#[cfg(windows)]
mod tela;

#[cfg(windows)]
pub use janelas::{Erro, Lugar, dizer, esperar_fechar, perguntar};
#[cfg(windows)]
pub use saga::{Antiga, fechar_a_tela_dela, tem_janela};
#[cfg(windows)]
pub use tela::Tela;

pub const NOME: &str = "SAGA FORCE";
/// O que o atalho do arranque passa: ninguém clicou, então a janela vem encolhida.
pub const ENCOLHIDO: &str = "--encolhido";
/// O que a lista de programas do Windows passa ao app.
pub const DESINSTALAR: &str = "--desinstalar";
/// O número de um processo que o instalador espera terminar antes de abrir o app.
pub const ESPERA: &str = "--espera";
