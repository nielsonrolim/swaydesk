//! O painel Teclado: os layouts e a ordem deles, a tecla que troca de layout, a repetição das teclas e o Num Lock
//! no login, o que faz o Caps Lock e a tecla Compose. Grava só o que se muda aqui no 80-input.conf (input.rs), menos as
//! opções do teclado, que moram no arquivo dividido com o Sway Tweaks, e aplica ao vivo; "Usar o teclado do
//! sistema" tira os layouts e as opções do arquivo, e o 10-system-keyboard.conf (o teclado do sistema, que o
//! login regrava) volta a valer. A tela de login sempre usa o teclado do sistema. As regras são do
//! swaydesk-settings-logic (input, keyboard).
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{gio, glib};
use swaydesk_common::i18n::{layout_name, ptr, tr};
use swaydesk_settings_logic::input::{system_layouts, Device, InputConf, Layout, Locked, Setting};
use swaydesk_common::sway_conf;
use swaydesk_settings_logic::keyboard::{
    caps_switches, catalog, special_of, switch_of, with_special, with_switch, Choice, SpecialKey, Switch, CAPS_LOCK, COMPOSE, REGISTRIES,
    SWITCHES,
};
use swaydesk_settings_logic::windows;

use crate::desktop::{heading, read, with};
use crate::input::{after_each_save, keep_open, notes, options_of, ours, saving, snapshot, typing, locked_text, Applier, Snapshot};
use crate::region::line;

const LAYOUT_KEYS: [(Device, &str); 1] = [(Device::Keyboard, "xkb_layout")];

fn switch_name(switch: Switch, options: &[String]) -> String {
    match switch {
        Switch::Shortcut => tr("Only the shortcut"),
        Switch::AltShift => "Alt+Shift".into(),
        Switch::CtrlShift => "Ctrl+Shift".into(),
        Switch::CapsLock => tr("Caps Lock"),
        Switch::Other => {
            let option = options.iter().find(|o| o.starts_with("grp:")).cloned().unwrap_or_default();
            with(tr("Other (%(option)s)"), "option", &option)
        }
    }
}

/// Os layouts do registro com o nome na língua da sessão, na ordem dela (o strcoll: o GTK já chamou o setlocale),
/// e o texto que a busca procura em cada um: o nome traduzido, o nome em inglês e o código ("br abnt2").
fn translated_catalog() -> (Vec<Choice>, Vec<String>) {
    let xml = REGISTRIES.iter().find_map(|path| std::fs::read_to_string(path).ok()).unwrap_or_default();
    let mut list: Vec<(std::ffi::CString, Choice, String)> = catalog(&xml)
        .into_iter()
        .filter_map(|mut c| {
            let english = std::mem::take(&mut c.description);
            c.description = layout_name(&english);
            let search = format!("{} {english} {} {}", c.description, c.layout.layout, c.layout.variant).to_lowercase();
            Some((std::ffi::CString::new(c.description.clone()).ok()?, c, search))
        })
        .collect();
    // SAFETY: os dois são textos C terminados em zero, vivos durante a chamada
    list.sort_by(|a, b| unsafe { libc::strcoll(a.0.as_ptr(), b.0.as_ptr()) }.cmp(&0));
    list.into_iter().map(|(_, c, search)| (c, search)).unzip()
}

