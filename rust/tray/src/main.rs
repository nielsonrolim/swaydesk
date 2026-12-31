//! O protótipo da bandeja: uma faixa só com os ícones, em cada monitor, abaixo do que já houver no topo. Roda ao
//! lado de uma Waybar sem o módulo `tray`. Não é instalado.
use gtk4::gdk;
use gtk4::gio::{self, prelude::*};
use gtk4::glib;
use gtk4::prelude::*;
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::cell::RefCell;
use std::rc::Rc;

const HEIGHT: i32 = 26;

fn strip(host: &Rc<swaydesk_tray::Host>) -> gtk4::Window {
    let window = gtk4::Window::new();
    window.init_layer_shell();
    window.set_layer(Layer::Top);
    window.set_namespace("swaydesk-tray");
    for edge in [Edge::Top, Edge::Left, Edge::Right] {
        window.set_anchor(edge, true);
    }
    window.auto_exclusive_zone_enable();
    window.set_keyboard_mode(KeyboardMode::None);
    window.add_css_class("tray-bar");
    let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    row.set_size_request(-1, HEIGHT);
    row.set_halign(gtk4::Align::End);
    row.append(&host.view());
    window.set_child(Some(&row));
    window
}

fn main() -> glib::ExitCode {
    glib::set_prgname(Some("swaydesk-tray"));
    // Uma faixa de 26 px que quase nunca redesenha não precisa da GPU: pelo cairo o processo usa de um terço a um
    // quarto da memória (medido com GL e Vulkan). Quem definir GSK_RENDERER continua mandando
    if std::env::var_os("GSK_RENDERER").is_none() {
        std::env::set_var("GSK_RENDERER", "cairo");
    }
    if let Err(e) = gtk4::init() {
        eprintln!("swaydesk-tray: {e}");
        return glib::ExitCode::FAILURE;
    }
    let bus = match gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) {
        Ok(bus) => bus,
        Err(e) => {
            eprintln!("swaydesk-tray: {e}");
            return glib::ExitCode::FAILURE;
        }
    };
    let display = gdk::Display::default().expect("display");
    let css = gtk4::CssProvider::new();
    let config = swaydesk_common::config::load();
    let accent = swaydesk_common::config::accent_css(&swaydesk_common::config::palette(&config));
    let style = format!("window.tray-bar {{ background: $bg-dock; color: $fg; }}\n{}", swaydesk_tray::CSS);
    css.load_from_string(&swaydesk_common::tokens::expand_for(&format!("{accent}{style}"), config.look()));
    gtk4::style_context_add_provider_for_display(&display, &css, gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION);
    swaydesk_ui::follow_look();

    let host = swaydesk_tray::Host::new(bus);
    // As faixas são reaproveitadas, não destruídas (ver `Menu::close`)
    let strips: Rc<RefCell<Vec<gtk4::Window>>> = Default::default();
    let rebuild = {
        let (display, strips) = (display.clone(), strips.clone());
        move || {
            let mut strips = strips.borrow_mut();
            for window in strips.iter() {
                window.set_visible(false);
            }
            let monitors: Vec<gdk::Monitor> = display.monitors().iter::<gdk::Monitor>().flatten().collect();
            while strips.len() < monitors.len() {
                strips.push(strip(&host));
            }
            for (window, monitor) in strips.iter().zip(&monitors) {
                window.set_monitor(monitor);
                window.present();
            }
            eprintln!("swaydesk-tray: strips: {}", monitors.len());
        }
    };
    rebuild();
    let rebuild = Rc::new(rebuild);
    display.monitors().connect_items_changed(move |_, _, _, _| {
        // Depois de o GDK terminar de mexer na lista
        let rebuild = rebuild.clone();
        glib::idle_add_local_once(move || rebuild());
    });
    glib::MainLoop::new(None, false).run();
    glib::ExitCode::SUCCESS
}
