//! O servidor da Saga de hoje, num banco vazio que some no fim.

use serde_json::Value;
use servidor::Servidor;
use std::{
    net::TcpListener,
    path::PathBuf,
    process::{Child, Command, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};

/// Onde a call mora. Sem um LiveKit de verdade, um endereço que ninguém atende.
pub struct LiveKit {
    pub url: String,
    pub chave: String,
    pub segredo: String,
}

pub struct Saga {
    processo: Child,
    pasta: PathBuf,
    pub base: String,
}

impl Saga {
    pub fn subir(livekit: &LiveKit) -> Self {
        let fonte =
            std::env::var("SAGA_LEGACY").expect("diga em SAGA_LEGACY onde está o server da Saga");
        // O cargo roda o teste na pasta da crate; o caminho se dá a partir da raiz.
        let fonte = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(fonte);
        let porta = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let pasta = std::env::temp_dir().join(format!("saga-force-teste-{}", std::process::id()));
        std::fs::create_dir_all(&pasta).unwrap();
        let processo = Command::new("node")
            .arg("index.mjs")
            .current_dir(fonte)
            .env("PORT", porta.to_string())
            .env("BANCO", pasta.join("banco.db"))
            .env("ARQUIVOS", pasta.join("arquivos"))
            .env("SEM_NOTAS", "1")
            .env("LIVEKIT_API_KEY", &livekit.chave)
            .env("LIVEKIT_API_SECRET", &livekit.segredo)
            .env("LIVEKIT_HOST", livekit.url.replacen("ws", "http", 1))
            .env("LIVEKIT_PUBLIC_URL", &livekit.url)
            .env_remove("RESEND_KEY")
            .env_remove("GIPHY_KEY")
            .env_remove("DONO")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("o Node precisa estar instalado");
        let saga = Self {
            processo,
            pasta,
            base: format!("http://127.0.0.1:{porta}"),
        };
        let limite = Instant::now() + Duration::from_secs(20);
        while Servidor::novo(&saga.base)
            .salas(&Default::default(), &Default::default())
            .is_err_and(|e| e.codigo.is_none())
        {
            assert!(Instant::now() < limite, "o servidor da Saga não respondeu");
            sleep(Duration::from_millis(100));
        }
        saga
    }

    /// O que o cliente ainda não faz, um teste pode pedir direto.
    #[allow(dead_code)]
    pub fn postar(&self, rota: &str, sessao: &str, corpo: Value) -> Value {
        ureq::post(format!("{}{rota}", self.base))
            .header("x-sessao", sessao)
            .send_json(corpo)
            .unwrap()
            .body_mut()
            .read_json()
            .unwrap()
    }
}

impl Drop for Saga {
    fn drop(&mut self) {
        let _ = self.processo.kill();
        let _ = self.processo.wait();
        let _ = std::fs::remove_dir_all(&self.pasta);
    }
}
