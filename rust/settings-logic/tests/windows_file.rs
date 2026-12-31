//! A gravação do 40-sway-tweaks.conf: a trava dividida com o Sway Tweaks, a conferência e a troca.
use std::collections::HashMap;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use swaydesk_settings_logic::windows::Key;
use swaydesk_settings_logic::windows_file::{change, checks, sway_check, Error, Place, CHECK_LIMIT};

struct Tmp(PathBuf);

impl Tmp {
    fn new(tag: &str) -> Tmp {
        let dir = std::env::temp_dir().join(format!("windows-file-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Tmp(dir)
    }

    fn place(&self) -> Place {
        Place {
            file: self.0.join("sway/config.d/40-sway-tweaks.conf"),
            lock: self.0.join("sway-tweaks.lock"),
            wait: Duration::from_millis(200),
        }
    }

    fn names(&self) -> Vec<String> {
        let read = std::fs::read_dir(self.0.join("sway/config.d")).unwrap();
        read.map(|e| e.unwrap().file_name().into_string().unwrap()).collect()
    }

    /// Um "sway" que é um script.
    fn program(&self, body: &str) -> PathBuf {
        let path = self.0.join("sway-fake");
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn none() -> HashMap<String, String> {
    HashMap::new()
}

fn fine(_: &Path) -> Result<(), String> {
    Ok(())
}

fn read(place: &Place) -> String {
    std::fs::read_to_string(&place.file).unwrap()
}

#[test]
fn a_change_creates_the_file_and_leaves_nothing_else() {
    let tmp = Tmp::new("new");
    let place = tmp.place();
    change(&place, Key::GapsInner, None, fine).unwrap();
    assert!(!place.file.exists(), "nothing to restore: no file");
    change(&place, Key::GapsInner, Some("8"), fine).unwrap();
    change(&place, Key::GapsOuter, Some("0"), fine).unwrap();
    assert!(read(&place).ends_with("\ngaps inner 8\ngaps outer 0\n"));
    assert_eq!(tmp.names(), ["40-sway-tweaks.conf"]);
}

#[test]
fn the_check_sees_the_new_text_under_a_name_sway_does_not_read() {
    let tmp = Tmp::new("check");
    let place = tmp.place();
    change(&place, Key::GapsInner, Some("8"), |new| {
        assert!(new.file_name().unwrap().to_str().unwrap().starts_with('.'));
        assert_eq!(new.parent(), place.file.parent());
        assert!(std::fs::read_to_string(new).unwrap().ends_with("gaps inner 8\n"));
        assert!(!place.file.exists(), "not replaced yet");
        Ok(())
    })
    .unwrap();
}

#[test]
fn a_text_sway_refuses_is_not_written() {
    let tmp = Tmp::new("refused");
    let place = tmp.place();
    change(&place, Key::GapsInner, Some("8"), fine).unwrap();
    let before = read(&place);
    let got = change(&place, Key::GapsInner, Some("9"), |_| Err("line 3: no".into()));
    assert!(matches!(got, Err(Error::Sway(text)) if text == "line 3: no"));
    assert!(matches!(change(&place, Key::GapsInner, Some("x"), fine), Err(Error::Refused(_))));
    assert_eq!((read(&place), tmp.names().len()), (before, 1));
}

#[test]
fn a_file_that_is_not_text_is_left_alone() {
    let tmp = Tmp::new("bytes");
    let place = tmp.place();
    std::fs::create_dir_all(place.file.parent().unwrap()).unwrap();
    std::fs::write(&place.file, b"# \xff\ngaps inner 5\n").unwrap();
    assert!(matches!(change(&place, Key::GapsInner, Some("8"), fine), Err(Error::Io(_))));
    assert_eq!(std::fs::read(&place.file).unwrap(), b"# \xff\ngaps inner 5\n");
}

#[test]
fn a_read_only_file_is_left_alone() {
    let tmp = Tmp::new("read-only");
    let place = tmp.place();
    std::fs::create_dir_all(place.file.parent().unwrap()).unwrap();
    std::fs::write(&place.file, "gaps inner 8\n").unwrap();
    std::fs::set_permissions(&place.file, std::fs::Permissions::from_mode(0o444)).unwrap();
    let result = change(&place, Key::GapsInner, Some("9"), fine);
    assert!(matches!(result, Err(Error::Io(err)) if err.kind() == std::io::ErrorKind::PermissionDenied));
    assert_eq!(read(&place), "gaps inner 8\n");
    assert_eq!(tmp.names().len(), 1, "{:?}", tmp.names());
}

#[test]
fn a_link_to_the_file_is_written_through() {
    let tmp = Tmp::new("links");
    let place = tmp.place();
    let repo = tmp.0.join("repo");
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    std::fs::create_dir_all(place.file.parent().unwrap()).unwrap();
    // Um link que a pessoa pôs no próprio arquivo é uma escolha dela, também para dentro de um repositório
    std::fs::write(repo.join("mine.conf"), "gaps inner 5\n").unwrap();
    std::fs::set_permissions(repo.join("mine.conf"), std::fs::Permissions::from_mode(0o600)).unwrap();
    symlink(repo.join("mine.conf"), &place.file).unwrap();
    change(&place, Key::GapsInner, Some("8"), fine).unwrap();
    assert_eq!(std::fs::read_to_string(repo.join("mine.conf")).unwrap(), "gaps inner 8\n");
    assert!(std::fs::symlink_metadata(&place.file).unwrap().is_symlink());
    let mode = std::fs::metadata(repo.join("mine.conf")).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600, "the file keeps its permissions");
}

#[test]
fn a_folder_linked_into_a_git_tree_is_refused() {
    // O config.d, ou o sway inteiro, ligado a um repositório (os dotfiles): o arquivo gerado iria parar dentro dele
    for linked in ["sway/config.d", "sway"] {
        let tmp = Tmp::new(&format!("git-{}", linked.len()));
        let place = tmp.place();
        let repo = tmp.0.join("repo");
        std::fs::create_dir_all(repo.join("config.d")).unwrap();
        let target = if linked == "sway" { repo.clone() } else { repo.join("config.d") };
        std::fs::create_dir_all(tmp.0.join(linked).parent().unwrap()).unwrap();
        symlink(target, tmp.0.join(linked)).unwrap();
        // Ligada a uma pasta comum, grava
        change(&place, Key::GapsInner, Some("5"), fine).unwrap();
        std::fs::create_dir(repo.join(".git")).unwrap();
        let got = change(&place, Key::GapsInner, Some("8"), fine);
        assert!(matches!(&got, Err(Error::Io(error)) if error.to_string().contains("git tree")), "{linked}: {got:?}");
        assert!(read(&place).ends_with("gaps inner 5\n"));
        assert_eq!(tmp.names(), ["40-sway-tweaks.conf"], "{linked}");
    }
}

#[test]
fn a_change_waits_for_the_other_app_and_then_gives_up() {
    let tmp = Tmp::new("lock");
    let mut place = tmp.place();
    let held = std::fs::File::create(&place.lock).unwrap();
    assert_eq!(unsafe { libc::flock(held.as_raw_fd(), libc::LOCK_EX) }, 0);
    assert!(matches!(change(&place, Key::GapsInner, Some("8"), fine), Err(Error::Busy)));
    assert!(!place.file.exists());
    // Solta no meio da espera: a mudança parte do que o outro app gravou
    place.wait = Duration::from_secs(20);
    let file = place.file.clone();
    let other = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(150));
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "smart_gaps on\n").unwrap();
        drop(held);
    });
    change(&place, Key::GapsInner, Some("8"), fine).unwrap();
    other.join().unwrap();
    assert_eq!(read(&place), "smart_gaps on\ngaps inner 8\n");
}

