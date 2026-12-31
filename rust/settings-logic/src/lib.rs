//! A Central de Configurações (swaydesk-settings, 0.2.0), sem GTK: a lista dos painéis, na ordem da barra
//! lateral, e os argumentos da linha de comando (`--panel <id>`).
//!
//! Os painéis próprios (Builtin) são montados pela Central; os de fora (External) só abrem um app que a distro
//! já traz (o nm-connection-editor, o Blueman, o pavucontrol) e aparecem só quando o programa está no PATH:
//! nenhum deles é dependência do pacote.

/// Marca um texto para o po/update (o `--keyword=n_` do xgettext) sem traduzi-lo: os títulos ficam numa tabela
/// const, e quem os mostra chama o `tr()` na hora.
pub mod about;
pub mod apps;
pub mod desktop;
pub mod input;
pub mod keyboard;
pub mod layers;
pub mod mouse;
pub mod power;
pub mod region;
pub mod windows;
pub mod windows_file;

pub const fn n_(text: &'static str) -> &'static str {
    text
}

/// O que um painel abre.
#[derive(Debug, PartialEq, Eq)]
pub enum Kind {
    /// Um painel da própria Central.
    Builtin,
    /// Um app de fora: o argv que o abre.
    External(&'static [&'static str]),
}

/// Um painel da barra lateral.
#[derive(Debug)]
pub struct PanelInfo {
    /// O nome do `--panel` e das ações do .desktop.
    pub id: &'static str,
    /// O título, em inglês (o msgid do po/).
    pub title: &'static str,
    /// O ícone, um nome do tema de ícones.
    pub icon: &'static str,
    pub kind: Kind,
    /// Outros nomes aceitos no `--panel`.
    pub aliases: &'static [&'static str],
    /// Um painel próprio que precisa de um programa de outro pacote (que a Central não exige): só aparece com
    /// ele no PATH.
    pub needs: Option<Need>,
    /// O pacote que traz o app de um painel de fora, em cada família de distro (o nome do programa nem sempre é
    /// o do pacote).
    pub packages: Option<Packages>,
}

/// O nome de um pacote no Debian/Ubuntu e no Arch.
#[derive(Debug, PartialEq, Eq)]
pub struct Packages {
    pub debian: &'static str,
    pub arch: &'static str,
}

/// O que um painel próprio precisa de fora: o programa que se procura no PATH e o pacote que o traz (o que o
/// aviso de "não instalado" manda instalar).
#[derive(Debug, PartialEq, Eq)]
pub struct Need {
    pub program: &'static str,
    pub package: &'static str,
}

/// Os painéis, na ordem da barra lateral. O primeiro é o que abre sem o --panel: o Desktop, que não depende de outro
/// pacote.
pub const PANELS: &[PanelInfo] = &[
    builtin("desktop", n_("Desktop"), "user-desktop", &[]),
    // O Aparência aplica com os modelos do swaydesk-theme-tool (que traz o swaydesk-theme); o Telas precisa do
    // serviço de perfis do swaydesk-displays, que aplica o layout ao plugar uma tela
    builtin_needs("appearance", n_("Appearance"), "preferences-desktop-appearance", &["theme"], "swaydesk-theme", "swaydesk-theme-tool"),
    builtin_needs("displays", n_("Displays"), "org.swaydesktop.Displays", &["screens", "monitors"], "swaydesk-displays", "swaydesk-displays"),
    // O "sway" e o "tweaks" eram os nomes da entrada que abria o Sway Tweaks, até a 0.2.5
    builtin("windows", n_("Windows"), "preferences-system-windows", &["sway", "tweaks"]),
    builtin("keyboard", n_("Keyboard"), "input-keyboard", &[]),
    builtin("mouse", n_("Mouse and touchpad"), "input-mouse", &["touchpad"]),
    builtin("power", n_("Power and lock"), "system-shutdown", &["lock"]),
    builtin("default-apps", n_("Default apps"), "applications-other", &["apps"]),
    builtin("region", n_("Region"), "preferences-desktop-locale", &[]),
    builtin("about", n_("About"), "help-about", &[]),
    // O nm-connection-editor vem no network-manager-gnome do Debian e do Ubuntu; o blueman-manager, no blueman
    external("network", n_("Network"), "network-wired", &["nm-connection-editor"], &[], "network-manager-gnome", "nm-connection-editor"),
    external("bluetooth", n_("Bluetooth"), "bluetooth", &["blueman-manager"], &[], "blueman", "blueman"),
    external("sound", n_("Sound"), "audio-volume-high", &["pavucontrol"], &["audio"], "pavucontrol", "pavucontrol"),
];

