//! Popup da central de notificações, para o clique no ícone da Waybar e para o Super+C: o porte de
//! `home/.local/bin/waybar-notifications-popup`, que passa a vez a este binário (sway_rust).
//!
//! Quem guarda a lista é o sway-notifd: aqui só se lê e se pede por D-Bus. Clicar de novo no ícone, Esc,
//! clicar fora, focar outra janela ou trocar de workspace fecha.
//!
//! Tamanho constante: redimensionar a superfície faz o Sway tirar o foco, o que fecharia o popup. A
//! lista rola dentro de uma altura fixa.
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::process::ExitCode;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk4::prelude::*;
use gtk4::{gio, glib, pango};
use serde_json::Value;
use swaydesk_common::i18n::{ntr, ptr, tr};
use swaydesk_notifd::widgets::{css, make_buttons, make_close, make_icon, make_text};
use swaydesk_notifd_logic::{group_by_app, reconcile, relative_time, shown_in_group, RowOp};
use swaydesk_ui::list::{empty_label, error_text, link_button, scroller, set_status, Options, SCROLL_HEIGHT};
use swaydesk_ui::{label, run_popup, PopupWindow};

const PROGRAM: &str = "waybar-notifications-popup";
const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
const CONTROL: &str = "local.SwayDesktop.Notifications1";
const CARD_WIDTH: i32 = 380;
const TEXT_CHARS: i32 = 32;
const CALL_MS: i32 = 3000;

