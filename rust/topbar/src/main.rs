//! A barra superior do Swaydesk.
//!
//! uso: swaydesk-topbar     abre a barra em todas as telas
//!
//! SIGUSR1 esconde e mostra, como na Waybar (o Alt+B do perfil dwm).

mod app;
mod areas;
mod bar;
mod runner;
mod sway;

use std::process::ExitCode;

use gtk4::glib;

const USAGE: &str = "usage: swaydesk-topbar    the top bar, on every screen";

pub fn warn(message: &str) {
    eprintln!("swaydesk-topbar: {message}"); // vai para o sway.log
}

fn main() -> ExitCode {
    swaydesk_common::early_args!(USAGE);
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [] => {}
        // Quem abre a barra confere antes que o binário carrega (o gtk4-layer-shell)
        [arg] if arg == "--check" => return ExitCode::SUCCESS,
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    }
    swaydesk_ui::use_cairo_renderer();
    if let Err(err) = swaydesk_ui::gtk_init() {
        warn(&format!("no display: {err}"));
        return ExitCode::FAILURE;
    }
    // As dicas e os menus seguem o modo (claro, misto ou escuro), como o resto dos componentes
    swaydesk_ui::follow_look();
    if !gtk4_layer_shell::is_supported() {
        warn("the compositor has no wlr-layer-shell");
        return ExitCode::FAILURE;
    }
    let main_loop = glib::MainLoop::new(None, false);
    let Some(app) = app::App::start(main_loop.clone()) else { return ExitCode::FAILURE };
    main_loop.run();
    if app.failed() {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