const fn builtin(id: &'static str, title: &'static str, icon: &'static str, aliases: &'static [&'static str]) -> PanelInfo {
    PanelInfo { id, title, icon, kind: Kind::Builtin, aliases, needs: None, packages: None }
}

const fn builtin_needs(
    id: &'static str,
    title: &'static str,
    icon: &'static str,
    aliases: &'static [&'static str],
    program: &'static str,
    package: &'static str,
) -> PanelInfo {
    PanelInfo { id, title, icon, kind: Kind::Builtin, aliases, needs: Some(Need { program, package }), packages: None }
}

const fn external(
    id: &'static str,
    title: &'static str,
    icon: &'static str,
    argv: &'static [&'static str],
    aliases: &'static [&'static str],
    debian: &'static str,
    arch: &'static str,
) -> PanelInfo {
    PanelInfo { id, title, icon, kind: Kind::External(argv), aliases, needs: None, packages: Some(Packages { debian, arch }) }
}

/// O painel de um nome do `--panel` (o id ou um apelido).
pub fn find(name: &str) -> Option<&'static PanelInfo> {
    PANELS.iter().find(|p| p.id == name || p.aliases.contains(&name))
}

/// O programa de que um painel precisa para aparecer (`needs`), pelo id ou apelido.
pub fn needs(name: &str) -> Option<&'static str> {
    find(name).and_then(|p| match p.kind {
        Kind::Builtin => p.needs.as_ref().map(|n| n.program),
        Kind::External(argv) => argv.first().copied(),
    })
}

/// A família de pacotes da distro, que decide o nome do pacote de um app de fora.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    /// Debian, Ubuntu, Mint (os .deb)
    Debian,
    /// Arch e derivadas
    Arch,
}

/// A família de um /etc/os-release, pelo ID e pelo ID_LIKE (palavras inteiras; o ID vem primeiro).
pub fn family(os_release: &str) -> Option<Family> {
    let value = |key: &str| {
        os_release.lines().find_map(|line| line.strip_prefix(key)?.strip_prefix('=')).map(|v| v.trim().trim_matches(['"', '\'']))
    };
    let ids = value("ID").into_iter().chain(value("ID_LIKE")).flat_map(str::split_whitespace);
    ids.into_iter().find_map(|id| match id {
        "debian" | "ubuntu" => Some(Family::Debian),
        "arch" => Some(Family::Arch),
        _ => None,
    })
}

/// O pacote que o aviso de "não instalado" de um painel manda instalar: o do programa de um painel próprio; o
/// de um de fora na família da distro; sem a família, o nome em que o Debian e o Arch concordam, ou o do programa.
pub fn package_to_install(name: &str, family: Option<Family>) -> Option<&'static str> {
    find(name).and_then(|p| match (&p.kind, p.packages.as_ref(), family) {
        (Kind::Builtin, ..) => p.needs.as_ref().map(|n| n.package),
        (Kind::External(_), Some(pk), Some(Family::Debian)) => Some(pk.debian),
        (Kind::External(_), Some(pk), Some(Family::Arch)) => Some(pk.arch),
        (Kind::External(_), Some(pk), None) if pk.debian == pk.arch => Some(pk.debian),
        (Kind::External(argv), ..) => argv.first().copied(),
    })
}

/// Os painéis que aparecem: os próprios sem `needs` sempre; os outros só se o programa existe (`installed`).
pub fn visible_panels(installed: impl Fn(&str) -> bool) -> Vec<&'static PanelInfo> {
    PANELS.iter().filter(|p| needs(p.id).is_none_or(&installed)).collect()
}

/// Se o programa está numa pasta do PATH dado (o mesmo do popup Sistema e da Ajuda, que procuram a Central).
pub use swaydesk_common::settings_center::on_path;

/// O que o Tema e as Telas, abertos pelo .desktop com o `--settings-panel`, passam à Central: o caminho absoluto
/// dela no PATH dado e os argumentos do painel, quando ela está lá e o painel apareceria (o programa de que ele
/// precisa também está); senão None, e o app abre a janela dele.
pub fn hand_off(panel: &str, path: &std::ffi::OsStr) -> Option<(std::path::PathBuf, Vec<&'static str>)> {
    use swaydesk_common::settings_center as center;
    let info = find(panel).filter(|p| p.kind == Kind::Builtin)?;
    if !needs(info.id).is_none_or(|program| on_path(program, path)) {
        return None;
    }
    center::find_in(path).map(|program| (program, center::args(Some(info.id))))
}

