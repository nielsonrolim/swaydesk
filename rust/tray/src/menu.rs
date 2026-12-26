//! O menu de um item (com.canonical.dbusmenu), numa superfície própria: cobre o monitor abaixo da barra, fica
//! com o teclado só enquanto está aberta (Esc), e um clique fora do menu a destrói. Sem popover e sem grab.
use crate::host::Host;
use crate::{call, icons, log};
use gtk4::gdk;
use gtk4::gio::{self, prelude::*};
use gtk4::glib::{self, Variant};
use gtk4::prelude::*;
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;
use std::time::{Duration, Instant};
use swaydesk_tray_logic::menu::{Entry, Kind, Toggle};
use swaydesk_tray_logic::registry::Item;

const DBUSMENU: &str = "com.canonical.dbusmenu";
/// Um menu que chega depois disto já não é o que se pediu: abrir tomaria o teclado de quem está fazendo outra coisa.
pub(crate) const LATE: Duration = Duration::from_millis(1500);
/// Como nos popups (swaydesk-ui): o Sway tira o foco por um instante quando o ponteiro passa de uma superfície a
/// outra, e logo depois de a janela aparecer.
const FOCUS_OUT_GRACE: Duration = Duration::from_millis(150);
const RENDER_GRACE: Duration = Duration::from_millis(700);
const AFTER_MAP: Duration = Duration::from_millis(100);

pub(crate) fn debug() -> bool {
    std::env::var_os("SWAYDESK_TRAY_DEBUG").is_some()
}

struct State {
    item: Item,
    /// O IconThemePath do item, e a escala, para os ícones das linhas.
    folder: String,
    scale: i32,
    icons: RefCell<Vec<Rc<icons::Icon>>>,
    service: String,
    path: String,
    root: RefCell<Entry>,
    expanded: RefCell<HashSet<i32>>,
    list: gtk4::Box,
    /// A linha com o foco do teclado, para ele voltar a ela depois de redesenhar.
    focused: Cell<Option<i32>>,
    loading: Cell<bool>,
    again: Cell<bool>,
}

pub(crate) struct Menu {
    pub item: Item,
    windows: Vec<gtk4::Window>,
    /// Os controles de cada linha e o sinal do menu só guardam referências fracas: quem segura é o menu aberto.
    _state: Rc<State>,
    bus: gio::DBusConnection,
    subscription: Option<gio::SignalSubscriptionId>,
    monitors: Option<(gio::ListModel, glib::SignalHandlerId)>,
    /// Na superfície com o teclado, que volta para `spare`.
    active: Option<(glib::SignalHandlerId, FocusTimer)>,
}

impl Menu {
    /// Esconde as superfícies e as guarda em `spare`: no GTK 4.18 (Debian 13), destruir uma janela desenhada por
    /// cairo com o compositor desenhando por software deixa os buffers dela para trás.
    pub fn close(mut self, host: std::rc::Weak<Host>) {
        if let Some(id) = self.subscription.take() {
            self.bus.signal_unsubscribe(id);
        }
        if let Some((monitors, id)) = self.monitors.take() {
            monitors.disconnect(id);
        }
        if let (Some((id, timer)), Some(window)) = (self.active.take(), self.windows.first()) {
            window.disconnect(id);
            disarm(&timer);
        }
        // Depois do evento que pediu o fechamento (uma tecla numa linha do menu, por exemplo)
        let (windows, state) = (std::mem::take(&mut self.windows), self._state);
        glib::idle_add_local_once(move || {
            let _keep = state;
            for window in windows {
                window.set_visible(false);
                window.set_child(gtk4::Widget::NONE);
                if let Some(host) = host.upgrade() {
                    host.spare.borrow_mut().push(window);
                }
            }
        });
    }
}

