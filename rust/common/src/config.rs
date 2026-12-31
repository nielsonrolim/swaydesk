//! A config do desktop (`~/.config/swaydesk/config.toml`, ou a pasta velha: veja `dirs`), as cores e as fontes: o porte do que
//! os componentes usam de `desktop_config.py`. Um valor ruim vira aviso e não invalida os outros.
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use crate::tokens::{self, Look};

pub const DEFAULT_ACCENT: &str = "#199ca8";
/// Abaixo disso, texto preto: todas as cores do Mint-Y ficam com branco, como nos temas.
const MIN_WHITE_CONTRAST: f64 = 2.4;
pub const TEXT_FONT: &str = "Noto Sans";
pub const ICON_FONT: &str = "Symbols Nerd Font";
// As mesmas chaves do Config do desktop_config.py
const KNOWN: &[&str] = &[
    "locale", "weather_location", "holidays", "accent", "accent_auto", "light_components", "gtk_theme", "icon_theme", "folder_color", "file_manager", "terminal",
    "components", "enabled", "effects", "shortcuts", "power_profiles_in_system", "cursor_size", "cursor_theme", "corners",
    "component_opacity",
    "lock_after", "screen_off_after", "suspend_after", "auto_tiling",
    "auto_tiling_workspaces", "primary_monitor",
];
/// A organização automática das janelas (o auto_tiling): "none", "spiral" (o autotiling da distro) ou "main-stack" (o swaydesk-main-stack). O AUTO_TILING
/// do Python.
pub const AUTO_TILING: &[&str] = &["none", "spiral", "main-stack"];
/// As chaves do [enabled]: os componentes da sessão que podem ser desligados (o ENABLED_KEYS do Python). O
/// external_gpu (as outras placas, para o monitor ligado a elas) é lido pelo sway-session, antes do Sway.
pub const ENABLED_KEYS: &[&str] = &[
    "dock", "app_grid", "switcher", "notifications", "osd", "clipboard_history", "nightlight", "bing_wallpaper",
    "polkit_agent", "update_notifier", "displays", "autostart", "input_method", "external_gpu", "workspaces_per_monitor",
];
/// As chaves do [enabled] que vêm desligadas: só um `true` (do usuário ou da camada do sistema) liga. O
/// input_method (o fcitx5, para o ç no Chromium e no Electron) muda a digitação de todos os apps: num sistema que já
/// existe, os pacotes não o ligam sozinhos; as ISOs ligam pelo SYSTEM_PATH. O DEFAULT_OFF do Python.
pub const DEFAULT_OFF: &[&str] = &[
    "input_method", "external_gpu", "theme_apps.kitty", "theme_apps.herdr", "theme_apps.alacritty", "theme_apps.ghostty",
    "theme_apps.wezterm", "theme_apps.foot", "theme_apps.btop",
];
/// Os apps de fora que o app Tema pinta ([enabled.theme_apps]): todos vêm desligados (no DEFAULT_OFF), também numa
/// atualização, e quem usa liga no app Tema (decisão do usuário, 0.2.1). O THEME_APPS do Python.
pub const THEME_APPS: &[&str] = &["kitty", "herdr", "alacritty", "ghostty", "wezterm", "foot", "btop"];
/// A camada do sistema: só o [enabled] dela é lido, por baixo do config do usuário (a chave do usuário vence).
/// Nenhum pacote a traz; as ISOs a trazem com os padrões delas. O SWAYDESK_SYSTEM_CONFIG troca o caminho nos
/// testes.
pub const SYSTEM_PATH: &str = "/etc/swaydesk/config.toml";
/// As do [enabled.bar], com o módulo da Waybar de cada uma (o BAR_MODULES do Python). Os workspaces, o
/// sway/mode e a bandeja ficam sempre.
pub const BAR_MODULES: &[(&str, &str)] = &[
    ("weather", "custom/weather"), ("clock", "custom/clock"), ("media", "custom/media"), ("recording", "custom/rec"),
    ("notifications", "custom/notification"), ("clipboard", "custom/clipboard"), ("language", "custom/language"),
    ("system", "custom/system"), ("brightness", "custom/brightness"), ("caffeine", "custom/caffeine"),
    ("bluetooth", "custom/bluetooth"), ("network", "custom/network"), ("volume", "custom/volume"),
    ("battery", "custom/battery"), ("power", "custom/power"), ("updates", "custom/updates"),
];
// As chaves do [effects] (o Effects do desktop_config.py)
pub const EFFECT_KEYS: &[&str] = &["corner_radius", "blur", "shadows", "layer_blur", "dim_inactive", "animation_duration_ms"];
/// O maior corner_radius aceito: mais que isso, os cantos comem o conteúdo das janelas
pub const MAX_CORNER_RADIUS: i64 = 30;
/// O limite do animation_duration_ms do SwayFX (5 segundos)
pub const MAX_ANIMATION_DURATION_MS: i64 = 5000;
/// Os valores do component_opacity: com menos, o texto não chega a 4,5:1 sobre um papel de parede branco
pub const COMPONENT_OPACITIES: std::ops::RangeInclusive<i64> = 80..=100;
/// Os valores do corners
pub const CORNERS: &[&str] = &["round", "square"];
/// O tamanho do cursor aceito no cursor_size, em pixels (o padrão é o cursor::CURSOR_SIZE)
pub const CURSOR_SIZES: std::ops::RangeInclusive<i64> = 16..=96;
/// Os tempos do sway-idle, em minutos inteiros: bloquear, apagar a tela e suspender (só na bateria). O 0 é nunca
pub const IDLE_KEYS: &[&str] = &["lock_after", "screen_off_after", "suspend_after"];
/// Os minutos aceitos nos IDLE_KEYS (um dia no máximo)
pub const IDLE_MINUTES: std::ops::RangeInclusive<i64> = 0..=1440;

/// As cores do papirus-folders, com a cor da frente da pasta (48x48/places/folder-<cor>.svg). A adwaita e
/// a yaru são o destaque padrão desses temas, e não a cor da pasta. Na ordem do desktop_config.py.
pub const PAPIRUS_COLORS: &[(&str, &str)] = &[
    ("adwaita", "#3584e4"), ("black", "#4f4f4f"), ("blue", "#5294e2"), ("bluegrey", "#607d8b"), ("breeze", "#57b8ec"),
    ("brown", "#ae8e6c"), ("carmine", "#a30002"), ("cyan", "#00bcd4"), ("darkcyan", "#45abb7"), ("deeporange", "#eb6637"),
    ("green", "#87b158"), ("grey", "#8e8e8e"), ("indigo", "#5c6bc0"), ("magenta", "#ca71df"), ("nordic", "#81a1c1"),
    ("orange", "#ee923a"), ("palebrown", "#d1bfae"), ("paleorange", "#eeca8f"), ("pink", "#f06292"), ("red", "#e25252"),
    ("teal", "#16a085"), ("violet", "#7e57c2"), ("white", "#e4e4e4"), ("yaru", "#e95420"), ("yellow", "#f9bd30"),
];
pub const COMPONENTS: &[&str] = &["auto", "python", "rust"];
/// Os perfis de atalhos do shortcuts (o SHORTCUT_PROFILES do Python): o nome no config e o nome mostrado, o da
/// marca, sem tradução. Cada um é um sway/keys/<nome>.conf, incluído depois do keys/base.conf.
pub const SHORTCUT_PROFILES: &[(&str, &str)] =
    &[("swaydesk", "Swaydesk"), ("i3", "i3"), ("sway", "Sway"), ("hyprland", "Hyprland"), ("niri", "niri"), ("dwm", "dwm")];
/// A pasta dos perfis no pacote swaydesk-desktop (a do config do Sway da sessão do pacote)
pub const PACKAGE_KEYS_DIR: &str = "/usr/share/swaydesk-desktop/sway/keys";

/// O hex de uma cor do Papirus.
pub fn papirus_color(name: &str) -> Option<&'static str> {
    PAPIRUS_COLORS.iter().find(|(n, _)| *n == name).map(|(_, c)| *c)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    /// Como "pt_BR"; vazio: o do ambiente
    pub locale: String,
    /// Como "#199ca8", em minúsculas
    pub accent: String,
    /// A cor de destaque tirada do papel de parede: o sway-theme accent-auto grava a cor em accent a cada troca.
    /// Sem a chave (ou com um valor inválido), ligado só se o accent é o DEFAULT_ACCENT: quem escolheu outra cor
    /// antes da chave existir fica com ela
    pub accent_auto: bool,
    /// Se o accent_auto veio do config (um true ou false válido), e não do padrão: o accent_auto_for o usa
    pub accent_auto_set: bool,
    /// O código do país dos feriados do calendário, como "BR"; vazio: o do locale; "none": nenhum
    pub holidays: String,
    /// A cidade do tempo, como "São Paulo"; vazio: o wttr.in usa a do IP
    pub weather_location: String,
    pub gtk_theme: String,
    /// Com um tema claro, se os componentes também ficam claros (o modo Claro); sem a chave, escuros (o Misto)
    pub light_components: bool,
    pub icon_theme: String,
    /// A cor das pastas do Papirus, como "teal"; vazio: a mais perto do destaque
    pub folder_color: String,
    /// O comando, como "thunar"; vazio: o primeiro instalado
    pub file_manager: String,
    /// O terminal (um comando, como "foot"); vazio: o kitty ou o primeiro instalado dos TERMINALS
    pub terminal: String,
    /// A versão dos componentes: auto (Rust onde houver), python ou rust
    pub components: String,
    /// O perfil de atalhos, um dos SHORTCUT_PROFILES; "swaydesk" sem a chave ou com um nome inválido
    pub shortcuts: String,
    /// A organização automática das janelas, um dos AUTO_TILING; "none" sem a chave ou com um valor inválido
    pub auto_tiling: String,
    /// As áreas de trabalho (os números) em que a organização automática vale, em ordem e sem repetir; vazia: todas
    pub auto_tiling_workspaces: Vec<u32>,
    /// O monitor que fica com as áreas de números simples, com o workspaces_per_monitor: o nome da saída (`HDMI-A-1`) ou a
    /// marca, o modelo e a série. Vazio: a tela interna, ou a mais à esquerda
    pub primary_monitor: String,
    /// Quando o popup Sistema mostra os perfis de energia, um dos power::IN_SYSTEM: "auto" (só sem bateria),
    /// "always" ou "never"; "auto" sem a chave ou com um valor inválido
    pub power_profiles_in_system: String,
    /// Os cantos dos componentes, um dos CORNERS; "round" sem a chave ou com um valor inválido
    pub corners: String,
    /// A opacidade dos fundos dos componentes, em %, de COMPONENT_OPACITIES; None (sem a chave ou com um valor
    /// inválido): a de sempre de cada um
    pub component_opacity: Option<u8>,
    /// O tamanho do cursor, em pixels, de CURSOR_SIZES; o cursor::CURSOR_SIZE sem a chave ou com um valor inválido
    pub cursor_size: u32,
    /// Os IDLE_KEYS: os minutos até bloquear, apagar a tela e suspender (na bateria); 0 é nunca
    pub lock_after: u32,
    pub screen_off_after: u32,
    pub suspend_after: u32,
    /// O tema do cursor instalado; vazio ou ausente: o automático (o cursor::cursor_theme)
    pub cursor_theme: String,
    /// Os componentes desligados no [enabled] (false), como "dock" ou "bar.weather". O que não está aqui
    /// está ligado: a chave ausente liga, para um config antigo continuar como era (menos as do DEFAULT_OFF)
    pub disabled: BTreeSet<String>,
    /// Os ligados com true no [enabled] e no [enabled.bar]: no enabled só contam para as chaves do DEFAULT_OFF;
    /// no with_system, marcam as chaves que o usuário deu, que vencem a camada do sistema
    pub turned_on: BTreeSet<String>,
    /// Os efeitos do SwayFX ([effects]); o Sway puro os ignora
    pub effects: Effects,
}

impl Config {
    /// Os minutos de um dos IDLE_KEYS; None para outra chave.
    pub fn idle_minutes(&self, key: &str) -> Option<u32> {
        match key {
            "lock_after" => Some(self.lock_after),
            "screen_off_after" => Some(self.screen_off_after),
            "suspend_after" => Some(self.suspend_after),
            _ => None,
        }
    }

