//! A volta da suspensão com um monitor na segunda placa de vídeo (a lógica está no `resume`): o aviso do logind e as telas de
//! verdade. Em threads próprias, porque a recuperação leva uns 12 segundos com a NVIDIA, e um cabo tirado nesse meio tempo não
//! pode esperar por ela.
use std::sync::mpsc;
use std::time::Duration;

use swaydesk_displays_logic::outputs::Output;
use swaydesk_displays_logic::{plan, resume};

use crate::daemon::{devices, drm_root};
use crate::{sway, warn};

/// Espera depois de acordar, antes de olhar as telas
const SETTLE: Duration = Duration::from_millis(500);

/// Cuida do monitor da segunda placa a cada vez que o computador acorda. Um novo aviso durante a recuperação fica na fila
pub fn watch() {
    let (tx, rx) = mpsc::channel::<()>();
    std::thread::spawn(move || listen(tx));
    std::thread::spawn(move || {
        while rx.recv().is_ok() {
            std::thread::sleep(SETTLE);
            while rx.try_recv().is_ok() {}
            let others = |list: &[Output]| plan::other_card_outputs(list, devices().as_deref(), &drm_root());
            resume::after_sleep(&mut Screens, others, &drm_root());
        }
    });
}

/// O PrepareForSleep(false) do logind. Sem o barramento do sistema, o resto do serviço segue igual
fn listen(tx: mpsc::Sender<()>) {
    use gtk4::{gio, glib};
    let context = glib::MainContext::new();
    let ran = context.with_thread_default(|| {
        let bus = match gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE) {
            Ok(bus) => bus,
            Err(err) => return warn(&format!("the monitor can't be checked after sleep: {err}")),
        };
        bus.set_exit_on_close(false);
        #[allow(deprecated)] // o signal_subscribe com closure continua o caminho simples no gio 0.20
        let _sleep = bus.signal_subscribe(
            Some("org.freedesktop.login1"),
            Some("org.freedesktop.login1.Manager"),
            Some("PrepareForSleep"),
            Some("/org/freedesktop/login1"),
            None,
            gio::DBusSignalFlags::NONE,
            move |_, _, _, _, _, params| {
                if params.get::<(bool,)>() == Some((false,)) {
                    let _ = tx.send(());
                }
            },
        );
        glib::MainLoop::new(Some(&context), false).run();
    });
    if let Err(err) = ran {
        warn(&format!("the monitor can't be checked after sleep: {err}"));
    }
}

struct Screens;

impl resume::Screens for Screens {
    fn outputs(&mut self) -> Option<Vec<Output>> {
        sway::get_outputs()
    }
    fn run(&mut self, commands: &str) {
        if let Err(err) = sway::run(commands) {
            warn(&format!("after sleep: {err}"));
        }
    }
    fn asleep(&mut self, name: &str) -> bool {
        resume::card_asleep(name, &drm_root())
    }
    fn sleep(&mut self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
    fn log(&mut self, text: &str) {
        warn(text);
    }
}
