//! A base dos popups da Waybar em GTK 4: o porte de `home/.local/bin/waybar_popup.py`.
//!
//! Cada popup só traz o conteúdo: monta a janela com [`PopupWindow::new`] e chama [`run_popup`] no
//! `main`. Os contratos são os do Python, para as duas versões conviverem:
//! - o arquivo de PID `$XDG_RUNTIME_DIR/<nome>.pid` e a trava `<nome>.lock`;
//! - o processo roda com o nome do programa no argv[0] e no comm (o `pgrep -x` e a conferência do
//!   `/proc` acham do mesmo jeito);
//! - abrir de novo fecha (SIGTERM ao aberto), e abrir um popup fecha os outros da lista [`POPUPS`];
//! - o motivo de cada fechamento vai para `$XDG_RUNTIME_DIR/waybar-popups.log`.
use std::cell::{Cell, RefCell};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::process::{Command, ExitCode, Stdio};
use std::rc::Rc;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gtk4::prelude::*;
use gtk4::{gdk, gio, glib, pango};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use swaydesk_common::config::gtk_theme_dirs;
use swaydesk_common::gtk_theme::keeps_for_dark;
use swaydesk_common::{config, i18n, resident};

pub mod cmd;
pub mod layouts;
pub mod list;
pub mod live;
pub mod locked;
pub mod modal;
pub mod output;
pub mod settings;

/// Os popups da barra: abrir um fecha os outros (a mesma lista do `waybar_popup.py`).
pub const POPUPS: &[&str] = &[
    "waybar-weather", "waybar-calendar", "waybar-battery-popup", "waybar-audio", "waybar-network-popup",
    "waybar-bluetooth-popup", "waybar-brightness-popup", "waybar-caffeine-popup", "waybar-clipboard-popup",
    "waybar-notifications-popup", "waybar-system-popup", "waybar-media-popup",
];
/// Quanto o popup espera, depois de perder o foco, pelo foco de volta antes de fechar.
const FOCUS_OUT_GRACE: Duration = Duration::from_millis(200);
/// Logo depois de aparecer ou mudar de tamanho, o Sway tira o foco da superfície por um instante.
const RENDER_GRACE: Duration = Duration::from_millis(700);

/// O CSS comum: o cartão, os títulos e os links. Tudo ASCII, como no Python.
pub const BASE_CSS: &str = r#"
window { background: transparent; }
/* Quase invisível, mas não zero: totalmente transparente, o GTK 4 não desenha quadro nenhum, a superfície
   fica sem buffer, o Sway não a mapeia e o clique fora não chega (visto no WAYLAND_DEBUG da VM) */
window.catcher { background: rgba(0, 0, 0, 0.01); }
.card {
  background: $bg-popup;
  border: 1px solid $edge;
  border-radius: $r-panel;
  padding: 14px 16px;
  color: $fg;
}
.section { color: $dim; font-size: 12px; font-weight: bold; }
button.link {
  background: transparent; border: none; box-shadow: none; color: $dim;
  padding: 0 4px; min-height: 0; font-size: 12px;
}
button.link:hover { color: $fg-strong; }
/* O Adwaita do GTK 4 sublinha o texto dos links; o do GTK 3, não */
button.link > label { text-decoration-line: none; }
"#;

/// O motivo de cada fechamento, para investigar os inesperados.
pub fn log(program: &str, message: &str) {
    log_to(&resident::runtime_dir().join("waybar-popups.log"), program, message);
}

fn log_to(path: &Path, program: &str, message: &str) {
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let now = glib::DateTime::now_local().ok().and_then(|t| t.format("%F %T").ok()).unwrap_or_default();
        // Uma escrita só: com o O_APPEND, a linha não se mistura com a de outro popup que escreve ao mesmo tempo (o
        // writeln! faz uma escrita por pedaço)
        let _ = file.write_all(format!("{now} {program}: {message}\n").as_bytes());
    }
}

/// O tamanho do campo de busca, o de quem o tem: o visual é o mesmo (a lupa no destaque, a borda, o foco).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchSize {
    /// O da grade, um lançador de tela cheia: um pouco menor que o do rofi.
    Large,
    /// A altura de um campo do GTK, na fonte da janela: os apps em janela (Tema, Ajuda).
    Regular,
    /// A altura de uma linha de lista, na fonte do popup: os popups (clipboard).
    Compact,
}

/// O campo de busca de todos os componentes, com o visual do rofi: a classe do config::SEARCH_CSS (que vem no
/// theme_css e no config::accent_css) e o mesmo texto de exemplo. `dark`: o fundo escuro do rofi, nos popups
/// escuros; sem ele, o fundo do tema GTK (os apps em janela, claros ou escuros). `size`: o de quem o tem, como o
/// sway_search.search_entry: Large (a grade), Regular (um campo do GTK, os apps em janela) ou Compact
/// (uma linha de lista, os popups).
pub fn search_entry(dark: bool, size: SearchSize) -> gtk4::SearchEntry {
    let entry = gtk4::SearchEntry::new();
    entry.add_css_class(config::SEARCH_CLASS);
    if dark {
        entry.add_css_class(config::SEARCH_DARK_CLASS);
    }
    match size {
        SearchSize::Large => {}
        SearchSize::Regular => entry.add_css_class(config::SEARCH_REGULAR_CLASS),
        SearchSize::Compact => entry.add_css_class(config::SEARCH_COMPACT_CLASS),
    }
    entry.set_placeholder_text(Some(&i18n::tr("Search…")));
    entry
}

pub fn label(text: &str, classes: &[&str], xalign: f32) -> gtk4::Label {
    let label = gtk4::Label::new(Some(text));
    label.set_xalign(xalign);
    for class in classes {
        label.add_css_class(class);
    }
    label
}

fn system_font_family() -> Option<String> {
    let name = gtk4::Settings::default()?.gtk_font_name()?;
    pango::FontDescription::from_string(&name).family().map(|f| f.to_string())
}

/// As cores do destaque da config e as fontes, em CSS: o THEME_CSS do `waybar_popup.py`. Vem antes do CSS
/// de cada janela. Depois do gtk4::init (lê a fonte do sistema nas configurações do GTK).
pub fn theme_css() -> String {
    let palette = config::palette(&config::load());
    format!("{}{}", config::accent_css(&palette), config::font_css(system_font_family().as_deref()))
}

/// O motivo do fechamento quando a saída da janela some (a guarda o reconhece)
pub const OUTPUT_GONE: &str = "saída removida";
/// O motivo do fechamento com a tela bloqueada
pub const LOCKED: &str = "tela bloqueada";
/// O do pedido do sway-lock e do sway-launcher
pub const ASKED: &str = "sway tick";

