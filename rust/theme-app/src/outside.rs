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
    switches: RefCell<Vec<(&'static str, gtk4::Switch)>>,
    /// Enchendo as linhas (o load): a troca do interruptor não é uma escolha
    updating: Cell<bool>,
}

impl OutsideApps {
    pub fn new() -> Rc<OutsideApps> {
        let section = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
        section.set_margin_top(8);
        let title = gtk4::Label::new(Some(&tr("Outside apps")));
        title.set_xalign(0.0);
        title.add_css_class("theme-section");
        section.append(&title);
        let about = gtk4::Label::new(Some(&tr("Give these apps the theme's colors. An app is only changed while its switch is on.")));
        about.set_xalign(0.0);
        about.set_wrap(true);
        about.add_css_class("dim-label");
        section.append(&about);
        let list = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
        section.append(&list);
        let note = gtk4::Label::new(None);
        note.set_xalign(0.0);
        note.set_wrap(true);
        note.set_selectable(true);
        note.set_visible(false);
        note.add_css_class("dim-label");
        section.append(&note);
        section.set_visible(false);
        Rc::new(OutsideApps { section, list, note, switches: RefCell::new(Vec::new()), updating: Cell::new(false) })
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
        self.section.set_visible(!rows.is_empty());
        self.updating.set(false);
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