struct Panel {
    catalog: Vec<Choice>,
    /// O texto da busca de cada item do catálogo
    search: Vec<String>,
    applier: Rc<Applier>,
    snapshot: RefCell<Snapshot>,
    source: gtk4::Label,
    /// Tudo dos layouts: parado enquanto a volta ao teclado do sistema não chega ao arquivo
    layout_section: gtk4::Box,
    layouts: gtk4::ListBox,
    /// Os layouts da lista: os escolhidos, também enquanto não estão gravados
    shown: RefCell<Option<Vec<Layout>>>,
    system: gtk4::Button,
    switch: gtk4::DropDown,
    switches: RefCell<Vec<Switch>>,
    options: RefCell<Vec<String>>,
    caps_lock: gtk4::DropDown,
    compose: gtk4::DropDown,
    delay: gtk4::SpinButton,
    rate: gtk4::SpinButton,
    numlock: gtk4::Switch,
    hint: gtk4::Label,
    filling: Cell<bool>,
    /// A espera de cada campo numérico (o atraso, a velocidade): grava quando ele para de mudar
    pending_spin: [RefCell<Option<glib::SourceId>>; 2],
    /// Um valor novo chegou no meio da digitação num campo: o painel é preenchido quando a pessoa sair dele
    stale: Cell<bool>,
    /// Uma leitura velha não pinta por cima de uma mais nova
    reading: Cell<u32>,
}

impl Panel {
    fn name_of(&self, layout: &Layout) -> String {
        self.catalog
            .iter()
            .find(|c| c.layout == *layout)
            .map(|c| c.description.clone())
            .unwrap_or_else(|| match layout.variant.as_str() {
                "" => layout.layout.clone(),
                variant => format!("{} ({variant})", layout.layout),
            })
    }

