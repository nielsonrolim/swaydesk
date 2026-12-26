//! A tela bloqueada, para as janelas que ficam com o teclado: nenhuma pode tê-lo, nem agir, por baixo do bloqueio.
use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

/// Os bloqueios que o sway-lock sobe e os outros usuais, pelo nome do processo (o kernel guarda 15 letras dele)
pub const LOCKERS: [&str; 6] = ["swaydesk-lock", "sway-lock-gtk", "swaylock", "gtklock", "hyprlock", "waylock"];

/// Se há um bloqueio de tela desta sessão no ar. Sem conseguir saber, sim: quem pergunta não age. Lê só o nome de cada
/// processo; chame num evento (o foco que muda, uma ação), não num laço curto.
pub fn locked() -> bool {
    // SAFETY: getuid não falha nem mexe na memória
    let uid = unsafe { libc::getuid() };
    let var = |name: &str| std::env::var_os(name);
    any_locker(Path::new("/proc"), uid, socket(var("WAYLAND_DISPLAY").as_deref(), var("XDG_RUNTIME_DIR").as_deref()).as_deref())
}

/// Como o locked(), mas também com um bloqueio de outra sessão deste usuário
pub fn locked_anywhere() -> bool {
    // SAFETY: getuid não falha nem mexe na memória
    any_locker(Path::new("/proc"), unsafe { libc::getuid() }, None)
}

fn any_locker(proc: &Path, uid: u32, session: Option<&Path>) -> bool {
    // O próprio processo está sempre lá: sem achar nenhum, o /proc não diz nada
    let Ok(entries) = fs::read_dir(proc) else { return true };
    let mut seen = false;
    for entry in entries {
        let Ok(entry) = entry else { return true };
        if !entry.file_name().as_encoded_bytes().iter().all(u8::is_ascii_digit) {
            continue;
        }
        // Um processo que saiu no meio não conta
        let Ok(name) = fs::read(entry.path().join("comm")) else { continue };
        seen = true;
        let name = name.trim_ascii_end();
        let supervisor = name == b"bash";
        if !supervisor && !LOCKERS.iter().any(|l| l.as_bytes() == name) {
            continue;
        }
        // Sem a linha de comando (um bloqueio que não se deixa inspecionar), vale o nome
        let cmdline = fs::read(entry.path().join("cmdline")).unwrap_or_default();
        if if supervisor { !supervises(&cmdline) } else { helper(&cmdline) } {
            continue;
        }
        // O de outra sessão deste usuário (outro tty) não é o desta. Sem saber de qual é, vale
        if let (Some(mine), Some(its)) = (session, fs::read(entry.path().join("environ")).ok().and_then(|e| session_of(&e))) {
            if other_socket(mine, &its, &entry.path().join("root")) {
                continue;
            }
        }
        match fs::read_to_string(entry.path().join("status")) {
            Ok(status) => {
                if holds(&status, uid) {
                    return true;
                }
            }
            Err(err) if matches!(err.kind(), std::io::ErrorKind::NotFound) || err.raw_os_error() == Some(libc::ESRCH) => {}
            Err(_) => return true,
        }
    }
    !seen
}

/// O socket do Wayland, que diz a sessão: o WAYLAND_DISPLAY é um nome no XDG_RUNTIME_DIR ou um caminho inteiro
fn socket(display: Option<&OsStr>, runtime: Option<&OsStr>) -> Option<PathBuf> {
    let display = display.filter(|d| !d.is_empty())?;
    let path = Path::new(runtime.unwrap_or_default()).join(display);
    path.is_absolute().then_some(path)
}

/// Dois sockets mesmo, e não dois caminhos do mesmo (um link). O caminho do outro vale na raiz dele (/proc/PID/root): a de
/// um contêiner não é a nossa. Um que não se acha é uma dúvida
fn other_socket(mine: &Path, its: &Path, root: &Path) -> bool {
    let its = match root.read_link() {
        Ok(_) => root.join(its.strip_prefix("/").unwrap_or(its)),
        Err(_) => its.to_path_buf(),
    };
    let file = |path: &Path| fs::metadata(path).ok().map(|m| (m.dev(), m.ino()));
    matches!((file(mine), file(&its)), (Some(mine), Some(its)) if mine != its)
}

/// O socket no /proc/PID/environ
fn session_of(environ: &[u8]) -> Option<PathBuf> {
    let var = |name: &[u8]| environ.split(|b| *b == 0).find_map(|v| v.strip_prefix(name)).map(OsStr::from_bytes);
    socket(var(b"WAYLAND_DISPLAY="), var(b"XDG_RUNTIME_DIR="))
}

