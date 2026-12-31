//! Os temas GTK instalados e a troca de tema em todo o desktop: o porte do `sway_themes.py`.
use std::collections::BTreeMap;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::Duration;

use regex::Regex;
use swaydesk_common::config::{self, contrast_with_white, is_accent, load_config, papirus_color, Config, Effects, Palette, DEFAULT_ACCENT};
use swaydesk_common::config_edit::{self, Edit};
use swaydesk_common::i18n::tr;
use swaydesk_common::resident::own_uid;

use crate::desktop::{self as dc, ICONS_WRAPPER, ICONS_WRAPPER_ALT};
use crate::families::{self as sf, Style};
use crate::papirus as sp;
use crate::terminal_palette::TerminalPalette;
use crate::theme_apps as ta;
use crate::{command_name, fill, fill_one, run, run_error, run_timeout, Error};

/// Em ordem: a primeira definição encontrada é a cor do tema
const COLOR_NAMES: &[&str] = &["accent_color", "theme_selected_bg_color", "selected_bg_color"];
/// Com o branco: acima disso, a cor está mais perto do preto que do branco
const MID_GREY_CONTRAST: f64 = 4.58;
const FALLBACK_GSETTINGS: &str = "/usr/bin/gsettings";
const DCONF: &str = "/usr/bin/dconf";
const INTERFACE: &str = "org.gnome.desktop.interface";
/// Os ícones de bandeja do KDE só existem no Breeze: com o Breeze Dark instalado, o tema gerado o herda
const FALLBACK_ICONS: &str = "breeze-dark";

#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub name: String,
    /// None: o tema não define a cor no CSS
    pub accent: Option<String>,
    /// None: não há ícones com o nome correspondente
    pub icons: Option<String>,
    pub dark: bool,
}

pub fn accent_of(css: &str) -> Option<String> {
    COLOR_NAMES.iter().find_map(|name| dc::defined_color(css, name))
}

fn read_lossy(path: &Path) -> std::io::Result<String> {
    std::fs::read(path).map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// Se o tema de ícones, ou um dos que ele herda, tem ícones coloridos de apps.
pub fn has_app_icons(name: &str, seen: &mut Vec<String>) -> bool {
    if seen.iter().any(|s| s == name) || name == "hicolor" {
        return false;
    }
    seen.push(name.to_string());
    for base in dc::icon_dirs() {
        let index = base.join(name).join("index.theme");
        if !index.is_file() {
            continue;
        }
        let Ok(text) = read_lossy(&index) else { return false };
        let line = |key: &str| text.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix('=').map(str::to_string));
        for folder in line("Directories").map(|d| d.split(',').map(|s| s.trim().to_string()).collect::<Vec<_>>()).unwrap_or_default() {
            let parts: Vec<&str> = folder.split('/').collect();
            if parts.contains(&"apps") && !parts.iter().any(|p| p.contains("symbolic")) && base.join(name).join(&folder).is_dir() {
                return true;
            }
        }
        let inherits = line("Inherits").map(|i| i.split(',').map(|s| s.trim().to_string()).collect::<Vec<_>>()).unwrap_or_default();
        return inherits.iter().any(|parent| has_app_icons(parent, seen));
    }
    false
}

/// O nome sem os -Darker, -Dark e -dark seguidos de - ou do fim (o `-(Darker|Dark|dark)(?=-|$)` do Python).
fn without_dark(theme: &str) -> String {
    let mut out = String::new();
    let mut rest = theme;
    'scan: while !rest.is_empty() {
        if rest.starts_with('-') {
            for token in ["-Darker", "-Dark", "-dark"] {
                if let Some(after) = rest.strip_prefix(token) {
                    if after.is_empty() || after.starts_with('-') {
                        rest = after;
                        continue 'scan;
                    }
                }
            }
        }
        let c = rest.chars().next().unwrap_or_default();
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    out
}

/// Mint-Y-Dark-Red usa os ícones Mint-Y-Red. Sem ícones de apps no tema correspondente, ficam os atuais.
pub fn icons_for(theme: &str) -> Option<String> {
    let name = without_dark(theme);
    (dc::icons_installed(&name) && has_app_icons(&name, &mut Vec::new())).then_some(name)
}

/// Pelas cores do tema, porque o nome engana. Sem cores no CSS, o nome.
pub fn dark_of(name: &str, css: &str) -> bool {
    let background = dc::defined_color(css, "theme_bg_color");
    let text = dc::defined_color(css, "theme_fg_color");
    match (background, text) {
        (Some(bg), Some(fg)) => contrast_with_white(&fg) < contrast_with_white(&bg),
        (Some(bg), None) => contrast_with_white(&bg) > MID_GREY_CONTRAST,
        _ => dc::is_dark(name),
    }
}

pub fn theme_is_dark(name: &str) -> bool {
    for base in dc::theme_dirs() {
        if let Ok(css) = read_lossy(&base.join(name).join("gtk-3.0/gtk.css")) {
            return dark_of(name, &css);
        }
    }
    dc::is_dark(name)
}

fn read_theme(name: &str, css_file: &Path) -> std::io::Result<Theme> {
    let css = read_lossy(css_file)?;
    Ok(Theme { name: name.to_string(), accent: accent_of(&css), icons: icons_for(name), dark: dark_of(name, &css) })
}

/// O casefold do Python, para a ordem: o minúsculo basta para os nomes de temas.
fn fold(name: &str) -> String {
    name.to_lowercase()
}

/// Os temas com GTK 3, por nome. O tema do usuário vence o do sistema com o mesmo nome.
pub fn discover() -> Vec<Theme> {
    let mut found: BTreeMap<String, Theme> = BTreeMap::new();
    for base in dc::theme_dirs() {
        let Ok(entries) = std::fs::read_dir(&base) else { continue };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let css = entry.path().join("gtk-3.0/gtk.css");
            if !found.contains_key(&name) && css.is_file() {
                if let Ok(theme) = read_theme(&name, &css) {
                    found.insert(name, theme);
                }
            }
        }
    }
    with_built_in(&mut found);
    let mut themes: Vec<Theme> = found.into_values().collect();
    themes.sort_by_key(|t| fold(&t.name)); // estável: no empate do casefold, a ordem do nome
    themes
}

/// O aviso para quem pediu um tema que não existe. None: está instalado.
pub fn missing_note(config: &Config) -> Option<String> {
    if swaydesk_common::gtk_theme::usable(&config.gtk_theme, dc::theme_installed) {
        return None;
    }
    Some(missing_text(&config.gtk_theme, &dc::effective_gtk_theme(config)))
}

/// A frase do aviso. Sem outro tema no lugar (o Adwaita-dark sem a pasta, que a libgtk traz), não diz que usa o que falta.
pub fn missing_text(wanted: &str, used: &str) -> String {
    if wanted == used {
        return fill_one(&tr("%s is not installed"), wanted);
    }
    fill(&tr("%(wanted)s is not installed: using %(used)s"), &[("wanted", wanted), ("used", used)])
}

/// As partes do "Will apply:": o tema, os ícones e, com a cor das pastas, "<cor> folders". Uma parte que falta
/// (nenhum tema de ícones instalado, por exemplo) diz "(none)". O mesmo do summary_parts do sway_themes.py.
pub fn summary_parts(theme: Option<&str>, icons: Option<&str>, folders: Option<&str>) -> Vec<String> {
    let part = |value: Option<&str>| value.filter(|v| !v.is_empty()).map_or_else(|| tr("(none)"), str::to_string);
    let mut parts = vec![part(theme), part(icons)];
    parts.extend(folders.map(|color| fill_one(&tr("%s folders"), color)));
    parts
}

/// O aviso de quem nunca aplicou um tema (um Sway puro, só com os pacotes): sem o gtk_theme no config do usuário,
/// a página mostra os padrões, não o que a sessão usa. Um config ilegível é do usuário: None. O mesmo do
/// unapplied_note do sway_themes.py.
pub fn unapplied_note(file: &Path) -> Option<String> {
    let table = match std::fs::read_to_string(file) {
        Ok(text) => text.parse::<toml::Table>().ok()?,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => toml::Table::new(),
        Err(_) => return None,
    };
    (!table.contains_key("gtk_theme")).then(|| tr("Nothing applied yet: the desktop keeps its current look until you press Apply"))
}

/// Por que a cor de destaque não foi para os gtk.css: outro desktop instalado (o GTK os lê em toda sessão), ou um
/// gtk.css que não é daqui. Os mesmos textos do gtk_css_notes do sway_themes.py.
pub fn gtk_css_notes(kept: &[String], others: &[String]) -> Vec<String> {
    let mut notes = Vec::new();
    if !others.is_empty() {
        notes.push(fill_one(
            &tr("Another desktop is installed (%s), so the accent color is not written to ~/.config/gtk-3.0/gtk.css and gtk-4.0/gtk.css, which every desktop reads: in Sway, Swaydesk's apps get the exact color, the libadwaita apps the nearest of their own accent colors, and the GTK 3 apps keep the theme's color"),
            &others.join(", "),
        ));
    }
    let css: Vec<String> = kept.iter().filter(|n| n.ends_with("gtk.css")).map(|n| format!("~/.config/{n}")).collect();
    if !css.is_empty() {
        notes.push(fill_one(&tr("%s is not from the Theme app and was left as it was: the GTK apps don't get the accent color from it"), &css.join(", ")));
    }
    notes
}

/// As notas do gtk.css como as coisas estão agora, sem aplicar nada: o aviso fixo do app Tema (antes, só aparecia
/// depois de Aplicar, e sumia).
pub fn gtk_css_status() -> Vec<String> {
    gtk_css_notes(&dc::gtk_css_kept(&dc::config_home()), &dc::other_desktops())
}

/// O aviso para o adw-gtk3 com o snapd-desktop-integration (o Ubuntu Desktop): os snaps não o têm, e o snapd pede a
/// cada login um snap de terceiros do tema (desktop::snap_theme_prompt). None: sem o problema.
pub fn snap_note(theme: &str) -> Option<String> {
    snap_note_with(theme, dc::snap_theme_prompt())
}

pub fn snap_note_with(theme: &str, snaps: bool) -> Option<String> {
    (snaps && theme.starts_with("adw-gtk3")).then(|| tr("Snap apps don't include adw-gtk3: snapd will ask at every login to install a third-party theme snap. Choose Adwaita to avoid this; snaps already have it."))
}

static KDE_IMPORT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"@import\s+(url\()?['"]?colors\.css"#).unwrap());

/// O aviso para um Breeze com o esquema de cores do KDE. None: sem o problema.
pub fn kde_colors_note(theme: &str) -> Option<String> {
    if !theme.starts_with("Breeze") {
        return None;
    }
    let base = dc::config_home().join("gtk-3.0");
    let css = read_lossy(&base.join("gtk.css")).ok()?;
    if !KDE_IMPORT.is_match(&css) || !base.join("colors.css").is_file() {
        return None;
    }
    Some(fill_one(
        &tr("%s takes its colors from the KDE color scheme (~/.config/gtk-3.0/colors.css): the GTK 3 apps follow it, not the style chosen here. Change the scheme in the KDE System Settings"),
        theme,
    ))
}

/// As sessões em que o app é da casa: o Sway e os outros compositores com layer-shell do projeto.
pub const OWN_DESKTOPS: [&str; 4] = ["sway", "hyprland", "river", "niri"];

/// O aviso para quem abre o app dentro de outro desktop (GNOME, KDE, Cinnamon...): o tema GTK e o de ícones
/// que ele grava são os mesmos desse desktop. Pelo XDG_CURRENT_DESKTOP; o SWAYSOCK confirma o Sway. Sem
/// XDG_CURRENT_DESKTOP, nenhum outro desktop. O `foreign_desktop_note` do sway_themes.py.
pub fn foreign_desktop_note(current_desktop: &str, swaysock: &str) -> Option<String> {
    let names: Vec<&str> = current_desktop.split(':').filter(|n| !n.is_empty()).collect();
    if names.is_empty() || !swaysock.is_empty() || names.iter().any(|n| OWN_DESKTOPS.contains(&n.to_lowercase().as_str())) {
        return None;
    }
    Some(fill_one(
        &tr("Open outside Sway (%s): the GTK and icon themes applied here also change the settings of that desktop"),
        &names.join(":"),
    ))
}

/// O mesmo, com o ambiente do processo.
pub fn foreign_desktop_note_here() -> Option<String> {
    let var = |name: &str| std::env::var(name).unwrap_or_default();
    foreign_desktop_note(&var("XDG_CURRENT_DESKTOP"), &var("SWAYSOCK"))
}

/// Roda a mudança na trava do sway-theme: dois cliques, ou o login e o app ao mesmo tempo, não gravam o
/// config e o tema de ícones juntos.
pub fn locked<T>(change: impl FnOnce() -> T) -> Result<T, Error> {
    let run_dir = std::env::var("XDG_RUNTIME_DIR").ok().filter(|d| !d.is_empty()).unwrap_or_else(|| "/tmp".into());
    // Sem truncar e sem seguir link: fora da sessão, a trava cai no /tmp, onde outro usuário poderia deixar
    // um link para um arquivo nosso
    let lock = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(format!("{run_dir}/sway-theme.lock"))?;
    // SAFETY: o flock recebe um descritor aberto, que vive até o fim da função
    if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX) } != 0 {
        return Err(Error::Io(std::io::Error::last_os_error()));
    }
    Ok(change()) // a trava sai ao fechar o arquivo
}

/// A pasta de estado do que veio da sway-desktop (accent-auto, icon-theme, as cópias de antes do tema): a nova
/// ou a velha, pelo `swaydesk_common::dirs`. Os marcadores que sempre foram da swaydesk/ não passam por aqui.
pub fn state_dir() -> PathBuf {
    swaydesk_common::dirs::state_dir()
}

/// Guarda o arquivo do usuário antes da primeira alteração. Depois, ele já é nosso.
fn backup_once(file: &Path, label: &str) -> std::io::Result<()> {
    let copy = state_dir().join("antes-do-sway-theme").join(label);
    if file.exists() && !copy.exists() {
        if let Some(parent) = copy.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(file, &copy)?;
        if let Ok(meta) = std::fs::metadata(file) {
            if let Ok(modified) = meta.modified() {
                let _ = std::fs::File::options().write(true).open(&copy).and_then(|f| f.set_modified(modified));
            }
        }
    }
    Ok(())
}

fn check_toml(text: &str) -> Result<(), Error> {
    text.parse::<toml::Table>().map(|_| ()).map_err(|err| Error::Value(err.message().to_string()))
}

/// O config.toml em duas partes: as chaves do começo e, a partir da primeira tabela ([effects]) com os
/// comentários logo acima dela, o resto. O split_tables do sway_themes.py.
pub fn split_tables(text: &str) -> (String, &str) {
    let mut starts = vec![0];
    starts.extend(text.match_indices('\n').map(|(i, _)| i + 1).filter(|&i| i < text.len()));
    let line = |i: usize| text[starts[i]..].lines().next().unwrap_or("");
    let Some(mut cut) = (0..starts.len()).find(|&i| line(i).trim_start_matches([' ', '\t']).starts_with('[')) else {
        return (text.to_string(), "");
    };
    while cut > 0 && line(cut - 1).trim_start().starts_with('#') {
        cut -= 1;
    }
    let at = starts.get(cut).copied().unwrap_or(text.len());
    (text[..at].to_string(), &text[at..])
}

/// Um valor do config.toml para o set_config_values.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Str(String),
    Bool(bool),
    Int(i64),
}

impl From<String> for Value {
    fn from(value: String) -> Self {
        Value::Str(value)
    }
}

impl From<&str> for Value {
    fn from(value: &str) -> Self {
        Value::Str(value.to_string())
    }
}

impl From<bool> for Value {
    fn from(value: bool) -> Self {
        Value::Bool(value)
    }
}

impl From<u32> for Value {
    fn from(value: u32) -> Self {
        Value::Int(i64::from(value))
    }
}

