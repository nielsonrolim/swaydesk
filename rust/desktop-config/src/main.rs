//! Lê a config do desktop e aplica a cor de destaque. O porte do `sway-desktop-config` em Python.
//!
//! uso: sway-desktop-config get <chave>   mostra um valor, para os scripts em Bash
//!      sway-desktop-config generate      grava os arquivos que dependem da cor
//!      sway-desktop-config apply         grava os arquivos e recarrega o Sway
//!      sway-desktop-config css           mostra as cores do destaque em CSS do GTK (@define-color)
//!      sway-desktop-config enabled <nome> sai com 0 se o componente está ligado no [enabled], 1 se não
//!      sway-desktop-config waybar [MODELO] grava o config da Waybar sem os módulos desligados e mostra o caminho
//!      sway-desktop-config keys          grava só o config.d/00-keys.conf (os includes do perfil de atalhos)
//!      sway-desktop-config set auto_tiling <valor> grava a chave no config.toml, para os apps (o Sway Tweaks)
//!      sway-desktop-config setup         (só em Rust) cada login na sessão do pacote swaydesk-desktop: copia do
//!                                        skel o que falta no ~, acerta o teclado e o ~/.XCompose e faz o generate
//! --check: só confere que o binário carrega.
mod notices;
mod waybar;

use std::path::Path;
use std::process::ExitCode;

use swaydesk_common::config::{self, css_colors, palette, Config};
use swaydesk_common::config_edit::{self, Edit, Value};
use swaydesk_common::i18n::tr;
use swaydesk_common::resident;
use swaydesk_theme::{desktop as dc, fill_one, setup, themes as st, Error};

const PROGRAM: &str = "sway-desktop-config";

fn usage() -> String {
    tr("usage: sway-desktop-config get <key>   shows a value, for the Bash scripts\n       sway-desktop-config generate      writes the files that depend on the color\n       sway-desktop-config apply         writes the files and reloads Sway\n       sway-desktop-config css           shows the accent colors as GTK CSS (@define-color)\n       sway-desktop-config enabled NAME  exits 0 if the component is on in [enabled], 1 if not\n       sway-desktop-config waybar [FILE] writes the Waybar config without the modules turned off\n       sway-desktop-config keys          writes config.d/00-keys.conf, the includes of the shortcut profile")
}

fn after_apply() -> String {
    let install = if swaydesk_common::paths::dotfiles_install() {
        Install::Dotfiles
    } else if swaydesk_common::paths::package_session() {
        Install::PackageSession
    } else {
        Install::PlainSway
    };
    after_apply_for(install, &Parts::installed())
}

/// Como a grade, o OSD e a Waybar sobem, que é o que o aviso do apply manda reiniciar
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Install {
    /// O binário no ~/.local/bin (o install.sh): os lançadores de lá
    Dotfiles,
    /// A sessão do pacote (SWAYDESK_SESSION=package): a grade e o OSD no laço do config do Sway, que os abre de
    /// novo (as units deles pulam nessa sessão), e a Waybar pelo sway-waybar do pacote
    PackageSession,
    /// Os pacotes num Sway puro: a grade e o OSD pelas units dos snippets, e a Waybar é a da pessoa
    PlainSway,
}

/// Os popups da barra (o waybar-NOME-popup dos dotfiles, o swaydesk-NOME-popup dos pacotes). O mesmo POPUPS do
/// desktop_config.py
const POPUPS: [&str; 11] =
    ["audio", "battery", "bluetooth", "brightness", "caffeine", "clipboard", "media", "network", "notifications", "system", "weather"];

/// O que está instalado do que muda de cor: cada componente é um pacote à parte (o app Tema vai sem nenhum deles)
#[derive(Clone, Copy, Debug)]
struct Parts {
    popups: bool,
    waybar: bool,
    drawer: bool,
    osd: bool,
    dock: bool,
    notifications: bool,
}