fn about_to_show(host: &Host, service: &str, path: &str, id: i32, done: impl FnOnce() + 'static) {
    let target = (service, path, DBUSMENU, "AboutToShow");
    // O erro não importa: há menus sem AboutToShow
    call(&host.bus, target, Some(&(id,).to_variant()), move |_| done());
}

fn get_layout(host: &Host, service: &str, path: &str, done: impl FnOnce(Option<Entry>) + 'static) {
    let target = (service, path, DBUSMENU, "GetLayout");
    let args = (0i32, -1i32, Vec::<String>::new()).to_variant();
    let service = service.to_string();
    call(&host.bus, target, Some(&args), move |reply| match reply {
        Ok(reply) => done(Entry::parse(&reply.child_value(1))),
        Err(e) => {
            log(format_args!("menu does not answer: {service}: {e}"));
            done(None)
        }
    });
}

/// Desde o clique: outra janela ou outro workspace (um atalho) desfaz o pedido ou fecha o menu aberto.
pub(crate) fn watch(host: &Rc<Host>) -> swaydesk_ui::FocusWatch {
    let weak = Rc::downgrade(host);
    swaydesk_ui::watch_focus(move |why| {
        if let Some(host) = weak.upgrade() {
            host.close_menu(why);
        }
    })
}

/// Pede o menu e só abre a superfície quando ele chega: um item mudo não toma o teclado. `watching`: a vigia do
/// foco que já está de pé desde o clique (o Activate que falhou).
pub(crate) fn open(
    host: &Rc<Host>,
    item: &Item,
    path: &str,
    anchor: &gtk4::Widget,
    since: Instant,
    watching: Option<swaydesk_ui::FocusWatch>,
) {
    host.close_menu("another menu");
    let asked = host.menu_asked.get();
    *host.pending.borrow_mut() = Some((item.clone(), since));
    *host.focus.borrow_mut() = Some(watching.unwrap_or_else(|| watch(host)));
    let (host, item, path, anchor) = (Rc::downgrade(host), item.clone(), path.to_string(), anchor.downgrade());
    let Some(strong) = host.upgrade() else { return };
    let (service, menu_path) = (item.service.clone(), path.clone());
    about_to_show(&strong, &service, &menu_path, 0, move || {
        let Some(strong) = host.upgrade() else { return };
        let (service, menu_path) = (item.service.clone(), path.clone());
        get_layout(&strong, &service, &menu_path, move |root| {
            let Some(host) = host.upgrade() else { return };
            if host.menu_asked.get() != asked {
                return;
            }
            // O pedido acabou, com menu ou sem: deixado pendente, o próximo clique no ícone seria tomado por um que fecha
            host.pending.take();
            // Sem o ícone (a barra redesenhada, o monitor que saiu) ou sem resposta
            let (Some(anchor), Some(root)) = (anchor.upgrade(), root) else {
                host.focus.take();
                return;
            };
            if since.elapsed() > LATE {
                log(format_args!("menu too late: {}", item.id()));
            } else if locked() {
                log(format_args!("menu dropped, the screen is locked: {}", item.id()));
            } else if !root.children.is_empty() {
                show(&host, item, path, root, &anchor);
            }
            if host.menu.borrow().is_none() {
                host.focus.take();
            }
        });
    });
}

/// Os bloqueios de tela que o sway-lock sobe, e os outros usuais (o nome do processo, até 15 letras).
const LOCKERS: [&str; 6] = ["swaydesk-lock", "sway-lock-gtk", "swaylock", "gtklock", "hyprlock", "waylock"];

/// De um /proc/PID/status: um bloqueio de tela deste usuário. Um zumbi não bloqueia nada (o ajudante de um locker, no
/// fim). O dono é o do campo Uid: a pasta de um processo que não se deixa inspecionar é do root.
fn is_locker(status: &str, me: &str) -> bool {
    let field = |key: &str| status.lines().find_map(|l| l.strip_prefix(key)).map(str::trim).unwrap_or_default();
    LOCKERS.contains(&field("Name:"))
        && !field("State:").starts_with(['Z', 'X'])
        && field("Uid:").split_ascii_whitespace().next() == Some(me)
}

