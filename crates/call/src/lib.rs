//! A call: LiveKit, microfone, tela e som do computador. Não sabe de janela: quem desenha lê o
//! [`Estado`] e os quadros da [`Vitrine`], e manda o que quer pela [`Call`].

mod ator;
mod som_do_pc;
mod tela;
mod vitrine;

use nucleo::qualidade::Qualidade;
use std::sync::Arc;
use tokio::sync::{mpsc, watch};

pub use tela::{Fonte, TipoDeFonte, fontes};
pub use vitrine::{Quadro, Vitrine};

#[derive(Debug, Clone, Default, PartialEq)]
pub enum Situacao {
    #[default]
    Fora,
    Entrando,
    Dentro,
    /// A conexão caiu e o LiveKit está voltando sozinho.
    Voltando,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Pessoa {
    pub identidade: String,
    pub nome: String,
    pub eu: bool,
    pub mudo: bool,
    pub surdo: bool,
    pub falando: bool,
    pub transmitindo: bool,
    pub camera: bool,
    /// A identidade de quem esta pessoa está assistindo.
    pub assistindo: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Estado {
    pub situacao: Situacao,
    /// Eu primeiro, depois por nome.
    pub pessoas: Vec<Pessoa>,
    pub microfone: bool,
    pub surdo: bool,
    pub transmitindo: bool,
    pub camera: bool,
    /// A identidade de quem eu escolhi assistir.
    pub assistindo: Option<String>,
    /// O que não deu certo, para mostrar a quem usa. Some quando a próxima coisa dá.
    pub aviso: Option<String>,
    /// A call acabou sem ninguém pedir: vale tentar voltar.
    pub caiu: bool,
}

/// De onde vem e para onde vai o som da call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aparelhos {
    /// O microfone e a saída do computador, com o cancelamento de eco do WebRTC entre os dois.
    DoComputador,
    /// Nada toca e nada é gravado: um tom no lugar da voz. Para os testes.
    DeMentira,
}

#[derive(Debug)]
enum Comando {
    Entrar {
        url: String,
        token: String,
    },
    Sair,
    Microfone(bool),
    Surdo(bool),
    Assistir(Option<String>),
    Transmitir {
        fonte: Fonte,
        qualidade: Qualidade,
        som: bool,
    },
    PararDeTransmitir,
}

/// A alça da call. Largá-la sai da sala.
pub struct Call {
    comandos: mpsc::UnboundedSender<Comando>,
    estado: watch::Receiver<Estado>,
    vitrine: Arc<Vitrine>,
    fio: Option<std::thread::JoinHandle<()>>,
}

impl Call {
    pub fn nova(aparelhos: Aparelhos) -> std::io::Result<Self> {
        // As dependências trazem duas bibliotecas de criptografia, e o rustls não escolhe sozinho:
        // sem esta linha, entrar em qualquer call segura quebra. Já escolhida antes, fica a outra.
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        let (comandos, recebidos) = mpsc::unbounded_channel();
        let (avisa, estado) = watch::channel(Estado {
            microfone: true,
            ..Default::default()
        });
        let vitrine = Arc::new(Vitrine::default());
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("call")
            .enable_all()
            .build()?;
        let mostra = vitrine.clone();
        let fio = std::thread::Builder::new()
            .name("call".into())
            .spawn(move || {
                runtime.block_on(ator::rodar(aparelhos, recebidos, avisa, mostra));
            })?;
        Ok(Self {
            comandos,
            estado,
            vitrine,
            fio: Some(fio),
        })
    }

    pub fn entrar(&self, url: &str, token: &str) {
        self.mandar(Comando::Entrar {
            url: url.into(),
            token: token.into(),
        });
    }

    pub fn sair(&self) {
        self.mandar(Comando::Sair);
    }

    pub fn microfone(&self, aberto: bool) {
        self.mandar(Comando::Microfone(aberto));
    }

    /// Surdo não ouve ninguém, e por isso também não fala: como na Saga.
    pub fn surdo(&self, surdo: bool) {
        self.mandar(Comando::Surdo(surdo));
    }

    pub fn assistir(&self, identidade: Option<String>) {
        self.mandar(Comando::Assistir(identidade));
    }

    pub fn transmitir(&self, fonte: Fonte, qualidade: Qualidade, som: bool) {
        self.mandar(Comando::Transmitir {
            fonte,
            qualidade,
            som,
        });
    }

    pub fn parar_de_transmitir(&self) {
        self.mandar(Comando::PararDeTransmitir);
    }

    /// O estado de agora, e o aviso de cada mudança (`changed().await`, em qualquer executor).
    pub fn estado(&self) -> watch::Receiver<Estado> {
        self.estado.clone()
    }

    /// Onde chega a imagem da live que se está assistindo.
    pub fn vitrine(&self) -> Arc<Vitrine> {
        self.vitrine.clone()
    }

    /// Sai da sala e espera a despedida chegar: sem isso, quem fecha o app continua na call para
    /// os outros. Depois daqui a alça não faz mais nada.
    pub fn encerrar(&mut self) {
        // Fechar o canal é o que faz o ator acabar.
        let (fechado, _) = mpsc::unbounded_channel();
        self.comandos = fechado;
        if let Some(fio) = self.fio.take() {
            let _ = fio.join();
        }
    }

    fn mandar(&self, comando: Comando) {
        let _ = self.comandos.send(comando);
    }
}

impl Drop for Call {
    fn drop(&mut self) {
        self.encerrar();
    }
}
