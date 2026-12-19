use crate::{DESINSTALAR, ENCOLHIDO, NOME, saga::Antiga};
use std::{
    ffi::OsString,
    fs, io,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
};
use windows::{
    Win32::{
        Foundation::CloseHandle,
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
                CoTaskMemFree, IPersistFile,
            },
            Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject},
        },
        UI::{
            Shell::{
                FOLDERID_Desktop, FOLDERID_LocalAppData, FOLDERID_Programs, IShellLinkW,
                KF_FLAG_DEFAULT, SHGetKnownFolderPath, ShellLink,
            },
            WindowsAndMessaging::{
                IDYES, MB_ICONERROR, MB_ICONQUESTION, MB_OK, MB_YESNO, MessageBoxW,
            },
        },
    },
    core::{GUID, HSTRING, Interface},
};
use windows_registry::CURRENT_USER;

const PROGRAMA: &str = "SAGA FORCE.exe";
const DO_WINDOWS: &str = r"Software\Microsoft\Windows\CurrentVersion";
/// Onde o Gerenciador de Tarefas anota o que a pessoa desligou.
const APROVADOS: &str = r"Explorer\StartupApproved\Run";

#[derive(Debug)]
pub struct Erro(String);

impl std::fmt::Display for Erro {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Erro {}

impl From<io::Error> for Erro {
    fn from(erro: io::Error) -> Self {
        Self(erro.to_string())
    }
}

impl From<windows::core::Error> for Erro {
    fn from(erro: windows::core::Error) -> Self {
        Self(erro.message())
    }
}

/// Cada lugar em que a instalação escreve.
#[derive(Debug, Clone)]
pub struct Lugar {
    programas: PathBuf,
    mesa: PathBuf,
    menu: PathBuf,
    /// De onde saem as chaves do registro: num ensaio, um canto só dele.
    registro: String,
}

impl Lugar {
    pub fn deste_computador() -> Result<Self, Erro> {
        Ok(Self {
            programas: pasta_conhecida(&FOLDERID_LocalAppData)?.join("Programs"),
            // Pergunta ao Windows porque a área de trabalho de muita gente mora no OneDrive.
            mesa: pasta_conhecida(&FOLDERID_Desktop)?,
            menu: pasta_conhecida(&FOLDERID_Programs)?,
            registro: DO_WINDOWS.into(),
        })
    }

    /// Tudo dentro de uma pasta, e num canto do registro que o Windows não olha.
    pub fn de_ensaio(pasta: &Path) -> Self {
        let nome = pasta.file_name().unwrap_or_default().to_string_lossy();
        Self {
            programas: pasta.join("programas"),
            mesa: pasta.join("mesa"),
            menu: pasta.join("menu"),
            registro: format!(r"Software\SAGA FORCE ensaio\{nome}"),
        }
    }

    pub fn pasta(&self) -> PathBuf {
        self.programas.join(NOME)
    }

    pub fn programa(&self) -> PathBuf {
        self.pasta().join(PROGRAMA)
    }

    /// Se quem pergunta é o programa instalado, e não uma cópia solta ou de desenvolvimento.
    pub fn sou_eu(&self) -> bool {
        let canonico = |c: &Path| c.canonicalize().ok();
        let eu = std::env::current_exe().ok().and_then(|e| canonico(&e));
        eu.is_some() && eu == canonico(&self.programa())
    }

    fn chave(&self, qual: &str) -> String {
        format!(r"{}\{qual}", self.registro)
    }

    // ---- entrar ----

    /// Põe esta versão no lugar da que houver. Diz se é a primeira vez neste computador.
    pub fn instalar(&self, programa: &[u8], versao: &str) -> Result<bool, Erro> {
        let destino = self.programa();
        let primeira = !destino.exists();
        fs::create_dir_all(self.pasta())?;
        self.varrer();

        // Primeiro o novo inteiro ao lado, depois a troca: faltar disco no meio não estraga o velho.
        let novo = destino.with_extension("novo");
        fs::write(&novo, programa)?;
        let velho = self.um_nome_livre();
        if !primeira {
            // Um programa aberto não se apaga, mas muda de nome. Quem o está usando nem percebe.
            fs::rename(&destino, &velho)?;
        }
        if let Err(erro) = fs::rename(&novo, &destino) {
            if !primeira {
                let _ = fs::rename(&velho, &destino);
            }
            return Err(erro.into());
        }
        self.varrer();

        self.registrar(versao, programa.len())?;
        fs::create_dir_all(&self.menu)?;
        atalho(&self.atalho(&self.menu), &destino)?;
        if primeira {
            // Só na primeira: quem apagou o da área de trabalho não o quer de volta a cada versão.
            fs::create_dir_all(&self.mesa)?;
            atalho(&self.atalho(&self.mesa), &destino)?;
            self.abrir_com_o_sistema(self.deve_abrir_sozinho())?;
        }
        Ok(primeira)
    }