/// O desfoque do papel de parede e a conferência são o mesmo programa do bloqueio, e não bloqueiam.
fn only_the_wallpaper(cmdline: &[u8]) -> bool {
    let mut args = cmdline.split(|b| *b == 0);
    // Como sway-lock-blur (o nome em argv[0]) o programa roda sem o --blur
    args.next().is_some_and(|name| name.ends_with(b"sway-lock-blur")) || args.any(|arg| arg == b"--blur" || arg == b"--check")
}

/// Um bloqueio de tela deste usuário está de pé. Sem conseguir ler o /proc, conta como bloqueada.
fn locked() -> bool {
    let Ok(own) = std::fs::read_to_string("/proc/self/status") else { return true };
    let me = own.lines().find_map(|l| l.strip_prefix("Uid:")).and_then(|l| l.split_ascii_whitespace().next()).unwrap_or_default();
    let Ok(processes) = std::fs::read_dir("/proc") else { return true };
    processes.flatten().any(|process| {
        process.file_name().as_encoded_bytes().iter().all(u8::is_ascii_digit)
            && std::fs::read_to_string(process.path().join("status")).is_ok_and(|status| is_locker(&status, me))
            && !std::fs::read(process.path().join("cmdline")).is_ok_and(|line| only_the_wallpaper(&line))
    })
}

/// A tela bloqueou: o menu sai na hora, sem a carência.
fn close_if_locked(host: &Rc<Host>, asked: u64) {
    if host.menu_asked.get() == asked && locked() {
        host.close_menu("screen locked");
    }
}

/// Uma camada que cobre o monitor abaixo da barra. Os controles valem para as duas funções dela: com um filho (o
/// menu), fecha no clique fora dele e no Esc; sem filho (os outros monitores), em qualquer clique.
fn new_surface(host: &Rc<Host>) -> gtk4::Window {
    let window = gtk4::Window::new();
    window.init_layer_shell();
    window.set_layer(Layer::Overlay);
    window.set_namespace("swaydesk-tray-menu");
    for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
        window.set_anchor(edge, true);
    }
    window.add_css_class("tray-overlay");
    // Por cima das zonas reservadas (a dock em "always"): um clique nelas também fecha o menu
    window.set_exclusive_zone(-1);

    let click = gtk4::GestureClick::new();
    click.set_button(0);
    let weak = Rc::downgrade(host);
    // Ao soltar o botão: esconder a janela com ele apertado deixa o GTK com o estado "ativo" preso
    click.connect_released(move |gesture, _, x, y| {
        let inside = gesture.widget().and_downcast::<gtk4::Window>().is_some_and(|window| {
            let hit = window.pick(x, y, gtk4::PickFlags::DEFAULT);
            window.child().zip(hit).is_some_and(|(keep, hit)| hit == keep || hit.is_ancestor(&keep))
        });
        if let (false, Some(host)) = (inside, weak.upgrade()) {
            host.close_menu("click outside");
        }
    });
    window.add_controller(click);

    let keys = gtk4::EventControllerKey::new();
    keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let weak = Rc::downgrade(host);
    keys.connect_key_pressed(move |_, key, _, _| match (key, weak.upgrade()) {
        (gdk::Key::Escape, Some(host)) => {
            host.close_menu("Esc");
            glib::Propagation::Stop
        }
        _ => glib::Propagation::Proceed,
    });
    window.add_controller(keys);
    window
}

/// `top`: a altura da barra, que fica de fora e continua clicável. Supõe a barra encostada no topo da tela, como a
/// do Swaydesk; com outro painel acima dela (o protótipo sob uma Waybar), a camada cobriria parte dos ícones.
fn surface(host: &Rc<Host>, monitor: &gdk::Monitor, keyboard: KeyboardMode, top: i32) -> gtk4::Window {
    let spare = host.spare.borrow_mut().pop();
    let window = spare.unwrap_or_else(|| new_surface(host));
    window.set_monitor(monitor);
    window.set_margin(Edge::Top, top);
    window.set_keyboard_mode(keyboard);
    window
}

