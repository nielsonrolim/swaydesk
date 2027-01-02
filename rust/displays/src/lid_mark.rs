//! A marca de que foi a tampa que apagou a tela interna (`lid::Mark`), num arquivo da sessão: o serviço, o `apply` da tampa e o app
//! precisam da mesma. A sessão é o socket do Sway com o inode dele: o nome só tem um PID, que pode se repetir.
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;

use swaydesk_common::resident;
use swaydesk_displays_logic::lid::Mark;

fn path() -> PathBuf {
    resident::runtime_dir().join("sway-displays-lid.json")
}

fn session() -> String {
    let socket = std::env::var("SWAYSOCK").unwrap_or_default();
    let inode = std::fs::metadata(&socket).map(|meta| meta.ino()).unwrap_or_default();
    format!("{socket} {inode}")
}

pub fn load() -> Option<Mark> {
    Mark::from_json(&std::fs::read_to_string(path()).ok()?, &session())
}

/// Grava, ou apaga com None. Falso: não gravou, e a interna não pode ser desligada, porque ninguém saberia que foi a tampa
pub fn store(mark: Option<&Mark>) -> bool {
    let file = path();
    let done = match mark {
        Some(mark) => {
            let new = file.with_extension("json.new");
            std::fs::write(&new, mark.to_json(&session())).and_then(|()| std::fs::rename(&new, &file))
        }
        None => std::fs::remove_file(&file).or_else(|err| if err.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(err) }),
    };
    if let Err(err) = &done {
        crate::warn(&format!("{}: {err}", file.display()));
    }
    done.is_ok()
}
