//! Os apps de fora que o app Tema pinta com as cores do tema ([enabled.theme_apps] da config): quais estão
//! instalados (só esses aparecem no app) e o interruptor de cada um. O `sway_theme_apps.py` espelha isto.

use std::ffi::OsStr;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use swaydesk_common::config_edit::{self, Edit, Value};
use swaydesk_common::settings_center::on_path;

/// Cada app e o programa que diz que ele está instalado, na ordem do THEME_APPS (o PROGRAMS do Python).
pub const PROGRAMS: &[(&str, &str)] = &[
    ("kitty", "kitty"),
    ("herdr", "herdr"),
    ("alacritty", "alacritty"),
    ("ghostty", "ghostty"),
    ("wezterm", "wezterm"),
    ("foot", "foot"),
    ("btop", "btop"),
];

/// Os apps com o programa numa pasta absoluta do PATH dado, na ordem do Tema.
pub fn installed(path: &OsStr) -> Vec<&'static str> {
    PROGRAMS.iter().filter(|(_, program)| on_path(program, path)).map(|(app, _)| *app).collect()
}

/// Os do PATH do processo.
pub fn installed_here() -> Vec<&'static str> {
    std::env::var_os("PATH").map(|path| installed(&path)).unwrap_or_default()
}

/// O nome do app na tela (o da marca, sem tradução).
pub fn name(app: &str) -> &'static str {
    match app {
        "kitty" => "kitty",
        "herdr" => "herdr",
        "alacritty" => "Alacritty",
        "ghostty" => "Ghostty",
        "wezterm" => "WezTerm",
        "foot" => "foot",
        "btop" => "btop",
        _ => "",
    }
}