fn base(arg: &[u8]) -> &[u8] {
    arg.rsplit(|b| *b == b'/').next().unwrap_or_default()
}

/// O supervisor (sway-lock-watch, um script do env bash) vive enquanto a tela está bloqueada; quando um bloqueio cai, vira o
/// sway-lock que põe outro no lugar
fn supervises(cmdline: &[u8]) -> bool {
    cmdline.split(|b| *b == 0).nth(1).is_some_and(|arg| [&b"sway-lock-watch"[..], b"sway-lock"].contains(&base(arg)))
}

/// O programa do bloqueio sem bloquear: o desfoque do papel de parede (segundos, a cada troca da imagem) e o --check
fn helper(cmdline: &[u8]) -> bool {
    let mut args = cmdline.split(|b| *b == 0);
    args.next().is_some_and(|program| base(program) == b"sway-lock-blur") || args.any(|arg| arg == b"--blur" || arg == b"--check")
}

/// O /proc/PID/status de um bloqueio deste usuário, vivo. O dono vem dele, e não da pasta: a de um processo que não se
/// deixa inspecionar é do root. Um zumbi não bloqueia nada (o swaylock deixa o ajudante assim)
fn holds(status: &str, uid: u32) -> bool {
    let field = |name: &str| status.lines().find_map(|l| l.strip_prefix(name)).and_then(|v| v.split_whitespace().next());
    let dead = field("State:").is_some_and(|s| matches!(s, "Z" | "X"));
    let other = field("Uid:").and_then(|u| u.parse::<u32>().ok()).is_some_and(|u| u != uid);
    !dead && !other
}

#[cfg(test)]
mod tests {
    use super::*;