    fn atalho(&self, onde: &Path) -> PathBuf {
        onde.join(format!("{NOME}.lnk"))
    }

    fn um_nome_livre(&self) -> PathBuf {
        let base = self.programa();
        (0..)
            .map(|n| base.with_extension(format!("velho{n}")))
            .find(|c| !c.exists())
            .unwrap_or(base)
    }

    /// O que sobrou de trocas passadas. O que ainda estiver aberto fica para a próxima.
    fn varrer(&self) {
        let sobras = self.pasta().read_dir().into_iter().flatten().flatten();
        for sobra in sobras {
            let caminho = sobra.path();
            let fim = caminho.extension().unwrap_or_default().to_string_lossy();
            if fim == "novo" || fim.starts_with("velho") {
                let _ = fs::remove_file(caminho);
            }
        }
    }

    /// Aparece em Aplicativos instalados, com o desinstalar.
    fn registrar(&self, versao: &str, tamanho: usize) -> Result<(), Erro> {
        let programa = self.programa().display().to_string();
        let chave = CURRENT_USER.create(self.chave(&format!(r"Uninstall\{NOME}")))?;
        chave.set_string("DisplayName", NOME)?;
        chave.set_string("DisplayVersion", versao)?;
        chave.set_string("DisplayIcon", format!("{programa},0"))?;
        chave.set_string("Publisher", "TKP")?;
        chave.set_string("InstallLocation", self.pasta().display().to_string())?;
        chave.set_string("UninstallString", format!("\"{programa}\" {DESINSTALAR}"))?;
        chave.set_u32("EstimatedSize", u32::try_from(tamanho / 1024).unwrap_or(0))?;
        chave.set_u32("NoModify", 1)?;
        chave.set_u32("NoRepair", 1)?;
        Ok(())
    }

    // ---- abrir junto com o computador ----

    fn comando_do_arranque(&self) -> String {
        format!("\"{}\" {ENCOLHIDO}", self.programa().display())
    }

    /// Como a Saga, nasce ligado. Quem já tinha desligado nela não quer ligar de novo aqui.
    fn deve_abrir_sozinho(&self) -> bool {
        self.saga_antiga()
            .is_none_or(|_| self.ligado(Antiga::NOME_NO_ARRANQUE))
    }

    /// Escrito no registro, e não desligado à mão no Gerenciador de Tarefas.
    fn ligado(&self, nome: &str) -> bool {
        self.no_arranque(nome).is_some() && !self.desligado_a_mao(nome)
    }

    fn no_arranque(&self, nome: &str) -> Option<String> {
        let chave = CURRENT_USER.open(self.chave("Run")).ok()?;
        chave.get_string(nome).ok()
    }

    fn desligado_a_mao(&self, nome: &str) -> bool {
        let anotado = CURRENT_USER
            .open(self.chave(APROVADOS))
            .and_then(|c| c.get_value(nome));
        // O primeiro byte ímpar é como o Gerenciador de Tarefas marca o que desligou.
        anotado.is_ok_and(|v| v.first().is_some_and(|b| b % 2 == 1))
    }

    pub fn abre_com_o_sistema(&self) -> bool {
        self.no_arranque(NOME) == Some(self.comando_do_arranque()) && !self.desligado_a_mao(NOME)
    }

    pub fn abrir_com_o_sistema(&self, liga: bool) -> Result<(), Erro> {
        if liga {
            esquecer(&self.chave(APROVADOS), NOME);
            let chave = CURRENT_USER.create(self.chave("Run"))?;
            chave.set_string(NOME, self.comando_do_arranque())?;
        } else {
            esquecer(&self.chave("Run"), NOME);
        }
        Ok(())
    }

    // ---- sair ----

    /// Tira o programa, os atalhos e as anotações. A conta e os ajustes ficam, como na Saga: quem
    /// instalar de novo encontra tudo onde deixou.
    pub fn desinstalar(&self) -> Result<(), Erro> {
        // Quem desinstala é o próprio programa, que está aberto: ele muda de casa, e a pasta some.
        let programa = self.programa();
        if programa.exists() {
            let fora = format!("saga-force-{}.velho", std::process::id());
            fs::rename(&programa, std::env::temp_dir().join(fora))?;
        }
        self.varrer();
        let _ = fs::remove_dir(self.pasta());
        for onde in [&self.menu, &self.mesa] {
            let _ = fs::remove_file(self.atalho(onde));
        }
        esquecer(&self.chave("Run"), NOME);
        esquecer(&self.chave(APROVADOS), NOME);
        let _ = CURRENT_USER.remove_tree(self.chave(&format!(r"Uninstall\{NOME}")));
        Ok(())
    }

