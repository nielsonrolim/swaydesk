//! Os avisos do login (`setup::notices_dir`): o setup roda antes do Sway, sem servidor de notificações, e só grava cada
//! aviso num arquivo. O `notices`, que o setup deixa rodando sozinho, espera o servidor subir (até `WAIT`), mostra
//! cada aviso uma vez e o apaga. Sem servidor, os avisos ficam para o próximo login. Nada aqui atrasa o login.
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const NOTIFICATIONS: &str = "org.freedesktop.Notifications";
/// O servidor de notificações sobe depois do Sway e do ambiente da sessão
const WAIT: Duration = Duration::from_secs(120);

/// Os avisos que esperam, em ordem.
pub fn pending(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|entries| entries.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect())
        .unwrap_or_default();
    files.sort();
    files
}

/// (título, texto) de um aviso: a primeira linha e o resto.
pub fn parse(text: &str) -> Option<(String, String)> {
    let (summary, body) = text.split_once('\n')?;
    let summary = summary.trim();
    (!summary.is_empty()).then(|| (summary.to_string(), body.trim_end().to_string()))
}

/// Os argumentos do `busctl --user call` do Notify: sem expirar (0), porque o aviso só vem uma vez.
pub fn notify_args(summary: &str, body: &str) -> Vec<String> {
    [
        "--user", "call", NOTIFICATIONS, "/org/freedesktop/Notifications", NOTIFICATIONS, "Notify", "susssasa{sv}i",
        "Swaydesk", "0", "dialog-information", summary, body, "0", "0", "0",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

fn busctl(args: &[String]) -> bool {
    Command::new("timeout")
        .args(["-k", "1", "10", "busctl"])
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Mostra os avisos de `dir`: espera o servidor, manda cada um e o apaga.
pub fn run(dir: &Path) {
    let files = pending(dir);
    if files.is_empty() {
        return;
    }
    let start = Instant::now();
    let status = vec!["--user".to_string(), "status".to_string(), NOTIFICATIONS.to_string()];
    while !busctl(&status) {
        if start.elapsed() > WAIT {
            eprintln!("swaydesk-desktop-config: no notification server: the notices wait for the next login");
            return;
        }
        std::thread::sleep(Duration::from_secs(2));
    }
    for file in files {
        let Some((summary, body)) = std::fs::read_to_string(&file).ok().as_deref().and_then(parse) else {
            let _ = std::fs::remove_file(&file);
            continue;
        };
        if busctl(&notify_args(&summary, &body)) {
            let _ = std::fs::remove_file(&file);
        } else {
            eprintln!("swaydesk-desktop-config: the notification server did not take {}", file.display());
        }
    }
}

/// Deixa o `notices` rodando por conta própria, fora do grupo do setup (o `timeout` do sway-session não o leva).
pub fn spawn_if_pending(dir: &Path) {
    if pending(dir).is_empty() {
        return;
    }
    let Ok(me) = std::env::current_exe() else { return };
    let spawned = {
        use std::os::unix::process::CommandExt;
        Command::new(me)
            .arg("notices")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
    };
    if let Err(err) = spawned {
        eprintln!("swaydesk-desktop-config: notices: {err}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notice_is_a_title_line_and_a_body() {
        assert_eq!(parse("Title\nline 1\nline 2\n"), Some(("Title".into(), "line 1\nline 2".into())));
        assert_eq!(parse("  \nbody\n"), None);
        assert_eq!(parse("only a title"), None);
    }

    #[test]
    fn the_notify_call_never_expires() {
        let args = notify_args("T", "B");
        assert_eq!(&args[..7], ["--user", "call", NOTIFICATIONS, "/org/freedesktop/Notifications", NOTIFICATIONS, "Notify", "susssasa{sv}i"]);
        assert_eq!(&args[7..], ["Swaydesk", "0", "dialog-information", "T", "B", "0", "0", "0"]);
    }

    #[test]
    fn the_pending_notices_are_the_files_in_order() {
        let dir = std::env::temp_dir().join(format!("swaydesk-notices-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(pending(&dir).is_empty());
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("b"), "B\n").unwrap();
        std::fs::write(dir.join("a"), "A\n").unwrap();
        assert_eq!(pending(&dir), vec![dir.join("a"), dir.join("b")]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
