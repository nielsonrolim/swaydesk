//! Os painéis Desktop e Região, sem GTK: os interruptores do [enabled] que o painel mostra, os nomes dos
//! módulos do [enabled.bar], o programa que cada interruptor liga (para dizer quando não está instalado) e como
//! cada mudança passa a valer.

use std::path::Path;

use swaydesk_common::config::SHORTCUT_PROFILES;

use crate::n_;

/// O programa por trás de um interruptor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Program {
    /// Um componente: o lançador dos dotfiles e o binário do pacote (o paths::component)
    Component(&'static str, &'static str),
    /// Um script auxiliar (o paths::find_helper)
    Helper(&'static str),
}

/// Um interruptor do [enabled] no painel Desktop.
#[derive(Debug)]
pub struct SwitchInfo {
    pub key: &'static str,
    /// O nome, em inglês (o msgid do po/)
    pub label: &'static str,
    pub program: Program,
    /// O pacote que traz o programa, para o "Não instalado"
    pub package: &'static str,
}

/// Os do painel, na ordem dele (a linha Desktop do documento da 0.2.0).
pub const SWITCHES: &[SwitchInfo] = &[
    switch("dock", n_("Dock"), Program::Component("sway-dock", "swaydesk-dock"), "swaydesk-dock"),
    switch("app_grid", n_("App grid"), Program::Component("sway-drawer", "swaydesk-drawer"), "swaydesk-drawer"),
    switch("switcher", n_("Window switcher (Alt+Tab)"), Program::Component("sway-switcher", "swaydesk-switcher"), "swaydesk-switcher"),
    switch("osd", n_("Volume, brightness and layout indicator"), Program::Component("sway-osd-bar", "swaydesk-osd-bar"), "swaydesk-osd"),
    switch("nightlight", n_("Night light"), Program::Helper("sway-nightlight"), "swaydesk-brightness"),
    switch("bing_wallpaper", n_("Wallpaper of the day"), Program::Helper("bing-wallpaper"), "swaydesk-desktop"),
    switch("update_notifier", n_("Update notifications"), Program::Helper("sway-update-notifier"), "swaydesk-desktop"),
    switch("workspaces_per_monitor", n_("Separate workspaces on each monitor"), Program::Component("sway-workspaces", "swaydesk-workspaces"), "swaydesk-workspaces"),
];

const fn switch(key: &'static str, label: &'static str, program: Program, package: &'static str) -> SwitchInfo {
    SwitchInfo { key, label, program, package }
}

/// Os nomes dos módulos do [enabled.bar], na ordem do BAR_MODULES.
pub const BAR_LABELS: &[(&str, &str)] = &[
    ("weather", n_("Weather")),
    ("clock", n_("Clock")),
    ("media", n_("Media")),
    ("recording", n_("Screen recording")),
    ("notifications", n_("Notifications")),
    ("clipboard", n_("Clipboard")),
    ("language", n_("Keyboard layout")),
    ("system", n_("System")),
    ("brightness", n_("Brightness")),
    ("caffeine", n_("Caffeine")),
    ("bluetooth", n_("Bluetooth")),
    ("network", n_("Network")),
    ("volume", n_("Volume")),
    ("battery", n_("Battery")),
    ("power", n_("Power menu")),
    ("updates", n_("Updates")),
];

/// Os itens do seletor de perfil de atalhos.
#[derive(Debug)]
pub struct ProfileChoices {
    /// (o id do `shortcuts`, o nome na tela), na ordem do SHORTCUT_PROFILES
    pub items: Vec<(&'static str, &'static str)>,
    pub selected: usize,
    /// O nome do perfil em uso, quando o arquivo de atalhos dele não está instalado
    pub missing: Option<&'static str>,
}

/// Só os perfis instalados (como na Ajuda), mais o em uso: sem o arquivo dele (uma atualização pela metade), ele
/// continua na lista e marcado, em vez de a Central mostrar outro. Um valor desconhecido mostra o padrão, que é o
/// que a sessão usa.
pub fn profile_choices(current: &str, installed: impl Fn(&str) -> bool) -> ProfileChoices {
    let current = if SHORTCUT_PROFILES.iter().any(|(id, _)| *id == current) { current } else { SHORTCUT_PROFILES[0].0 };
    let items: Vec<_> = SHORTCUT_PROFILES.iter().copied().filter(|(id, _)| *id == current || installed(id)).collect();
    let selected = items.iter().position(|(id, _)| *id == current).unwrap_or(0);
    let missing = (!installed(current)).then(|| items[selected].1);
    ProfileChoices { items, selected, missing }
}