    fn idle_slot(&mut self, key: &str) -> Option<&mut u32> {
        match key {
            "lock_after" => Some(&mut self.lock_after),
            "screen_off_after" => Some(&mut self.screen_off_after),
            "suspend_after" => Some(&mut self.suspend_after),
            _ => None,
        }
    }

    /// O visual dos componentes (os tokens do CSS).
    pub fn look(&self) -> Look {
        Look { square: self.corners == "square", opacity: self.component_opacity, base: crate::gtk_theme::base(self) }
    }

    /// Os efeitos em vigor: com os cantos retos, o corner_radius padrão vira 0. Escrito ou não: o config.toml modelo
    /// o escreve. Um valor diferente do padrão é escolha do usuário, e vence.
    pub fn window_effects(&self) -> Effects {
        let mut effects = self.effects.clone();
        if self.corners == "square" && effects.corner_radius == Effects::default().corner_radius {
            effects.corner_radius = 0;
        }
        effects
    }

    /// Se o componente está ligado. Um nome desconhecido conta como ligado.
    pub fn enabled(&self, name: &str) -> bool {
        if self.disabled.contains(name) {
            return false;
        }
        !DEFAULT_OFF.contains(&name) || self.turned_on.contains(name)
    }

    /// Se o app Tema pinta este app de fora (o [enabled.theme_apps]). Um app que ele não conhece nunca.
    pub fn theme_app(&self, app: &str) -> bool {
        THEME_APPS.contains(&app) && self.enabled(&format!("theme_apps.{app}"))
    }

    /// Põe por baixo o [enabled] da camada do sistema: cada chave que o usuário não deu fica com o valor dela.
    pub fn with_system(mut self, system: &Config) -> Config {
        let given = |name: &String| self.disabled.contains(name) || self.turned_on.contains(name);
        let off: Vec<String> = system.disabled.iter().filter(|n| !given(n)).cloned().collect();
        let on: Vec<String> = system.turned_on.iter().filter(|n| !given(n)).cloned().collect();
        self.disabled.extend(off);
        self.turned_on.extend(on);
        self
    }
}

/// Se o nome é uma das chaves do [enabled] ("dock"), do [enabled.bar] ("bar.weather") ou do [enabled.theme_apps]
/// ("theme_apps.kitty").
pub fn known_component(name: &str) -> bool {
    ENABLED_KEYS.contains(&name)
        || name.strip_prefix("bar.").is_some_and(|m| BAR_MODULES.iter().any(|(k, _)| *k == m))
        || name.strip_prefix("theme_apps.").is_some_and(|app| THEME_APPS.contains(&app))
}

/// Os nomes que uma subtabela do [enabled] aceita: os módulos do [enabled.bar] ou os apps do [enabled.theme_apps].
fn subtable_names(key: &str) -> Option<Vec<&'static str>> {
    match key {
        "bar" => Some(BAR_MODULES.iter().map(|(k, _)| *k).collect()),
        "theme_apps" => Some(THEME_APPS.to_vec()),
        _ => None,
    }
}

/// Os nomes desligados (false) e os ligados (true) do [enabled]. Um valor que não é true nem false, ou um nome
/// desconhecido, avisa e fica com o padrão: um erro no arquivo nunca muda nada. O parse_enabled do Python.
fn parse_enabled(value: &toml::Value, warnings: &mut Vec<String>) -> (BTreeSet<String>, BTreeSet<String>) {
    let mut off = BTreeSet::new();
    let mut on = BTreeSet::new();
    let Some(table) = value.as_table() else {
        warnings.push("config: invalid value in enabled".to_string());
        return (off, on);
    };
    for (key, value) in table {
        if let (Some(names), Some(sub)) = (subtable_names(key), value.as_table()) {
            for (name, shown) in sub {
                if !names.contains(&name.as_str()) {
                    warnings.push(format!("config: unknown option: enabled.{key}.{name}"));
                } else if let Some(shown) = shown.as_bool() {
                    // O true também entra: é a chave que o usuário deu, e vence a camada do sistema
                    if shown { &mut on } else { &mut off }.insert(format!("{key}.{name}"));
                } else {
                    warnings.push(format!("config: invalid value in enabled.{key}.{name} (use true or false)"));
                }
            }
        } else if !ENABLED_KEYS.contains(&key.as_str()) {
            warnings.push(format!("config: unknown option: enabled.{key}"));
        } else if let Some(value) = value.as_bool() {
            if value { &mut on } else { &mut off }.insert(key.clone());
        } else {
            warnings.push(format!("config: invalid value in enabled.{key} (use true or false)"));
        }
    }
    (off, on)
}

/// Os efeitos do SwayFX, do [effects] da config. Cantos, sombras e o blur das janelas vêm ligados e discretos; o
/// blur das camadas vem desligado (na VM, com virgl, ele deixou lixo visual na barra e nos popups) até um teste
/// numa GPU real. Cada efeito liga ou desliga sozinho, e uma chave ausente fica com o padrão.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Effects {
    /// Os cantos arredondados das janelas e das camadas, em pixels; 0 desliga
    pub corner_radius: u32,
    /// O blur atrás das janelas transparentes
    pub blur: bool,
    /// A sombra das janelas
    pub shadows: bool,
    /// O blur atrás da Waybar, da dock, da grade, dos popups, das notificações, do OSD e do switcher; desligado
    /// por padrão
    pub layer_blur: bool,
    /// O escurecimento das janelas sem o foco, em centésimos (0.15 na config: 15); 0 desliga
    pub dim_inactive: u32,
    /// A duração das animações do SwayFX 0.6 (abrir e fechar janelas), em milissegundos; 0 (o padrão) desliga
    pub animation_duration_ms: u32,
}

impl Default for Effects {
    fn default() -> Self {
        Effects { corner_radius: 10, blur: true, shadows: true, layer_blur: false, dim_inactive: 0, animation_duration_ms: 0 }
    }
}

/// O [effects] da config, com os avisos de cada chave ruim (as outras valem).
pub fn parse_effects(table: &toml::Table, warnings: &mut Vec<String>) -> Effects {
    let mut effects = Effects::default();
    for (key, value) in table {
        if !EFFECT_KEYS.contains(&key.as_str()) {
            warnings.push(format!("config: unknown option: effects.{key}"));
            continue;
        }
        match (key.as_str(), value) {
            ("corner_radius", toml::Value::Integer(n)) if (0..=MAX_CORNER_RADIUS).contains(n) => {
                effects.corner_radius = *n as u32
            }
            ("corner_radius", _) => {
                warnings.push(format!("config: invalid effects.corner_radius (use 0 to {MAX_CORNER_RADIUS})"))
            }
            ("blur", toml::Value::Boolean(on)) => effects.blur = *on,
            ("shadows", toml::Value::Boolean(on)) => effects.shadows = *on,
            ("layer_blur", toml::Value::Boolean(on)) => effects.layer_blur = *on,
            ("blur" | "shadows" | "layer_blur", _) => {
                warnings.push(format!("config: invalid effects.{key} (use true or false)"))
            }
            // 0 a 1, em float ou inteiro (0 e 1); guardado em centésimos, como o Python
            ("dim_inactive", toml::Value::Float(x)) if (0.0..=1.0).contains(x) => {
                effects.dim_inactive = (x * 100.0).round() as u32
            }
            ("dim_inactive", toml::Value::Integer(n)) if (0..=1).contains(n) => effects.dim_inactive = *n as u32 * 100,
            ("dim_inactive", _) => warnings.push("config: invalid effects.dim_inactive (use 0.0 to 1.0)".to_string()),
            ("animation_duration_ms", toml::Value::Integer(n)) if (0..=MAX_ANIMATION_DURATION_MS).contains(n) => {
                effects.animation_duration_ms = *n as u32
            }
            ("animation_duration_ms", _) => warnings.push(format!(
                "config: invalid effects.animation_duration_ms (use 0 to {MAX_ANIMATION_DURATION_MS})"
            )),
            _ => {}
        }
    }
    effects
}

impl Config {
    /// O accent_auto em vigor, com o papel de parede existindo ou não. Sem a chave no config, desligado sem o
    /// arquivo: numa instalação sem papel, o interruptor da cor do papel não aparece ligado só para avisar que
    /// não há papel. Um true ou false que o usuário gravou vale sempre. O parse não olha o disco: quem chama diz
    pub fn accent_auto_for(&self, wallpaper_exists: bool) -> bool {
        self.accent_auto && (self.accent_auto_set || wallpaper_exists)
    }
}

impl Default for Config {
    fn default() -> Self {
        Config {
            locale: String::new(),
            accent: DEFAULT_ACCENT.to_string(),
            accent_auto: true,
            accent_auto_set: false,
            holidays: String::new(),
            weather_location: String::new(),
            gtk_theme: "Mint-Y-Dark-Teal".to_string(),
            light_components: false,
            icon_theme: "Papirus-Dark".to_string(),
            folder_color: String::new(),
            file_manager: String::new(),
            terminal: String::new(),
            components: "auto".to_string(),
            shortcuts: "swaydesk".to_string(),
            auto_tiling: "none".to_string(),
            auto_tiling_workspaces: Vec::new(),
            primary_monitor: String::new(),
            power_profiles_in_system: "auto".to_string(),
            corners: "round".to_string(),
            component_opacity: None,
            cursor_size: crate::cursor::CURSOR_SIZE,
            lock_after: 10,
            screen_off_after: 15,
            suspend_after: 30,
            cursor_theme: String::new(),
            disabled: BTreeSet::new(),
            turned_on: BTreeSet::new(),
            effects: Effects::default(),
        }
    }
}

/// Um nome para o cursor_theme, que vai sem aspas na linha seat do Sway: o is_name sem espaço (partiria o tema do
/// tamanho) e sem um nome só de pontos (a pasta de cima). O CURSOR_NAME do desktop_config.py.
fn is_cursor_name(value: &str) -> bool {
    is_name(value, false) && !value.chars().all(|c| c == '.')
}

/// O `[\w .+-]+` (THEME_NAME) e, sem o espaço, o `[\w.+-]+` (COMMAND_NAME) do Python.
fn is_name(value: &str, space: bool) -> bool {
    !value.is_empty() && value.chars().all(|c| c.is_alphanumeric() || "_.+-".contains(c) || (space && c == ' '))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Palette {
    pub accent: String,
    /// O destaque sob o mouse
    pub hover: String,
    /// O indicador de onde a próxima janela abre, no Sway
    pub bright: String,
    /// Texto secundário sobre o destaque
    pub soft: String,
    /// Texto sobre o destaque
    pub on_accent: String,
    /// O tema do GTK desenha o switch numa imagem (theme_draws_switch_image_in): o accent_css fica sem o SWITCH_CSS
    pub image_switch: bool,
    /// O visual dos componentes (Config::look), para os tokens do accent_css
    pub look: Look,
}

fn env_dir(name: &str, fallback: &str) -> PathBuf {
    match std::env::var_os(name) {
        Some(value) if !value.is_empty() => PathBuf::from(value),
        _ => home().join(fallback),
    }
}

pub fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"))
}

/// A pasta dos perfis de atalhos desta sessão (o keys_dir do Python). Na sessão do pacote, a do pacote. Nos
/// dotfiles, a pasta keys ao lado do config do Sway de verdade (o link ~/.config/sway/config resolvido, no
/// repositório): vale mesmo sem os links do install.sh, depois de um git pull. Sem ela, a de ~/.config/sway/keys
/// ou a do pacote, a primeira que tiver o base.conf.
pub fn keys_dir() -> PathBuf {
    if crate::paths::package_session() {
        return PathBuf::from(PACKAGE_KEYS_DIR);
    }
    let sway = env_dir("XDG_CONFIG_HOME", ".config").join("sway");
    let mut candidates = Vec::new();
    if let Some(real) = std::fs::canonicalize(sway.join("config")).ok().and_then(|p| p.parent().map(|d| d.join("keys"))) {
        candidates.push(real);
    }
    candidates.push(sway.join("keys"));
    candidates.push(PathBuf::from(PACKAGE_KEYS_DIR));
    let first = candidates[0].clone();
    candidates.into_iter().find(|d| d.join("base.conf").is_file()).unwrap_or(first)
}

