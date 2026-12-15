//! O CSS que acompanha a config ao vivo (0.2.2): a dock, a gaveta, o osd-bar e o seletor leem as cores uma vez e
//! não reiniciavam por conta própria; o tema, ao mudar o destaque, os matava e os reabria, e a tela piscava.
//! [`watch_css`] vigia o arquivo e reaplica o CSS só quando o texto calculado mudou; [`follow_palette`] liga isso a um
//! `CssProvider`, e mantém o CSS de antes enquanto o arquivo está pela metade.
use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use gtk4::prelude::*;
use gtk4::{gio, glib};

/// A espera entre o último aviso do arquivo e a releitura: uma escrita traz vários avisos em seguida.
pub const DEBOUNCE: Duration = Duration::from_millis(150);

/// Vigia `file`. A cada mudança, depois de `debounce` sem outra, chama `build`: `None` mantém o CSS de antes (o
/// arquivo está pela metade); um texto igual ao do último não faz nada; um diferente vai para `apply`. `initial` é o
/// CSS que já está aplicado. Devolve o monitor, que deve ficar vivo; `None` se o sistema não deixou vigiar o arquivo
/// (os relógios do inotify esgotados, por exemplo): o componente segue com o CSS de agora, sem acompanhar.
pub fn watch_css(
    file: &Path,
    initial: String,
    debounce: Duration,
    build: impl Fn() -> Option<String> + 'static,
    apply: impl Fn(&str) + 'static,
) -> Option<gio::FileMonitor> {
    // Sem isto, um rename por cima do arquivo (a escrita atômica) não chegaria como mudança do nosso arquivo
    let monitor = gio::File::for_path(file).monitor_file(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE);
    let monitor = match monitor {
        Ok(monitor) => monitor,
        Err(err) => {
            eprintln!("swaydesk-ui: cannot watch {} for colour changes: {err}", file.display());
            return None;
        }
    };
    let state = Rc::new(State { last: RefCell::new(initial), turn: Cell::new(0), build: Box::new(build), apply: Box::new(apply) });
    // O laço de quem chamou (o padrão, no processo; o do teste, nos testes)
    let context = glib::MainContext::ref_thread_default();
    monitor.connect_changed(move |_, _, _, event| {
        use gio::FileMonitorEvent::{Changed, ChangesDoneHint, Created, MovedIn, Renamed};
        if !matches!(event, Changed | ChangesDoneHint | Created | MovedIn | Renamed) {
            return;
        }
        // Cada aviso adia a releitura: só a do último, sem outro durante a espera, roda
        let turn = state.turn.get() + 1;
        state.turn.set(turn);
        let again = state.clone();
        context.spawn_local(async move {
            glib::timeout_future(debounce).await;
            if again.turn.get() == turn {
                again.reload();
            }
        });
    });
    Some(monitor)
}

struct State {
    last: RefCell<String>,
    turn: Cell<u64>,
    build: Box<dyn Fn() -> Option<String>>,
    apply: Box<dyn Fn(&str)>,
}

impl State {
    fn reload(&self) {
        let Some(css) = (self.build)() else { return };
        if *self.last.borrow() == css {
            return;
        }
        (self.apply)(&css);
        *self.last.borrow_mut() = css;
    }
}

thread_local! {
    /// Os monitores de [`follow_palette`]: vivem até o processo sair.
    static MONITORS: RefCell<Vec<gio::FileMonitor>> = const { RefCell::new(Vec::new()) };
}

