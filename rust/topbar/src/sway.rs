//! Tudo o que a barra pede ao Sway passa por aqui (áreas, modo e telas), e só por aqui.
use std::cell::{Cell, RefCell};
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::sync::mpsc::{channel, Sender};
use std::sync::OnceLock;
use std::time::Duration;

use gtk4::{gio, glib};
use swaydesk_topbar_logic::state::{self, State};

/// Uma rajada de eventos vira uma leitura só
const REFRESH: Duration = Duration::from_millis(30);
/// Uma leitura que falhou é repetida, com a espera dobrada até o limite: sem um evento novo, a barra ficaria com o velho.
/// E a primeira tem outra logo depois: o que mudou antes de a assinatura valer não traz evento
const AGAIN: Duration = Duration::from_secs(1);
const AGAIN_MAX: Duration = Duration::from_secs(30);

/// Uma linha própria que roda o que lhe mandam, um de cada vez e na ordem.
fn in_order(run: impl Fn(String) + Send + 'static) -> Sender<String> {
    let (queue, asked) = channel::<String>();
    std::thread::spawn(move || asked.iter().for_each(run));
    queue
}

fn send(text: String) {
    let status = Command::new("timeout")
        .args(["-k", "1", "5", "swaymsg", "-q", "--", &text])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .status();
    if let Err(err) = status {
        crate::warn(&format!("swaymsg: {err}"));
    }
}

/// Manda um comando ao Sway sem esperar a resposta na linha principal. Na ordem dos pedidos: dois passos da roda trocados
/// deixariam a pessoa na área errada.
pub fn command(text: &str) {
    static QUEUE: OnceLock<Sender<String>> = OnceLock::new();
    // Só falha com a linha dos comandos morta, e não há o que fazer com o clique
    let _ = QUEUE.get_or_init(|| in_order(send)).send(text.to_string());
}

/// Os eventos assinados; morre com a barra.
pub struct Watcher {
    child: RefCell<Option<Child>>,
    scheduled: Cell<bool>,
    running: Cell<bool>,
    again: Cell<bool>,
    retry: Cell<Duration>,
    on_state: Box<dyn Fn(State)>,
}

/// Chama `on_state` agora e a cada mudança de áreas, modo ou telas; `on_end` quando os eventos acabam (o Sway saiu).
pub fn watch(on_state: impl Fn(State) + 'static, on_end: impl Fn() + 'static) -> std::io::Result<Rc<Watcher>> {
    // setpriv: o swaymsg morre junto com a barra, mesmo num SIGKILL
    let mut child = Command::new("setpriv")
        .args(["--pdeathsig", "TERM", "swaymsg", "-r", "-t", "subscribe", "-m", r#"["workspace","mode","output","window"]"#])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()?;
    let stdout = child.stdout.take().ok_or_else(|| std::io::Error::other("no stdout"))?;
    let watcher = Rc::new(Watcher {
        child: RefCell::new(Some(child)),
        scheduled: Cell::new(false),
        running: Cell::new(false),
        again: Cell::new(false),
        retry: Cell::new(AGAIN),
        on_state: Box::new(on_state),
    });
    let weak = Rc::downgrade(&watcher);
    glib::MainContext::default().spawn_local(async move {
        let mut reader = BufReader::new(stdout);
        loop {
            let read = gio::spawn_blocking(move || {
                let mut line = Vec::new();
                let read = reader.read_until(b'\n', &mut line);
                (reader, read, line)
            })
            .await;
            let Ok((back, Ok(read), line)) = read else { break };
            if read == 0 {
                break;
            }
            reader = back;
            let Some(watcher) = weak.upgrade() else { return };
            if state::matters(&String::from_utf8_lossy(&line)) {
                watcher.refresh();
            }
        }
        if let Some(watcher) = weak.upgrade() {
            // Um erro de leitura deixa o swaymsg vivo; o wait fora da linha principal
            if let Some(mut child) = watcher.child.borrow_mut().take() {
                let _ = child.kill();
                gio::spawn_blocking(move || child.wait());
            }
        }
        on_end();
    });
    watcher.refresh();
    watcher.refresh_in(AGAIN);
    Ok(watcher)
}

fn get(what: &str) -> Option<serde_json::Value> {
    let out = Command::new("timeout").args(["-k", "1", "3", "swaymsg", "-r", "-t", what]).stdin(Stdio::null()).output().ok()?;
    serde_json::from_slice(&out.stdout).ok()
}

impl Watcher {
    /// Relê o estado e entrega de novo (um evento, ou uma janela nova que ainda não o tem).
    pub fn refresh(self: &Rc<Self>) {
        if self.scheduled.replace(true) {
            return;
        }
        let weak = Rc::downgrade(self);
        glib::timeout_add_local_once(REFRESH, move || {
            if let Some(watcher) = weak.upgrade() {
                watcher.read();
            }
        });
    }

    fn refresh_in(self: &Rc<Self>, wait: Duration) {
        let weak = Rc::downgrade(self);
        glib::timeout_add_local_once(wait, move || {
            if let Some(watcher) = weak.upgrade() {
                watcher.refresh();
            }
        });
    }

    fn read(self: &Rc<Self>) {
        self.scheduled.set(false);
        if self.running.replace(true) {
            self.again.set(true);
            return;
        }
        let weak = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            let read = gio::spawn_blocking(|| state::parse(&get("get_workspaces")?, get("get_binding_state").as_ref())).await;
            let Some(watcher) = weak.upgrade() else { return };
            watcher.running.set(false);
            let whole = matches!(&read, Ok(Some(state)) if state.mode.is_some());
            if let Ok(Some(state)) = read {
                (watcher.on_state)(state);
            }
            if whole {
                watcher.retry.set(AGAIN);
            } else {
                let wait = watcher.retry.replace((watcher.retry.get() * 2).min(AGAIN_MAX));
                watcher.refresh_in(wait);
            }
            if watcher.again.replace(false) {
                watcher.refresh();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_run_one_at_a_time_in_the_order_asked() {
        let (done, log) = std::sync::mpsc::channel();
        let queue = in_order(move |text: String| {
            // O primeiro demora mais: em paralelo, chegaria depois do segundo
            if text == "a" {
                std::thread::sleep(Duration::from_millis(100));
            }
            done.send(text).unwrap();
        });
        for text in ["a", "b", "c"] {
            queue.send(text.to_string()).unwrap();
        }
        drop(queue);
        assert_eq!(log.iter().collect::<Vec<_>>(), ["a", "b", "c"]);
    }
}