/// O arquivo de atalhos de um perfil (`<keys_dir>/<perfil>.conf`), se existir. Um nome que não é dos
/// SHORTCUT_PROFILES dá None.
pub fn shortcut_keys_file(profile: &str) -> Option<PathBuf> {
    if !SHORTCUT_PROFILES.iter().any(|(id, _)| *id == profile) {
        return None;
    }
    Some(keys_dir().join(format!("{profile}.conf"))).filter(|p| p.is_file())
}

pub fn path() -> PathBuf {
    crate::dirs::config_dir().join("config.toml")
}

pub fn data_home() -> PathBuf {
    env_dir("XDG_DATA_HOME", ".local/share")
}

pub fn cache_home() -> PathBuf {
    env_dir("XDG_CACHE_HOME", ".cache")
}

fn is_locale(value: &str) -> bool {
    let b = value.as_bytes();
    b.len() == 5 && b[..2].iter().all(u8::is_ascii_lowercase) && b[2] == b'_' && b[3..].iter().all(u8::is_ascii_uppercase)
}

/// Os gerenciadores de arquivos conhecidos, na ordem de preferência, com o nome do .desktop de cada um.
pub const FILE_MANAGERS: &[(&str, &str)] =
    &[("nemo", "nemo"), ("thunar", "thunar"), ("nautilus", "org.gnome.Nautilus"), ("dolphin", "org.kde.dolphin")];

/// O gerenciador de arquivos: o file_manager da config ou, sem ele, o primeiro dos FILE_MANAGERS instalado
/// (`installed`), ou o thunar. O `get file_manager` do desktop-config, que o sway-files usa.
pub fn file_manager(config: &Config, installed: impl Fn(&str) -> bool) -> String {
    if !config.file_manager.is_empty() {
        return config.file_manager.clone();
    }
    FILE_MANAGERS.iter().map(|(n, _)| *n).find(|n| installed(n)).unwrap_or("thunar").to_string()
}

/// Os terminais conhecidos, com o .desktop de cada um: o kitty, o do Swaydesk, vem antes. São também os que o
/// sway-terminal sabe abrir com um comando (-e) e uma classe (--class).
pub const TERMINALS: &[(&str, &str)] = &[
    ("kitty", "kitty"),
    ("foot", "foot"),
    ("alacritty", "Alacritty"),
    ("ptyxis", "org.gnome.Ptyxis"),
    ("kgx", "org.gnome.Console"),
    ("konsole", "org.kde.konsole"),
    ("xfce4-terminal", "xfce4-terminal"),
];

/// O terminal: o terminal da config ou, sem ele, o primeiro dos TERMINALS instalado (o kitty antes), ou o
/// kitty. O `get terminal` do desktop-config, que o sway-terminal usa.
pub fn terminal(config: &Config, installed: impl Fn(&str) -> bool) -> String {
    if !config.terminal.is_empty() {
        return config.terminal.clone();
    }
    TERMINALS.iter().map(|(n, _)| *n).find(|n| installed(n)).unwrap_or("kitty").to_string()
}

/// O `#[0-9a-fA-F]{6}` (ACCENT) do Python.
pub fn is_accent(value: &str) -> bool {
    value.len() == 7 && value.starts_with('#') && value[1..].bytes().all(|c| c.is_ascii_hexdigit())
}

/// A lista de áreas de trabalho: só inteiros de 1 para cima; em ordem e sem repetir. None se algo não valer.
fn workspace_numbers(value: &toml::Value) -> Option<Vec<u32>> {
    let numbers = value.as_array()?;
    let mut numbers: Vec<u32> = numbers.iter().map(|n| n.as_integer().and_then(|n| u32::try_from(n).ok()).filter(|n| *n > 0)).collect::<Option<_>>()?;
    numbers.sort_unstable();
    numbers.dedup();
    Some(numbers)
}

/// Devolve a config e os avisos.
pub fn parse_config(text: &str) -> (Config, Vec<String>) {
    let mut config = Config::default();
    let mut warnings = Vec::new();
    let mut auto_given = false;
    let table = match text.parse::<toml::Table>() {
        Ok(table) => table,
        Err(err) => return (config, vec![format!("config: could not read: {}", err.message())]),
    };
    for (key, value) in &table {
        if !KNOWN.contains(&key.as_str()) {
            warnings.push(format!("config: unknown option: {key}"));
            continue;
        }
        if key == "enabled" {
            (config.disabled, config.turned_on) = parse_enabled(value, &mut warnings);
            continue;
        }
        if key == "effects" {
            match value.as_table() {
                Some(effects) => config.effects = parse_effects(effects, &mut warnings),
                None => warnings.push("config: invalid value in effects (use an [effects] table)".to_string()),
            }
            continue;
        }
        if key == "accent_auto" {
            match value.as_bool() {
                Some(auto) => {
                    config.accent_auto = auto;
                    auto_given = true;
                }
                None => warnings.push("config: invalid value in accent_auto (use true or false)".to_string()),
            }
            continue;
        }
        if IDLE_KEYS.contains(&key.as_str()) {
            match value {
                toml::Value::Integer(n) if IDLE_MINUTES.contains(n) => {
                    *config.idle_slot(key).expect("an idle key") = *n as u32;
                }
                _ => warnings.push(format!("config: invalid {key} (use 0 to 1440 minutes; 0 is never)")),
            }
            continue;
        }
        if key == "light_components" {
            match value.as_bool() {
                Some(light) => config.light_components = light,
                None => warnings.push("config: invalid value in light_components (use true or false)".to_string()),
            }
            continue;
        }
        if key == "component_opacity" {
            match value {
                toml::Value::Integer(n) if COMPONENT_OPACITIES.contains(n) => config.component_opacity = Some(*n as u8),
                _ => warnings.push("config: invalid component_opacity (use 80 to 100)".to_string()),
            }
            continue;
        }
        if key == "cursor_size" {
            match value {
                toml::Value::Integer(n) if CURSOR_SIZES.contains(n) => config.cursor_size = *n as u32,
                _ => warnings.push(format!(
                    "config: invalid cursor_size (use {} to {})", CURSOR_SIZES.start(), CURSOR_SIZES.end()
                )),
            }
            continue;
        }
        if key == "auto_tiling_workspaces" {
            match workspace_numbers(value) {
                Some(numbers) => config.auto_tiling_workspaces = numbers,
                None => warnings.push("config: invalid auto_tiling_workspaces (use workspace numbers, like [1, 3])".to_string()),
            }
            continue;
        }
        let Some(value) = value.as_str() else {
            warnings.push(format!("config: invalid value in {key}"));
            continue;
        };
        match key.as_str() {
            "locale" if !value.is_empty() && !is_locale(value) => {
                warnings.push(format!("config: invalid locale: {value} (use one like pt_BR)"))
            }
            "locale" => config.locale = value.to_string(),
            "accent" if !is_accent(value) => {
                warnings.push(format!("config: invalid accent color: {value} (use one like {DEFAULT_ACCENT})"))
            }
            "accent" => config.accent = value.to_lowercase(),
            // Como o HOLIDAYS do desktop_config.py: duas maiúsculas, "none" ou vazio
            "holidays"
                if !(value.is_empty() || value == "none" || (value.len() == 2 && value.bytes().all(|c| c.is_ascii_uppercase()))) =>
            {
                warnings.push(format!("config: invalid holidays: {value} (use a country code like BR, none, or empty)"))
            }
            "holidays" => config.holidays = value.to_string(),
            "weather_location" => config.weather_location = value.to_string(),
            "cursor_theme" if !value.is_empty() && !is_cursor_name(value) => {
                warnings.push(format!("config: invalid theme name in {key}: {value}"))
            }
            "cursor_theme" => config.cursor_theme = value.to_string(),
            "gtk_theme" | "icon_theme" if !is_name(value, true) => {
                warnings.push(format!("config: invalid theme name in {key}: {value}"))
            }
            "gtk_theme" => config.gtk_theme = value.to_string(),
            "icon_theme" => config.icon_theme = value.to_string(),
            "folder_color" if !value.is_empty() && papirus_color(value).is_none() => {
                warnings.push(format!("config: invalid folder color: {value} (use one of sway-theme colors, or empty)"))
            }
            "folder_color" => config.folder_color = value.to_string(),
            "components" if !COMPONENTS.contains(&value) => {
                warnings.push(format!("config: invalid components: {value} (use auto, python or rust)"))
            }
            "components" => config.components = value.to_string(),
            "shortcuts" if !SHORTCUT_PROFILES.iter().any(|(id, _)| *id == value) => warnings.push(format!(
                "config: invalid shortcuts: {value} (use swaydesk, i3, sway, hyprland, niri or dwm)"
            )),
            "shortcuts" => config.shortcuts = value.to_string(),
            "auto_tiling" if !AUTO_TILING.contains(&value) => {
                warnings.push(format!("config: invalid auto_tiling: {value} (use none, spiral or main-stack)"))
            }
            "auto_tiling" => config.auto_tiling = value.to_string(),
            "primary_monitor" => config.primary_monitor = value.trim().to_string(),
            "power_profiles_in_system" if !crate::power::IN_SYSTEM.contains(&value) => warnings.push(format!(
                "config: invalid power_profiles_in_system: {value} (use auto, always or never)"
            )),
            "power_profiles_in_system" => config.power_profiles_in_system = value.to_string(),
            "corners" if !CORNERS.contains(&value) => {
                warnings.push(format!("config: invalid corners: {value} (use round or square)"))
            }
            "corners" => config.corners = value.to_string(),
            "file_manager" if !value.is_empty() && !is_name(value, false) => {
                warnings.push(format!("config: invalid file manager: {value} (use the command name, like thunar)"))
            }
            "file_manager" => config.file_manager = value.to_string(),
            "terminal" if !value.is_empty() && !is_name(value, false) => {
                warnings.push(format!("config: invalid terminal: {value} (use the command name, like kitty)"))
            }
            "terminal" => config.terminal = value.to_string(),
            _ => {}
        }
    }
    if !auto_given {
        config.accent_auto = config.accent == DEFAULT_ACCENT;
    }
    config.accent_auto_set = auto_given;
    (config, warnings)
}

pub fn load_config(file: &Path) -> (Config, Vec<String>) {
    match std::fs::read_to_string(file) {
        Ok(text) => parse_config(&text),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => (Config::default(), vec![]),
        Err(err) => (Config::default(), vec![format!("config: could not read {}: {err}", file.display())]),
    }
}

/// Se o arquivo da config pode ser lido agora: não existe (vale o padrão) ou é um TOML que se lê inteiro. Um arquivo
/// pela metade (a escrita ainda corre) ou com erro de sintaxe dá false: quem acompanha as cores ao vivo mantém as de
/// antes, e não pisca o padrão enquanto o arquivo se completa.
pub fn file_is_readable(file: &Path) -> bool {
    match std::fs::read_to_string(file) {
        Ok(text) => text.parse::<toml::Table>().is_ok(),
        Err(err) => err.kind() == std::io::ErrorKind::NotFound,
    }
}

/// O caminho da camada do sistema (o SYSTEM_PATH, ou o SWAYDESK_SYSTEM_CONFIG dos testes).
pub fn system_path() -> PathBuf {
    std::env::var_os("SWAYDESK_SYSTEM_CONFIG").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| SYSTEM_PATH.into())
}

/// A camada do sistema: só o [enabled]; outra chave avisa e é ignorada. Sem o arquivo, vazia.
pub fn load_system(file: &Path) -> (Config, Vec<String>) {
    let table = match std::fs::read_to_string(file).map(|text| text.parse::<toml::Table>()) {
        Ok(Ok(table)) => table,
        Ok(Err(err)) => return (Config::default(), vec![format!("config: could not read {}: {}", file.display(), err.message())]),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return (Config::default(), vec![]),
        Err(err) => return (Config::default(), vec![format!("config: could not read {}: {err}", file.display())]),
    };
    let mut warnings: Vec<String> = table
        .keys()
        .filter(|k| *k != "enabled")
        .map(|key| format!("config: {}: only [enabled] is read, not {key}", file.display()))
        .collect();
    let mut system = Config::default();
    if let Some(enabled) = table.get("enabled") {
        (system.disabled, system.turned_on) = parse_enabled(enabled, &mut warnings);
    }
    (system, warnings)
}

