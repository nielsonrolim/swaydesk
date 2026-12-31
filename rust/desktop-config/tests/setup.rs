//! O `setup` do binário, com o home-copy/ do repositório no papel do skel do pacote: o primeiro login copia o
//! que falta e gera os arquivos da cor, inclusive a folha da Waybar da sessão do pacote; o segundo não
//! sobrescreve nada do usuário.
use std::path::{Path, PathBuf};
use std::process::Command;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

/// Uma pasta por teste: os testes rodam em paralelo no mesmo processo
fn tempdir() -> PathBuf {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("swaydesk-setup-cli-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn setup(home: &Path, keyboard: &Path) -> std::process::Output {
    setup_with_path(home, keyboard, "/usr/bin:/bin")
}

fn setup_with_path(home: &Path, keyboard: &Path, path: &str) -> std::process::Output {
    setup_with_env(home, keyboard, path, &[])
}

fn setup_with_env(home: &Path, keyboard: &Path, path: &str, env: &[(&str, &Path)]) -> std::process::Output {
    let repo = repo();
    Command::new(env!("CARGO_BIN_EXE_swaydesk-desktop-config"))
        .arg("setup")
        .env_clear()
        .envs(env.iter().copied())
        .env("HOME", home)
        .env("PATH", path)
        .env("SWAYDESK_SKEL", repo.join("home-copy"))
        .env("SWAY_DESKTOP_SHARE", repo.join("home/.local/share/sway-desktop"))
        .env("SWAY_DESKTOP_KEYBOARD", keyboard)
        .output()
        .unwrap()
}

/// O gtk_theme da config.toml do skel.
fn skel_theme() -> String {
    let text = std::fs::read_to_string(repo().join("home-copy/.config/sway-desktop/config.toml")).unwrap();
    let line = text.lines().find_map(|l| l.strip_prefix("gtk_theme = \"")).expect("gtk_theme no skel");
    line.trim_end_matches('"').to_string()
}

#[test]
fn first_login_copies_the_skel_and_generates() {
    let dir = tempdir();
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let keyboard = dir.join("keyboard");
    std::fs::write(&keyboard, "XKBLAYOUT=\"br\"\nXKBVARIANT=\"abnt2\"\n").unwrap();
    // O tema GTK do skel instalado no ~/.themes: sem ele, o setup troca o tema pelo de reserva, e o resultado
    // dependeria dos temas da máquina que compila (o Mint-Y só existe no Mint)
    let theme = skel_theme();
    let css = home.join(".themes").join(&theme).join("gtk-3.0/gtk.css");
    std::fs::create_dir_all(css.parent().unwrap()).unwrap();
    std::fs::write(&css, "@define-color theme_selected_bg_color #1f9ede;\n").unwrap();

    let out = setup(&home, &keyboard);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    // Conta nova: a config.toml do skel (.config/sway-desktop no repositório) vai para a pasta nova, sem o link
    for (rel, skel) in [
        (".config/swaydesk/config.toml", ".config/sway-desktop/config.toml"),
        (".config/gammastep/config.ini", ".config/gammastep/config.ini"),
        (".local/share/wallpaper/current.jpg", ".local/share/wallpaper/current.jpg"),
    ] {
        assert_eq!(std::fs::read(home.join(rel)).unwrap(), std::fs::read(repo().join("home-copy").join(skel)).unwrap(), "{rel}");
    }
    assert!(std::fs::symlink_metadata(home.join(".config/sway-desktop")).is_err());
    let local = std::fs::read_to_string(home.join(".config/sway/config.d/99-local.conf")).unwrap();
    assert!(!local.lines().any(|l| l.starts_with("input")), "{local}");
    let system = std::fs::read_to_string(home.join(".config/sway/config.d/10-system-keyboard.conf")).unwrap();
    assert!(system.ends_with("input type:keyboard {\n    xkb_layout   br\n    xkb_variant  abnt2\n}\n"), "{system}");
    let pinned = std::fs::read_to_string(home.join(".local/share/sway-dock/pinned")).unwrap();
    assert!(pinned.lines().any(|l| l == "kitty"), "{pinned}");
    // O generate: as cores da Waybar e a folha da sessão do pacote, que as importa
    assert!(home.join(".config/waybar/accent.css").is_file());
    assert!(home.join(".config/waybar/fonts.css").is_file());
    let wrapper = std::fs::read_to_string(home.join(".config/swaydesk/waybar/style.css")).unwrap();
    assert!(wrapper.contains("@import url(\"../../waybar/accent.css\");\n@import url(\"../../waybar/fonts.css\");\n@import url(\"/usr/share/swaydesk-desktop/waybar/style.css\");\n"), "{wrapper}");

    // O segundo login: o que o usuário mudou fica
    std::fs::write(home.join(".config/swaydesk/config.toml"), "accent = \"#7c3aed\"\n").unwrap();
    std::fs::remove_file(home.join(".config/gammastep/config.ini")).unwrap();
    let out = setup(&home, &keyboard);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(std::fs::read_to_string(home.join(".config/swaydesk/config.toml")).unwrap(), "accent = \"#7c3aed\"\n");
    assert!(home.join(".config/gammastep/config.ini").is_file(), "o que falta volta");
    assert!(std::fs::read_to_string(home.join(".config/waybar/accent.css")).unwrap().contains("7c3aed"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_login_after_0_1_3_moves_the_folders_and_keeps_the_config() {
    let dir = tempdir();
    let home = dir.join("home");
    let keyboard = dir.join("sem-teclado");
    std::fs::create_dir_all(home.join(".config/sway-desktop")).unwrap();
    std::fs::write(home.join(".config/sway-desktop/config.toml"), "accent = \"#7c3aed\"\n").unwrap();
    std::fs::create_dir_all(home.join(".config/swaydesk-desktop/waybar")).unwrap();
    std::fs::write(home.join(".config/swaydesk-desktop/waybar/config.jsonc"), "{}").unwrap();
    std::fs::create_dir_all(home.join(".local/state/sway-desktop")).unwrap();
    std::fs::write(home.join(".local/state/sway-desktop/accent-auto"), "#abcdef").unwrap();
    let out = setup(&home, &keyboard);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(std::fs::read_link(home.join(".config/sway-desktop")).unwrap(), PathBuf::from("swaydesk"));
    assert_eq!(std::fs::read_to_string(home.join(".config/swaydesk/config.toml")).unwrap(), "accent = \"#7c3aed\"\n");
    assert_eq!(std::fs::read_link(home.join(".config/swaydesk-desktop/waybar")).unwrap(), PathBuf::from("../swaydesk/waybar"));
    assert_eq!(std::fs::read_to_string(home.join(".local/state/swaydesk/accent-auto")).unwrap(), "#abcdef");
    // O generate do setup já usa a config migrada e grava a folha da Waybar na pasta nova
    assert!(std::fs::read_to_string(home.join(".config/waybar/accent.css")).unwrap().contains("7c3aed"));
    assert!(home.join(".config/swaydesk/waybar/style.css").is_file());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Uma pasta com um executável falso de cada nome, para o PATH do setup.
fn fake_bin(dir: &Path, names: &[&str]) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    for name in names {
        std::fs::write(bin.join(name), "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(bin.join(name), std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    bin
}

#[test]
fn the_first_pin_is_the_installed_file_manager_not_nemo() {
    for (installed, expected) in [("thunar", "thunar"), ("nautilus", "org.gnome.Nautilus")] {
        // Uma pasta própria: o tempdir() é o mesmo do outro teste, que roda em paralelo e a apagaria
        let dir = std::env::temp_dir().join(format!("swaydesk-setup-pin-{}-{installed}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        std::fs::create_dir_all(&home).unwrap();
        let bin = fake_bin(&dir, &[installed]);
        let out = setup_with_path(&home, &dir.join("sem-teclado"), &format!("{}:/usr/bin:/bin", bin.display()));
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let pinned = std::fs::read_to_string(home.join(".local/share/sway-dock/pinned")).unwrap();
        assert_eq!(pinned.lines().next(), Some(expected), "{installed}: {pinned}");
        assert!(!pinned.lines().any(|l| l == "nemo"), "{installed}: {pinned}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn an_old_pinned_file_with_nemo_not_installed_is_migrated_once() {
    let dir = std::env::temp_dir().join(format!("swaydesk-setup-migrate-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let home = dir.join("home");
    let pinned = home.join(".local/share/sway-dock/pinned");
    std::fs::create_dir_all(pinned.parent().unwrap()).unwrap();
    // O que a ISO 0.1.x deixava: o modelo cru e o instalador
    std::fs::write(&pinned, "nemo\nkitty\nswaydesk-install\n").unwrap();
    let bin = fake_bin(&dir, &["thunar"]);
    let path = format!("{}:/usr/bin:/bin", bin.display());
    let out = setup_with_path(&home, &dir.join("sem-teclado"), &path);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(std::fs::read_to_string(&pinned).unwrap(), "thunar\nkitty\nswaydesk-install\n");
    // Com o Nemo instalado, o "nemo" é do usuário e fica
    std::fs::write(&pinned, "nemo\nkitty\n").unwrap();
    let bin = fake_bin(&dir, &["thunar", "nemo"]);
    let out = setup_with_path(&home, &dir.join("sem-teclado"), &format!("{}:/usr/bin:/bin", bin.display()));
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(std::fs::read_to_string(&pinned).unwrap(), "nemo\nkitty\n");
    let _ = std::fs::remove_dir_all(&dir);
}

// O 99-local.conf de uma conta nova vem na língua da sessão: espanhol com o LANG es_ES, inglês sem língua
#[test]
fn the_local_file_comes_in_the_language_of_the_session() {
    let base = std::env::temp_dir().join(format!("swaydesk-setup-lang-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let locale = repo().join("home/.local/share/locale");
    for (lang, start) in [("es_ES.UTF-8", "# Ajustes solo de esta máquina"), ("C", "# Settings for this machine only")] {
        let home = base.join(lang);
        std::fs::create_dir_all(&home).unwrap();
        let out = setup_with_env(&home, &base.join("sem-teclado"), "/usr/bin:/bin",
                                 &[("LANG", Path::new(lang)), ("SWAY_I18N_LOCALEDIR", &locale)]);
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let local = std::fs::read_to_string(home.join(".config/sway/config.d/99-local.conf")).unwrap();
        assert!(local.starts_with(start), "{lang}: {local}");
    }
    let _ = std::fs::remove_dir_all(&base);
}

// O upgrade que renomeia o 50-local.conf com uma linha que passa a vencer a Central: o setup termina sem esperar, e o
// aviso chega uma vez, pelo busctl (aqui um falso que anota as chamadas), quando o servidor de notificações responde
#[test]
fn the_rename_notice_is_sent_once_after_the_setup() {
    let dir = tempdir();
    let home = dir.join("home");
    let config_d = home.join(".config/sway/config.d");
    std::fs::create_dir_all(&config_d).unwrap();
    std::fs::write(config_d.join("50-local.conf"), "input type:keyboard xkb_layout us\n").unwrap();
    std::fs::write(config_d.join("80-input.conf"), "input type:keyboard xkb_layout br\n").unwrap();
    let keyboard = dir.join("keyboard");
    std::fs::write(&keyboard, "XKBLAYOUT=\"br\"\n").unwrap();
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let calls = dir.join("calls");
    let fake = bin.join("busctl");
    std::fs::write(&fake, format!("#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\n", calls.display())).unwrap();
    std::fs::set_permissions(&fake, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();

    let out = setup_with_path(&home, &keyboard, &format!("{}:/usr/bin:/bin", bin.display()));
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(config_d.join("99-local.conf").exists());
    let notice = home.join(".local/state/swaydesk/notices/user-conf-renamed");
    let start = std::time::Instant::now();
    while notice.exists() && start.elapsed() < std::time::Duration::from_secs(20) {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(!notice.exists(), "the notice was not sent");
    let calls = std::fs::read_to_string(&calls).unwrap();
    let notify: Vec<&str> = calls.lines().filter(|l| l.contains(" Notify ")).collect();
    assert_eq!(notify.len(), 1, "{calls}");
    assert!(notify[0].contains("50-local.conf is now 99-local.conf") && notify[0].contains("Settings and Displays: 1."), "{calls}");
    // O próximo login não avisa de novo
    let out = setup_with_path(&home, &keyboard, &format!("{}:/usr/bin:/bin", bin.display()));
    assert!(out.status.success());
    assert!(!home.join(".local/state/swaydesk/notices").read_dir().map(|mut d| d.next().is_some()).unwrap_or(false));
    let _ = std::fs::remove_dir_all(&dir);
}

// A sobra de uma gravação que caiu no meio não vale para a sessão: a antiga, que o Sway leria, some antes dele; a de
// quem ainda grava é oculta, e o teclado da sessão (o ~/.XCompose do US internacional) não sai dela
#[test]
fn the_login_clears_the_leftovers_of_an_interrupted_save() {
    let dir = tempdir();
    let home = dir.join("home");
    let config_d = home.join(".config/sway/config.d");
    std::fs::create_dir_all(&config_d).unwrap();
    let keyboard = dir.join("keyboard");
    std::fs::write(&keyboard, "XKBLAYOUT=\"br\"\n").unwrap();
    let mut writer = Command::new("true").spawn().unwrap();
    writer.wait().unwrap();
    let intl = "input type:keyboard {\n  xkb_layout us\n  xkb_variant intl\n}\n";
    let old = config_d.join(format!("80-input.conf.{}.tmp", writer.id()));
    let live = config_d.join(format!(".80-input.conf.{}.tmp", std::process::id()));
    let mine = config_d.join("70-mine.conf.tmp");
    std::fs::write(&old, intl).unwrap();
    std::fs::write(&live, intl).unwrap();
    std::fs::write(&mine, "# mine\n").unwrap();
    let out = setup(&home, &keyboard);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(!old.exists() && live.exists() && mine.exists());
    assert!(home.join(".XCompose").symlink_metadata().is_err(), "the keyboard came from a leftover");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_launcher_theme_follows_the_config_and_survives_a_broken_one() {
    let home = tempdir();
    let config = home.join(".config/swaydesk/config.toml");
    std::fs::create_dir_all(config.parent().unwrap()).unwrap();
    let theme = home.join(".local/share/swaydesk/rofi/sway-desktop.rasi");
    let launcher = || {
        let status = Command::new(env!("CARGO_BIN_EXE_swaydesk-desktop-config"))
            .arg("launcher")
            .env_clear()
            .env("HOME", &home)
            .env("SWAY_DESKTOP_SHARE", repo().join("home/.local/share/sway-desktop"))
            .status()
            .unwrap();
        (status.success(), std::fs::read_to_string(&theme).unwrap_or_default())
    };
    std::fs::write(&config, "component_opacity = 80\n").unwrap();
    let (ok, good) = launcher();
    assert!(ok && good.contains("#2e2e33cc"), "{good}");
    // Uma aspa sem fechar, ou o arquivo faltando no meio de um salvamento: o padrão não entra no lugar do tema de quem usa
    std::fs::write(&config, "component_opacity = 90\naccent = \"#ff\n").unwrap();
    assert_eq!(launcher(), (false, good.clone()));
    std::fs::remove_file(&config).unwrap();
    assert_eq!(launcher(), (false, good));
    std::fs::write(&config, "component_opacity = 90\n").unwrap();
    // O tema com a data do config.toml lido: o que se completa depois fica mais novo, e o sway-launcher refaz o tema
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    std::fs::File::options().write(true).open(&config).unwrap().set_modified(old).unwrap();
    let (ok, fixed) = launcher();
    assert!(ok && fixed.contains("#2e2e33e6"), "{fixed}");
    let modified = |file: &Path| std::fs::metadata(file).unwrap().modified().unwrap();
    assert_eq!(modified(&theme), modified(&config));
    std::fs::remove_dir_all(&home).unwrap();
}
