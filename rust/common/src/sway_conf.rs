//! Os arquivos que os apps gravam no `~/.config/sway/config.d` (o 90-displays.conf das Telas, o 80-input.conf
//! dos painéis Teclado e Mouse e touchpad): onde ficam e como se gravam. O Sway os lê no login, antes do
//! 99-local.conf, que é do usuário e vale mais.
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// O arquivo do usuário no `config.d`, lido por último: o que ele diz vence o que os apps gravam.
pub const USER_FILE: &str = "99-local.conf";

/// O arquivo `name` no `config.d` do Sway: `$XDG_CONFIG_HOME/sway/config.d` (só um caminho absoluto), senão o
/// `~/.config/sway/config.d`.
pub fn config_d_file(name: &str) -> PathBuf {
    config_d_file_from(std::env::var_os("XDG_CONFIG_HOME").as_deref(), std::env::var_os("HOME").as_deref(), name)
}

/// O [`config_d_file`] com o ambiente à escolha (os testes).
pub fn config_d_file_from(xdg: Option<&OsStr>, home: Option<&OsStr>, name: &str) -> PathBuf {
    let base = xdg
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| PathBuf::from(home.unwrap_or(OsStr::new("/"))).join(".config"));
    base.join("sway").join("config.d").join(name)
}

/// O temporário de uma gravação, ao lado do arquivo (o rename troca de uma vez). O ponto no começo o tira do
/// `include ~/.config/sway/config.d/*`: o glob do Sway não vê os ocultos, e a sobra de uma gravação interrompida não
/// vale nada. O temporary do desktop_config.py.
pub fn temporary(file: &Path) -> PathBuf {
    let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    file.with_file_name(format!(".{name}.{}.tmp", std::process::id()))
}

/// Os que o [`save`] grava e os do gerador (o write_file do desktop.rs e do desktop_config.py): até a 0.2.5, cada um
/// tinha o seu nome de temporário, que o Sway lia.
const SAVED: [&str; 2] = ["80-input.conf", "90-displays.conf"];
const GENERATED: [&str; 5] = ["00-accent.conf", "00-cursor.conf", "00-font.conf", "00-keys.conf", "10-effects.conf"];

/// O PID de quem gravava, se `name` é exatamente um temporário nosso: `.<arquivo>.<pid>.tmp`, ou os de até a 0.2.5,
/// `<arquivo>.<pid>.tmp` (SAVED) e `<arquivo>.tmp.<pid>` (GENERATED).
fn leftover_pid(name: &str) -> Option<i32> {
    let pid = if let Some((file, pid)) = name.strip_suffix(".tmp").and_then(|rest| rest.rsplit_once('.')) {
        let known = match file.strip_prefix('.') {
            Some(file) => SAVED.contains(&file) || GENERATED.contains(&file),
            None => SAVED.contains(&file),
        };
        known.then_some(pid)?
    } else {
        let (file, pid) = name.split_once(".tmp.")?;
        GENERATED.contains(&file).then_some(pid)?
    };
    let digits = !pid.starts_with('0') && pid.bytes().all(|b| b.is_ascii_digit());
    pid.parse().ok().filter(|_| digits)
}

/// Há quantos segundos o processo (ou a thread) começou, pelo campo 22 do /proc/<pid>/stat.
fn process_age(pid: i32) -> Option<f64> {
    // Em bytes: o nome do processo, cortado em 15, pode acabar no meio de uma letra
    let stat = std::fs::read(format!("/proc/{pid}/stat")).ok()?;
    let ticks: f64 = String::from_utf8_lossy(&stat).rsplit_once(')')?.1.split_whitespace().nth(19)?.parse().ok()?;
    let uptime: f64 = std::fs::read_to_string("/proc/uptime").ok()?.split_whitespace().next()?.parse().ok()?;
    // SAFETY: só lê uma constante do sistema
    Some(uptime - ticks / unsafe { libc::sysconf(libc::_SC_CLK_TCK) } as f64)
}

/// Quem gravava a sobra ainda roda. Um PID que já é de outro usuário (EPERM), ou de um processo mais novo que o arquivo,
/// foi reaproveitado (comum depois de reiniciar): quem grava aqui é o dono, e já rodava ao gravar. Uma data no futuro (o
/// relógio atrasado depois de reiniciar) também não é de quem grava agora.
fn writer_alive(pid: i32, file: &std::fs::Metadata) -> bool {
    // SAFETY: o sinal 0 só confere se o processo existe
    if unsafe { libc::kill(pid, 0) } != 0 {
        return false;
    }
    let age = file.modified().ok().map(|at| match at.elapsed() {
        Ok(past) => past.as_secs_f64(),
        Err(future) => -future.duration().as_secs_f64(),
    });
    match (age, process_age(pid)) {
        (Some(age), Some(running)) => (-2.0..=running + 2.0).contains(&age),
        _ => true,
    }
}

