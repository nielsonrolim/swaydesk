//! As saídas da segunda placa que o resgate desligou, num arquivo da sessão: o serviço, o `apply` da tampa e um serviço reaberto
//! depois de cair precisam da mesma lista. A primeira linha é o socket do Sway: a de outra sessão não vale.
use std::path::PathBuf;

use swaydesk_common::resident;

fn path() -> PathBuf {
    resident::runtime_dir().join("sway-displays-given-up")
}

fn session() -> String {
    std::env::var("SWAYSOCK").unwrap_or_default()
}

pub fn load() -> Vec<String> {
    let text = std::fs::read_to_string(path()).unwrap_or_default();
    let mut lines = text.lines();
    if lines.next() != Some(session().as_str()) {
        return Vec::new();
    }
    lines.map(str::to_string).collect()
}

pub fn store(names: &[String]) {
    let done = if names.is_empty() {
        std::fs::remove_file(path())
    } else {
        std::fs::write(path(), format!("{}\n{}\n", session(), names.join("\n")))
    };
    if let Err(err) = done.or_else(|err| if err.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(err) }) {
        crate::warn(&format!("{}: {err}", path().display()));
    }
}
