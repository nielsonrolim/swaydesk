//! O tamanho do cursor: uma lista com os tamanhos que o tema do cursor tem (lidos do left_ptr dele). A escolha espera
//! o Aplicar da página (pending.rs) e fica fora da escolha do tema (choice.rs): o tamanho não depende dela.
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4::prelude::*;
use swaydesk_common::config::Config;
use swaydesk_common::cursor::{closest_size, theme_sizes};
use swaydesk_common::i18n::tr;
use swaydesk_theme::fill_one;

use crate::pending::{Group, Wait};

pub struct CursorSize {
    pub row: gtk4::FlowBox,
    wait: Rc<Wait>,
    buttons: RefCell<Vec<gtk4::ToggleButton>>,
    sizes: RefCell<Vec<u32>>,
    /// Enchendo a lista (o load): a troca da seleção não é uma escolha
    updating: Cell<bool>,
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
    pub fn new(wait: Rc<Wait>) -> Rc<CursorSize> {
        let row = gtk4::FlowBox::new();
        row.set_selection_mode(gtk4::SelectionMode::None);
        row.set_homogeneous(true);
        row.set_min_children_per_line(2);
        row.set_max_children_per_line(3);
        row.set_column_spacing(4);
        row.set_row_spacing(4);
        row.add_css_class("theme-cursor");
        row.update_property(&[gtk4::accessible::Property::Label(&tr("Cursor size"))]);
        Rc::new(CursorSize {
            row,
            wait,
            buttons: RefCell::new(Vec::new()),
            sizes: RefCell::new(Vec::new()),
            updating: Cell::new(false),
        })
    }

    /// Os tamanhos do tema instalado, com o escolhido selecionado ou, sem escolha, o do config (ou o mais perto, o
    /// que o Xcursor mostra).
    pub fn load(self: &Rc<Self>, config: &Config) {
        let sizes = theme_sizes(&config.cursor_theme);
        self.wait.pending.borrow_mut().sync(Group::Cursor, &[("cursor_size", closest_size(&sizes, config.cursor_size).to_string())]);
        let current = self.wait.value(Group::Cursor, "cursor_size").parse::<u32>().unwrap_or_default();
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

    fn on_selected(&self, size: u32) {
        if !self.updating.get() {
            self.wait.want(Group::Cursor, "cursor_size", &size.to_string());
        }
    }
}