    fn process(proc: &Path, pid: &str, name: &str, state: &str, uid: u32) {
        let dir = proc.join(pid);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("comm"), format!("{name}\n")).unwrap();
        fs::write(dir.join("status"), format!("Name:\t{name}\nState:\t{state} (x)\nUid:\t{uid}\t{uid}\t{uid}\t{uid}\n")).unwrap();
    }

    #[test]
    fn only_a_live_locker_of_this_user_counts() {
        let proc = std::env::temp_dir().join(format!("swaydesk-lockers-{}", std::process::id()));
        let _ = fs::remove_dir_all(&proc);
        assert!(any_locker(&proc, 1000, Some(Path::new("/run/user/1000/wayland-1"))), "no /proc: unknown");
        fs::create_dir_all(proc.join("sys")).unwrap();
        assert!(any_locker(&proc, 1000, Some(Path::new("/run/user/1000/wayland-1"))), "an empty /proc: unknown");
        process(&proc, "10", "sway", "S", 1000);
        process(&proc, "11", "swaylock", "Z", 1000);
        process(&proc, "12", "swaylock", "S", 1001);
        process(&proc, "13", "swaylock-helper", "S", 1000);
        assert!(!any_locker(&proc, 1000, Some(Path::new("/run/user/1000/wayland-1"))));
        for (i, name) in LOCKERS.iter().enumerate() {
            let pid = format!("{}", 100 + i);
            process(&proc, &pid, name, "S", 1000);
            assert!(any_locker(&proc, 1000, Some(Path::new("/run/user/1000/wayland-1"))), "{name}");
            fs::remove_dir_all(proc.join(pid)).unwrap();
        }
        process(&proc, "14", "gtklock", "S", 1000);
        fs::remove_file(proc.join("14/status")).unwrap();
        assert!(!any_locker(&proc, 1000, Some(Path::new("/run/user/1000/wayland-1"))), "gone in the middle");
        fs::write(proc.join("14/status"), "").unwrap();
        assert!(any_locker(&proc, 1000, Some(Path::new("/run/user/1000/wayland-1"))), "a locker nothing else is known about");
        fs::remove_dir_all(proc.join("14")).unwrap();
        // O supervisor segura entre um bloqueio e outro; o programa do bloqueio num trabalho à parte, não
        let run = |pid: &str, name: &str, cmdline: &str| {
            process(&proc, pid, name, "S", 1000);
            fs::write(proc.join(pid).join("cmdline"), cmdline).unwrap();
            let locked = any_locker(&proc, 1000, Some(Path::new("/run/user/1000/wayland-1")));
            fs::remove_dir_all(proc.join(pid)).unwrap();
            locked
        };
        assert!(run("15", "bash", "bash\0/usr/libexec/swaydesk/sway-lock-watch\0/usr/bin/swaydesk-lock\0"));
        assert!(run("15", "bash", "bash\0/home/a/.local/bin/sway-lock\0"));
        assert!(!run("15", "bash", "bash\0"));
        assert!(!run("15", "bash", "bash\0-c\0echo sway-lock-watch\0"));
        assert!(run("15", "swaydesk-lock", "/usr/bin/swaydesk-lock\0--notify-fd\05\0"));
        assert!(!run("15", "swaydesk-lock", "/usr/bin/swaydesk-lock\0--blur\0"));
        assert!(!run("15", "swaydesk-lock", "/usr/bin/swaydesk-lock\0--check\0"));
        assert!(!run("15", "swaydesk-lock", "/home/a/.local/bin/sway-lock-blur\0"));
        assert!(!run("15", "swaydesk-lock", "/usr/local/bin/sway-lock-blur\0"));
        assert!(!run("15", "swaydesk-lock", "swaydesk-lock\0--blur\0a\0b\0"));
        assert!(run("15", "swaydesk-lock", "swaydesk-lock\0--image\0a\0"));
        // O bloqueio de outra sessão deste usuário (outro tty) não é o desta; sem saber de qual é, vale
        let run = proc.join("run");
        fs::create_dir_all(run.join("other")).unwrap();
        for socket in ["wayland-1", "wayland-2", "other/wayland-1"] {
            fs::write(run.join(socket), "").unwrap();
        }
        std::os::unix::fs::symlink(&run, proc.join("link")).unwrap();
        let (run, link) = (run.to_str().unwrap(), proc.join("link"));
        let socket = format!("{run}/wayland-1");
        let of = |environ: String, mine: Option<&str>| {
            process(&proc, "16", "swaylock", "S", 1000);
            fs::write(proc.join("16/environ"), environ).unwrap();
            any_locker(&proc, 1000, mine.map(Path::new))
        };
        let mine = Some(socket.as_str());
        assert!(of(format!("A=b\0WAYLAND_DISPLAY=wayland-1\0XDG_RUNTIME_DIR={run}\0"), mine));
        assert!(of(format!("WAYLAND_DISPLAY={socket}\0"), mine));
        assert!(of(format!("WAYLAND_DISPLAY=wayland-1\0XDG_RUNTIME_DIR={}\0", link.display()), mine), "the same socket");
        assert!(!of(format!("WAYLAND_DISPLAY=wayland-2\0XDG_RUNTIME_DIR={run}\0"), mine));
        assert!(!of(format!("WAYLAND_DISPLAY=wayland-1\0XDG_RUNTIME_DIR={run}/other\0"), mine));
        assert!(of(format!("WAYLAND_DISPLAY=wayland-2\0XDG_RUNTIME_DIR={run}\0"), None));
        assert!(of(format!("WAYLAND_DISPLAY=wayland-9\0XDG_RUNTIME_DIR={run}\0"), mine), "not found: unknown");
        assert!(of("WAYLAND_DISPLAY=wayland-2\0".into(), mine));
        // Num contêiner, o caminho é o da raiz dele: outro socket, mesmo com o nome do nosso
        let inside = |environ: String| {
            let root = proc.join("16/root");
            fs::create_dir_all(proc.join("16")).unwrap();
            let _ = fs::remove_file(&root);
            std::os::unix::fs::symlink(proc.join("container"), &root).unwrap();
            of(environ, mine)
        };
        for dir in ["tmp/xdg", &run[1..]] {
            fs::create_dir_all(proc.join("container").join(dir)).unwrap();
            fs::write(proc.join("container").join(dir).join("wayland-1"), "").unwrap();
        }
        assert!(!inside("WAYLAND_DISPLAY=wayland-1\0XDG_RUNTIME_DIR=/tmp/xdg\0".into()));
        assert!(!inside(format!("WAYLAND_DISPLAY=wayland-1\0XDG_RUNTIME_DIR={run}\0")));
        assert!(inside("WAYLAND_DISPLAY=wayland-9\0XDG_RUNTIME_DIR=/tmp/xdg\0".into()), "not found: unknown");
        fs::remove_file(proc.join("16/root")).unwrap();
        assert!(of(format!("WAYLAND_DISPLAY=\0XDG_RUNTIME_DIR={run}\0"), mine));
        assert!(of(String::new(), mine));
        fs::remove_dir_all(&proc).unwrap();
    }

    #[test]
    fn the_lockers_are_the_ones_sway_super_looks_for() {
        let sway_super = include_str!("../../../home/.local/bin/sway-super");
        assert!(sway_super.contains(&format!("-x '{}'", LOCKERS.join("|"))));
        assert!(LOCKERS.iter().all(|name| name.len() <= 15));
    }
}