/// Troca só estas linhas do config.toml: os comentários e o resto ficam como estão. As chaves são as do começo
/// do arquivo, antes da primeira tabela ([effects]): uma chave nova entra ali, senão viraria parte da tabela.
pub fn set_config_values(file: &Path, values: &[(&str, Value)]) -> Result<(), Error> {
    let text = match std::fs::read_to_string(file) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(err) => return Err(err.into()),
    };
    check_toml(&text)?; // um arquivo inválido é do usuário: não muda nada
    let (mut head, tail) = split_tables(&text);
    let mut appended = false;
    for (key, value) in values {
        let line = match value {
            Value::Str(text) => format!("{key} = {}", serde_json::to_string(text).unwrap_or_default()),
            Value::Bool(flag) => format!("{key} = {flag}"),
            Value::Int(n) => format!("{key} = {n}"),
        };
        let pattern = Regex::new(&format!(r"(?m)^{}\s*=.*$", regex::escape(key))).expect("key pattern");
        if pattern.is_match(&head) {
            head = pattern.replacen(&head, 1, regex::NoExpand(&line)).into_owned();
        } else {
            if !head.is_empty() && !head.ends_with('\n') {
                head.push('\n');
            }
            head.push_str(&line);
            head.push('\n');
            appended = true;
        }
    }
    if appended && !tail.is_empty() && !head.ends_with("\n\n") {
        head.push('\n');
    }
    let text = head + tail;
    check_toml(&text)?;
    dc::write_file(&dc::resolved(file), &text)?;
    Ok(())
}

/// A cor das pastas do Papirus: a da config ou, sem ela, a mais perto do destaque. None se os ícones em uso
/// não são do Papirus.
pub fn folder_color(config: &Config) -> Option<String> {
    let name = dc::installed_icon_theme(config);
    let names = if sp::is_papirus(&name) { sp::available_colors(sp::theme_dir(&name).as_deref()) } else { Vec::new() };
    if names.contains(&config.folder_color) {
        return Some(config.folder_color.clone());
    }
    (!names.is_empty()).then(|| sp::nearest_color(&config.accent, &names))
}

/// O nome a gravar no dconf. Com o Papirus, o tema gerado, com as pastas na cor; com o Breeze Dark
/// instalado, ele herda o escolhido e o Breeze Dark. Com outro tema, o gerado herda o escolhido e, para os ícones
/// que faltam nele (os da Ajuda, da dock, dos popups), o Papirus do estilo (papirus), o Adwaita e o Breeze Dark.
pub fn gtk_icon_theme(name: &str, folders: Option<&str>, papirus: &str, remove: bool) -> String {
    if ["breeze", FALLBACK_ICONS].contains(&name) || dc::is_wrapper(name) {
        return name.to_string();
    }
    let inherits = icon_inherits(name, papirus, dc::icons_installed);
    let colored = if sp::is_papirus(name) { folders.filter(|f| !f.is_empty()) } else { None };
    // Sem cor nas pastas e sem nenhum de reserva instalado, o gerado não acrescenta nada
    if colored.is_none() && !inherits.iter().any(|i| i != name && i != "hicolor") {
        if remove {
            sp::remove();
        }
        return name.to_string();
    }
    let in_use = announced_icons();
    match sp::build(name, &inherits, colored, in_use.as_deref().map(|v| v.trim_matches('\''))) {
        Ok(wrapper) => wrapper.to_string(),
        Err(_) => name.to_string(),
    }
}

/// O Inherits do tema gerado: o escolhido, os de reserva instalados (para o Papirus, só o Breeze Dark) e o hicolor.
pub fn icon_inherits(name: &str, papirus: &str, installed: impl Fn(&str) -> bool) -> Vec<String> {
    let fallbacks: &[&str] = if sp::is_papirus(name) { &[FALLBACK_ICONS] } else { &[papirus, "Adwaita", FALLBACK_ICONS] };
    let mut inherits = vec![name.to_string()];
    inherits.extend(fallbacks.iter().filter(|f| **f != name && installed(f)).map(|f| f.to_string()));
    if name != "hicolor" {
        inherits.push("hicolor".to_string());
    }
    inherits
}

/// Gera (ou apaga) o tema dos ícones da config e devolve o nome a gravar no dconf.
pub fn config_icon_theme(config: &Config, remove: bool) -> String {
    let style = if theme_is_dark(&dc::effective_gtk_theme(config)) { Style::Dark } else { Style::Light };
    let papirus = sf::icons_for_style(style, config.look().light());
    gtk_icon_theme(&dc::installed_icon_theme(config), folder_color(config).as_deref(), papirus, remove)
}

/// Os ícones pedidos (--icons, o seletor do app): um dos que dá para escolher; o Papirus no estilo do tema.
pub fn resolve_icons(name: &str, chosen: &Theme, lit: bool) -> Result<String, Error> {
    let entry = crate::icon_themes::entry_of(name);
    if !crate::icon_themes::installed("").iter().any(|t| t.id == entry) {
        return Err(Error::Value(fill(&tr("unknown icon theme: %(name)s. See them with: %(command)s icons"), &[("name", name), ("command", command_name())])));
    }
    if entry != crate::icon_themes::PAPIRUS {
        return Ok(entry.to_string());
    }
    let style = sf::icons_for_style(sf::style_of(chosen), lit);
    Ok(std::iter::once(style).chain(sp::THEMES.iter().copied()).find(|n| dc::icons_installed(n)).unwrap_or(style).to_string())
}

fn dconf_values(config: &Config, icons: Option<String>) -> Vec<(&'static str, String)> {
    let theme = dc::effective_gtk_theme(config);
    let scheme = if theme_is_dark(&theme) { "prefer-dark" } else { "default" };
    vec![
        ("gtk-theme", theme),
        ("icon-theme", icons.unwrap_or_else(|| config_icon_theme(config, true))),
        ("color-scheme", scheme.to_string()),
    ]
}

/// O pid de um SWAYSOCK (sway-ipc.<uid>.<pid>.sock).
fn swaysock_pid(sock: &str) -> Option<String> {
    static SOCK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"sway-ipc\.\d+\.(\d+)\.sock$").unwrap());
    SOCK.captures(sock).map(|c| c[1].to_string())
}

/// O DCONF_PROFILE da sessão do Sway deste usuário ("" se ela não o tem), ou None sem sessão à vista. Serve a
/// um ambiente sem o DCONF_PROFILE da sessão (ssh, cron, um shell que exportou só o XDG_CURRENT_DESKTOP).
/// Primeiro o arquivo que o sway-session grava no login (session_file_profile); sem ele (uma sessão aberta
/// antes dele), os processos (sway_profile_in). SWAY_DESKTOP_PROC troca o /proc nos testes.
pub fn running_sway_profile() -> Option<String> {
    // SAFETY: getuid não falha nem toca memória
    let uid = unsafe { libc::getuid() };
    let proc = std::env::var_os("SWAY_DESKTOP_PROC").filter(|v| !v.is_empty()).map_or_else(|| PathBuf::from("/proc"), PathBuf::from);
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty());
    if let Some(profile) = runtime.and_then(|dir| session_file_profile(&Path::new(&dir).join(SESSION_PROFILE_FILE), &proc, uid)) {
        return Some(profile);
    }
    let sock_pid = std::env::var("SWAYSOCK").ok().as_deref().and_then(swaysock_pid);
    sway_profile_in(&proc, sock_pid.as_deref(), uid)
}

/// O arquivo do sway-session, no XDG_RUNTIME_DIR: o pid do Sway e o caminho do perfil (vazio numa sessão sem ele).
const SESSION_PROFILE_FILE: &str = "swaydesk/dconf-profile";

/// O perfil do arquivo do sway-session: só um arquivo comum do uid (um link não vale), e só com o Sway que o
/// gravou vivo (a pasta dura mais que ele: linger, um ssh, os segundos depois do logout; senão, None, e vale a
/// busca nos processos). Um perfil que não existe mais (o pacote saiu) vale como sessão sem perfil. Lê no
/// máximo 4 KiB; o conteúdo só decide se há perfil, nunca vira caminho de gravação.
fn session_file_profile(file: &Path, proc: &Path, uid: u32) -> Option<String> {
    use std::io::Read;
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::symlink_metadata(file).ok()?;
    if !meta.is_file() || meta.uid() != uid {
        return None;
    }
    let mut bytes = Vec::new();
    std::fs::File::open(file).ok()?.take(4096).read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let mut lines = text.lines();
    let pid = lines.next()?.trim();
    if pid.is_empty() || !pid.bytes().all(|b| b.is_ascii_digit()) || !our_sway_alive(proc, pid, uid) {
        return None;
    }
    let profile = lines.next().unwrap_or_default().trim();
    Some(if !profile.is_empty() && Path::new(profile).is_file() { profile.to_string() } else { String::new() })
}

/// Se o pid é um sway vivo do uid. Pelo comm e pelo uid real do status, que se leem mesmo no sway do Arch
/// (cap_sys_nice: não "dumpable", a pasta dele no /proc aparece como do root).
fn our_sway_alive(proc: &Path, pid: &str, uid: u32) -> bool {
    let dir = proc.join(pid);
    let is_sway = std::fs::read_to_string(dir.join("comm")).is_ok_and(|c| c.trim() == "sway");
    is_sway
        && std::fs::read_to_string(dir.join("status")).is_ok_and(|status| {
            status
                .lines()
                .find_map(|l| l.strip_prefix("Uid:"))
                .and_then(|ids| ids.split_whitespace().next()?.parse::<u32>().ok())
                == Some(uid)
        })
}

/// A sessão a seguir, entre os processos `sway` e `waybar` do uid (os de outro usuário não contam, como no
/// pgrep -u): o Sway do SWAYSOCK, se for um deles (um socket velho não é); senão, do menor pid, o primeiro com o
/// DCONF_PROFILE (um Sway aninhado de teste, sem o perfil, não decide). A Waybar herda o ambiente da sessão e,
/// ao contrário do Sway do Arch (cap_sys_nice), tem o environ legível. Um environ que não se lê não conta. Do
/// environ só se lê o DCONF_PROFILE, e nada dele vai para o log. "" quando há sessão nossa mas nenhuma com o
/// perfil.
fn sway_profile_in(proc: &Path, sock_pid: Option<&str>, uid: u32) -> Option<String> {
    use std::os::unix::fs::MetadataExt;
    // None: não é um processo da sessão que se possa ler; Some(perfil, ou "" sem ele)
    let profile_of = |pid: &str, names: &[&str]| -> Option<String> {
        let dir = proc.join(pid);
        let ours = std::fs::read_to_string(dir.join("comm")).is_ok_and(|c| names.contains(&c.trim()))
            && std::fs::metadata(&dir).is_ok_and(|m| m.uid() == uid);
        let environ = ours.then(|| std::fs::read(dir.join("environ")).ok()).flatten()?;
        let value = environ.split(|b| *b == 0).find_map(|item| item.strip_prefix(b"DCONF_PROFILE="));
        Some(value.map(|v| String::from_utf8_lossy(v).into_owned()).unwrap_or_default())
    };
    if let Some(profile) = sock_pid.and_then(|pid| profile_of(pid, &["sway"])) {
        return Some(profile);
    }
    let mut scanned: Vec<u64> = std::fs::read_dir(proc)
        .map(|dir| dir.filter_map(|e| e.ok()?.file_name().to_str()?.parse().ok()).collect())
        .unwrap_or_default();
    scanned.sort_unstable();
    let mut seen = false;
    for pid in scanned {
        match profile_of(&pid.to_string(), &["sway", "waybar", "swaydesk-topbar"]) {
            Some(profile) if !profile.is_empty() => return Some(profile),
            Some(_) => seen = true,
            None => {}
        }
    }
    seen.then(String::new)
}

/// Um Sway iniciado por um sway-session anterior ao perfil próprio lê a base normal do dconf. Sem o
/// DCONF_PROFILE no ambiente, vale o do Sway em execução: num shell de fora da sessão, ele pode não chegar.
pub fn legacy_session() -> bool {
    if std::env::var_os("DCONF_PROFILE").is_some_and(|v| !v.is_empty())
        || !std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|v| v == "sway")
    {
        return false;
    }
    running_sway_profile().is_none_or(|p| p.is_empty())
}

pub fn profiles() -> PathBuf {
    dc::share_dir().join("dconf")
}

/// Se a sessão do Sway lê o banco próprio. Quem o liga é o sway-session, que exporta o DCONF_PROFILE: nos
/// dotfiles, quando ~/.local/share/sway-desktop/dconf/sway (ou a da swaydesk) existe; nos pacotes (--package), o
/// do /usr/share/sway-desktop. Fora da sessão (ssh, cron), sem a variável, vale o Sway em execução: com os pacotes
/// não há arquivo no ~, e o tema ia para a base normal, que a sessão não lê (visto na VM: os apps GTK 4 ficavam
/// com o tema antigo). Um Sway sem o perfil (aberto do tty, sem o sway-session) lê a base normal.
fn sway_profile_in_use() -> bool {
    std::env::var_os("DCONF_PROFILE").is_some_and(|v| !v.is_empty())
        || swaydesk_common::dirs::data_dir().join("dconf/sway").is_file()
        || running_sway_profile().is_some_and(|p| !p.is_empty())
}

/// O DCONF_PROFILE da base do Sway, de onde quer que se rode. Numa sessão antiga, ou sem o banco próprio em
/// uso (nenhum Sway com o perfil, nem o dos dotfiles), nenhum.
fn dconf_profile(profile: &str) -> Option<PathBuf> {
    (!legacy_session() && sway_profile_in_use()).then(|| profiles().join(profile))
}

fn written_icons_file() -> PathBuf {
    state_dir().join("icon-theme")
}

/// O último tema de ícones que este código gravou no dconf; "" se não há registro.
fn written_icons() -> String {
    std::fs::read_to_string(written_icons_file()).map(|t| t.trim().to_string()).unwrap_or_default()
}

/// Sem o org.gnome.desktop.interface (o gsettings-desktop-schemas, um Recommends), nenhum app lê essas chaves: não
/// há o que gravar. Só o list-keys que roda e falha (o "No such schema"); um gsettings que nem roda é erro. Avisa
/// uma vez por processo. O mesmo do interface_schema_missing do sway_themes.py.
fn interface_schema_missing(gsettings: &str, profile: Option<&Path>) -> bool {
    static NOTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if matches!(run(&[gsettings, "list-keys", INTERFACE], profile), 0 | 127) {
        return false;
    }
    if !NOTED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        eprintln!("swaydesk-theme: no {INTERFACE} schema (gsettings-desktop-schemas): the dconf step is skipped");
    }
    true
}

/// Grava as chaves; None se deu certo (ou não há o schema), senão a causa da primeira que falhou.
fn write_dconf_error(values: &[(&str, String)]) -> Option<String> {
    let gsettings = std::env::var("SWAY_THEME_GSETTINGS").unwrap_or_else(|_| FALLBACK_GSETTINGS.into());
    let profile = dconf_profile("sway");
    let mut first_error = None;
    for (key, value) in values {
        let error = run_error(&[&gsettings, "set", INTERFACE, key, value], profile.as_deref());
        if *key == "icon-theme" && error.is_none() {
            let _ = dc::write_file(&written_icons_file(), &format!("{value}\n"));
        }
        first_error = first_error.or(error);
    }
    // Só depois de uma falha: no caminho normal, nenhuma chamada a mais
    first_error.filter(|_| !interface_schema_missing(&gsettings, profile.as_deref()))
}

fn write_dconf(values: &[(&str, String)]) -> bool {
    write_dconf_error(values).is_none()
}

/// Uma chave da base do Sway de volta ao padrão (gsettings reset). Devolve se deu certo (ou não há o schema).
fn reset_dconf(key: &str) -> bool {
    let gsettings = std::env::var("SWAY_THEME_GSETTINGS").unwrap_or_else(|_| FALLBACK_GSETTINGS.into());
    let profile = dconf_profile("sway");
    run(&[&gsettings, "reset", INTERFACE, key], profile.as_deref()) == 0 || interface_schema_missing(&gsettings, profile.as_deref())
}

