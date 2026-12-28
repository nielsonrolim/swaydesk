//! O tamanho do cursor: uma lista com os tamanhos que o tema do cursor tem (lidos do left_ptr dele), aplicada ao
//! escolher, sem o botão Aplicar, pelo mesmo apply_cursor_size do `sway-theme cursor`. Fica fora da escolha do tema
//! (choice.rs): o tamanho não depende dela, e a trava do sway-theme põe as duas aplicações em fila.
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{gio, glib};
use swaydesk_common::config::{self, load_config, Config};
use swaydesk_common::cursor::{closest_size, theme_sizes};
use swaydesk_common::i18n::tr;
use swaydesk_theme::fill_one;
use swaydesk_theme::themes as st;

/// O texto da aplicação: as notas, ou o que não mudou.
fn message(result: Result<st::Applied, swaydesk_theme::Error>) -> (bool, String) {
    match result {
        Ok(applied) if applied.failures.is_empty() => (true, applied.notes.join("\n")),
        Ok(applied) => (false, fill_one(&tr("Could not update: %s"), &applied.failures.join(", "))),
        Err(err) => (false, err.to_string()),
    }
}

pub struct CursorSize {
    pub row: gtk4::FlowBox,
    pub note: gtk4::Label,
    buttons: RefCell<Vec<gtk4::ToggleButton>>,
    sizes: RefCell<Vec<u32>>,
    /// Enchendo a lista (o load): a troca da seleção não é uma escolha
    updating: Cell<bool>,
    applying: Cell<bool>,
}

/// A seta no tamanho: a ponta em cima, como a do cursor.
fn arrow(size: u32) -> gtk4::DrawingArea {
    let area = gtk4::DrawingArea::new();
    let side = size as i32 * 2 / 3 + 8;
    area.set_content_width(side);
    area.set_content_height(side);
    area.set_draw_func(move |area, cr, width, height| {
        let scale = f64::from(size) / 32.0;
        cr.translate(f64::from(width) / 2.0 - 7.0 * scale, f64::from(height) / 2.0 - 11.0 * scale);
        cr.scale(scale, scale);
        cr.move_to(0.0, 0.0);
        for (x, y) in [(14.0, 13.0), (8.0, 14.0), (11.5, 21.0), (8.5, 22.5), (5.0, 15.5), (0.0, 19.0)] {
            cr.line_to(x, y);
        }
        cr.close_path();
        let fg = area.color();
        cr.set_source_rgb(f64::from(fg.red()), f64::from(fg.green()), f64::from(fg.blue()));
        let _ = cr.fill();
    });
    area
}

impl CursorSize {
    pub fn new() -> Rc<CursorSize> {
        let row = gtk4::FlowBox::new();
        row.set_selection_mode(gtk4::SelectionMode::None);
        row.set_homogeneous(true);
        row.set_min_children_per_line(2);
        row.set_max_children_per_line(3);
        row.set_column_spacing(4);
        row.set_row_spacing(4);
        row.add_css_class("theme-cursor");
        row.update_property(&[gtk4::accessible::Property::Label(&tr("Cursor size"))]);
        let note = gtk4::Label::new(None);
        note.set_xalign(0.0);
        note.set_wrap(true);
        note.set_visible(false);
        note.add_css_class("dim-label");
        Rc::new(CursorSize {
            row,
            note,
            buttons: RefCell::new(Vec::new()),
            sizes: RefCell::new(Vec::new()),
            updating: Cell::new(false),
            applying: Cell::new(false),
        })
    }

    /// Os tamanhos do tema instalado, com o do config selecionado (ou o mais perto, o que o Xcursor mostra). Enquanto
    /// aplica, nada: o fim da aplicação recarrega com o tamanho que ficou.
    pub fn load(self: &Rc<Self>, config: &Config) {
        if self.applying.get() {
            return;
        }
        let sizes = theme_sizes(&config.cursor_theme);
        let current = closest_size(&sizes, config.cursor_size);
        self.updating.set(true);
        if *self.sizes.borrow() != sizes {
            while let Some(child) = self.row.first_child() {
                self.row.remove(&child);
            }
            let mut buttons: Vec<gtk4::ToggleButton> = Vec::new();
            for &size in &sizes {
                let button = gtk4::ToggleButton::new();
                button.add_css_class("flat");
                let inner = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
                inner.set_halign(gtk4::Align::Center);
                inner.append(&arrow(size));
                let text = fill_one(&tr("%s px"), &size.to_string());
                inner.append(&gtk4::Label::new(Some(&text)));
                button.set_child(Some(&inner));
                button.update_property(&[gtk4::accessible::Property::Label(&format!("{} {text}", tr("Cursor size")))]);
                button.set_group(buttons.first());
                let weak = Rc::downgrade(self);
                button.connect_toggled(move |button| {
                    if let Some(me) = weak.upgrade().filter(|_| button.is_active()) {
                        me.on_selected(size);
                    }
                });
                self.row.insert(&button, -1);
                if let Some(child) = button.parent() {
                    child.set_focusable(false);
                }
                buttons.push(button);
            }
            *self.buttons.borrow_mut() = buttons;
        }
        if let Some(button) = sizes.iter().position(|size| *size == current).and_then(|i| self.buttons.borrow().get(i).cloned()) {
            button.set_active(true);
        }
        *self.sizes.borrow_mut() = sizes;
        self.updating.set(false);
    }

    fn on_selected(self: &Rc<Self>, size: u32) {
        if self.updating.get() || self.applying.get() {
            return;
        }
        self.applying.set(true);
        self.row.set_sensitive(false);
        let me = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            let result = gio::spawn_blocking(move || message(st::locked(|| st::apply_cursor_size(size)).and_then(|r| r))).await;
            let Some(me) = me.upgrade() else { return };
            let (_, text) = result.unwrap_or_else(|_| (false, fill_one(&tr("Could not update: %s"), &tr("Cursor size"))));
            me.note.set_text(&text);
            me.note.set_visible(!text.is_empty());
            me.applying.set(false);
            // A lista volta ao tamanho do config: o aplicado ou, se falhou, o de antes. Um config que não se lê daria o
            // padrão, que não é o de ninguém: aí a lista fica como está
            let (config, problems) = load_config(&config::path());
            if !problems.iter().any(|p| p.contains("could not read")) {
                me.load(&config);
            }
            me.row.set_sensitive(true);
        });
    }
}