/// Faz o `provider` acompanhar a config do usuário: `build` calcula o CSS inteiro (cores, fontes e o da janela) com a
/// config de agora (as fontes vêm do gsettings, que o arquivo não mostra: entram no CSS calculado quando a config
/// muda); `initial` é o que já está no provider. Só recarrega se o texto mudou, e um arquivo ilegível
/// (pela metade) mantém o CSS de antes.
pub fn follow_palette(provider: &gtk4::CssProvider, initial: String, build: impl Fn() -> String + 'static) {
    let file = swaydesk_common::config::path();
    let readable = file.clone();
    let provider = provider.clone();
    let monitor = watch_css(
        &file,
        initial,
        DEBOUNCE,
        move || swaydesk_common::config::file_is_readable(&readable).then(&build),
        move |css| provider.load_from_string(css),
    );
    if let Some(monitor) = monitor {
        MONITORS.with(|monitors| monitors.borrow_mut().push(monitor));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Scratch(std::path::PathBuf);
    impl Scratch {
        fn new(name: &str) -> Scratch {
            let dir = std::env::temp_dir().join(format!("swaydesk-live-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            Scratch(dir)
        }
        fn file(&self) -> std::path::PathBuf {
            self.0.join("config.toml")
        }
        /// A escrita atômica do Settings: um arquivo ao lado e um rename por cima.
        fn write(&self, text: &str) {
            let tmp = self.0.join("config.toml.tmp");
            std::fs::write(&tmp, text).unwrap();
            std::fs::rename(&tmp, self.file()).unwrap();
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    thread_local! {
        /// Cada teste tem o próprio laço: o padrão é um só, de todos os testes (que rodam em threads).
        static CONTEXT: glib::MainContext = glib::MainContext::new();
    }

    /// Roda o teste com o laço dele como o padrão da thread (o monitor e o debounce usam o da thread).
    fn in_loop(test: impl FnOnce()) {
        CONTEXT.with(|c| c.clone()).with_thread_default(test).unwrap();
    }

    /// Gira o laço do teste por `ms` milissegundos.
    fn spin(ms: u64) {
        let context = CONTEXT.with(|c| c.clone());
        let until = std::time::Instant::now() + Duration::from_millis(ms);
        while std::time::Instant::now() < until {
            while context.iteration(false) {}
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// O CSS que `build` calcula: o destaque da config e, à parte, outra chave que não entra nele.
    fn css_of(file: &Path) -> Option<String> {
        let text = std::fs::read_to_string(file).ok()?;
        let table: toml::Table = text.parse().ok()?;
        Some(format!("accent={}", table.get("accent").and_then(|v| v.as_str()).unwrap_or("default")))
    }

    fn watch(scratch: &Scratch) -> (Option<gio::FileMonitor>, Rc<RefCell<Vec<String>>>) {
        let applied = Rc::new(RefCell::new(Vec::new()));
        let (file, sink) = (scratch.file(), applied.clone());
        let monitor = watch_css(
            &scratch.file(),
            "accent=default".into(),
            Duration::from_millis(30),
            move || css_of(&file),
            move |css| sink.borrow_mut().push(css.to_string()),
        );
        (monitor, applied)
    }

    #[test]
    fn a_new_accent_reloads_the_css() {
        in_loop(|| {
        let scratch = Scratch::new("accent");
        scratch.write("accent = \"#112233\"\n");
        let (_monitor, applied) = watch(&scratch);
        scratch.write("accent = \"#ff8800\"\n");
        spin(400);
        assert_eq!(*applied.borrow(), ["accent=#ff8800"]);
        });
    }

    #[test]
    fn an_unrelated_change_does_not_reload() {
        in_loop(|| {
        let scratch = Scratch::new("unrelated");
        let (_monitor, applied) = watch(&scratch);
        scratch.write("locale = \"pt_BR\"\n");
        spin(300);
        assert!(applied.borrow().is_empty(), "the palette did not change: {:?}", applied.borrow());
        });
    }

    #[test]
    fn a_half_written_file_keeps_the_old_css() {
        in_loop(|| {
        let scratch = Scratch::new("half");
        scratch.write("accent = \"#112233\"\n");
        let (_monitor, applied) = watch(&scratch);
        scratch.write("accent = \"#ff88");
        spin(300);
        assert!(applied.borrow().is_empty(), "{:?}", applied.borrow());
        // Completo, o arquivo vale
        scratch.write("accent = \"#ff8800\"\n");
        spin(300);
        assert_eq!(*applied.borrow(), ["accent=#ff8800"]);
        });
    }

    #[test]
    fn several_writes_in_a_row_apply_the_last() {
        in_loop(|| {
        let scratch = Scratch::new("burst");
        let (_monitor, applied) = watch(&scratch);
        for color in ["#111111", "#222222", "#333333"] {
            scratch.write(&format!("accent = \"{color}\"\n"));
        }
        spin(400);
        assert_eq!(applied.borrow().last().map(String::as_str), Some("accent=#333333"));
        assert!(applied.borrow().len() <= 2, "{:?}", applied.borrow());
        });
    }
}
