//! Uma gravação no config.d que cai entre gravar o temporário e trocar o nome. O teste se chama de novo num processo à
//! parte, com o `rename` deste binário (que vence o da libc) no lugar de cair: exato, sem depender do tempo.
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use swaydesk_common::sway_conf;

const DIE: &str = "SWAY_CONF_TEST_DIE";
const FILE: &str = "SWAY_CONF_TEST_FILE";

#[no_mangle]
extern "C" fn rename(old: *const libc::c_char, new: *const libc::c_char) -> libc::c_int {
    // SAFETY: os argumentos são os do rename, repassados
    unsafe {
        if std::env::var_os(DIE).is_some() {
            libc::kill(libc::getpid(), libc::SIGKILL);
        }
        libc::renameat(libc::AT_FDCWD, old, libc::AT_FDCWD, new)
    }
}

/// Não é um teste: a gravação que os outros pedem num processo à parte.
#[test]
fn child_save() {
    if let Some(file) = std::env::var_os(FILE) {
        sway_conf::save(Path::new(&file), &"input type:keyboard repeat_delay 600\n".repeat(100)).unwrap();
    }
}

fn child(file: &Path) -> Command {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command.args(["--exact", "child_save"]).env(FILE, file).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    command
}

struct Folder(PathBuf);
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn folder(tag: &str) -> (Folder, PathBuf) {
    let dir = std::env::temp_dir().join(format!("sway-conf-crash-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let file = dir.join("sway/config.d/80-input.conf");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "input type:keyboard repeat_delay 450\n").unwrap();
    (Folder(dir), file)
}

fn names(file: &Path) -> Vec<String> {
    let mut names: Vec<String> =
        std::fs::read_dir(file.parent().unwrap()).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

#[test]
fn a_killed_save_leaves_only_a_hidden_file_and_the_next_one_clears_it() {
    let (_dir, file) = folder("killed");
    let mut process = child(&file).env(DIE, "1").spawn().unwrap();
    let pid = process.id();
    assert_eq!(process.wait().unwrap().signal(), Some(libc::SIGKILL));
    // O glob do Sway (o * não pega o ponto) só vê o arquivo certo
    assert_eq!(names(&file), [format!(".80-input.conf.{pid}.tmp"), "80-input.conf".to_string()]);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "input type:keyboard repeat_delay 450\n");
    sway_conf::save(&file, "new\n").unwrap();
    assert_eq!(names(&file), ["80-input.conf"]);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "new\n");
}

#[test]
fn a_full_disk_keeps_the_file_and_leaves_nothing() {
    use std::os::unix::process::CommandExt;
    let (_dir, file) = folder("full");
    let mut command = child(&file);
    // Um limite de tamanho no lugar do disco cheio: a escrita falha no meio, com um erro
    // SAFETY: só chamadas seguras entre o fork e o exec
    unsafe {
        command.pre_exec(|| {
            libc::signal(libc::SIGXFSZ, libc::SIG_IGN);
            let limit = libc::rlimit { rlim_cur: 100, rlim_max: 100 };
            if libc::setrlimit(libc::RLIMIT_FSIZE, &limit) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    assert!(!command.status().unwrap().success());
    assert_eq!(names(&file), ["80-input.conf"]);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "input type:keyboard repeat_delay 450\n");
}

#[test]
fn a_new_file_follows_the_umask_and_a_link_is_replaced_not_followed() {
    use std::os::unix::fs::PermissionsExt;
    let (dir, file) = folder("mode");
    let target = dir.0.join("elsewhere.conf");
    std::fs::rename(&file, &target).unwrap();
    std::os::unix::fs::symlink(&target, &file).unwrap();
    let probe = dir.0.join("probe");
    std::fs::write(&probe, "").unwrap();
    assert!(child(&file).status().unwrap().success());
    assert!(!file.is_symlink());
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "input type:keyboard repeat_delay 450\n");
    let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&file), mode(&probe));
}

#[test]
fn two_programs_saving_at_once_do_not_disturb_each_other() {
    let (_dir, file) = folder("two");
    for _ in 0..20 {
        let mut all: Vec<_> = (0..4).map(|_| child(&file).spawn().unwrap()).collect();
        assert!(all.iter_mut().all(|p| p.wait().unwrap().success()));
    }
    assert_eq!(names(&file), ["80-input.conf"]);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "input type:keyboard repeat_delay 600\n".repeat(100));
}
