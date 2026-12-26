//! O processo: uma janela por tela, o estado do Sway, os grupos das áreas, a config e o tema.
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gtk4::prelude::*;
use gtk4::{gdk, gio, glib};
use swaydesk_common::{config, resident};
use swaydesk_topbar_logic::state::State;
use swaydesk_topbar_logic::{layout, modules, style};
use swaydesk_tray::Host;

use crate::bar::{Runners, Window};
use crate::runner::Runner;
use crate::{areas, sway, warn};

/// Uma escrita da config traz vários avisos, e o arquivo pode estar vazio no primeiro
const SETTLE: Duration = Duration::from_millis(150);

pub struct App {
    main_loop: glib::MainLoop,
    failed: Cell<bool>,
    /// O SIGUSR1 alterna
    hidden: Cell<bool>,
    windows: RefCell<Vec<(gdk::Monitor, Window)>>,
    /// As das telas que saíram, para as próximas
    spare: RefCell<Vec<Window>>,
    /// Os blocos das janelas, os da última config que se leu inteira
    blocks: RefCell<Option<[Vec<&'static str>; 3]>>,
    /// Os módulos dos blocos de agora
    runners: RefCell<Runners>,
    /// As telas ainda sem nome, já com quem avise
    nameless: RefCell<Vec<gdk::Monitor>>,
    state: RefCell<State>,
    /// A bandeja, a mesma para todas as janelas; sem barramento, a barra segue sem ela
    tray: Option<Rc<Host>>,
    groups: RefCell<Vec<(String, usize)>>,
    groups_file: Option<PathBuf>,
    watcher: RefCell<Option<Rc<sway::Watcher>>>,
    monitors: RefCell<Vec<gio::FileMonitor>>,
    rebuilding: Cell<bool>,
    /// Uma mudança da config à espera do SETTLE
    config_changed: Cell<bool>,
    provider: gtk4::CssProvider,
}

fn css() -> String {
    let config = config::load();
    let blocks = format!("{}{}{}", style::MODULES, areas::CSS, swaydesk_tray::CSS);
    let blocks = swaydesk_common::tokens::expand_for(&blocks, config.look());
    format!("{}{}{blocks}", swaydesk_ui::theme_css(), style::base(&config))
}

/// Chama `changed` quando o arquivo muda, aparece ou é trocado por outro.
fn watch_file(path: &std::path::Path, changed: impl Fn() + 'static) -> Option<gio::FileMonitor> {
    let monitor = gio::File::for_path(path).monitor_file(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE);
    match monitor {
        Ok(monitor) => {
            monitor.connect_changed(move |_, _, _, _| changed());
            Some(monitor)
        }
        Err(err) => {
            warn(&format!("could not watch {}: {err}", path.display()));
            None
        }
    }
}

fn tray() -> Option<Rc<Host>> {
    match gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) {
        Ok(bus) => Some(Host::new(bus)),
        Err(err) => {
            warn(&format!("no tray without the session bus: {err}"));
            None
        }
    }
}

impl App {
    pub fn start(main_loop: glib::MainLoop) -> Option<Rc<App>> {
        let display = gdk::Display::default()?;
        let provider = gtk4::CssProvider::new();
        let initial = css();
        provider.load_from_string(&initial);
        gtk4::style_context_add_provider_for_display(&display, &provider, gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION);
        let groups_file = std::env::var("SWAYSOCK")
            .ok()
            .map(|sock| swaydesk_workspaces_logic::state_file(&resident::runtime_dir(), &sock));
        let app = Rc::new(App {
            main_loop,
            failed: Cell::new(false),
            hidden: Cell::new(false),
            windows: RefCell::new(Vec::new()),
            spare: RefCell::new(Vec::new()),
            blocks: RefCell::new(None),
            runners: RefCell::new(Runners::new()),
            nameless: RefCell::new(Vec::new()),
            state: RefCell::new(State::default()),
            tray: tray(),
            groups: RefCell::new(Vec::new()),
            groups_file,
            watcher: RefCell::new(None),
            monitors: RefCell::new(Vec::new()),
            rebuilding: Cell::new(false),
            config_changed: Cell::new(false),
            provider,
        });
        swaydesk_ui::live::follow_palette(&app.provider, initial, css);
        app.follow_files();
        // Antes das janelas: sem quem o trate, o sinal encerraria a barra
        let weak = Rc::downgrade(&app);
        glib::unix_signal_add_local(libc::SIGUSR1, move || {
            let Some(app) = weak.upgrade() else { return glib::ControlFlow::Break };
            app.toggle();
            glib::ControlFlow::Continue
        });
        let weak = Rc::downgrade(&app);
        display.monitors().connect_items_changed(move |_, _, _, _| {
            if let Some(app) = weak.upgrade() {
                app.schedule_rebuild();
            }
        });
        app.read_groups();
        app.rebuild();
        let (weak, ended) = (Rc::downgrade(&app), Rc::downgrade(&app));
        let watcher = sway::watch(
            move |state| {
                if let Some(app) = weak.upgrade() {
                    app.state.borrow_mut().replace(state);
                    app.show();
                }
            },
            // Quem reabre (ou não, com o Sway fora) é o laço que abriu a barra
            move || {
                if let Some(app) = ended.upgrade() {
                    app.failed.set(true);
                    app.main_loop.quit();
                }
            },
        );
        match watcher {
            Ok(watcher) => *app.watcher.borrow_mut() = Some(watcher),
            Err(err) => {
                warn(&format!("swaymsg: {err}"));
                return None;
            }
        }
        Some(app)
    }

