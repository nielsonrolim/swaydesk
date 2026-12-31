//! A seção "Components": os cantos (arredondados ou retos) e a opacidade dos fundos dos componentes do Swaydesk. Sem a
//! opacidade ligada, a chave sai do config e cada componente fica com a de sempre. As mudanças esperam o Aplicar da
//! página (pending.rs).
use std::cell::Cell;
use std::rc::Rc;

use gtk4::prelude::*;
use swaydesk_common::config::{Config, COMPONENT_OPACITIES};
use swaydesk_common::i18n::tr;

use crate::pending::{Group, Wait};

/// A opacidade do primeiro clique no interruptor
const FIRST_OPACITY: u8 = 90;

pub struct ComponentsSection {
    pub root: gtk4::Box,
    square: gtk4::Switch,
    opacity_on: gtk4::Switch,
    opacity: gtk4::Scale,
    opacity_row: gtk4::Box,
    wait: Rc<Wait>,
    /// Enchendo os controles (o load): a mudança não é do usuário
    updating: Cell<bool>,
}

impl ComponentsSection {
    pub fn new(wait: Rc<Wait>) -> Rc<ComponentsSection> {
        let root = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
        // Os interruptores dos efeitos: o row() os liga ao rótulo (o nome para o leitor de tela)
        let (square, opacity_on) = (crate::effects::switch(), crate::effects::switch());
        let opacity = gtk4::Scale::with_range(gtk4::Orientation::Horizontal, *COMPONENT_OPACITIES.start() as f64, *COMPONENT_OPACITIES.end() as f64, 1.0);
        opacity.set_size_request(200, -1);
        opacity.set_digits(0);
        opacity.set_draw_value(true);
        root.append(&crate::effects::row(&tr("Square corners"), &square));
        root.append(&crate::effects::row(&tr("Same opacity for all the components"), &opacity_on));
        // Só com o interruptor ligado
        let opacity_row = crate::effects::row(&tr("Opacity (%)"), &opacity);
        root.append(&opacity_row);
        let hint = gtk4::Label::new(Some(&tr("On SwayFX, with the blur behind the bar, dock and popups on, what is behind shows blurred. The login and lock screens keep their opacity.")));
        hint.set_xalign(0.0);
        hint.set_wrap(true);
        hint.add_css_class("dim-label");
        root.append(&hint);
        let this = Rc::new(ComponentsSection {
            root,
            square,
            opacity_on,
            opacity,
            opacity_row,
            wait,
            updating: Cell::new(false),
        });
        this.connect();
        this
    }

    fn connect(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.square.connect_active_notify(move |switch| {
            if let Some(me) = weak.upgrade() {
                me.changed("corners", if switch.is_active() { "square" } else { "round" });
            }
        });
        let weak = Rc::downgrade(self);
        self.opacity_on.connect_active_notify(move |_| {
            if let Some(me) = weak.upgrade() {
                me.opacity_changed();
            }
        });
        let weak = Rc::downgrade(self);
        self.opacity.connect_value_changed(move |_| {
            if let Some(me) = weak.upgrade() {
                me.opacity_changed();
            }
        });
    }

    fn opacity_changed(self: &Rc<Self>) {
        let on = self.opacity_on.is_active();
        self.opacity_row.set_visible(on);
        let value = if on { (self.opacity.value().round() as i64).to_string() } else { String::new() };
        self.changed("component_opacity", &value);
    }

    /// Os controles com o config e, por cima, o que espera o Aplicar.
    pub fn load(&self, config: &Config) {
        let opacity = config.component_opacity.map(|v| v.to_string()).unwrap_or_default();
        self.wait.pending.borrow_mut().sync(Group::Component, &[("corners", config.corners.clone()), ("component_opacity", opacity)]);
        let opacity = self.wait.value(Group::Component, "component_opacity").parse::<u8>().ok();
        self.updating.set(true);
        self.square.set_active(self.wait.value(Group::Component, "corners") == "square");
        self.opacity_on.set_active(opacity.is_some());
        self.opacity_row.set_visible(opacity.is_some());
        // Desligada à mão, ligar de novo volta à do config
        self.opacity.set_value(f64::from(opacity.or(config.component_opacity).unwrap_or(FIRST_OPACITY)));
        self.updating.set(false);
    }

    /// Uma mudança do usuário: fica esperando o Aplicar.
    fn changed(&self, key: &str, text: &str) {
        if !self.updating.get() {
            self.wait.want(Group::Component, key, text);
        }
    }
}