/// Em Wayland, o GTK lê o tema daqui, pelo portal. O tamanho do cursor (para os apps que leem o gsettings: GTK 3,
/// Electron, o XWayland pelo portal) vai junto só na base própria do Sway: na base de todos (uma sessão antiga), a
/// troca de tema mudaria o cursor do GNOME; ali, só o `sway-theme cursor` o grava.
/// Devolve a causa de uma gravação que falhou (None: deu certo, ou não há o schema).
fn set_dconf_error(config: &Config, icons: Option<String>) -> Option<String> {
    let mut values = dconf_values(config, icons);
    if dconf_profile("sway").is_some() {
        values.push(("cursor-size", config.cursor_size.to_string()));
    }
    write_dconf_error(&values)
}

/// O valor só na base do Sway, como o dconf o mostra ('Mint-Y-Teal'); "" sem valor; None se falhou.
fn dconf_read(key: &str) -> Option<String> {
    let dconf = std::env::var("SWAY_THEME_DCONF").unwrap_or_else(|_| DCONF.into());
    let mut command = std::process::Command::new(dconf);
    command.args(["read", &format!("/{}/{key}", INTERFACE.replace('.', "/"))]);
    if let Some(profile) = dconf_profile("sway-only") {
        command.env("DCONF_PROFILE", profile);
    }
    let (code, out) = run_timeout(&mut command, Duration::from_secs(10))?;
    (code == 0).then(|| out.trim().to_string())
}

/// O tema GTK que a sessão mostra, para quem nunca aplicou um (um Sway puro): o gtk-theme do gsettings, na variante
/// escura com o color-scheme em prefer-dark. None se o gsettings não diz ou o tema não está instalado.
pub fn session_theme() -> Option<String> {
    let get = |key: &str| {
        let gsettings = std::env::var("SWAY_THEME_GSETTINGS").unwrap_or_else(|_| FALLBACK_GSETTINGS.into());
        let mut command = std::process::Command::new(gsettings);
        command.args(["get", INTERFACE, key]);
        if let Some(profile) = dconf_profile("sway-only") {
            command.env("DCONF_PROFILE", profile);
        }
        let (code, out) = run_timeout(&mut command, Duration::from_secs(5))?;
        (code == 0).then(|| out.trim().trim_matches('\'').to_string())
    };
    shown_theme(&get("gtk-theme")?, &get("color-scheme").unwrap_or_default(), dc::theme_installed)
}

fn shown_theme(theme: &str, scheme: &str, installed: impl Fn(&str) -> bool) -> Option<String> {
    let there = |name: &str| swaydesk_common::gtk_theme::usable(name, &installed);
    let dark = format!("{theme}-dark");
    // O Adwaita escuro vem na libgtk, como o claro. Sem a pasta ele não está na lista, e a página fica sem tema
    // escolhido; o Adwaita claro no lugar dele clarearia a sessão no primeiro Aplicar
    if scheme == "prefer-dark" && (theme == "Adwaita" || installed(&dark)) {
        return Some(dark);
    }
    (!theme.is_empty() && there(theme)).then(|| theme.to_string())
}

/// O icon-theme que os apps estão vendo, como o dconf o mostra ('Papirus'). Sem o dconf (o dconf-cli é só
/// recomendado), pelo gsettings, que é quem grava; None se nenhum dos dois diz.
fn announced_icons() -> Option<String> {
    dconf_read("icon-theme").or_else(|| {
        let gsettings = std::env::var("SWAY_THEME_GSETTINGS").unwrap_or_else(|_| FALLBACK_GSETTINGS.into());
        let mut command = std::process::Command::new(gsettings);
        command.args(["get", INTERFACE, "icon-theme"]);
        if let Some(profile) = dconf_profile("sway") {
            command.env("DCONF_PROFILE", profile);
        }
        let (code, out) = run_timeout(&mut command, Duration::from_secs(10))?;
        (code == 0 && !out.trim().is_empty()).then(|| out.trim().to_string())
    })
}

/// Só se a leitura funcionou e veio vazia: na dúvida, o valor é de alguém.
fn dconf_is_unset(key: &str) -> bool {
    dconf_read(key).as_deref() == Some("")
}

/// No login: sem um tema na base do Sway, grava o da config. Com um tema gravado, só o ícone.
pub fn init_dconf(config: &Config) -> bool {
    // O tamanho do cursor: na base própria do Sway, sempre o do config (um cursor_size mudado à mão vale no login);
    // na base de todos, só se ela não tem nenhum, como o resto. Sem conseguir ler, nada
    let size = config.cursor_size.to_string();
    let own = dconf_profile("sway").is_some();
    let mut size_ok = match dconf_read("cursor-size") {
        Some(current) if current != size && (own || current.is_empty()) => write_dconf(&[("cursor-size", size)]),
        _ => true,
    };
    // O cursor_theme escolhido no config (e instalado) também, na base própria. Sem a chave, o automático só preenche
    // uma base vazia, abaixo
    size_ok = chosen_cursor_dconf(config) && size_ok;
    let stored = dconf_read("gtk-theme");
    if stored.as_deref().is_some_and(|theme| !theme.is_empty()) {
        return refresh_icons(config) && size_ok;
    }
    // Sem tema gravado (ou sem como ler), um icon-theme com o nome de um gerado é nosso e segue o atual; outro pode
    // ser de alguém
    let generated = announced_icons().is_some_and(|name| dc::is_wrapper(name.trim_matches('\'')));
    let icons_ok = !generated || refresh_icons(config);
    if stored.is_none() {
        return icons_ok && size_ok;
    }
    let mut values = dconf_values(config, None);
    // O mesmo do seat do Sway (00-cursor.conf): sem isso, o cursor mudaria ao passar por cima dos apps GTK
    if let Some(cursor) = swaydesk_common::cursor::cursor_theme(&config.cursor_theme) {
        values.push(("cursor-theme", cursor));
    }
    let unset: Vec<(&str, String)> = values.into_iter().filter(|(key, _)| dconf_is_unset(key)).collect();
    write_dconf(&unset) && icons_ok && size_ok
}

fn written_cursor_file() -> PathBuf {
    state_dir().join("cursor-theme")
}

/// O cursor do config no gsettings da base própria do Sway, quando o gravado é outro. Com um cursor_theme instalado, ele,
/// e o arquivo de estado lembra que o valor é nosso. Sem a chave (ou com um tema fora de instalação), o automático, o
/// mesmo do seat, mas só no lugar do que este código gravou: um cursor que o usuário pôs por outro caminho fica. Na base
/// de todos (uma sessão antiga) ou com uma linha seat do config.d por cima do 00-cursor.conf (ela vence, e o
/// cursor_warnings avisa), nada. Devolve se não falhou. O chosen_cursor_dconf do sway_themes.py.
pub fn chosen_cursor_dconf(config: &Config) -> bool {
    if dconf_profile("sway").is_none() || !dc::later_seat_cursors().is_empty() {
        return true;
    }
    let automatic = swaydesk_common::cursor::cursor_theme(&config.cursor_theme);
    let chosen = &config.cursor_theme;
    let chosen_ok = !chosen.is_empty() && automatic.as_ref() == Some(chosen);
    let marker = written_cursor_file();
    let ours = std::fs::read_to_string(&marker).map(|t| t.trim().to_string()).unwrap_or_default();
    let Some(recorded) = dconf_read("cursor-theme") else { return true };
    if !chosen_ok && (ours.is_empty() || recorded != format!("'{ours}'")) {
        return true;
    }
    // Sem a chave e sem nenhum dos CURSOR_THEMES (o seat no "default"), o padrão do sistema: o reset
    let wanted = if chosen_ok { Some(chosen.clone()) } else { automatic };
    let ok = match wanted {
        Some(wanted) => recorded == format!("'{wanted}'") || write_dconf(&[("cursor-theme", wanted)]),
        None => reset_dconf("cursor-theme"),
    };
    if ok {
        // Só a lembrança de quem gravou: sem ela, o pior é um cursor que não volta ao automático
        let _ = if chosen_ok { dc::write_file(&marker, &format!("{chosen}\n")) } else { std::fs::remove_file(&marker) };
    }
    ok
}

/// No apply (o do app Tema), o cursor do config vale na hora, como uma troca de tamanho: o gsettings e, numa sessão do
/// Sway aberta, o seat e o XCURSOR_* do systemd e do D-Bus. Fora dela, o XCURSOR_* iria para os apps de outro desktop;
/// com uma linha seat do config.d por cima do 00-cursor.conf (o cursor_warnings avisa), quem vale é ela, e nada muda.
/// Devolve (o dconf não falhou, o ambiente da sessão não falhou). O refresh_cursor do sway_themes.py.
pub fn refresh_cursor(config: &Config) -> (bool, bool) {
    let ok = chosen_cursor_dconf(config);
    if !dc::later_seat_cursors().is_empty() {
        return (ok, true);
    }
    // Sem nenhum dos temas, o "default", como no 00-cursor.conf
    let theme = swaydesk_common::cursor::cursor_theme(&config.cursor_theme).unwrap_or_else(|| "default".to_string());
    let size = config.cursor_size.to_string();
    if run(&["swaymsg", "seat", "seat0", "xcursor_theme", &theme, &size], None) != 0 {
        return (ok, true);
    }
    let env = [format!("XCURSOR_THEME={theme}"), format!("XCURSOR_SIZE={size}")];
    (ok, run(&["dbus-update-activation-environment", "--systemd", &env[0], &env[1]], None) == 0)
}

/// Com um tema já gravado, só o ícone, e só se ainda é o da config. Outro valor é do usuário.
pub fn refresh_icons(config: &Config) -> bool {
    let wanted = config_icon_theme(config, true);
    let current = announced_icons();
    let written = written_icons();
    let names = [
        config.icon_theme.clone(),
        dc::installed_icon_theme(config),
        ICONS_WRAPPER.to_string(),
        ICONS_WRAPPER_ALT.to_string(),
        if written.is_empty() { ICONS_WRAPPER.to_string() } else { written },
    ];
    let ours = |value: &str| names.iter().any(|n| value == format!("'{n}'"));
    match current {
        Some(current) if ours(&current) && current != format!("'{wanted}'") => write_dconf(&[("icon-theme", wanted)]),
        _ => true,
    }
}

static KITTY_INCLUDE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^\s*include\s+current-theme\.conf\s*$").unwrap());

/// Grava só se mudou (no destino de um link). true se gravou.
fn write_if_changed(file: &Path, old: &str, new: &str) -> std::io::Result<bool> {
    if new == old {
        return Ok(false);
    }
    dc::write_file(&dc::resolved(file), new)?;
    Ok(true)
}

fn read_or_empty(file: &Path) -> std::io::Result<String> {
    match read_lossy(file) {
        Ok(text) => Ok(text),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(err) => Err(err),
    }
}

/// A lista, um caminho por linha, dos arquivos e pastas de config que o Tema criou para um app de fora.
fn created_list() -> PathBuf {
    state_dir().join("theme-apps/created")
}

fn created() -> std::io::Result<Vec<PathBuf>> {
    Ok(read_or_empty(&created_list())?.lines().map(PathBuf::from).collect())
}

fn write_created(paths: &[PathBuf]) -> std::io::Result<()> {
    if paths.is_empty() {
        return match std::fs::remove_file(created_list()) {
            Err(err) if err.kind() != std::io::ErrorKind::NotFound => Err(err),
            _ => Ok(()),
        };
    }
    dc::write_file(&created_list(), &paths.iter().map(|p| format!("{}\n", p.display())).collect::<String>())
}

/// Antes de escrever: anota o que ainda não existe de cada arquivo (ele e as pastas acima, dentro de ~/.config).
fn note_missing(files: &[&Path]) -> std::io::Result<()> {
    let root = dc::config_home();
    let mut list = created()?;
    let before = list.len();
    for file in files {
        for path in file.ancestors().take_while(|p| p.starts_with(&root) && *p != root) {
            if path.symlink_metadata().is_err_and(|err| err.kind() == std::io::ErrorKind::NotFound) && !list.iter().any(|p| p == path) {
                list.push(path.to_path_buf());
            }
        }
    }
    if list.len() == before { Ok(()) } else { write_created(&list) }
}

/// Ao desligar: do que o Tema criou em `base`, apaga os arquivos que ficaram vazios e as pastas que ficaram vazias.
/// Um arquivo com algo dentro, ou que virou link, é do usuário. Um foot.ini vazio que sobrasse valeria no lugar do de
/// /etc/xdg.
fn remove_created(base: &Path) -> std::io::Result<()> {
    let (mut ours, rest): (Vec<PathBuf>, Vec<PathBuf>) = created()?.into_iter().partition(|p| p.starts_with(base));
    if ours.is_empty() {
        return Ok(());
    }
    ours.sort_by_key(|p| std::cmp::Reverse(p.components().count()));  // os de dentro antes das pastas
    for path in ours {
        match path.symlink_metadata() {
            Ok(meta) if meta.is_file() && meta.len() == 0 => std::fs::remove_file(&path)?,
            Ok(meta) if meta.is_dir() => {
                let _ = std::fs::remove_dir(&path);  // só sai vazia
            }
            _ => {}
        }
    }
    write_created(&rest)
}

/// Liga (on) o arquivo de cores no config do app, ou o desliga: tira a linha e o arquivo nossos. true se algo
/// mudou; o arquivo do app só é gravado quando muda.
fn link_theme(conf: &Path, theme: &Path, line: &str, text: &str, on: bool, header: Option<&str>) -> std::io::Result<bool> {
    let old = read_or_empty(conf)?;
    if on {
        note_missing(&[conf, theme])?;
        dc::write_file(&dc::resolved(theme), text)?;
        write_if_changed(conf, &old, &ta::with_include(&old, line, header))?;
        return Ok(true);
    }
    let mut changed = !old.is_empty() && write_if_changed(conf, &old, &ta::without_include(&old, line, header))?;
    if theme.exists() {
        std::fs::remove_file(theme)?;
        changed = true;
    }
    if let Some(base) = conf.parent() {
        remove_created(base)?;
    }
    Ok(changed)
}

/// O kitty: o current-theme.conf, se o kitty.conf já o inclui (como até a 0.2.0); senão, o swaydesk-theme.conf e a
/// linha include no fim do kitty.conf. Desligado, o current-theme.conf ainda nosso volta à cópia de antes da primeira
/// mudança (sem ela, um arquivo sem cores: o include continua achando o arquivo). None: nada mudou.
fn update_kitty(colors: &Palette, palette: &TerminalPalette, on: bool) -> Result<Option<bool>, std::io::Error> {
    let base = dc::config_home().join("kitty");
    let config = read_or_empty(&base.join("kitty.conf"))?;
    let legacy = KITTY_INCLUDE.is_match(&config);
    let text = ta::kitty_theme(palette, &colors.accent, &colors.on_accent);
    let theme = base.join("current-theme.conf");
    let changed = if on && legacy {
        backup_once(&theme, "kitty-current-theme.conf")?;
        write_if_changed(&theme, &read_or_empty(&theme)?, &text)?
    } else {
        let mut changed = link_theme(&base.join("kitty.conf"), &base.join("swaydesk-theme.conf"), "include swaydesk-theme.conf", &text, on, None)?;
        if !on && legacy && read_or_empty(&theme)?.starts_with(ta::HEAD) {
            let copy = state_dir().join("antes-do-sway-theme").join("kitty-current-theme.conf");
            let back = if copy.exists() { read_lossy(&copy)? } else { ta::NEUTRAL.to_string() };
            dc::write_file(&dc::resolved(&theme), &back)?;
            changed = true;
        }
        changed
    };
    if !changed {
        return Ok(None);
    }
    run(&["pkill", "-USR1", "-u", &own_uid(), "-x", "kitty"], None);
    Ok(Some(true))
}