/// A config do usuário, com a camada do sistema por baixo do [enabled]; os avisos vão para o stderr (o sway.log),
/// cada um uma vez por processo: um componente lê a config várias vezes (a paleta, as traduções, cada recarga), e
/// o mesmo aviso saía de novo a cada leitura. Um aviso novo (o arquivo mudou) ainda sai; o mesmo texto, corrigido e
/// depois de volta, só sai de novo quando o processo reinicia. Cada um começa com o nome do programa e termina com o
/// arquivo, entre parênteses. O load do desktop_config.py.
pub fn load() -> Config {
    load_with(true)
}

/// O load sem os avisos: as consultas do swaydesk-desktop-config (get, enabled, waybar), que os scripts da sessão
/// fazem a cada login; o generate e o setup avisam.
pub fn load_quiet() -> Config {
    load_with(false)
}

fn load_with(warn: bool) -> Config {
    let (user_file, system_file) = (path(), system_path());
    let (config, warnings) = load_config(&user_file);
    let (system, system_warnings) = load_system(&system_file);
    static PRINTED: std::sync::Mutex<BTreeSet<String>> = std::sync::Mutex::new(BTreeSet::new());
    let mut printed = PRINTED.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    // O programa na frente (um grep conta um aviso por processo) e o arquivo no fim (o que corrigir)
    let program = std::env::current_exe().ok().and_then(|exe| Some(exe.file_name()?.to_string_lossy().into_owned()));
    let program = program.unwrap_or_else(|| "swaydesk".into());
    let all = warnings.into_iter().map(|w| (w, &user_file)).chain(system_warnings.into_iter().map(|w| (w, &system_file)));
    for (warning, file) in all {
        if warn && !printed.contains(&warning) {
            eprintln!("{program}: {warning} ({})", file.display());
            printed.insert(warning);
        }
    }
    config.with_system(&system)
}

/// O locale da config ou, sem ele, o de LC_ALL, LC_TIME ou LANG, nessa ordem (o primeiro que existir);
/// C e POSIX: vazio. O `effective_locale` do desktop_config.py.
pub fn effective_locale(config: &Config, env: &HashMap<String, String>) -> String {
    if !config.locale.is_empty() {
        return config.locale.clone();
    }
    for name in ["LC_ALL", "LC_TIME", "LANG"] {
        if let Some(value) = env.get(name).filter(|v| !v.is_empty()) {
            // O LOCALE.match do Python: "xx_YY" no começo
            let b = value.as_bytes();
            let ok = b.len() >= 5 && b[..2].iter().all(u8::is_ascii_lowercase) && b[2] == b'_' && b[3..5].iter().all(u8::is_ascii_uppercase);
            return if ok { value[..5].to_string() } else { String::new() };
        }
    }
    String::new()
}

/// Os locales da data, na ordem de tentar: o efetivo (o `locale` da config, LC_ALL, LC_TIME ou LANG) e, se
/// ele não estiver gerado, o da língua dos textos (`interface`, como "es_ES"). Só nomes xx_YY, sem repetir.
/// O C escolhido (LC_TIME=C.UTF-8 para a data ISO, LC_ALL=POSIX) fica no C: vazio; sem nada definido, a língua
/// dos textos.
pub fn time_locales(config: &Config, env: &HashMap<String, String>, interface: &str) -> Vec<String> {
    let mut out = Vec::new();
    let first = effective_locale(config, env);
    if !first.is_empty() {
        out.push(first);
    } else if ["LC_ALL", "LC_TIME", "LANG"].iter().any(|name| env.get(*name).is_some_and(|v| !v.is_empty())) {
        return out;
    }
    let b = interface.as_bytes();
    if b.len() >= 5 && b[..2].iter().all(u8::is_ascii_lowercase) && b[2] == b'_' && b[3..5].iter().all(u8::is_ascii_uppercase) {
        let interface = interface[..5].to_string();
        if !out.contains(&interface) {
            out.push(interface);
        }
    }
    out
}

/// O país dos feriados e se ele veio da config: (país, explícito). Sem o holidays na config, o país do
/// locale ("BR" em pt_BR); "none" desliga. C, POSIX ou nada: nenhum. O `holidays_country` do
/// desktop_config.py.
pub fn holidays_country(config: &Config, env: &HashMap<String, String>) -> (String, bool) {
    match config.holidays.as_str() {
        "none" => (String::new(), true),
        "" => (effective_locale(config, env).split_once('_').map(|(_, c)| c.to_string()).unwrap_or_default(), false),
        country => (country.to_string(), true),
    }
}

/// A parte do idioma: "pt" em "pt_BR".
pub fn language(config: &Config, env: &HashMap<String, String>) -> String {
    effective_locale(config, env).split('_').next().unwrap_or("").to_string()
}

/// As línguas dos textos, em ordem: a do config ou, sem ela, a do ambiente (LANGUAGE, LC_ALL,
/// LC_MESSAGES, LANG). C, POSIX ou nada: lista vazia, o inglês do código.
pub fn message_languages(config: &Config, env: &HashMap<String, String>) -> Vec<String> {
    if !config.locale.is_empty() {
        return vec![config.locale.clone()];
    }
    let get = |name: &str| env.get(name).filter(|v| !v.is_empty());
    if let Some(value) = get("LANGUAGE") {
        return value.split(':').filter(|n| !n.is_empty()).map(str::to_string).collect();
    }
    for name in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Some(value) = get(name) {
            let value = value.split('.').next().unwrap_or("").split('@').next().unwrap_or("");
            return if value == "C" || value == "POSIX" { vec![] } else { vec![value.to_string()] };
        }
    }
    vec![]
}

/// "#ff8000" -> [255, 128, 0]
pub fn channels(color: &str) -> [u8; 3] {
    let at = |i: usize| u8::from_str_radix(&color[i..i + 2], 16).unwrap_or(0);
    [at(1), at(3), at(5)]
}

/// A cor com uma parte (de 0 a 1) da outra.
pub fn mix(color: &str, other: &str, amount: f64) -> String {
    let (a, b) = (channels(color), channels(other));
    let mut out = String::from("#");
    for i in 0..3 {
        let value = round_half_even(a[i] as f64 + (b[i] as f64 - a[i] as f64) * amount);
        out.push_str(&format!("{value:02x}"));
    }
    out
}

/// O round do Python: o meio vai para o par.
fn round_half_even(value: f64) -> i64 {
    let floor = value.floor();
    let diff = value - floor;
    let base = floor as i64;
    if diff > 0.5 || (diff == 0.5 && base % 2 != 0) {
        base + 1
    } else {
        base
    }
}

/// Os canais sem a curva do sRGB, de 0 a 1: a base do contraste e do Lab.
pub fn linear_rgb(color: &str) -> [f64; 3] {
    channels(color).map(|c| {
        let v = c as f64 / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    })
}

/// Contraste do WCAG com o branco, de 1 a 21.
pub fn contrast_with_white(color: &str) -> f64 {
    let [r, g, b] = linear_rgb(color);
    1.05 / (0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05)
}

/// Os tons do destaque. O padrão usa os tons do tema Mint-Y; as outras cores, tons calculados.
pub fn palette(config: &Config) -> Palette {
    let accent = config.accent.clone();
    let image_switch = theme_draws_switch_image(&config.gtk_theme);
    if accent == DEFAULT_ACCENT {
        return Palette {
            accent,
            hover: "#22b3c0".into(),
            bright: "#29d0df".into(),
            soft: "#e0f4f6".into(),
            on_accent: "#ffffff".into(),
            image_switch,
            look: config.look(),
        };
    }
    let on_accent = if contrast_with_white(&accent) >= MIN_WHITE_CONTRAST { "#ffffff" } else { "#000000" };
    Palette {
        hover: mix(&accent, on_accent, 0.12),
        bright: mix(&accent, "#ffffff", 0.25),
        soft: mix(&accent, on_accent, 0.85),
        on_accent: on_accent.into(),
        accent,
        image_switch,
        look: config.look(),
    }
}

/// As cores com nome do CSS do GTK.
pub fn css_colors(colors: &Palette) -> String {
    format!(
        "@define-color accent {};\n@define-color accent_hover {};\n@define-color accent_soft {};\n\
         @define-color on_accent {};\n@define-color busy_sub #e0f4f6;\n",
        colors.accent, colors.hover, colors.soft, colors.on_accent
    )
}

/// O destaque como texto num painel, num cartão e com o mouse em cima: o próprio destaque, clareado com o
/// component_opacity. O accent_hover_text é o dos links com o mouse em cima.
fn accent_text_css(colors: &Palette) -> String {
    let text = |color: &str, over: f64| colors.look.colored_text(color, over);
    format!(
        "@define-color accent_text {};\n@define-color accent_text_card {};\n\
         @define-color accent_text_hover {};\n@define-color accent_hover_text {};\n",
        text(&colors.accent, tokens::PANEL),
        text(&colors.accent, tokens::CARD),
        text(&colors.accent, tokens::HOVER),
        text(&colors.hover, tokens::PANEL)
    )
}

/// As variáveis e as cores com nome do destaque do GTK 4 (as que o libadwaita e o adw-gtk3 leem): o mesmo texto do
/// gtk-4.0/gtk.css do app Tema.
pub fn gtk4_accent_css(colors: &Palette) -> String {
    format!(
        ":root {{\n  --accent-bg-color: {a};\n  --accent-fg-color: {f};\n}}\n\
         @define-color accent_bg_color {a};\n@define-color accent_fg_color {f};\n",
        a = colors.accent,
        f = colors.on_accent
    )
}

/// O destaque nos widgets do GTK 4 que o tema pinta de azul. O tema Default do GTK (o do Debian 13, sem libadwaita)
/// não lê nem as variáveis nem as cores com nome do gtk4_accent_css: tem o #3584e4 escrito em cada regra. Na
/// prioridade APPLICATION, estas vencem as do tema (qualquer tema, seja qual for a especificidade), e um gtk.css do
/// usuário (USER) vence estas. Por isso os ligados levam :not(:disabled) (o tema pinta o desligado), e o levelbar fica
/// de fora (o low e o full têm as cores do tema; a bateria e o sistema pintam os seus). Os seletores são os do tema do
/// GTK 4.18, uma regra por linha; o contorno do suggested-action fica claro. O :backdrop (janela sem foco) fica no
/// destaque, sem o cinza do tema. O radio leva o raio de círculo: temas como o Mint-Y o desenham numa imagem sem raio,
/// e o fundo do destaque fazia uma caixa de cantos retos atrás dela. O switch fica no SWITCH_CSS.
pub const WIDGET_CSS: &str = "\
button.suggested-action:not(:disabled) { background-image: none; background-color: @accent; border-color: @accent; color: @on_accent; }
button.suggested-action:hover:not(:disabled) { background-image: none; background-color: @accent_hover; border-color: @accent_hover; }
button.suggested-action:active:not(:disabled), button.suggested-action:checked:not(:disabled) { background-image: none; background-color: @accent_hover; border-color: @accent_hover; }
button.suggested-action.flat:not(:disabled) { background-color: transparent; border-color: transparent; color: @accent; }
check:checked:not(:disabled), radio:checked:not(:disabled), check:indeterminate:not(:disabled), radio:indeterminate:not(:disabled) { background-image: none; background-color: @accent; border-color: @accent; color: @on_accent; }
radio:checked:not(:disabled), radio:indeterminate:not(:disabled) { border-radius: 100%; }
scale > trough > highlight, progressbar > trough > progress { background-image: none; background-color: @accent; border-color: @accent; }
calendar > grid > label.day-number:selected { background-color: @accent; color: @on_accent; }
row:selected, .view:selected, gridview > child:selected, flowbox > flowboxchild:selected { background-color: @accent; color: @on_accent; }
entry:focus-within, spinbutton:focus-within { outline-color: alpha(@accent, 0.5); }
*:focus-visible { outline-color: alpha(@accent, 0.5); }
button.suggested-action:focus-visible { outline-color: alpha(@on_accent, 0.8); }
text > selection:focus-within, label > selection:focus-within { background-color: alpha(@accent, 0.3); }
";