/// O `--settings-panel` do .desktop do Tema e das Telas: o processo vira a Central no painel (um exec) quando a
/// sessão é um Sway (o XDG_CURRENT_DESKTOP, como o OnlyShowIn da Central) e o `hand_off` dá os argumentos. Volta só
/// quando não ou o exec falha (com o erro no stderr), e o app abre a janela dele.
pub fn exec_hand_off(panel: &str, program: &str) {
    use std::os::unix::process::CommandExt;
    use swaydesk_common::settings_center::{in_sway, PROGRAM};
    if !in_sway(&std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default()) {
        return;
    }
    let Some((center, args)) = std::env::var_os("PATH").and_then(|path| hand_off(panel, &path)) else { return };
    // O caminho absoluto que o hand_off achou: o exec pelo nome buscaria de novo no PATH todo
    let err = std::process::Command::new(center).args(args).exec();
    eprintln!("{program}: could not open {PROGRAM}: {err}");
}

/// O que a linha de comando pediu.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// O id do painel do `--panel`, se veio.
    pub panel: Option<&'static str>,
    /// `--about`: só imprime o relato do painel Sobre (o texto do "Copiar informações"), sem abrir a janela.
    pub about: bool,
}

/// Um erro na linha de comando (sai com 2).
#[derive(Debug, PartialEq, Eq)]
pub enum ArgError {
    UnknownPanel(String),
    MissingValue,
    UnknownArgument(String),
}