/// O foot instalado é anterior à 1.26 (a seção [colors])? Sem ele, ou sem a versão, não.
fn foot_before_126() -> bool {
    static VERSION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"foot version:? (\d+)\.(\d+)").unwrap());
    let mut command = std::process::Command::new("foot");
    command.arg("--version");
    let Some((_, out)) = run_timeout(&mut command, Duration::from_secs(5)) else { return false };
    VERSION.captures(&out).is_some_and(|c| (c[1].parse::<u32>().unwrap_or(0), c[2].parse::<u32>().unwrap_or(0)) < (1, 26))
}

/// No login, as cores do foot ligado são gravadas de novo: uma atualização dele pode ter mudado a seção que ele lê
/// (a 1.28 recusa o [colors], e cada janela abre com o erro).
pub fn refresh_foot(config: &Config) -> Result<(), std::io::Error> {
    if config.theme_app("foot") {
        theme_app_update("foot", config, &config::palette(config), &mut Vec::new())?;
    }
    Ok(())
}

/// O foot: um [main] com o include= no fim do foot.ini (vale nas janelas novas).
fn update_foot(palette: &TerminalPalette, on: bool) -> Result<Option<bool>, std::io::Error> {
    let base = dc::config_home().join("foot");
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let line = format!("include={}", ta::home_path(&base.join("swaydesk-theme.ini"), &home));
    let changed = link_theme(&base.join("foot.ini"), &base.join("swaydesk-theme.ini"), &line, &ta::foot_theme(palette, foot_before_126()), on, Some("[main]"))?;
    Ok(changed.then_some(true))
}

/// O Ghostty: o config-file no fim do config (o config.ghostty, se é ele que existe).
fn update_ghostty(palette: &TerminalPalette, on: bool) -> Result<Option<bool>, std::io::Error> {
    let base = dc::config_home().join("ghostty");
    let conf = if base.join("config.ghostty").exists() && !base.join("config").exists() { base.join("config.ghostty") } else { base.join("config") };
    let changed = link_theme(&conf, &base.join("swaydesk-theme"), "config-file = swaydesk-theme", &ta::ghostty_theme(palette), on, None)?;
    Ok(changed.then_some(true))
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
}

/// O Alacritty instalado é anterior à 0.14 (o import ainda solto, fora do [general])? Sem ele, não.
fn alacritty_before_014() -> bool {
    static VERSION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"alacritty (\d+)\.(\d+)").unwrap());
    let mut command = std::process::Command::new("alacritty");
    command.arg("--version");
    let Some((_, out)) = run_timeout(&mut command, Duration::from_secs(5)) else { return false };
    VERSION.captures(&out).is_some_and(|c| (c[1].parse::<u32>().unwrap_or(0), c[2].parse::<u32>().unwrap_or(0)) < (0, 14))
}

/// O Alacritty: o import no [general] do alacritty.toml (ele recarrega sozinho). Os imports vêm antes do arquivo: as
/// cores do próprio alacritty.toml ainda vencem. Com um import do usuário, só a nota com o que acrescentar.
fn update_alacritty(palette: &TerminalPalette, on: bool, notes: &mut Vec<String>) -> Result<Option<bool>, std::io::Error> {
    let base = dc::config_home().join("alacritty");
    let (conf, theme) = (base.join("alacritty.toml"), base.join("swaydesk-theme.toml"));
    let path = ta::home_path(&theme, &home());
    let line = format!("import = [\"{path}\"]");
    let old = read_or_empty(&conf)?;
    if on {
        note_missing(&[&conf, &theme])?;
        dc::write_file(&dc::resolved(&theme), &ta::alacritty_theme(palette))?;
    }
    let Some(new) = ta::alacritty_link(&old, &line, on, alacritty_before_014()) else {
        if !old.contains(&path) {
            notes.push(fill(&tr("Alacritty: %(file)s has its own import list: add \"%(theme)s\" to it"),
                            &[("file", &ta::home_path(&conf, &home())), ("theme", &path)]));
        }
        return Ok(Some(true));
    };
    if new != old {
        // Nunca grava um alacritty.toml que não seria TOML
        new.parse::<toml::Table>().map_err(|err| std::io::Error::new(std::io::ErrorKind::InvalidData, err.message().to_string()))?;
        write_if_changed(&conf, &old, &new)?;
    }
    if !on {
        let had_theme = theme.exists();
        if had_theme {
            std::fs::remove_file(&theme)?;
        }
        remove_created(&base)?;
        if had_theme {
            return Ok(Some(true));
        }
    }
    Ok((on || new != old).then_some(true))
}

fn wezterm_lua() -> PathBuf {
    let home = home().join(".wezterm.lua");
    if home.exists() { home } else { dc::config_home().join("wezterm/wezterm.lua") }
}

fn wezterm_scheme() -> PathBuf {
    dc::config_home().join("wezterm/colors/swaydesk.toml")
}

/// O WezTerm: só o esquema em colors/ (a pasta que ele já lê). O wezterm.lua é do usuário: o wezterm_missing diz o
/// que falta nele, na linha de comando e na seção dos apps de fora, e não na mensagem do Aplicar.
fn update_wezterm(colors: &Palette, palette: &TerminalPalette, on: bool) -> Result<Option<bool>, std::io::Error> {
    let scheme = wezterm_scheme();
    if !on {
        let had_scheme = scheme.exists();
        if had_scheme {
            std::fs::remove_file(&scheme)?;
        }
        remove_created(&dc::config_home().join("wezterm"))?;
        return Ok(had_scheme.then_some(true));
    }
    note_missing(&[&scheme])?;
    dc::write_file(&dc::resolved(&scheme), &ta::wezterm_theme(palette, &colors.accent, &colors.on_accent))?;
    Ok(Some(true))
}

/// O que falta no wezterm.lua para o WezTerm usar as cores: o aviso e o texto a copiar (vazio, se as linhas não cabem no
/// arquivo). None: nada falta, ou o interruptor está desligado.
pub fn wezterm_missing(config: &Config) -> Result<Option<(String, String)>, std::io::Error> {
    if !config.theme_app("wezterm") {
        return Ok(None);
    }
    let lua = wezterm_lua();
    let gap = ta::wezterm_gap(&read_or_empty(&lua)?, &ta::home_path(&wezterm_scheme(), &home()));
    let note = |text: String| fill(&text, &[("file", &ta::home_path(&lua, &home()))]);
    Ok(gap.map(|gap| match gap {
        ta::WeztermGap::File(text) => (note(tr("WezTerm: to use the theme's colors, put this in %(file)s, which is missing or empty.")), text),
        ta::WeztermGap::Lines(text) => (
            note(tr("WezTerm: to use the theme's colors, add this to %(file)s, just before \"return config\". The colors and tabs you set there still win.")),
            text,
        ),
        ta::WeztermGap::Scheme => (note(tr("WezTerm: to use the theme's colors, set color_scheme = \"Swaydesk\" in the settings that %(file)s returns.")), String::new()),
        ta::WeztermGap::Tabs => (
            note(tr("WezTerm: for the theme's colors in the tabs too, keep the settings of %(file)s in a variable named config and end the file with \"return config\". The Theme app then shows the line to add.")),
            String::new(),
        ),
    }))
}

/// No login, um esquema gravado até a 0.2.5 ganha as cores das abas, sem esperar a próxima troca de tema. Só o arquivo
/// igual ao que ela gravava com o tema em uso: um editado pelo usuário, ou apagado, fica como está.
pub fn refresh_wezterm(config: &Config) -> Result<(), std::io::Error> {
    if !config.theme_app("wezterm") {
        return Ok(());
    }
    let colors = config::palette(config);
    let palette = crate::terminal_palette::for_accent(dc::theme_dark(config), &colors.accent);
    let text = ta::wezterm_theme(&palette, &colors.accent, &colors.on_accent);
    let scheme = wezterm_scheme();
    let old = read_or_empty(&scheme)?;
    if text.split_once(ta::WEZTERM_TABS).is_some_and(|(before, _)| before == old) {
        dc::write_file(&dc::resolved(&scheme), &text)?;
    }
    Ok(())
}

static BTOP_LINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?m)^color_theme[ \t]*=[ \t]*"(.*)"[ \t]*$"#).unwrap());

/// O btop: o themes/swaydesk.theme e o color_theme do btop.conf; o valor de antes fica guardado e volta ao desligar.
/// O btop aberto grava o config dele ao sair: a nota diz como manter o tema.
fn update_btop(colors: &Palette, palette: &TerminalPalette, on: bool, notes: &mut Vec<String>) -> Result<Option<bool>, std::io::Error> {
    let base = dc::config_home().join("btop");
    let (conf, theme) = (base.join("btop.conf"), base.join("themes/swaydesk.theme"));
    let saved = state_dir().join("theme-apps/btop-color-theme");
    let old = read_or_empty(&conf)?;
    let found = BTOP_LINE.captures(&old).map(|c| (c.get(0).unwrap().range(), c[1].to_string()));
    if on {
        note_missing(&[&conf, &theme])?;
        dc::write_file(&dc::resolved(&theme), &ta::btop_theme(palette, &colors.accent))?;
        if found.as_ref().is_some_and(|(_, value)| value == "swaydesk") {
            return Ok(Some(true));
        }
        if let Some(parent) = saved.parent() {
            std::fs::create_dir_all(parent)?;
        }
        // Vazio: o btop.conf não tinha a linha, e ela sai de novo ao desligar
        std::fs::write(&saved, found.as_ref().map_or("", |(_, value)| value.as_str()))?;
        let line = "color_theme = \"swaydesk\"";
        let new = match &found {
            Some((range, _)) => format!("{}{line}{}", &old[..range.start], &old[range.end..]),
            None => format!("{old}{}{line}\n", if old.is_empty() || old.ends_with('\n') { "" } else { "\n" }),
        };
        write_if_changed(&conf, &old, &new)?;
        if run(&["pgrep", "-u", &own_uid(), "-x", "btop"], None) == 0 {
            notes.push(tr("btop is open: choose the swaydesk theme in its options (Esc, Options), or it puts its old theme back when it closes"));
        }
        return Ok(Some(true));
    }
    let mut changed = false;
    if let Some((range, value)) = &found {
        if value == "swaydesk" {
            let back = std::fs::read_to_string(&saved).map(|v| v.trim().to_string()).unwrap_or_else(|_| "Default".into());
            let new = if back.is_empty() {
                format!("{}{}", &old[..range.start], old[range.end..].strip_prefix('\n').unwrap_or(&old[range.end..]))
            } else {
                format!("{}color_theme = \"{back}\"{}", &old[..range.start], &old[range.end..])
            };
            write_if_changed(&conf, &old, &new)?;
            changed = true;
        }
    }
    let _ = std::fs::remove_file(&saved);
    if theme.exists() {
        std::fs::remove_file(&theme)?;
        changed = true;
    }
    remove_created(&base)?;
    Ok(changed.then_some(true))
}

/// Os escritores dos apps de fora: os ligados escrevem as cores; os desligados tiram só o que o Tema pôs (um app
/// sem nada nosso não é tocado). O herdr só muda com o interruptor ligado.
fn theme_app_updates(config: &Config, colors: &Palette, notes: &mut Vec<String>) -> Vec<(&'static str, Result<Option<bool>, std::io::Error>)> {
    ta::PROGRAMS.iter().map(|(app, _)| (*app, theme_app_update(app, config, colors, notes))).collect()
}

/// O escritor de um app de fora (um nome do theme_apps::PROGRAMS).
fn theme_app_update(app: &str, config: &Config, colors: &Palette, notes: &mut Vec<String>) -> Result<Option<bool>, std::io::Error> {
    let palette = crate::terminal_palette::for_accent(dc::theme_dark(config), &colors.accent);
    let on = config.theme_app(app);
    match app {
        "kitty" => update_kitty(colors, &palette, on),
        "herdr" => update_herdr(colors, on),
        "alacritty" => update_alacritty(&palette, on, notes),
        "ghostty" => update_ghostty(&palette, on),
        "wezterm" => update_wezterm(colors, &palette, on),
        "foot" => update_foot(&palette, on),
        "btop" => update_btop(colors, &palette, on, notes),
        _ => Ok(None),
    }
}

/// O interruptor de um app de fora (o sway-theme apps, que o app Tema chama): grava a chave e escreve as cores
/// daquele app na hora, ou tira o que o Tema pôs, sem reaplicar o tema. Erro antes de mudar qualquer coisa. O mesmo
/// do apply_theme_app do sway_themes.py.
pub fn apply_theme_app(app: &str, on: bool) -> Result<Applied, Error> {
    if !ta::PROGRAMS.iter().any(|(a, _)| *a == app) {
        return Err(Error::Value(unknown_app(app)));
    }
    let file = config::path();
    let problems = load_config(&file).1;
    if problems.iter().any(|p| p.contains("could not read")) {
        return Err(Error::Value(fill_one(&tr("fix the file first: %s"), &problems[0])));
    }
    ta::set(&file, app, on).map_err(Error::Value)?;
    let config = load_config(&file).0;
    let colors = config::palette(&config);
    let mut applied = Applied { notes: Vec::new(), failures: Vec::new(), retry: Extras::default() };
    match theme_app_update(app, &config, &colors, &mut applied.notes) {
        Ok(Some(false)) => applied.failures.push(app.to_string()),
        Ok(_) => {}
        Err(err) => {
            applied.notes.push(format!("{app}: {err}"));
            applied.failures.push(app.to_string());
        }
    }
    Ok(applied)
}

static HERDR_SECTION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^\[theme\.custom\][ \t]*$").unwrap());
static HERDR_ACCENT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^accent\s*=.*$").unwrap());

/// Só a linha accent de [theme.custom]. Na primeira vez ligado, a linha do usuário fica guardada (com o comentário
/// dela), e desligar a devolve; sem a cópia, desligado não muda nada. None: não há o que trocar.
fn update_herdr(colors: &Palette, on: bool) -> Result<Option<bool>, std::io::Error> {
    let file = dc::config_home().join("herdr/config.toml");
    let Ok(text) = std::fs::read_to_string(&file) else { return Ok(None) };
    let Some(header) = HERDR_SECTION.find(&text) else { return Ok(None) };
    let start = header.end();
    // Até a próxima linha que abre uma seção, ou o fim
    let end = text[start..].find("\n[").map_or(text.len(), |i| start + i + 1);
    let Some(found) = HERDR_ACCENT.find(&text[start..end]) else { return Ok(None) };
    let (from, to) = (start + found.start(), start + found.end());
    let saved = state_dir().join("theme-apps/herdr-accent");
    let line = if on {
        if !saved.exists() {
            std::fs::create_dir_all(saved.parent().unwrap())?;
            std::fs::write(&saved, found.as_str())?;
        }
        format!("accent = \"{}\"", colors.accent)
    } else if saved.exists() {
        std::fs::read_to_string(&saved)?.trim_matches('\n').to_string()
    } else {
        return Ok(None);
    };
    dc::write_file(&dc::resolved(&file), &format!("{}{}{}", &text[..from], line, &text[to..]))?;
    if !on {
        std::fs::remove_file(&saved)?;
    }
    // Sem o servidor aberto, o reload-config falha, e o próximo início já lê o arquivo novo: não é erro
    if run(&["pgrep", "-u", &own_uid(), "-x", "herdr"], None) != 0 {
        return Ok(Some(true));
    }
    let mut command = std::process::Command::new("herdr");
    command.args(["server", "reload-config"]);
    Ok(Some(run_timeout(&mut command, Duration::from_secs(10)).is_some_and(|(code, out)| herdr_reloaded(code, &out))))
}

/// O herdr 0.9.5 sai com 0 mesmo quando não carrega o config: o "status" do JSON diz. Sem JSON (um herdr mais
/// velho), vale o código de saída.
fn herdr_reloaded(code: i32, output: &str) -> bool {
    if code != 0 {
        return false;
    }
    let Ok(reply) = serde_json::from_str::<serde_json::Value>(output) else { return true };
    reply.pointer("/result/status").and_then(|s| s.as_str()) != Some("failed")
}