    /// Lê o Sway fora da thread do GTK e preenche.
    fn refresh(self: &Rc<Self>) {
        let turn = self.reading.get().wrapping_add(1);
        self.reading.set(turn);
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let snapshot = gio::spawn_blocking(snapshot).await.unwrap_or_default();
            let Some(panel) = weak.upgrade().filter(|panel| panel.reading.get() == turn) else { return };
            *panel.snapshot.borrow_mut() = snapshot;
            panel.fill();
        });
    }

    fn current(&self) -> (InputConf, InputConf) {
        (InputConf::of_commands(&self.snapshot.borrow().conf.commands), ours())
    }

    fn fill(self: &Rc<Self>) {
        // Uma escolha ainda não gravada fica nos controles: o painel é preenchido quando ela chegar ao arquivo
        if saving() || self.pending_spin.iter().any(|p| p.borrow().is_some()) {
            return;
        }
        self.filling.set(true);
        let (now, mine) = self.current();
        let find = |conf: &InputConf, key: &str| conf.keyboard.iter().find(|s| s.key() == key).cloned();
        let layouts = system_layouts(&now, |name| std::env::var(name).ok());
        let shared = InputConf::parse(&read(&sway_conf::config_d_file(windows::FILE)).unwrap_or_default());
        let read = options_of(&self.snapshot.borrow().conf);
        // Num arquivo que o config não lê, elas não valem, e o botão não as tira
        let not_read = read == Err(Locked::NotRead);
        let chosen = find(&mine, "xkb_layout").is_some() || (!not_read && [&mine, &shared].iter().any(|c| find(c, "xkb_options").is_some()));
        self.source.set_text(&if chosen { tr("Chosen here") } else { tr("The system keyboard") });
        self.system.set_visible(chosen);

        self.show_layouts(layouts);
        self.layout_section.set_sensitive(true);

        for list in [&self.switch, &self.caps_lock, &self.compose] {
            list.set_sensitive(read.is_ok());
        }
        let locked = read.as_ref().err().map(locked_text);
        // A lista que uma linha da pessoa dá aparece, mesmo sem poder mudar
        let options = match read {
            Ok(list) | Err(Locked::Later { list, .. }) => list,
            Err(_) => Vec::new(),
        };
        let current = switch_of(&options);
        let mut switches = SWITCHES.to_vec();
        if current == Switch::Other {
            switches.push(Switch::Other);
        }
        if *self.switches.borrow() != switches || *self.options.borrow() != options {
            let names: Vec<String> = switches.iter().map(|s| switch_name(*s, &options)).collect();
            let refs: Vec<&str> = names.iter().map(String::as_str).collect();
            self.switch.set_model(Some(&gtk4::StringList::new(&refs)));
        }
        let selected = switches.iter().position(|s| *s == current).unwrap_or(0) as u32;
        if self.switch.selected() != selected {
            self.switch.set_selected(selected);
        }
        for (key, list) in [(&CAPS_LOCK, &self.caps_lock), (&COMPOSE, &self.compose)] {
            select_special(list, key, &options);
        }
        *self.switches.borrow_mut() = switches;
        *self.options.borrow_mut() = options;

        let delay = match find(&now, "repeat_delay") {
            Some(Setting::RepeatDelay(ms)) => ms,
            _ => 600,
        };
        let rate = match find(&now, "repeat_rate") {
            Some(Setting::RepeatRate(rate)) => rate,
            _ => 25,
        };
        for (spin, value) in [(&self.delay, delay), (&self.rate, rate)] {
            if typing(spin) {
                self.stale.set(true);
            } else {
                spin.set_value(f64::from(value));
            }
        }
        self.numlock.set_active(matches!(find(&now, "xkb_numlock"), Some(Setting::NumLock(true))));

        let hints: Vec<String> = locked.into_iter().chain(notes(&self.snapshot.borrow(), &[Device::Keyboard])).collect();
        self.hint.set_visible(!hints.is_empty());
        self.hint.set_text(&hints.join("\n\n"));
        self.filling.set(false);
    }

    /// A lista só é refeita quando muda: refeita, o botão em uso perderia o foco do teclado.
    fn show_layouts(self: &Rc<Self>, layouts: Vec<Layout>) {
        if self.shown.borrow().as_ref() == Some(&layouts) {
            return;
        }
        while let Some(row) = self.layouts.first_child() {
            self.layouts.remove(&row);
        }
        for (i, layout) in layouts.iter().enumerate() {
            self.layouts.append(&self.layout_row(&layouts, i, &self.name_of(layout)));
        }
        *self.shown.borrow_mut() = Some(layouts);
    }

    /// Uma linha da lista: o nome e os botões subir, descer e tirar.
    fn layout_row(self: &Rc<Self>, layouts: &[Layout], index: usize, name: &str) -> gtk4::ListBoxRow {
        let row = gtk4::ListBoxRow::new();
        row.set_activatable(false);
        let content = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
        content.set_margin_top(6);
        content.set_margin_bottom(6);
        content.set_margin_start(12);
        content.set_margin_end(6);
        let label = gtk4::Label::new(Some(name));
        label.set_xalign(0.0);
        label.set_hexpand(true);
        label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        content.append(&label);
        let buttons: [(&str, String, bool, isize); 3] = [
            ("go-up-symbolic", tr("Move up"), index > 0, -1),
            ("go-down-symbolic", tr("Move down"), index + 1 < layouts.len(), 1),
            ("list-remove-symbolic", tr("Remove"), layouts.len() > 1, 0),
        ];
        for (icon, tooltip, sensitive, step) in buttons {
            let button = swaydesk_ui::icon_button(icon, &tooltip);
            button.add_css_class("flat");
            button.set_sensitive(sensitive);
            let weak = Rc::downgrade(self);
            let list = layouts.to_vec();
            button.connect_clicked(move |_| {
                let Some(panel) = weak.upgrade() else { return };
                let mut list = list.clone();
                if step == 0 {
                    list.remove(index);
                } else {
                    list.swap(index, index.saturating_add_signed(step));
                }
                panel.set_layouts(list);
            });
            content.append(&button);
        }
        row.set_child(Some(&content));
        row
    }

    fn set_layouts(self: &Rc<Self>, list: Vec<Layout>) {
        let new = list.clone();
        self.applier.change_all(&LAYOUT_KEYS, |conf| conf.set(Device::Keyboard, Setting::Layouts(new)));
        // Já na lista, para a mudança seguinte partir desta; e depois do clique, que é num botão dela
        let weak = Rc::downgrade(self);
        glib::idle_add_local_once(move || {
            if let Some(panel) = weak.upgrade() {
                panel.show_layouts(list);
            }
        });
    }

    fn add_layout(self: &Rc<Self>, layout: Layout) {
        // Parte do teclado que vale, também o do XKB_DEFAULT_LAYOUT: adicionar não troca o do sistema pelo us
        let shown = self.shown.borrow().clone();
        let mut list = shown.unwrap_or_else(|| system_layouts(&self.current().0, |name| std::env::var(name).ok()));
        if !list.contains(&layout) {
            list.push(layout);
            self.set_layouts(list);
        }
    }

    fn use_system(self: &Rc<Self>) {
        // Um layout adicionado agora partiria da lista que está saindo
        self.layout_section.set_sensitive(false);
        self.applier.system_keyboard(&LAYOUT_KEYS);
    }

    /// Muda as opções do teclado a partir das que valem na hora da gravação.
    fn change_options(self: &Rc<Self>, edit: impl FnOnce(&[String]) -> Option<Vec<String>> + Send + 'static) {
        self.applier.change_options(edit);
    }

    fn set(self: &Rc<Self>, key: &'static str, setting: Setting) {
        if self.filling.get() {
            return;
        }
        self.applier.change((Device::Keyboard, key), |conf| conf.set(Device::Keyboard, setting));
    }
}

