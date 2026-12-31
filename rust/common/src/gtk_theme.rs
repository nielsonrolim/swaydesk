//! A cor de fundo do tema GTK, de onde saem os fundos dos componentes (tokens::Look::base).

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::config::{channels, contrast_with_white, data_home, home, Config};

pub const FALLBACK_THEME: &str = "adw-gtk3-dark";
pub const LAST_FALLBACK_THEME: &str = "Adwaita-dark";

/// Onde ficam os temas GTK, do que vence para o que perde.
pub fn theme_dirs() -> Vec<PathBuf> {
    vec![home().join(".themes"), data_home().join("themes"), PathBuf::from("/usr/share/themes")]
}

pub fn theme_installed(name: &str) -> bool {
    theme_dirs().iter().any(|base| base.join(name).join("gtk-3.0/gtk.css").is_file())
}

/// Onde os snaps ficam montados: /snap (Ubuntu, Debian) ou /var/lib/snapd/snap (Arch, Fedora).
/// SWAY_SNAP_ROOTS (separados por ':') troca, nos testes.
fn snap_roots() -> Vec<PathBuf> {
    match std::env::var_os("SWAY_SNAP_ROOTS") {
        Some(roots) => std::env::split_paths(&roots).filter(|r| !r.as_os_str().is_empty()).collect(),
        None => vec![PathBuf::from("/snap"), PathBuf::from("/var/lib/snapd/snap")],
    }
}

/// Se o snapd-desktop-integration está instalado (o Ubuntu Desktop). Ele lê o gtk-theme do dconf e, com um tema que
/// os snaps não têm (o adw-gtk3-dark), avisa "Some required themes are missing" a cada login e abre o polkit ao abrir
/// um snap, para instalar o snap de terceiros do tema. O Adwaita-dark vem com o gtk-common-themes, e não pede nada.
/// Só o snapd não basta: sem o snapd-desktop-integration, ninguém pede o tema. Vale para o que ainda não foi gravado:
/// uma conta que já tem o adw-gtk3-dark na config e no dconf fica com ele se o snap vier depois, de propósito (não dá
/// para distinguir de uma escolha no app Tema).
pub fn snap_theme_prompt() -> bool {
    snap_integration_in(&snap_roots())
}

fn snap_integration_in(roots: &[PathBuf]) -> bool {
    roots.iter().any(|root| root.join("snapd-desktop-integration").is_dir())
}

/// O tema de reserva, dado o que está instalado: o adw-gtk3-dark; o Adwaita-dark sem ele (os dotfiles, sem o pacote)
/// ou com o snapd-desktop-integration (como na 0.1.3.1).
pub fn fallback_with(installed: &dyn Fn(&str) -> bool, snaps: bool) -> &'static str {
    if !snaps && installed(FALLBACK_THEME) { FALLBACK_THEME } else { LAST_FALLBACK_THEME }
}

/// O tema de reserva que existe (fallback_with).
pub fn fallback_theme() -> &'static str {
    fallback_with(&theme_installed, snap_theme_prompt())
}

pub fn effective_gtk_theme(config: &Config) -> String {
    if usable(&config.gtk_theme, theme_installed) { config.gtk_theme.clone() } else { fallback_theme().to_string() }
}

/// Se o tema escolhido vale, ou se entra o de reserva. O Adwaita vem dentro da libgtk e nem todo sistema tem a
/// pasta dele: escolhido, é ele mesmo, para os apps e para os componentes.
pub fn usable(theme: &str, installed: impl Fn(&str) -> bool) -> bool {
    theme == "Adwaita" || installed(theme)
}


/// O fundo do Adwaita claro, que vem dentro da libgtk (o gtk.css do gnome-themes-extra só o importa de lá)
const ADWAITA_LIGHT: [u8; 3] = [246, 245, 244];
/// O do HighContrast, outro tema cujo gtk.css não define a cor
const HIGH_CONTRAST_LIGHT: [u8; 3] = [255, 255, 255];

/// O fundo (theme_bg_color) do tema, escuro ou claro, se a cor se lê: seguindo os aliases (`@outro_nome`), como o do
/// adw-gtk3. None para um meio-tom, sem a cor ou com uma que não é #rrggbb.
pub fn base_in(theme: &str, dirs: &[PathBuf]) -> Option<[u8; 3]> {
    read_base(theme, dirs).or(match theme {
        "Adwaita" => Some(ADWAITA_LIGHT),
        "HighContrast" => Some(HIGH_CONTRAST_LIGHT),
        _ => None,
    })
}