    // ---- a Saga antiga ----

    pub fn saga_antiga(&self) -> Option<Antiga> {
        Antiga::achar(&self.registro)
    }

    /// Tira a Saga deste computador, pelo desinstalador dela, que deixa os dados no disco. Diz se
    /// havia o que tirar.
    pub fn aposentar_a_saga(&self) -> Result<bool, Erro> {
        let Some(antiga) = self.saga_antiga() else {
            return Ok(false);
        };
        antiga.desinstalar()?;
        // O desinstalador dela não tira esta, e o Windows ficaria procurando um programa que sumiu.
        esquecer(&self.chave("Run"), Antiga::NOME_NO_ARRANQUE);
        Ok(true)
    }
}

/// Apagar o que não existe é já estar apagado.
fn esquecer(chave: &str, nome: &str) {
    if let Ok(chave) = CURRENT_USER.options().read().write().open(chave) {
        let _ = chave.remove_value(nome);
    }
}

fn pasta_conhecida(qual: &GUID) -> Result<PathBuf, Erro> {
    // SAFETY: o Windows devolve um texto terminado em zero, que é copiado antes de ser solto.
    unsafe {
        let texto = SHGetKnownFolderPath(qual, KF_FLAG_DEFAULT, None)?;
        let caminho = OsString::from_wide(texto.as_wide());
        CoTaskMemFree(Some(texto.as_ptr().cast()));
        Ok(caminho.into())
    }
}

fn atalho(onde: &Path, programa: &Path) -> Result<(), Erro> {
    let pasta = programa.parent().unwrap_or(programa);
    // SAFETY: os textos vivem até o fim de cada chamada. Iniciar o COM de novo na mesma linha de
    // execução só conta mais um, e o processo acaba logo depois.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(programa))?;
        link.SetWorkingDirectory(&HSTRING::from(pasta))?;
        link.SetIconLocation(&HSTRING::from(programa), 0)?;
        let arquivo: IPersistFile = link.cast()?;
        arquivo.Save(&HSTRING::from(onde), true)?;
    }
    Ok(())
}

/// Espera um processo terminar, até um limite.
pub fn esperar_fechar(processo: u32, limite: std::time::Duration) {
    let limite = u32::try_from(limite.as_millis()).unwrap_or(u32::MAX);
    // SAFETY: a alça é nossa e se fecha aqui. Processo que já terminou não abre, e não há o que
    // esperar.
    unsafe {
        if let Ok(alca) = OpenProcess(PROCESS_SYNCHRONIZE, false, processo) {
            WaitForSingleObject(alca, limite);
            let _ = CloseHandle(alca);
        }
    }
}

/// Uma caixa do Windows, para quando o app ainda não existe ou já não existe.
pub fn dizer(erro: &str) {
    // SAFETY: os textos vivem até a pessoa fechar a caixa.
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(erro),
            &HSTRING::from(NOME),
            MB_OK | MB_ICONERROR,
        );
    }
}