/// Como uma mudança passa a valer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Apply {
    /// Na hora (ou no próximo minuto): quem usa relê o arquivo (o ícone do tempo, o calendário)
    Now,
    /// O sway-waybar restart (os módulos da barra)
    Waybar,
    /// O desktop-config keys e o swaymsg reload (o perfil de atalhos)
    Keys,
    /// Liga e desliga o componente na hora, na sessão do Swaydesk ([`live_command`])
    Live,
    /// O swaymsg reload, na sessão do Swaydesk (as áreas por monitor: o serviço relê a chave no reload)
    Reload,
    /// No próximo login (os componentes da sessão, o idioma)
    NextLogin,
}

/// Como a chave ("dock", "bar.weather", "shortcuts", "locale"…) passa a valer.
pub fn apply_for(key: &str) -> Apply {
    match key {
        _ if key.starts_with("bar.") => Apply::Waybar,
        "shortcuts" => Apply::Keys,
        // O ícone do tempo é um processo novo a cada minuto (interval 60 no config da Waybar), que relê a cidade;
        // o calendário lê o país a cada vez que abre
        "weather_location" | "holidays" => Apply::Now,
        // Os componentes da sessão: ligados e desligados na hora (live_command)
        "dock" | "app_grid" | "switcher" | "osd" | "nightlight" | "bing_wallpaper" => Apply::Live,
        "workspaces_per_monitor" => Apply::Reload,
        // O update_notifier (o gnome-software --gapplication-service é o processo de uma janela aberta da loja: matá-lo a
        // fecharia), os outros do [enabled] (o sway-if-enabled só olha no login) e o locale (o ambiente da sessão)
        _ => Apply::NextLogin,
    }
}

/// O programa da sessão (o laço do config do Sway) e os argumentos que ligam (`on`) ou desligam KEY na hora; None:
/// nada a rodar.
pub fn live_command(key: &str, on: bool) -> Option<(&'static str, &'static [&'static str])> {
    let args: &'static [&'static str] = match (key, on) {
        ("dock", true) => &["run", "dock"],
        ("dock", false) => &["stop", "dock"],
        ("app_grid", true) => &["run", "app_grid"],
        ("app_grid", false) => &["stop", "app_grid"],
        ("switcher", true) => &["run", "switcher"],
        ("switcher", false) => &["stop", "switcher"],
        ("osd", true) => &["run", "osd"],
        ("osd", false) => &["stop", "osd"],
        // O off gravaria "off" como o modo escolhido: o suspend só para o gammastep, e o restore volta ao modo
        ("nightlight", true) => return Some(("sway-nightlight", &["restore"])),
        ("nightlight", false) => return Some(("sway-nightlight", &["suspend"])),
        // Desligado, o wallpaper do dia fica a imagem atual
        ("bing_wallpaper", true) => return Some(("bing-wallpaper", &["sway"])),
        _ => return None,
    };
    Some(("sway-component", args))
}

/// Se o config do Sway (o `swaymsg -t get_config`, em JSON) abre os componentes pelo sway-component.
pub fn loads_sway_component(config: &str) -> bool {
    let Ok(reply) = serde_json::from_str::<serde_json::Value>(config) else { return false };
    let Some(text) = reply.get("config").and_then(|c| c.as_str()) else { return false };
    // Um comentário (#) não conta
    text.lines().map(str::trim_start).any(|line| line.starts_with("exec") && line.contains("sway-component run"))
}

/// A linha do `swaymsg exec` (o Sway a passa ao sh), com cada parte entre aspas simples; None se o caminho tiver uma.
pub fn exec_line(program: &Path, args: &[&str]) -> Option<String> {
    let program = program.to_str()?;
    std::iter::once(program)
        .chain(args.iter().copied())
        .map(|part| (!part.contains('\'')).then(|| format!("'{part}'")))
        .collect::<Option<Vec<_>>>()
        .map(|parts| parts.join(" "))
}

/// Uma aplicação por vez: dois cliques seguidos na barra não podem rodar dois `sway-waybar restart` juntos (os dois
/// matariam a Waybar e subiriam um laço cada, e ficariam duas). Um pedido durante a execução só marca que falta mais
/// uma, que roda (uma vez só, com o arquivo já gravado) quando a atual termina.
#[derive(Debug, Default)]
pub struct Serial {
    running: bool,
    pending: bool,
}

impl Serial {
    /// Um pedido: diz se começa agora (senão fica para depois da atual).
    pub fn request(&mut self) -> bool {
        if self.running {
            self.pending = true;
            return false;
        }
        self.running = true;
        true
    }
    /// A atual terminou: diz se roda mais uma.
    pub fn finished(&mut self) -> bool {
        self.running = std::mem::take(&mut self.pending);
        self.running
    }
}