fn show(host: &Rc<Host>, item: Item, path: String, root: Entry, anchor: &gtk4::Widget) {
    let Some(bar) = anchor.native() else { return };
    let display = anchor.display();
    let Some(monitor) = bar.surface().and_then(|s| display.monitor_at_surface(&s)) else { return };

    let list = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    let scroll = gtk4::ScrolledWindow::new();
    scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    scroll.set_propagate_natural_height(true);
    scroll.set_propagate_natural_width(true);
    scroll.set_max_content_height(monitor.geometry().height() - 80);
    scroll.set_child(Some(&list));
    scroll.set_widget_name("tray-menu");
    scroll.set_valign(gtk4::Align::Start);
    scroll.set_margin_top(4);

    let folder = {
        let entries = host.entries.borrow();
        let entry = entries.iter().find(|e| e.item == item);
        entry.and_then(|e| e.props.borrow().as_ref().map(|p| p.icon_theme_path.clone())).unwrap_or_default()
    };
    let state = Rc::new(State {
        item: item.clone(),
        folder,
        scale: anchor.scale_factor().max(1),
        icons: Default::default(),
        service: item.service.clone(),
        path: path.clone(),
        root: RefCell::new(root),
        expanded: Default::default(),
        list,
        focused: Default::default(),
        loading: Default::default(),
        again: Default::default(),
    });
    fill(host, &state);

    // Junto do ícone (a janela da barra ocupa a largura do monitor). Na metade direita o menu é preso pela
    // direita: um submenu que o alargue cresce para dentro da tela
    let (left, right) = anchor
        .compute_bounds(bar.upcast_ref::<gtk4::Widget>())
        .map_or((0, 0), |b| (b.x() as i32, (b.x() + b.width()) as i32));
    let screen = monitor.geometry().width();
    if left > screen / 2 {
        scroll.set_halign(gtk4::Align::End);
        scroll.set_margin_end((screen - right).max(4));
    } else {
        scroll.set_halign(gtk4::Align::Start);
        scroll.set_margin_start(left.max(4));
    }

    let top = bar.upcast_ref::<gtk4::Widget>().height();
    let window = surface(host, &monitor, KeyboardMode::Exclusive, top);
    window.set_child(Some(&scroll));
    let mut windows = vec![window];

    // Nos outros monitores, uma camada só para o clique fora
    let monitors = display.monitors();
    for other in monitors.iter::<gdk::Monitor>().flatten().filter(|m| *m != monitor) {
        windows.push(surface(host, &other, KeyboardMode::None, top));
    }
    // Um monitor que entra ou sai fecha o menu
    let weak = Rc::downgrade(host);
    let changed = monitors.connect_items_changed(move |_, _, _, _| {
        let weak = weak.clone();
        glib::idle_add_local_once(move || {
            if let Some(host) = weak.upgrade() {
                host.close_menu("monitors changed");
            }
        });
    });

    let (weak, state_weak) = (Rc::downgrade(host), Rc::downgrade(&state));
    let subscription = host.bus.signal_subscribe(
        Some(&state.service),
        Some(DBUSMENU),
        None,
        Some(&state.path),
        None,
        gio::DBusSignalFlags::NONE,
        move |_, _, _, _, signal, _| {
            if !matches!(signal, "LayoutUpdated" | "ItemsPropertiesUpdated") {
                return;
            }
            if let (Some(host), Some(state)) = (weak.upgrade(), state_weak.upgrade()) {
                reload(&host, &state);
            }
        },
    );
    let active = close_on_focus_out(host, &windows[0]);
    for window in &windows {
        window.present();
    }
    // O teclado começa na primeira linha. Uma superfície reaproveitada não a foca sozinha; a primeira já a traz
    // focada, e mais um passo iria para a segunda
    if state.list.focus_child().is_none() {
        state.list.child_focus(gtk4::DirectionType::TabForward);
    }
    log(format_args!("menu open: {} entries={}", item.id(), state.root.borrow().children.len()));
    if debug() {
        log_separators(&state.list);
    }
    *host.menu.borrow_mut() = Some(Menu {
        item,
        windows,
        _state: state,
        bus: host.bus.clone(),
        subscription: Some(subscription),
        monitors: Some((monitors, changed)),
        active: Some(active),
    });
}