    pub fn failed(&self) -> bool {
        self.failed.get()
    }

    /// A config (quais blocos) e os grupos das áreas; o CSS é do follow_palette.
    fn follow_files(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        let config = watch_file(&config::path(), move || {
            if let Some(app) = weak.upgrade().filter(|app| !app.config_changed.replace(true)) {
                let weak = Rc::downgrade(&app);
                glib::timeout_add_local_once(SETTLE, move || {
                    if let Some(app) = weak.upgrade() {
                        app.config_changed.set(false);
                        app.schedule_rebuild();
                    }
                });
            }
        });
        let weak = Rc::downgrade(self);
        let groups = self.groups_file.as_ref().and_then(|file| {
            watch_file(file, move || {
                if let Some(app) = weak.upgrade() {
                    app.read_groups();
                    app.show();
                }
            })
        });
        self.monitors.borrow_mut().extend(config.into_iter().chain(groups));
    }

    fn read_groups(&self) {
        let text = self.groups_file.as_ref().and_then(|file| std::fs::read_to_string(file).ok()).unwrap_or_default();
        *self.groups.borrow_mut() = swaydesk_workspaces_logic::groups_of(&text);
    }

    fn schedule_rebuild(self: &Rc<Self>) {
        if self.rebuilding.replace(true) {
            return;
        }
        let weak = Rc::downgrade(self);
        glib::idle_add_local_once(move || {
            if let Some(app) = weak.upgrade() {
                app.rebuild();
            }
        });
    }

    /// Os blocos da config de agora; True se mudaram.
    fn read_blocks(&self) -> bool {
        let checkupdates = glib::find_program_in_path("checkupdates").is_some();
        let readable = config::file_is_readable(&config::path());
        layout::refresh(&mut self.blocks.borrow_mut(), readable, &config::load(), checkupdates)
    }

    /// Acerta as janelas com as telas e a config: a que já existe fica, e só se enche de novo se os blocos mudaram.
    fn rebuild(self: &Rc<Self>) {
        self.rebuilding.set(false);
        let Some(display) = gdk::Display::default() else { return };
        let changed = self.read_blocks();
        // Sempre há blocos depois do read_blocks
        let Some(blocks) = self.blocks.borrow().clone() else { return };
        if changed {
            self.start_modules(&blocks);
        }
        let list = display.monitors();
        let monitors: Vec<gdk::Monitor> = (0..list.n_items()).filter_map(|i| list.item(i)).filter_map(|m| m.downcast().ok()).collect();
        let mut old = Vec::new();
        for (monitor, mut window) in std::mem::take(&mut *self.windows.borrow_mut()) {
            if monitors.contains(&monitor) {
                old.push((monitor, window));
            } else {
                window.retire();
                self.spare.borrow_mut().push(window);
            }
        }
        let mut windows = Vec::new();
        for monitor in monitors {
            if let Some(at) = old.iter().position(|(m, _)| *m == monitor) {
                let (monitor, mut window) = old.swap_remove(at);
                if changed {
                    window.fill(&blocks, &self.runners.borrow(), self.tray.as_ref());
                }
                windows.push((monitor, window));
            } else if let Some(output) = monitor.connector() {
                let mut window = self.spare.borrow_mut().pop().unwrap_or_else(Window::new);
                window.put_on(&monitor, &output);
                window.fill(&blocks, &self.runners.borrow(), self.tray.as_ref());
                window.set_shown(!self.hidden.get());
                windows.push((monitor, window));
            } else {
                self.wait_for_name(&monitor);
            }
        }
        *self.windows.borrow_mut() = windows;
        self.show();
    }

    /// Os programas dos módulos à vista: os que saíram param, os novos começam, os outros seguem.
    fn start_modules(&self, blocks: &[Vec<&'static str>; 3]) {
        let mut runners = self.runners.borrow_mut();
        let shown = |id: &str| blocks.iter().flatten().any(|shown| *shown == id);
        runners.retain(|id, _| shown(id));
        for spec in modules::SPECS.iter().filter(|spec| shown(spec.id)) {
            if !runners.contains_key(spec.id) {
                if let Some(runner) = Runner::start(spec) {
                    runners.insert(spec.id, runner);
                }
            }
        }
    }

    fn toggle(&self) {
        let hidden = !self.hidden.get();
        self.hidden.set(hidden);
        if let Some(host) = &self.tray {
            host.close_menu("bar hidden");
        }
        for (_, window) in self.windows.borrow().iter() {
            window.set_shown(!hidden);
        }
    }

    /// Numa tela recém-ligada o nome pode chegar depois.
    fn wait_for_name(self: &Rc<Self>, monitor: &gdk::Monitor) {
        if self.nameless.borrow().contains(monitor) {
            return;
        }
        self.nameless.borrow_mut().push(monitor.clone());
        let weak = Rc::downgrade(self);
        monitor.connect_connector_notify(move |_| {
            if let Some(app) = weak.upgrade() {
                app.schedule_rebuild();
            }
        });
    }

    fn show(&self) {
        let (state, groups) = (self.state.borrow(), self.groups.borrow());
        for (_, window) in self.windows.borrow().iter() {
            window.update(&state, &groups);
        }
    }
}