/// O botão "Adicionar um layout": a lista do registro, com busca.
fn add_button(panel: &Rc<Panel>) -> gtk4::MenuButton {
    let search = swaydesk_ui::search_entry(false, swaydesk_ui::SearchSize::Regular);
    let list = gtk4::ListBox::new();
    list.set_activate_on_single_click(true);
    for choice in &panel.catalog {
        let label = gtk4::Label::new(Some(&choice.description));
        label.set_xalign(0.0);
        label.set_margin_top(4);
        label.set_margin_bottom(4);
        label.set_margin_start(8);
        list.append(&label);
    }
    let query = Rc::new(RefCell::new(String::new()));
    {
        let query = query.clone();
        let search = panel.search.clone();
        list.set_filter_func(move |row| {
            search.get(row.index() as usize).is_some_and(|text| text.contains(query.borrow().as_str()))
        });
    }
    {
        let list = list.clone();
        search.connect_search_changed(move |entry| {
            *query.borrow_mut() = entry.text().to_lowercase();
            list.invalidate_filter();
        });
    }
    let scroll = gtk4::ScrolledWindow::new();
    scroll.set_min_content_height(320);
    scroll.set_min_content_width(360);
    scroll.set_child(Some(&list));
    let content = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
    content.append(&search);
    content.append(&scroll);
    let popover = gtk4::Popover::new();
    popover.set_child(Some(&content));
    let button = gtk4::MenuButton::new();
    button.set_label(&tr("Add a layout…"));
    button.set_popover(Some(&popover));
    let weak = Rc::downgrade(panel);
    list.connect_row_activated(move |_, row| {
        let Some(panel) = weak.upgrade() else { return };
        let Some(choice) = panel.catalog.get(row.index() as usize) else { return };
        popover.popdown();
        panel.add_layout(choice.layout.clone());
    });
    button
}

fn special_list(names: &[String]) -> gtk4::DropDown {
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    gtk4::DropDown::from_strings(&names)
}

/// Mostra a escolha de uma tecla especial. Uma opção que o painel não oferece (também o Caps Lock que troca o layout)
/// ganha um item só enquanto vale.
fn select_special(list: &gtk4::DropDown, key: &SpecialKey, options: &[String]) {
    let Some(model) = list.model().and_downcast::<gtk4::StringList>() else { return };
    let offered = key.choices.len() as u32;
    let switches = key.choices == CAPS_LOCK.choices && caps_switches(options);
    let extra = match special_of(options, key) {
        _ if switches => Some(tr("Layout switch key")),
        None => Some(tr("Custom")),
        Some(_) => None,
    };
    let at = special_of(options, key).filter(|_| extra.is_none()).map_or(offered, |at| at as u32);
    if let Some(name) = &extra {
        model.splice(offered, model.n_items() - offered, &[name.as_str()]);
    }
    list.set_selected(at);
    if extra.is_none() && model.n_items() > offered {
        model.remove(offered);
    }
}

