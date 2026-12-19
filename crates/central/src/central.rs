//! O servidor por dentro: o banco e tudo o que vive só na memória. Há um só, e cada pedido recebe uma
//! referência dele.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde::Serialize;

use crate::ajustes::Ajustes;
use crate::banco::{self, Banco, Db};
use crate::contas::Anotadas;
use crate::digitando;
use crate::email::Correio;
use crate::erro::{Erro, Res};
use crate::livekit::LiveKit;
use crate::musica::Filas;
use crate::notas;
use crate::plataforma;
use crate::presenca::Atividades;
use crate::registro::{avisar, dizer};
use crate::relogio::{MINUTO, agora};

/// Para onde um moderador moveu alguém. O app da pessoa vem buscar e entra sozinho na outra sala.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Movimento {
    pub sala: i64,
    #[serde(rename = "salaNome")]
    pub sala_nome: String,
    #[serde(rename = "servidorId")]
    pub servidor: i64,
    pub por: String,
    #[serde(skip)]
    pub em: i64,
}

pub struct Central {
    pub ajustes: Ajustes,
    pub banco: Banco,
    /// O servidor "de casa": o primeiro, que nasce com a Saga.
    pub casa: i64,
    pub anotadas: Anotadas,
    pub atividades: Atividades,
    pub digitando: digitando::Registro,
    pub filas: Filas,
    pub correio: Correio,
    pub livekit: LiveKit,
    movimentos: Mutex<HashMap<i64, Movimento>>,
    porta_da_senha: tokio::sync::Mutex<()>,
}

impl Central {
    pub fn abrir(ajustes: Ajustes) -> Res<Arc<Self>> {
        let db = banco::abrir(&ajustes.banco)?;
        let casa =
            banco::garantir_servidor(&db, &ajustes.nome_do_servidor, &ajustes.salas_iniciais)?;
        plataforma::garantir_dono_da_saga(&db, &ajustes.dono)?;
        notas::garantir_sala(&db, casa)?;
        Ok(Arc::new(Central {
            banco: Banco::novo(db),
            casa,
            anotadas: Anotadas::default(),
            atividades: Atividades::default(),
            digitando: digitando::Registro::default(),
            filas: Filas::default(),
            correio: Correio::novo(&ajustes.resend, &ajustes.email_de, &ajustes.resend_url),
            livekit: LiveKit::novo(ajustes.livekit.clone()),
            movimentos: Mutex::default(),
            porta_da_senha: tokio::sync::Mutex::default(),
            ajustes,
        }))
    }

    pub fn db(&self) -> MutexGuard<'_, Db> {
        self.banco.usar()
    }

    /// Roda o que calcula senha, fora da linha de execução do servidor e um de cada vez. Um de cada
    /// vez porque conferir um código e contar o erro são dois passos: em paralelo, dezenas de palpites
    /// seriam conferidos antes de o primeiro erro contar.
    pub async fn com_senha<T: Send + 'static>(
        self: &Arc<Self>,
        fazer: impl FnOnce(&Central) -> Res<T> + Send + 'static,
    ) -> Res<T> {
        let _vez = self.porta_da_senha.lock().await;
        self.a_parte(fazer).await
    }

    /// Roda o que bloqueia (rede, disco) fora da linha de execução do servidor.
    pub async fn a_parte<T: Send + 'static>(
        self: &Arc<Self>,
        fazer: impl FnOnce(&Central) -> Res<T> + Send + 'static,
    ) -> Res<T> {
        let central = self.clone();
        tokio::task::spawn_blocking(move || fazer(&central))
            .await
            .map_err(|e| Erro::Interno(e.to_string()))?
    }

    fn movimentos(&self) -> MutexGuard<'_, HashMap<i64, Movimento>> {
        self.movimentos
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    pub fn anotar_movimento(&self, usuario: i64, movimento: Movimento) {
        self.movimentos().insert(usuario, movimento);
    }

    /// Serve uma vez só, e por um minuto: mover alguém ontem não pode puxá-lo hoje.
    pub fn levar_movimento(&self, usuario: i64) -> Option<Movimento> {
        self.movimentos()
            .remove(&usuario)
            .filter(|m| agora() - m.em <= MINUTO)
    }

    /// Busca os Releases e escreve na sala o que falta. Sem rede, tenta de novo na próxima.
    pub async fn cuidar_das_notas(self: &Arc<Self>) {
        let publicou = self
            .a_parte(|c| {
                let lancamentos = notas::buscar_lancamentos()?;
                notas::publicar(&c.db(), c.casa, &lancamentos, agora())
            })
            .await;
        match publicou {
            Ok(0) => {}
            Ok(n) => dizer(&format!(
                "notas de versão: {n} publicada(s) na sala \"{}\"",
                notas::NOME_DA_SALA
            )),
            Err(e) => avisar(&format!("notas de versão: {e}")),
        }
    }
}