/// Se os componentes escuros podem ficar com o tema GTK da sessão: um escuro (pela cor do fundo, não pelo nome), o
/// adw-gtk3 e os de dentro da libgtk, que seguem o prefer-dark. Com outro (um claro como o Mint-Y, ou um que não se
/// sabe se é escuro) eles usam o Adwaita: a cor do texto de um tema claro vence a herdada do CSS dos componentes, e o
/// GTK lê o gtk.css claro dele mesmo com o prefer-dark.
pub fn keeps_for_dark(theme: &str, gtk_minor: u32, dirs: &[PathBuf]) -> bool {
    // Antes do 4.20, o escuro do adw-gtk3 fica num @media que o GTK não entende
    if gtk_minor < 20 && theme.starts_with("adw-gtk3") {
        return false;
    }
    const FOLLOW: &[&str] =
        &["adw-gtk3", "adw-gtk3-dark", "Adwaita", "Adwaita-dark", "Default", "HighContrast", "HighContrastInverse"];
    FOLLOW.contains(&theme) || declared_base(theme, dirs).is_some_and(dark)
}

/// O theme_bg_color do tema em qualquer das formas comuns de escrever uma cor, para saber se ele é escuro. A paleta
/// (base_in) continua só com o #rrggbb.
fn declared_base(theme: &str, dirs: &[PathBuf]) -> Option<[u8; 3]> {
    let path = theme_gtk_css(theme, dirs)?;
    rgb(&defined_value(&theme_css(&path, &mut Vec::new())?, "theme_bg_color")?)
}

/// `#rgb`, `#rrggbb`, `#rrggbbaa`, `rgb()`/`rgba()` com números inteiros, `black` e `white`. None se quase transparente
/// ou nem isso: a cor não diz o fundo.
fn rgb(value: &str) -> Option<[u8; 3]> {
    match value {
        "black" => return Some([0; 3]),
        "white" => return Some([255; 3]),
        _ => {}
    }
    if let Some(hex) = value.strip_prefix('#') {
        if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        return match hex.len() {
            3 => Some(channels(&format!("#{}", hex.chars().flat_map(|c| [c, c]).collect::<String>()))),
            6 => Some(channels(value)),
            8 => u8::from_str_radix(&hex[6..], 16).is_ok_and(|alpha| alpha >= 230).then(|| channels(&value[..7])),
            _ => None,
        };
    }
    let inside = value.strip_prefix("rgba(").or_else(|| value.strip_prefix("rgb("))?.strip_suffix(')')?;
    let mut parts = inside.split(',').map(str::trim);
    let color = [parts.next()?.parse().ok()?, parts.next()?.parse().ok()?, parts.next()?.parse().ok()?];
    let opaque = match parts.next() {
        None => true,
        Some(alpha) => match alpha.strip_suffix('%') {
            Some(percent) => percent.parse::<f32>().ok()? >= 90.0,
            None => alpha.parse::<f32>().ok()? >= 0.9,
        },
    };
    opaque.then_some(color)
}

fn theme_gtk_css(theme: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    dirs.iter().map(|dir| dir.join(theme).join("gtk-3.0/gtk.css")).find(|path| path.is_file())
}

/// O CSS do tema com os @import no lugar, e os arquivos lidos em `read`.
fn theme_css(path: &Path, read: &mut Read) -> Option<String> {
    let dir = path.parent()?;
    let gresource = dir.join("gtk.gresource");
    let resource = gio::Resource::load(&gresource).ok();
    read.extend([(path.to_path_buf(), modified(path)), (gresource.clone(), modified(&gresource))]);
    let css = text(&std::fs::read(path).ok()?);
    Some(expanded(&css, &Source::File(dir.to_path_buf()), resource.as_ref(), 0, read))
}

fn read_base(theme: &str, dirs: &[PathBuf]) -> Option<[u8; 3]> {
    let path = theme_gtk_css(theme, dirs)?;
    // A paleta é montada a cada redesenho (o preview do app Tema): os arquivos só são lidos de novo se um mudar
    CACHE.with(|cache| {
        if let Some((_, _, base)) = cache.borrow().as_ref().filter(|(p, read, _)| *p == path && unchanged(read)) {
            return *base;
        }
        let mut read = Vec::new();
        let css = theme_css(&path, &mut read)?;
        let base = defined(&css, "theme_bg_color")
            .map(|color| channels(&color))
            .filter(|&base| dark(base) || light(base));
        *cache.borrow_mut() = Some((path.clone(), read, base));
        base
    })
}