#[test]
fn changes_at_the_same_time_are_all_kept() {
    let tmp = Tmp::new("race");
    let mut place = tmp.place();
    place.wait = Duration::from_secs(20);
    std::thread::scope(|scope| {
        for (key, value) in [(Key::GapsInner, "1"), (Key::GapsOuter, "2"), (Key::SmartGaps, "on"), (Key::Opacity, "90")] {
            let place = &place;
            scope.spawn(move || change(place, key, Some(value), fine).unwrap());
        }
    });
    let text = read(&place);
    for line in ["gaps inner 1\n", "gaps outer 2\n", "smart_gaps on\n", "for_window [all] opacity 0.90\n"] {
        assert!(text.contains(line), "{line}{text}");
    }
}

#[test]
fn the_check_runs_sway_away_from_the_session() {
    let tmp = Tmp::new("sway");
    let seen = tmp.0.join("seen");
    let sway = tmp.program(&format!(
        "echo \"$1 $2 $3|$WLR_BACKENDS|${{SWAYSOCK-none}}|${{WAYLAND_DISPLAY-none}}|$XDG_RUNTIME_DIR\" > {}; touch \"$XDG_RUNTIME_DIR/wayland-1\"",
        seen.display()
    ));
    sway_check(&sway, &tmp.0, Duration::from_secs(20), Path::new("/x/new.conf"), &none()).unwrap();
    let seen = std::fs::read_to_string(seen).unwrap();
    let runtime = seen.trim().rsplit('|').next().unwrap();
    assert!(seen.starts_with("-C -c /x/new.conf|headless|none|none|"), "{seen}");
    assert_ne!(Path::new(runtime), tmp.0, "a folder of its own");
    assert!(!Path::new(runtime).exists(), "and removed after it");
}