/// A janela sob a barra que fecha com Esc, clique fora, foco em outra janela ou troca de workspace.
pub struct PopupWindow {
    pub program: &'static str,
    pub window: gtk4::Window,
    catchers: RefCell<Vec<gtk4::Window>>,
    main_loop: glib::MainLoop,
    had_focus: Cell<bool>,
    /// Quando mudou de tamanho pela última vez: o focus-out logo depois é do Sway, e não fecha
    pub rendered_at: Cell<Instant>,
    focus_timer: RefCell<Option<glib::SourceId>>,
    closing: Cell<bool>,
    /// O swaymsg que assina os eventos: ao fechar sem evento do Sway, ele é encerrado, e a linha que o
    /// lê termina (sem isso, num processo que segue vivo, como a dock, cada janela deixaria uma presa)
    watcher_pid: Arc<AtomicI32>,
    /// O aviso de monitores do display, desconectado com a janela
    monitors_handler: RefCell<Option<(gio::ListModel, glib::SignalHandlerId)>>,
    /// Consultada antes de fechar: false adia (o popup de Bluetooth enquanto pareia)
    close_guard: RefCell<Option<Rc<dyn Fn(&str) -> bool>>>,
    /// As camadas do clique fora foram tiradas de propósito: um monitor novo não as traz de volta
    catchers_dropped: Cell<bool>,
    hidden_by_output: Cell<bool>,
    output: std::cell::OnceCell<Rc<output::OutputWatch>>,
}

thread_local! {
    /// O que o SIGTERM (um segundo clique no ícone, ou outro popup abrindo) faz; sem nada, sai já
    static TERMINATE: RefCell<Option<Box<dyn Fn() -> bool>>> = const { RefCell::new(None) };
}

/// Troca o que o SIGTERM faz: o popup de Bluetooth passa pelo próprio `close`, que pode adiar. `f`
/// devolve se cuidou do sinal (fechou ou adiou); false sai já.
pub fn on_terminate(f: impl Fn() -> bool + 'static) {
    TERMINATE.with(|t| *t.borrow_mut() = Some(Box::new(f)));
}

impl PopupWindow {
    /// `right`: junto à direita, sob os ícones; sem ele, centralizado. `css`: o do popup, depois do
    /// comum e das cores da config.
    pub fn new(program: &'static str, namespace: &str, css: &str, right: bool, main_loop: &glib::MainLoop) -> Rc<PopupWindow> {
        let provider = gtk4::CssProvider::new();
        provider.load_from_string(&swaydesk_common::tokens::expand_for(&format!("{}{BASE_CSS}{css}", theme_css()), swaydesk_common::config::load().look()));
        if let Some(display) = gdk::Display::default() {
            #[allow(deprecated)] // sem substituto no GTK 4.18
            gtk4::style_context_add_provider_for_display(&display, &provider, gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION);
        }
        follow_look();
        if let Some(settings) = gtk4::Settings::default() {
            settings.set_gtk_cursor_blink(false); // a piscada redesenha a janela inteira (lição do drawer)
        }

        let window = gtk4::Window::new();
        window.init_layer_shell();
        window.set_layer(Layer::Overlay); // acima da camada do clique fora
        window.set_anchor(Edge::Top, true);
        window.set_margin(Edge::Top, 4); // abaixo da barra
        if right {
            window.set_anchor(Edge::Right, true);
            window.set_margin(Edge::Right, 6);
        }
        // Exclusivo: com o ON_DEMAND, o Sway devolve o teclado à janela do workspace logo depois de o
        // popup abrir. Os atalhos do Sway continuam valendo, e o clique fora fecha pelos catchers
        window.set_keyboard_mode(KeyboardMode::Exclusive);
        window.set_namespace(namespace);

        let popup = Rc::new(PopupWindow {
            program,
            window,
            catchers: RefCell::new(Vec::new()),
            main_loop: main_loop.clone(),
            had_focus: Cell::new(false),
            rendered_at: Cell::new(Instant::now()),
            focus_timer: RefCell::new(None),
            closing: Cell::new(false),
            watcher_pid: Arc::new(AtomicI32::new(0)),
            monitors_handler: RefCell::new(None),
            close_guard: RefCell::new(None),
            catchers_dropped: Cell::new(false),
            hidden_by_output: Cell::new(false),
            output: Default::default(),
        });
        *popup.catchers.borrow_mut() = click_catchers(&popup);
        if let Some(display) = gdk::Display::default() {
            let weak = Rc::downgrade(&popup);
            let monitors = display.monitors();
            let id = monitors.connect_items_changed(move |_, _, _, _| {
                if let Some(p) = weak.upgrade() {
                    p.rebuild_catchers();
                    p.come_back();
                }
            });
            *popup.monitors_handler.borrow_mut() = Some((monitors, id));
        }
        let weak = Rc::downgrade(&popup);
        locked::watch(&popup.window, move || {
            if let Some(p) = weak.upgrade() {
                p.lock();
            }
        });
        popup.connect();
        // Uma guarda que adia o fechamento (o pareamento) não pode deixar a janela com o teclado
        let weak = Rc::downgrade(&popup);
        let watch = output::watch(&popup.window, move || {
            let Some(p) = weak.upgrade() else { return };
            p.close(OUTPUT_GONE);
            if !p.closing.get() {
                // Fica sem o teclado, e à vista na saída que houver: o que o adiou pode ter um erro a mostrar
                p.window.set_keyboard_mode(KeyboardMode::None);
                p.window.set_visible(false);
                p.hidden_by_output.set(true);
                p.come_back();
            }
        });
        let _ = popup.output.set(watch);
        popup.watch_sway();
        popup
    }

