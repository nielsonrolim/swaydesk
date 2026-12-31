//! Os layouts das janelas desenhados, com o nome: no indicador da tela.
use gtk4::gdk;
use gtk4::prelude::*;
use swaydesk_common::config;
use swaydesk_common::i18n::tr;
use swaydesk_common::layouts::{pieces, Layout};

pub fn name(layout: Layout) -> String {
    match layout {
        Layout::Beside => tr("Side by side"),
        Layout::Above => tr("One above the other"),
        Layout::Stacked => tr("Stacked"),
        Layout::Tabs => tr("Tabs"),
    }
}

/// O desenho, na cor do texto e na de destaque. O leitor de tela ouve o `spoken`.
pub fn drawing(layout: Layout, size: (i32, i32), spoken: &str) -> gtk4::DrawingArea {
    let area = gtk4::DrawingArea::builder().accessible_role(gtk4::AccessibleRole::Img).build();
    area.set_content_width(size.0);
    area.set_content_height(size.1);
    area.set_halign(gtk4::Align::Center);
    area.set_valign(gtk4::Align::Center);
    area.update_property(&[gtk4::accessible::Property::Label(spoken)]);
    let accent = gdk::RGBA::parse(config::palette(&config::load_quiet()).accent.as_str()).ok();
    area.set_draw_func(move |area, cr, width, height| {
        let fg = area.color();
        let accent = accent.unwrap_or(fg);
        let paint = |c: &gdk::RGBA, alpha: f64| cr.set_source_rgba(c.red().into(), c.green().into(), c.blue().into(), alpha);
        let (width, height) = (f64::from(width), f64::from(height));
        for piece in pieces(layout) {
            let (x, y, w, h) = piece.at;
            let (x, y, w, h) = (x * width + 1.5, y * height + 1.5, w * width - 3.0, h * height - 3.0);
            cr.rectangle(x, y, w, h);
            if piece.in_use { paint(&accent, 0.55) } else { paint(&fg, 0.12) }
            let _ = cr.fill_preserve();
            paint(&fg, 0.5);
            cr.set_line_width(1.0);
            let _ = cr.stroke();
        }
    });
    area
}