/// A data de um arquivo; None se ele não existe (e passar a existir conta como mudança).
fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|meta| meta.modified()).ok()
}

fn unchanged(read: &Read) -> bool {
    read.iter().all(|(path, then)| modified(path) == *then)
}

/// Os arquivos de uma leitura, com a data de cada um.
type Read = Vec<(PathBuf, Option<SystemTime>)>;

/// O contraste mínimo do fundo com o branco: num meio-tom, o texto apagado, clareado até se ler, ficaria tão claro
/// quanto o principal (#dadada).
pub(crate) const DARK_ENOUGH: f64 = 9.0;

/// (o gtk.css, os arquivos lidos, o fundo): a última leitura do base_in.
type Cached = Option<(PathBuf, Read, Option<[u8; 3]>)>;

thread_local! {
    static CACHE: RefCell<Cached> = const { RefCell::new(None) };
}

fn dark(base: [u8; 3]) -> bool {
    contrast_with_white(&format!("#{:02x}{:02x}{:02x}", base[0], base[1], base[2])) >= DARK_ENOUGH
}

fn light(base: [u8; 3]) -> bool {
    crate::tokens::Look { base, ..Default::default() }.light()
}

/// O fundo dos componentes, dado o do tema: um claro só no modo Claro (light_components); no Misto, o de sempre.
fn chosen(found: Option<[u8; 3]>, light_components: bool) -> [u8; 3] {
    found.filter(|&base| light_components || !light(base)).unwrap_or(crate::tokens::BASE)
}

/// Se os componentes ficam mesmo claros com este tema instalado e esta chave: um tema claro sem a cor do fundo legível os
/// deixa escuros. É o que decide os ícones e a prévia.
pub fn lit(theme: &str, light_components: bool) -> bool {
    light(chosen(base_in(theme, &theme_dirs()), light_components))
}

/// O fundo dos componentes com o tema e o modo da config. É o único lugar que decide entre claro e escuro.
pub fn base(config: &Config) -> [u8; 3] {
    chosen(base_in(&effective_gtk_theme(config), &theme_dirs()), config.light_components)
}

/// De onde vem um CSS, para resolver os @import relativos dele.
enum Source {
    /// A pasta do arquivo.
    File(PathBuf),
    /// A "pasta" do recurso dentro do gtk.gresource do tema, com a barra no fim.
    Resource(String),
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// O CSS com cada linha @import trocada pelo que ela importa, para as definições valerem na ordem do GTK. O Arc e
/// outros temas só têm no gtk.css um @import para o gtk.gresource ao lado. O que não se acha (como o Adwaita, que
/// está dentro da libgtk) fica vazio.
fn expanded(css: &str, source: &Source, resource: Option<&gio::Resource>, depth: u8, read: &mut Read) -> String {
    let mut out = String::new();
    for line in css.lines() {
        let Some(rest) = line.trim().strip_prefix("@import") else {
            out.push_str(line);
            out.push('\n');
            continue;
        };
        let target = rest.trim().trim_start_matches("url(").trim_start_matches(['"', '\'']);
        let Some(target) = target.split(['"', '\'', ')']).next().filter(|t| !t.is_empty() && depth < 4) else {
            continue;
        };
        let inside = match (target.strip_prefix("resource://"), source) {
            (Some(path), _) => Some(path.to_string()),
            (None, Source::Resource(folder)) => Some(format!("{folder}{target}")),
            (None, Source::File(_)) => None,
        };
        let (found, next) = match (inside, source) {
            (Some(path), _) => {
                let folder = path[..path.rfind('/').map_or(0, |i| i + 1)].to_string();
                let data = resource.and_then(|r| r.lookup_data(&path, gio::ResourceLookupFlags::NONE).ok());
                (data.map(|data| text(&data)), Source::Resource(folder))
            }
            (None, Source::File(folder)) => {
                let file = folder.join(target);
                let next = Source::File(file.parent().unwrap_or(folder).to_path_buf());
                read.push((file.clone(), modified(&file)));
                (std::fs::read(&file).ok().map(|bytes| text(&bytes)), next)
            }
            (None, Source::Resource(_)) => continue,
        };
        if let Some(found) = found {
            out.push_str(&expanded(&found, &next, resource, depth + 1, read));
        }
    }
    out
}

/// Um `@define-color nome #rrggbb` do CSS, seguindo até alguns aliases (um ciclo dá None). Vale a última definição.
fn defined(css: &str, name: &str) -> Option<String> {
    let value = defined_value(css, name)?;
    let hex = value.strip_prefix('#')?;
    (hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit())).then(|| value.clone())
}

