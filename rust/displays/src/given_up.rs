//! As saídas que não mostram nada, em arquivos da sessão: o serviço, o `apply` da tampa e um serviço reaberto depois de cair precisam das
//! mesmas listas. A primeira linha é o socket do Sway: a de outra sessão não vale.
use std::path::PathBuf;

use swaydesk_common::resident;

/// As da segunda placa que o resgate desligou
const GIVEN_UP: &str = "sway-displays-given-up";
/// As que continuaram pretas depois da última suspensão, com o Sway a dizê-las acesas. Com a tampa fechada, é a tela interna que acende, até
/// o cabo delas mudar ou o `wake` as achar acesas: abrir a tampa, ou mexer noutro cabo, não as faz mostrar imagem
const DARK: &str = "sway-displays-dark";
/// As que caem cada vez que a interna apaga: contam como pretas até o cabo ou a tampa mudar
const FALLING: &str = "sway-displays-falling";

fn path(file: &str) -> PathBuf {
    resident::runtime_dir().join(file)
}

fn session() -> String {
    std::env::var("SWAYSOCK").unwrap_or_default()
}

pub fn load() -> Vec<String> {
    read(GIVEN_UP)
}

pub fn store(names: &[String]) {
    write(GIVEN_UP, names);
}

pub fn dark() -> Vec<String> {
    read(DARK).into_iter().filter(|name| name != OURS).collect()
}

/// Uma linha no arquivo das pretas: foi este programa que acendeu a interna por causa delas. Fica até a interna apagar por isso
const OURS: &str = "*lit";

pub fn lit_for_dark() -> bool {
    read(DARK).iter().any(|name| name == OURS)
}

/// Ler e gravar o arquivo das pretas é uma coisa só: o `wake` muda a lista enquanto o serviço ou o `apply` da tampa muda a linha acima
fn hold_dark() -> Option<std::fs::File> {
    resident::take_lock(&resident::lockfile("sway-displays-dark"), std::time::Duration::from_secs(1))
}

pub fn set_lit_for_dark(ours: bool) {
    let _held = hold_dark();
    if lit_for_dark() != ours {
        write_dark(&dark(), ours);
    }
}

fn write_dark(names: &[String], ours: bool) {
    let ours = ours.then(|| OURS.to_string());
    write(DARK, &names.iter().cloned().chain(ours).collect::<Vec<_>>());
}

/// Devolve se a lista mudou
pub fn set_dark(names: &[String]) -> bool {
    let _held = hold_dark();
    let changed = dark() != names;
    if changed {
        write_dark(names, lit_for_dark());
    }
    changed
}

pub fn falling() -> Vec<String> {
    read(FALLING)
}

pub fn set_falling(names: &[String]) {
    if falling() != names {
        write(FALLING, names);
    }
}

fn read(file: &str) -> Vec<String> {
    let text = std::fs::read_to_string(path(file)).unwrap_or_default();
    let mut lines = text.lines();
    if lines.next() != Some(session().as_str()) {
        return Vec::new();
    }
    lines.map(str::to_string).collect()
}

fn write(file: &str, names: &[String]) {
    let done = if names.is_empty() {
        std::fs::remove_file(path(file))
    } else {
        std::fs::write(path(file), format!("{}\n{}\n", session(), names.join("\n")))
    };
    if let Err(err) = done.or_else(|err| if err.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(err) }) {
        crate::warn(&format!("{}: {err}", path(file).display()));
    }
}