/// Apaga do `config.d` as sobras de gravações nossas que caíram no meio: só arquivos comuns, com o nome exato de um
/// temporário nosso e quem gravava já morto. O clear_leftovers do desktop_config.py.
pub fn clear_leftovers(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(leftover_pid) else { continue };
        // Sem seguir um link
        if entry.metadata().is_ok_and(|meta| meta.is_file() && !writer_alive(pid, &meta)) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Recusa um `config.d` (`dir`), um `sway` ou uma pasta de config que é link para dentro de um repositório git: nos
/// dotfiles, um `config.d` ligado ao repositório deixaria o arquivo gerado dentro dele. Um link mais acima (o `/home → /var/home` do Silverblue, uma pasta pessoal noutro
/// disco) e uma pasta pessoal que é ela mesma um repositório são do usuário: grava.
pub fn refuse_git_link(dir: &Path) -> std::io::Result<()> {
    // O config.d, o sway e a pasta de config (o ~/.config ou o XDG_CONFIG_HOME)
    for folder in dir.ancestors().take(3) {
        let linked = std::fs::symlink_metadata(folder).is_ok_and(|m| m.file_type().is_symlink());
        if !linked {
            continue;
        }
        let real = std::fs::canonicalize(folder)?;
        if real.ancestors().any(|a| a.join(".git").exists()) {
            return Err(std::io::Error::other(format!(
                "{} is a link into the git tree {}: not writing there",
                folder.display(),
                real.display()
            )));
        }
    }
    Ok(())
}

/// Grava num temporário e troca de nome, se a pasta não é um link para dentro de um repositório git
/// (`refuse_git_link`). Um arquivo só de leitura fica como está: a troca de nome o substituiria mesmo assim, com as
/// linhas que a pessoa pôs nele.
pub fn save(file: &Path, text: &str) -> std::io::Result<()> {
    let Some(dir) = file.parent() else {
        return Err(std::io::Error::other(format!("{}: no folder", file.display())));
    };
    std::fs::create_dir_all(dir)?;
    refuse_git_link(dir)?;
    if std::fs::metadata(file).is_ok_and(|meta| meta.permissions().readonly()) {
        return Err(std::io::Error::other(format!("{} is read-only: not replacing it", file.display())));
    }
    clear_leftovers(dir);
    let tmp = temporary(file);
    let result = (|| {
        let mut out = std::fs::File::create(&tmp)?;
        std::io::Write::write_all(&mut out, text.as_bytes())?;
        out.sync_all()?;
        std::fs::rename(&tmp, file)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// Uma linha de um bloco: o número dela no texto (a partir de 1) e o texto (sem o comentário, aparado).
pub type Line = (usize, String);

/// Os blocos `<keyword> <critério>` de um texto do config do Sway (`input`, `output`): o critério (sem as aspas) e
/// as linhas dele. As três formas do Sway: `<keyword> <c> {` … `}`, a chave na linha de baixo, e
/// `<keyword> <c> resto` (uma linha só).
pub fn numbered_blocks(text: &str, keyword: &str) -> Vec<(String, Vec<Line>)> {
    let prefix = format!("{keyword} ");
    let mut out = Vec::new();
    let mut opening: Option<String> = None;
    let mut inside: Option<(String, Vec<Line>)> = None;
    for (number, line) in text.lines().enumerate().map(|(i, line)| (i + 1, line)) {
        let line = line.split('#').next().unwrap_or("").trim();
        let was_opening = opening.take();
        if line.is_empty() {
            opening = was_opening;
            continue;
        }
        if let Some((criteria, lines)) = inside.as_mut() {
            if line == "}" {
                out.push((std::mem::take(criteria), std::mem::take(lines)));
                inside = None;
            } else {
                lines.push((number, line.to_string()));
            }
            continue;
        }
        if line == "{" {
            if let Some(criteria) = was_opening {
                inside = Some((criteria, Vec::new()));
            }
            continue;
        }
        let Some(rest) = line.strip_prefix(&prefix) else { continue };
        let rest = rest.trim();
        let (criteria, tail) = match rest.strip_prefix('"') {
            Some(quoted) => match quoted.split_once('"') {
                Some((c, t)) => (c, t.trim()),
                None => continue,
            },
            None => rest.split_once(char::is_whitespace).map_or((rest, ""), |(c, t)| (c, t.trim())),
        };
        let criteria = criteria.to_string();
        match tail {
            "" => opening = Some(criteria),
            "{" => inside = Some((criteria, Vec::new())),
            _ => out.push((criteria, vec![(number, tail.to_string())])),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(PathBuf);
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn temp(tag: &str) -> TempDir {
        let dir = std::env::temp_dir().join(format!("sway-conf-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }

    #[test]
    fn a_read_only_file_is_not_replaced() {
        use std::os::unix::fs::PermissionsExt;
        let dir = temp("read-only");
        let file = dir.0.join("80-input.conf");
        std::fs::write(&file, "# mine\n").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o444)).unwrap();
        let error = save(&file, "new\n").unwrap_err().to_string();
        assert!(error.contains("80-input.conf") && error.contains("read-only"), "{error}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "# mine\n");
        assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 1, "no temporary file stays");
    }

    #[test]
    fn the_file_is_in_the_sway_config_d() {
        let file = |xdg: Option<&str>, home: Option<&str>| {
            config_d_file_from(xdg.map(OsStr::new), home.map(OsStr::new), "80-input.conf")
        };
        assert_eq!(file(None, Some("/home/u")), Path::new("/home/u/.config/sway/config.d/80-input.conf"));
        assert_eq!(file(Some("/x/cfg"), Some("/home/u")), Path::new("/x/cfg/sway/config.d/80-input.conf"));
        assert_eq!(file(Some("rel"), Some("/home/u")), Path::new("/home/u/.config/sway/config.d/80-input.conf"));
        assert_eq!(file(None, None), Path::new("/.config/sway/config.d/80-input.conf"));
    }

    #[test]
    fn saves_atomically_creating_the_folder() {
        let dir = temp("save");
        let file = dir.0.join("sway/config.d/80-input.conf");
        save(&file, "one\n").unwrap();
        save(&file, "two\n").unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "two\n");
        let names: Vec<_> = std::fs::read_dir(file.parent().unwrap()).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, vec![std::ffi::OsString::from("80-input.conf")], "no temporary left behind");
    }

    #[test]
    fn only_our_leftovers_of_dead_writers_are_cleared() {
        let dir = temp("leftovers");
        let mut child = std::process::Command::new("true").spawn().unwrap();
        let dead = child.id();
        child.wait().unwrap();
        let alive = std::process::id();
        let ours = [
            format!("80-input.conf.{dead}.tmp"),
            format!("90-displays.conf.{dead}.tmp"),
            format!("00-keys.conf.tmp.{dead}"),
            format!("10-effects.conf.tmp.{dead}"),
            format!(".80-input.conf.{dead}.tmp"),
            format!(".00-accent.conf.{dead}.tmp"),
        ];
        let mut kept = vec![
            // Alguém ainda grava
            format!("80-input.conf.{alive}.tmp"),
            format!("00-keys.conf.tmp.{alive}"),
            format!(".80-input.conf.{alive}.tmp"),
            // Do usuário, ou de outro programa
            format!("50-mine.conf.{dead}.tmp"),
            format!("99-local.conf.{dead}.tmp"),
            format!("99-local.conf.tmp.{dead}"),
            format!(".50-mine.conf.{dead}.tmp"),
            format!("80-input.conf.{dead}.tmp.bak"),
            format!("00-keys.conf.{dead}.tmp"),
            format!("80-input.conf.tmp.{dead}"),
            format!("x80-input.conf.{dead}.tmp"),
            format!("80-input.conf.0{dead}.tmp"),
            format!("80-input.conf.+{dead}.tmp"),
        ];
        kept.extend(["80-input.conf", "80-input.conf.tmp", "80-input.conf..tmp", "80-input.conf.x.tmp", "80-input.conf.0.tmp",
            "80-input.conf.-1.tmp", "80-input.conf.99999999999.tmp", "80-input.conf.bak"].map(str::to_string));
        for name in ours.iter().chain(&kept) {
            std::fs::write(dir.0.join(name), "x\n").unwrap();
        }
        // Um link e uma pasta com o nome de uma sobra não são nossos
        let (link, folder) = (format!("90-displays.conf.{dead}0.tmp"), format!("00-font.conf.tmp.{dead}"));
        let _ = std::fs::remove_file(dir.0.join(&link));
        std::os::unix::fs::symlink("80-input.conf", dir.0.join(&link)).unwrap();
        std::fs::create_dir(dir.0.join(&folder)).unwrap();
        kept.extend([link, folder]);
        clear_leftovers(&dir.0);
        let mut left: Vec<_> =
            std::fs::read_dir(&dir.0).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        left.sort();
        kept.sort();
        assert_eq!(left, kept);
        clear_leftovers(&dir.0.join("missing"));
        // Um arquivo mais velho que o processo com aquele PID, ou com data no futuro: o número foi reaproveitado
        let reused = dir.0.join(format!("80-input.conf.{alive}.tmp"));
        let (now, day) = (std::time::SystemTime::now(), std::time::Duration::from_secs(86400));
        for date in [now - day, now + day] {
            std::fs::File::create(&reused).unwrap().set_modified(date).unwrap();
            clear_leftovers(&dir.0);
            assert!(!reused.exists());
        }
        assert!(dir.0.join(format!(".80-input.conf.{alive}.tmp")).exists());
    }

    #[test]
    fn the_age_of_a_process_with_a_name_cut_in_the_middle_of_a_letter() {
        let (told, name) = std::sync::mpsc::channel();
        let (done, wait) = std::sync::mpsc::channel::<()>();
        let thread = std::thread::spawn(move || {
            // SAFETY: um nome que acaba em 0, e o número desta thread
            let tid = unsafe {
                libc::prctl(libc::PR_SET_NAME, b"configura\xc3\0".as_ptr());
                libc::syscall(libc::SYS_gettid) as i32
            };
            told.send(tid).unwrap();
            let _ = wait.recv();
        });
        let tid = name.recv().unwrap();
        assert!(String::from_utf8(std::fs::read(format!("/proc/{tid}/stat")).unwrap()).is_err());
        assert!(process_age(tid).is_some_and(|age| (-1.0..3600.0).contains(&age)));
        drop(done);
        thread.join().unwrap();
        assert_eq!(process_age(i32::MAX), None);
    }

    #[test]
    fn a_config_d_linked_to_a_plain_folder_is_written() {
        let dir = temp("link-plain");
        let real = dir.0.join("elsewhere");
        std::fs::create_dir_all(&real).unwrap();
        std::fs::create_dir_all(dir.0.join("sway")).unwrap();
        std::os::unix::fs::symlink(&real, dir.0.join("sway/config.d")).unwrap();
        save(&dir.0.join("sway/config.d/80-input.conf"), "x\n").unwrap();
        assert_eq!(std::fs::read_to_string(real.join("80-input.conf")).unwrap(), "x\n");
    }

    #[test]
    fn a_config_d_linked_into_a_git_tree_is_refused() {
        let dir = temp("link-git");
        let repo = dir.0.join("repo");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::create_dir_all(repo.join("home/.config/sway/config.d")).unwrap();
        std::fs::create_dir_all(dir.0.join("home/.config/sway")).unwrap();
        std::os::unix::fs::symlink(repo.join("home/.config/sway/config.d"), dir.0.join("home/.config/sway/config.d"))
            .unwrap();
        let err = save(&dir.0.join("home/.config/sway/config.d/80-input.conf"), "x\n").unwrap_err();
        assert!(err.to_string().contains("git"), "{err}");
        assert!(!repo.join("home/.config/sway/config.d/80-input.conf").exists());
        // Um worktree tem um arquivo .git, não uma pasta
        let wt = dir.0.join("wt");
        std::fs::create_dir_all(wt.join("config.d")).unwrap();
        std::fs::write(wt.join(".git"), "gitdir: /elsewhere\n").unwrap();
        std::fs::create_dir_all(dir.0.join("home2/sway")).unwrap();
        std::os::unix::fs::symlink(wt.join("config.d"), dir.0.join("home2/sway/config.d")).unwrap();
        assert!(save(&dir.0.join("home2/sway/config.d/80-input.conf"), "x\n").is_err());
    }

    #[test]
    fn a_git_home_reached_through_a_linked_parent_is_written() {
        // /home → /var/home (Silverblue), ou uma pasta pessoal noutro disco: o link é do caminho, não do config.d
        let dir = temp("linked-home");
        let real = dir.0.join("real-home");
        std::fs::create_dir_all(real.join(".git")).unwrap();
        std::os::unix::fs::symlink(&real, dir.0.join("link-home")).unwrap();
        save(&dir.0.join("link-home/.config/sway/config.d/80-input.conf"), "x\n").unwrap();
        assert!(real.join(".config/sway/config.d/80-input.conf").exists());
    }

    #[test]
    fn a_home_that_is_itself_a_git_tree_is_written() {
        let dir = temp("home-git");
        std::fs::create_dir_all(dir.0.join(".git")).unwrap();
        save(&dir.0.join(".config/sway/config.d/80-input.conf"), "x\n").unwrap();
    }

    #[test]
    fn reads_the_three_block_forms() {
        let text = "output DSI-1 scale 2 # mine\n\
                    output \"Dell U 7\" {\n    pos 0 0\n\n    mode 1920x1080\n}\n\
                    output HDMI-A-1\n{\n  disable\n}\n\
                    input * xkb_layout br\n";
        assert_eq!(
            numbered_blocks(text, "output"),
            vec![
                ("DSI-1".to_string(), vec![(1, "scale 2".to_string())]),
                ("Dell U 7".to_string(), vec![(3, "pos 0 0".to_string()), (5, "mode 1920x1080".to_string())]),
                ("HDMI-A-1".to_string(), vec![(9, "disable".to_string())]),
            ]
        );
        assert_eq!(numbered_blocks(text, "input"), vec![("*".to_string(), vec![(11, "xkb_layout br".to_string())])]);
    }
}