/// O switch ligado no destaque, fora dos temas que o desenham numa imagem (Palette::image_switch): nesses, como o Mint-Y
/// (um PNG de 52×24 com a pílula, o botão e o ✓, sem raio), o fundo do destaque pintava o retângulo inteiro do switch,
/// uma caixa de cantos retos atrás da imagem, e o destaque não chega à imagem de qualquer jeito.
pub const SWITCH_CSS: &str = "\
switch:checked:not(:disabled) { background-color: @accent; border-color: @accent; color: @on_accent; }
switch:checked:not(:disabled) > slider { border-color: @accent; }
";

/// Se o gtk-4.0/gtk.css de um tema desenha o switch numa imagem: uma regra de `switch` (ou `switch:…`) com um `url(`.
/// Um seletor com um ancestral (`* switch`, `.x switch`) fica de fora: nenhum tema conhecido o usa para a imagem.
pub fn css_draws_switch_image(css: &str) -> bool {
    css.split('}').filter_map(|chunk| chunk.rsplit_once('{')).any(|(selectors, body)| {
        body.contains("url(")
            && selectors.split(',').map(str::trim).any(|s| s == "switch" || s.starts_with("switch:"))
    })
}

/// As pastas de temas do GTK, na ordem em que ele procura (o _gtk_css_find_theme): $XDG_DATA_HOME/themes, ~/.themes e
/// as de $XDG_DATA_DIRS.
pub fn gtk_theme_dirs() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home.join(".local/share"));
    let data_dirs = std::env::var("XDG_DATA_DIRS").ok().filter(|v| !v.is_empty()).unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let mut dirs = vec![data_home.join("themes"), home.join(".themes")];
    dirs.extend(data_dirs.split(':').filter(|d| d.starts_with('/')).map(|d| Path::new(d).join("themes")));
    dirs
}

/// Se o tema do GTK 4 com esse nome desenha o switch numa imagem: o primeiro gtk-4.0/gtk.css dele nas gtk_theme_dirs.
pub fn theme_draws_switch_image_in(theme: &str, dirs: &[PathBuf]) -> bool {
    if !is_name(theme, true) {
        return false;
    }
    dirs.iter()
        .find_map(|dir| std::fs::read_to_string(dir.join(theme).join("gtk-4.0/gtk.css")).ok())
        .is_some_and(|css| css_draws_switch_image(&css))
}

/// O theme_draws_switch_image_in nas gtk_theme_dirs, lembrado por nome: o palette() roda a cada desenho da prévia do
/// app Tema, e o gtk.css de um tema tem uns 130 KB
fn theme_draws_switch_image(theme: &str) -> bool {
    static SEEN: std::sync::Mutex<Vec<(String, bool)>> = std::sync::Mutex::new(Vec::new());
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, image)) = seen.iter().find(|(name, _)| name == theme) {
        return *image;
    }
    let image = theme_draws_switch_image_in(theme, &gtk_theme_dirs());
    seen.push((theme.to_string(), image));
    image
}

/// A classe dos campos de busca (o swaydesk_ui::search_entry): todos com o SEARCH_CSS.
pub const SEARCH_CLASS: &str = "swaydesk-search";
/// Com ela também, o fundo escuro do campo do rofi (nos popups escuros); sem ela, o fundo do tema GTK.
pub const SEARCH_DARK_CLASS: &str = "search-dark";
/// Os tamanhos menores (o swaydesk_ui::SearchSize): sem nenhuma das duas, o da grade (um pouco menor que o do rofi).
/// search-regular: a altura de um campo do GTK (os apps em janela); search-compact: a de uma linha de popup.
pub const SEARCH_REGULAR_CLASS: &str = "search-regular";
pub const SEARCH_COMPACT_CLASS: &str = "search-compact";