pub fn perguntar(texto: &str) -> bool {
    // SAFETY: como em `dizer`.
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(texto),
            &HSTRING::from(NOME),
            MB_YESNO | MB_ICONQUESTION,
        ) == IDYES
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use windows_registry::Type;

    /// Um canto só deste teste, que some no fim.
    struct Ensaio(Lugar, PathBuf);

    impl Ensaio {
        fn novo(nome: &str) -> Self {
            let pasta =
                std::env::temp_dir().join(format!("saga-force-{nome}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&pasta);
            Self(Lugar::de_ensaio(&pasta), pasta)
        }

        fn anotar(&self, chave: &str, nome: &str, valor: &str) {
            let chave = CURRENT_USER.create(self.0.chave(chave)).unwrap();
            chave.set_string(nome, valor).unwrap();
        }

        fn anotado(&self, chave: &str, nome: &str) -> Option<String> {
            let chave = CURRENT_USER.open(self.0.chave(chave)).ok()?;
            chave.get_string(nome).ok()
        }

        /// O que o Gerenciador de Tarefas escreve ao desligar (3) e ao ligar (2) um programa.
        fn no_gerenciador(&self, nome: &str, valor: u8) {
            let chave = CURRENT_USER.create(self.0.chave(APROVADOS)).unwrap();
            let valor = [valor, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
            chave.set_bytes(nome, Type::Bytes, &valor).unwrap();
        }
    }

    impl Drop for Ensaio {
        fn drop(&mut self) {
            let _ = CURRENT_USER.remove_tree(&self.0.registro);
            let _ = fs::remove_dir_all(&self.1);
        }
    }

    #[test]
    fn instala_atualiza_e_sai() {
        let e = Ensaio::novo("instala");
        let l = &e.0;
        assert!(l.instalar(b"um", "1.0.0").unwrap());
        assert_eq!(fs::read(l.programa()).unwrap(), b"um");
        assert!(l.atalho(&l.mesa).exists() && l.atalho(&l.menu).exists());
        assert!(l.abre_com_o_sistema());
        let lista = format!(r"Uninstall\{NOME}");
        assert_eq!(e.anotado(&lista, "DisplayVersion").unwrap(), "1.0.0");

        // Apagou o atalho e desligou o arranque: a versão nova respeita os dois.
        fs::remove_file(l.atalho(&l.mesa)).unwrap();
        l.abrir_com_o_sistema(false).unwrap();
        assert!(!l.instalar(b"dois", "1.0.1").unwrap());
        assert_eq!(fs::read(l.programa()).unwrap(), b"dois");
        assert!(!l.atalho(&l.mesa).exists() && !l.abre_com_o_sistema());
        assert_eq!(e.anotado(&lista, "DisplayVersion").unwrap(), "1.0.1");
        assert_eq!(l.pasta().read_dir().unwrap().count(), 1, "sobrou arquivo");

        l.desinstalar().unwrap();
        assert!(!l.pasta().exists() && !l.atalho(&l.menu).exists());
        assert_eq!(e.anotado(&lista, "DisplayName"), None);
        let sobra = format!("saga-force-{}.velho", std::process::id());
        fs::remove_file(std::env::temp_dir().join(sobra)).unwrap();
    }

    #[test]
    fn troca_o_programa_mesmo_aberto() {
        use std::process::{Command, Stdio};
        let e = Ensaio::novo("aberto");
        let l = &e.0;
        // Um programa do Windows que fica esperando o que ler, sem janela nenhuma.
        let sort = fs::read(r"C:\Windows\System32\sort.exe").unwrap();
        l.instalar(&sort, "1.0.0").unwrap();
        let mut aberto = Command::new(l.programa())
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        l.instalar(b"novo", "1.0.1").unwrap();
        assert_eq!(fs::read(l.programa()).unwrap(), b"novo");
        assert!(aberto.try_wait().unwrap().is_none(), "ele continua aberto");
        assert_eq!(l.pasta().read_dir().unwrap().count(), 2);

        let processo = aberto.id();
        drop(aberto.stdin.take());
        esperar_fechar(processo, std::time::Duration::from_secs(10));
        assert!(aberto.try_wait().unwrap().is_some(), "esperou ele fechar");
        l.instalar(b"mais novo", "1.0.2").unwrap();
        assert_eq!(l.pasta().read_dir().unwrap().count(), 1);
    }

    #[test]
    fn quem_desligou_o_arranque_da_saga_nao_o_ganha_de_volta() {
        let e = Ensaio::novo("arranque");
        let l = &e.0;
        fs::create_dir_all(&e.1).unwrap();
        let desinstalador = e.1.join("Uninstall Saga.exe");
        fs::write(&desinstalador, b"").unwrap();
        let saga = format!(r"Uninstall\{}", Antiga::CHAVE);
        e.anotar(&saga, "DisplayName", "Saga 0.83.2");
        let comando = format!("\"{}\" /currentuser", desinstalador.display());
        e.anotar(&saga, "UninstallString", &comando);
        assert!(!l.deve_abrir_sozinho());
        e.anotar("Run", "Saga", "\"Saga.exe\" --ao-iniciar");
        assert!(l.deve_abrir_sozinho());
        e.no_gerenciador("Saga", 3);
        assert!(!l.deve_abrir_sozinho());
        e.no_gerenciador("Saga", 2);
        assert!(l.deve_abrir_sozinho());

        fs::remove_file(desinstalador).unwrap();
        assert!(l.saga_antiga().is_none(), "a Saga já não está aqui");
    }

    #[test]
    fn ligar_desfaz_o_que_o_gerenciador_de_tarefas_desligou() {
        let e = Ensaio::novo("gerenciador");
        let l = &e.0;
        l.abrir_com_o_sistema(true).unwrap();
        e.no_gerenciador(NOME, 3);
        assert!(!l.abre_com_o_sistema());
        l.abrir_com_o_sistema(true).unwrap();
        assert!(l.abre_com_o_sistema());
    }

    #[test]
    fn as_pastas_deste_windows_existem() {
        let l = Lugar::deste_computador().unwrap();
        assert!(l.mesa.is_dir() && l.menu.is_dir());
        assert!(!l.sou_eu());
    }
}