impl Parts {
    /// Cada um pelo lançador do ~/.local/bin (dotfiles) ou pelo binário ao lado deste ou no PATH (pacotes), como o
    /// paths::component acha; a Waybar, pelo programa no PATH. O mesmo do installed_parts do desktop_config.py
    fn installed() -> Parts {
        let has = |launcher: &str, binary: &str| swaydesk_common::paths::component(launcher, binary).is_file();
        let in_path = |name: &str| {
            std::env::var_os("PATH").is_some_and(|path| std::env::split_paths(&path).any(|d| d.join(name).is_file()))
        };
        Parts {
            popups: POPUPS.iter().any(|n| has(&format!("waybar-{n}-popup"), &format!("swaydesk-{n}-popup"))),
            waybar: in_path("waybar"),
            drawer: has("sway-drawer", "swaydesk-drawer"),
            osd: has("sway-osd-bar", "swaydesk-osd-bar"),
            dock: has("sway-dock", "swaydesk-dock"),
            notifications: has("sway-notifd", "swaydesk-notifd"),
        }
    }
}

/// O aviso depois do apply, só com o que está instalado (vazio sem nada). Nos dotfiles, o sway-waybar de lá, como a
/// versão em Python; na sessão do pacote, a barra acompanha sozinha. Nos dois, o pkill que faz
/// o laço do config do Sway reabrir a grade e o OSD. No Sway puro, o try-restart das units (não liga uma parada). O comando fecha
/// cada linha: copiado, não leva a nota.
fn after_apply_for(install: Install, parts: &Parts) -> String {
    let again = tr("when you log in again");
    let reopens = tr("(it opens again by itself)");
    let mut lines: Vec<String> = Vec::new();
    let mut line = |label: String, note: Option<&str>, value: String| {
        lines.push(match note {
            Some(note) => format!("  {label} {note}: {value}"),
            None => format!("  {label}: {value}"),
        });
    };
    // A barra da sessão do pacote é a nossa, que muda sozinha: uma Waybar instalada não roda nela
    if parts.waybar && install != Install::PackageSession {
        let value = match install {
            Install::Dotfiles => "~/.local/bin/sway-waybar restart".to_string(),
            _ => again.clone(),
        };
        line("Waybar".to_string(), None, value);
    }
    if parts.drawer {
        // Nos dotfiles e na sessão do pacote, a grade roda num laço do config do Sway, que a abre de novo: um start
        // a mais prenderia o terminal (é o residente) e disputaria a trava com o do laço
        match install {
            Install::PlainSway => line(tr("drawer"), None, "systemctl --user try-restart swaydesk-drawer.service".into()),
            _ => line(tr("drawer"), Some(&reopens), "pkill -u \"$USER\" -x sway-drawer".into()),
        }
    }
    if parts.osd {
        let indicator = tr("volume and brightness indicator");
        match install {
            Install::PlainSway => line(indicator, None, "systemctl --user try-restart swaydesk-osd.service".into()),
            _ => line(indicator, Some(&reopens), "pkill -u \"$USER\" -x sway-osd-bar".into()),
        }
    }
    if parts.dock {
        line(tr("dock"), None, again.clone());
    }
    if parts.notifications {
        line(tr("notifications"), None, again.clone());
    }
    let head = match (parts.popups, lines.is_empty()) {
        (false, true) => return String::new(),
        (true, true) => return tr("The popups already open with the new color."),
        (true, false) => tr("The popups already open with the new color. The rest changes when you log in again or restart it:"),
        (false, false) => tr("The new color shows when you log in again or restart it:"),
    };
    format!("{head}\n{}", lines.join("\n"))
}

/// Refaz o tema de ícones gerado antes dos settings.ini e do qt5ct, que o usam. Na sessão (apply), também
/// troca o nome no dconf. O generate pode rodar fora dela (o install.sh, num TTY): não mexe no dconf nem
/// apaga o tema gerado. Devolve None se não gravou os arquivos, Some(false) se só o dconf falhou.
fn write_files(config: &Config, session: bool) -> Option<bool> {
    let result = st::locked(|| -> Result<bool, Error> {
        if session {
            let ok = st::refresh_icons(config);
            dc::generate(config)?;
            // O cursor_theme e o tamanho na hora, no gsettings e na sessão (sem esperar o próximo login). O ambiente da
            // sessão que falha só avisa: os arquivos e o dconf foram gravados
            let (cursor_ok, env_ok) = st::refresh_cursor(config);
            if !env_ok {
                eprintln!("{}", fill_one(&tr("Could not update: %s"), &tr("cursor in the session environment")));
            }
            Ok(cursor_ok && ok)
        } else {
            st::config_icon_theme(config, false);
            dc::generate(config)?;
            Ok(true)
        }
    })
    .and_then(|r| r);
    // A Waybar sem os módulos desligados. Com ele quebrado, o sway-waybar usa o modelo. Sem modelo (o Sway puro sem
    // Waybar), nada a gerar nem a avisar
    let template = waybar::template_path();
    if result.is_ok() && template.is_file() {
        if let Err(err) = waybar::write(config, Some(&template)) {
            eprintln!("{PROGRAM}: waybar config not generated: {err}");
        }
    }
    let ok = match result {
        Ok(ok) => ok,
        Err(err) => {
            eprintln!("{}", fill_one(&tr("could not write: %s"), &err.to_string()));
            return None;
        }
    };
    if !ok {
        eprintln!("{}", tr("Could not write the theme to dconf (gsettings)"));
    }
    Some(ok)
}

