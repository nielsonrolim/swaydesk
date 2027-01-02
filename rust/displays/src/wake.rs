//! A volta da suspensão com um monitor na segunda placa de vídeo (a lógica está no `resume`): o aviso do logind e as telas de
//! verdade. Em threads próprias, porque a recuperação leva uns 12 segundos com a NVIDIA, e um cabo tirado nesse meio tempo não
//! pode esperar por ela.
use std::sync::mpsc;
use std::time::Duration;

use swaydesk_displays_logic::outputs::Output;
use swaydesk_displays_logic::{plan, resume};

use crate::daemon::{devices, drm_root};
use crate::{given_up, sway, warn};

/// Espera depois de acordar, antes de olhar as telas
const SETTLE: Duration = Duration::from_millis(500);

/// A cada vez que o computador acorda, avisa o serviço (a tampa pode ter mudado enquanto ele dormia) e, com duas placas, cuida do monitor da
/// segunda. Um novo aviso durante a recuperação fica na fila
///
/// O que se manda pelo canal devolvido são monitores pretos cuja energia voltou: só os olha outra vez
pub fn watch(service: mpsc::Sender<sway::Event>, two_cards: bool) -> mpsc::Sender<Check> {
    let (tx, rx) = mpsc::channel::<Check>();
    let (to_service, woke) = (service.clone(), tx.clone());
    std::thread::spawn(move || listen(woke, to_service));
    if !two_cards {
        return tx;
    }
    std::thread::spawn(move || {
        let mut queue = Vec::new();
        // Outra sessão tomou a tela no meio da recuperação: ela recomeça na volta
        let mut interrupted = false;
        loop {
            if queue.is_empty() {
                let Ok(check) = rx.recv() else { return };
                queue.push(check);
            }
            queue.extend(rx.try_iter());
            let recover = |check: &Check| matches!(check, Check::Woke) || interrupted && matches!(check, Check::Back);
            let dark = if queue.iter().any(recover) {
                std::thread::sleep(SETTLE);
                queue.clear();
                while rx.try_recv().is_ok() {}
                let others = |list: &[Output]| plan::other_card_outputs(list, devices().as_deref(), &drm_root());
                // Sem resposta do Sway não se sabe: fica a lista de antes
                let dark = resume::after_sleep(&mut Screens, others, &given_up::dark(), &drm_root());
                interrupted = dark.is_none() || resume::Screens::outputs(&mut Screens).is_none();
                dark
            } else {
                let before = given_up::dark();
                let back = queue.iter().any(|check| matches!(check, Check::Back));
                let asked = |name: &&String| back || queue.iter().any(|check| matches!(check, Check::Powered(names) if names.contains(name)));
                let names: Vec<String> = before.iter().filter(asked).cloned().collect();
                queue.clear();
                if names.is_empty() {
                    continue;
                }
                let still = resume::recheck(&mut Screens, &names);
                queue.extend(rx.try_iter());
                if queue.iter().any(|check| matches!(check, Check::Woke)) {
                    continue; // dormiu no meio: a recuperação é que diz
                }
                still.map(|still| given_up::dark().into_iter().filter(|name| !names.contains(name) || still.contains(name)).collect())
            };
            if dark.is_some_and(|names| given_up::set_dark(&names)) {
                let _ = service.send(sway::Event::Dark);
            }
        }
    });
    tx
}

/// O que conferir nos monitores da segunda placa
pub enum Check {
    /// O computador acordou
    Woke,
    /// A sessão voltou à tela
    Back,
    /// Estes estavam pretos, e a energia deles voltou
    Powered(Vec<String>),
}

/// O PrepareForSleep(false) do logind, e a volta de outra sessão (Ctrl+Alt+F3, trocar de usuário): a tampa pode ter aberto lá, e nem o
/// libinput nem o Sway 1.10 avisam disso. Sem o barramento do sistema, o resto do serviço segue igual
fn listen(tx: mpsc::Sender<Check>, service: mpsc::Sender<sway::Event>) {
    use gtk4::{gio, glib};
    let context = glib::MainContext::new();
    let ran = context.with_thread_default(|| {
        let bus = match gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE) {
            Ok(bus) => bus,
            Err(err) => return warn(&format!("the monitor can't be checked after sleep: {err}")),
        };
        bus.set_exit_on_close(false);
        let (back, check) = (service.clone(), tx.clone());
        #[allow(deprecated)] // como o de baixo
        let _session = bus.signal_subscribe(
            Some("org.freedesktop.login1"),
            Some("org.freedesktop.DBus.Properties"),
            Some("PropertiesChanged"),
            None,
            Some(SESSION),
            gio::DBusSignalFlags::NONE,
            move |bus, _, _, _, _, params| {
                let changed = params.try_child_value(1).is_some_and(|all| glib::VariantDict::new(Some(&all)).contains("Active"));
                if changed && session_active(bus) {
                    // Como um evento das telas: só acende. Com a tampa fechada, o libinput avisa de novo, e o Sway chama o apply
                    let _ = back.send(sway::Event::Output);
                    let _ = check.send(Check::Back);
                }
            },
        );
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
                    let _ = tx.send(Check::Woke);
                    let _ = service.send(sway::Event::Wake);
                }
            },
        );
        glib::MainLoop::new(Some(&context), false).run();
    });
    if let Err(err) = ran {
        warn(&format!("the monitor can't be checked after sleep: {err}"));
    }
}

const SESSION: &str = "org.freedesktop.login1.Session";

/// A sessão deste serviço é a que está na tela? "auto" é a dele ou, num serviço do systemd, a gráfica do usuário. Sem resposta, sim:
/// conferir a tampa à toa não muda nada
fn session_active(bus: &gtk4::gio::DBusConnection) -> bool {
    use gtk4::{gio, glib::prelude::*};
    let asked = (SESSION, "Active").to_variant();
    let path = "/org/freedesktop/login1/session/auto";
    let (name, get) = ("org.freedesktop.login1", "org.freedesktop.DBus.Properties");
    let answer = bus.call_sync(Some(name), path, get, "Get", Some(&asked), None, gio::DBusCallFlags::NONE, 2000, gio::Cancellable::NONE);
    answer.ok().and_then(|value| value.try_child_value(0)?.as_variant()?.get::<bool>()).unwrap_or(true)
}

struct Screens;

impl resume::Screens for Screens {
    /// Com outra sessão na tela não se sabe: a lista do Sway 1.11 fica vazia, e a placa pode estar a mostrar a outra
    fn outputs(&mut self) -> Option<Vec<Output>> {
        use gtk4::gio;
        let here = gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE).map_or(true, |bus| session_active(&bus));
        sway::get_outputs().filter(|list| here && !list.is_empty())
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