/// Encerra o programa e espera ele sair. False: continuou rodando.
fn stop(name: &str) -> bool {
    run(&["pkill", "-u", &own_uid(), "-x", name], None);
    for _ in 0..30 {
        if run(&["pgrep", "-u", &own_uid(), "-x", name], None) != 0 {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

/// Espera a bandeja da Waybar nova.
fn wait_for_tray() {
    for _ in 0..50 {
        let code = run(&["busctl", "--user", "status", "org.kde.StatusNotifierWatcher"], None);
        if code == 0 || code == 127 {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

use swaydesk_common::paths::in_session_loop;

/// Só a Waybar sem o reload_style_on_change e o wob: a dock, a gaveta, o osd-bar e o seletor acompanham a config
/// sozinhos (swaydesk_ui::live), e o sway-notifd fica: a lista de notificações só existe nele.
fn restart_desktop() -> Vec<String> {
    let mut failures = Vec::new();
    // Nos dotfiles, o mesmo texto da versão em Python (o sh do Sway expande o ~)
    let command = match in_session_loop("sway-waybar") {
        _ if swaydesk_common::paths::package_session() => None, // a barra nossa acompanha as cores sozinha
        Some(_) => Some("~/.local/bin/sway-after-env ~/.local/bin/sway-waybar".to_string()),
        None => None,
    };
    if let Some(command) = command.filter(|_| run(&["pgrep", "-u", &own_uid(), "-x", "waybar"], None) == 0) {
        // Uma Waybar com o reload_style_on_change relê o CSS sozinha, no mesmo processo: reiniciá-la piscava a barra
        // (e os ícones da bandeja) a cada cor nova. Só a que subiu sem a chave é reiniciada
        match dc::reload_waybar_style() {
            Some(true) => {}
            _ => {
                stop("waybar");
                if run(&["swaymsg", "exec", &command], None) != 0 {
                    failures.push("Waybar".to_string());
                } else {
                    wait_for_tray();
                }
            }
        }
    }
    if run(&["pgrep", "-u", &own_uid(), "-x", "wob"], None) == 0 {
        failures.push(tr("volume indicator (log in again)"));
    }
    failures
}

/// O reinício junto das mudanças da página. Só a Waybar que não voltou deixa os componentes marcados: o aviso do wob
/// (entrar de novo) não se resolve com outro Aplicar.
fn restart_components(extras: &Extras, failures: &mut Vec<String>, retry: &mut Extras) {
    let failed = restart_desktop();
    if failed.iter().any(|name| name == "Waybar") {
        retry.components = extras.components.clone();
    }
    failures.extend(failed);
}

/// Os ícones que o apply grava para o tema. Trocar o tema ou a cor (o accent-auto também) nunca troca os ícones
/// que a pessoa escolheu: um tema de ícones instalado que não é o Papirus fica, a não ser que seja o que veio com
/// o tema GTK em uso (Mint-Y-Red com o Mint-Y-Dark-Red), que acompanha o tema novo. Com o Papirus em uso (ou o do
/// config não instalado), o Papirus no estilo do tema; sem ele, os ícones com o nome do tema ou os instalados.
pub fn chosen_icons(chosen: &Theme, current: &Config, lit: bool) -> String {
    let papirus = sf::icons_for_style(sf::style_of(chosen), lit);
    let current_theme_icons = icons_for(&current.gtk_theme);
    pick_icons(&current.icon_theme, current_theme_icons.as_deref(), papirus, chosen.icons.as_deref(), dc::icons_installed, || {
        dc::installed_icon_theme(current)
    })
}

/// A regra do chosen_icons, sem o disco. current_theme_icons: os ícones com o nome do tema GTK em uso; installed
/// diz se um tema de ícones existe; fallback, o instalado da lista de reserva.
pub fn pick_icons(
    current: &str,
    current_theme_icons: Option<&str>,
    papirus: &str,
    theme_icons: Option<&str>,
    installed: impl Fn(&str) -> bool,
    fallback: impl FnOnce() -> String,
) -> String {
    if !sp::is_papirus(current) && installed(current) && current_theme_icons != Some(current) {
        return current.to_string();
    }
    if installed(papirus) {
        return papirus.to_string();
    }
    theme_icons.map_or_else(fallback, str::to_string)
}

fn check_folders(folders: Option<&str>) -> Result<(), Error> {
    match folders {
        Some(color) if !color.is_empty() && papirus_color(color).is_none() => {
            Err(Error::Value(fill(&tr("unknown folder color: %(color)s. See them with: %(command)s colors"), &[("color", color), ("command", command_name())])))
        }
        _ => Ok(()),
    }
}

pub struct Applied {
    pub notes: Vec<String>,
    pub failures: Vec<String>,
    /// Das mudanças fora do tema (Extras), as que foram gravadas e não valeram
    pub retry: Extras,
}

/// Aplica a variante da família no estilo, com a cor do Papirus. Devolve o tema e o resultado. auto: o do apply.
pub fn pick(family: &str, style: Style, folders: &str, auto: Option<bool>, icons: Option<&str>, light: Option<bool>) -> Result<(String, Applied), Error> {
    pick_with(family, style, folders, auto, icons, light, &Extras::default())
}

/// O pick com as mudanças da página fora do tema, numa gravação e num reload só.
pub fn pick_with(family: &str, style: Style, folders: &str, auto: Option<bool>, icons: Option<&str>, light: Option<bool>, extras: &Extras) -> Result<(String, Applied), Error> {
    // O "" (a pasta mais perto do destaque) só vale no set: o pick tira a cor do nome
    if folders.is_empty() {
        return Err(Error::Value(fill(&tr("unknown folder color: %(color)s. See them with: %(command)s colors"), &[("color", folders), ("command", command_name())])));
    }
    check_folders(Some(folders))?;
    let themes = discover();
    let (families, _others) = sf::group(&themes);
    let Some(found) = families.iter().find(|f| fold(&f.name) == fold(family)) else {
        return Err(Error::Value(fill(&tr("theme family not installed: %(family)s. See them with: %(command)s families"), &[("family", family), ("command", command_name())])));
    };
    let accent = papirus_color(folders).unwrap_or_default();
    let Some(theme) = sf::resolve(found, style, accent, folders) else {
        return Err(Error::Value(fill(&tr("%(family)s has no %(style)s version"), &[("family", &found.name), ("style", &style.label())])));
    };
    let applied = apply_with(&theme, Some(accent), Some(folders), Some(themes), auto, icons, light, extras)?;
    Ok((theme, applied))
}

/// O accent_auto que o apply grava, ou None para não mexer na chave. auto: Some(true) (--auto, a cor veio do papel)
/// e Some(false) (--no-auto, o interruptor do app desligado) gravam sempre. None: a mesma cor não mexe na chave (o
/// modo fica como está) e outra cor o desliga, mas só num config que já tem a chave ou com o modo ligado
/// (current.accent_auto, que sem a chave vem do accent padrão): ligado sem a chave, o false fica explícito. A mesma
/// regra do sway_themes.py.
fn accent_auto_value(auto: Option<bool>, color: &str, current: &Config, has_key: bool) -> Option<bool> {
    if auto.is_some() {
        return auto;
    }
    (color != current.accent && (current.accent_auto || has_key)).then_some(false)
}

/// Se o config.toml tem a chave (solta, antes das tabelas). Ilegível: não.
fn has_key(file: &Path, key: &str) -> bool {
    std::fs::read_to_string(file).ok().and_then(|text| text.parse::<toml::Table>().ok()).is_some_and(|t| t.contains_key(key))
}

/// O texto de uma chave do Effects como no config.toml: o dim_inactive (em centésimos) vira float. None: uma chave
/// que não existe. O effect_text do sway_themes.py.
pub fn effect_text(effects: &Effects, key: &str) -> Option<String> {
    Some(match key {
        "corner_radius" => effects.corner_radius.to_string(),
        "blur" => effects.blur.to_string(),
        "shadows" => effects.shadows.to_string(),
        "layer_blur" => effects.layer_blur.to_string(),
        // O Debug do f64 guarda o ".0" (1.0, 0.0), como o repr do Python
        "dim_inactive" => format!("{:?}", f64::from(effects.dim_inactive) / 100.0),
        "animation_duration_ms" => effects.animation_duration_ms.to_string(),
        _ => return None,
    })
}

/// A linha que o `effects` mostra quando o corner_radius em vigor não é o escrito (os cantos retos).
pub fn effects_note(config: &Config) -> Option<String> {
    let written = config.effects.corner_radius;
    (config.window_effects().corner_radius != written)
        .then(|| format!("# corners = \"square\": the default corner_radius ({written}) is in force as 0"))
}

/// As linhas do sway-theme effects: cada chave do [effects] com o valor em uso.
pub fn effects_lines(effects: &Effects) -> Vec<String> {
    config::EFFECT_KEYS.iter().filter_map(|key| effect_text(effects, key).map(|text| format!("{key} = {text}"))).collect()
}

/// O valor de uma chave do [effects] escrito como no config.toml ("true", "12", "0.35"): o texto a mostrar e o
/// valor a gravar. Erro com o aviso do config para uma chave que não existe ou um valor fora da regra dela. O
/// parse_effect do sway_themes.py.
pub fn parse_effect(key: &str, text: &str) -> Result<(String, config_edit::Value), Error> {
    // Um texto com mais de um valor ("true\nshadows = false") não é um valor
    let value = format!("v = {text}")
        .parse::<toml::Table>()
        .ok()
        .filter(|table| table.len() == 1)
        .and_then(|mut table| table.remove("v"))
        .unwrap_or_else(|| toml::Value::String(text.to_string()));
    let mut warnings = Vec::new();
    let effects = config::parse_effects(&toml::Table::from_iter([(key.to_string(), value)]), &mut warnings);
    if let Some(warning) = warnings.first() {
        return Err(Error::Value(warning.trim_start_matches("config: ").to_string()));
    }
    let written = match key {
        "corner_radius" => config_edit::Value::Int(effects.corner_radius.into()),
        "blur" => config_edit::Value::Bool(effects.blur),
        "shadows" => config_edit::Value::Bool(effects.shadows),
        "layer_blur" => config_edit::Value::Bool(effects.layer_blur),
        "dim_inactive" => config_edit::Value::Hundredths(effects.dim_inactive),
        _ => config_edit::Value::Int(effects.animation_duration_ms.into()),
    };
    Ok((effect_text(&effects, key).unwrap_or_default(), written))
}

/// Grava uma chave do [effects] e a aplica (o apply_effects). Devolve o valor gravado e os avisos. O mesmo do
/// apply_effect do sway_themes.py.
pub fn apply_effect(key: &str, text: &str) -> Result<(String, Applied), Error> {
    let (shown, _) = parse_effect(key, text)?;
    Ok((shown, apply_effects(&[(key.to_string(), text.to_string())])?))
}

/// Grava as chaves do [effects] de uma vez (pelo config_edit: os comentários ficam) e as aplica: o 10-effects.conf
/// gerado e, no SwayFX, um reload do Sway. Um valor ruim é erro antes de mudar qualquer coisa. O do
/// `sway-theme effects`; a página da Aparência vai pelo apply_extras.
pub fn apply_effects(changes: &[(String, String)]) -> Result<Applied, Error> {
    let mut edits = Vec::new();
    let mut dim = None;
    for (key, text) in changes {
        let (shown, value) = parse_effect(key, text)?;
        if key == "dim_inactive" {
            dim = Some(shown);
        }
        edits.push(Edit::Set(format!("effects.{key}"), value));
    }
    let file = config::path();
    let problems = load_config(&file).1;
    if problems.iter().any(|p| p.contains("could not read")) {
        return Err(Error::Value(fill_one(&tr("fix the file first: %s"), &problems[0])));
    }
    config_edit::write(&file, &edits).map_err(|err| Error::Value(fill_one(&tr("fix the file first: %s"), &err)))?;
    dc::generate(&load_config(&file).0)?;
    let mut notes = Vec::new();
    if !dc::is_swayfx() {
        notes.push(tr("Without SwayFX the effects are only saved: they apply when the session runs on SwayFX"));
    } else if !dc::reload_sway() {
        notes.push(tr("No Sway session: the effects apply when you log in to it"));
    } else if let Some(dim) = dim {
        // O default_dim_inactive só vale para as janelas novas: as abertas recebem o valor pelo critério [all]
        run(&["swaymsg", "[all]", "dim_inactive", &dim], None);
    }
    Ok(Applied { notes, failures: Vec::new(), retry: Extras::default() })
}

/// As escolhas da seção Componentes como mudanças no config.toml: corners ("round" ou "square") e component_opacity (de
/// COMPONENT_OPACITIES; vazia tira a chave, e cada componente volta à sua). Erro antes de mudar qualquer coisa.
fn component_edits(changes: &[(String, String)]) -> Result<Vec<Edit>, Error> {
    let edit = |(key, text): &(String, String)| match key.as_str() {
        "corners" if config::CORNERS.contains(&text.as_str()) => Some(Edit::Set(key.clone(), config_edit::Value::Str(text.clone()))),
        "light_components" => text.parse::<bool>().ok().map(|v| Edit::Set(key.clone(), config_edit::Value::Bool(v))),
        "component_opacity" if text.is_empty() => Some(Edit::Remove(key.clone())),
        "component_opacity" => {
            let value = text.parse::<i64>().ok().filter(|v| config::COMPONENT_OPACITIES.contains(v))?;
            Some(Edit::Set(key.clone(), config_edit::Value::Int(value)))
        }
        _ => None,
    };
    changes
        .iter()
        .map(|change| edit(change).ok_or_else(|| Error::Value(fill(&tr("invalid %(key)s: %(value)s"), &[("key", &change.0), ("value", &change.1)]))))
        .collect()
}

/// Grava as escolhas da seção Componentes de uma vez e as aplica: os arquivos gerados, o reload do Sway (os cantos das
/// janelas no SwayFX) e os componentes no ar, que leem o config ao abrir.
pub fn apply_components(changes: &[(String, String)]) -> Result<Applied, Error> {
    let edits = component_edits(changes)?;
    let file = config::path();
    let problems = load_config(&file).1;
    if problems.iter().any(|p| p.contains("could not read")) {
        return Err(Error::Value(fill_one(&tr("fix the file first: %s"), &problems[0])));
    }
    config_edit::write(&file, &edits).map_err(|err| Error::Value(fill_one(&tr("fix the file first: %s"), &err)))?;
    let mut failures = Vec::new();
    if changes.iter().any(|(key, _)| key == "light_components") {
        failures.extend(follow_components_mode(&file)?);
    }
    dc::generate(&load_config(&file).0)?;
    if !dc::reload_sway() {
        return Ok(Applied { notes: vec![tr("No Sway session: the rest changes when you log in to it")], failures, retry: Extras::default() });
    }
    failures.extend(restart_desktop());
    Ok(Applied { notes: Vec::new(), failures, retry: Extras::default() })
}

/// A variante do Papirus que o modo dos componentes pede, se não é a em uso. Com o tema escuro, o modo não muda nada.
fn components_icons(current: &str, dark: bool, lit: bool, installed: impl Fn(&str) -> bool) -> Option<&'static str> {
    let style = if dark { Style::Dark } else { Style::Light };
    let wanted = sf::icons_for_style(style, lit);
    (!dark && sp::is_papirus(current) && current != wanted && installed(wanted)).then_some(wanted)
}

/// O Adwaita vem dentro da libgtk: existe mesmo sem a pasta dele.
fn with_built_in(found: &mut BTreeMap<String, Theme>) {
    found.entry("Adwaita".to_string()).or_insert_with(|| Theme { name: "Adwaita".to_string(), accent: None, icons: None, dark: false });
}

/// Trocado o light_components sozinho (sem trocar o tema), os ícones do Papirus acompanham. O tema gerado é refeito também
/// com outros ícones: o Papirus que ele herda, para os que faltam, é o do modo.
fn follow_components_mode(file: &std::path::Path) -> Result<Vec<String>, Error> {
    let config = load_config(file).0;
    let dark = theme_is_dark(&dc::effective_gtk_theme(&config));
    if let Some(icons) = components_icons(&config.icon_theme, dark, config.look().light(), dc::icons_installed) {
        set_config_values(file, &[("icon_theme", icons.into())])?;
    }
    let config = load_config(file).0;
    let icon_name = config_icon_theme(&config, true);
    Ok(set_dconf_error(&config, Some(icon_name)).map(|error| format!("{}: {error}", tr("theme in dconf (gsettings)"))).into_iter().collect())
}

/// Grava o cursor_size e o aplica: os arquivos gerados (o seat do Sway e os settings.ini), o gsettings da base do
/// Sway e, numa sessão do Sway aberta, o seat na hora e o XCURSOR_* do systemd e do D-Bus. Um tamanho fora do
/// CURSOR_SIZES é erro antes de mudar qualquer coisa. O mesmo do apply_cursor_size do sway_themes.py.
pub fn apply_cursor_size(size: u32) -> Result<Applied, Error> {
    check_cursor_size(size)?;
    let file = config::path();
    let problems = load_config(&file).1;
    if problems.iter().any(|p| p.contains("could not read")) {
        return Err(Error::Value(fill_one(&tr("fix the file first: %s"), &problems[0])));
    }
    set_config_values(&file, &[("cursor_size", size.into())])?;
    let config = load_config(&file).0;
    dc::generate(&config)?;
    let mut notes = Vec::new();
    let mut failures = Vec::new();
    cursor_live(&config, size, &mut notes, &mut failures);
    Ok(Applied { notes, failures, retry: Extras::default() })
}

/// Aplica tudo. Erra antes de mudar qualquer coisa. folders: a cor das pastas do Papirus, só delas ("": a mais perto
/// do destaque). auto: Some(true) grava accent_auto = true e Some(false), false. None: uma cor diferente da atual é
/// escolha manual e grava false; a mesma cor (só o tema ou o estilo mudou) deixa o modo como está. Sem o Some, a
/// chave só é gravada num config que já a tem ou com o modo ligado (o padrão, sem a chave, quando o accent é o
/// DEFAULT_ACCENT). light: o light_components a gravar (os modos Claro e Misto); None deixa a chave.
pub fn apply(theme: &str, accent: Option<&str>, folders: Option<&str>, themes: Option<Vec<Theme>>, auto: Option<bool>, icons: Option<&str>, light: Option<bool>) -> Result<Applied, Error> {
    apply_with(theme, accent, folders, themes, auto, icons, light, &Extras::default())
}

/// O apply com as mudanças da página fora do tema (Extras): conferidas antes de mudar qualquer coisa, gravadas e
/// aplicadas junto, com um reload só.
#[allow(clippy::too_many_arguments)]
pub fn apply_with(theme: &str, accent: Option<&str>, folders: Option<&str>, themes: Option<Vec<Theme>>, auto: Option<bool>, icons: Option<&str>, light: Option<bool>, extras: &Extras) -> Result<Applied, Error> {
    let extra_edits = extras.edits()?;
    let available = themes.unwrap_or_else(discover);
    let Some(chosen) = available.iter().find(|t| t.name == theme).cloned() else {
        return Err(Error::Value(fill(&tr("theme not installed: %(theme)s. See them with: %(command)s list"), &[("theme", theme), ("command", command_name())])));
    };
    if let Some(accent) = accent.filter(|a| !is_accent(a)) {
        return Err(Error::Value(fill(&tr("invalid color: %(color)s (use one like %(example)s)"), &[("color", accent), ("example", DEFAULT_ACCENT)])));
    }
    check_folders(folders)?;
    let file = config::path();
    let (current, problems) = load_config(&file);
    // O modo que vai valer decide a variante do Papirus
    let lit = swaydesk_common::gtk_theme::lit(&chosen.name, light.unwrap_or(current.light_components));
    let wanted_icons = icons.map(|name| resolve_icons(name, &chosen, lit)).transpose()?;
    if problems.iter().any(|p| p.contains("could not read")) {
        return Err(Error::Value(fill_one(&tr("fix the file first: %s"), &problems[0])));
    }
    // Antes de gravar o config.toml: sem os modelos (um binário sem o share ao lado), o tema ficava gravado
    // e o resto não rodava
    check_templates()?;
    let mut notes = Vec::new();
    let mut failures = Vec::new();
    let color = accent.map(str::to_string).or_else(|| chosen.accent.clone()).unwrap_or_else(|| current.accent.clone()).to_lowercase();
    if accent.is_none() && chosen.accent.is_none() {
        notes.push(fill(&tr("%(theme)s does not define an accent color: kept %(color)s. To change it, use --accent"), &[("theme", theme), ("color", &color)]));
    }
    let icons = match wanted_icons {
        Some(icons) => {
            notes.push(fill_one(&tr("Icons: %s"), &icons));
            icons
        }
        None => {
            let icons = chosen_icons(&chosen, &current, lit);
            if chosen.icons.is_none() && icons != sf::icons_for_style(sf::style_of(&chosen), lit) {
                notes.push(fill(&tr("There are no icons for %(theme)s: kept %(icons)s"), &[("theme", theme), ("icons", &icons)]));
            }
            icons
        }
    };
    let folder_value = folders.map_or_else(|| current.folder_color.clone(), str::to_string);
    let auto_value = accent_auto_value(auto, &color, &current, has_key(&file, "accent_auto"));
    let mut values: Vec<(&str, Value)> =
        vec![("gtk_theme", theme.into()), ("icon_theme", icons.into()), ("accent", color.into()), ("folder_color", folder_value.into())];
    if let Some(value) = auto_value {
        values.push(("accent_auto", value.into()));
    }
    if let Some(value) = light {
        values.push(("light_components", value.into()));
    }
    // As de fora do tema primeiro: se não dá para gravar, nada muda
    write_edits(&file, &extra_edits)?;
    set_config_values(&file, &values)?;
    let config = load_config(&file).0;
    let colors = config::palette(&config);
    // Antes de gerar os settings.ini e o qt5ct: eles usam o tema gerado, se ele existir
    let icon_name = config_icon_theme(&config, true);
    // Um erro aqui é uma falha da lista, não um retorno no meio: o gsettings e os apps de fora seguem
    let (kept, generated) = match dc::generate(&config) {
        Ok(kept) => (kept, true),
        Err(err) => {
            failures.push("config".to_string());
            notes.push(err.to_string());
            (Vec::new(), false)
        }
    };
    if kept.iter().any(|name| name.ends_with("settings.ini")) {
        notes.push(tr("The GTK settings.ini files belong to another desktop (KDE, for example) and were left as they were: the X11 apps in Sway follow their theme"));
    }
    notes.extend(gtk_css_notes(&kept, &dc::other_desktops()));
    if let Some(note) = kde_colors_note(theme) {
        notes.push(note);
    }
    if let Some(note) = snap_note(theme) {
        notes.push(note);
    }
    if let Some(error) = set_dconf_error(&config, Some(icon_name)) {
        failures.push(format!("{}: {error}", tr("theme in dconf (gsettings)")));
    }
    // Só com os dotfiles: é o install.sh --system que resolve. Só com os pacotes, não há install.sh (e a grade
    // exporta XDG_CURRENT_DESKTOP=sway aos apps no Sway aberto do tty, o que faria a sessão parecer antiga)
    if legacy_session() && sway_profile_in_use() {
        notes.push(tr("This session uses the same dconf database as GNOME and KDE: to separate them, run ./install.sh --system and log in again"));
    }
    for (name, result) in theme_app_updates(&config, &colors, &mut notes) {
        match result {
            Ok(Some(false)) => failures.push(name.to_string()),
            Ok(_) => {}
            Err(err) => {
                notes.push(format!("{name}: {err}"));
                failures.push(name.to_string());
            }
        }
    }
    // As cores das janelas vão ao vivo, sem o reload do Sway: ele e o reinício dos componentes piscavam a tela. Os
    // cantos e os efeitos só valem com o reload
    // O reload primeiro: ele pode repor o cursor do seat, e as cores vão ao vivo de todo modo (um Sway que não inclui
    // os gerados não as leria no reload)
    let mut retry = Extras::default();
    if !generated {
        (retry.components, retry.effects, retry.cursor_size) = (extras.components.clone(), extras.effects.clone(), extras.cursor_size);
    }
    let reloaded = (generated && extras.needs_reload()).then(|| reload_with_effects(extras, &mut notes));
    if reloaded == Some(dc::SwayColors::Failed) {
        failures.push("Sway".to_string());
        notes.push(reload_failed());
        (retry.components, retry.effects) = (extras.components.clone(), extras.effects.clone());
    }
    // Depois de um reload, as cores não pedem outro
    let colors_applied = if reloaded.is_some() { dc::sway_colors_after_reload() } else { dc::apply_sway_colors() };
    match colors_applied {
        dc::SwayColors::NoSession => note_once(&mut notes, tr("No Sway session: the rest changes when you log in to it")),
        outcome => {
            // Com o Sway no ar, o aviso de "sem sessão" enganaria: a falha é dita, e o resto da aplicação segue
            if outcome == dc::SwayColors::Failed {
                failures.push(tr("Sway colors"));
            }
            restart_components(extras, &mut failures, &mut retry);
        }
    }
    // O cursor por último: um reload pode repor o do seat
    if let Some(size) = extras.cursor_size.filter(|_| generated) {
        let before = failures.len();
        cursor_live(&config, size, &mut notes, &mut failures);
        retry.cursor_size = (failures.len() > before).then_some(size);
    }
    notes.push(tr("Some open apps may need to be reopened"));
    retry.apps = extras.apps.iter().filter(|(app, _)| failures.contains(app)).cloned().collect();
    Ok(Applied { notes, failures, retry })
}

/// O que o accent-auto fez.
pub enum Auto {
    /// accent_auto = false: nada
    Off,
    /// unreadable: o papel não existe ou não abre (vale o DEFAULT_ACCENT). applied: o tema aplicado e o
    /// resultado; None se a cor já era a de destaque
    Done { unreadable: bool, applied: Option<(String, Applied)> },
}

/// Com accent_auto = true, a cor do Papirus do papel de parede ou, sem cor nele ou sem papel legível, o
/// DEFAULT_ACCENT, aplicada como na escolha manual do app Tema: na família e no estilo em uso, a variante do tema
/// GTK mais perto da cor; fora das famílias, o tema em uso com a cor. Cor igual à de destaque: nada roda, sem
/// piscar a barra.
pub fn accent_auto() -> Result<Auto, Error> {
    let config = load_config(&config::path()).0;
    // Sem a chave e sem o arquivo do papel, o modo está desligado (Config::accent_auto_for): nada a aplicar, e
    // nenhum aviso de papel ilegível a cada login de quem nunca teve papel
    if !config.accent_auto_for(crate::wallpaper_accent::wallpaper().exists()) {
        return Ok(Auto::Off);
    }
    let reading = crate::wallpaper_accent::current_color();
    let name = reading.flatten().unwrap_or_default();
    let hex = papirus_color(name).unwrap_or(DEFAULT_ACCENT);
    let unreadable = reading.is_none();
    if hex == config.accent {
        return Ok(Auto::Done { unreadable, applied: None });
    }
    let themes = discover();
    let theme = dc::effective_gtk_theme(&config);
    let (families, _) = sf::group(&themes);
    let variant = sf::family_of(&theme)
        .and_then(|(f, style)| families.iter().find(|x| x.name == f && x.has_style(style)).and_then(|x| sf::resolve(x, style, hex, name)))
        .unwrap_or(theme);
    let applied = apply(&variant, Some(hex), Some(name), Some(themes), Some(true), None, None)?;
    Ok(Auto::Done { unreadable, applied: Some((variant, applied)) })
}

/// As mudanças que a página de Aparência junta fora do tema: os pares (chave, valor) dos componentes e dos efeitos, os
/// apps de fora ligados ou desligados e o tamanho do cursor. Só o que mudou.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Extras {
    pub components: Vec<(String, String)>,
    pub effects: Vec<(String, String)>,
    pub apps: Vec<(String, bool)>,
    pub cursor_size: Option<u32>,
}

/// O tamanho do cursor na sessão aberta: o gsettings, o seat na hora e o XCURSOR_* do systemd e do D-Bus.
fn cursor_live(config: &Config, size: u32, notes: &mut Vec<String>, failures: &mut Vec<String>) {
    if !write_dconf(&[("cursor-size", size.to_string())]) {
        failures.push(tr("cursor size in dconf (gsettings)"));
    }
    let size = size.to_string();
    // Sem nenhum dos temas, o "default" do Xcursor, como no 00-cursor.conf
    let theme = swaydesk_common::cursor::cursor_theme(&config.cursor_theme).unwrap_or_else(|| "default".to_string());
    // Só com o seat trocado (uma sessão do Sway): fora dela, o XCURSOR_* iria para os apps de outro desktop
    if run(&["swaymsg", "seat", "seat0", "xcursor_theme", &theme, &size], None) == 0 {
        let env = [format!("XCURSOR_THEME={theme}"), format!("XCURSOR_SIZE={size}")];
        if run(&["dbus-update-activation-environment", "--systemd", &env[0], &env[1]], None) != 0 {
            failures.push(tr("cursor size in the session environment"));
        }
        notes.push(tr("Older apps (GTK 3, Qt 5, Electron, X11) take the new size when reopened"));
    } else {
        note_once(notes, tr("No Sway session: the rest changes when you log in to it"));
    }
}

impl Extras {
    pub fn is_empty(&self) -> bool {
        *self == Extras::default()
    }

    /// Os cantos e os efeitos vão nos arquivos do Sway: só valem com o reload.
    fn needs_reload(&self) -> bool {
        !self.components.is_empty() || !self.effects.is_empty()
    }

    /// As mudanças no config.toml, só das chaves mudadas. Erro antes de mudar qualquer coisa.
    fn edits(&self) -> Result<Vec<Edit>, Error> {
        let mut edits = component_edits(&self.components)?;
        for (key, text) in &self.effects {
            edits.push(Edit::Set(format!("effects.{key}"), parse_effect(key, text)?.1));
        }
        for (app, on) in &self.apps {
            if !ta::PROGRAMS.iter().any(|(a, _)| a == app) {
                return Err(Error::Value(unknown_app(app)));
            }
            edits.push(Edit::Set(format!("enabled.theme_apps.{app}"), config_edit::Value::Bool(*on)));
        }
        if let Some(size) = self.cursor_size {
            check_cursor_size(size)?;
            edits.push(Edit::Set("cursor_size".into(), config_edit::Value::Int(size.into())));
        }
        Ok(edits)
    }
}

/// Uma função, e não uma constante: o po/update só acha o texto dentro do tr()
fn reload_failed() -> String {
    tr("Sway did not reload its configuration")
}

/// Os modelos dos arquivos gerados estão onde se espera (um binário sem o share ao lado não os acha).
fn check_templates() -> Result<(), Error> {
    let templates = dc::templates();
    if dc::TEMPLATE_NAMES.iter().any(|name| !templates.join(name).is_file()) {
        return Err(Error::Value(fill_one(&tr("templates not found in %s: run ./install.sh"), &templates.display().to_string())));
    }
    Ok(())
}

/// A nota que o cursor e o tema dão igual, uma vez só.
fn note_once(notes: &mut Vec<String>, note: String) {
    if !notes.contains(&note) {
        notes.push(note);
    }
}

/// Uma gravação atômica, sem tocar no que o usuário escreveu além das chaves.
fn write_edits(file: &Path, edits: &[Edit]) -> Result<(), Error> {
    if edits.is_empty() {
        return Ok(());
    }
    config_edit::write(file, edits).map_err(|err| Error::Value(fill_one(&tr("fix the file first: %s"), &err)))
}

/// O reload do Sway, com a nota de quem não tem SwayFX e o dim_inactive das janelas já abertas.
fn reload_with_effects(extras: &Extras, notes: &mut Vec<String>) -> dc::SwayColors {
    if !extras.effects.is_empty() && !dc::is_swayfx() {
        notes.push(tr("Without SwayFX the effects are only saved: they apply when the session runs on SwayFX"));
    }
    let outcome = dc::reload_sway_outcome();
    if outcome != dc::SwayColors::Applied {
        return outcome;
    }
    // O default_dim_inactive só vale para as janelas novas: as abertas recebem o valor pelo critério [all]
    if let Some((_, text)) = extras.effects.iter().find(|(key, _)| key == "dim_inactive") {
        if let Ok((shown, _)) = parse_effect("dim_inactive", text) {
            if dc::is_swayfx() {
                run(&["swaymsg", "[all]", "dim_inactive", &shown], None);
            }
        }
    }
    outcome
}

/// O Aplicar só com as mudanças fora do tema: uma gravação e, no máximo, um reload e um reinício dos componentes.
pub fn apply_extras(extras: &Extras) -> Result<Applied, Error> {
    let edits = extras.edits()?;
    let file = config::path();
    let problems = load_config(&file).1;
    if problems.iter().any(|p| p.contains("could not read")) {
        return Err(Error::Value(fill_one(&tr("fix the file first: %s"), &problems[0])));
    }
    let generates = extras.needs_reload() || extras.cursor_size.is_some();
    // Antes de gravar: sem os modelos, a mudança ficaria gravada e sem efeito
    if generates {
        check_templates()?;
    }
    write_edits(&file, &edits)?;
    let config = load_config(&file).0;
    let mut notes = Vec::new();
    let mut failures = Vec::new();
    let mut retry = Extras::default();
    // Um erro aqui é uma falha da lista, não um retorno no meio: os apps de fora seguem
    let generated = !generates
        || match dc::generate(&config) {
            Ok(_) => true,
            Err(err) => {
                failures.push("config".to_string());
                notes.push(err.to_string());
                retry = Extras { apps: Vec::new(), ..extras.clone() };
                false
            }
        };
    let colors = config::palette(&config);
    for (app, _) in &extras.apps {
        match theme_app_update(app, &config, &colors, &mut notes) {
            Ok(Some(false)) => failures.push(app.clone()),
            Ok(_) => {}
            Err(err) => {
                notes.push(format!("{app}: {err}"));
                failures.push(app.clone());
            }
        }
    }
    // O reload antes do cursor, que ele pode repor
    let reloaded = (generated && extras.needs_reload()).then(|| reload_with_effects(extras, &mut notes));
    if reloaded == Some(dc::SwayColors::Failed) {
        // Aqui não há cor nenhuma: foi o reload que falhou
        failures.push("Sway".to_string());
        notes.push(reload_failed());
        (retry.components, retry.effects) = (extras.components.clone(), extras.effects.clone());
    }
    if let Some(size) = extras.cursor_size.filter(|_| generated) {
        let before = failures.len();
        cursor_live(&config, size, &mut notes, &mut failures);
        retry.cursor_size = (failures.len() > before).then_some(size);
    }
    match reloaded {
        Some(dc::SwayColors::NoSession) => note_once(&mut notes, tr("No Sway session: the rest changes when you log in to it")),
        Some(_) if !extras.components.is_empty() => restart_components(extras, &mut failures, &mut retry),
        _ => {}
    }
    retry.apps = extras.apps.iter().filter(|(app, _)| failures.contains(app)).cloned().collect();
    Ok(Applied { notes, failures, retry })
}

fn unknown_app(app: &str) -> String {
    let apps = ta::PROGRAMS.iter().map(|(a, _)| *a).collect::<Vec<_>>().join(", ");
    fill(&tr("unknown app: %(app)s (use %(apps)s)"), &[("app", app), ("apps", &apps)])
}

fn check_cursor_size(size: u32) -> Result<(), Error> {
    if !config::CURSOR_SIZES.contains(&i64::from(size)) {
        return Err(Error::Value(fill(&tr("invalid cursor size: %(size)s (use %(min)s to %(max)s)"), &[
            ("size", &size.to_string()),
            ("min", &config::CURSOR_SIZES.start().to_string()),
            ("max", &config::CURSOR_SIZES.end().to_string()),
        ])));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_built_in_adwaita_is_listed_without_a_folder() {
        let mut found = BTreeMap::new();
        with_built_in(&mut found);
        assert_eq!(found["Adwaita"].accent, None);
        // O instalado, com o CSS dele, fica
        found.insert("Adwaita".to_string(), Theme { name: "Adwaita".to_string(), accent: Some("#123456".to_string()), icons: None, dark: false });
        with_built_in(&mut found);
        assert_eq!(found["Adwaita"].accent.as_deref(), Some("#123456"));
    }

    #[test]
    fn the_component_choices_become_config_edits() {
        let written = |text: &str, changes: &[(&str, &str)]| {
            let changes: Vec<(String, String)> = changes.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
            component_edits(&changes).map(|edits| config_edit::apply(text, &edits).unwrap()).map_err(|err| err.to_string())
        };
        assert_eq!(written("", &[("corners", "square"), ("component_opacity", "85")]).unwrap(), "corners = \"square\"\ncomponent_opacity = 85\n");
        // Sem opacidade, a chave sai: cada componente volta à de sempre
        assert_eq!(written("accent = \"#199ca8\"\ncomponent_opacity = 85\n", &[("component_opacity", "")]).unwrap(), "accent = \"#199ca8\"\n");
        assert_eq!(written("", &[("light_components", "true")]).unwrap(), "light_components = true\n");
        assert_eq!(written("", &[("light_components", "false")]).unwrap(), "light_components = false\n");
        for (key, value) in [("light_components", "1"), ("corners", "oval"), ("component_opacity", "79"), ("component_opacity", "101"), ("component_opacity", "x"), ("accent", "#ffffff")] {
            let error = written("", &[(key, value)]).unwrap_err();
            assert!(error.contains(key), "{key} {value}: {error}");
        }
        // O que se grava é o que o config aceita
        let text = written("", &[("corners", "square"), ("component_opacity", "80")]).unwrap();
        let (config, warnings) = swaydesk_common::config::parse_config(&text);
        assert_eq!((config.corners.as_str(), config.component_opacity, warnings.len()), ("square", Some(80), 0));
    }

    #[test]
    fn the_effects_output_says_when_square_corners_win_over_the_default_radius() {
        let note = |text: &str| effects_note(&swaydesk_common::config::parse_config(text).0);
        assert_eq!(note(""), None);
        assert_eq!(note("corners = \"square\"\n[effects]\ncorner_radius = 4"), None);
        assert_eq!(note("corners = \"square\"\n[effects]\ncorner_radius = 0"), None);
        assert_eq!(
            note("corners = \"square\"").as_deref(),
            Some("# corners = \"square\": the default corner_radius (10) is in force as 0")
        );
    }

    #[test]
    fn herdr_reload_reads_the_json_status() {
        let failed = r#"{"id":"cli:server:reload-config","result":{"diagnostics":["x"],"status":"failed","type":"config_reload"}}"#;
        assert!(!herdr_reloaded(0, failed));
        assert!(herdr_reloaded(0, r#"{"result":{"status":"applied"}}"#));
        assert!(herdr_reloaded(0, "config reloaded\n"));
        assert!(herdr_reloaded(0, ""));
        assert!(!herdr_reloaded(1, "error\n"));
        assert!(!herdr_reloaded(1, r#"{"result":{"status":"applied"}}"#));
    }

    use super::*;

    #[test]
    fn a_missing_part_of_the_summary_reads_none() {
        // Sem nenhum tema de ícones (só os pacotes, --no-install-recommends), o resumo dizia "Adwaita-dark · ?".
        // Os mesmos casos do test_summary_parts do tests/test_sway_theme.py
        assert_eq!(summary_parts(Some("Adwaita-dark"), None, None), ["Adwaita-dark", "(none)"]);
        assert_eq!(summary_parts(None, Some(""), None), ["(none)", "(none)"]);
        assert_eq!(summary_parts(Some("Mint-Y"), Some("Papirus-Dark"), Some("teal")), ["Mint-Y", "Papirus-Dark", "teal folders"]);
    }

    #[test]
    fn the_unapplied_note_only_while_the_config_has_no_gtk_theme() {
        // Num Sway sem nada aplicado, a página mostra os padrões (o estilo Escuro) com a janela clara: a nota diz
        // que nada foi aplicado. Os mesmos casos do test_unapplied_note do tests/test_sway_theme.py
        let dir = std::env::temp_dir().join(format!("swaydesk-unapplied-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("config.toml");
        let note = unapplied_note(&dir.join("missing.toml")).expect("without a config: the note");
        assert!(note.starts_with("Nothing applied yet"), "{note}");
        std::fs::write(&file, "[enabled]\nosd = false\n").unwrap();
        assert!(unapplied_note(&file).is_some(), "another panel wrote the config, not the theme");
        std::fs::write(&file, "gtk_theme = \"Adwaita\"\n").unwrap();
        assert_eq!(unapplied_note(&file), None);
        // Um arquivo inválido é do usuário: a página não diz que nada foi aplicado
        std::fs::write(&file, "gtk_theme = \n").unwrap();
        assert_eq!(unapplied_note(&file), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Um /proc falso com processos sway (pid, perfil: None sem o DCONF_PROFILE), todos do usuário que roda o teste.
    fn fake_proc(name: &str, sways: &[(u32, Option<&str>)]) -> PathBuf {
        let proc = std::env::temp_dir().join(format!("swaydesk-theme-proc-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&proc);
        for (pid, profile) in sways {
            let dir = proc.join(pid.to_string());
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("comm"), "sway\n").unwrap();
            if *pid < 10 {
                // Os pids < 10: o sway do Arch (cap_sys_nice), cujo environ não se lê
                continue;
            }
            let mut environ = b"HOME=/home/x\0SECRET=nada\0".to_vec();
            if let Some(profile) = profile {
                environ.extend_from_slice(format!("DCONF_PROFILE={profile}\0").as_bytes());
            }
            std::fs::write(dir.join("environ"), environ).unwrap();
        }
        // Outro programa com o perfil não conta
        let other = proc.join("3");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join("comm"), "bash\n").unwrap();
        std::fs::write(other.join("environ"), b"DCONF_PROFILE=/outro\0").unwrap();
        proc
    }

    /// Um processo no /proc falso, com o comm e o uid real do status (o que se lê do sway do Arch).
    fn fake_process(proc: &Path, pid: u32, comm: &str, uid: u32) {
        let dir = proc.join(pid.to_string());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("comm"), format!("{comm}\n")).unwrap();
        std::fs::write(dir.join("status"), format!("Name:\t{comm}\nUid:\t{uid}\t{uid}\t{uid}\t{uid}\n")).unwrap();
    }

    #[test]
    fn the_session_file_is_only_trusted_when_it_is_ours() {
        // SAFETY: getuid não falha nem toca memória
        let uid = unsafe { libc::getuid() };
        let dir = std::env::temp_dir().join(format!("swaydesk-theme-session-file-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let proc = dir.join("proc");
        // 50: o sway do Arch, sem environ legível; 60: outro programa; 70: um sway de outro usuário
        fake_process(&proc, 50, "sway", uid);
        fake_process(&proc, 60, "bash", uid);
        fake_process(&proc, 70, "sway", uid.wrapping_add(1));
        let profile = dir.join("sway");
        std::fs::write(&profile, "user-db:sway\nuser-db:user\n").unwrap();
        let file = dir.join("dconf-profile");
        let write = |pid: &str, profile: &str| std::fs::write(&file, format!("{pid}\n{profile}\n")).unwrap();
        let shown = profile.display().to_string();
        write("50", &shown);
        assert_eq!(session_file_profile(&file, &proc, uid), Some(shown.clone()));
        assert_eq!(session_file_profile(&file, &proc, uid.wrapping_add(1)), None);
        assert_eq!(session_file_profile(&dir.join("nada"), &proc, uid), None);
        // O Sway que gravou já saiu (o pid não existe, ou é outro programa, ou de outro usuário): não vale
        for pid in ["99", "60", "70", "", "x"] {
            write(pid, &shown);
            assert_eq!(session_file_profile(&file, &proc, uid), None, "{pid}");
        }
        // Um perfil que não existe mais, ou vazio: sessão sem perfil
        write("50", &dir.join("sumiu").display().to_string());
        assert_eq!(session_file_profile(&file, &proc, uid).as_deref(), Some(""));
        write("50", "");
        assert_eq!(session_file_profile(&file, &proc, uid).as_deref(), Some(""));
        // UTF-8 inválido não derruba a leitura (o mesmo do Python)
        std::fs::write(&file, b"50\n\xff\n").unwrap();
        assert_eq!(session_file_profile(&file, &proc, uid).as_deref(), Some(""));
        // Um link não vale
        let target = dir.join("alvo");
        std::fs::write(&target, format!("50\n{shown}\n")).unwrap();
        std::fs::remove_file(&file).unwrap();
        std::os::unix::fs::symlink(&target, &file).unwrap();
        assert_eq!(session_file_profile(&file, &proc, uid), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_running_sway_profile_is_picked_deterministically() {
        // SAFETY: getuid não falha nem toca memória
        let uid = unsafe { libc::getuid() };
        // O de menor pid sem o perfil (um Sway aninhado de teste) não decide: o que tem o perfil
        let proc = fake_proc("two", &[(10, None), (20, Some("/usr/share/sway-desktop/dconf/sway"))]);
        assert_eq!(sway_profile_in(&proc, None, uid).as_deref(), Some("/usr/share/sway-desktop/dconf/sway"));
        // O do SWAYSOCK vale, mesmo sem o perfil; um SWAYSOCK velho (pid que não é sway) cai na busca
        assert_eq!(sway_profile_in(&proc, Some("10"), uid).as_deref(), Some(""));
        assert_eq!(sway_profile_in(&proc, Some("3"), uid).as_deref(), Some("/usr/share/sway-desktop/dconf/sway"));
        assert_eq!(sway_profile_in(&proc, Some("99"), uid).as_deref(), Some("/usr/share/sway-desktop/dconf/sway"));
        // Os Sway de outro usuário (o dono dos arquivos não é o uid) não contam
        assert_eq!(sway_profile_in(&proc, None, uid.wrapping_add(1)), None);
        assert_eq!(sway_profile_in(&proc, Some("20"), uid.wrapping_add(1)), None);
        // O Sway do Arch (environ ilegível) não conta, nem pelo SWAYSOCK; a Waybar da sessão sim, mas não pelo
        // SWAYSOCK
        let arch = fake_proc("arch", &[(5, None)]);
        assert_eq!(sway_profile_in(&arch, Some("5"), uid), None);
        let waybar = arch.join("30");
        std::fs::create_dir_all(&waybar).unwrap();
        std::fs::write(waybar.join("comm"), "waybar\n").unwrap();
        std::fs::write(waybar.join("environ"), b"DCONF_PROFILE=/usr/share/sway-desktop/dconf/sway\0").unwrap();
        assert_eq!(sway_profile_in(&arch, Some("5"), uid).as_deref(), Some("/usr/share/sway-desktop/dconf/sway"));
        assert_eq!(sway_profile_in(&arch, Some("30"), uid).as_deref(), Some("/usr/share/sway-desktop/dconf/sway"));
        let _ = std::fs::remove_dir_all(&arch);
        // Só Sway sem o perfil: "", nenhum: None
        let none = fake_proc("bare", &[(10, None)]);
        assert_eq!(sway_profile_in(&none, None, uid).as_deref(), Some(""));
        let empty = fake_proc("empty", &[]);
        assert_eq!(sway_profile_in(&empty, None, uid), None);
        for dir in [proc, none, empty] {
            let _ = std::fs::remove_dir_all(dir);
        }
    }


    #[test]
    fn adw_gtk3_with_snapd_desktop_integration_gets_a_note() {
        // Os mesmos casos do test_snap_note do tests/test_sway_theme.py
        assert!(snap_note_with("adw-gtk3-dark", true).is_some_and(|n| n.contains("Adwaita")));
        assert!(snap_note_with("adw-gtk3", true).is_some());
        assert!(snap_note_with("adw-gtk3-dark", false).is_none());
        assert!(snap_note_with("Adwaita-dark", true).is_none());
        assert!(snap_note_with("", true).is_none());
    }

    // Os mesmos casos do test_gtk_css_notes do tests/test_sway_theme.py
    #[test]
    fn gtk_css_notes_say_why_the_accent_is_missing() {
        assert!(gtk_css_notes(&[], &[]).is_empty());
        assert!(gtk_css_notes(&["gtk-3.0/settings.ini".into()], &[]).is_empty());
        let notes = gtk_css_notes(&[], &["gnome-wayland".into(), "plasma".into()]);
        assert_eq!(notes.len(), 1);
        assert!(notes[0].starts_with("Another desktop is installed (gnome-wayland, plasma), so the accent color"));
        // Os apps do Swaydesk carregam o destaque eles mesmos (config::accent_css): sem o gtk.css também
        assert!(notes[0].contains("in Sway, Swaydesk's apps get the exact color, the libadwaita apps the nearest"));
        let notes = gtk_css_notes(&["gtk-3.0/gtk.css".into(), "gtk-4.0/gtk.css".into()], &[]);
        assert_eq!(notes, ["~/.config/gtk-3.0/gtk.css, ~/.config/gtk-4.0/gtk.css is not from the Theme app and was left as it was: the GTK apps don't get the accent color from it"]);
    }

    #[test]
    fn config_values_go_before_the_tables() {
        let dir = std::env::temp_dir().join(format!("swaydesk-setcfg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("config.toml");
        std::fs::write(&file, "locale = \"pt_BR\"\naccent = \"#111111\"\n\n[enabled]\ndock = false\naccent = 1\n").unwrap();
        set_config_values(&file, &[("accent", "#222222".into()), ("gtk_theme", "Novo".into())]).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let table: toml::Table = text.parse().unwrap();
        assert_eq!(table["accent"].as_str(), Some("#222222"));
        assert_eq!(table["gtk_theme"].as_str(), Some("Novo"));
        // A chave de mesmo nome dentro da tabela não é a solta
        assert_eq!(table["enabled"]["accent"].as_integer(), Some(1));
        assert_eq!(table["enabled"]["dock"].as_bool(), Some(false));
    }

    #[test]
    fn bool_values_and_the_accent_auto_key() {
        let dir = std::env::temp_dir().join(format!("swaydesk-setbool-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("config.toml");
        std::fs::write(&file, "accent = \"#111111\"\n\n[effects]\nblur = true\n").unwrap();
        assert!(!has_key(&file, "accent_auto"));
        set_config_values(&file, &[("accent_auto", true.into())]).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("\naccent_auto = true\n"), "{text}");
        assert!(has_key(&file, "accent_auto"));
        set_config_values(&file, &[("accent_auto", false.into())]).unwrap();
        let (config, warnings) = swaydesk_common::config::parse_config(&std::fs::read_to_string(&file).unwrap());
        assert!(!config.accent_auto && warnings.is_empty(), "{warnings:?}");
        assert!(!has_key(&dir.join("missing.toml"), "accent_auto"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_wrapper_inherits_fallbacks_for_the_missing_icons() {
        let all = |_: &str| true;
        assert_eq!(icon_inherits("Yaru", "Papirus-Dark", all), ["Yaru", "Papirus-Dark", "Adwaita", "breeze-dark", "hicolor"]);
        assert_eq!(icon_inherits("Yaru", "Papirus-Light", all), ["Yaru", "Papirus-Light", "Adwaita", "breeze-dark", "hicolor"]);
        // Sem repetir o escolhido, e só os instalados
        assert_eq!(icon_inherits("Adwaita", "Papirus-Dark", all), ["Adwaita", "Papirus-Dark", "breeze-dark", "hicolor"]);
        assert_eq!(icon_inherits("Yaru", "Papirus-Dark", |n| n == "Adwaita"), ["Yaru", "Adwaita", "hicolor"]);
        assert_eq!(icon_inherits("Yaru", "Papirus-Dark", |_| false), ["Yaru", "hicolor"]);
        assert_eq!(icon_inherits("hicolor", "Papirus-Dark", |_| false), ["hicolor"]);
        // O Papirus, como antes: só o Breeze Dark de reserva
        assert_eq!(icon_inherits("Papirus-Dark", "Papirus-Dark", all), ["Papirus-Dark", "breeze-dark", "hicolor"]);
    }

    #[test]
    fn changing_the_components_mode_changes_the_papirus_variant() {
        let all = |_: &str| true;
        // Tema claro: Claro usa o Papirus-Light; de volta ao Misto, o Papirus
        assert_eq!(components_icons("Papirus", false, true, all), Some("Papirus-Light"));
        assert_eq!(components_icons("Papirus-Light", false, false, all), Some("Papirus"));
        // Nada a trocar: já é o certo, o tema é escuro, os ícones são outros ou a variante não está instalada
        assert_eq!(components_icons("Papirus-Light", false, true, all), None);
        assert_eq!(components_icons("Papirus-Dark", true, true, all), None);
        assert_eq!(components_icons("Yaru", false, true, all), None);
        assert_eq!(components_icons("Papirus", false, true, |_| false), None);
    }

    #[test]
    fn icons_stay_unless_papirus_is_in_use() {
        // (em uso, instalados, ícones com o nome do tema) → o gravado; o tema escolhido é escuro (Papirus-Dark), e
        // o tema em uso não traz ícones com o nome dele
        let cases: &[(&str, &[&str], Option<&str>, &str)] = &[
            // Um tema de ícones da pessoa, instalado, fica: com ou sem o Papirus, com ou sem ícones do tema
            ("Yaru", &["Yaru", "Papirus-Dark", "Mint-Y-Red"], Some("Mint-Y-Red"), "Yaru"),
            ("Yaru", &["Yaru"], None, "Yaru"),
            ("Novo-Red", &["Novo-Red", "Papirus-Dark"], None, "Novo-Red"),
            // O Papirus em uso (qualquer um dos três) segue o estilo do tema
            ("Papirus", &["Papirus", "Papirus-Dark"], Some("Mint-Y-Red"), "Papirus-Dark"),
            ("Papirus-Light", &["Papirus-Light", "Papirus-Dark"], None, "Papirus-Dark"),
            // O do config não instalado: o Papirus, se houver; senão os do tema; senão a reserva
            ("Sumiu", &["Papirus-Dark", "Mint-Y-Red"], Some("Mint-Y-Red"), "Papirus-Dark"),
            ("Papirus-Dark", &["Mint-Y-Red"], Some("Mint-Y-Red"), "Mint-Y-Red"),
            ("Papirus-Dark", &["Adwaita"], None, "reserva"),
        ];
        for (current, installed, theme_icons, expected) in cases {
            let got = pick_icons(current, None, "Papirus-Dark", *theme_icons, |n| installed.contains(&n), || "reserva".into());
            assert_eq!(&got, expected, "{current} {installed:?} {theme_icons:?}");
        }
        // Os ícones que vieram com o tema em uso (Mint-Y-Red do Mint-Y-Dark-Red) acompanham o tema novo:
        // (em uso, ícones do tema em uso, instalados, ícones do tema novo) → o gravado
        let theme_cases: &[(&str, &str, &[&str], Option<&str>, &str)] = &[
            ("Mint-Y-Red", "Mint-Y-Red", &["Mint-Y-Red", "Mint-Y-Blue"], Some("Mint-Y-Blue"), "Mint-Y-Blue"),
            ("Mint-Y-Red", "Mint-Y-Red", &["Mint-Y-Red", "Papirus-Dark"], Some("Mint-Y-Blue"), "Papirus-Dark"),
            ("Mint-Y-Red", "Mint-Y-Red", &["Mint-Y-Red"], None, "reserva"),
            // Escolhidos à mão, de outro nome que o do tema em uso, ficam
            ("Yaru", "Mint-Y-Red", &["Yaru", "Mint-Y-Red", "Papirus-Dark"], Some("Mint-Y-Blue"), "Yaru"),
        ];
        for (current, in_use, installed, theme_icons, expected) in theme_cases {
            let got = pick_icons(current, Some(in_use), "Papirus-Dark", *theme_icons, |n| installed.contains(&n), || "reserva".into());
            assert_eq!(&got, expected, "{current} {in_use} {installed:?} {theme_icons:?}");
        }
    }

    #[test]
    fn accent_auto_value_rules() {
        let derived_on = Config::default(); // sem a chave, com o destaque padrão
        let off = Config { accent: "#e25252".into(), accent_auto: false, ..Config::default() };
        let on = Config { accent: "#e25252".into(), accent_auto: true, ..Config::default() };
        // --auto: sempre true, mesmo num config que nunca teve a chave; --no-auto: sempre false, mesmo com a mesma cor
        assert_eq!(accent_auto_value(Some(true), "#5294e2", &off, false), Some(true));
        assert_eq!(accent_auto_value(Some(false), "#e25252", &on, true), Some(false));
        assert_eq!(accent_auto_value(Some(false), DEFAULT_ACCENT, &derived_on, false), Some(false));
        // Outra cor à mão: false explícito, também com o modo ligado só pela regra de sem a chave
        assert_eq!(accent_auto_value(None, "#5294e2", &derived_on, false), Some(false));
        assert_eq!(accent_auto_value(None, "#5294e2", &on, true), Some(false));
        // A mesma cor (só o tema ou o estilo): a chave fica como está, presente ou não
        assert_eq!(accent_auto_value(None, "#e25252", &on, true), None);
        assert_eq!(accent_auto_value(None, DEFAULT_ACCENT, &derived_on, false), None);
        assert_eq!(accent_auto_value(None, "#e25252", &off, true), None);
        // Desligado e sem a chave: a chave não aparece; com ela, outra cor grava false
        assert_eq!(accent_auto_value(None, "#5294e2", &off, false), None);
        assert_eq!(accent_auto_value(None, "#5294e2", &off, true), Some(false));
    }

    #[test]
    fn split_tables_like_python() {
        // Os casos do ConfigValuesTests.test_split_tables do tests/test_sway_theme.py
        assert_eq!(split_tables(""), (String::new(), ""));
        assert_eq!(split_tables("a = 1\n# fim\n"), ("a = 1\n# fim\n".to_string(), ""));
        assert_eq!(
            split_tables("a = 1\n\n# fx\n[effects]\nblur = true\n"),
            ("a = 1\n\n".to_string(), "# fx\n[effects]\nblur = true\n")
        );
        assert_eq!(split_tables("[effects]\n"), (String::new(), "[effects]\n"));
    }

    #[test]
    fn new_key_goes_before_the_effects_table() {
        let dir = std::env::temp_dir().join(format!("swaydesk-set-config-effects-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("config.toml");
        let template = include_str!("../../../home-copy/.config/sway-desktop/config.toml");
        std::fs::write(&file, template.replace("folder_color = \"\"\n", "")).unwrap();
        set_config_values(&file, &[("folder_color", "teal".into()), ("accent", "#112233".into())]).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        let (config, warnings) = swaydesk_common::config::parse_config(&text);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!((config.folder_color.as_str(), config.accent.as_str()), ("teal", "#112233"));
        assert_eq!(config.effects, swaydesk_common::config::Effects::default());
        assert!(config.disabled.is_empty());
        // A chave nova fica antes dos comentários da primeira tabela ([enabled]), separada por uma linha em branco
        let (head, tail) = split_tables(&text);
        assert!(head.ends_with("folder_color = \"teal\"\n\n"), "{head}");
        assert!(tail.starts_with("# Componentes da sessão"), "{tail}");
        assert!(tail.contains("\n[effects]\n"), "{tail}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn foreign_desktop_only_outside_our_compositors() {
        assert!(foreign_desktop_note("GNOME", "").unwrap().contains("GNOME"));
        assert!(foreign_desktop_note("ubuntu:GNOME", "").unwrap().contains("ubuntu:GNOME"));
        assert!(foreign_desktop_note("KDE", "").is_some());
        for (desktop, sock) in [("sway", ""), ("Hyprland", ""), ("river", ""), ("niri", ""), ("", ""), ("KDE", "/run/user/1000/sway-ipc.sock")] {
            assert_eq!(foreign_desktop_note(desktop, sock), None, "{desktop} {sock}");
        }
    }

    #[test]
    fn color_order() {
        let css = "@define-color selected_bg_color #111111;\n@define-color theme_selected_bg_color #222222;\n@define-color accent_color #333333;\n";
        assert_eq!(accent_of(css).as_deref(), Some("#333333"));
        assert_eq!(accent_of(&css.replace("accent_color #333333", "x #333333")).as_deref(), Some("#222222"));
        assert_eq!(accent_of("@define-color selected_bg_color #ABCDEF;").as_deref(), Some("#abcdef"));
        assert_eq!(accent_of("button { color: red; }"), None);
    }

    #[test]
    fn dark_from_colors() {
        let css = |bg: &str, fg: Option<&str>| {
            format!("@define-color theme_bg_color {bg};\n{}", fg.map(|f| format!("@define-color theme_fg_color {f};\n")).unwrap_or_default())
        };
        assert!(dark_of("Cinnamox-Kashmir-Blue", &css("#577584", Some("#daeaf2"))));
        assert!(!dark_of("Falso-Dark", &css("#f0f0f0", Some("#303030"))));
        assert!(dark_of("Mint-Y-Dark", &css("#2e2e33", None)));
        assert!(!dark_of("Mint-Y", &css("#f8f8f9", None)));
        assert!(dark_of("Adwaita-dark", "button { color: red; }"));
    }

    #[test]
    fn dark_suffixes_leave_the_name() {
        for (theme, name) in [("Nome-Dark-Red", "Nome-Red"), ("Nome-Darker-Red", "Nome-Red"), ("Nome-Dark", "Nome"), ("Nome-dark", "Nome"),
            ("Nome", "Nome"), ("Nome-Darkish", "Nome-Darkish"), ("A-Dark-Dark", "A")] {
            assert_eq!(without_dark(theme), name, "{theme}");
        }
    }

    #[test]
    fn the_page_changes_are_checked_first_and_only_their_keys_are_written() {
        let pair = |k: &str, v: &str| (k.to_string(), v.to_string());
        let extras = Extras {
            components: vec![pair("corners", "square"), pair("component_opacity", "")],
            effects: vec![pair("blur", "false")],
            apps: vec![("kitty".to_string(), true)],
            cursor_size: Some(32),
        };
        // Comentários, chaves de terceiros e as outras chaves das mesmas tabelas ficam
        let before = "# meu\nminha = 1\ncomponent_opacity = 85\n\n[effects]\nshadows = false # fica\n";
        let after = config_edit::apply(before, &extras.edits().unwrap()).unwrap();
        for line in ["# meu", "minha = 1", "corners = \"square\"", "cursor_size = 32", "shadows = false # fica", "blur = false", "kitty = true"] {
            assert!(after.contains(line), "{line}: {after}");
        }
        assert!(!after.contains("component_opacity"), "{after}");
        assert!(Extras::default().edits().unwrap().is_empty());
        // Um valor inválido em qualquer grupo: erro, sem mudança nenhuma
        for bad in [
            Extras { components: vec![pair("corners", "oval")], ..extras.clone() },
            Extras { effects: vec![pair("blur", "7")], ..extras.clone() },
            Extras { apps: vec![("vim".to_string(), true)], ..extras.clone() },
            Extras { cursor_size: Some(1000), ..extras.clone() },
        ] {
            assert!(bad.edits().is_err(), "{bad:?}");
        }
    }

    #[test]
    fn the_theme_the_session_shows_follows_the_color_scheme() {
        let installed = |name: &str| ["Mint-Y", "Mint-Y-dark"].contains(&name);
        assert_eq!(shown_theme("Adwaita", "default", installed).as_deref(), Some("Adwaita"));
        assert_eq!(shown_theme("Adwaita", "prefer-dark", installed).as_deref(), Some("Adwaita-dark"));
        assert_eq!(shown_theme("Mint-Y", "prefer-dark", installed).as_deref(), Some("Mint-Y-dark"));
        assert_eq!(shown_theme("Mint-Y", "prefer-light", installed).as_deref(), Some("Mint-Y"));
        assert_eq!(shown_theme("Gone", "default", installed), None);
        assert_eq!(shown_theme("", "prefer-dark", installed), None);
    }
}