/// O --help (swaydesk_common::early_args!)
const USAGE: &str = concat!(
    "usage: swaydesk-desktop-config get KEY          prints a value of the desktop config\n",
    "       swaydesk-desktop-config generate       writes the files that depend on the accent color\n",
    "       swaydesk-desktop-config apply          writes them and reloads Sway\n",
    "       swaydesk-desktop-config css            prints the accent colors as GTK CSS\n",
    "       swaydesk-desktop-config enabled NAME   exits 0 if the component is on in [enabled], 1 if not\n",
    "       swaydesk-desktop-config waybar [MODEL] writes the Waybar config without the components turned off\n",
    "       swaydesk-desktop-config set auto_tiling VALUE  writes none, spiral or main-stack to config.toml\n",
    "       swaydesk-desktop-config set auto_tiling_workspaces 1,3|all  the workspaces it applies to\n",
    "       swaydesk-desktop-config setup          at each login in the Swaydesk session",
);

/// As chaves que o set grava, com os valores que cada uma aceita.
const SETTABLE: &[(&str, &[&str])] = &[("auto_tiling", config::AUTO_TILING)];

/// "1,3" grava a lista; "all" tira a chave (vale para todas).
fn set_workspaces(file: &Path, value: &str) -> Result<(), (u8, String)> {
    let key = "auto_tiling_workspaces".to_string();
    let edit = if value == "all" {
        Edit::Remove(key)
    } else {
        let numbers: Option<std::collections::BTreeSet<u32>> =
            value.split(',').map(|n| n.parse().ok().filter(|n| *n > 0)).collect();
        let Some(numbers) = numbers else {
            return Err((2, format!("invalid {key}: {value} (use workspace numbers like 1,3, or all)")));
        };
        Edit::Set(key, Value::Ints(numbers.into_iter().map(i64::from).collect()))
    };
    config_edit::write(file, &[edit]).map_err(|err| (1, err))
}

/// Grava uma chave no config.toml, com os comentários e o resto como estão. O erro traz o código de saída: 2 para
/// uma chave ou um valor que não vale, 1 para um arquivo que não deu para ler ou gravar.
fn set_option(file: &Path, key: &str, value: &str) -> Result<(), (u8, String)> {
    if key == "auto_tiling_workspaces" {
        return set_workspaces(file, value);
    }
    let Some((_, values)) = SETTABLE.iter().find(|(name, _)| *name == key) else {
        let names: Vec<&str> = SETTABLE.iter().map(|(name, _)| *name).chain(["auto_tiling_workspaces"]).collect();
        return Err((2, format!("set only takes {}, not {key}", names.join(", "))));
    };
    if !values.contains(&value) {
        let allowed = match values.split_last() {
            Some((last, rest)) if !rest.is_empty() => format!("{} or {last}", rest.join(", ")),
            _ => values.concat(),
        };
        return Err((2, format!("invalid {key}: {value} (use {allowed})")));
    }
    let edit = Edit::Set(key.to_string(), Value::Str(value.to_string()));
    config_edit::write(file, &[edit]).map_err(|err| (1, err))
}

