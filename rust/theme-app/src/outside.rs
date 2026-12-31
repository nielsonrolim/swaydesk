//! A seção "Apps externos": um interruptor para cada app de fora instalado (kitty, Alacritty, btop...) que o Tema
//! pode pintar com as cores dele. Só os instalados aparecem; sem nenhum, a seção some. Cada interruptor grava o
//! enabled.theme_apps.<app> do config.toml e pinta (ou despinta) aquele app na hora, pelo mesmo apply_theme_app do
//! `sway-theme apps`, sem o botão Aplicar.
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{gio, glib};
use swaydesk_common::config::{self, load_config, Config};
use swaydesk_common::i18n::tr;
use swaydesk_theme::{fill, fill_one, themes as st};
use swaydesk_theme::theme_apps as ta;

pub struct OutsideApps {
    pub section: gtk4::Box,
    list: gtk4::Box,
    note: gtk4::Label,
    /// O que falta no wezterm.lua, à vista enquanto faltar; sem linhas a copiar, só o aviso
    wezterm: gtk4::Box,
    wezterm_note: gtk4::Label,
    wezterm_lines: gtk4::Label,
    wezterm_copy: gtk4::Button,
    switches: RefCell<Vec<(&'static str, gtk4::Switch)>>,
    /// Enchendo as linhas (o load): a troca do interruptor não é uma escolha
    updating: Cell<bool>,
}

impl OutsideApps {
    pub fn new() -> Rc<OutsideApps> {
        let section = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
        let about = gtk4::Label::new(Some(&tr("Give these apps the theme's colors. An app is only changed while its switch is on.")));
        about.set_xalign(0.0);
        about.set_wrap(true);
        about.set_max_width_chars(40);
        about.add_css_class("dim-label");
        section.append(&about);
        let list = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
        section.append(&list);
        let note = gtk4::Label::new(None);
        note.set_xalign(0.0);
        note.set_wrap(true);
        note.set_max_width_chars(40);
        note.set_selectable(true);
        note.set_visible(false);
        note.add_css_class("dim-label");
        section.append(&note);
        let wezterm = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
        wezterm.set_visible(false);
        let text = || {
            let label = gtk4::Label::new(None);
            label.set_xalign(0.0);
            label.set_wrap(true);
            label.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
            label.set_max_width_chars(40);
            label.set_selectable(true);
            wezterm.append(&label);
            label
        };
        let wezterm_note = text();
        wezterm_note.add_css_class("dim-label");
        let wezterm_lines = text();
        wezterm_lines.add_css_class("monospace");
        let copy = gtk4::Button::with_label(&tr("Copy"));
        copy.set_halign(gtk4::Align::Start);
        let lines = wezterm_lines.clone();
        copy.connect_clicked(move |button| {
            button.clipboard().set_text(&format!("{}\n", lines.text()));
            button.set_label(&tr("Copied"));
            let weak = button.downgrade();
            glib::timeout_add_local_once(std::time::Duration::from_secs(2), move || {
                if let Some(button) = weak.upgrade() {
                    button.set_label(&tr("Copy"));
                }
            });
        });
        wezterm.append(&copy);
        section.append(&wezterm);
        section.set_visible(false);
        let me = Rc::new(OutsideApps {
            section,
            list,
            note,
            wezterm,
            wezterm_note,
            wezterm_lines,
            wezterm_copy: copy,
            switches: RefCell::new(Vec::new()),
            updating: Cell::new(false),
        });
        // O wezterm.lua muda no editor da pessoa: de volta à janela, o aviso é conferido
        let weak = Rc::downgrade(&me);
        me.section.connect_root_notify(move |section| {
            let Some(window) = section.root().and_downcast::<gtk4::Window>() else { return };
            let weak = weak.clone();
            window.connect_is_active_notify(move |window| {
                if let Some(me) = weak.upgrade().filter(|_| window.is_active()) {
                    me.check_wezterm(&load_config(&config::path()).0);
                }
            });
        });
        me
    }