fn boxed_list() -> gtk4::ListBox {
    let list = gtk4::ListBox::new();
    list.set_selection_mode(gtk4::SelectionMode::None);
    list.add_css_class("boxed-list");
    list
}

fn append(list: &gtk4::ListBox, child: &impl IsA<gtk4::Widget>) {
    let item = gtk4::ListBoxRow::new();
    item.set_activatable(false);
    item.set_child(Some(child));
    list.append(&item);
}

pub fn page() -> gtk4::Widget {
    let content = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
    content.set_margin_top(24);
    content.set_margin_bottom(24);
    content.set_margin_start(24);
    content.set_margin_end(24);
    content.set_halign(gtk4::Align::Center);
    content.set_width_request(560);

    let applier = Applier::new();
    let hint = gtk4::Label::new(None);
    hint.add_css_class("dim-label");
    hint.set_xalign(0.0);
    hint.set_wrap(true);
    // Um identificador longo, sem espaços, quebra no meio em vez de alargar a página
    hint.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
    hint.set_max_width_chars(70);
    hint.set_selectable(true);
    hint.set_visible(false);

    let (catalog, search) = translated_catalog();
    let panel = Rc::new(Panel {
        catalog,
        search,
        applier: applier.clone(),
        snapshot: RefCell::default(),
        source: gtk4::Label::new(None),
        layout_section: gtk4::Box::new(gtk4::Orientation::Vertical, 12),
        layouts: boxed_list(),
        shown: RefCell::default(),
        system: gtk4::Button::with_label(&tr("Use the system keyboard")),
        switch: gtk4::DropDown::from_strings(&[]),
        switches: RefCell::default(),
        options: RefCell::default(),
        caps_lock: special_list(&[tr("Caps Lock"), "Ctrl".into(), "Esc".into(), tr("Off")]),
        compose: special_list(&[ptr("key", "None"), tr("Right Alt"), tr("Right Ctrl"), tr("Right Super"), tr("Menu")]),
        delay: gtk4::SpinButton::with_range(100.0, 2000.0, 50.0),
        rate: gtk4::SpinButton::with_range(1.0, 100.0, 1.0),
        numlock: gtk4::Switch::new(),
        hint: hint.clone(),
        filling: Cell::new(false),
        pending_spin: Default::default(),
        stale: Cell::new(false),
        reading: Cell::new(0),
    });

    content.append(&heading(&tr("Keyboard layouts"), &tr("The login screen keeps the system keyboard")));
    let source_line = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
    panel.source.add_css_class("dim-label");
    panel.source.set_xalign(0.0);
    panel.source.set_hexpand(true);
    source_line.append(&panel.source);
    source_line.append(&panel.system);
    panel.layout_section.append(&source_line);
    panel.layout_section.append(&panel.layouts);
    let add = add_button(&panel);
    add.set_halign(gtk4::Align::Start);
    panel.layout_section.append(&add);
    content.append(&panel.layout_section);

    content.append(&heading(&tr("Switching layouts"), ""));
    let switching = boxed_list();
    let note = tr("Besides the layout shortcut, which is in the Help");
    append(&switching, &line(&tr("Switch key"), &note, &panel.switch));
    content.append(&switching);

    content.append(&heading(&tr("Special keys"), ""));
    let special = boxed_list();
    append(&special, &line(&tr("The Caps Lock key is"), "", &panel.caps_lock));
    append(&special, &line(&tr("Compose key"), &tr("To type characters like ñ or €"), &panel.compose));
    content.append(&special);

    content.append(&heading(&tr("Typing"), ""));
    let typing = boxed_list();
    append(&typing, &line(&tr("Repeat delay"), &tr("Milliseconds before a held key repeats"), &panel.delay));
    append(&typing, &line(&tr("Repeat rate"), &tr("Repeats per second"), &panel.rate));
    append(&typing, &line(&tr("Num Lock on"), &tr("When the keyboard appears, as at login"), &panel.numlock));
    content.append(&typing);
    content.append(&hint);
    // Embaixo: uma mensagem que aparece não empurra os controles
    content.append(&panel.applier.status);

    {
        let weak = Rc::downgrade(&panel);
        panel.system.connect_clicked(move |_| {
            if let Some(panel) = weak.upgrade() {
                panel.use_system();
            }
        });
    }
    {
        let weak = Rc::downgrade(&panel);
        panel.switch.connect_selected_notify(move |dropdown| {
            let Some(panel) = weak.upgrade().filter(|p| !p.filling.get()) else { return };
            let Some(switch) = panel.switches.borrow().get(dropdown.selected() as usize).copied() else { return };
            panel.change_options(move |now| Some(with_switch(now, switch)));
        });
    }
    for (key, list) in [(&CAPS_LOCK, &panel.caps_lock), (&COMPOSE, &panel.compose)] {
        let weak = Rc::downgrade(&panel);
        list.connect_selected_notify(move |list| {
            let Some(panel) = weak.upgrade().filter(|p| !p.filling.get()) else { return };
            let at = list.selected() as usize;
            if at < key.choices.len() {
                panel.change_options(move |now| Some(with_special(now, key, at)));
            }
        });
    }
    let spins = [(panel.delay.clone(), "repeat_delay"), (panel.rate.clone(), "repeat_rate")];
    for (i, (spin, key)) in spins.into_iter().enumerate() {
        let focus = gtk4::EventControllerFocus::new();
        let weak = Rc::downgrade(&panel);
        focus.connect_leave(move |_| {
            if let Some(panel) = weak.upgrade().filter(|panel| panel.stale.take()) {
                panel.refresh();
            }
        });
        spin.add_controller(focus);
        let weak = Rc::downgrade(&panel);
        spin.connect_value_changed(move |spin| {
            let Some(panel) = weak.upgrade().filter(|p| !p.filling.get()) else { return };
            if let Some(source) = panel.pending_spin[i].borrow_mut().take() {
                source.remove();
            }
            let value = spin.value_as_int().max(0) as u32;
            // Forte, com a Central aberta: o número é gravado também se a janela fechar antes
            let (then, open) = (Rc::clone(&panel), keep_open());
            let id = glib::timeout_add_local_once(std::time::Duration::from_millis(400), move || {
                let (panel, _open) = (then, open);
                panel.pending_spin[i].borrow_mut().take();
                let setting =
                    if key == "repeat_delay" { Setting::RepeatDelay(value) } else { Setting::RepeatRate(value) };
                panel.set(key, setting);
            });
            *panel.pending_spin[i].borrow_mut() = Some(id);
        });
    }
    {
        let weak = Rc::downgrade(&panel);
        panel.numlock.connect_active_notify(move |switch| {
            if let Some(panel) = weak.upgrade() {
                panel.set("xkb_numlock", Setting::NumLock(switch.is_active()));
            }
        });
    }

    let weak = Rc::downgrade(&panel);
    after_each_save(move || weak.upgrade().map(|panel| panel.refresh()).is_some());
    let scroll = gtk4::ScrolledWindow::new();
    let weak = Rc::downgrade(&panel);
    // O Sway Tweaks muda as mesmas opções
    let monitors = crate::windows::watch(move || {
        if let Some(panel) = weak.upgrade() {
            panel.refresh();
        }
    });
    {
        // O Sway e os arquivos podem mudar com a janela aberta: lidos de novo a cada vez que a página aparece
        let panel = panel.clone();
        scroll.connect_map(move |_| {
            // Os monitores vivem com a página
            let _ = &monitors;
            panel.refresh();
        });
    }
    scroll.set_hscrollbar_policy(gtk4::PolicyType::Never);
    scroll.set_vexpand(true);
    scroll.set_child(Some(&crate::centered::centered(&content)));
    scroll.upcast()
}