/// Lê os argumentos (sem o nome do programa).
pub fn parse_args(args: &[String]) -> Result<Options, ArgError> {
    let mut options = Options::default();
    // O --about vem sozinho: o que vier depois dele é o argumento a mais
    if args.first().is_some_and(|a| a == "--about") {
        return match args.get(1) {
            None => Ok(Options { about: true, ..options }),
            Some(extra) => Err(ArgError::UnknownArgument(extra.clone())),
        };
    }
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let name = if arg == "--panel" {
            rest.next().ok_or(ArgError::MissingValue)?
        } else if let Some(value) = arg.strip_prefix("--panel=") {
            value
        } else {
            return Err(ArgError::UnknownArgument(arg.clone()));
        };
        let panel = find(name).ok_or_else(|| ArgError::UnknownPanel(name.to_string()))?;
        options.panel = Some(panel.id);
    }
    Ok(options)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Uma pasta com os programas dados, executáveis.
    fn path_with(test: &str, programs: &[&str]) -> std::path::PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("settings-logic-hand-off-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for program in programs {
            std::fs::write(dir.join(program), "#!/bin/sh\n").unwrap();
            std::fs::set_permissions(dir.join(program), std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        dir
    }

    #[test]
    fn the_theme_and_displays_hand_off_only_when_the_panel_would_show() {
        let all = path_with("all", &["swaydesk-settings", "swaydesk-theme", "swaydesk-displays"]);
        let no_center = path_with("no-center", &["swaydesk-theme", "swaydesk-displays"]);
        let no_tool = path_with("no-tool", &["swaydesk-settings", "swaydesk-displays"]);
        let got = (
            hand_off("appearance", all.as_os_str()),
            hand_off("displays", all.as_os_str()),
            hand_off("appearance", no_center.as_os_str()),
            // O Aparência some sem o swaydesk-theme: o app Tema abre sozinho em vez de cair num painel ausente
            hand_off("appearance", no_tool.as_os_str()),
            hand_off("displays", no_tool.as_os_str()),
            // Só os painéis próprios: um de fora (o som) não tem para onde passar a vez, nem um nome desconhecido
            hand_off("sound", all.as_os_str()),
            hand_off("nope", all.as_os_str()),
        );
        for dir in [&all, &no_center, &no_tool] {
            let _ = std::fs::remove_dir_all(dir);
        }
        let center = |dir: &std::path::Path| dir.join("swaydesk-settings");
        assert_eq!(got, (
            Some((center(&all), vec!["--panel", "appearance"])),
            Some((center(&all), vec!["--panel", "displays"])),
            None,
            None,
            Some((center(&no_tool), vec!["--panel", "displays"])),
            None,
            None,
        ));
    }

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|a| a.to_string()).collect()
    }

    #[test]
    fn the_builtin_panels_follow_the_plan_order() {
        let ids: Vec<&str> = PANELS.iter().filter(|p| p.kind == Kind::Builtin).map(|p| p.id).collect();
        // O Desktop primeiro, o que abre sem o --panel, e o Aparência logo depois (decisão do usuário, 0.2.4)
        assert_eq!(ids, ["desktop", "appearance", "displays", "windows", "keyboard", "mouse", "power", "default-apps", "region", "about"]);
        // O primeiro da barra, com qualquer programa ausente: a janela abre nele
        assert_eq!(visible_panels(|_| false).first().map(|p| p.id), Some("desktop"));
    }

    #[test]
    fn network_bluetooth_and_sound_open_the_outside_apps() {
        let external: Vec<(&str, &[&str])> = PANELS
            .iter()
            .filter_map(|p| match p.kind {
                Kind::External(argv) => Some((p.id, argv)),
                Kind::Builtin => None,
            })
            .collect();
        assert_eq!(
            external,
            [
                ("network", &["nm-connection-editor"][..]),
                ("bluetooth", &["blueman-manager"][..]),
                ("sound", &["pavucontrol"][..]),
            ]
        );
    }

    #[test]
    fn ids_are_unique_kebab_ascii_and_never_an_alias_of_another() {
        let mut names: Vec<&str> = Vec::new();
        for panel in PANELS {
            assert!(!panel.id.is_empty() && panel.id.bytes().all(|b| b.is_ascii_lowercase() || b == b'-'), "{}", panel.id);
            assert!(!panel.title.is_empty() && !panel.icon.is_empty(), "{}", panel.id);
            names.push(panel.id);
            names.extend(panel.aliases);
        }
        let mut unique = names.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), names.len(), "a name twice: {names:?}");
    }

    #[test]
    fn a_panel_is_found_by_its_id_or_an_alias() {
        assert_eq!(find("displays").map(|p| p.id), Some("displays"));
        assert_eq!(find("theme").map(|p| p.id), Some("appearance"));
        assert_eq!(find("screens").map(|p| p.id), Some("displays"));
        assert_eq!(find("sway").map(|p| p.id), Some("windows"), "the old name of the Sway Tweaks entry");
        assert_eq!(find("nope").map(|p| p.id), None);
    }

    #[test]
    fn outside_apps_show_only_when_installed() {
        let all: Vec<&str> = visible_panels(|_| true).iter().map(|p| p.id).collect();
        assert_eq!(all.len(), PANELS.len());
        let only_blueman: Vec<&str> = visible_panels(|p| p == "blueman-manager").iter().map(|p| p.id).collect();
        assert!(only_blueman.contains(&"bluetooth") && !only_blueman.contains(&"network") && !only_blueman.contains(&"sound"));
        assert!(only_blueman.contains(&"keyboard"), "a builtin panel without needs hidden");
    }

    #[test]
    fn appearance_and_displays_show_only_with_what_they_need() {
        // O Aparência aplica com os modelos do swaydesk-theme-tool, e o Telas precisa do serviço de perfis do
        // swaydesk-displays: a Central não depende desses pacotes, então os painéis somem sem eles
        assert_eq!(needs("appearance"), Some("swaydesk-theme"));
        assert_eq!(needs("displays"), Some("swaydesk-displays"));
        assert_eq!(needs("keyboard"), None);
        // O aviso de "não instalado" diz o pacote a instalar: o swaydesk-theme vem no swaydesk-theme-tool
        assert_eq!(package_to_install("appearance", None), Some("swaydesk-theme-tool"));
        assert_eq!(package_to_install("theme", None), Some("swaydesk-theme-tool"));
        assert_eq!(package_to_install("displays", None), Some("swaydesk-displays"));
        assert_eq!(package_to_install("keyboard", None), None);
        let none: Vec<&str> = visible_panels(|_| false).iter().map(|p| p.id).collect();
        assert!(!none.contains(&"appearance") && !none.contains(&"displays"), "{none:?}");
        assert!(none.contains(&"keyboard") && none.contains(&"about"), "{none:?}");
        let theme_only: Vec<&str> = visible_panels(|p| p == "swaydesk-theme").iter().map(|p| p.id).collect();
        assert!(theme_only.contains(&"appearance") && !theme_only.contains(&"displays"), "{theme_only:?}");
    }

    #[test]
    fn an_outside_app_names_the_package_of_each_distro() {
        // O programa não é o nome do pacote: no Debian e no Ubuntu o nm-connection-editor vem no
        // network-manager-gnome, e o blueman-manager no blueman (o mesmo no Arch)
        let deb = |id| package_to_install(id, Some(Family::Debian));
        assert_eq!((deb("network"), deb("bluetooth"), deb("sound")), (Some("network-manager-gnome"), Some("blueman"), Some("pavucontrol")));
        let arch = |id| package_to_install(id, Some(Family::Arch));
        assert_eq!((arch("network"), arch("bluetooth"), arch("sound")), (Some("nm-connection-editor"), Some("blueman"), Some("pavucontrol")));
        // O apelido acha o mesmo pacote; um painel próprio não muda com a distro
        assert_eq!(deb("audio"), Some("pavucontrol"));
        assert_eq!(deb("displays"), Some("swaydesk-displays"));
        assert_eq!(arch("appearance"), Some("swaydesk-theme-tool"));
    }

    #[test]
    fn an_unknown_distro_gets_the_name_both_agree_on_or_the_program() {
        // Sem saber a família: o nome que o Debian e o Arch dão igual; se divergem, o do programa, que é o
        // que se procura no gerenciador de pacotes
        let any = |id| package_to_install(id, None);
        assert_eq!((any("network"), any("bluetooth"), any("sound")), (Some("nm-connection-editor"), Some("blueman"), Some("pavucontrol")));
    }

    #[test]
    fn every_outside_app_has_a_package_on_each_distro() {
        for panel in PANELS.iter().filter(|p| matches!(p.kind, Kind::External(_))) {
            for family in [Family::Debian, Family::Arch] {
                let package = package_to_install(panel.id, Some(family));
                assert!(package.is_some_and(|p| !p.is_empty()), "{} on {family:?}", panel.id);
            }
        }
    }

    #[test]
    fn the_family_comes_from_the_id_or_the_id_like_of_os_release() {
        assert_eq!(family("ID=debian\nVERSION_ID=\"13\"\n"), Some(Family::Debian));
        assert_eq!(family("ID=ubuntu\nID_LIKE=debian\n"), Some(Family::Debian));
        assert_eq!(family("NAME=\"Linux Mint\"\nID=linuxmint\nID_LIKE=\"ubuntu debian\"\n"), Some(Family::Debian));
        assert_eq!(family("ID=arch\n"), Some(Family::Arch));
        assert_eq!(family("ID=endeavouros\nID_LIKE=arch\n"), Some(Family::Arch));
        assert_eq!(family("ID='manjaro'\nID_LIKE='arch'\n"), Some(Family::Arch));
        // Uma outra família, um comentário ou um ID_LIKE só parecido não contam
        assert_eq!(family("ID=fedora\n"), None);
        assert_eq!(family("# ID=arch\nID=fedora\n"), None);
        assert_eq!(family("ID=archlike\nID_LIKE=debianish\n"), None);
        assert_eq!(family(""), None);
    }

    #[test]
    fn an_outside_panel_needs_only_its_own_program() {
        // O argv de um painel de fora já é o que ele precisa: um `needs` a mais seria uma segunda fonte
        for panel in PANELS {
            if let Kind::External(argv) = panel.kind {
                assert_eq!(panel.needs, None, "{}", panel.id);
                assert_eq!(needs(panel.id), argv.first().copied(), "{}", panel.id);
            }
        }
    }

    #[test]
    fn the_command_line_takes_an_optional_panel() {
        assert_eq!(parse_args(&args(&[])), Ok(Options { panel: None, about: false }));
        // O relato do Sobre num terminal (para um bug com a janela fora do ar); sozinho, sem outro argumento
        assert_eq!(parse_args(&args(&["--about"])), Ok(Options { panel: None, about: true }));
        assert_eq!(parse_args(&args(&["--about", "--panel", "about"])), Err(ArgError::UnknownArgument("--panel".into())));
        assert_eq!(parse_args(&args(&["--panel", "about", "--about"])), Err(ArgError::UnknownArgument("--about".into())));
        assert_eq!(parse_args(&args(&["--panel", "displays"])), Ok(Options { panel: Some("displays"), about: false }));
        assert_eq!(parse_args(&args(&["--panel=keyboard"])), Ok(Options { panel: Some("keyboard"), about: false }));
        assert_eq!(parse_args(&args(&["--panel", "theme"])), Ok(Options { panel: Some("appearance"), about: false }));
    }

    #[test]
    fn a_bad_command_line_is_an_error() {
        assert_eq!(parse_args(&args(&["--panel", "nope"])), Err(ArgError::UnknownPanel("nope".into())));
        assert_eq!(parse_args(&args(&["--panel"])), Err(ArgError::MissingValue));
        assert_eq!(parse_args(&args(&["--frobnicate"])), Err(ArgError::UnknownArgument("--frobnicate".into())));
        assert_eq!(parse_args(&args(&["--panel", "displays", "extra"])), Err(ArgError::UnknownArgument("extra".into())));
    }
}
