//! A bandeja: um `Host` por processo, uma vista (`Host::view`) por janela da barra.
//!
//! O processo serve o `org.kde.StatusNotifierWatcher` quando o nome está livre (entra na fila quando não está) e é
//! sempre um host dele, pelo barramento: um caminho só, com watcher próprio ou alheio. Nenhuma chamada a um item
//! bloqueia: todas são assíncronas e com prazo.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

mod host;
mod icons;
mod menu;
mod view;
mod watcher;

pub use host::Host;

/// O estilo da bandeja e do menu dela, com os tokens do tema: quem usa a biblioteca os expande e o carrega. O
/// `window.tray-overlay` quase transparente é o que deixa o clique fora do menu chegar a ele.
pub const CSS: &str = "\
window.tray-overlay { background: rgba(0, 0, 0, 0.01); }
#tray { padding: 0 8px; }
.tray-item { padding: 0 2px; }
#tray image.pale, #tray-menu image.pale { filter: $pale-filter; }
#tray-menu { background: $bg-menu; color: $fg; border: 1px solid $edge; border-radius: $r-panel; padding: 4px; }
#tray-menu button { background: none; border: none; box-shadow: none; border-radius: $r-item; color: $fg; padding: 4px 10px; min-height: 0; }
#tray-menu button:hover, #tray-menu button:focus-visible { background: $bg-hover; color: $fg-hover; }
#tray-menu button:disabled { color: $dim-state; }
#tray-menu separator { min-height: 1px; margin: 4px 0; background: $wash-hover; }
";

const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const WATCHER_PATH: &str = "/StatusNotifierWatcher";
const ITEM: &str = "org.kde.StatusNotifierItem";
/// Prazo de cada chamada a um item ou ao menu dele.
const TIMEOUT_MS: i32 = 5000;

/// O registro do que aconteceu, no stderr (o log da barra).
const MAX_LINE: usize = 300;
const REPEATS: u32 = 10;

/// Nenhum texto de fora enche o registro: a linha é cortada.
fn log(text: impl std::fmt::Display) {
    let text = text.to_string();
    let cut = text.char_indices().nth(MAX_LINE).map_or(text.len(), |(at, _)| at);
    eprintln!("swaydesk-tray: {}", &text[..cut]);
}

/// As linhas que um programa provoca quantas vezes quiser (registro recusado, item mudo): umas poucas por minuto.
fn log_limited(kind: &'static str, text: impl std::fmt::Display) {
    thread_local!(static SEEN: RefCell<HashMap<&'static str, (Instant, u32)>> = Default::default());
    let count = SEEN.with(|seen| {
        let mut seen = seen.borrow_mut();
        let entry = seen.entry(kind).or_insert_with(|| (Instant::now(), 0));
        if entry.0.elapsed() > Duration::from_secs(60) {
            *entry = (Instant::now(), 0);
        }
        entry.1 += 1;
        entry.1
    });
    if count <= REPEATS {
        log(text);
    }
}

/// Chamada D-Bus assíncrona, com prazo.
fn call(
    bus: &gtk4::gio::DBusConnection,
    (name, path, interface, method): (&str, &str, &str, &str),
    args: Option<&gtk4::glib::Variant>,
    done: impl FnOnce(Result<gtk4::glib::Variant, gtk4::glib::Error>) + 'static,
) {
    bus.call(
        Some(name),
        path,
        interface,
        method,
        args,
        None,
        // Perguntar por um nome sem dono não sobe o serviço de ninguém
        gtk4::gio::DBusCallFlags::NO_AUTO_START,
        TIMEOUT_MS,
        gtk4::gio::Cancellable::NONE,
        done,
    );
}
