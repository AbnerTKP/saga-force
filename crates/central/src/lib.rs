//! O servidor do SAGA FORCE: o da Saga em Node, sem os jogos, sobre o mesmo banco e com a mesma API.
//!
//! Três camadas, e cada uma só conhece a de baixo: `rotas` fala HTTP e não sabe SQL; os módulos de
//! regra (`membros`, `salas`, `mensagens`…) não sabem HTTP; `repositorios` só sabe SQL.

pub mod banco;
pub mod erro;
pub mod js;
pub mod migracoes;
pub mod relogio;
pub mod repositorios;