/// As linhas da seção: cada app instalado, o nome dele e o interruptor como a config o deixa.
pub fn rows(installed: &[&'static str], config: &swaydesk_common::config::Config) -> Vec<(&'static str, &'static str, bool)> {
    installed.iter().map(|app| (*app, name(app), config.theme_app(app))).collect()
}

/// Grava o interruptor do app no [enabled.theme_apps], sem mexer no resto do arquivo (o config_edit). Desligar
/// grava false: a chave do usuário vence a camada do sistema. Um arquivo inválido é do usuário: nada muda.
pub fn set(file: &Path, app: &str, on: bool) -> Result<(), String> {
    if !PROGRAMS.iter().any(|(a, _)| *a == app) {
        return Err(format!("unknown app: {app}"));
    }
    config_edit::write(file, &[Edit::Set(format!("enabled.theme_apps.{app}"), Value::Bool(on))])
}

// Os escritores: o texto do arquivo de cores de cada app e a linha que o liga no config dele. O themes.rs grava;
// aqui só o texto, igual ao do sway_theme_apps.py
use crate::terminal_palette::TerminalPalette;

pub const MARK: &str = "# Swaydesk: the Theme app's colors (Outside apps, in the Theme app)";
pub const HEAD: &str = "# Swaydesk: written by the Theme app at each theme change while this app's switch is on. Edits here are lost.\n";

/// O texto com a linha no fim, depois de uma linha em branco e da marca (e do cabeçalho, como o [main] do foot: a
/// linha vale nele, não na última seção do usuário). No fim, as cores do tema vencem as do usuário. Já com a linha,
/// o texto como está.
pub fn with_include(text: &str, line: &str, header: Option<&str>) -> String {
    if text.lines().any(|l| l == line) {
        return text.to_string();
    }
    let block = format!("{MARK}\n{}{line}\n", header.map(|h| format!("{h}\n")).unwrap_or_default());
    if text.is_empty() {
        return block;
    }
    format!("{text}{}\n{block}", if text.ends_with('\n') { "" } else { "\n" })
}

/// O texto sem o que o with_include pôs: a linha, o cabeçalho e a marca acima dela e a linha em branco antes da
/// marca. Ligar e desligar dá o texto de antes, byte a byte (num arquivo que termina em \n).
pub fn without_include(text: &str, line: &str, header: Option<&str>) -> String {
    let out: Vec<&str> = text.split_inclusive('\n').collect();
    let bare = |l: &str| l.trim_end_matches(['\r', '\n']).to_string();
    let Some(i) = out.iter().position(|l| bare(l).trim_end() == line) else { return text.to_string() };
    let mut start = i;
    if header.is_some_and(|h| start >= 1 && bare(out[start - 1]) == h) {
        start -= 1;
    }
    if start >= 1 && bare(out[start - 1]) == MARK {
        start -= 1;
        if start >= 1 && (out[start - 1] == "\n" || out[start - 1] == "\r\n") {
            start -= 1;
        }
    }
    out[..start].concat() + &out[i + 1..].concat()
}

/// O caminho para um config: ~/... dentro do HOME, senão o absoluto.
pub fn home_path(path: &Path, home: &Path) -> String {
    match path.strip_prefix(home) {
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => path.display().to_string(),
    }
}

pub const NEUTRAL: &str = "# Swaydesk: the Theme app's colors are off for this app; it uses its own.\n";

pub fn kitty_theme(p: &TerminalPalette, accent: &str, on_accent: &str) -> String {
    let mut rows: Vec<(String, &str)> = [
        ("foreground", p.foreground.as_str()),
        ("background", &p.background),
        ("selection_foreground", &p.selection_foreground),
        ("selection_background", &p.selection_background),
        ("cursor", &p.cursor),
        ("cursor_text_color", &p.cursor_text),
        ("url_color", accent),
        ("active_border_color", accent),
        ("inactive_border_color", &p.ansi[8]),
        ("bell_border_color", &p.ansi[3]),
        ("active_tab_foreground", on_accent),
        ("active_tab_background", accent),
        ("inactive_tab_foreground", &p.foreground),
        ("inactive_tab_background", &p.background),
        ("tab_bar_background", &p.background),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect();
    rows.extend(p.ansi.iter().enumerate().map(|(i, c)| (format!("color{i}"), c.as_str())));
    HEAD.to_string() + &rows.iter().map(|(k, v)| format!("{k} {v}\n")).collect::<String>()
}

/// As cores do foot. Antes da 1.26 (Debian 13, Ubuntu 26.04) a seção é [colors]; desde ela são [colors-dark] e
/// [colors-light], e a 1.28 recusa a antiga. As duas novas levam as mesmas cores: o tema vale também com
/// initial-color-theme=light.
pub fn foot_theme(p: &TerminalPalette, before_126: bool) -> String {
    let mut rows: Vec<(String, &str)> = vec![("foreground".into(), &p.foreground), ("background".into(), &p.background)];
    rows.extend(p.ansi[..8].iter().enumerate().map(|(i, c)| (format!("regular{i}"), c.as_str())));
    rows.extend(p.ansi[8..].iter().enumerate().map(|(i, c)| (format!("bright{i}"), c.as_str())));
    rows.push(("selection-foreground".into(), &p.selection_foreground));
    rows.push(("selection-background".into(), &p.selection_background));
    let colors: String = rows.iter().map(|(k, v)| format!("{k}={}\n", v.trim_start_matches('#'))).collect();
    let sections: &[&str] = if before_126 { &["colors"] } else { &["colors-dark", "colors-light"] };
    format!("{HEAD}{}", sections.iter().map(|s| format!("[{s}]\n{colors}")).collect::<Vec<_>>().join("\n"))
}

pub fn ghostty_theme(p: &TerminalPalette) -> String {
    let mut rows: Vec<(String, String)> = [
        ("background", &p.background),
        ("foreground", &p.foreground),
        ("cursor-color", &p.cursor),
        ("cursor-text", &p.cursor_text),
        ("selection-background", &p.selection_background),
        ("selection-foreground", &p.selection_foreground),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v.clone()))
    .collect();
    rows.extend(p.ansi.iter().enumerate().map(|(i, c)| ("palette".to_string(), format!("{i}={c}"))));
    HEAD.to_string() + &rows.iter().map(|(k, v)| format!("{k} = {v}\n")).collect::<String>()
}

/// O alacritty.toml com o import das cores (on) ou sem ele. No [general] que já existe, logo abaixo do cabeçalho; sem
/// ele, um [general] novo no fim. Com top (o Alacritty antes da 0.14, que só lê o import solto), antes da primeira
/// tabela. None: o arquivo já tem um import do usuário, que o Tema não edita.
pub fn alacritty_link(text: &str, line: &str, on: bool, top: bool) -> Option<String> {
    static HEADER: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"(?m)^\[general\][ \t]*(#.*)?$").unwrap());
    static IMPORT: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"(?m)^[ \t]*import[ \t]*=").unwrap());
    let header = HEADER.find(text);
    let loose = format!("{MARK}\n{line}\n\n");
    if !on {
        if text.contains(&loose) {
            return Some(text.replacen(&loose, "", 1));
        }
        if let Some(h) = header {
            let inside = format!("{}\n{MARK}\n{line}\n", &text[..h.end()]);
            if let Some(rest) = text.strip_prefix(&inside) {
                return Some(format!("{}\n{rest}", &text[..h.end()]));
            }
        }
        return Some(without_include(text, line, Some("[general]")));
    }
    if text.lines().any(|l| l == line) {
        return Some(text.to_string());
    }
    if IMPORT.is_match(text) {
        return None;
    }
    if top {
        static TABLE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"(?m)^[ \t]*\[").unwrap());
        return Some(match TABLE.find(text) {
            Some(t) => format!("{}{loose}{}", &text[..t.start()], &text[t.start()..]),
            None => with_include(text, line, None),
        });
    }
    Some(match header {
        Some(h) => format!("{}\n{MARK}\n{line}{}", &text[..h.end()], &text[h.end()..]),
        None => with_include(text, line, Some("[general]")),
    })
}