const CSS: &str = r#"
.box { color: $fg-card; background: $bg-card; border-radius: $r-box; padding: 6px; }
.notif-list { background: transparent; }
.notif-list row {
  background: transparent; border: none; box-shadow: none; outline-style: none;
  border-radius: $r-control; padding: 7px 8px; margin-bottom: 2px;
}
.notif-list row:last-child { margin-bottom: 0; }
.notif-list row.clickable:hover { background: $bg-hover-card; color: $fg-hover; }
.notif-list .notif-app, .notif-list .notif-time { color: $dim-card; }
.notif-list row.clickable:hover .notif-app, .notif-list row.clickable:hover .notif-time { color: $dim-hover; }
.notif-list button.off { padding: 2px 5px; color: $dim-hover; opacity: 0; }
.notif-list row:hover button.off { opacity: 1; }
.notif-list button.off:hover { background: rgba(255, 255, 255, 0.12); color: #ffffff; }
.notif-list button.opt.action { background: $bg-action; color: $fg-hover; }
.notif-list button.opt.action:hover { background: $bg-action-hover; }
button.more { margin-top: 2px; }
.detail { color: $dim; font-size: 11px; }
"#;

fn now() -> f64 {
    glib::real_time() as f64 / 1e6
}

fn dnd_detail(dnd: &Value) -> String {
    let active = dnd["active"].as_bool().unwrap_or(false);
    let until = dnd["until"].as_f64();
    // Sem hora de fim, ligado é "até desligar"
    if dnd["choice"] == "on" || (active && until.is_none()) {
        return tr("On until you turn it off. Only critical ones show up");
    }
    if let (true, Some(until)) = (active, until) {
        let time = glib::DateTime::from_unix_local(until as i64).ok().and_then(|t| t.format("%H:%M").ok()).unwrap_or_default();
        return tr("On until %s. Only critical ones show up").replace("%s", &time);
    }
    " ".into() // sempre com texto: o tamanho não muda
}

/// Uma linha é o id e o conteúdo: uma notificação trocada no lugar (replaces_id) refaz a linha.
type RowKey = (u32, String);

fn row_key(item: &Value) -> RowKey {
    (item["id"].as_u64().unwrap_or(0) as u32, item.to_string())
}

/// O grupo de um app na lista. Fica de um apply para o outro: só as linhas que mudaram são refeitas, e a
/// imagem de cada notificação é lida uma vez só enquanto o popup está aberto.
struct Group {
    section: gtk4::Box,
    listbox: gtk4::ListBox,
    more: gtk4::Button,
    rows: RefCell<Vec<(RowKey, gtk4::ListBoxRow)>>,
}

struct Popup {
    popup: Rc<PopupWindow>,
    bus: Option<gio::DBusConnection>,
    body: gtk4::Box,
    scroll: gtk4::ScrolledWindow,
    status: gtk4::Label,
    clear_button: gtk4::Button,
    options: Options,
    detail: gtk4::Label,
    /// Os grupos à vista, na ordem da lista
    groups: RefCell<Vec<(String, Rc<Group>)>>,
    empty: gtk4::Label,
    /// Os apps abertos pelo "Mostrar mais", enquanto o popup está aberto
    expanded: RefCell<HashSet<String>>,
    /// A última lista do daemon, para reaplicar quando um grupo abre
    last: RefCell<Option<Value>>,
    /// linha → (rótulo do tempo, quando chegou), para atualizar a cada 30 s. Pela linha, não pelo id: uma
    /// notificação trocada que muda de app ganha a linha nova antes de a velha sair do outro grupo
    times: RefCell<HashMap<RowKey, (gtk4::Label, f64)>>,
    loaded: Cell<bool>,
    pending: Cell<bool>,
    /// O aviso do upper que devolve a rolagem depois de um apply; sai no apply seguinte, se não disparou
    scroll_handler: RefCell<Option<glib::SignalHandlerId>>,
}

impl Popup {
    fn new(main_loop: &glib::MainLoop) -> Rc<Popup> {
        let popup = PopupWindow::new(PROGRAM, PROGRAM, &format!("{}{CSS}", css()), true, main_loop);
        let card = gtk4::Box::new(gtk4::Orientation::Vertical, 10);
        card.add_css_class("card");
        card.set_size_request(CARD_WIDTH, -1);
        popup.window.set_child(Some(&card));

        let head = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        let title = label(&tr("Notifications"), &["section"], 0.0);
        title.set_hexpand(true);
        head.append(&title);
        card.append(&head);

        let body = gtk4::Box::new(gtk4::Orientation::Vertical, 8);
        // Sempre o último filho: os grupos entram antes dele
        let empty = empty_label(&tr("No notifications"));
        empty.set_visible(false);
        body.append(&empty);
        let scroll = scroller(&body, SCROLL_HEIGHT);
        card.append(&scroll);

        let status = label(" ", &["status"], 0.0);
        status.set_ellipsize(pango::EllipsizeMode::End);
        card.append(&status);

        card.append(&label(&tr("Do not disturb"), &["section"], 0.0));
        let dnd_items = [
            ("off", ptr("do not disturb", "Off")),
            ("1h", "1 h".to_string()),
            ("2h", "2 h".to_string()),
            ("on", tr("Always")),
        ];
        let detail = label(" ", &["detail"], 0.0);

        let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE);
        let this = Rc::new_cyclic(|me: &std::rc::Weak<Popup>| {
            let weak = me.clone();
            let clear_button = link_button(&tr("Clear all"), &tr("Dismisses all notifications"), move || {
                if let Some(p) = weak.upgrade() {
                    p.call("ClearAll", None, |_, _| {});
                }
            });
            clear_button.set_can_focus(false);
            head.append(&clear_button);
            let weak = me.clone();
            let options = Options::new(&dnd_items, move |key| {
                if let Some(p) = weak.upgrade() {
                    p.call("SetDnd", Some((key,).to_variant()), |_, _| {});
                }
            });
            for button in options.buttons.values() {
                button.set_can_focus(false);
            }
            Popup {
                popup: popup.clone(),
                bus: bus.as_ref().ok().cloned(),
                body,
                scroll,
                status,
                clear_button,
                options,
                detail,
                groups: RefCell::new(Vec::new()),
                empty,
                expanded: RefCell::new(HashSet::new()),
                last: RefCell::new(None),
                times: RefCell::new(HashMap::new()),
                loaded: Cell::new(false),
                pending: Cell::new(false),
                scroll_handler: RefCell::new(None),
            }
        });
        card.append(&this.options.widget);
        card.append(&this.detail);

        match &bus {
            Err(err) => this.fail(&error_text(err)),
            Ok(bus) => {
                let weak = Rc::downgrade(&this);
                #[allow(deprecated)] // o signal_subscribe com closure continua o caminho simples no gio 0.20
                bus.signal_subscribe(None, Some(CONTROL), Some("Changed"), Some(PATH), None, gio::DBusSignalFlags::NONE, move |_, _, _, _, _, _| {
                    if let Some(p) = weak.upgrade() {
                        p.schedule();
                    }
                });
                // A lista já está à vista: o daemon esconde os outros toasts e põe as críticas à esquerda
                this.call("CenterOpened", Some((CARD_WIDTH as u32,).to_variant()), |_, _| {});
                this.refresh();
                let weak = Rc::downgrade(&this);
                glib::timeout_add_seconds_local(30, move || match weak.upgrade() {
                    Some(p) => {
                        p.update_times();
                        glib::ControlFlow::Continue
                    }
                    None => glib::ControlFlow::Break,
                });
            }
        }
        this
    }

    /// Sem bloquear; o erro vai para a linha de status. `done` só roda se der certo.
    fn call(self: &Rc<Self>, method: &str, params: Option<glib::Variant>, done: impl FnOnce(&Rc<Popup>, glib::Variant) + 'static) {
        let Some(bus) = &self.bus else { return };
        let weak = Rc::downgrade(self);
        // Sem iniciar nada: o arquivo de ativação do pacote aponta para o swaync
        bus.call(
            Some(NAME),
            PATH,
            CONTROL,
            method,
            params.as_ref(),
            None,
            gio::DBusCallFlags::NO_AUTO_START,
            CALL_MS,
            gio::Cancellable::NONE,
            move |result| {
                let Some(p) = weak.upgrade() else { return };
                match result {
                    Ok(reply) => done(&p, reply),
                    Err(err) => p.fail(&error_text(&err)),
                }
            },
        );
    }

    /// Uma rajada de notificações vira uma leitura só.
    fn schedule(self: &Rc<Self>) {
        if !self.pending.replace(true) {
            let weak = Rc::downgrade(self);
            glib::timeout_add_local_once(Duration::from_millis(100), move || {
                if let Some(p) = weak.upgrade() {
                    p.refresh();
                }
            });
        }
    }

    fn refresh(self: &Rc<Self>) {
        self.pending.set(false);
        self.call("List", None, |p, reply| {
            let snap = reply.child_value(0).str().and_then(|text| serde_json::from_str::<Value>(text).ok());
            match snap {
                Some(snap) => p.apply(&snap),
                None => p.fail("invalid reply"),
            }
        });
    }

    fn fail(&self, message: &str) {
        set_status(&self.status, &tr("Notification center unavailable: %s").replace("%s", message));
        self.reveal();
    }

    fn reveal(&self) {
        if !self.loaded.replace(true) {
            self.popup.show();
        }
    }

    fn invoke(self: &Rc<Self>, id: u32, key: &str) {
        self.call("Invoke", Some((id, key).to_variant()), |p, _| p.popup.close("ação"));
    }

    fn apply(self: &Rc<Self>, snap: &Value) {
        let dnd = &snap["dnd"];
        self.options.select(dnd["choice"].as_str().unwrap_or("off"));
        self.detail.set_text(&dnd_detail(dnd));
        set_status(&self.status, "");
        let position = self.scroll.vadjustment().value();
        // Um aviso de um apply que não mudou a altura não pode devolver a rolagem mais tarde
        if let Some(id) = self.scroll_handler.borrow_mut().take() {
            self.scroll.vadjustment().disconnect(id);
        }
        *self.last.borrow_mut() = Some(snap.clone());
        let items: Vec<Value> = snap["items"].as_array().cloned().unwrap_or_default();
        self.update_groups(&group_by_app(&items));
        self.empty.set_visible(items.is_empty());
        self.clear_button.set_sensitive(!items.is_empty());
        // A posição volta agora e de novo quando o conteúdo novo medir (o upper muda no layout, depois
        // deste ponto): sem isso, a lista pula para o começo a cada Changed
        let adjustment = self.scroll.vadjustment();
        adjustment.set_value(position);
        let weak = Rc::downgrade(self);
        let id = adjustment.connect_upper_notify(move |adj| {
            adj.set_value(position);
            if let Some(id) = weak.upgrade().and_then(|p| p.scroll_handler.borrow_mut().take()) {
                adj.disconnect(id);
            }
        });
        *self.scroll_handler.borrow_mut() = Some(id);
        self.popup.rendered_at.set(Instant::now());
        self.reveal();
    }

    /// Leva os grupos da lista aos de `groups`, mexendo só nos que mudaram.
    fn update_groups(self: &Rc<Self>, groups: &[(String, Vec<Value>)]) {
        let old: Vec<String> = self.groups.borrow().iter().map(|(app, _)| app.clone()).collect();
        let new: Vec<String> = groups.iter().map(|(app, _)| app.clone()).collect();
        let mut current = std::mem::take(&mut *self.groups.borrow_mut());
        for op in reconcile(&old, &new) {
            match op {
                RowOp::Remove(app) => {
                    if let Some(at) = current.iter().position(|(a, _)| *a == app) {
                        let (_, group) = current.remove(at);
                        self.forget_rows(&group.rows.borrow());
                        self.body.remove(&group.section);
                    }
                }
                RowOp::Place(app, index) => {
                    let group = match current.iter().position(|(a, _)| *a == app) {
                        Some(at) => current.remove(at).1,
                        None => self.make_group(&app),
                    };
                    let sibling = index.checked_sub(1).map(|i| current[i].1.section.clone());
                    if group.section.parent().is_some() {
                        self.body.reorder_child_after(&group.section, sibling.as_ref());
                    } else {
                        self.body.insert_child_after(&group.section, sibling.as_ref());
                    }
                    current.insert(index, (app, group));
                }
            }
        }
        let expanded = self.expanded.borrow().clone();
        for ((app, group), (_, items)) in current.iter().zip(groups) {
            self.update_rows(group, app, items, expanded.contains(app));
        }
        *self.groups.borrow_mut() = current;
    }

    /// As linhas de um grupo: as mais novas à vista e o "Mostrar mais N" para o resto.
    fn update_rows(self: &Rc<Self>, group: &Group, app: &str, items: &[Value], expanded: bool) {
        let (shown, hidden) = shown_in_group(items.len(), expanded);
        let wanted: Vec<(RowKey, &Value)> = items[..shown]
            .iter()
            .map(|item| (row_key(item), item))
            .collect();
        let old: Vec<RowKey> = group.rows.borrow().iter().map(|(key, _)| key.clone()).collect();
        let new: Vec<RowKey> = wanted.iter().map(|(key, _)| key.clone()).collect();
        let mut rows = std::mem::take(&mut *group.rows.borrow_mut());
        for op in reconcile(&old, &new) {
            match op {
                RowOp::Remove(key) => {
                    if let Some(at) = rows.iter().position(|(k, _)| *k == key) {
                        let (key, row) = rows.remove(at);
                        self.forget_rows(&[(key, row.clone())]);
                        group.listbox.remove(&row);
                    }
                }
                RowOp::Place(key, index) => {
                    let row = match rows.iter().position(|(k, _)| *k == key) {
                        Some(at) => {
                            let (_, row) = rows.remove(at);
                            group.listbox.remove(&row);
                            row
                        }
                        None => {
                            let item = wanted.iter().find(|(k, _)| *k == key).map(|(_, item)| *item);
                            self.make_row(item.unwrap_or(&Value::Null))
                        }
                    };
                    group.listbox.insert(&row, index as i32);
                    rows.insert(index, (key, row));
                }
            }
        }
        *group.rows.borrow_mut() = rows;
        group.more.set_visible(hidden > 0);
        if hidden > 0 {
            group.more.set_label(&ntr("Show %d more", "Show %d more", hidden as u64).replace("%d", &hidden.to_string()));
            let who = if app.is_empty() { tr("no name") } else { app.to_string() };
            group.more.set_tooltip_text(Some(&tr("Shows every notification from %s").replace("%s", &who)));
        }
    }

    /// Tira os rótulos de tempo das linhas que saem.
    fn forget_rows(&self, rows: &[(RowKey, gtk4::ListBoxRow)]) {
        let mut times = self.times.borrow_mut();
        for (key, _) in rows {
            times.remove(key);
        }
    }

    fn make_group(self: &Rc<Self>, app_name: &str) -> Rc<Group> {
        let section = gtk4::Box::new(gtk4::Orientation::Vertical, 4);
        let head = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        let name = if app_name.is_empty() { tr("No name") } else { app_name.to_string() };
        let title = label(&name, &["section"], 0.0);
        title.set_ellipsize(pango::EllipsizeMode::End);
        title.set_max_width_chars(TEXT_CHARS);
        title.set_hexpand(true);
        head.append(&title);
        let who = if app_name.is_empty() { tr("no name") } else { app_name.to_string() };
        let weak = Rc::downgrade(self);
        let app = app_name.to_string();
        let link = link_button(&tr("Clear"), &tr("Dismisses the notifications from %s").replace("%s", &who), move || {
            if let Some(p) = weak.upgrade() {
                p.call("DismissApp", Some((app.as_str(),).to_variant()), |_, _| {});
            }
        });
        link.set_can_focus(false);
        head.append(&link);
        section.append(&head);

        let frame = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        frame.add_css_class("box");
        let listbox = gtk4::ListBox::new();
        listbox.set_selection_mode(gtk4::SelectionMode::None);
        listbox.set_activate_on_single_click(true);
        listbox.set_can_focus(false);
        listbox.add_css_class("notif-list");
        let weak = Rc::downgrade(self);
        listbox.connect_row_activated(move |_, row| {
            // Cada linha leva o id no nome: um filtro ou outra ordem não desencontram os dois
            let id = row.widget_name().parse::<u32>().ok();
            if let (Some(p), Some(id)) = (weak.upgrade(), id) {
                p.invoke(id, "default");
            }
        });
        frame.append(&listbox);
        section.append(&frame);

        let weak = Rc::downgrade(self);
        let app = app_name.to_string();
        let more = link_button("", "", move || {
            if let Some(p) = weak.upgrade() {
                p.expanded.borrow_mut().insert(app.clone());
                let last = p.last.borrow().clone();
                if let Some(snap) = last {
                    p.apply(&snap);
                }
            }
        });
        more.add_css_class("more");
        more.set_can_focus(false);
        more.set_halign(gtk4::Align::Start);
        more.set_visible(false);
        section.append(&more);
        Rc::new(Group { section, listbox, more, rows: RefCell::new(Vec::new()) })
    }

    fn make_row(self: &Rc<Self>, item: &Value) -> gtk4::ListBoxRow {
        let id = item["id"].as_u64().unwrap_or(0) as u32;
        let text = |key: &str| item[key].as_str().unwrap_or("").to_string();
        let has_default = item["has_default"].as_bool().unwrap_or(false);
        let row = gtk4::ListBoxRow::new();
        row.set_widget_name(&id.to_string());
        row.set_can_focus(false);
        row.set_activatable(has_default);
        if has_default {
            row.add_css_class("clickable");
        }
        let col = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
        row.set_child(Some(&col));
        let top = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        top.append(&make_icon(&text("icon"), 32));
        let texts = make_text(&text("summary"), &text("body"), TEXT_CHARS);
        let created_at = item["created_at"].as_f64().unwrap_or(0.0);
        let when = label(&relative_time(created_at, now()), &["notif-time"], 0.0);
        texts.append(&when);
        self.times.borrow_mut().insert(row_key(item), (when, created_at));
        top.append(&texts);
        let weak = Rc::downgrade(self);
        top.append(&make_close(
            move || {
                if let Some(p) = weak.upgrade() {
                    p.call("Dismiss", Some((id,).to_variant()), |_, _| {});
                }
            },
            Some(&tr("Dismiss")),
        ));
        col.append(&top);
        let buttons: Vec<(String, String)> = item["buttons"]
            .as_array()
            .map(|list| {
                list.iter()
                    .filter_map(|pair| Some((pair[0].as_str()?.to_string(), pair[1].as_str()?.to_string())))
                    .collect()
            })
            .unwrap_or_default();
        let weak = Rc::downgrade(self);
        if let Some(row_buttons) = make_buttons(&buttons, move |key| {
            if let Some(p) = weak.upgrade() {
                p.invoke(id, key);
            }
        }) {
            col.append(&row_buttons);
        }
        row
    }

    fn update_times(&self) {
        let now = now();
        for (when, created_at) in self.times.borrow().values() {
            when.set_text(&relative_time(*created_at, now));
        }
    }
}

/// O --help (swaydesk_common::early_args!)
const USAGE: &str = concat!(
    "usage: swaydesk-notifications-popup\n",
    "    Opens the notification center (opening it again closes it).",
);

fn main() -> ExitCode {
    swaydesk_common::early_args!(USAGE);
    if std::env::args().nth(1).as_deref() == Some("--check") {
        return ExitCode::SUCCESS; // o waybar-notifications-popup em Python confere que o binário carrega
    }
    run_popup(PROGRAM, |main_loop| Some(Popup::new(main_loop)), || {})
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn dnd_detail_keeps_the_size() {
        assert_eq!(dnd_detail(&json!({"choice": "off", "active": false, "until": null})), " ");
        assert!(dnd_detail(&json!({"choice": "on", "active": true, "until": null})).contains("turn it off"));
        // Ativo sem hora de fim não vira "até 21:00" (a época no fuso local)
        assert!(dnd_detail(&json!({"choice": "1h", "active": true, "until": null})).contains("turn it off"));
    }
}
