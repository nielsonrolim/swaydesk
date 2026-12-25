//! Se há alguém usando o computador enquanto a tela em uso está fora: o aviso de inatividade do Wayland (`ext-idle-notify`).
//!
//! Ele só diz que houve uso, ou que parou: nenhuma tecla é lida. Não segura a tela acesa, e só acorda este processo nas passagens entre
//! uso e pausa. Sem o protocolo, ou em erro, ninguém é visto usando.
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::Value;
use swaydesk_workspaces_logic as logic;
use swaydesk_workspaces_logic::{Usage, PAUSE};
use wayland_client::protocol::{wl_registry, wl_seat};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols::ext::idle_notify::v1::client::{ext_idle_notification_v1, ext_idle_notifier_v1};

use crate::sway;

/// A escuta. Ao sair de cena, o `_stop` se fecha, e a thread dela acaba.
pub struct Watch {
    usage: Arc<Mutex<Usage>>,
    _stop: Option<UnixStream>,
}

impl Watch {
    pub fn start() -> Watch {
        let usage = Arc::new(Mutex::new(Usage::default()));
        let stop = UnixStream::pair().ok().and_then(|(ours, theirs)| {
            let usage = usage.clone();
            std::thread::Builder::new().spawn(move || listen(usage, &theirs)).ok()?;
            Some(ours)
        });
        Watch { usage, _stop: stop }
    }

    /// Há alguém usando o computador agora, com a sessão desbloqueada. None se o Sway não respondeu.
    pub fn in_use(&self) -> Option<bool> {
        let (now, slept) = clocks();
        let open = unlocked()?;
        Some(lock(&self.usage).in_use(open, now, slept))
    }

    /// O teclado saiu de `holder` sem ninguém: só janelas que se abriram sozinhas.
    pub fn by_itself(&self, holder: i64, tree: &Value) -> bool {
        lock(&self.usage).by_itself(holder, tree)
    }
}

fn lock(usage: &Mutex<Usage>) -> std::sync::MutexGuard<'_, Usage> {
    usage.lock().unwrap_or_else(|e| e.into_inner())
}

/// Um menu aberto passa por bloqueio: o uso dele não conta.
fn unlocked() -> Option<bool> {
    sway::get("get_tree").map(|tree| logic::has_keyboard(&tree))
}

/// O relógio que para na suspensão, e quanto tempo ela já somou.
fn clocks() -> (Duration, Duration) {
    let read = |id| {
        let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
        // SAFETY: `t` é nosso, e a chamada só escreve nele
        unsafe { libc::clock_gettime(id, &mut t) };
        Duration::new(t.tv_sec.max(0) as u64, t.tv_nsec.clamp(0, 999_999_999) as u32)
    };
    let now = read(libc::CLOCK_MONOTONIC);
    (now, read(libc::CLOCK_BOOTTIME).saturating_sub(now))
}

#[derive(Default)]
struct State {
    seat: Option<wl_seat::WlSeat>,
    notifier: Option<ext_idle_notifier_v1::ExtIdleNotifierV1>,
    usage: Arc<Mutex<Usage>>,
}

fn listen(usage: Arc<Mutex<Usage>>, stop: &UnixStream) {
    let Ok(conn) = Connection::connect_to_env() else { return };
    let mut queue = conn.new_event_queue();
    let qh = queue.handle();
    conn.display().get_registry(&qh, ());
    let mut state = State { usage, ..State::default() };
    if queue.roundtrip(&mut state).is_err() {
        return;
    }
    let (Some(seat), Some(notifier)) = (&state.seat, &state.notifier) else { return };
    // Só a versão 2 tem o aviso que um vídeo ou o café não calam. Na 1, o silêncio não quer dizer uso
    let sure = notifier.version() >= 2;
    let pause = PAUSE.as_millis() as u32;
    let _notification = if sure { notifier.get_input_idle_notification(pause, seat, &qh, ()) } else { notifier.get_idle_notification(pause, seat, &qh, ()) };
    if sure {
        let (now, slept) = clocks();
        let open = unlocked().unwrap_or(false);
        lock(&state.usage).started(open, now, slept);
    }
    while queue.dispatch_pending(&mut state).is_ok() && conn.flush().is_ok() {
        let Some(read) = conn.prepare_read() else { continue };
        let wait = |fd| libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
        let mut fds = [wait(read.connection_fd().as_raw_fd()), wait(stop.as_raw_fd())];
        // SAFETY: `fds` é nosso, com o tamanho dado, e os dois descritores ficam abertos até o fim da chamada
        let ready = unsafe { libc::poll(fds.as_mut_ptr(), 2, -1) };
        if fds[1].revents != 0 {
            return;
        }
        if ready > 0 && read.read().is_err() {
            return;
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, ()> for State {
    fn event(state: &mut Self, registry: &wl_registry::WlRegistry, event: wl_registry::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        if let wl_registry::Event::Global { name, interface, version } = event {
            match interface.as_str() {
                "wl_seat" if state.seat.is_none() => state.seat = Some(registry.bind(name, 1, qh, ())),
                "ext_idle_notifier_v1" => state.notifier = Some(registry.bind(name, version.min(2), qh, ())),
                _ => {}
            }
        }
    }
}

impl Dispatch<ext_idle_notification_v1::ExtIdleNotificationV1, ()> for State {
    fn event(state: &mut Self, _: &ext_idle_notification_v1::ExtIdleNotificationV1, event: ext_idle_notification_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match event {
            ext_idle_notification_v1::Event::Idled => {
                let tree = sway::get("get_tree").unwrap_or_default();
                lock(&state.usage).idled(&tree, clocks().1);
            }
            ext_idle_notification_v1::Event::Resumed => {
                let tree = sway::get("get_tree").unwrap_or_default();
                lock(&state.usage).resumed(&tree, clocks().0);
            }
            _ => {}
        }
    }
}

macro_rules! silent {
    ($($t:ty),*) => {$(
        impl Dispatch<$t, ()> for State {
            fn event(_: &mut Self, _: &$t, _: <$t as Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
        }
    )*};
}
silent!(wl_seat::WlSeat, ext_idle_notifier_v1::ExtIdleNotifierV1);
