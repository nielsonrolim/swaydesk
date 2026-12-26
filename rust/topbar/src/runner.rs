//! Roda o programa de cada módulo, um processo por módulo e não por tela, e mostra a linha dele em todas as barras.
//!
//! Um programa contínuo escreve uma linha a cada mudança e é reaberto 5 s depois de sair; um com `interval` é rodado de
//! novo a cada tanto. Os filhos morrem com a barra (PDEATHSIG).
use std::cell::{Cell, RefCell};
use std::ffi::{OsStr, OsString};
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::time::Duration;

use gtk4::prelude::*;
use gtk4::{gio, glib};
use swaydesk_common::{paths, renderer, resident};
use swaydesk_topbar_logic::line::{self, Update};
use swaydesk_topbar_logic::lines::Lines;
use swaydesk_topbar_logic::modules::{in_notches, scroll_steps, Spec};

use crate::{sway, warn};

const RESTART: Duration = Duration::from_secs(5);
/// O prazo de um programa que escreve e sai: um preso não pode parar o módulo para sempre
const DEADLINE: &[&str] = &["timeout", "-k", "5", "30"];
/// Entre uma leitura e outra de um programa contínuo: um que escreve sem parar fica à espera no pipe, e a barra o desenha
/// poucas vezes por segundo, sempre com a linha mais nova do que leu
const PAUSE: Duration = Duration::from_millis(100);
const PIECE: usize = 64 * 1024;
/// O que um programa que escreve e sai pode escrever
const MAX_OUTPUT: usize = 1024 * 1024;

/// O programa e os argumentos, com o caminho. Os do projeto vêm da pasta dos scripts (nunca do PATH); os outros, do PATH.
/// None sem o programa: o componente não está instalado.
fn resolve(command: &[&str]) -> Option<Vec<OsString>> {
    let (name, args) = command.split_first()?;
    let ours = ["waybar-", "sway-", "session-"].iter().any(|prefix| name.starts_with(prefix));
    let path = if ours { paths::find_helper(name) } else { glib::find_program_in_path(name) }?;
    Some(std::iter::once(path.into_os_string()).chain(args.iter().map(OsString::from)).collect())
}

/// O que um clique ou a roda pedem, sem esperar.
fn run(command: &'static [&'static str]) {
    if let Some(("swaymsg", args)) = command.split_first().map(|(name, args)| (*name, args)) {
        sway::command(&args.join(" "));
        return;
    }
    let Some(argv) = resolve(command) else {
        if let Some(name) = command.first() {
            warn(&format!("{name} not found"));
        }
        return;
    };
    let mut command = Command::new(&argv[0]);
    // O cairo é da barra: um app aberto por ela desenharia por CPU
    match renderer::clean_command(&mut command).args(&argv[1..]).stdin(Stdio::null()).spawn() {
        Ok(mut child) => drop(std::thread::spawn(move || child.wait())),
        Err(err) => warn(&format!("{}: {err}", argv[0].to_string_lossy())),
    }
}

/// `limit`: o `timeout` à frente do programa, ou nada.
fn spawn(limit: &[&str], argv: &[OsString]) -> Option<gio::Subprocess> {
    let before = ["setpriv", "--pdeathsig", "TERM"].iter().chain(limit);
    let wrapped: Vec<&OsStr> = before.map(OsStr::new).chain(argv.iter().map(OsString::as_os_str)).collect();
    let launcher = gio::SubprocessLauncher::new(gio::SubprocessFlags::STDOUT_PIPE);
    renderer::clean_subprocess_launcher(&launcher);
    launcher
        .spawn(&wrapped)
        .inspect_err(|err| warn(&format!("{}: {err}", argv[0].to_string_lossy())))
        .ok()
}

/// O que já há para ler, até um PIECE; None no fim ou num erro.
async fn piece(stdout: &gio::InputStream) -> Option<glib::Bytes> {
    stdout.read_bytes_future(PIECE, glib::Priority::DEFAULT).await.ok().filter(|bytes| !bytes.is_empty())
}

/// A última linha com texto de um programa que escreve e sai, depois de ele sair. None com saída demais.
async fn last_line(child: &gio::Subprocess) -> Option<String> {
    let stdout = child.stdout_pipe()?;
    let (mut lines, mut last, mut size) = (Lines::new(false), None, 0);
    while let Some(bytes) = piece(&stdout).await {
        size += bytes.len();
        if size > MAX_OUTPUT {
            warn("a module's program wrote too much and was ended");
            child.send_signal(libc::SIGTERM);
            let _ = child.wait_future().await;
            return None;
        }
        last = lines.push(&bytes).or(last);
    }
    let _ = child.wait_future().await;
    lines.finish().or(last)
}

pub struct Runner {
    spec: &'static Spec,
    argv: Vec<OsString>,
    last: RefCell<Update>,
    views: RefCell<Vec<glib::WeakRef<gtk4::Label>>>,
    child: RefCell<Option<gio::Subprocess>>,
    timer: RefCell<Option<glib::SourceId>>,
    cache: RefCell<Option<gio::FileMonitor>>,
    running: Cell<bool>,
}

impl Runner {
    /// None sem o programa do módulo (ou, num botão fixo, o do clique).
    pub fn start(spec: &'static Spec) -> Option<Rc<Runner>> {
        let command = if spec.exec.is_empty() { spec.click } else { spec.exec };
        let argv = resolve(command)?;
        let runner = Rc::new(Runner {
            spec,
            argv,
            last: RefCell::new(Update { text: spec.text.to_string(), ..Update::default() }),
            views: RefCell::new(Vec::new()),
            child: RefCell::new(None),
            timer: RefCell::new(None),
            cache: RefCell::new(None),
            running: Cell::new(false),
        });
        match spec.interval {
            _ if spec.exec.is_empty() => {}
            None => runner.follow(),
            Some(seconds) => runner.every(seconds),
        }
        Some(runner)
    }

