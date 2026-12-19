//! Há quanto tempo ninguém mexe no computador, no Linux. Cada ambiente conta de um jeito: o X11 responde
//! a quem perguntar; o Wayland só avisa quem ficou escutando; e o GNOME, que não avisa, responde pelo
//! D-Bus.

use std::{
    process::{Command, Stdio},
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError},
    thread,
    time::{Duration, Instant},
};
use wayland_client::{
    Connection, Dispatch, QueueHandle, delegate_noop,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{wl_registry::WlRegistry, wl_seat::WlSeat},
};
use wayland_protocols::ext::idle_notify::v1::client::{
    ext_idle_notification_v1::{Event, ExtIdleNotificationV1},
    ext_idle_notifier_v1::ExtIdleNotifierV1,
};
use x11rb::{connection::Connection as _, protocol::screensaver::ConnectionExt as _};

/// Com quanto tempo sem ninguém o Wayland avisa. Antes disso, conta como gente no computador.
const AVISA: Duration = Duration::from_secs(60);

pub fn parado_ha() -> Option<Duration> {
    static VIGIA: OnceLock<Option<Vigia>> = OnceLock::new();
    if std::env::var_os("WAYLAND_DISPLAY").is_none() {
        return no_x11();
    }
    // O X11 de dentro do Wayland não serve: não vê quem mexe nas janelas dos outros.
    match VIGIA.get_or_init(|| Vigia::novo(AVISA)) {
        Some(vigia) => Some(vigia.parado_ha()),
        None => no_gnome(),
    }
}

fn no_x11() -> Option<Duration> {
    let (conexao, tela) = x11rb::connect(None).ok()?;
    let raiz = conexao.setup().roots.get(tela)?.root;
    let resposta = conexao.screensaver_query_info(raiz).ok()?.reply().ok()?;
    Some(Duration::from_millis(resposta.ms_since_user_input.into()))
}

fn no_gnome() -> Option<Duration> {
    const QUEM: &str = "org.gnome.Mutter.IdleMonitor";
    let onde = "/org/gnome/Mutter/IdleMonitor/Core";
    let saida = Command::new("busctl")
        .args(["--user", "call", QUEM, onde, QUEM, "GetIdletime"])
        .stdin(Stdio::null())
        .output()
        .ok()?;
    ler(&String::from_utf8_lossy(&saida.stdout))
}

/// O `busctl` responde o tipo e o número: `t 1234`.
fn ler(resposta: &str) -> Option<Duration> {
    let ms = resposta.trim().strip_prefix("t ")?.parse().ok()?;
    Some(Duration::from_millis(ms))
}

type Desde = Arc<Mutex<Option<Instant>>>;

fn trancar(desde: &Desde) -> MutexGuard<'_, Option<Instant>> {
    desde.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Escuta o Wayland enquanto o app viver.
struct Vigia(Desde);

impl Vigia {
    /// `None` quando o ambiente não sabe avisar.
    fn novo(avisa: Duration) -> Option<Self> {
        let conexao = Connection::connect_to_env().ok()?;
        let (globais, mut fila) = registry_queue_init::<Ouvinte>(&conexao).ok()?;
        let daqui = fila.handle();
        let assento: WlSeat = globais.bind(&daqui, 1..=1, ()).ok()?;
        let avisador: ExtIdleNotifierV1 = globais.bind(&daqui, 1..=1, ()).ok()?;
        avisador.get_idle_notification(avisa.as_millis() as u32, &assento, &daqui, ());

        let desde = Desde::default();
        let mut ouvinte = Ouvinte {
            desde: desde.clone(),
            avisa,
        };
        thread::Builder::new()
            .name("alguém aí".into())
            .spawn(move || {
                while fila.blocking_dispatch(&mut ouvinte).is_ok() {}
                // O ambiente se foi: ninguém fica ausente para sempre por isso.
                *trancar(&ouvinte.desde) = None;
            })
            .ok()?;
        Some(Self(desde))
    }

    fn parado_ha(&self) -> Duration {
        trancar(&self.0).map_or(Duration::ZERO, |desde| desde.elapsed())
    }
}

struct Ouvinte {
    /// Quando mexeram pela última vez, se o ambiente já avisou que não há ninguém.
    desde: Desde,
    avisa: Duration,
}

impl Dispatch<ExtIdleNotificationV1, ()> for Ouvinte {
    fn event(
        ouvinte: &mut Self,
        _: &ExtIdleNotificationV1,
        evento: Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        *trancar(&ouvinte.desde) = match evento {
            Event::Idled => Instant::now().checked_sub(ouvinte.avisa),
            _ => None,
        };
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for Ouvinte {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as wayland_client::Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(Ouvinte: ignore WlSeat);
delegate_noop!(Ouvinte: ExtIdleNotifierV1);

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn le_a_resposta_do_gnome() {
        assert_eq!(ler("t 61500\n"), Some(Duration::from_millis(61_500)));
        assert_eq!(ler("Call failed: no such name"), None);
    }

    /// Numa sessão em que ninguém mexe, o tempo tem de andar.
    #[test]
    #[ignore = "precisa de uma sessão gráfica sem ninguém mexendo"]
    fn sem_ninguem_o_tempo_anda() {
        let medir: Box<dyn Fn() -> Duration> = if std::env::var_os("WAYLAND_DISPLAY").is_some() {
            let vigia = Vigia::novo(Duration::from_secs(1)).expect("o Wayland não sabe avisar");
            assert_eq!(vigia.parado_ha(), Duration::ZERO);
            Box::new(move || vigia.parado_ha())
        } else {
            Box::new(|| no_x11().expect("o X11 não respondeu"))
        };
        thread::sleep(Duration::from_secs(3));
        let um = medir();
        thread::sleep(Duration::from_secs(2));
        let outro = medir();
        println!("{um:?} e, dois segundos depois, {outro:?}");
        assert!(um > Duration::from_secs(1));
        assert!((outro - um).abs_diff(Duration::from_secs(2)) < Duration::from_millis(300));
    }
}