    fn connect(self: &Rc<Self>) {
        let keys = gtk4::EventControllerKey::new();
        let p = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gdk::Key::Escape {
                if let Some(p) = p.upgrade() {
                    p.close("Esc");
                }
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        self.window.add_controller(keys);

        // Fecha ao perder o foco só se chegou a tê-lo, e só se ele não voltar logo: o Sway tira e
        // devolve o foco quando o ponteiro passa do catcher para o popup
        let p = Rc::downgrade(self);
        self.window.connect_is_active_notify(move |window| {
            let Some(p) = p.upgrade() else { return };
            if window.is_active() {
                p.had_focus.set(true);
                if let Some(timer) = p.focus_timer.borrow_mut().take() {
                    timer.remove();
                }
            } else if p.had_focus.get() && p.focus_timer.borrow().is_none() {
                // Dentro da carência do render, a conferência fica para o fim dela, e não é descartada:
                // o foco pode ter saído de verdade, sem evento de janela nem de workspace
                let wait = FOCUS_OUT_GRACE.max(RENDER_GRACE.saturating_sub(p.rendered_at.get().elapsed()));
                let weak = Rc::downgrade(&p);
                let timer = glib::timeout_add_local_once(wait, move || {
                    if let Some(p) = weak.upgrade() {
                        p.focus_timer.borrow_mut().take();
                        if !p.window.is_active() {
                            p.close("focus-out");
                        }
                    }
                });
                *p.focus_timer.borrow_mut() = Some(timer);
            }
        });
    }

    /// Mostra a janela (e marca o momento: o focus-out do Sway logo depois não fecha).
    pub fn show(&self) {
        if locked::locked() {
            return self.lock();
        }
        self.rendered_at.set(Instant::now());
        self.window.set_visible(true);
        self.window.present();
    }

    /// A tela bloqueou, ou já estava bloqueada: fecha; se a guarda adia, fica sem o teclado
    fn lock(&self) {
        self.close(LOCKED);
        if !self.closing.get() {
            locked::let_go(&self.window);
        }
    }

    /// Escondida por ter perdido a saída com o fechamento adiado: volta quando houver uma
    fn come_back(&self) {
        if self.hidden_by_output.get() && gdk::Display::default().is_some_and(|d| d.monitors().n_items() > 0) {
            self.hidden_by_output.set(false);
            self.window.set_visible(true);
        }
    }

    /// À vista: mapeada, com algum monitor e sem ter perdido a saída
    pub fn on_screen(&self) -> bool {
        self.window.is_mapped()
            && !self.output.get().is_some_and(|o| o.lost())
            && gdk::Display::default().is_some_and(|d| d.monitors().n_items() > 0)
    }

    /// Fecha, a não ser que a guarda adie (ela guarda o motivo e fecha depois, pelo próprio `close`).
    pub fn close(&self, reason: &str) {
        if self.closing.get() {
            return;
        }
        // Clonada antes de chamar: a guarda pode trocar a si mesma sem pânico do RefCell
        let guard = self.close_guard.borrow().clone();
        if let Some(guard) = guard {
            if !guard(reason) {
                return;
            }
        }
        self.closing.set(true);
        log(self.program, reason);
        self.stop_watcher();
        quit(&self.main_loop);
    }

    /// A guarda consultada antes de cada fechamento (`false` adia).
    pub fn set_close_guard(&self, guard: impl Fn(&str) -> bool + 'static) {
        self.close_guard.replace(Some(Rc::new(guard)));
    }

    /// Tira as camadas do clique fora: o popup de Bluetooth faz isso ao parear, porque elas bloqueariam o
    /// diálogo de confirmação do agente.
    pub fn drop_catchers(&self) {
        self.catchers_dropped.set(true);
        for catcher in self.catchers.borrow_mut().drain(..) {
            catcher.destroy();
        }
    }

    /// Põe de volta as camadas do clique fora tiradas pelo `drop_catchers`.
    pub fn restore_catchers(self: &Rc<Self>) {
        if self.catchers_dropped.replace(false) {
            self.rebuild_catchers();
        }
    }

    /// Encerra o swaymsg dos eventos, se ainda estiver lá: a linha que o lê recebe o fim e termina.
    fn stop_watcher(&self) {
        stop_watching(&self.watcher_pid);
    }

    /// Fecha quando outra janela recebe o foco ou o workspace muda. Os eventos da janela focada ao
    /// abrir são ignorados: clicar no popup tira o foco dela, e o Sway a anuncia de novo.
    fn watch_sway(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        let pid = self.watcher_pid.clone();
        glib::MainContext::default().spawn_local(async move {
            // Numa linha bloqueante do GIO, e sem polling: a principal só acorda com o evento
            let reason = gio::spawn_blocking(move || watch_sway_events(&pid)).await.ok().flatten();
            match (reason, weak.upgrade()) {
                (Some(reason), Some(p)) => p.close(&reason),
                (None, Some(p)) if !p.closing.get() => {
                    eprintln!("{}: the Sway events stopped: the popup no longer closes by focus or workspace", p.program);
                }
                _ => {}
            }
        });
    }
}

fn stop_watching(watcher: &AtomicI32) {
    // -1 é "cancelado": se a linha ainda não abriu o swaymsg, ela vê isso e nem abre
    let pid = watcher.swap(WATCHER_CANCELLED, Ordering::SeqCst);
    let _ = LIVE_WATCHER.compare_exchange(pid, 0, Ordering::SeqCst, Ordering::SeqCst);
    if pid > 0 {
        // SAFETY: kill só recebe números; o processo é filho da linha que o lê e só sai com o wait dela
        unsafe { libc::kill(pid, libc::SIGTERM) };
    }
}

/// A mesma regra dos popups para uma janela própria de um programa maior (o menu da bandeja). Solto, para de
/// esperar e não chama mais nada.
pub struct FocusWatch(Arc<AtomicI32>);

impl Drop for FocusWatch {
    fn drop(&mut self) {
        stop_watching(&self.0);
    }
}

/// Chama `left` uma vez, quando outra janela aparece ou recebe o foco, ou o workspace muda.
///
/// Os swaymsg são abertos aqui, na linha principal: o --pdeathsig os encerra em qualquer saída do processo, e a
/// árvore pedida agora é a do clique. Outra é lida depois de o Sway confirmar a assinatura (o tick inicial): o que
/// mudou entre as duas fecha, e o que mudar depois vem por evento.
pub fn watch_focus(left: impl FnOnce(&str) + 'static) -> FocusWatch {
    let pid = Arc::new(AtomicI32::new(0));
    let Some(mut child) = subscribe(r#"["window","workspace","tick"]"#) else {
        return FocusWatch(pid);
    };
    let id = child.id() as i32;
    pid.store(id, Ordering::SeqCst);
    let at_click = cmd::child_env(&mut Command::new("timeout"))
        .args(["2", "swaymsg", "-t", "get_tree"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok();
    let shared = pid.clone();
    glib::MainContext::default().spawn_local(async move {
        let thread_pid = shared.clone();
        let reason = gio::spawn_blocking(move || {
            let mut lines = child.stdout.take().map(|out| BufReader::new(out).lines().map_while(Result::ok));
            let clicked = at_click.and_then(|c| c.wait_with_output().ok()).and_then(|out| focus_leaf(&out.stdout));
            let reason = lines.as_mut().and_then(|lines| {
                lines.next()?; // o tick: a assinatura está de pé
                let now = tree().and_then(|tree| focus_leaf(&tree));
                let start = now.or(clicked);
                // Sem uma das leituras não há o que comparar
                if let (Some(clicked), Some(now)) = (clicked, now) {
                    if now != clicked {
                        return Some(format!("sway focus moved id={now} (início {clicked})"));
                    }
                }
                lines.find_map(|line| leaving(&line, start, true))
            });
            let _ = thread_pid.compare_exchange(id, 0, Ordering::SeqCst, Ordering::SeqCst);
            let _ = child.kill();
            let _ = child.wait(); // sem zumbi
            reason
        })
        .await
        .ok()
        .flatten();
        if let Some(reason) = reason.filter(|_| shared.load(Ordering::SeqCst) != WATCHER_CANCELLED) {
            left(&reason);
        }
    });
    FocusWatch(pid)
}

/// A janela focada agora. Com prazo: um IPC travado não prende a linha.
fn focused_now() -> Option<i64> {
    focused_window(&serde_json::from_slice(&tree()?).ok()?)
}

fn tree() -> Option<Vec<u8>> {
    let out = Command::new("timeout").args(["2", "swaymsg", "-t", "get_tree"]).output().ok()?;
    out.status.success().then_some(out.stdout)
}

/// A ponta das listas "focus" a partir da raiz: a janela, ou a área vazia. Não muda quando uma camada toma o teclado,
/// como o menu (aí nenhum nó tem "focused").
fn focus_leaf(tree: &[u8]) -> Option<i64> {
    let tree: serde_json::Value = serde_json::from_slice(tree).ok()?;
    let mut node = &tree;
    while let Some(first) = node.get("focus").and_then(|f| f.as_array()).and_then(|f| f.first()).and_then(|f| f.as_i64()) {
        let next = ["nodes", "floating_nodes"]
            .iter()
            .filter_map(|k| node.get(*k).and_then(|v| v.as_array()))
            .flatten()
            .find(|c| c.get("id").and_then(|i| i.as_i64()) == Some(first));
        match next {
            Some(next) => node = next,
            None => break,
        }
    }
    node.get("id").and_then(|i| i.as_i64())
}

fn subscribe(events: &str) -> Option<std::process::Child> {
    // setpriv: o swaymsg morre junto com o processo, mesmo num SIGKILL
    // O child_env desbloqueia os sinais: uma linha do GIO pode ter nascido com o TERM bloqueado
    cmd::child_env(&mut Command::new("setpriv"))
        .args(["--pdeathsig", "TERM", "swaymsg", "-t", "subscribe", "-m", events])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()
}

/// O tick do Sway com que o sway-launcher, antes de abrir o rofi, e o sway-lock, antes de bloquear, pedem que os popups e os
/// menus da bandeja e da dock fechem.
const CLOSE_TICK: &str = "swaydesk-close-popups";

/// Se a linha de um "swaymsg -t subscribe" é esse tick, e não um título de janela com o mesmo texto.
pub fn is_close_tick(line: &[u8]) -> bool {
    // A procura antes evita ler o JSON de cada evento
    line.windows(CLOSE_TICK.len()).any(|w| w == CLOSE_TICK.as_bytes())
        && serde_json::from_slice::<serde_json::Value>(line).is_ok_and(|event| close_tick(&event))
}

fn close_tick(event: &serde_json::Value) -> bool {
    event.get("payload").and_then(|p| p.as_str()) == Some(CLOSE_TICK)
}

/// O motivo para fechar que um evento traz, se traz. `any_new`: uma janela nova vale mesmo sendo a lida como focada
/// (ela pode ter nascido antes da leitura).
fn leaving(line: &str, start: Option<i64>, any_new: bool) -> Option<String> {
    let event = serde_json::from_str::<serde_json::Value>(line).ok()?;
    if close_tick(&event) {
        return Some(ASKED.into());
    }
    let change = event.get("change").and_then(|c| c.as_str()).unwrap_or_default();
    match event.get("container") {
        Some(container) => {
            let id = container.get("id").and_then(|i| i.as_i64());
            let new = change == "new" && (any_new || id != start);
            (new || (change == "focus" && id != start)).then(|| format!("sway window {change} id={id:?} (início {start:?})"))
        }
        None => (change == "focus" || change == "init").then(|| format!("sway workspace {change}")),
    }
}

/// Espera, numa linha própria, o evento que fecha o popup. None: o swaymsg não abriu ou terminou sem ele
/// (o IPC do Sway caiu).
/// O valor de `watcher_pid` depois de a janela fechar.
const WATCHER_CANCELLED: i32 = -1;

/// O swaymsg dos eventos em uso no processo, para o fim do [`run_single`]. O setpriv --pdeathsig não basta:
/// ele nasce numa linha do GIO, e na saída do processo o Linux o passa para outra linha do mesmo processo sem
/// mandar o sinal. Um popup fechado por SIGTERM (abrir de novo, ou abrir outro popup) saía do laço sem passar
/// pelo close, e o swaymsg ficava órfão (visto numa VM no #117, reproduzido no Sway headless).
static LIVE_WATCHER: AtomicI32 = AtomicI32::new(0);

/// Encerra o swaymsg dos eventos que ainda estiver vivo. Chamado ao sair do laço principal.
fn kill_live_watcher() {
    let pid = LIVE_WATCHER.swap(0, Ordering::SeqCst);
    if pid > 0 {
        // SAFETY: kill só recebe números; o processo é filho deste e ainda não foi esperado
        unsafe { libc::kill(pid, libc::SIGTERM) };
    }
}

fn watch_sway_events(pid: &AtomicI32) -> Option<String> {
    if pid.load(Ordering::SeqCst) == WATCHER_CANCELLED {
        return None; // a janela fechou antes de a linha começar
    }
    let start_id = focused_now();
    let mut child = subscribe(r#"["window","workspace","tick"]"#)?;
    let id = child.id() as i32;
    // O registro do processo vem antes de publicar no pid: um stop_watcher no meio acha os dois e não deixa
    // o LIVE_WATCHER apontar para um filho já colhido. Antes de cada wait, ele sai do registro: um PID colhido
    // pode ser reusado por outro processo do usuário
    LIVE_WATCHER.store(id, Ordering::SeqCst);
    // A janela pode ter fechado durante o get_tree (até 2 s): aí ninguém mais encerraria este swaymsg
    if pid.compare_exchange(0, id, Ordering::SeqCst, Ordering::SeqCst).is_err() {
        let _ = LIVE_WATCHER.compare_exchange(id, 0, Ordering::SeqCst, Ordering::SeqCst);
        let _ = child.kill();
        let _ = child.wait();
        return None;
    }
    let stdout = child.stdout.take()?;
    let reason = BufReader::new(stdout).lines().map_while(Result::ok).find_map(|line| leaving(&line, start_id, false));
    // Antes do wait (depois dele o PID pode ser de outro processo), sem apagar um "cancelado"
    let _ = pid.compare_exchange(id, 0, Ordering::SeqCst, Ordering::SeqCst);
    let _ = child.kill();
    let _ = LIVE_WATCHER.compare_exchange(id, 0, Ordering::SeqCst, Ordering::SeqCst);
    let _ = child.wait(); // sem zumbi
    reason
}

impl PopupWindow {
    /// Refaz os catchers, um por monitor: quando um monitor liga ou desliga com a janela aberta.
    fn rebuild_catchers(self: &Rc<Self>) {
        for catcher in self.catchers.borrow_mut().drain(..) {
            catcher.destroy();
        }
        if self.catchers_dropped.get() {
            return;
        }
        let catchers = click_catchers(self);
        *self.catchers.borrow_mut() = catchers;
    }
}

impl Drop for PopupWindow {
    fn drop(&mut self) {
        self.stop_watcher();
        if let Some((monitors, id)) = self.monitors_handler.borrow_mut().take() {
            monitors.disconnect(id);
        }
        for catcher in self.catchers.borrow().iter() {
            catcher.destroy();
        }
    }
}

/// O id da janela com o foco do Sway ou, se o foco está numa camada (o próprio popup, que já pode tê-lo
/// ao abrir), o da última focada: a primeira da lista "focus" em cada nível. None: workspace vazio.
pub fn focused_window(tree: &serde_json::Value) -> Option<i64> {
    let mut node = tree;
    loop {
        if node.get("focused").and_then(|f| f.as_bool()) == Some(true) {
            return node.get("id").and_then(|i| i.as_i64());
        }
        let children: Vec<&serde_json::Value> = ["nodes", "floating_nodes"]
            .iter()
            .filter_map(|k| node.get(*k).and_then(|v| v.as_array()))
            .flatten()
            .collect();
        if children.is_empty() {
            let kind = node.get("type").and_then(|t| t.as_str()).unwrap_or_default();
            return if kind == "con" || kind == "floating_con" { node.get("id").and_then(|i| i.as_i64()) } else { None };
        }
        let first = node.get("focus").and_then(|f| f.as_array()).and_then(|f| f.first()).and_then(|f| f.as_i64());
        node = children.into_iter().find(|c| first.is_some() && c.get("id").and_then(|i| i.as_i64()) == first)?;
    }
}

/// Camada transparente sob o popup, uma por monitor: um clique fora dele fecha, mesmo na janela que já
/// tinha o foco. A zona exclusiva da barra fica de fora: os ícones continuam clicáveis.
fn click_catchers(popup: &Rc<PopupWindow>) -> Vec<gtk4::Window> {
    let weak = Rc::downgrade(popup);
    // A barra fica de fora: um clique nela (outro ícone) vai à Waybar, que troca de popup
    catcher_windows("popup-click-catcher", false, Rc::new(move || {
        if let Some(p) = weak.upgrade() {
            p.close("clique fora");
        }
    }))
}

/// As camadas que pegam o clique fora: uma por monitor, na camada de cima (acima das janelas, abaixo do overlay
/// e das janelas override-redirect do Xwayland), presa às quatro bordas, sem teclado, quase transparente (a
/// classe `catcher` do BASE_CSS). Um clique em qualquer uma chama `on_click`. O namespace "popup-click-catcher"
/// fica fora do blur do SwayFX (desktop::BLUR_LAYERS): borraria a tela toda. Com `cover_bars`, a camada cobre
/// também a área que a Waybar reserva (exclusive zone -1): um clique na barra a fecha; sem, ela termina na borda
/// da barra, e o clique vai à Waybar.
pub fn catcher_windows(namespace: &str, cover_bars: bool, on_click: Rc<dyn Fn()>) -> Vec<gtk4::Window> {
    let mut windows = Vec::new();
    let Some(display) = gdk::Display::default() else { return windows };
    let monitors = display.monitors();
    for i in 0..monitors.n_items() {
        let Some(monitor) = monitors.item(i).and_downcast::<gdk::Monitor>() else { continue };
        let catcher = gtk4::Window::new();
        catcher.add_css_class("catcher");
        catcher.init_layer_shell();
        catcher.set_layer(Layer::Top);
        catcher.set_monitor(&monitor); // o crate 0.4 do Debian 13 recebe a referência direto
        for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            catcher.set_anchor(edge, true);
        }
        catcher.set_keyboard_mode(KeyboardMode::None);
        if cover_bars {
            catcher.set_exclusive_zone(-1);
        }
        catcher.set_namespace(namespace);
        // Um filho que a preenche: a área do clique é a janela inteira
        let area = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        area.set_hexpand(true);
        area.set_vexpand(true);
        catcher.set_child(Some(&area));
        let click = gtk4::GestureClick::new();
        click.set_button(0);
        let on_click = on_click.clone();
        click.connect_pressed(move |gesture, _, _, _| {
            gesture.set_state(gtk4::EventSequenceState::Claimed);
            on_click();
        });
        catcher.add_controller(click);
        catcher.set_visible(true);
        if std::env::var_os("SWAYDESK_UI_DEBUG").is_some() {
            let c = catcher.clone();
            glib::timeout_add_local_once(Duration::from_secs(1), move || {
                eprintln!("catcher: mapped={} {}x{}", c.is_mapped(), c.width(), c.height());
            });
        }
        windows.push(catcher);
    }
    if std::env::var_os("SWAYDESK_UI_DEBUG").is_some() {
        eprintln!("catchers: {} for {} monitors", windows.len(), monitors.n_items());
    }
    windows
}

/// Sai do laço, ou assim que ele começar: o quit de antes do run não vale
fn quit(main_loop: &glib::MainLoop) {
    if main_loop.is_running() {
        return main_loop.quit();
    }
    let main_loop = main_loop.clone();
    glib::idle_add_local_once(move || main_loop.quit());
}

/// Bloqueia ou desbloqueia o SIGTERM e o SIGINT nesta linha (a principal, antes de criar outras).
fn set_blocked(blocked: bool) {
    // SAFETY: só manipula um sigset_t local e a máscara de sinais da linha atual
    unsafe {
        let mut set: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        libc::sigaddset(&mut set, libc::SIGTERM);
        libc::sigaddset(&mut set, libc::SIGINT);
        libc::pthread_sigmask(if blocked { libc::SIG_BLOCK } else { libc::SIG_UNBLOCK }, &set, std::ptr::null_mut());
    }
}

/// O renderizador do GTK 4 (cairo, a não ser que o ambiente já escolha outro): o do
/// [`swaydesk_common::renderer`], o mesmo da grade e do bloqueio. Público para as janelas que não passam pelo
/// `run_popup` (a dock): chame antes de abrir linhas e do gtk4::init.
pub use swaydesk_common::renderer::use_cairo_renderer;

/// Abre o popup, ou fecha o que já estiver aberto (abrir de novo fecha), e fecha os outros popups da
/// barra. `build` monta a janela e devolve o que a mantém viva; `notify`, chamado ao abrir e ao fechar
/// (o ícone esconde a dica com o popup aberto).
pub fn run_popup<T>(program: &'static str, build: impl FnOnce(&glib::MainLoop) -> Option<T>, notify: impl Fn()) -> ExitCode {
    let others: Vec<&str> = POPUPS.iter().copied().filter(|p| *p != program).collect();
    run_single(program, &others, |_| true, build, notify)
}

/// Os argumentos (depois do nome) do programa do arquivo de PID, se ele ainda estiver lá: o
/// `live_process` do `waybar_common.py`. O nome vem no argv[0], ou no argv[1] depois do interpretador.
fn live_args(pidfile: &Path, name: &str) -> Option<Vec<String>> {
    let pid = resident::live_pid(pidfile, name)?;
    let cmdline = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let args: Vec<&[u8]> = cmdline.split(|b| *b == 0).collect();
    let at = args.iter().take(2).position(|a| Path::new(std::ffi::OsStr::from_bytes(a)).file_name() == Some(name.as_ref()))?;
    Some(args[at + 1..].iter().filter(|a| !a.is_empty()).map(|a| String::from_utf8_lossy(a).into_owned()).collect())
}

/// O `run_single` do `waybar_popup.py`: abre a janela, ou fecha a que já estiver aberta. `others`: os
/// programas que fecham quando este abre. `closes_open` recebe os argumentos do aberto e diz se só fecha
/// (true) ou se este abre no lugar dele (o `sway-capture` de outro tipo). O [`run_popup`] é este com
/// os popups da barra e sempre só fechando.
pub fn run_single<T>(
    program: &'static str,
    others: &[&str],
    closes_open: impl Fn(&[String]) -> bool,
    build: impl FnOnce(&glib::MainLoop) -> Option<T>,
    notify: impl Fn(),
) -> ExitCode {
    resident::set_process_name(program);
    resident::run_as(program); // o /proc mostra o nome do programa a quem confere o arquivo de PID
    // Um 2º clique (ou outro popup abrindo) manda SIGTERM durante a subida, antes do handler do GLib: com a
    // ação padrão o processo morreria sem apagar o pidfile. Bloqueados até lá, o sinal fica pendente e
    // é entregue ao GLib, que fecha limpo. Depois do reexec: a máscara passa pelo exec
    set_blocked(true);
    use_cairo_renderer();
    let pidfile = resident::pidfile(program);
    {
        // A trava evita duas janelas quando dois pedidos chegam juntos
        let Some(_lock) = resident::take_lock(&resident::lockfile(program), Duration::from_secs(2)) else {
            return ExitCode::SUCCESS;
        };
        // Os argumentos antes do sinal: depois dele, o aberto pode já ter saído
        let open_args = live_args(&pidfile, program);
        if resident::signal_pid(&pidfile, program, libc::SIGTERM) {
            // Quem fecha diz por quê: o aberto só registra o sinal
            log(program, "opened again: SIGTERM to the open one");
            if closes_open(&open_args.unwrap_or_default()) {
                return ExitCode::SUCCESS; // estava aberto: só fecha
            }
        }
        for other in others {
            if resident::signal_pid(&resident::pidfile(other), other, libc::SIGTERM) {
                log(other, &format!("SIGTERM: {program} opened"));
            }
        }
        if let Err(err) = resident::write_pid(&pidfile) {
            eprintln!("{program}: could not write {}: {err}", pidfile.display());
        }
    }
    let code = (|| {
        swaydesk_common::theme_resources::register_theme_resources();
        if let Err(err) = gtk_init() {
            eprintln!("{program}: could not start GTK: {err}");
            return ExitCode::FAILURE;
        }
        i18n::init(&config::load());
        let main_loop = glib::MainLoop::new(None, false);
        for (signal, name) in [(libc::SIGTERM, "SIGTERM"), (libc::SIGINT, "SIGINT")] {
            let main_loop = main_loop.clone();
            // Clicaram de novo no ícone ou abriram outro popup. O sinal não passa pelo close: sem esta linha,
            // o fechamento não deixaria motivo no log
            glib::unix_signal_add_local(signal, move || {
                log(program, name);
                let handled = TERMINATE.with(|t| t.borrow().as_ref().is_some_and(|f| f()));
                if !handled {
                    main_loop.quit();
                }
                glib::ControlFlow::Continue
            });
        }
        set_blocked(false); // um pendente chega agora ao GLib
        let Some(_keep) = build(&main_loop) else { return ExitCode::FAILURE };
        notify();
        main_loop.run();
        kill_live_watcher(); // sair pelo SIGTERM não passa pelo close do popup
        ExitCode::SUCCESS
    })();
    resident::remove_own_pid_locked(&pidfile, &resident::lockfile(program), program);
    notify();
    code
}

/// O tema GTK 4 das janelas do Swaydesk no lugar do adw-gtk3, num GTK antes do 4.20 (o Debian 13 tem o 4.18): o
/// CSS de GTK 4 do adw-gtk3 6.5 é o mesmo nas duas variantes (gtk.css e gtk-dark.css) e só escurece dentro de
/// `@media (prefers-color-scheme: dark)`, que o GTK só entende a partir do 4.20, e a janela ficava clara com o
/// adw-gtk3-dark. O Adwaita embutido no GTK tem as duas variantes. Os apps GTK 4 de fora seguem o tema como ele é.
pub fn theme_stand_in(theme: &str, gtk_minor: u32) -> Option<&'static str> {
    (gtk_minor < 20 && theme.starts_with("adw-gtk3")).then(|| if theme.ends_with("-dark") { "Adwaita-dark" } else { "Adwaita" })
}

/// O que o adw-gtk3 tem e o Adwaita do GTK não: o negrito dos botões (o `button { font-weight: bold }` do
/// libadwaita.css dele), que dá peso aos títulos das linhas dos popups e aos botões das janelas. Vai junto com a troca
/// (stand_in_theme), na prioridade do tema: o CSS dos componentes, na APPLICATION, vence.
pub const STAND_IN_CSS: &str = "button { font-weight: bold; }\n";

thread_local! {
    /// O Adwaita posto no lugar do adw-gtk3, enquanto é o tema das janelas, e o provider do STAND_IN_CSS
    static STAND_IN: RefCell<(Option<&'static str>, Option<gtk4::CssProvider>)> = const { RefCell::new((None, None)) };
}

/// Põe o tema do theme_stand_in nas janelas e lembra que é uma troca
fn set_stand_in(settings: &gtk4::Settings, name: &'static str) {
    STAND_IN.with(|s| s.borrow_mut().0 = Some(name));
    settings.set_gtk_theme_name(Some(name));
    stand_in_css(settings);
}

/// O STAND_IN_CSS enquanto o tema das janelas é o posto por uma troca; tirado com outro (um Adwaita escolhido de
/// verdade não o leva)
fn stand_in_css(settings: &gtk4::Settings) {
    let Some(display) = gdk::Display::default() else { return };
    let current = settings.gtk_theme_name().unwrap_or_default();
    STAND_IN.with(|s| {
        let mut s = s.borrow_mut();
        let active = s.0.is_some_and(|name| name == current);
        if !active {
            s.0 = None;
        }
        match (active, s.1.is_some()) {
            (true, false) => {
                let provider = gtk4::CssProvider::new();
                provider.load_from_string(STAND_IN_CSS);
                #[allow(deprecated)] // sem substituto no GTK 4.18
                gtk4::style_context_add_provider_for_display(&display, &provider, gtk4::STYLE_PROVIDER_PRIORITY_THEME);
                s.1 = Some(provider);
            }
            (false, true) => {
                #[allow(deprecated)]
                gtk4::style_context_remove_provider_for_display(&display, &s.1.take().unwrap());
            }
            _ => {}
        }
    });
}

/// Troca o tema das janelas pelo do theme_stand_in, com o STAND_IN_CSS. Mudar a propriedade avisa de novo, já com o
/// Adwaita: não troca outra vez, e o CSS fica.
pub fn stand_in_theme(settings: &gtk4::Settings) {
    let theme = settings.gtk_theme_name().unwrap_or_default();
    match theme_stand_in(&theme, gtk4::minor_version()) {
        Some(name) => set_stand_in(settings, name),
        None => stand_in_css(settings),
    }
}

/// O tema das janelas para o tema da sessão: o do theme_stand_in, ou o próprio
pub fn window_theme(session: &str, gtk_minor: u32) -> String {
    theme_stand_in(session, gtk_minor).map_or_else(|| session.to_string(), str::to_string)
}

/// O prefer-dark do GTK para o color-scheme da sessão (org.gnome.desktop.interface), num GTK antes do 4.20. A partir
/// dele, o GTK segue o color-scheme sozinho, e o prefer-dark é obsoleto (gravá-lo daria um aviso): None.
pub fn prefers_dark(color_scheme: &str, gtk_minor: u32) -> Option<bool> {
    (gtk_minor < 20).then(|| color_scheme == "prefer-dark")
}

/// Segue o gtk-theme e o color-scheme da sessão (org.gnome.desktop.interface, que o sway-theme e o app Tema gravam)
/// com a janela aberta. Depois do set_gtk_theme_name do stand_in_theme, o valor do app vale mais que o da sessão, e o
/// GTK não troca mais o tema sozinho (nem avisa): o Claro do app Tema deixava a janela escura. E o GTK 4.18 lê o
/// prefer-dark só do settings.ini, ao abrir: com o Adwaita no lugar do adw-gtk3, a janela ficava no escuro dele.
/// Daqui, cada troca da sessão grava os dois de novo (window_theme, prefers_dark). Sem o schema (sem o
/// gsettings-desktop-schemas), nada; sem a chave color-scheme (um schema antigo), só o tema.
pub fn follow_session_theme(settings: &gtk4::Settings) {
    watch_session(settings, true);
}

const SCHEMA: &str = "org.gnome.desktop.interface";

fn session_schema() -> Option<gtk4::gio::SettingsSchema> {
    gtk4::gio::SettingsSchemaSource::default()?.lookup(SCHEMA, true)
}

/// O follow_session_theme, com ou sem o color-scheme (as superfícies dos componentes, escuras ou claras pelo tema da config, não o seguem)
fn watch_session(settings: &gtk4::Settings, follow_scheme: bool) {
    let Some(schema) = session_schema() else { return };
    let scheme = follow_scheme && schema.has_key("color-scheme");
    let interface = gtk4::gio::Settings::new(SCHEMA);
    let apply = {
        let settings = settings.clone();
        move |interface: &gtk4::gio::Settings| {
            if let Some(dark) = scheme.then(|| prefers_dark(&interface.string("color-scheme"), gtk4::minor_version())).flatten() {
                #[allow(deprecated)] // obsoleto só a partir do 4.20, que não entra aqui
                if settings.is_gtk_application_prefer_dark_theme() != dark {
                    settings.set_gtk_application_prefer_dark_theme(dark);
                }
            }
            let session = interface.string("gtk-theme");
            match theme_stand_in(&session, gtk4::minor_version()) {
                // Com o nome já posto pelo apply_look (um tema claro no Misto), falta lembrar a troca e o CSS dela
                Some(name)
                    if settings.gtk_theme_name().as_deref() != Some(name) || STAND_IN.with(|s| s.borrow().0) != Some(name) =>
                {
                    set_stand_in(&settings, name)
                }
                Some(_) => {}
                None => {
                    // Um Adwaita escolhido de verdade não é troca, mesmo com o nome igual: sai o STAND_IN_CSS
                    STAND_IN.with(|s| s.borrow_mut().0 = None);
                    if settings.gtk_theme_name().as_deref() != Some(session.as_str()) {
                        settings.set_gtk_theme_name(Some(&session));
                    }
                    stand_in_css(&settings);
                }
            }
        }
    };
    let on_change = apply.clone();
    interface.connect_changed(None, move |interface, key| {
        if key == "gtk-theme" || key == "color-scheme" {
            on_change(interface);
        }
    });
    // O GSettings só avisa de uma chave lida depois de ligado o sinal (com o dconf, uma não lida pode nunca avisar):
    // ler já aplica, e pega uma troca entre o início do GTK e aqui
    apply(&interface);
    // O GSettings só avisa enquanto vive: fica até o fim do processo
    std::mem::forget(interface);
}

/// O tema do GTK das superfícies do desktop (os popups da barra, os modais, a dock, os avisos, a grade, o OSD e o
/// Alt+Tab): o dos componentes, claro só no modo Claro (config::Config::look), agora e a cada troca do config.toml.
/// No escuro, o prefer-dark e o stand_in_theme agora e a cada troca do gtk-theme da sessão (o color-scheme não
/// conta). Sem o stand-in, com o adw-gtk3-dark num GTK antes do 4.20, o texto vinha do CSS claro dele (o
/// gtk-dark.css é o mesmo): os títulos pretos nos cartões escuros do popup das notificações. Depois do gtk::init.
pub fn follow_look() {
    let Some(settings) = gtk4::Settings::default() else { return };
    apply_look(&settings);
    // Os sinais e o monitor, uma vez por processo (um modal novo passa por aqui outra vez)
    if FOLLOWING.replace(true) {
        return;
    }
    settings.connect_gtk_theme_name_notify(apply_look);
    watch_session(&settings, false);
    let file = swaydesk_common::config::path();
    let readable = file.clone();
    let light = || swaydesk_common::config::load().look().light().to_string();
    let monitor = live::watch_css(
        &file,
        light(),
        live::DEBOUNCE,
        move || swaydesk_common::config::file_is_readable(&readable).then(light),
        move |_| apply_look(&settings),
    );
    if let Some(monitor) = monitor {
        std::mem::forget(monitor); // vive até o processo sair
    }
}

thread_local! {
    static FOLLOWING: Cell<bool> = const { Cell::new(false) };
    /// Se o tema de agora é o claro posto pelo apply_look
    static LIT: Cell<bool> = const { Cell::new(false) };
}

/// O prefer-dark e o tema do processo para o fundo dos componentes. No claro, o Adwaita que vem na libgtk (o tema da
/// sessão pode ser um sem CSS para o GTK 4); na volta ao escuro, o da sessão outra vez, se ele servir ao escuro
/// (gtk_theme::keeps_for_dark), senão o Adwaita com o prefer-dark.
fn apply_look(settings: &gtk4::Settings) {
    let light = swaydesk_common::config::load().look().light();
    let was_light = LIT.replace(light);
    #[allow(deprecated)] // o prefer-dark é obsoleto a partir do 4.20, mas ainda vale lá
    // No escuro, sempre: o GTK 4.24 não escurece só com o valor vindo do settings.ini, e sim com o que o processo põe
    if !light || settings.is_gtk_application_prefer_dark_theme() {
        settings.set_gtk_application_prefer_dark_theme(!light);
    }
    if light {
        STAND_IN.with(|s| s.borrow_mut().0 = None);
        if settings.gtk_theme_name().as_deref() != Some("Adwaita") {
            settings.set_gtk_theme_name(Some("Adwaita"));
        }
        stand_in_css(settings);
    } else {
        if was_light {
            // O da sessão vem do GSettings: o portal pode não ter entregue a troca ao GTK, e o reset devolveria o
            // tema de antes, que, se claro, ia para o Adwaita logo abaixo, e o GTK já não ouviria o portal
            match session_schema() {
                Some(_) => {
                    let theme = gtk4::gio::Settings::new(SCHEMA).string("gtk-theme");
                    settings.set_gtk_theme_name(Some(&theme));
                }
                None => settings.reset_property("gtk-theme-name"),
            }
        }
        stand_in_theme(settings);
        // Um tema que não serve aos componentes escuros (um claro, no Misto) sai só deste processo; a troca do tema da
        // sessão chega pelo watch_session e passa por aqui outra vez
        let theme = settings.gtk_theme_name().unwrap_or_default();
        if !keeps_for_dark(&theme, gtk4::minor_version(), &gtk_theme_dirs()) {
            settings.set_gtk_theme_name(Some("Adwaita"));
            stand_in_css(settings);
        }
    }
}

/// O stand_in_theme agora e a cada troca do tema (follow_session_theme). Depois do gtk::init (no startup do
/// Application).
pub fn follow_theme_stand_in() {
    if let Some(settings) = gtk4::Settings::default() {
        stand_in_theme(&settings);
        settings.connect_gtk_theme_name_notify(stand_in_theme);
        follow_session_theme(&settings);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sway_events_that_close_a_popup_and_a_tray_menu() {
        let window = |change: &str, id: i64| format!(r#"{{"change":"{change}","container":{{"id":{id}}}}}"#);
        // (o evento, fecha um popup, fecha um menu da bandeja), com a janela 7 em foco na abertura
        for (line, popup, menu) in [
            (window("focus", 8), true, true),
            (window("focus", 7), false, false),
            (window("new", 8), true, true),
            (window("new", 7), false, true), // nascida antes da leitura
            (window("title", 8), false, false),
            (window("close", 7), false, false),
            (r#"{"change":"focus","current":{},"old":{}}"#.to_string(), true, true),
            (r#"{"change":"init","current":{}}"#.to_string(), true, true),
            (r#"{"change":"empty","current":{}}"#.to_string(), false, false),
            (r#"{"first":false,"payload":""}"#.to_string(), false, false), // um tick
            (r#"{"first":false,"payload":"swaydesk-close-popups"}"#.to_string(), true, true), // o lançador
            ("garbage".to_string(), false, false),
        ] {
            assert_eq!(leaving(&line, Some(7), false).is_some(), popup, "popup: {line}");
            assert_eq!(leaving(&line, Some(7), true).is_some(), menu, "menu: {line}");
        }
        assert!(is_close_tick(br#"{"first":false,"payload":"swaydesk-close-popups"}"#));
        assert!(!is_close_tick(br#"{"change":"title","container":{"id":8,"name":"swaydesk-close-popups"}}"#));
        // Sem saber a janela de antes, qualquer uma conta
        assert!(leaving(&window("focus", 7), None, false).is_some());
    }

    #[test]
    fn the_focus_leaf_does_not_need_a_focused_node() {
        let tree = |focus: &str, inside: &str| format!(
            r#"{{"id":1,"focus":[2],"nodes":[{{"id":2,"focus":[3],"nodes":[{{"id":3,"focus":[{focus}],"nodes":[{inside}],"floating_nodes":[{{"id":9,"focus":[]}}]}}]}}]}}"#
        );
        assert_eq!(focus_leaf(tree("", "").as_bytes()), Some(3)); // a área vazia
        assert_eq!(focus_leaf(tree("5,4", r#"{"id":4,"focus":[]},{"id":5,"focus":[]}"#).as_bytes()), Some(5));
        assert_eq!(focus_leaf(tree("9,4", r#"{"id":4,"focus":[]}"#).as_bytes()), Some(9)); // uma flutuante
        assert_eq!(focus_leaf(b"timeout"), None);
    }

    #[test]
    fn adw_gtk3_stands_in_as_adwaita_before_gtk_4_20() {
        assert_eq!(theme_stand_in("adw-gtk3-dark", 18), Some("Adwaita-dark"));
        assert_eq!(theme_stand_in("adw-gtk3", 18), Some("Adwaita"));
        assert_eq!(theme_stand_in("adw-gtk3-dark", 20), None);
        assert_eq!(theme_stand_in("Mint-Y-Dark-Teal", 18), None);
        assert_eq!(theme_stand_in("Adwaita-dark", 18), None);
    }

    #[test]
    fn a_session_theme_change_gives_the_stand_in_or_the_theme_itself() {
        assert_eq!(window_theme("adw-gtk3", 18), "Adwaita");
        assert_eq!(window_theme("adw-gtk3-dark", 18), "Adwaita-dark");
        assert_eq!(window_theme("Mint-Y-Dark-Teal", 18), "Mint-Y-Dark-Teal");
        assert_eq!(window_theme("adw-gtk3", 20), "adw-gtk3");
    }

    #[test]
    fn the_session_color_scheme_gives_prefer_dark_before_gtk_4_20() {
        assert_eq!(prefers_dark("prefer-dark", 18), Some(true));
        assert_eq!(prefers_dark("default", 18), Some(false));
        assert_eq!(prefers_dark("prefer-light", 18), Some(false));
        // A partir do 4.20 o GTK segue o color-scheme sozinho (e o prefer-dark é obsoleto)
        assert_eq!(prefers_dark("prefer-dark", 20), None);
    }

    #[test]
    fn focused_window_follows_the_focus_list() {
        let tree = serde_json::json!({
            "type": "root", "focus": [2], "nodes": [
                {"id": 1, "type": "output", "focus": [], "nodes": []},
                {"id": 2, "type": "output", "focus": [4], "nodes": [
                    {"id": 3, "type": "con", "nodes": []},
                    {"id": 4, "type": "workspace", "focus": [5], "nodes": [], "floating_nodes": [
                        {"id": 5, "type": "floating_con", "nodes": []}]}]}]});
        assert_eq!(focused_window(&tree), Some(5));
        assert_eq!(focused_window(&serde_json::json!({"type": "workspace", "nodes": []})), None);
    }

    #[test]
    fn the_popup_list_matches_python() {
        let Some(path) = swaydesk_common::reference::repo_file(env!("CARGO_MANIFEST_DIR"), "home/.local/bin/waybar_popup.py") else { return };
        let python = std::fs::read_to_string(path).unwrap();
        for name in POPUPS {
            assert!(python.contains(&format!("\"{name}\"")), "{name}");
        }
    }

    #[test]
    fn concurrent_log_lines_never_interleave() {
        // O popup novo ("opened again") e o velho ("SIGTERM") escrevem no mesmo log ao mesmo tempo
        let dir = std::env::temp_dir().join(format!("swaydesk-ui-log-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("waybar-popups.log");
        let _ = std::fs::remove_file(&path);
        let threads: Vec<_> = (0..8)
            .map(|i| {
                let path = path.clone();
                std::thread::spawn(move || {
                    for _ in 0..300 {
                        log_to(&path, &format!("popup-{i}"), "opened again: SIGTERM to the open one");
                    }
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(text.lines().count(), 8 * 300);
        for line in text.lines() {
            let (_, rest) = line.split_at(19);
            assert!(
                rest.starts_with(" popup-") && rest.ends_with(": opened again: SIGTERM to the open one") && rest.matches(':').count() == 2,
                "{line}"
            );
        }
    }
}

/// Um botão só com o ícone, com a dica e o nome para o leitor de tela (sem ele, o GTK 4 diz só "botão").
pub fn icon_button(icon: &str, label: &str) -> gtk4::Button {
    let button = gtk4::Button::from_icon_name(icon);
    button.set_tooltip_text(Some(label));
    button.update_property(&[gtk4::accessible::Property::Label(label)]);
    button
}

/// O nome do processo para o leitor de tela: a marca, sem tradução. O AT-SPI usa o prgname (sem ele, "Unnamed"), e
/// o gtk4::init não o põe sozinho. Ele vira também o app_id no Wayland, que nenhuma regra dos popups usa (são
/// superfícies layer-shell).
pub const APP_NAME: &str = "Swaydesk";

/// O gtk4::init dos componentes sem Application (os popups, a gaveta, a dock, as notificações...), com o nome do
/// app antes.
pub fn gtk_init() -> Result<(), glib::BoolError> {
    glib::set_prgname(Some(APP_NAME));
    glib::set_application_name(APP_NAME);
    gtk4::init()
}