#[cfg(test)]
mod tests {
    use super::profile_choices;

    fn ids(choices: &super::ProfileChoices) -> Vec<&str> {
        choices.items.iter().map(|(id, _)| *id).collect()
    }

    #[test]
    fn the_selector_lists_only_the_installed_profiles() {
        let choices = profile_choices("i3", |id| id != "niri" && id != "dwm");
        assert_eq!(ids(&choices), ["swaydesk", "i3", "sway", "hyprland"]);
        assert_eq!((choices.selected, choices.missing), (1, None));
    }

    #[test]
    fn the_profile_in_use_stays_listed_and_marked_when_its_file_is_missing() {
        let choices = profile_choices("niri", |id| id == "swaydesk" || id == "dwm");
        assert_eq!(ids(&choices), ["swaydesk", "niri", "dwm"]);
        assert_eq!((choices.selected, choices.missing), (1, Some("niri")));
        let alone = profile_choices("swaydesk", |_| false);
        assert_eq!((ids(&alone), alone.missing), (vec!["swaydesk"], Some("Swaydesk")));
    }

    #[test]
    fn an_unknown_profile_shows_the_default_as_the_session_does() {
        let choices = profile_choices("emacs", |_| true);
        assert_eq!((choices.selected, choices.missing), (0, None));
    }

    #[test]
    fn one_apply_at_a_time_and_one_more_for_the_requests_meanwhile() {
        let mut serial = super::Serial::default();
        assert!(serial.request(), "the first one starts");
        assert!(!serial.request(), "a second one waits");
        assert!(!serial.request(), "a third one joins the second");
        assert!(serial.finished(), "one more after the first");
        assert!(!serial.finished(), "and nothing after it");
        assert!(serial.request(), "idle again: starts at once");
        assert!(!serial.finished());
    }

    use super::*;
    use swaydesk_common::config::{BAR_MODULES, ENABLED_KEYS};

    #[test]
    fn the_switches_are_the_documents_list_of_enabled_keys() {
        let keys: Vec<&str> = SWITCHES.iter().map(|s| s.key).collect();
        assert_eq!(keys, ["dock", "app_grid", "switcher", "osd", "nightlight", "bing_wallpaper", "update_notifier", "workspaces_per_monitor"]);
        assert!(keys.iter().all(|k| ENABLED_KEYS.contains(k)));
        assert!(SWITCHES.iter().all(|s| !s.label.is_empty()));
    }

    #[test]
    fn the_theme_apps_are_not_desktop_switches() {
        // Os apps de fora que o Tema pinta ([enabled.theme_apps]) são do app Tema, não componentes da sessão
        assert!(SWITCHES.iter().all(|s| !s.key.starts_with("theme_apps")));
        assert!(swaydesk_common::config::THEME_APPS.iter().all(|app| SWITCHES.iter().all(|s| s.key != *app)));
    }

    #[test]
    fn each_switch_names_its_program() {
        let program = |key| SWITCHES.iter().find(|s| s.key == key).unwrap().program;
        assert_eq!(program("dock"), Program::Component("sway-dock", "swaydesk-dock"));
        assert_eq!(program("app_grid"), Program::Component("sway-drawer", "swaydesk-drawer"));
        assert_eq!(program("switcher"), Program::Component("sway-switcher", "swaydesk-switcher"));
        assert_eq!(program("osd"), Program::Component("sway-osd-bar", "swaydesk-osd-bar"));
        assert_eq!(program("nightlight"), Program::Helper("sway-nightlight"));
        assert_eq!(program("bing_wallpaper"), Program::Helper("bing-wallpaper"));
        assert_eq!(program("update_notifier"), Program::Helper("sway-update-notifier"));
        assert_eq!(program("workspaces_per_monitor"), Program::Component("sway-workspaces", "swaydesk-workspaces"));
    }

    #[test]
    fn each_switch_names_the_package_that_brings_its_program() {
        let package = |key| SWITCHES.iter().find(|s| s.key == key).unwrap().package;
        assert_eq!(package("dock"), "swaydesk-dock");
        assert_eq!(package("app_grid"), "swaydesk-drawer");
        assert_eq!(package("switcher"), "swaydesk-switcher");
        assert_eq!(package("osd"), "swaydesk-osd");
        assert_eq!(package("nightlight"), "swaydesk-brightness");
        assert_eq!(package("bing_wallpaper"), "swaydesk-desktop");
        assert_eq!(package("update_notifier"), "swaydesk-desktop");
        assert_eq!(package("workspaces_per_monitor"), "swaydesk-workspaces");
    }