/// Só o tema do lançador, para o sway-launcher quando o config.toml mudou à mão: rápido, sem o resto. Com o arquivo
/// quebrado, fica o tema de antes, como na barra e nos popups. O tema leva a data que o config.toml tinha antes de ser
/// lido: se a leitura caiu no meio de um salvamento (um arquivo vazio é um TOML válido), o config.toml completo fica mais
/// novo que o tema, e a próxima abertura o refaz.
fn launcher_theme(file: &Path) -> ExitCode {
    let changed = std::fs::metadata(file).and_then(|meta| meta.modified());
    // Sem o arquivo também: um editor que salva trocando o arquivo o deixa faltando por um instante
    let (Ok(changed), Ok(text)) = (changed, std::fs::read_to_string(file)) else { return ExitCode::from(1) };
    if text.parse::<toml::Table>().is_err() {
        return ExitCode::from(1);
    }
    let config = config::parse_config(&text).0;
    if let Err(err) = dc::write_rofi_theme(&palette(&config), &config) {
        eprintln!("{}", fill_one(&tr("could not write: %s"), &err.to_string()));
        return ExitCode::from(1);
    }
    let theme = swaydesk_common::dirs::data_dir().join(dc::ROFI_THEME);
    let _ = std::fs::File::options().write(true).open(theme).and_then(|theme| theme.set_modified(changed));
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    swaydesk_common::early_args!(USAGE);
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--check") {
        return ExitCode::SUCCESS;
    }
    resident::set_process_name(PROGRAM);
    // As pastas sway-desktop → swaydesk: só no login (o setup antes do Sway, o sway-session) e no install.sh,
    // antes de ler a config; nunca no generate, no keys (o exec_always de cada reload) nem nos apps. O migrate
    // fica fora do usage, de propósito: não é para o usuário
    if matches!(args.as_slice(), [c] if c == "setup" || c == "migrate") {
        for message in swaydesk_common::dirs::migrate() {
            eprintln!("{PROGRAM}: {message}");
        }
        // Antes de o Sway ler o config.d
        swaydesk_common::sway_conf::clear_leftovers(&dc::config_home().join("sway/config.d"));
        if args[0] == "migrate" {
            return ExitCode::SUCCESS;
        }
    }
    if matches!(args.as_slice(), [c] if c == "launcher") {
        return launcher_theme(&config::path());
    }
    // As consultas que os scripts fazem a cada login ficam sem os avisos da config: o generate e o setup avisam
    let query = matches!(args.first().map(String::as_str), Some("get" | "enabled" | "waybar"));
    let config = if query { config::load_quiet() } else { config::load() };
    // O cursor que o config pede e não vale: um tema que não está instalado, ou uma linha seat do config.d por cima
    if matches!(args.as_slice(), [c] if c == "generate" || c == "apply") {
        for warning in dc::cursor_warnings(&config) {
            eprintln!("{warning}");
        }
    }
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["get", key] => match dc::get(&config, key) {
            Some(value) => {
                println!("{value}");
                ExitCode::SUCCESS
            }
            None => {
                eprintln!("{}", fill_one(&tr("unknown key: %s"), key));
                ExitCode::from(2)
            }
        },
        // Para o sway-if-enabled: 0 ligado, 1 desligado. Um nome desconhecido avisa e conta como ligado
        ["enabled", name] => {
            if !config::known_component(name) {
                eprintln!("{PROGRAM}: unknown component: {name}");
            }
            if config.enabled(name) { ExitCode::SUCCESS } else { ExitCode::from(1) }
        }
        ["waybar"] | ["waybar", _] => match waybar::write(&config, args.get(1).map(Path::new)) {
            Ok(path) => {
                println!("{}", path.display());
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("{PROGRAM}: waybar config not generated: {err}");
                ExitCode::from(1)
            }
        },
        // Só o config.d/00-keys.conf, para o sway-keys do início da sessão: rápido, sem o tema
        ["keys"] => {
            let file = dc::config_home().join("sway/config.d/00-keys.conf");
            match dc::write_file(&file, &dc::sway_keys(&config, &config::keys_dir())) {
                Ok(()) => ExitCode::SUCCESS,
                Err(err) => {
                    eprintln!("{}", fill_one(&tr("could not write: %s"), &err.to_string()));
                    ExitCode::from(1)
                }
            }
        }
        ["set", key, value] => match set_option(&config::path(), key, value) {
            Ok(()) => ExitCode::SUCCESS,
            Err((code, message)) => {
                eprintln!("{PROGRAM}: {message}");
                ExitCode::from(code)
            }
        },
        ["css"] => {
            print!("{}", css_colors(&palette(&config)));
            ExitCode::SUCCESS
        }
        ["generate"] => if write_files(&config, false).is_some() { ExitCode::SUCCESS } else { ExitCode::from(1) },
        ["setup"] => {
            let keyboard = std::env::var_os("SWAY_DESKTOP_KEYBOARD").map(std::path::PathBuf::from).unwrap_or_else(|| "/etc/default/keyboard".into());
            let state = swaydesk_common::dirs::state_dir();
            if let Err(err) = setup::setup_with_state(&setup::skel_dir(), &dc::home(), &keyboard, &state) {
                eprintln!("{}", fill_one(&tr("could not write: %s"), &err.to_string()));
                return ExitCode::from(1);
            }
            // Os avisos esperam a sessão subir, num processo à parte: o login segue
            notices::spawn_if_pending(&setup::notices_dir(&state));
            // A config.toml pode ter acabado de chegar do skel
            if write_files(&config::load(), false).is_some() { ExitCode::SUCCESS } else { ExitCode::from(1) }
        }
        // Fora do usage, de propósito: o setup o chama
        ["notices"] => {
            notices::run(&setup::notices_dir(&swaydesk_common::dirs::state_dir()));
            ExitCode::SUCCESS
        }
        ["apply"] => {
            let Some(written) = write_files(&config, true) else { return ExitCode::from(1) };
            // Os arquivos já mudaram: o Sway recarrega mesmo que o dconf tenha falhado
            if !dc::reload_sway() {
                eprintln!("{}", tr("Sway did not reload: run swaymsg reload in the session."));
            }
            let hints = after_apply();
            if !hints.is_empty() {
                println!("{hints}");
            }
            if written { ExitCode::SUCCESS } else { ExitCode::from(1) }
        }
        _ => {
            eprintln!("{}", usage());
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_writes_the_auto_tiling_workspaces() {
        let dir = std::env::temp_dir().join(format!("swaydesk-desktop-config-ws-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("config.toml");
        std::fs::write(&file, "# meu\nauto_tiling = \"spiral\"\n").unwrap();
        assert_eq!(set_option(&file, "auto_tiling_workspaces", "3,1"), Ok(()));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "# meu\nauto_tiling = \"spiral\"\nauto_tiling_workspaces = [1, 3]\n");
        assert_eq!(set_option(&file, "auto_tiling_workspaces", "all"), Ok(()));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "# meu\nauto_tiling = \"spiral\"\n");
        for bad in ["", "0", "1,x", "-1"] {
            assert_eq!(set_option(&file, "auto_tiling_workspaces", bad).unwrap_err().0, 2, "{bad:?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn set_writes_auto_tiling_and_keeps_the_rest() {
        let dir = std::env::temp_dir().join(format!("swaydesk-set-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("config.toml");
        // Sem o arquivo (nem a pasta), nasce só com a chave
        assert_eq!(set_option(&file, "auto_tiling", "spiral"), Ok(()));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "auto_tiling = \"spiral\"\n");
        std::fs::write(&file, "# meu\naccent = \"#aabbcc\"\nauto_tiling = \"spiral\"\n[enabled]\ndock = false\n").unwrap();
        assert_eq!(set_option(&file, "auto_tiling", "none"), Ok(()));
        assert_eq!(std::fs::read_to_string(&file).unwrap(),
                   "# meu\naccent = \"#aabbcc\"\nauto_tiling = \"none\"\n[enabled]\ndock = false\n");
        // Valor ou chave que não vale: nada muda
        assert_eq!(set_option(&file, "auto_tiling", "grid"),
                   Err((2, "invalid auto_tiling: grid (use none, spiral or main-stack)".to_string())));
        assert_eq!(set_option(&file, "accent", "#000000"), Err((2, "set only takes auto_tiling, auto_tiling_workspaces, not accent".to_string())));
        assert!(std::fs::read_to_string(&file).unwrap().contains("auto_tiling = \"none\""));
        // Um arquivo que não é TOML é da pessoa: fica como está
        std::fs::write(&file, "auto_tiling = ").unwrap();
        assert_eq!(set_option(&file, "auto_tiling", "spiral").unwrap_err().0, 1);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "auto_tiling = ");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    const ALL: Parts = Parts { popups: true, waybar: true, drawer: true, osd: true, dock: true, notifications: true };
    const NONE: Parts = Parts { popups: false, waybar: false, drawer: false, osd: false, dock: false, notifications: false };

    #[test]
    fn the_dotfiles_hints_name_the_launchers_in_local_bin() {
        let text = after_apply_for(Install::Dotfiles, &ALL);
        assert!(text.contains("~/.local/bin/sway-waybar restart"), "{text}");
        // A grade dos dotfiles roda no laço do config do Sway, como o OSD: o pkill basta, e um sway-drawer start a
        // mais prende o terminal (é o residente) e disputa a trava com o do laço (a rodada no mint22)
        assert!(!text.contains("sway-drawer start"), "{text}");
        assert!(text.lines().any(|l| l.ends_with(": pkill -u \"$USER\" -x sway-drawer")), "{text}");
    }

    // Na sessão do pacote, a grade e o OSD rodam no laço do config do Sway, não nas units (que pulam com o
    // SWAYDESK_SESSION): o systemctl restart não fazia nada, e o pkill faz o laço abrir de novo
    #[test]
    fn the_package_session_hints_name_the_loops_and_no_waybar() {
        let text = after_apply_for(Install::PackageSession, &ALL);
        assert!(!text.contains("~/.local/bin"), "{text}");
        assert!(!text.contains("systemctl"), "{text}");
        // A Waybar que ficou instalada depois da atualização não roda nela
        assert!(!text.contains("aybar"), "{text}");
    }

    // O comando fecha a linha em todo caso: copiado dali, não leva a nota junto (um parêntese é erro de sintaxe no
    // shell). E todo pkill leva o -u
    #[test]
    fn every_command_ends_its_line() {
        for install in [Install::Dotfiles, Install::PackageSession, Install::PlainSway] {
            let text = after_apply_for(install, &ALL);
            for line in text.lines().filter(|l| l.contains("pkill") || l.contains("systemctl")) {
                assert!(!line.trim_end().ends_with(')'), "{install:?}: {line}");
            }
            for line in text.lines().filter(|l| l.contains("pkill")) {
                assert!(line.contains("pkill -u \"$USER\" -x"), "{install:?}: {line}");
            }
        }
    }

    // No Sway puro com os pacotes, os snippets sobem a grade e o OSD pelas units, se a pessoa os ligou: o
    // try-restart não liga uma que está parada. A Waybar é a da pessoa
    #[test]
    fn on_a_plain_sway_the_hints_name_the_units() {
        let text = after_apply_for(Install::PlainSway, &ALL);
        assert!(!text.contains("~/.local/bin"), "{text}");
        assert!(!text.contains("sway-waybar"), "{text}");
        assert!(text.contains("systemctl --user try-restart swaydesk-drawer.service"), "{text}");
        assert!(text.contains("systemctl --user try-restart swaydesk-osd.service"), "{text}");
    }

    // Só o app Tema (e o desktop-config) instalados: nada a reiniciar, nenhum popup, nenhuma linha
    #[test]
    fn with_only_the_theme_app_there_is_nothing_to_restart() {
        for install in [Install::Dotfiles, Install::PackageSession, Install::PlainSway] {
            assert_eq!(after_apply_for(install, &NONE), "", "{install:?}");
        }
    }

    // Tudo instalado: os popups e as seis linhas
    #[test]
    fn with_everything_each_part_has_its_line() {
        let text = after_apply_for(Install::PlainSway, &ALL);
        assert!(text.starts_with("The popups already open with the new color."), "{text}");
        for label in ["Waybar:", "drawer:", "volume and brightness indicator", "dock:", "notifications:"] {
            assert!(text.lines().any(|l| l.trim_start().starts_with(label)), "{label}: {text}");
        }
    }

    // Uma mistura (a grade e um popup, sem Waybar, OSD, dock nem notificações): só o que existe
    #[test]
    fn with_a_mix_only_the_installed_parts_are_named() {
        let parts = Parts { popups: true, drawer: true, ..NONE };
        let text = after_apply_for(Install::PlainSway, &parts);
        assert!(text.starts_with("The popups already open with the new color."), "{text}");
        assert!(text.contains("swaydesk-drawer.service"), "{text}");
        for absent in ["Waybar", "osd", "volume", "dock", "notifications"] {
            assert!(!text.contains(absent), "{absent}: {text}");
        }
        // Sem popups, a frase deles some, e o resto fica
        let parts = Parts { osd: true, ..NONE };
        let text = after_apply_for(Install::PackageSession, &parts);
        assert!(!text.contains("popups"), "{text}");
        assert!(text.lines().any(|l| l.ends_with(": pkill -u \"$USER\" -x sway-osd-bar")), "{text}");
        assert!(!text.contains("drawer"), "{text}");
    }
}