/// O prazo que fecha o menu cuja janela não é a ativa.
type FocusTimer = Rc<Cell<Option<glib::SourceId>>>;

fn disarm(timer: &FocusTimer) {
    if let Some(timer) = timer.take() {
        timer.remove();
    }
}

fn arm(host: &Rc<Host>, window: &gtk4::Window, timer: &FocusTimer, wait: Duration) {
    disarm(timer);
    let (weak, window, asked) = (Rc::downgrade(host), window.downgrade(), host.menu_asked.get());
    let fired = timer.clone();
    timer.set(Some(glib::timeout_add_local_once(wait, move || {
        fired.set(None);
        let (Some(host), Some(window)) = (weak.upgrade(), window.upgrade()) else { return };
        if host.menu_asked.get() == asked && !window.is_active() {
            host.close_menu("focus-out");
        }
    })));
}

/// Outra camada que toma o teclado (o menu de sessão, a gaveta) não dá evento no Sway: o menu sai quando a janela
/// dele deixa de ser a ativa, ou retomaria o teclado quando aquela saísse.
fn close_on_focus_out(host: &Rc<Host>, window: &gtk4::Window) -> (glib::SignalHandlerId, FocusTimer) {
    let (weak, shown) = (Rc::downgrade(host), Instant::now());
    let timer = FocusTimer::default();
    let pending = timer.clone();
    // Entre a conferência e o mapeamento a tela pode bloquear: mais uma logo depois, e a cada mudança de ativa
    let asked = host.menu_asked.get();
    let again = weak.clone();
    glib::timeout_add_local_once(AFTER_MAP, move || {
        if let Some(host) = again.upgrade() {
            close_if_locked(&host, asked);
        }
    });
    let id = window.connect_is_active_notify(move |window| {
        let Some(host) = weak.upgrade() else { return };
        if window.is_active() {
            disarm(&pending);
        } else {
            // Dentro da carência do render, a conferência fica para o fim dela
            arm(&host, window, &pending, FOCUS_OUT_GRACE.max(RENDER_GRACE.saturating_sub(shown.elapsed())));
        }
        // Fora do sinal: fechar mexe na própria janela
        let weak = Rc::downgrade(&host);
        glib::idle_add_local_once(move || {
            if let Some(host) = weak.upgrade() {
                close_if_locked(&host, asked);
            }
        });
    });
    (id, timer)
}

/// Para os testes: a altura com que os separadores saíram (o CSS de quem usa a biblioteca pode zerá-la).
fn log_separators(list: &gtk4::Box) {
    let list = list.downgrade();
    glib::timeout_add_local_once(Duration::from_millis(200), move || {
        let mut next = list.upgrade().and_then(|l| l.first_child());
        while let Some(child) = next {
            if child.is::<gtk4::Separator>() {
                log(format_args!("separator height: {}", child.height()));
            }
            next = child.next_sibling();
        }
    });
}