/// O valor como está escrito, seguindo os aliases.
fn defined_value(css: &str, name: &str) -> Option<String> {
    let mut name = name.to_string();
    for _ in 0..8 {
        let value = css.lines().rev().find_map(|line| {
            let rest = line.trim().strip_prefix("@define-color ")?.strip_prefix(&name)?;
            rest.strip_prefix(' ')?.split_once(';').map(|(value, _)| value.trim())
        })?;
        if let Some(alias) = value.strip_prefix('@') {
            name = alias.to_string();
            continue;
        }
        return Some(value.to_string());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_of(css: &str) -> Option<[u8; 3]> {
        base_of_theme(css, &[], &[])
    }

    /// Um tema com o gtk.css, outros arquivos ao lado dele e, se houver, um gtk.gresource com estes recursos.
    fn base_of_theme(css: &str, files: &[(&str, &str)], resources: &[(&str, &str)]) -> Option<[u8; 3]> {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let next = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("gtk-theme-{}-{next}", std::process::id()));
        std::fs::create_dir_all(dir.join("Tema/gtk-3.0")).unwrap();
        std::fs::write(dir.join("Tema/gtk-3.0/gtk.css"), css).unwrap();
        for (name, text) in files {
            std::fs::write(dir.join("Tema/gtk-3.0").join(name), text).unwrap();
        }
        if !resources.is_empty() {
            let mut xml = String::from("<gresources><gresource prefix=\"/tema\">");
            for (name, text) in resources {
                std::fs::write(dir.join(name), text).unwrap();
                xml.push_str(&format!("<file>{name}</file>"));
            }
            std::fs::write(dir.join("tema.xml"), xml + "</gresource></gresources>").unwrap();
            let target = dir.join("Tema/gtk-3.0/gtk.gresource");
            let status = std::process::Command::new("glib-compile-resources")
                .arg(format!("--sourcedir={}", dir.display()))
                .arg(format!("--target={}", target.display()))
                .arg(dir.join("tema.xml"))
                .status()
                .expect("glib-compile-resources");
            assert!(status.success());
        }
        let base = base_in("Tema", std::slice::from_ref(&dir));
        std::fs::remove_dir_all(dir).unwrap();
        base
    }

    #[test]
    fn with_snapd_desktop_integration_the_fallback_is_one_the_snaps_have() {
        let dir = std::env::temp_dir().join(format!("gtk-theme-snaps-{}", std::process::id()));
        let roots = [dir.join("snap"), dir.join("var-lib-snapd-snap")];
        std::fs::create_dir_all(dir.join("snap/snapd")).unwrap();
        assert!(!snap_integration_in(&roots), "só o snapd não pede o tema");
        std::fs::create_dir_all(dir.join("var-lib-snapd-snap/snapd-desktop-integration")).unwrap();
        assert!(snap_integration_in(&roots));
        assert_eq!(fallback_with(&|_| true, false), FALLBACK_THEME);
        assert_eq!(fallback_with(&|_| false, false), LAST_FALLBACK_THEME);
        assert_eq!(fallback_with(&|_| true, true), LAST_FALLBACK_THEME);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_dark_theme_gives_its_background() {
        assert_eq!(base_of("@define-color theme_bg_color #2E2E33;\n"), Some([46, 46, 51]));
    }

    #[test]
    fn an_alias_is_followed() {
        let css = "@define-color window_bg_color #222226;\n@define-color theme_bg_color @window_bg_color;\n";
        assert_eq!(base_of(css), Some([34, 34, 38]));
    }

    #[test]
    fn a_comment_after_the_colour_is_ignored() {
        assert_eq!(base_of("@define-color theme_bg_color #222226; /* escuro */\n"), Some([34, 34, 38]));
    }

    fn base_of_theme_named(name: &str, css: &str) -> Option<[u8; 3]> {
        let dir = std::env::temp_dir().join(format!("gtk-theme-named-{}-{name}", std::process::id()));
        std::fs::create_dir_all(dir.join(name).join("gtk-3.0")).unwrap();
        std::fs::write(dir.join(name).join("gtk-3.0/gtk.css"), css).unwrap();
        let base = base_in(name, std::slice::from_ref(&dir));
        std::fs::remove_dir_all(dir).unwrap();
        base
    }

    #[test]
    fn the_dark_components_keep_only_a_theme_that_serves_them() {
        let dir = std::env::temp_dir().join(format!("gtk-theme-dark-{}", std::process::id()));
        let theme = |name: &str, color: &str| {
            std::fs::create_dir_all(dir.join(name).join("gtk-3.0")).unwrap();
            std::fs::write(dir.join(name).join("gtk-3.0/gtk.css"), format!("@define-color theme_bg_color {color};\n")).unwrap();
        };
        theme("Mint-Y-Orange", "#f5f5f5");
        theme("Noite", "#222226"); // escuro, sem "Dark" no nome
        theme("Falso-Dark", "#f5f5f5"); // claro, com "Dark" no nome
        theme("Meio", "#808080");
        theme("adw-gtk3", "#fafafb");
        // O fundo escrito de outro jeito
        theme("Curta", "#222");
        theme("Funcao", "rgb(34, 34, 38)");
        theme("Nome", "black");
        theme("Curta-clara", "#eee");
        theme("Funcao-clara", "rgba(250, 250, 250, 1)");
        // Uma cor transparente não diz o fundo
        theme("Vidro", "rgba(0,0,0,0.05)");
        theme("Vidro-por-cento", "rgba(0, 0, 0, 5%)");
        theme("Vidro-hex", "#00000000");
        theme("Quase-opaca", "rgba(34, 34, 38, 0.97)");
        theme("Opaca-hex", "#222226ff");
        let keeps = |name: &str| keeps_for_dark(name, 24, std::slice::from_ref(&dir));
        // Antes do 4.20, o GTK não entende o @media em que o adw-gtk3 guarda o escuro
        assert!(!keeps_for_dark("adw-gtk3", 18, &[]));
        assert!(!keeps_for_dark("adw-gtk3-dark", 18, &[]));
        assert!(keeps("Noite"), "um tema escuro fica");
        assert!(!keeps("Mint-Y-Orange"));
        assert!(!keeps("Falso-Dark"), "o nome não vale: a cor do fundo, sim");
        assert!(!keeps("Meio"), "sem saber se é escuro, o Adwaita");
        assert!(!keeps("Nao-existe"));
        for name in ["Curta", "Funcao", "Nome"] {
            assert!(keeps(name), "{name}");
        }
        assert!(!keeps("Curta-clara"));
        assert!(!keeps("Funcao-clara"));
        for name in ["Vidro", "Vidro-por-cento", "Vidro-hex"] {
            assert!(!keeps(name), "{name}");
        }
        assert!(keeps("Quase-opaca") && keeps("Opaca-hex"));
        // Os que seguem o prefer-dark: o adw-gtk3 (claro) e os de dentro da libgtk
        for name in ["adw-gtk3", "adw-gtk3-dark", "Adwaita", "Adwaita-dark", "Default", "HighContrast", "HighContrastInverse"] {
            assert!(keeps(name), "{name}");
        }
        assert!(!keeps("Adwaita-Meu"), "um tema de terceiros com o começo do nome não é o Adwaita");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_background_inside_the_theme_resource_is_found() {
        // O Arc: o gtk.css só importa, e as cores estão no gtk.gresource
        let css = "@import url(\"resource:///tema/main.css\");\n";
        let resources = [("main.css", "@define-color theme_bg_color #383C4A;\n")];
        assert_eq!(base_of_theme(css, &[], &resources), Some([56, 60, 74]));
    }

    #[test]
    fn adwaita_needs_no_folder_to_be_the_theme() {
        // Vem dentro da libgtk: os apps e os componentes usam o mesmo, sem cair no de reserva
        assert!(usable("Adwaita", |_| false));
        assert!(!usable("Arc", |_| false));
        assert!(usable("Arc", |_| true));
    }

    #[test]
    fn imports_are_followed_in_their_order() {
        let files = [("cores.css", "@define-color theme_bg_color #383c4a;\n")];
        assert_eq!(base_of_theme("@import url(\"cores.css\");", &files, &[]), Some([56, 60, 74]));
        let css = "@import 'cores.css';\n@define-color theme_bg_color #222226;\n";
        assert_eq!(base_of_theme(css, &files, &[]), Some([34, 34, 38]));
        // Dentro do recurso, o caminho relativo é o do próprio recurso
        let resources = [("main.css", "@import url(\"mais.css\");"), ("mais.css", "@define-color theme_bg_color #222226;")];
        assert_eq!(base_of_theme("@import url(\"resource:///tema/main.css\");", &[], &resources), Some([34, 34, 38]));
    }

    #[test]
    fn an_import_that_loops_or_is_missing_gives_nothing() {
        let files = [("volta.css", "@import url(\"gtk.css\");")];
        assert_eq!(base_of_theme("@import url(\"volta.css\");", &files, &[]), None);
        assert_eq!(base_of_theme("@import url(\"nao-existe.css\");", &[], &[]), None);
    }

    #[test]
    fn a_change_in_an_imported_file_is_seen() {
        let dir = std::env::temp_dir().join(format!("gtk-theme-cache-{}", std::process::id()));
        let theme = dir.join("Tema/gtk-3.0");
        std::fs::create_dir_all(&theme).unwrap();
        std::fs::write(theme.join("gtk.css"), "@import url(\"cores.css\");\n").unwrap();
        std::fs::write(theme.join("cores.css"), "@define-color theme_bg_color #222226;\n").unwrap();
        assert_eq!(base_in("Tema", std::slice::from_ref(&dir)), Some([34, 34, 38]));
        std::fs::write(theme.join("cores.css"), "@define-color theme_bg_color #111111;\n").unwrap();
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
        std::fs::File::options().write(true).open(theme.join("cores.css")).unwrap().set_modified(later).unwrap();
        assert_eq!(base_in("Tema", std::slice::from_ref(&dir)), Some([17, 17, 17]));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_mid_tone_keeps_the_usual_background() {
        // Sobre ele, o texto apagado ficaria tão claro quanto o principal
        assert_eq!(base_of("@define-color theme_bg_color #5a5a5a;"), None);
        assert_eq!(base_of("@define-color theme_bg_color #383c4a;"), Some([56, 60, 74]));
    }

    #[test]
    fn a_light_background_is_found_too() {
        assert_eq!(base_of("@define-color theme_bg_color #f6f5f4;"), Some([246, 245, 244]));
    }

    #[test]
    fn the_built_in_light_adwaita_is_light() {
        // O gtk.css dele (gnome-themes-extra) só importa um recurso de dentro da libgtk, que não se lê
        let builtin = "@import url(\"resource:///org/gtk/libgtk/theme/Adwaita/gtk-contained.css\");";
        assert_eq!(base_of_theme_named("Adwaita", builtin), Some([246, 245, 244]));
        assert_eq!(base_of_theme_named("Adwaita-dark", builtin), None);
        assert_eq!(base_in("Adwaita", &[]), Some([246, 245, 244]));
    }

    #[test]
    fn high_contrast_has_its_known_light_background() {
        // Como o Adwaita: o gtk.css dele não define a cor
        let builtin = "@import url(\"resource:///org/gtk/libgtk/theme/Adwaita/gtk-contained.css\");";
        assert_eq!(base_of_theme_named("HighContrast", builtin), Some([255, 255, 255]));
        assert_eq!(base_of_theme_named("HighContrastInverse", builtin), None);
    }

    #[test]
    fn a_light_theme_reaches_the_components_only_in_the_light_mode() {
        let light = Some([246, 245, 244]);
        // Misto (o de quem atualiza, sem a chave): componentes escuros
        assert_eq!(chosen(light, false), crate::tokens::BASE);
        assert_eq!(chosen(light, true), [246, 245, 244]);
        // Com um tema escuro a chave não muda nada; sem cor legível, o de sempre
        for key in [false, true] {
            assert_eq!(chosen(Some([34, 34, 38]), key), [34, 34, 38]);
            assert_eq!(chosen(None, key), crate::tokens::BASE);
        }
    }

    #[test]
    fn an_unreadable_background_gives_nothing() {
        for css in [
            "@define-color theme_bg_color shade(#222226, 1.2);",
            "@define-color theme_bg_color @theme_bg_color;",
            "@define-color theme_bg_color @nao_existe;",
            "@import url(\"resource:///org/gtk/libgtk/theme/Adwaita/gtk-contained.css\");",
        ] {
            assert_eq!(base_of(css), None, "{css}");
        }
    }
}