/// Os campos de busca com o visual do rofi (templates/rofi.rasi): cantos de 8 px, a lupa na cor de destaque, a borda
/// no destaque com o foco (o rofi está sempre focado) e o texto de exemplo em #8a8a8f. A regra base é o tamanho da
/// grade (SearchSize::Large), um pouco menor que o do rofi (50 px, 15 pt): 40 px de altura com a borda de 1 px, 12 px
/// dos lados, o texto em 13 pt e a lupa de 16 px; os outros tamanhos têm as suas regras, depois. No GTK 4, a lupa é
/// a primeira imagem do entry e a de limpar, a última. O search-regular repete os 16 px da lupa de propósito: um
/// campo de janela não cresce se a grade crescer. Fora do css_colors, que também é o waybar/accent.css, só com
/// @define-color.
pub const SEARCH_CSS: &str = "\
entry.swaydesk-search { min-height: 38px; padding: 0 12px; border-radius: $r-control; border: 1px solid alpha(currentColor, 0.15); \
box-shadow: none; outline: none; font-size: 13pt; }
entry.swaydesk-search:focus-within { border-color: @accent; box-shadow: none; outline: none; }
entry.swaydesk-search > image:first-child { color: @accent; opacity: 1; -gtk-icon-size: 16px; margin-right: 4px; }
entry.swaydesk-search > image:last-child:not(:first-child) { color: #8a8a8f; -gtk-icon-size: 16px; }
entry.swaydesk-search > text > placeholder { color: #8a8a8f; }
entry.swaydesk-search.search-dark { background: $bg-card; color: $fg-field; caret-color: $fg-field; border-color: $line; }
entry.swaydesk-search.search-dark:focus-within { border-color: @accent; }
entry.swaydesk-search.search-dark > image:first-child { color: @accent_text_card; }
entry.swaydesk-search.search-dark > image:last-child:not(:first-child) { color: $dim-card; }
entry.swaydesk-search.search-dark > text > placeholder { color: $dim-card; }
entry.swaydesk-search text selection { background-color: @accent; color: @on_accent; }
entry.swaydesk-search.search-regular { min-height: 34px; padding: 0 12px; border-radius: $window-control; font-size: inherit; }
entry.swaydesk-search.search-regular > image:first-child { -gtk-icon-size: 16px; }
entry.swaydesk-search.search-compact { min-height: 32px; padding: 0 10px; border-radius: $r-item; font-size: inherit; }
entry.swaydesk-search.search-compact > image:first-child { -gtk-icon-size: 14px; margin-right: 2px; }
entry.swaydesk-search.search-compact > image:last-child:not(:first-child) { -gtk-icon-size: 14px; }
";

/// Os campos com texto de exemplo nos componentes escuros: o tema do GTK não decide como ele aparece. O Adwaita, o do
/// Misto com um tema claro na sessão, o apaga pela metade e o afasta 6 px da lupa. No Claro, fica como o tema faz.
const DARK_FIELD_CSS: &str = "\
entry.swaydesk-search.search-dark { border-spacing: 0; }
entry.swaydesk-search.search-dark > text > placeholder { opacity: 1; }
entry.lock-password > text > placeholder { color: $dim-card; opacity: 1; }
entry.field > text > placeholder { color: $dim-card; opacity: 1; }
";

/// As cores com nome, as do GTK 4, os widgets e os campos de busca: o CSS do destaque dos apps do Swaydesk.
pub fn accent_css(colors: &Palette) -> String {
    let switch = if colors.image_switch { "" } else { SWITCH_CSS };
    let fields = if colors.look.light() { "" } else { DARK_FIELD_CSS };
    let css = format!(
        "{}{}{}{switch}{WIDGET_CSS}{fields}{SEARCH_CSS}",
        css_colors(colors),
        accent_text_css(colors),
        gtk4_accent_css(colors)
    );
    tokens::expand_for(&css, colors.look)
}

/// As famílias, em ordem: a do texto, a do sistema, a dos ícones e a genérica.
pub fn font_families(system: Option<&str>) -> Vec<String> {
    let mut families: Vec<String> = Vec::new();
    for family in [Some(TEXT_FONT), system, Some(ICON_FONT), Some("sans-serif")].into_iter().flatten() {
        if !family.is_empty() && !families.iter().any(|f| f == family) {
            families.push(family.to_string());
        }
    }
    families
}

/// A regra que dá as fontes a tudo. Vem antes do resto.
pub fn font_css(system: Option<&str>) -> String {
    let names: Vec<String> = font_families(system)
        .into_iter()
        .map(|name| if name == "sans-serif" { name } else { format!("\"{name}\"") })
        .collect();
    format!("* {{ font-family: {}; }}\n", names.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_half_written_config_is_not_readable() {
        let dir = std::env::temp_dir().join(format!("swaydesk-config-readable-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("config.toml");
        assert!(file_is_readable(&file), "no file: the defaults apply");
        std::fs::write(&file, "accent = \"#ff8800\"\n").unwrap();
        assert!(file_is_readable(&file));
        std::fs::write(&file, "accent = \"#ff88").unwrap();
        assert!(!file_is_readable(&file), "cut in the middle of a value");
        std::fs::write(&file, "accent = \n").unwrap();
        assert!(!file_is_readable(&file));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_accent_css_styles_the_search_fields() {
        // O fundo de sempre, qualquer que seja o tema instalado na máquina do teste
        let colors = Palette { look: Look::default(), ..palette(&Config::default()) };
        let css = accent_css(&colors);
        assert!(css.starts_with(&css_colors(&colors)));
        assert!(css.ends_with(&crate::tokens::expand(SEARCH_CSS)));
        assert!(SEARCH_CSS.contains(&format!("entry.{SEARCH_CLASS} > image:first-child {{ color: @accent;")));
        assert!(SEARCH_CSS.contains(&format!("entry.{SEARCH_CLASS}.{SEARCH_DARK_CLASS} {{ background: $bg-card;")));
        // O destaque como texto: o próprio, e mais claro com o component_opacity
        assert!(css.contains("@define-color accent_text #199ca8;"));
        let colors80 = Palette { look: Look { opacity: Some(80), ..Look::default() }, ..colors.clone() };
        assert!(!accent_css(&colors80).contains("@define-color accent_text #199ca8;"));
        assert!(accent_css(&colors80).contains("@define-color accent #199ca8;"));
        // O waybar/accent.css continua só com as cores
        assert!(!css_colors(&colors).contains("entry"));
    }

    #[test]
    fn terminal_is_the_configs_then_kitty_then_the_first_installed() {
        let mut config = Config::default();
        assert_eq!(terminal(&config, |_| true), "kitty");
        assert_eq!(terminal(&config, |n| n == "konsole" || n == "foot"), "foot");
        assert_eq!(terminal(&config, |_| false), "kitty");
        config.terminal = "wezterm".into();
        assert_eq!(terminal(&config, |_| false), "wezterm");
        assert_eq!(TERMINALS.iter().find(|(n, _)| *n == "kgx").map(|(_, d)| *d), Some("org.gnome.Console"));
    }

    #[test]
    fn terminal_key_takes_only_a_command_name() {
        let (config, warnings) = parse_config("terminal = \"foot\"\n");
        assert_eq!((config.terminal.as_str(), warnings.len()), ("foot", 0));
        for bad in ["kitty; rm -rf", "/usr/bin/kitty", "a b"] {
            let (config, warnings) = parse_config(&format!("terminal = \"{bad}\"\n"));
            assert_eq!((config.terminal.as_str(), warnings.len()), ("", 1), "{bad}");
        }
    }

    #[test]
    fn the_dark_fields_show_the_placeholder_the_same_with_any_theme() {
        // O Adwaita (o do Misto) apaga o texto de exemplo e o afasta da lupa; um tema como o Mint-Y escuro não
        let at = |look| accent_css(&Palette { look, ..palette(&Config::default()) });
        let dark = at(Look::default());
        assert!(dark.contains("entry.swaydesk-search.search-dark { border-spacing: 0; }"));
        assert!(dark.contains("entry.field > text > placeholder { color: #8a8a8f; opacity: 1; }"));
        // No Claro, nada muda
        assert!(!at(Look { base: [246, 245, 244], ..Look::default() }).contains("border-spacing: 0; }"));
    }

    #[test]
    fn the_accent_css_has_no_marker_left() {
        // Lido pelo app Tema, que não passa pelo tokens::expand
        assert!(!accent_css(&palette(&Config::default())).contains('$'));
    }

    #[test]
    fn the_accent_css_gives_the_gtk4_widgets_the_accent() {
        let colors = Palette { accent: "#e01b24".into(), on_accent: "#ffffff".into(), ..palette(&Config::default()) };
        let gtk = gtk4_accent_css(&colors);
        assert_eq!(
            gtk,
            ":root {\n  --accent-bg-color: #e01b24;\n  --accent-fg-color: #ffffff;\n}\n\
             @define-color accent_bg_color #e01b24;\n@define-color accent_fg_color #ffffff;\n"
        );
        assert!(accent_css(&colors).contains(&gtk), "every app with the shared CSS gets it");
    }

    #[test]
    fn the_accent_css_colors_the_stock_gtk4_widgets() {
        // Os temas do GTK 4 sem libadwaita (o Default do GTK 4.18) não leem o --accent-bg-color: só regras
        // explícitas pintam os widgets. Uma regra por linha, com o destaque.
        let css = accent_css(&Palette { image_switch: false, look: Look::default(), ..palette(&Config::default()) });
        // Os ligados só sem o :disabled: na prioridade APPLICATION, a regra venceria a do tema para desligado
        for selector in [
            "switch:checked:not(:disabled)",
            "button.suggested-action:not(:disabled)",
            "button.suggested-action:hover:not(:disabled)",
            "check:checked:not(:disabled)",
            "radio:checked:not(:disabled)",
            "scale > trough > highlight",
            "progressbar > trough > progress",
            "calendar > grid > label.day-number:selected",
            "row:selected",
            "entry:focus-within",
            "text > selection:focus-within",
        ] {
            let rule = css
                .lines()
                .find(|line| line.split(" {").next().is_some_and(|head| head.split(", ").any(|s| s == selector)))
                .unwrap_or_else(|| panic!("no rule for {selector}"));
            assert!(rule.contains("@accent"), "{rule}");
        }
        // Antes da busca, que tem a sua borda no foco
        assert!(css.find(WIDGET_CSS).unwrap() < css.find(&crate::tokens::expand(SEARCH_CSS)).unwrap());
        // Nenhum fundo ou borda de ligado sem o :not(:disabled) (o contorno do foco não importa: desligado não tem
        // foco); nada no levelbar (low, high e full têm cores do tema, e os popups da
        // bateria e do sistema pintam os seus com seletores menos específicos)
        for line in SWITCH_CSS.lines().chain(WIDGET_CSS.lines()) {
            let head = line.split(" {").next().unwrap_or_default();
            for s in head.split(", ").filter(|_| line.contains("border-color")) {
                if s.starts_with("switch:checked") || s.starts_with("button.suggested-action") || s.starts_with("check:") || s.starts_with("radio:") {
                    assert!(s.ends_with(":not(:disabled)") || s.contains(":not(:disabled) "), "{s}");
                }
            }
            assert!(!line.contains("levelbar"), "{line}");
        }
    }

    #[test]
    fn a_theme_that_draws_the_switch_in_an_image_keeps_it_without_the_accent_box() {
        // O Mint-Y desenha o switch num PNG (a pílula, o botão e o ✓), sem raio: o fundo do destaque pintava o
        // retângulo inteiro atrás dela. Com esse tema, o accent_css fica sem o SWITCH_CSS; com os outros, igual
        let mint_y = "switch {\n  font-size: 1px;\n  min-width: 52px; }\n\nswitch {\n  background-image: \
                      -gtk-scaled(url(\"assets/switch-dark.png\"), url(\"assets/switch-dark@2.png\")); }\n\
                      headerbar switch:checked,\n.primary-toolbar switch:checked {\n  background-image: none; }\n";
        assert!(css_draws_switch_image(mint_y));
        let mint_x = "switch { border-radius: 3px; background-image: linear-gradient(to bottom, #fff, #eee); }\n\
                      check { -gtk-icon-source: url(\"assets/check.png\"); }\nstackswitcher { background: url(\"a.png\"); }\n";
        assert!(!css_draws_switch_image(mint_x), "an image on another widget doesn't count");
        assert!(css_draws_switch_image("headerbar switch, switch:checked { background-image: url('on.png'); }"));
        assert!(!css_draws_switch_image(""));

        let base = std::env::temp_dir().join(format!("swaydesk-image-switch-{}", std::process::id()));
        let (home, usr) = (base.join("home/.local/share/themes"), base.join("usr/share/themes"));
        for (dir, name, css) in [(&home, "Mint-Y-Dark-Orange", mint_y), (&usr, "Mint-X", mint_x), (&usr, "Mint-Y-Dark-Orange", "")] {
            std::fs::create_dir_all(dir.join(name).join("gtk-4.0")).unwrap();
            std::fs::write(dir.join(name).join("gtk-4.0/gtk.css"), css).unwrap();
        }
        let dirs = [home.clone(), usr.clone()];
        // O primeiro achado vale, como no GTK: o da pasta do usuário
        assert!(theme_draws_switch_image_in("Mint-Y-Dark-Orange", &dirs));
        assert!(!theme_draws_switch_image_in("Mint-X", &dirs));
        assert!(!theme_draws_switch_image_in("Missing", &dirs));
        assert!(!theme_draws_switch_image_in("../home/.local/share/themes/Mint-Y-Dark-Orange", &[usr.clone()]));
        std::fs::remove_dir_all(&base).unwrap();

        // Sem olhar as pastas de temas da máquina: o image_switch dito aqui
        let colors = Palette { image_switch: false, ..palette(&Config::default()) };
        assert!(accent_css(&colors).contains(SWITCH_CSS));
        let css = accent_css(&Palette { image_switch: true, ..colors });
        assert!(!css.contains("switch:checked"), "{css}");
        assert!(css.contains("radio:checked:not(:disabled)"));
    }

    #[test]
    fn the_accent_radio_is_a_circle_and_the_check_keeps_the_themes_radius() {
        // O radio do Mint-Y também é uma imagem sem raio: o fundo do destaque fica num círculo, como o radio de
        // todo tema. O check fica com o raio do tema (cada um tem o seu)
        let rules = |selector: &str| {
            WIDGET_CSS
                .lines()
                .filter(|line| line.split(" {").next().is_some_and(|head| head.split(", ").any(|s| s == selector)))
                .collect::<String>()
        };
        for selector in ["radio:checked:not(:disabled)", "radio:indeterminate:not(:disabled)"] {
            assert!(rules(selector).contains("border-radius: 100%;"), "{selector}");
            assert!(rules(selector).contains("@accent"), "{selector}");
        }
        let check = rules("check:checked:not(:disabled)");
        assert!(check.contains("@accent") && !check.contains("border-radius"));
    }

    #[test]
    fn file_manager_is_the_configs_then_the_first_installed_then_thunar() {
        let mut config = Config::default();
        assert_eq!(file_manager(&config, |n| n == "nautilus" || n == "dolphin"), "nautilus");
        assert_eq!(file_manager(&config, |_| false), "thunar");
        config.file_manager = "pcmanfm".into();
        assert_eq!(file_manager(&config, |_| false), "pcmanfm");
    }

    /// Os mesmos casos do EnabledTests do tests/test_desktop_config.py (a paridade Rust = Python).
    const ENABLED_TOML: &str = "accent = \"#199ca8\"\n[enabled]\ndock = false\napp_grid = true\nosd = \"no\"\nfoo = true\n\
                                [enabled.bar]\nweather = false\nxyz = false\nclock = 1\n";

    #[test]
    fn enabled_reads_false_and_keeps_the_rest_on() {
        let (config, mut warnings) = parse_config(ENABLED_TOML);
        assert_eq!(config.disabled.iter().map(String::as_str).collect::<Vec<_>>(), ["bar.weather", "dock"]);
        // A tabela do toml vem em ordem alfabética, e a do Python na do arquivo: compara sem a ordem
        warnings.sort();
        assert_eq!(
            warnings,
            [
                "config: invalid value in enabled.bar.clock (use true or false)",
                "config: invalid value in enabled.osd (use true or false)",
                "config: unknown option: enabled.bar.xyz",
                "config: unknown option: enabled.foo",
            ]
        );
        assert!(!config.enabled("dock") && !config.enabled("bar.weather"));
        assert!(config.enabled("app_grid") && config.enabled("osd") && config.enabled("bar.clock"));
        assert!(config.enabled("no-such-thing"), "um nome desconhecido conta como ligado");
        assert_eq!(config.accent, "#199ca8", "o [enabled] não atrapalha as outras chaves");
    }

    #[test]
    fn enabled_absent_or_not_a_table_is_all_on() {
        assert!(parse_config("accent = \"#199ca8\"\n").0.disabled.is_empty());
        let (config, warnings) = parse_config("enabled = false\n");
        assert!(config.disabled.is_empty());
        assert_eq!(warnings, ["config: invalid value in enabled"]);
    }

    #[test]
    fn a_default_off_key_needs_a_true() {
        assert!(!Config::default().enabled("input_method") && !Config::default().enabled("external_gpu"));
        assert!(parse_config("[enabled]\nexternal_gpu = true\n").0.enabled("external_gpu"));
        let (config, warnings) = parse_config("[enabled]\ninput_method = true\ndock = true\n");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(config.enabled("input_method") && config.enabled("dock"));
        assert!(!parse_config("[enabled]\ninput_method = false\n").0.enabled("input_method"));
        // Um valor ruim fica com o padrão, que aqui é desligado
        assert!(!parse_config("[enabled]\ninput_method = \"yes\"\n").0.enabled("input_method"));
    }

    #[test]
    fn the_system_layer_only_fills_the_keys_the_user_left_out() {
        let system = parse_config("[enabled]\ninput_method = true\nbing_wallpaper = false\n").0;
        let merged = Config::default().with_system(&system);
        assert!(merged.enabled("input_method") && !merged.enabled("bing_wallpaper") && merged.enabled("dock"));
        // A chave do usuário vence, nos dois sentidos
        let user = parse_config("[enabled]\ninput_method = false\nbing_wallpaper = true\n").0;
        let merged = user.with_system(&system);
        assert!(!merged.enabled("input_method") && merged.enabled("bing_wallpaper"));
    }

    #[test]
    fn the_system_layer_only_fills_the_bar_modules_the_user_left_out() {
        let system = parse_config("[enabled.bar]\nweather = false\nmedia = true\n").0;
        let merged = Config::default().with_system(&system);
        assert!(!merged.enabled("bar.weather") && merged.enabled("bar.media") && merged.enabled("bar.clock"));
        // A chave do usuário vence, nos dois sentidos, como no [enabled]
        let user = parse_config("[enabled.bar]\nweather = true\nmedia = false\n").0;
        let merged = user.with_system(&system);
        assert!(merged.enabled("bar.weather"), "the user's true beats the system's false");
        assert!(!merged.enabled("bar.media"), "the user's false beats the system's true");
        // Um valor que não é bool não conta: fica o do sistema
        let user = parse_config("[enabled.bar]\nweather = \"yes\"\n").0;
        assert!(!user.with_system(&system).enabled("bar.weather"));
    }

    /// Os mesmos casos do ThemeAppsTests do tests/test_desktop_config.py.
    const THEME_APPS_TOML: &str = "[enabled.theme_apps]\nkitty = true\nfoot = false\nzed = true\nbtop = 1\n";

    #[test]
    fn theme_apps_stay_off_unless_set_true() {
        // Os apps de fora que o Tema pinta vêm desligados, também numa atualização: só um true liga
        assert!(THEME_APPS.iter().all(|app| !Config::default().theme_app(app)));
        let (config, mut warnings) = parse_config(THEME_APPS_TOML);
        warnings.sort();
        assert_eq!(
            warnings,
            ["config: invalid value in enabled.theme_apps.btop (use true or false)", "config: unknown option: enabled.theme_apps.zed"]
        );
        let on: Vec<&str> = THEME_APPS.iter().copied().filter(|app| config.theme_app(app)).collect();
        assert_eq!(on, ["kitty"]);
        assert!(!config.theme_app("zed"), "um app que o Tema não conhece nunca está ligado");
        assert!(THEME_APPS.iter().all(|app| DEFAULT_OFF.contains(&format!("theme_apps.{app}").as_str())));
        assert!(known_component("theme_apps.wezterm") && !known_component("theme_apps.zed"));
    }

    #[test]
    fn the_system_layer_can_turn_a_theme_app_on() {
        let system = parse_config("[enabled.theme_apps]\nkitty = true\nfoot = true\n").0;
        let merged = Config::default().with_system(&system);
        assert!(merged.theme_app("kitty") && merged.theme_app("foot") && !merged.theme_app("btop"));
        // A chave do usuário vence a do sistema
        let user = parse_config("[enabled.theme_apps]\nkitty = false\n").0;
        assert!(!user.with_system(&system).theme_app("kitty"));
    }

    #[test]
    fn the_system_file_gives_only_its_enabled_table() {
        let dir = std::env::temp_dir().join(format!("swaydesk-system-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("config.toml");
        std::fs::write(&file, "accent = \"#ff0000\"\n[enabled]\ninput_method = true\n").unwrap();
        let (system, warnings) = load_system(&file);
        assert!(system.enabled("input_method"));
        assert_eq!(system.accent, DEFAULT_ACCENT, "only [enabled] comes from the system file");
        assert_eq!(warnings, [format!("config: {}: only [enabled] is read, not accent", file.display())]);
        let (empty, warnings) = load_system(&dir.join("missing.toml"));
        assert!(warnings.is_empty() && !empty.enabled("input_method") && empty.enabled("dock"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn known_components() {
        assert!(known_component("dock") && known_component("bar.recording"));
        assert!(!known_component("bar.dock") && !known_component("weather") && !known_component("bar."));
    }

    fn env(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn accent_auto_without_the_key_is_off_without_a_wallpaper_and_a_set_value_always_wins() {
        let inferred = parse_config("").0;
        assert!(!inferred.accent_auto_set);
        assert!(inferred.accent_auto_for(true) && !inferred.accent_auto_for(false));
        let (on, off) = (parse_config("accent_auto = true\n").0, parse_config("accent_auto = false\n").0);
        assert!(on.accent_auto_set && off.accent_auto_set);
        assert!(on.accent_auto_for(true) && on.accent_auto_for(false));
        assert!(!off.accent_auto_for(true) && !off.accent_auto_for(false));
        // Uma cor própria sem a chave: desligado, com papel ou sem
        let own = parse_config("accent = \"#e25252\"\n").0;
        assert!(!own.accent_auto_for(true) && !own.accent_auto_for(false));
        // Um valor inválido não conta como escolha: é o padrão, como sem a chave
        let bad = parse_config("accent_auto = \"yes\"\n").0;
        assert!(!bad.accent_auto_set && !bad.accent_auto_for(false));
        assert!(!Config::default().accent_auto_set);
    }

    #[test]
    fn accent_auto_is_a_bool() {
        // Sem a chave: ligado com o destaque padrão, desligado com outra cor (escolhida antes da chave existir)
        assert!(parse_config("").0.accent_auto && Config::default().accent_auto);
        assert!(parse_config("accent = \"#199CA8\"\n").0.accent_auto);
        assert!(!parse_config("accent = \"#e25252\"\n").0.accent_auto);
        let (config, warnings) = parse_config("accent_auto = true\naccent = \"#e25252\"\n");
        assert!(config.accent_auto && warnings.is_empty());
        assert_eq!(config.accent, "#e25252");
        assert!(!parse_config("accent_auto = false\n").0.accent_auto);
        // Inválido: avisa e vale a regra de sem a chave
        for (text, auto) in [("accent_auto = \"yes\"\n", true), ("accent_auto = 1\naccent = \"#e25252\"\n", false)] {
            let (config, warnings) = parse_config(text);
            assert_eq!(config.accent_auto, auto, "{text}");
            assert_eq!(warnings, ["config: invalid value in accent_auto (use true or false)"]);
        }
    }

    #[test]
    fn bad_values_warn_and_keep_the_defaults() {
        let (config, warnings) = parse_config("accent = \"#ABCDEF\"\nlocale = \"pt-BR\"\nnope = \"x\"\ngtk_theme = \"Mint-Y\"\n");
        assert_eq!(config.accent, "#abcdef");
        assert_eq!(config.locale, "");
        assert_eq!(warnings.len(), 2);
        assert_eq!(parse_config("accent = 3").1, vec!["config: invalid value in accent"]);
        assert_eq!(parse_config("[[").0, Config::default());
    }

    #[test]
    fn effects_like_python() {
        // Os mesmos casos do EffectsTests do tests/test_desktop_config.py
        assert_eq!(
            Config::default().effects,
            Effects { corner_radius: 10, blur: true, shadows: true, layer_blur: false, dim_inactive: 0, animation_duration_ms: 0 }
        );
        assert_eq!(parse_config("[effects]\n"), (Config::default(), vec![]));
        let (config, warnings) = parse_config("[effects]\nblur = false\ndim_inactive = 0.15\n");
        assert_eq!(config.effects, Effects { blur: false, dim_inactive: 15, ..Effects::default() });
        assert!(warnings.is_empty());
        assert_eq!(parse_config("[effects]\ndim_inactive = 1\n").0.effects.dim_inactive, 100);
        assert_eq!(parse_config("[effects]\nanimation_duration_ms = 250\n").0.effects.animation_duration_ms, 250);
        assert_eq!(parse_config("[effects]\nanimation_duration_ms = 5000\n").0.effects.animation_duration_ms, 5000);
        for (text, warning) in [
            ("corner_radius = 31", "effects.corner_radius"),
            ("corner_radius = -1", "effects.corner_radius"),
            ("corner_radius = 2.5", "effects.corner_radius"),
            ("corner_radius = true", "effects.corner_radius"),
            ("blur = \"yes\"", "effects.blur"),
            ("shadows = 1", "effects.shadows"),
            ("dim_inactive = 1.5", "effects.dim_inactive"),
            ("dim_inactive = 2", "effects.dim_inactive"),
            ("dim_inactive = true", "effects.dim_inactive"),
            ("animation_duration_ms = 5001", "effects.animation_duration_ms"),
            ("animation_duration_ms = -1", "effects.animation_duration_ms"),
            ("animation_duration_ms = 0.5", "effects.animation_duration_ms"),
            ("animation_duration_ms = true", "effects.animation_duration_ms"),
            ("wobble = true", "unknown option: effects.wobble"),
        ] {
            let (config, warnings) = parse_config(&format!("[effects]\n{text}\n"));
            assert_eq!(config, Config::default(), "{text}");
            assert_eq!(warnings.len(), 1, "{text}");
            assert!(warnings[0].contains(warning), "{text}: {}", warnings[0]);
        }
        assert_eq!(parse_config("effects = \"on\"\n"), (Config::default(), vec!["config: invalid value in effects (use an [effects] table)".to_string()]));
    }

    #[test]
    fn effective_locale_and_language_like_python() {
        let env = |pairs: &[(&str, &str)]| pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<HashMap<_, _>>();
        let mut config = Config::default();
        assert_eq!(effective_locale(&config, &env(&[("LANG", "pt_BR.UTF-8")])), "pt_BR");
        assert_eq!(effective_locale(&config, &env(&[("LC_TIME", "de_DE.UTF-8"), ("LANG", "pt_BR.UTF-8")])), "de_DE");
        assert_eq!(effective_locale(&config, &env(&[("LC_ALL", ""), ("LANG", "C.UTF-8")])), "");
        assert_eq!(language(&config, &env(&[("LANG", "es_ES.UTF-8")])), "es");
        config.locale = "fr_FR".into();
        assert_eq!(language(&config, &env(&[("LANG", "pt_BR.UTF-8")])), "fr");
        let (parsed, warnings) = parse_config("weather_location = \"São Paulo\"\n");
        assert_eq!((parsed.weather_location.as_str(), warnings.len()), ("São Paulo", 0));
    }

    #[test]
    fn the_date_follows_lc_time_then_the_interface_language() {
        let env = |pairs: &[(&str, &str)]| pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<HashMap<_, _>>();
        let mixed = env(&[("LANG", "es_ES.UTF-8"), ("LC_TIME", "pt_BR.UTF-8")]);
        // A data no LC_TIME; sem ele gerado, a da língua dos textos
        assert_eq!(time_locales(&Config::default(), &mixed, "es_ES"), ["pt_BR", "es_ES"]);
        assert_eq!(time_locales(&Config::default(), &env(&[("LC_ALL", "de_DE.UTF-8"), ("LC_TIME", "pt_BR.UTF-8")]), "es_ES"), ["de_DE", "es_ES"]);
        // O `locale` da config manda nos textos e na data
        let fr = Config { locale: "fr_FR".into(), ..Config::default() };
        assert_eq!(time_locales(&fr, &mixed, "fr_FR"), ["fr_FR"]);
        // Sem repetir; a língua só com o idioma ("es", do LANGUAGE) ou o C não entram
        assert_eq!(time_locales(&Config::default(), &env(&[("LANG", "es_ES.UTF-8")]), "es_ES.UTF-8"), ["es_ES"]);
        assert_eq!(time_locales(&Config::default(), &env(&[("LANG", "C.UTF-8")]), "es"), Vec::<String>::new());
        // O C escolhido para a data fica no C, sem ir para a língua dos textos
        let none = Vec::<String>::new();
        assert_eq!(time_locales(&Config::default(), &env(&[("LANG", "es_ES.UTF-8"), ("LC_TIME", "C.UTF-8")]), "es_ES"), none);
        assert_eq!(time_locales(&Config::default(), &env(&[("LANG", "es_ES.UTF-8"), ("LC_ALL", "POSIX")]), "es_ES"), none);
        assert_eq!(time_locales(&Config::default(), &env(&[]), "pt_BR"), ["pt_BR"]);
    }

    #[test]
    fn holidays_country_like_python() {
        let env = |pairs: &[(&str, &str)]| pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<HashMap<_, _>>();
        let pt = Config { locale: "pt_BR".into(), ..Config::default() };
        assert_eq!(holidays_country(&pt, &env(&[])), ("BR".to_string(), false));
        assert_eq!(holidays_country(&Config::default(), &env(&[("LANG", "en_US.UTF-8")])), ("US".to_string(), false));
        assert_eq!(holidays_country(&Config::default(), &env(&[("LANG", "C.UTF-8")])), (String::new(), false));
        let ar = Config { holidays: "AR".into(), ..pt.clone() };
        assert_eq!(holidays_country(&ar, &env(&[])), ("AR".to_string(), true));
        let none = Config { holidays: "none".into(), ..pt.clone() };
        assert_eq!(holidays_country(&none, &env(&[])), (String::new(), true));
        assert_eq!(parse_config("holidays = \"none\"").0.holidays, "none");
    }

    #[test]
    fn languages_follow_config_then_environment() {
        let pt = Config { locale: "pt_BR".into(), ..Config::default() };
        assert_eq!(message_languages(&pt, &env(&[("LANG", "en_US.UTF-8")])), ["pt_BR"]);
        let none = Config::default();
        assert_eq!(message_languages(&none, &env(&[("LANGUAGE", "fr:de"), ("LANG", "pt_BR")])), ["fr", "de"]);
        assert_eq!(message_languages(&none, &env(&[("LANG", "pt_BR.UTF-8@x")])), ["pt_BR"]);
        assert!(message_languages(&none, &env(&[("LC_ALL", "C.UTF-8")])).is_empty());
        assert!(message_languages(&none, &env(&[])).is_empty());
    }

    // Os valores conferidos com o desktop_config.py
    #[test]
    fn palette_matches_the_python_one() {
        let default = palette(&Config::default());
        assert_eq!(default.hover, "#22b3c0");
        let yellow = palette(&Config { accent: "#f5c211".into(), ..Config::default() });
        assert_eq!(
            (yellow.hover.as_str(), yellow.bright.as_str(), yellow.soft.as_str(), yellow.on_accent.as_str()),
            ("#d8ab0f", "#f8d14c", "#251d03", "#000000")
        );
        let blue = palette(&Config { accent: "#1a5fb4".into(), ..Config::default() });
        assert_eq!((blue.hover.as_str(), blue.on_accent.as_str()), ("#3572bd", "#ffffff"));
    }

    #[test]
    fn fonts_without_repeats() {
        assert_eq!(font_css(Some("Ubuntu")), "* { font-family: \"Noto Sans\", \"Ubuntu\", \"Symbols Nerd Font\", sans-serif; }\n");
        assert_eq!(font_families(Some("Noto Sans")), ["Noto Sans", "Symbols Nerd Font", "sans-serif"]);
    }

    #[test]
    fn theme_keys_like_python() {
        let (config, warnings) = parse_config(
            "gtk_theme = \"Mint-Y-Dark-Red\"\nicon_theme = \"Papirus\"\nfolder_color = \"teal\"\nfile_manager = \"nemo\"\ncomponents = \"python\"\n");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!((config.gtk_theme.as_str(), config.icon_theme.as_str(), config.folder_color.as_str()), ("Mint-Y-Dark-Red", "Papirus", "teal"));
        assert_eq!((config.file_manager.as_str(), config.components.as_str()), ("nemo", "python"));
        let (config, warnings) = parse_config(
            "gtk_theme = \"a/b\"\nfolder_color = \"roxo\"\ncomponents = \"go\"\nfile_manager = \"rm -rf\"\n");
        assert_eq!(warnings.len(), 4);
        assert_eq!(config, Config::default());
        assert_eq!(parse_config("gtk_theme = \"Mint-L Darker\"").0.gtk_theme, "Mint-L Darker");
    }

    #[test]
    fn holidays_like_python() {
        assert_eq!(parse_config("holidays = \"BR\"").0.holidays, "BR");
        let (config, warnings) = parse_config("holidays = \"br\"");
        assert_eq!((config.holidays.as_str(), warnings.len()), ("", 1));
        assert_eq!(parse_config("holidays = \"\"").1.len(), 0);
    }

    #[test]
    fn auto_tiling() {
        // Os mesmos casos do AutoTilingTests do tests/test_desktop_config.py
        assert_eq!(parse_config("").0.auto_tiling, "none");
        let (config, warnings) = parse_config("auto_tiling = \"spiral\"");
        assert_eq!((config.auto_tiling.as_str(), warnings.len()), ("spiral", 0));
        let (config, warnings) = parse_config("auto_tiling = \"main-stack\"");
        assert_eq!((config.auto_tiling.as_str(), warnings.len()), ("main-stack", 0));
        let (config, warnings) = parse_config("auto_tiling = \"grid\"");
        assert_eq!(config.auto_tiling, "none");
        assert_eq!(warnings, ["config: invalid auto_tiling: grid (use none, spiral or main-stack)"]);
        assert_eq!(parse_config("auto_tiling = true").1, ["config: invalid value in auto_tiling"]);
    }

    #[test]
    fn workspaces_per_monitor() {
        // Ligado sem dizer nada (decisão do usuário, 0.2.3)
        assert!(parse_config("").0.enabled("workspaces_per_monitor"));
        assert!(!parse_config("[enabled]\nworkspaces_per_monitor = false").0.enabled("workspaces_per_monitor"));
        let (config, warnings) = parse_config("primary_monitor = \"LG Electronics LG ULTRAWIDE 0x2\"");
        assert_eq!((config.primary_monitor.as_str(), warnings.len()), ("LG Electronics LG ULTRAWIDE 0x2", 0));
        assert_eq!(parse_config("primary_monitor = 1").1, ["config: invalid value in primary_monitor"]);
    }

    #[test]
    fn auto_tiling_workspaces() {
        assert_eq!(parse_config("").0.auto_tiling_workspaces, Vec::<u32>::new());
        let (config, warnings) = parse_config("auto_tiling_workspaces = [3, 1, 3]");
        assert_eq!((config.auto_tiling_workspaces, warnings.len()), (vec![1, 3], 0));
        assert_eq!(parse_config("auto_tiling_workspaces = []"), parse_config(""));
        for bad in ["auto_tiling_workspaces = \"1\"", "auto_tiling_workspaces = [1, \"2\"]", "auto_tiling_workspaces = [0]"] {
            let (config, warnings) = parse_config(bad);
            assert_eq!(config.auto_tiling_workspaces, Vec::<u32>::new(), "{bad}");
            assert_eq!(warnings, ["config: invalid auto_tiling_workspaces (use workspace numbers, like [1, 3])"], "{bad}");
        }
    }

    #[test]
    fn shortcuts_profile() {
        // Os mesmos casos do ShortcutsTests do tests/test_desktop_config.py
        assert_eq!(parse_config("").0.shortcuts, "swaydesk");
        let (config, warnings) = parse_config("shortcuts = \"niri\"");
        assert_eq!((config.shortcuts.as_str(), warnings.len()), ("niri", 0));
        let (config, warnings) = parse_config("shortcuts = \"emacs\"");
        assert_eq!(config.shortcuts, "swaydesk");
        assert_eq!(warnings, ["config: invalid shortcuts: emacs (use swaydesk, i3, sway, hyprland, niri or dwm)"]);
        assert_eq!(parse_config("shortcuts = 1").1, ["config: invalid value in shortcuts"]);
        assert!(shortcut_keys_file("../etc/passwd").is_none());
    }

    #[test]
    fn idle_times() {
        // Os mesmos casos do IdleTimesTests do Python: minutos inteiros de 0 (nunca) a 1440
        let config = parse_config("").0;
        assert_eq!((config.lock_after, config.screen_off_after, config.suspend_after), (10, 15, 30));
        for key in IDLE_KEYS {
            for value in [0, 1, 1440] {
                let (config, warnings) = parse_config(&format!("{key} = {value}"));
                assert_eq!((config.idle_minutes(key), warnings.len()), (Some(value), 0), "{key} = {value}");
            }
            for value in ["-1", "1441", "\"10\"", "10.5", "true"] {
                let (config, warnings) = parse_config(&format!("{key} = {value}"));
                assert_eq!(config.idle_minutes(key), Config::default().idle_minutes(key), "{key} = {value}");
                assert_eq!(warnings, [format!("config: invalid {key} (use 0 to 1440 minutes; 0 is never)")], "{value}");
            }
        }
        assert_eq!(Config::default().idle_minutes("cursor_size"), None);
    }

    #[test]
    fn cursor_theme_values_and_warnings() {
        // Os mesmos casos do test_cursor_theme_values_and_warnings (tests/test_desktop_config.py)
        assert_eq!(parse_config("").0.cursor_theme, "");
        for value in ["Adwaita", "breeze_cursors", "capitaine-cursors", ""] {
            let (config, warnings) = parse_config(&format!("cursor_theme = \"{value}\""));
            assert_eq!((config.cursor_theme.as_str(), warnings.len()), (value, 0), "{value}");
        }
        // O nome vai sem aspas na linha seat do Sway: nem espaço nem um nome só de pontos
        for value in ["../x", "Breeze Light", "..", "."] {
            let (config, warnings) = parse_config(&format!("cursor_theme = \"{value}\""));
            assert_eq!((config.cursor_theme.as_str(), warnings), ("", vec![format!("config: invalid theme name in cursor_theme: {value}")]), "{value}");
        }
        let (config, warnings) = parse_config("cursor_theme = 3");
        assert_eq!((config.cursor_theme.as_str(), warnings), ("", vec!["config: invalid value in cursor_theme".to_string()]));
    }

    #[test]
    fn cursor_size() {
        // Os mesmos casos do CursorSizeTests do Python
        assert_eq!(parse_config("").0.cursor_size, crate::cursor::CURSOR_SIZE);
        for value in [16, 32, 96] {
            let (config, warnings) = parse_config(&format!("cursor_size = {value}"));
            assert_eq!((config.cursor_size, warnings.len()), (value, 0));
        }
        for value in ["15", "97", "0", "-24", "\"32\"", "32.0", "true"] {
            let (config, warnings) = parse_config(&format!("cursor_size = {value}"));
            assert_eq!(config.cursor_size, crate::cursor::CURSOR_SIZE, "{value}");
            assert_eq!(warnings, ["config: invalid cursor_size (use 16 to 96)"], "{value}");
        }
    }

    #[test]
    fn corners() {
        // Os mesmos casos do test_corners do Python
        assert_eq!(parse_config("").0.corners, "round");
        for value in ["round", "square"] {
            let (config, warnings) = parse_config(&format!("corners = \"{value}\""));
            assert_eq!((config.corners.as_str(), warnings.len()), (value, 0));
            assert_eq!(palette(&config).look.square, value == "square");
        }
        let (config, warnings) = parse_config("corners = \"oval\"");
        assert_eq!(config.corners, "round");
        assert_eq!(warnings, ["config: invalid corners: oval (use round or square)"]);
        assert_eq!(parse_config("corners = 0").1, ["config: invalid value in corners"]);
    }

    #[test]
    fn light_components_is_off_without_the_key() {
        assert!(!parse_config("").0.light_components);
        for (value, expected) in [("true", true), ("false", false)] {
            let (config, warnings) = parse_config(&format!("light_components = {value}"));
            assert_eq!((config.light_components, warnings.len()), (expected, 0));
        }
        let (config, warnings) = parse_config("light_components = \"yes\"");
        assert!(!config.light_components);
        assert_eq!(warnings, ["config: invalid value in light_components (use true or false)"]);
    }

    #[test]
    fn component_opacity() {
        assert_eq!(parse_config("").0.component_opacity, None);
        for value in [80, 93, 100] {
            let (config, warnings) = parse_config(&format!("component_opacity = {value}"));
            assert_eq!((config.component_opacity, warnings.len()), (Some(value), 0));
            assert_eq!(config.look().opacity, Some(value));
        }
        for value in ["79", "101", "0.9", "\"90\"", "true"] {
            let (config, warnings) = parse_config(&format!("component_opacity = {value}"));
            assert_eq!(config.component_opacity, None, "{value}");
            assert_eq!(warnings, ["config: invalid component_opacity (use 80 to 100)"], "{value}");
        }
    }

    #[test]
    fn square_corners_reach_the_accent_css() {
        let css = |corners: &str| accent_css(&palette(&Config { corners: corners.into(), ..Config::default() }));
        assert!(css("round").contains("border-radius: 8px;"));
        // Só o campo de busca das janelas de app (o $window-control) fica redondo
        let square = css("square");
        let rounded: Vec<&str> = square.lines().filter(|line| line.contains("border-radius: 8px;")).collect();
        assert!(rounded.len() == 1 && rounded[0].starts_with("entry.swaydesk-search.search-regular "), "{rounded:?}");
        assert!(square.contains("border-radius: 0;"));
        assert!(css("square").contains("border-radius: 100%;"), "the radio stays round");
    }

    #[test]
    fn square_takes_only_the_default_corner_radius_to_zero() {
        // O config.toml modelo escreve o padrão (10): escrito ou não, o padrão segue o square; outro valor vence
        for (text, radius) in [
            ("corners = \"square\"", 0),
            ("corners = \"square\"\n[effects]\ncorner_radius = 10", 0),
            ("corners = \"square\"\n[effects]\ncorner_radius = 4", 4),
            ("corners = \"square\"\n[effects]\ncorner_radius = 0", 0),
            ("[effects]\ncorner_radius = 10", 10),
            ("", 10),
        ] {
            let (config, warnings) = parse_config(text);
            assert_eq!((config.window_effects().corner_radius, warnings.len()), (radius, 0), "{text}");
        }
        // O resto dos efeitos não muda
        let (config, _) = parse_config("corners = \"square\"\n[effects]\nblur = false");
        assert_eq!(config.window_effects(), Effects { corner_radius: 0, blur: false, ..Effects::default() });
    }

    #[test]
    fn power_profiles_in_system() {
        // Os mesmos casos do test_power_profiles_in_system do Python
        assert_eq!(parse_config("").0.power_profiles_in_system, "auto");
        for value in ["auto", "always", "never"] {
            let (config, warnings) = parse_config(&format!("power_profiles_in_system = \"{value}\""));
            assert_eq!((config.power_profiles_in_system.as_str(), warnings.len()), (value, 0));
        }
        let (config, warnings) = parse_config("power_profiles_in_system = \"laptop\"");
        assert_eq!(config.power_profiles_in_system, "auto");
        assert_eq!(warnings, ["config: invalid power_profiles_in_system: laptop (use auto, always or never)"]);
        assert_eq!(parse_config("power_profiles_in_system = true").1, ["config: invalid value in power_profiles_in_system"]);
    }
}