/// Uma leitura de cada vez; redesenha só se o menu mudou (um clique no meio não se perde).
fn reload(host: &Rc<Host>, state: &Rc<State>) {
    if state.loading.replace(true) {
        state.again.set(true);
        return;
    }
    let (weak, state_weak) = (Rc::downgrade(host), Rc::downgrade(state));
    get_layout(host, &state.service, &state.path, move |root| {
        let (Some(host), Some(state)) = (weak.upgrade(), state_weak.upgrade()) else { return };
        state.loading.set(false);
        if let Some(root) = root {
            if *state.root.borrow() != root {
                *state.root.borrow_mut() = root;
                fill(&host, &state);
            }
        }
        if state.again.replace(false) {
            reload(&host, &state);
        }
    });
}

fn fill(host: &Rc<Host>, state: &Rc<State>) {
    while let Some(child) = state.list.first_child() {
        state.list.remove(&child);
    }
    state.icons.borrow_mut().clear();
    let root = state.root.borrow().clone();
    let focused = state.focused.get();
    append(host, state, &root.children, 0, has_icons(&root.children));
    state.focused.set(focused);
    let mut rows = vec![];
    describe(state, &root.children, &mut rows);
    // As linhas em que o teclado para, na ordem: ">" submenu, "+" marcada
    if debug() {
        log(format_args!("menu rows: {}", rows.join("|")));
    }
}

fn describe(state: &State, entries: &[Entry], out: &mut Vec<String>) {
    for entry in entries.iter().filter(|e| e.kind != Kind::Separator) {
        if entry.enabled {
            let on = matches!(entry.toggle, Toggle::Check(true) | Toggle::Radio(true));
            out.push(format!("{}{}{}", entry.label, if entry.submenu { ">" } else { "" }, if on { "+" } else { "" }));
        }
        if entry.submenu && state.expanded.borrow().contains(&entry.id) {
            describe(state, &entry.children, out);
        }
    }
}

fn has_icons(entries: &[Entry]) -> bool {
    entries.iter().any(|e| !e.icon_name.is_empty() || e.icon_data.is_some() || has_icons(&e.children))
}

/// O nome vale se é um caminho, se a pasta do item pode tê-lo ou se o tema o tem; senão, a figura que veio.
fn row_icon(state: &State, entry: &Entry) -> gtk4::Image {
    const SIZE: i32 = 16;
    let image = gtk4::Image::new();
    image.set_pixel_size(SIZE);
    let icon = icons::Icon::row(format!("{} row {}", state.item.id(), entry.id), image.clone());
    let (name, pixels) = (entry.icon_name.as_str(), SIZE * state.scale);
    let themed = || gdk::Display::default().is_some_and(|d| gtk4::IconTheme::for_display(&d).has_icon(name));
    if name.starts_with('/') {
        icon.file_or_data(name, pixels, entry.icon_data.clone());
    } else if !name.is_empty() && std::path::Path::new(&state.folder).is_absolute() && entry.icon_data.is_none() {
        icon.in_folder(&state.folder, name, pixels, None);
    } else if !name.is_empty() && themed() {
        icon.named(name, None);
    } else if let Some(data) = &entry.icon_data {
        icon.data(data.clone(), pixels);
    }
    state.icons.borrow_mut().push(icon);
    image
}