#[test]
fn a_check_that_fails_gives_the_words_of_sway() {
    let tmp = Tmp::new("sway-no");
    let sway = tmp.program("echo 'Error on line 3' >&2; exit 1");
    assert_eq!(sway_check(&sway, &tmp.0, Duration::from_secs(20), Path::new("/x"), &none()), Err("Error on line 3".into()));
    // O log do Sway: a hora, o nível e o lugar no código dele não dizem nada à pessoa
    let sway = tmp.program(
        "echo \"00:00:00.004 [ERROR] [sway/config.c:830] Error on line 4 'x [y] 1': Unknown (/c/.40-sway-tweaks.conf.new)\" >&2
         echo '00:00:00.004 [ERROR] [sway/config.c:440] Error(s) loading config!' >&2; exit 1",
    );
    let said = "Error on line 4 'x [y] 1': Unknown (/c/.40-sway-tweaks.conf.new)\nError(s) loading config!";
    assert_eq!(sway_check(&sway, &tmp.0, Duration::from_secs(20), Path::new("/x"), &none()), Err(said.into()));
    assert!(sway_check(Path::new("/nowhere/sway"), &tmp.0, Duration::from_secs(20), Path::new("/x"), &none()).is_err());
}

#[test]
fn a_check_that_never_ends_is_stopped() {
    let tmp = Tmp::new("sway-slow");
    let sway = tmp.program("exec sleep 60");
    let start = Instant::now();
    assert!(sway_check(&sway, &tmp.0, Duration::from_millis(200), Path::new("/x"), &none()).is_err());
    assert!(start.elapsed() < Duration::from_secs(30));
    assert_eq!(std::fs::read_dir(&tmp.0).unwrap().count(), 1, "only the fake is left");
}

