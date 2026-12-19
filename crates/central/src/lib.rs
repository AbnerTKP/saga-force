//! O servidor do SAGA FORCE: o da Saga em Node, sem os jogos, sobre o mesmo banco e com a mesma API.
//!
//! Três camadas, e cada uma só conhece a de baixo: `rotas` fala HTTP e não sabe SQL; os módulos de
//! regra (`membros`, `salas`, `mensagens`…) não sabem HTTP; `repositorios` só sabe SQL.

pub mod ajustes;
pub mod amigos;
pub mod arquivos;
pub mod banco;
pub mod cargos;
pub mod categorias;
pub mod central;
pub mod codigos;
pub mod conferir;
pub mod contas;
pub mod conversas;
pub mod digitando;
pub mod email;
pub mod enquadramento;
pub mod erro;
pub mod giphy;
pub mod http;
pub mod js;
pub mod livekit;
pub mod membros;
pub mod mensagens;
pub mod migracoes;
pub mod musica;
pub mod notas;
pub mod participantes;
pub mod permissoes;
pub mod pix;
pub mod plataforma;
pub mod presenca;
pub mod rede;
pub mod registro;
pub mod relatos;
pub mod relogio;
pub mod repositorios;
pub mod rotas;
pub mod salas;
pub mod servidores;
pub mod sons;
pub mod versoes;