fn append(host: &Rc<Host>, state: &Rc<State>, entries: &[Entry], depth: i32, icons: bool) {
    for entry in entries {
        if entry.kind == Kind::Separator {
            state.list.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));
            continue;
        }
        let open = entry.submenu && state.expanded.borrow().contains(&entry.id);
        let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
        row.set_margin_start(depth * 16);
        let mark = gtk4::Label::new(Some(match entry.toggle {
            Toggle::Check(true) => "✓",
            Toggle::Radio(true) => "●",
            Toggle::Radio(false) => "○",
            _ => "",
        }));
        mark.set_width_chars(2);
        let label = gtk4::Label::new(Some(&entry.label));
        label.set_xalign(0.0);
        label.set_hexpand(true);
        // Um texto muito comprido não alarga o menu até fora da tela
        label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        label.set_max_width_chars(48);
        row.append(&mark);
        if icons {
            row.append(&row_icon(state, entry));
        }
        row.append(&label);
        if entry.submenu {
            row.append(&gtk4::Label::new(Some(if open { "▾" } else { "▸" })));
        }
        let button = gtk4::Button::new();
        button.set_child(Some(&row));
        button.set_sensitive(entry.enabled);
        // O nome para o leitor de tela: a marca e o texto ficam em rótulos dentro do botão
        button.update_property(&[gtk4::accessible::Property::Label(&entry.label)]);
        if let Toggle::Check(on) | Toggle::Radio(on) = entry.toggle {
            let state = if on { gtk4::AccessibleTristate::True } else { gtk4::AccessibleTristate::False };
            button.update_state(&[gtk4::accessible::State::Pressed(state)]);
        }
        let (weak, state_weak) = (Rc::downgrade(host), Rc::downgrade(state));
        let (id, submenu, text) = (entry.id, entry.submenu, entry.label.clone());
        button.connect_clicked(move |_| {
            let (Some(host), Some(state)) = (weak.upgrade(), state_weak.upgrade()) else { return };
            if submenu {
                let open = !state.expanded.borrow().contains(&id);
                if open {
                    state.expanded.borrow_mut().insert(id);
                    let (weak, state_weak) = (weak.clone(), state_weak.clone());
                    about_to_show(&host, &state.service, &state.path, id, move || {
                        if let (Some(host), Some(state)) = (weak.upgrade(), state_weak.upgrade()) {
                            reload(&host, &state);
                        }
                    });
                } else {
                    state.expanded.borrow_mut().remove(&id);
                }
                // Fora do clique: o fill destrói o próprio botão
                let (host, state) = (Rc::downgrade(&host), Rc::downgrade(&state));
                glib::idle_add_local_once(move || {
                    if let (Some(host), Some(state)) = (host.upgrade(), state.upgrade()) {
                        fill(&host, &state);
                    }
                });
                return;
            }
            let target = (state.service.as_str(), state.path.as_str(), DBUSMENU, "Event");
            let args = Variant::tuple_from_iter([
                id.to_variant(),
                "clicked".to_variant(),
                Variant::from_variant(&0i32.to_variant()),
                0u32.to_variant(),
            ]);
            let text = if debug() { format!(" {text:?}") } else { String::new() };
            log(format_args!("menu click: {id}{text}"));
            call(&host.bus, target, Some(&args), |reply| {
                if let Err(e) = reply {
                    log(format_args!("menu click failed: {e}"));
                }
            });
            host.close_menu("entry chosen");
        });
        let focus = gtk4::EventControllerFocus::new();
        let state_weak = Rc::downgrade(state);
        focus.connect_enter(move |_| {
            if let Some(state) = state_weak.upgrade() {
                state.focused.set(Some(id));
            }
        });
        button.add_controller(focus);
        state.list.append(&button);
        if state.focused.get() == Some(id) {
            button.grab_focus();
        }
        if open {
            append(host, state, &entry.children, depth + 1, icons);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_live_locker_of_this_user_counts() {
        let status = |name: &str, state: &str, uid: u32| format!("Name:\t{name}\nState:\t{state}\nUid:\t{uid}\t{uid}\n");
        for name in LOCKERS {
            assert!(is_locker(&status(name, "S (sleeping)", 1000), "1000"), "{name}");
        }
        assert!(!is_locker(&status("swaylock", "Z (zombie)", 1000), "1000"));
        assert!(!is_locker(&status("swaylock", "S (sleeping)", 1001), "1000"));
        assert!(!is_locker(&status("sway-lock-watch", "S (sleeping)", 1000), "1000"));
        assert!(only_the_wallpaper(b"swaydesk-lock\0--blur\0a\0b\0"));
        assert!(!only_the_wallpaper(b"swaydesk-lock\0--image\0a\0"));
        assert!(only_the_wallpaper(b"/usr/local/bin/sway-lock-blur\0"));
    }
}
