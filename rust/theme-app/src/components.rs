//! A seção "Components": os cantos (arredondados ou retos) e a opacidade dos fundos dos componentes do Swaydesk. Sem a
//! opacidade ligada, a chave sai do config e cada componente fica com a de sempre. Aplica ao mudar, sem o botão
//! Aplicar, como os efeitos: as mudanças de uma rajada (a Scale muda a cada passo) esperam DELAY_MS depois da última e
//! vão juntas pelo apply_components, e a EffectQueue não deixa duas aplicações correrem juntas.
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{gio, glib};
use swaydesk_common::config::{self, load_config, Config, COMPONENT_OPACITIES};
use swaydesk_common::i18n::tr;
use swaydesk_theme::effects::EffectQueue;
use swaydesk_theme::fill_one;
use swaydesk_theme::themes as st;

/// A espera depois da última mudança: maior que a dos efeitos, porque aplicar reinicia a barra, a grade e a dock
const DELAY_MS: u64 = 600;
/// A opacidade do primeiro clique no interruptor
const FIRST_OPACITY: u8 = 90;

pub struct ComponentsSection {
    pub root: gtk4::Box,
    square: gtk4::Switch,
    opacity_on: gtk4::Switch,
    opacity: gtk4::Scale,
    opacity_row: gtk4::Box,
    note: gtk4::Label,
    hint: gtk4::Label,
    queue: RefCell<EffectQueue>,
    timer: RefCell<Option<glib::SourceId>>,
    /// Enchendo os controles (o load): a mudança não é do usuário
    updating: Cell<bool>,
}

impl ComponentsSection {
    /// Ao lado dos apps de fora, os textos pedem pouca largura; sozinho, o cartão usa a linha toda.
    pub fn set_beside(&self, beside: bool) {
        for label in [&self.hint, &self.note] {
            label.set_max_width_chars(if beside { 40 } else { -1 });
        }
    }

    pub fn new() -> Rc<ComponentsSection> {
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
        let note = gtk4::Label::new(None);
        for label in [&hint, &note] {
            label.set_xalign(0.0);
            label.set_wrap(true);
            label.add_css_class("dim-label");
            root.append(label);
        }
        note.set_visible(false);
        let this = Rc::new(ComponentsSection {
            root,
            square,
            opacity_on,
            opacity,
            opacity_row,
            note,
            hint,
            queue: RefCell::new(EffectQueue::default()),
            timer: RefCell::new(None),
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

    /// Os controles com o config. Com mudanças esperando ou aplicando, nada: desfaria o que o usuário mexeu, e o fim da
    /// aplicação recarrega.
    pub fn load(&self, config: &Config) {
        if self.queue.borrow().busy() {
            return;
        }
        self.updating.set(true);
        self.square.set_active(config.corners == "square");
        self.opacity_on.set_active(config.component_opacity.is_some());
        self.opacity_row.set_visible(config.component_opacity.is_some());
        self.opacity.set_value(f64::from(config.component_opacity.unwrap_or(FIRST_OPACITY)));
        self.updating.set(false);
    }

    /// Uma mudança do usuário: entra na fila, e a espera recomeça.
    fn changed(self: &Rc<Self>, key: &str, text: &str) {
        if self.updating.get() {
            return;
        }
        self.queue.borrow_mut().push(key, text);
        if let Some(old) = self.timer.borrow_mut().take() {
            old.remove();
        }
        let me = Rc::downgrade(self);
        let id = glib::timeout_add_local_once(std::time::Duration::from_millis(DELAY_MS), move || {
            if let Some(me) = me.upgrade() {
                me.timer.borrow_mut().take();
                me.run();
            }
        });
        *self.timer.borrow_mut() = Some(id);
    }

    /// Aplica o que esperava, se nenhuma aplicação está rodando (o fim dela chama de novo).
    fn run(self: &Rc<Self>) {
        let Some(changes) = self.queue.borrow_mut().start() else { return };
        let me = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            let result = gio::spawn_blocking(move || st::locked(|| st::apply_components(&changes)).and_then(|r| r)).await;
            let Some(me) = me.upgrade() else { return };
            let text = match result {
                Ok(Ok(applied)) if applied.failures.is_empty() => applied.notes.join("\n"),
                Ok(Ok(applied)) => fill_one(&tr("Could not update: %s"), &applied.failures.join(", ")),
                Ok(Err(err)) => err.to_string(),
                Err(_) => fill_one(&tr("Could not update: %s"), &tr("Components")),
            };
            me.note.set_text(&text);
            me.note.set_visible(!text.is_empty());
            if me.queue.borrow_mut().finish() {
                me.run();
                return;
            }
            // Os controles voltam ao config: o aplicado ou, se falhou, o de antes. Um config que não se lê daria o
            // padrão, que não é o de ninguém: aí ficam como estão
            let (config, problems) = load_config(&config::path());
            if !problems.iter().any(|p| p.contains("could not read")) {
                me.load(&config);
            }
        });
    }
}