pub fn alacritty_theme(p: &TerminalPalette) -> String {
    const NAMES: [&str; 8] = ["black", "red", "green", "yellow", "blue", "magenta", "cyan", "white"];
    let table = |name: &str, rows: Vec<(&str, &str)>| {
        format!("[colors.{name}]\n{}\n", rows.iter().map(|(k, v)| format!("{k} = \"{v}\"\n")).collect::<String>())
    };
    let normal: Vec<(&str, &str)> = NAMES.iter().zip(&p.ansi[..8]).map(|(n, c)| (*n, c.as_str())).collect();
    let bright: Vec<(&str, &str)> = NAMES.iter().zip(&p.ansi[8..]).map(|(n, c)| (*n, c.as_str())).collect();
    let text = HEAD.to_string()
        + &table("primary", vec![("background", &p.background), ("foreground", &p.foreground)])
        + &table("cursor", vec![("text", &p.cursor_text), ("cursor", &p.cursor)])
        + &table("selection", vec![("text", &p.selection_foreground), ("background", &p.selection_background)])
        + &table("normal", normal)
        + &table("bright", bright);
    format!("{}\n", text.trim_end_matches('\n'))
}

/// O que falta no wezterm.lua para o WezTerm usar as cores.
#[derive(Debug, PartialEq)]
pub enum WeztermGap {
    /// Ele não existe, ou não tem nada: o arquivo inteiro
    File(String),
    /// Ele termina em `return config`: as linhas a pôr antes dele
    Lines(String),
    /// Ele guarda os ajustes de outro jeito, e as linhas dariam erro nele: falta o esquema de cores
    Scheme,
    /// O mesmo, já com o esquema: faltam as abas
    Tabs,
}

/// O que falta no wezterm.lua (`scheme`: o arquivo do esquema, com ~). A barra de abas padrão ignora as abas do esquema
/// e só lê as do config.colors: a segunda linha as põe lá, sem tirar o que a pessoa já definiu e sem erro quando o arquivo
/// não existe (o interruptor desligado). Ela não falta com a barra simples, sem barra, nem com abas próprias.
pub fn wezterm_gap(lua: &str, scheme: &str) -> Option<WeztermGap> {
    static TABS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\btab_bar\s*=|\b(?:use_fancy|enable)_tab_bar\s*=\s*false\b").unwrap());
    static LOCAL_TABS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\blocal\s+tab_bar\b").unwrap());
    static CONFIG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^(?:local\s+)?config\s*=[^=]").unwrap());
    static RETURN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^return\s+config\s*;?\s*\z").unwrap());
    let code = lua_code(lua);
    let mut lines = Vec::new();
    let no_scheme = !code.contains("Swaydesk");
    if no_scheme {
        lines.push("config.color_scheme = \"Swaydesk\"".to_string());
    }
    if !TABS.is_match(&LOCAL_TABS.replace_all(&code, "local")) {
        let text = |path: &str| format!("'{}'", path.replace('\\', "\\\\").replace('\'', "\\'"));
        let path = scheme.strip_prefix('~').map_or_else(|| text(scheme), |rest| format!("w.home_dir .. {}", text(rest)));
        lines.push(format!("pcall(function() local w = require('wezterm'); local s = w.color.load_scheme({path}); \
                            local c = config.colors or {{}}; c.tab_bar = c.tab_bar or s.tab_bar; config.colors = c end)"));
    }
    let lines = lines.join("\n");
    if lines.is_empty() {
        None
    } else if code.trim().is_empty() {
        Some(WeztermGap::File(format!("local wezterm = require 'wezterm'\nlocal config = wezterm.config_builder()\n\n{lines}\n\nreturn config")))
    } else if CONFIG.is_match(&code) && RETURN.is_match(&code) {
        Some(WeztermGap::Lines(lines))
    } else {
        Some(if no_scheme { WeztermGap::Scheme } else { WeztermGap::Tabs })
    }
}