#[test]
fn the_check_knows_the_variables_of_the_main_config() {
    let tmp = Tmp::new("sway-vars");
    let seen = tmp.0.join("seen");
    // O "sway" copia o que lê, e reclama da linha 5 dele, a 2 do arquivo da pessoa
    let sway = tmp.program(&format!(
        "cat \"$3\" > {}; echo \"00:00:00.004 [ERROR] [sway/config.c:830] Error on line 5 'x': no ($3)\" >&2; exit 1",
        seen.display()
    ));
    let config = tmp.0.join(".40.conf.new");
    std::fs::write(&config, "# mine\nbindsym $mod+b border toggle\nx $name\n").unwrap();
    let vars = [("$mod", "Mod4"), ("$name", "\"a  b\""), ("$other", "1"), ("$na", "\"\""), ("$n", ""), ("$x", "y")];
    let vars = vars.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect();
    let got = sway_check(&sway, &tmp.0, Duration::from_secs(20), &config, &vars);
    assert_eq!(got, Err(format!("Error on line 2 'x': no ({})", config.display())));
    let text = std::fs::read_to_string(&seen).unwrap();
    assert_eq!(text, "set $mod Mod4\nset $na \"\"\nset $name \"a  b\"\n# mine\nbindsym $mod+b border toggle\nx $name\n");
    let mut left: Vec<_> = std::fs::read_dir(&tmp.0).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    left.sort();
    assert_eq!(left, [".40.conf.new", "seen", "sway-fake"]);
}

#[test]
fn an_error_the_file_already_had_does_not_stop_a_change() {
    let tmp = Tmp::new("old-error");
    let place = tmp.place();
    std::fs::create_dir_all(place.file.parent().unwrap()).unwrap();
    let before = "corner_radius 5\ngaps inner 5\n";
    std::fs::write(&place.file, before).unwrap();
    // Um Sway que não conhece o corner_radius (do SwayFX) nem aceita um espaçamento de 9
    let check = |new: &Path| {
        let text = std::fs::read_to_string(new).unwrap();
        let bad = text.lines().enumerate().filter(|(_, l)| l.starts_with("corner_radius") || l.ends_with(" 9"));
        let mut said: Vec<String> = bad.map(|(i, l)| format!("Error on line {} '{l}': no ({})", i + 1, new.display())).collect();
        said.push("Error(s) loading config!".into());
        if said.len() == 1 { Ok(()) } else { Err(said.join("\n")) }
    };
    change(&place, Key::GapsOuter, Some("8"), check).unwrap();
    assert_eq!(read(&place), format!("{before}gaps outer 8\n"));
    let got = change(&place, Key::GapsOuter, Some("9"), check);
    assert!(matches!(got, Err(Error::Sway(text)) if text.contains("line 3") && !text.contains("corner_radius")));
    // Uma falha que não é de uma linha (o Sway não respondeu) nunca passa
    assert!(matches!(change(&place, Key::GapsOuter, Some("7"), |_| Err("sway: the check took too long".into())), Err(Error::Sway(_))));
    assert_eq!((read(&place), tmp.names().len()), (format!("{before}gaps outer 8\n"), 1));
}

#[test]
fn a_second_check_that_did_not_finish_does_not_blame_a_line() {
    let tmp = Tmp::new("second-check");
    let place = tmp.place();
    std::fs::create_dir_all(place.file.parent().unwrap()).unwrap();
    let before = "corner_radius 5\n";
    std::fs::write(&place.file, before).unwrap();
    // O texto novo tem o erro que o arquivo já tinha; o tempo acaba na conferência do antigo
    let check = |new: &Path| match std::fs::read_to_string(new).unwrap() == before {
        true => Err("sway: the check took too long".into()),
        false => Err("Error on line 1 'corner_radius 5': no".into()),
    };
    let got = change(&place, Key::GapsOuter, Some("8"), check);
    assert!(matches!(&got, Err(Error::Sway(text)) if text == "sway: the check took too long"), "{got:?}");
    assert_eq!(read(&place), before);
}

#[test]
fn the_checks_of_a_change_share_one_limit() {
    let seen = std::cell::RefCell::new(Vec::new());
    let check = checks(|_, left| {
        seen.borrow_mut().push(left);
        std::thread::sleep(Duration::from_millis(50));
        Ok(())
    });
    check(Path::new("/x")).unwrap();
    check(Path::new("/x")).unwrap();
    let seen = seen.borrow();
    assert_eq!(seen[0], CHECK_LIMIT);
    assert!(seen[1] <= CHECK_LIMIT - Duration::from_millis(50), "{seen:?}");
}