    #[test]
    fn every_bar_module_has_a_label_in_its_order() {
        let keys: Vec<&str> = BAR_LABELS.iter().map(|(k, _)| *k).collect();
        let modules: Vec<&str> = BAR_MODULES.iter().map(|(k, _)| *k).collect();
        assert_eq!(keys, modules);
        assert!(BAR_LABELS.iter().all(|(_, label)| !label.is_empty()));
    }

    #[test]
    fn each_change_applies_the_way_its_reader_needs() {
        assert_eq!(apply_for("bar.weather"), Apply::Waybar);
        // O ícone do tempo é um processo novo a cada minuto (interval 60), que relê o config: sem restart (#425)
        assert_eq!(apply_for("weather_location"), Apply::Now);
        assert_eq!(apply_for("shortcuts"), Apply::Keys);
        assert_eq!(apply_for("holidays"), Apply::Now);
        assert_eq!(apply_for("update_notifier"), Apply::NextLogin);
        assert_eq!(apply_for("locale"), Apply::NextLogin);
        assert_eq!(apply_for("workspaces_per_monitor"), Apply::Reload);
    }

    #[test]
    fn the_session_components_switch_at_once() {
        for key in ["dock", "app_grid", "switcher", "osd", "nightlight", "bing_wallpaper"] {
            assert_eq!(apply_for(key), Apply::Live, "{key}");
        }
        // O gnome-software --gapplication-service é o mesmo processo de uma janela aberta da loja: matá-lo a fecharia
        assert_eq!(apply_for("update_notifier"), Apply::NextLogin);
        assert!(SWITCHES.iter().filter(|s| apply_for(s.key) == Apply::Live).all(|s| live_command(s.key, true).is_some()));
    }

    #[test]
    fn each_live_switch_names_what_turns_it_on_and_off() {
        for key in ["dock", "app_grid", "switcher", "osd"] {
            assert_eq!(live_command(key, true), Some(("sway-component", &["run", key][..])));
            assert_eq!(live_command(key, false), Some(("sway-component", &["stop", key][..])));
        }
        // O off gravaria "off" como o modo escolhido; o suspend para o gammastep e deixa o modo para o restore
        assert_eq!(live_command("nightlight", true), Some(("sway-nightlight", &["restore"][..])));
        assert_eq!(live_command("nightlight", false), Some(("sway-nightlight", &["suspend"][..])));
        // Desligado, o wallpaper do dia fica a imagem atual
        assert_eq!(live_command("bing_wallpaper", true), Some(("bing-wallpaper", &["sway"][..])));
        assert_eq!(live_command("bing_wallpaper", false), None);
        assert_eq!(live_command("update_notifier", true), None);
        assert_eq!(live_command("bar.weather", true), None);
    }

    #[test]
    fn live_only_where_the_running_config_has_the_new_loops() {
        let new = r#"{"config": "exec $bin/sway-if-enabled dock $bin/sway-after-env $bin/sway-component run dock\n"}"#;
        let old = r#"{"config": "exec $bin/sway-if-enabled dock $bin/sway-after-env sh -c 'while swaymsg -t get_version >/dev/null 2>&1; do $bin/sway-dock; sleep 1; done'\n"}"#;
        assert!(loads_sway_component(new));
        assert!(!loads_sway_component(old), "uma sessão aberta antes da atualização: os laços antigos");
        assert!(!loads_sway_component(r#"{"config": "exec swaydesk-sway-unit swaydesk-dock.service"}"#), "um Sway puro");
        // Um comentário não conta
        assert!(!loads_sway_component(r##"{"config": "# exec $bin/sway-component run dock\n"}"##));
    }

    #[test]
    fn the_exec_line_quotes_the_program_and_refuses_a_quote() {
        let line = exec_line(Path::new("/usr/lib/swaydesk/sway-component"), &["run", "dock"]);
        assert_eq!(line.as_deref(), Some("'/usr/lib/swaydesk/sway-component' 'run' 'dock'"));
        let home = exec_line(Path::new("/home/a b/.local/bin/sway-nightlight"), &["restore"]);
        assert_eq!(home.as_deref(), Some("'/home/a b/.local/bin/sway-nightlight' 'restore'"));
        // O Sway passa a linha ao sh: uma aspa no caminho a quebraria (ou rodaria outra coisa)
        assert_eq!(exec_line(Path::new("/home/a'b/.local/bin/sway-component"), &["run", "dock"]), None);
    }
}