/// O Lua sem os comentários (de linha e de bloco). Os textos entre aspas ficam: um `--` neles não é um comentário.
fn lua_code(lua: &str) -> String {
    static PARTS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"--\[=*\[(?s:.*?)\]=*\]|--[^\n]*|("(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])*')"#).unwrap()
    });
    PARTS.replace_all(lua, "$1").into_owned()
}

/// Onde começam as abas no esquema do WezTerm: até aqui, ele é o que se gravava até a 0.2.5
pub const WEZTERM_TABS: &str = "\n[colors.tab_bar]\n";

/// O esquema do WezTerm, com as cores das abas (as do kitty). O texto da aba sob o ponteiro é a cor do fundo: a do texto
/// daria só 2,5:1 sobre o cinza, e o cinza tem 4,5:1 com o fundo em toda paleta. As tabelas das abas vêm no fim: antes,
/// o ansi e o brights cairiam na última delas.
pub fn wezterm_theme(p: &TerminalPalette, accent: &str, on_accent: &str) -> String {
    let array = |colors: &[String]| format!("[{}]", colors.iter().map(|c| format!("\"{c}\"")).collect::<Vec<_>>().join(", "));
    let rows = [
        ("foreground", &p.foreground),
        ("background", &p.background),
        ("cursor_bg", &p.cursor),
        ("cursor_fg", &p.cursor_text),
        ("cursor_border", &p.cursor),
        ("selection_fg", &p.selection_foreground),
        ("selection_bg", &p.selection_background),
    ];
    let tabs = [
        ("active_tab", accent, on_accent),
        ("inactive_tab", &p.background, &p.foreground),
        ("inactive_tab_hover", &p.ansi[8], &p.background),
        ("new_tab", &p.background, &p.foreground),
        ("new_tab_hover", accent, on_accent),
    ];
    format!(
        "{HEAD}[metadata]\nname = \"Swaydesk\"\n\n[colors]\n{}ansi = {}\nbrights = {}\n{WEZTERM_TABS}background = \"{}\"\n{}",
        rows.iter().map(|(k, v)| format!("{k} = \"{v}\"\n")).collect::<String>(),
        array(&p.ansi[..8]),
        array(&p.ansi[8..]),
        p.background,
        tabs.iter().map(|(tab, bg, fg)| format!("\n[colors.tab_bar.{tab}]\nbg_color = \"{bg}\"\nfg_color = \"{fg}\"\n")).collect::<String>()
    )
}