    /// O programa contínuo: cada linha é o módulo de agora.
    fn follow(self: &Rc<Self>) {
        let child = spawn(&[], &self.argv);
        *self.child.borrow_mut() = child.clone();
        let weak = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            if let Some((child, stdout)) = child.and_then(|c| c.stdout_pipe().map(|out| (c, out))) {
                let mut lines = Lines::new(true);
                while let Some(bytes) = piece(&stdout).await {
                    let line = lines.push(&bytes);
                    let Some(runner) = weak.upgrade() else { return };
                    if let Some(line) = line {
                        runner.show(&line);
                    }
                    drop(runner);
                    glib::timeout_future(PAUSE).await;
                }
                if let (Some(runner), Some(line)) = (weak.upgrade(), lines.finish()) {
                    runner.show(&line);
                }
                // Um erro de leitura deixa o programa vivo
                child.send_signal(libc::SIGTERM);
                let _ = child.wait_future().await;
            }
            glib::timeout_future(RESTART).await;
            if let Some(runner) = weak.upgrade() {
                runner.follow();
            }
        });
    }

    /// Um programa que escreve e sai, de tempos em tempos.
    fn every(self: &Rc<Self>, seconds: u64) {
        let weak = Rc::downgrade(self);
        let timer = glib::timeout_add_local(Duration::from_secs(seconds), move || {
            if let Some(runner) = weak.upgrade() {
                runner.once();
            }
            glib::ControlFlow::Continue
        });
        *self.timer.borrow_mut() = Some(timer);
        // O tempo: o popup, ao buscar, regrava o cache, e a barra o mostra na hora
        if self.spec.id == "custom/weather" {
            let file = gio::File::for_path(resident::runtime_dir().join("waybar-weather.json"));
            if let Ok(monitor) = file.monitor_file(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE) {
                let weak = Rc::downgrade(self);
                monitor.connect_changed(move |_, _, _, event| {
                    let done = [gio::FileMonitorEvent::ChangesDoneHint, gio::FileMonitorEvent::MovedIn, gio::FileMonitorEvent::Renamed];
                    if let Some(runner) = weak.upgrade().filter(|_| done.contains(&event)) {
                        runner.once();
                    }
                });
                *self.cache.borrow_mut() = Some(monitor);
            }
        }
        self.once();
    }

    fn once(self: &Rc<Self>) {
        if self.running.replace(true) {
            return;
        }
        let child = spawn(DEADLINE, &self.argv);
        *self.child.borrow_mut() = child.clone();
        let weak = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            let line = match &child {
                Some(child) => last_line(child).await,
                None => None,
            };
            let Some(runner) = weak.upgrade() else { return };
            runner.running.set(false);
            if let Some(line) = line {
                runner.show(&line);
            }
        });
    }

    fn show(&self, line: &str) {
        let update = line::parse(line, self.spec.escape);
        if *self.last.borrow() == update {
            return;
        }
        let old = self.last.replace(update);
        self.views.borrow_mut().retain(|view| view.upgrade().is_some());
        for view in self.views.borrow().iter().filter_map(glib::WeakRef::upgrade) {
            self.paint(&view, &old);
        }
    }

    fn paint(&self, view: &gtk4::Label, old: &Update) {
        let update = self.last.borrow();
        let text = if self.spec.icons.is_empty() {
            update.text.as_str()
        } else {
            self.spec.icons.iter().find(|(alt, _)| *alt == update.alt).map_or("", |(_, icon)| icon)
        };
        view.set_markup(text);
        view.set_visible(!text.is_empty());
        let tooltip = Some(update.tooltip.as_str()).filter(|t| self.spec.tooltip && !t.is_empty());
        view.set_tooltip_markup(tooltip);
        for class in &old.classes {
            view.remove_css_class(class);
        }
        for class in &update.classes {
            view.add_css_class(class);
        }
    }

    /// O módulo numa barra.
    pub fn view(&self) -> gtk4::Widget {
        let view = gtk4::Label::new(None);
        view.set_widget_name(&self.spec.id.replace('/', "-"));
        self.paint(&view, &Update::default());
        let spec = self.spec;
        let click = gtk4::GestureClick::builder().button(0).build();
        click.connect_released(move |click, _, _, _| {
            run(match click.current_button() {
                1 => spec.click,
                2 => spec.click_middle,
                3 => spec.click_right,
                _ => &[],
            });
        });
        view.add_controller(click);
        if !spec.scroll_up.is_empty() || !spec.scroll_down.is_empty() {
            let scroll = gtk4::EventControllerScroll::new(gtk4::EventControllerScrollFlags::VERTICAL);
            let rest = Cell::new(0.0);
            scroll.connect_scroll(move |scroll, _, delta| {
                let mut left = rest.get();
                let steps = scroll_steps(&mut left, in_notches(delta, scroll.unit() == gtk4::gdk::ScrollUnit::Surface));
                rest.set(left);
                for _ in 0..steps.abs() {
                    run(if steps < 0 { spec.scroll_up } else { spec.scroll_down });
                }
                glib::Propagation::Stop
            });
            view.add_controller(scroll);
        }
        self.views.borrow_mut().push(view.downgrade());
        view.upcast()
    }
}

/// O módulo saiu da config: o programa dele sai junto.
impl Drop for Runner {
    fn drop(&mut self) {
        if let Some(timer) = self.timer.take() {
            timer.remove();
        }
        if let Some(child) = self.child.take() {
            child.send_signal(libc::SIGTERM);
        }
    }
}
