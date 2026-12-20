//! A call: LiveKit, microfone, tela e som do computador. Não sabe de janela: quem desenha lê o
//! [`Estado`] e os quadros da [`Vitrine`], e manda o que quer pela [`Call`].

mod assistindo;
mod ator;
mod camera;
mod conexao;
mod diario;
mod eco;
mod fala;
#[cfg(target_os = "macos")]
mod licenca;
#[cfg(target_os = "macos")]
mod mac;
mod microfone;
mod musica;
mod som_do_pc;
mod soundboard;
mod tela;
mod vitrine;

use nucleo::{
    conexao::Conexao,
    qualidade::Qualidade,
    som::{AjustesDoMicrofone, Volumes},
};
use som::{Saida, Som};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};
use tokio::sync::{mpsc, watch};

pub use camera::{AparelhoDeCamera, cameras};
pub use microfone::Medida;
pub use musica::Tocador;
pub use tela::{Fonte, Fotografo, Miniatura, TipoDeFonte, fontes};
pub use vitrine::{Onde, Quadro, Vitrine};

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
    /// Um som do soundboard que eu soltei está tocando.
    pub som_tocando: bool,
    /// O bot de música, quando é este app que toca.
    pub musica: Tocador,
    /// Por que a minha voz não está saindo, quando o aparelho não abre.
    pub sem_microfone: Option<String>,
    /// A identidade de quem eu escolhi assistir.
    pub assistindo: Option<String>,
    /// O que não deu certo, para mostrar a quem usa. Some quando a próxima coisa dá.
    pub aviso: Option<String>,
    /// A call acabou sem ninguém pedir: vale tentar voltar.
    pub caiu: bool,
    /// Quantas vezes se tentou entrar, dando certo ou não. Uma recusa rápida passa por `Entrando` sem que
    /// quem olha de vez em quando perceba.
    pub tentativas: u32,
    /// Quantas vezes o servidor da Saga mandou perguntar se há uma ordem para mim, como a de trocar de
    /// sala.
    pub chamados: u32,
}

/// De onde vem e para onde vai o som da call.
#[derive(Clone)]
pub enum Aparelhos {
    /// O microfone do computador e a saída de som do app, com o cancelamento de eco entre os dois.
    DoComputador(Saida),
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
    /// Liga com a câmera de tal id, ou com a do sistema; `None` desliga.
    Camera(Option<Option<String>>),
    AjustarMicrofone(AjustesDoMicrofone),
    MedirMicrofone(bool),
    Volumes(Volumes),
    TocarSom(Som),
    PararSom,
    PrepararMusica,
    TocarMusica(musica::Pedido),
    CalarMusica,
    PararMusica,
}

/// Uma vitrine por câmera ligada, pela identidade de quem aparece nela.
#[derive(Clone, Default)]
pub(crate) struct Cameras(Arc<Mutex<BTreeMap<String, Arc<Vitrine>>>>);

impl Cameras {
    pub(crate) fn de(&self, identidade: &str) -> Arc<Vitrine> {
        let mut todas = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        todas.entry(identidade.to_owned()).or_default().clone()
    }

    pub(crate) fn esvaziar(&self) {
        // Ficam no lugar: quem as desenha pode ser o mesmo na próxima sala.
        let todas = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        for vitrine in todas.values() {
            vitrine.esvaziar();
        }
    }
}

/// A alça da call. Largá-la sai da sala.
pub struct Call {
    comandos: mpsc::UnboundedSender<Comando>,
    estado: watch::Receiver<Estado>,
    vitrine: Arc<Vitrine>,
    cameras: Cameras,
    medida: watch::Receiver<Option<Medida>>,
    conexao: watch::Receiver<Conexao>,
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
        let cameras = Cameras::default();
        let (mede, medida) = watch::channel(None);
        let (le, conexao) = watch::channel(Conexao::default());
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("call")
            .enable_all()
            .build()?;
        let (mostra, mostram) = (vitrine.clone(), cameras.clone());
        let fio = std::thread::Builder::new()
            .name("call".into())
            .spawn(move || {
                let contam = ator::Contam { avisa, mede, le };
                let ator = ator::Ator::novo(aparelhos, contam, mostra, mostram);
                runtime.block_on(ator.rodar(recebidos));
            })?;
        Ok(Self {
            comandos,
            estado,
            vitrine,
            cameras,
            medida,
            conexao,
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

    /// Liga a câmera escolhida, ou a do sistema.
    pub fn ligar_camera(&self, qual: Option<String>) {
        self.mandar(Comando::Camera(Some(qual)));
    }

    pub fn desligar_camera(&self) {
        self.mandar(Comando::Camera(None));
    }

    /// A imagem da câmera de alguém da call, inclusive a minha. Só chega quadro enquanto quem
    /// desenha disser em que espaço ela cabe.
    pub fn camera(&self, identidade: &str) -> Arc<Vitrine> {
        self.cameras.de(identidade)
    }

    pub fn ajustar_microfone(&self, ajustes: AjustesDoMicrofone) {
        self.mandar(Comando::AjustarMicrofone(ajustes));
    }

    /// Liga o medidor da tela de ajustes. Fora da call, é o que abre o microfone.
    pub fn medir_microfone(&self, sim: bool) {
        self.mandar(Comando::MedirMicrofone(sim));
    }

    /// Como vai o caminho até o servidor da voz. Fora da call, vazia.
    pub fn conexao(&self) -> watch::Receiver<Conexao> {
        self.conexao.clone()
    }

    /// O que o medidor mostra, umas vinte vezes por segundo enquanto está ligado.
    pub fn medida(&self) -> watch::Receiver<Option<Medida>> {
        self.medida.clone()
    }

    pub fn volumes(&self, volumes: Volumes) {
        self.mandar(Comando::Volumes(volumes));
    }

    /// Solta um som para a call inteira. Só um toca por vez.
    pub fn tocar_som(&self, som: Som) {
        self.mandar(Comando::TocarSom(som));
    }

    pub fn parar_som(&self) {
        self.mandar(Comando::PararSom);
    }

    /// Põe a faixa da música na call antes de haver música: quem ouve só a recebe depois de saber
    /// dela, e perderia o começo.
    pub fn preparar_musica(&self) {
        self.mandar(Comando::PrepararMusica);
    }

    /// Toca este arquivo para a call inteira, a partir deste ponto.
    pub fn tocar_musica(&self, arquivo: PathBuf, uid: String, de: Duration) {
        self.mandar(Comando::TocarMusica(musica::Pedido { arquivo, uid, de }));
    }

    /// Para a música e deixa a faixa, para a próxima.
    pub fn calar_musica(&self) {
        self.mandar(Comando::CalarMusica);
    }

    /// Para a música e tira a faixa dela da call.
    pub fn parar_musica(&self) {
        self.mandar(Comando::PararMusica);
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