    /// As linhas dos apps instalados agora, com os interruptores como a config os deixa.
    pub fn load(self: &Rc<Self>, config: &Config) {
        let rows = ta::rows(&ta::installed_here(), config);
        self.updating.set(true);
        let same = self.switches.borrow().iter().map(|(app, _)| *app).eq(rows.iter().map(|(app, _, _)| *app));
        if !same {
            while let Some(child) = self.list.first_child() {
                self.list.remove(&child);
            }
            let mut switches = Vec::new();
            for (app, name, _) in &rows {
                let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
                let switch = gtk4::Switch::new();
                switch.set_valign(gtk4::Align::Center);
                let label = gtk4::Label::new(Some(name));
                label.set_xalign(0.0);
                label.set_mnemonic_widget(Some(&switch));
                // O nome do interruptor para o leitor de tela: o texto não tem mnemônico
                switch.update_relation(&[gtk4::accessible::Relation::LabelledBy(&[label.upcast_ref()])]);
                row.append(&switch);
                row.append(&label);
                self.list.append(&row);
                let me = Rc::downgrade(self);
                let app = *app;
                switch.connect_active_notify(move |switch| {
                    if let Some(me) = me.upgrade() {
                        me.on_toggled(app, switch.is_active());
                    }
                });
                switches.push((app, switch));
            }
            *self.switches.borrow_mut() = switches;
        }
        for ((_, switch), (_, _, on)) in self.switches.borrow().iter().zip(&rows) {
            switch.set_active(*on);
        }
        self.check_wezterm(config);
        self.section.set_visible(!rows.is_empty());
        self.updating.set(false);
    }

    fn check_wezterm(&self, config: &Config) {
        let installed = self.switches.borrow().iter().any(|(app, _)| *app == "wezterm");
        // Um wezterm.lua que não se lê: sem o aviso (a linha de comando dá o erro)
        let missing = if installed { st::wezterm_missing(config).unwrap_or_default() } else { None };
        self.wezterm.set_visible(missing.is_some());
        let (note, lines) = missing.unwrap_or_default();
        // O mesmo texto não é posto de novo: tiraria a seleção da pessoa
        for (label, text) in [(&self.wezterm_note, &note), (&self.wezterm_lines, &lines)] {
            if label.text() != *text {
                label.set_text(text);
            }
        }
        self.wezterm_lines.set_visible(!lines.is_empty());
        self.wezterm_copy.set_visible(!lines.is_empty());
    }

    fn on_toggled(self: &Rc<Self>, app: &'static str, on: bool) {
        if self.updating.get() {
            return;
        }
        // Já é o que a config diz: nada a gravar (também o fim da volta abaixo, se o notify dela chegar depois)
        if load_config(&config::path()).0.theme_app(app) == on {
            return;
        }
        let switch = self.switches.borrow().iter().find(|(a, _)| *a == app).map(|(_, s)| s.clone());
        if let Some(switch) = &switch {
            switch.set_sensitive(false);
        }
        let me = Rc::downgrade(self);
        // Fora da linha da interface: o btop e o herdr chamam o pgrep, e a trava do sway-theme pode esperar um apply
        glib::MainContext::default().spawn_local(async move {
            let result = gio::spawn_blocking(move || st::locked(|| st::apply_theme_app(app, on)).and_then(|r| r)).await;
            let Some(me) = me.upgrade() else { return };
            let text = match result {
                Ok(Ok(applied)) if applied.failures.is_empty() => applied.notes.join("\n"),
                Ok(Ok(applied)) => fill_one(&tr("Could not update: %s"), &applied.failures.join(", ")),
                Ok(Err(err)) => {
                    // Nada gravado: o interruptor volta ao de antes, mesmo se a config não se lê (aí o load não roda)
                    me.updating.set(true);
                    if let Some(switch) = &switch {
                        switch.set_active(!on);
                    }
                    me.updating.set(false);
                    fill(&tr("Could not save:\n%(error)s"), &[("error", &err.to_string())])
                }
                Err(_) => fill_one(&tr("Could not update: %s"), ta::name(app)),
            };
            me.note.set_text(&text);
            me.note.set_visible(!text.is_empty());
            if let Some(switch) = &switch {
                switch.set_sensitive(true);
            }
            let (config, problems) = load_config(&config::path());
            if !problems.iter().any(|p| p.contains("could not read")) {
                me.load(&config);
            }
        });
    }
}