pub fn btop_theme(p: &TerminalPalette, accent: &str) -> String {
    let a = &p.ansi;
    let mut rows: Vec<(String, &str)> = [
        ("main_bg", p.background.as_str()),
        ("main_fg", &p.foreground),
        ("title", &p.foreground),
        ("hi_fg", accent),
        ("selected_bg", &p.selection_background),
        ("selected_fg", &p.selection_foreground),
        ("inactive_fg", &a[8]),
        ("graph_text", &p.foreground),
        ("meter_bg", &a[8]),
        ("proc_misc", accent),
        ("cpu_box", &a[8]),
        ("mem_box", &a[8]),
        ("net_box", &a[8]),
        ("proc_box", &a[8]),
        ("div_line", &a[8]),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect();
    for (name, [start, mid, end]) in [
        ("temp", [2, 3, 1]),
        ("cpu", [2, 3, 1]),
        ("free", [6, 14, 4]),
        ("cached", [4, 12, 6]),
        ("available", [3, 11, 2]),
        ("used", [2, 3, 1]),
        ("download", [4, 12, 14]),
        ("upload", [5, 13, 11]),
        ("process", [2, 3, 1]),
    ] {
        rows.push((format!("{name}_start"), &a[start]));
        rows.push((format!("{name}_mid"), &a[mid]));
        rows.push((format!("{name}_end"), &a[end]));
    }
    HEAD.to_string() + &rows.iter().map(|(k, v)| format!("theme[{k}]=\"{v}\"\n")).collect::<String>()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;
    use swaydesk_common::config::parse_config;

    fn temp_dir(test: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("swaydesk-theme-apps-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn exe(dir: &std::path::Path, name: &str, mode: u32) {
        std::fs::write(dir.join(name), "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(dir.join(name), std::fs::Permissions::from_mode(mode)).unwrap();
    }

    #[test]
    fn only_the_installed_apps_show_in_the_themes_order() {
        let dir = temp_dir("installed");
        exe(&dir, "foot", 0o755);
        exe(&dir, "kitty", 0o755);
        exe(&dir, "btop", 0o644); // sem o x não conta
        exe(&dir, "zed", 0o755); // um app que o Tema não pinta
        let path = std::ffi::OsString::from(format!("/nonexistent:{}", dir.display()));
        let found = (installed(&path), installed("".as_ref()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(found, (vec!["kitty", "foot"], Vec::<&str>::new()));
    }

    #[test]
    fn the_rows_have_each_installed_app_its_name_and_its_switch() {
        let (config, _) = parse_config("[enabled.theme_apps]\nwezterm = true\nkitty = false\n");
        let rows = rows(&["kitty", "wezterm", "btop"], &config);
        assert_eq!(rows, vec![("kitty", "kitty", false), ("wezterm", "WezTerm", true), ("btop", "btop", false)]);
        assert_eq!(rows_names(), vec!["kitty", "herdr", "Alacritty", "Ghostty", "WezTerm", "foot", "btop"]);
    }

    fn rows_names() -> Vec<&'static str> {
        PROGRAMS.iter().map(|(app, _)| name(app)).collect()
    }

    #[test]
    fn the_include_goes_at_the_end_once_and_comes_out_with_its_mark() {
        let line = "include swaydesk-theme.conf";
        let on = with_include("font_size 12", line, None);
        assert_eq!(on, format!("font_size 12\n\n{MARK}\n{line}\n"));
        assert_eq!(with_include(&on, line, None), on);
        assert_eq!(with_include("", line, None), format!("{MARK}\n{line}\n"));
        // Editado à mão depois: a marca, a linha e a linha em branco antes dela saem
        assert_eq!(without_include(&format!("{on}# o meu fim\n"), line, None), "font_size 12\n# o meu fim\n");
        assert_eq!(without_include("font_size 12\n", line, None), "font_size 12\n");
    }

    #[test]
    fn on_and_off_cycles_give_back_the_original_text() {
        for (text, line, header) in [
            ("# o meu kitty\nfont_size 12\n", "include swaydesk-theme.conf", None),
            ("[main]\nfont=x\n\n[colors]\nalpha=0.9\n", "include=~/.config/foot/swaydesk-theme.ini", Some("[main]")),
            ("", "config-file = swaydesk-theme", None),
        ] {
            let mut current = text.to_string();
            for _ in 0..3 {
                current = without_include(&with_include(&current, line, header), line, header);
            }
            assert_eq!(current, text);
        }
    }

    #[test]
    fn a_header_goes_with_the_include_at_the_end() {
        let line = "include=~/.config/foot/swaydesk-theme.ini";
        assert_eq!(with_include("font=Mono\n\n[colors]\nalpha=0.9\n", line, Some("[main]")),
                   format!("font=Mono\n\n[colors]\nalpha=0.9\n\n{MARK}\n[main]\n{line}\n"));
    }

    #[test]
    fn a_path_under_home_starts_with_a_tilde() {
        let home = Path::new("/home/u");
        assert_eq!(home_path(Path::new("/home/u/conf/foot/swaydesk-theme.ini"), home), "~/conf/foot/swaydesk-theme.ini");
        assert_eq!(home_path(Path::new("/srv/conf/foot/swaydesk-theme.ini"), home), "/srv/conf/foot/swaydesk-theme.ini");
    }

    #[test]
    fn the_theme_files_have_the_palette() {
        let p = crate::terminal_palette::for_accent(true, "#e82127");
        let kitty = kitty_theme(&p, "#e82127", "#ffffff");
        assert!(kitty.starts_with(HEAD));
        for line in [format!("background {}\n", p.background), format!("color15 {}\n", p.ansi[15]),
                     "active_tab_background #e82127\n".to_string(), "active_tab_foreground #ffffff\n".to_string()] {
            assert!(kitty.contains(&line), "{line}");
        }
        let (old, new) = (foot_theme(&p, true), foot_theme(&p, false));
        assert!(old.contains("[colors]\n") && old.contains(&format!("bright7={}\n", &p.ansi[15][1..])), "{old}");
        assert!(new.contains("[colors-dark]\n") && new.contains("[colors-light]\n") && !new.contains("[colors]"), "{new}");
        let ghostty = ghostty_theme(&p);
        assert!(ghostty.contains(&format!("palette = 0={}\n", p.ansi[0])) && ghostty.contains(&format!("cursor-text = {}\n", p.cursor_text)));
    }

    #[test]
    fn alacritty_gets_the_import_in_its_general_table_or_a_new_one() {
        let line = r#"import = ["~/.config/alacritty/swaydesk-theme.toml"]"#;
        let plain = "[font]\nsize = 11\n";
        let on = alacritty_link(plain, line, true, false).unwrap();
        assert_eq!(on, format!("[font]\nsize = 11\n\n{MARK}\n[general]\n{line}\n"));
        assert_eq!(alacritty_link(&on, line, false, false).unwrap(), plain);
        let general = "[general]\nlive_config_reload = true\n";
        let on = alacritty_link(general, line, true, false).unwrap();
        assert_eq!(on, format!("[general]\n{MARK}\n{line}\nlive_config_reload = true\n"));
        assert_eq!(alacritty_link(&on, line, true, false).unwrap(), on);
        assert_eq!(alacritty_link(&on, line, false, false).unwrap(), general);
        assert_eq!(alacritty_link("[general]\nimport = [\"mine.toml\"]\n", line, true, false), None);
    }

    #[test]
    fn alacritty_before_0_14_gets_the_loose_import_before_the_first_table() {
        let line = r#"import = ["~/.config/alacritty/swaydesk-theme.toml"]"#;
        let plain = "# o meu\n[font]\nsize = 11\n";
        let on = alacritty_link(plain, line, true, true).unwrap();
        assert_eq!(on, format!("# o meu\n{MARK}\n{line}\n\n[font]\nsize = 11\n"));
        assert_eq!(alacritty_link(&on, line, true, true).unwrap(), on);
        assert_eq!(alacritty_link(&on, line, false, true).unwrap(), plain);
        assert_eq!(alacritty_link("", line, true, true).unwrap(), format!("{MARK}\n{line}\n"));
    }

    #[test]
    fn the_other_theme_files_parse_and_have_the_palette() {
        let p = crate::terminal_palette::for_accent(true, "#e82127");
        let alacritty: toml::Table = alacritty_theme(&p).parse().unwrap();
        assert_eq!(alacritty["colors"]["normal"]["black"].as_str(), Some(p.ansi[0].as_str()));
        assert_eq!(alacritty["colors"]["bright"]["white"].as_str(), Some(p.ansi[15].as_str()));
        let wezterm: toml::Table = wezterm_theme(&p, "#e82127", "#ffffff").parse().unwrap();
        assert_eq!(wezterm["metadata"]["name"].as_str(), Some("Swaydesk"));
        // O ansi e o brights ficam em [colors]: depois das tabelas das abas, cairiam na última delas
        assert_eq!(wezterm["colors"]["ansi"][0].as_str(), Some(p.ansi[0].as_str()));
        assert_eq!(wezterm["colors"]["brights"][7].as_str(), Some(p.ansi[15].as_str()));
        let tab_bar = wezterm["colors"].get("tab_bar").expect("no [colors.tab_bar]");
        assert_eq!(tab_bar["background"].as_str(), Some(p.background.as_str()));
        for (tab, bg, fg) in [
            ("active_tab", "#e82127", "#ffffff"),
            ("new_tab_hover", "#e82127", "#ffffff"),
            ("inactive_tab", &p.background, &p.foreground),
            ("new_tab", &p.background, &p.foreground),
            ("inactive_tab_hover", &p.ansi[8], &p.background),
        ] {
            assert_eq!((tab_bar[tab]["bg_color"].as_str(), tab_bar[tab]["fg_color"].as_str()), (Some(bg), Some(fg)), "{tab}");
        }
        let btop = btop_theme(&p, "#e82127");
        assert!(btop.contains("theme[hi_fg]=\"#e82127\"\n") && btop.contains(&format!("theme[main_bg]=\"{}\"\n", p.background)));
    }

    // Todas as paletas prontas, e o gerador numa grade de destaques: a aba sob o ponteiro tem 4,5:1 nos dois estilos
    #[test]
    fn the_hovered_wezterm_tab_is_readable_in_every_palette() {
        let mut accents: Vec<String> = crate::terminal_palette::presets().iter().map(|p| p.accent.clone()).collect();
        let steps = || (0..=255).step_by(51);
        accents.extend(steps().flat_map(|r| steps().flat_map(move |g| steps().map(move |b| format!("#{r:02x}{g:02x}{b:02x}")))));
        for accent in &accents {
            for dark in [true, false] {
                let p = crate::terminal_palette::for_accent(dark, accent);
                let scheme: toml::Table = wezterm_theme(&p, accent, "#ffffff").parse().unwrap();
                let tab = &scheme["colors"]["tab_bar"]["inactive_tab_hover"];
                let ratio = crate::terminal_palette::contrast(tab["fg_color"].as_str().unwrap(), tab["bg_color"].as_str().unwrap());
                assert!(ratio >= 4.5, "{accent} dark={dark}: {ratio:.2}");
            }
        }
    }

    #[test]
    fn a_switch_writes_its_key_and_keeps_the_rest() {
        let dir = temp_dir("set");
        let file = dir.join("config.toml");
        std::fs::write(&file, "# o meu config\naccent = \"#199ca8\"\n\n[enabled]\ndock = false # sem dock\n").unwrap();
        set(&file, "kitty", true).unwrap();
        set(&file, "foot", true).unwrap();
        set(&file, "foot", false).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        let bad = set(&file, "zed", true);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(text.starts_with("# o meu config\naccent = \"#199ca8\"\n\n[enabled]\ndock = false # sem dock\n"), "{text}");
        let (config, warnings) = parse_config(&text);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(config.theme_app("kitty"), "{text}");
        // Desligar grava false: a chave do usuário vence a camada do sistema, que poderia ligar o app
        assert!(!config.theme_app("foot") && text.contains("foot = false"), "{text}");
        assert!(bad.is_err(), "um app que o Tema não conhece não é gravado");
    }

    #[test]
    fn a_commented_line_keeps_its_comment_and_a_new_key_ends_the_table() {
        // O mesmo caso do Python: o comentário da linha fica, e a chave nova entra no fim da tabela
        let dir = temp_dir("comment");
        let file = dir.join("config.toml");
        std::fs::write(&file, "[enabled.theme_apps]\nkitty = true  # mine\nfoot = true\n\n[effects]\nblur = true\n").unwrap();
        set(&file, "kitty", false).unwrap();
        set(&file, "btop", true).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(text, "[enabled.theme_apps]\nkitty = false  # mine\nfoot = true\nbtop = true\n\n[effects]\nblur = true\n");
    }

    #[test]
    fn a_header_without_a_final_newline() {
        let dir = temp_dir("no-newline");
        let file = dir.join("config.toml");
        std::fs::write(&file, "accent = \"#199ca8\"\n[enabled.theme_apps]").unwrap();
        let result = set(&file, "kitty", true);
        let text = std::fs::read_to_string(&file).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        result.unwrap();
        assert_eq!(text, "accent = \"#199ca8\"\n[enabled.theme_apps]\nkitty = true\n");
    }

    #[test]
    fn an_invalid_config_is_left_alone() {
        let dir = temp_dir("invalid");
        let file = dir.join("config.toml");
        std::fs::write(&file, "accent = \n").unwrap();
        let result = set(&file, "kitty", true);
        let text = std::fs::read_to_string(&file).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(result.is_err());
        assert_eq!(text, "accent = \n");
    }
}
