//! A prévia: uma miniatura do desktop, com a barra, uma janela nas cores do tema e as pastas na cor. O
//! `Preview` do `sway-theme-app` em Python, desenhado com cairo.
use std::cell::RefCell;
use std::collections::HashMap;
use std::f64::consts::PI;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{cairo, gdk_pixbuf, pango};
use swaydesk_common::config::{self, channels, contrast_with_white, mix, Config};
use swaydesk_common::i18n::tr;
use swaydesk_theme::desktop as dc;
use swaydesk_theme::families::Style;
use swaydesk_theme::{papirus as sp, wallpaper_accent as wa};

/// O contraste com o branco acima do qual o fundo é claro (o MID_GREY_CONTRAST do sway_themes)
const MID_GREY_CONTRAST: f64 = 4.58;

pub fn set_rgb(cr: &cairo::Context, color: &str) {
    let [r, g, b] = if color.len() == 7 && color.starts_with('#') { channels(color) } else { [0, 0, 0] };
    cr.set_source_rgb(r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0);
}

/// O texto sobre o destaque, como na barra.
pub fn on_accent(accent: &str) -> String {
    config::palette(&Config { accent: accent.to_string(), ..Default::default() }).on_accent
}

/// As cores da prévia dos temas que não as expõem no CSS (Adwaita, Yaru): as do Adwaita.
fn fallback(style: Style, key: &str) -> &'static str {
    match (style, key) {
        (Style::Light, "bg") => "#fafafa",
        (Style::Light, "fg") => "#2e3436",
        (Style::Light, _) => "#ffffff",
        (Style::Dark, "bg") => "#353535",
        (Style::Dark, "fg") => "#eeeeec",
        (Style::Dark, _) => "#2d2d2d",
    }
}

/// O fundo, o texto e a base do tema: os do gtk.css, ou os do Adwaita no estilo.
pub fn theme_colors(theme: Option<&str>, style: Style) -> HashMap<&'static str, String> {
    let read = |name: &str| theme.and_then(|t| dc::theme_color(t, name));
    let mut found: HashMap<&'static str, Option<String>> =
        [("bg", read("theme_bg_color")), ("fg", read("theme_fg_color")), ("base", read("theme_base_color"))].into_iter().collect();
    if found["fg"].is_none() {
        // O Mint-Y não define o texto em hexadecimal
        if let Some(bg) = found["bg"].clone() {
            found.insert("fg", Some(if contrast_with_white(&bg) > MID_GREY_CONTRAST { "#dadada" } else { "#303030" }.to_string()));
        }
    }
    found.into_iter().map(|(key, value)| (key, value.unwrap_or_else(|| fallback(style, key).to_string()))).collect()
}

/// O que uma miniatura mostra.
#[derive(Clone, PartialEq)]
pub struct Look {
    pub theme: Option<String>,
    pub style: Style,
    /// O modo Claro: barra, dock e popup também claros
    pub light: bool,
    pub accent: String,
    pub color: String,
    /// Os ícones que vão valer: as pastas e a dock são as deles (as pastas do Papirus, na cor)
    pub icons: String,
}

impl Default for Look {
    fn default() -> Look {
        Look { theme: None, style: Style::Dark, light: false, accent: "#16a085".into(), color: "teal".into(), icons: String::new() }
    }
}

/// O que as miniaturas dividem: o papel de parede, as cores dos temas e os ícones já lidos. Cada um só é lido quando
/// uma miniatura visível é desenhada: muitos temas não atrasam a abertura.
#[derive(Default)]
pub struct Art {
    /// Com o carimbo do arquivo (mudança, tamanho): um papel trocado é relido
    wallpaper: RefCell<Option<(Option<(std::time::SystemTime, u64)>, Option<gdk_pixbuf::Pixbuf>)>>,
    palettes: RefCell<HashMap<(Option<String>, Style), HashMap<&'static str, String>>>,
    /// Um por tema de ícones: criar um lê o tema inteiro do disco
    themes: RefCell<HashMap<String, gtk4::IconTheme>>,
    icons: RefCell<HashMap<(String, String, String), Option<gdk_pixbuf::Pixbuf>>>,
}

impl Art {
    /// O papel ou os ícones mudaram por fora: lê de novo no próximo desenho.
    pub fn forget(&self) {
        self.wallpaper.take();
        self.icons.borrow_mut().clear();
        self.themes.borrow_mut().clear();
        self.palettes.borrow_mut().clear();
    }

    fn wallpaper(&self) -> Option<gdk_pixbuf::Pixbuf> {
        let path = wa::wallpaper();
        let stamp = std::fs::metadata(&path).ok().and_then(|m| Some((m.modified().ok()?, m.len())));
        let mut cache = self.wallpaper.borrow_mut();
        if cache.as_ref().is_none_or(|(seen, _)| *seen != stamp) {
            *cache = Some((stamp, gdk_pixbuf::Pixbuf::from_file_at_size(&path, 960, 960).ok()));
        }
        cache.as_ref().and_then(|(_, pixbuf)| pixbuf.clone())
    }

    fn colors(&self, theme: Option<&str>, style: Style) -> HashMap<&'static str, String> {
        self.palettes.borrow_mut().entry((theme.map(str::to_string), style)).or_insert_with(|| theme_colors(theme, style)).clone()
    }

    /// Um ícone da miniatura, a ICON px: "folder" (com as variantes das pastas, na cor) e os apps da dock.
    pub fn icon(&self, area: &gtk4::DrawingArea, look: &Look, name: &str) -> Option<gdk_pixbuf::Pixbuf> {
        let key = icon_key(&look.icons, &look.color, name);
        self.icons.borrow_mut().entry(key).or_insert_with(|| icon(area, &self.themes, &look.icons, &look.color, name)).clone()
    }
}

/// A dock e as amostras de ícones
pub const APPS: [&str; 5] = ["folder", "firefox", "accessories-text-editor", "utilities-terminal", "preferences-system"];

/// O lado em que os ícones são lidos; a cena os reduz.
const ICON: i32 = 64;

/// A altura em que a cena é desenhada; a largura acompanha a do widget.
const HEIGHT: f64 = 340.0;

pub struct Preview {
    pub area: gtk4::DrawingArea,
    look: Rc<RefCell<Look>>,
}

impl Preview {
    /// Uma miniatura da área de trabalho, desenhada aqui (nenhum tema GTK é carregado no processo). `popup`: a
    /// prévia grande, com um popup aberto.
    pub fn new(art: &Rc<Art>, width: i32, height: i32, popup: bool) -> Rc<Preview> {
        let area = gtk4::DrawingArea::new();
        area.set_content_width(width);
        area.set_content_height(height);
        let look = Rc::new(RefCell::new(Look::default()));
        let (art, shown) = (art.clone(), Rc::downgrade(&look));
        area.set_draw_func(move |area, cr, width, height| {
            let Some(look) = shown.upgrade() else { return };
            let scale = height as f64 / HEIGHT;
            cr.scale(scale, scale);
            draw(area, cr, width as f64 / scale, &art, &look.borrow(), popup);
        });
        Rc::new(Preview { area, look })
    }

    pub fn set(&self, look: Look) {
        if *self.look.borrow() != look {
            *self.look.borrow_mut() = look;
        }
        self.area.queue_draw();
    }
}

/// O ícone: a pasta com os ícones Papirus (ou sem saber quais) na cor; o resto do tema de ícones escolhido, ou do em
/// uso quando ele não o tem.
fn icon(area: &gtk4::DrawingArea, themes: &RefCell<HashMap<String, gtk4::IconTheme>>, icons: &str, color: &str, name: &str) -> Option<gdk_pixbuf::Pixbuf> {
    let load = |path: std::path::PathBuf| gdk_pixbuf::Pixbuf::from_file_at_size(path, ICON, ICON).ok();
    let known = !(icons.is_empty() || icons == "?");
    let papirus = papirus(icons);
    if papirus && name.starts_with("folder") {
        let kind = name.strip_prefix("folder").unwrap_or_default();
        let file = sp::theme_dir("Papirus").map(|d| d.join("64x64/places").join(format!("folder-{color}{kind}.svg")));
        if let Some(pixbuf) = file.and_then(load) {
            return Some(pixbuf);
        }
    }
    let used = gtk4::IconTheme::for_display(&area.display());
    let chosen = known.then(|| {
        let wanted = if papirus { "Papirus" } else { icons };
        let mut themes = themes.borrow_mut();
        themes
            .entry(wanted.to_string())
            .or_insert_with(|| {
                let theme = gtk4::IconTheme::new();
                theme.set_theme_name(Some(wanted));
                theme
            })
            .clone()
    });
    let theme = chosen.filter(|t| t.has_icon(name)).unwrap_or(used);
    // Uma pasta de um tipo que o tema não tem: a comum
    let name = if theme.has_icon(name) || !name.starts_with("folder-") { name } else { "folder" };
    let found = theme.lookup_icon(name, &[], ICON, 1, gtk4::TextDirection::None, gtk4::IconLookupFlags::empty());
    load(found.file()?.path()?)
}

fn paint(cr: &cairo::Context, pixbuf: Option<gdk_pixbuf::Pixbuf>, x: f64, y: f64, size: f64) {
    let Some(pixbuf) = pixbuf else { return };
    let _ = cr.save();
    cr.translate(x, y);
    let scale = size / pixbuf.width().max(pixbuf.height()) as f64;
    cr.scale(scale, scale);
    cr.set_source_pixbuf(&pixbuf, 0.0, 0.0);
    let _ = cr.paint();
    let _ = cr.restore();
}

fn rounded(cr: &cairo::Context, x: f64, y: f64, width: f64, height: f64, radius: f64) {
    cr.new_sub_path();
    cr.arc(x + width - radius, y + radius, radius, -PI / 2.0, 0.0);
    cr.arc(x + width - radius, y + height - radius, radius, 0.0, PI / 2.0);
    cr.arc(x + radius, y + height - radius, radius, PI / 2.0, PI);
    cr.arc(x + radius, y + radius, radius, PI, 3.0 * PI / 2.0);
    cr.close_path();
}

/// O texto da cena, em pixels dela: é um desenho, e a escala de texto do sistema não o aumenta.
fn scene_text(area: &gtk4::DrawingArea, text: &str, size: u32, bold: bool) -> pango::Layout {
    let layout = area.create_pango_layout(Some(text));
    let mut description = pango::FontDescription::from_string(if bold { "Sans Bold" } else { "Sans" });
    description.set_absolute_size(f64::from(size) * 96.0 / 72.0 * f64::from(pango::SCALE));
    layout.set_font_description(Some(&description));
    layout
}

fn text_width(area: &gtk4::DrawingArea, text: &str, size: u32, bold: bool) -> f64 {
    f64::from(scene_text(area, text, size, bold).pixel_size().0)
}

#[allow(clippy::too_many_arguments)]
fn text(area: &gtk4::DrawingArea, cr: &cairo::Context, x: f64, y: f64, text: &str, color: &str, size: u32, bold: bool) {
    let layout = scene_text(area, text, size, bold);
    set_rgb(cr, color);
    cr.move_to(x, y);
    pangocairo::functions::show_layout(cr, &layout);
}

fn fill(cr: &cairo::Context, color: &str) {
    set_rgb(cr, color);
    let _ = cr.fill();
}

/// O papel de parede cobrindo a cena; sem ele, um degradê.
fn background(cr: &cairo::Context, width: f64, art: &Art) {
    match art.wallpaper() {
        Some(wall) => {
            let scale = (width / wall.width() as f64).max(HEIGHT / wall.height() as f64);
            let _ = cr.save();
            cr.translate((width - wall.width() as f64 * scale) / 2.0, (HEIGHT - wall.height() as f64 * scale) / 2.0);
            cr.scale(scale, scale);
            cr.set_source_pixbuf(&wall, 0.0, 0.0);
            let _ = cr.paint();
            let _ = cr.restore();
        }
        None => {
            let gradient = cairo::LinearGradient::new(0.0, 0.0, width, HEIGHT);
            gradient.add_color_stop_rgb(0.0, 0.23, 0.37, 0.54);
            gradient.add_color_stop_rgb(0.55, 0.43, 0.35, 0.55);
            gradient.add_color_stop_rgb(1.0, 0.78, 0.41, 0.42);
            let _ = cr.set_source(&gradient);
            let _ = cr.paint();
        }
    }
}

/// A cena: o papel de parede, a barra, uma janela, a dock e, na prévia grande, um popup.
fn draw(area: &gtk4::DrawingArea, cr: &cairo::Context, width: f64, art: &Art, look: &Look, popup: bool) {
    let colors = art.colors(look.theme.as_deref(), look.style);
    let (bg, fg, base) = (colors["bg"].as_str(), colors["fg"].as_str(), colors["base"].as_str());
    let accent = look.accent.as_str();
    let on = on_accent(accent);
    let dark = look.style == Style::Dark;
    let light = look.light && !dark;
    let (shell, ink, card) = if light { ("#ebebeb", "#303030", "#ffffff") } else { ("#1d1d20", "#dadada", "#2c2c30") };
    rounded(cr, 0.0, 0.0, width, HEIGHT, 14.0);
    cr.clip();
    background(cr, width, art);
    // A barra
    cr.rectangle(0.0, 0.0, width, 26.0);
    fill(cr, shell);
    for index in 0..3 {
        let x = 8.0 + index as f64 * 28.0;
        if index == 0 {
            rounded(cr, x, 4.0, 22.0, 18.0, 5.0);
            fill(cr, accent);
        }
        text(area, cr, x + 8.0, 5.0, &(index + 1).to_string(), if index == 0 { &on } else { ink }, 8, false);
    }
    text(area, cr, width / 2.0 - 18.0, 5.0, "12:00", ink, 8, false);
    for index in 0..3 {
        cr.arc(width - 14.0 - index as f64 * 16.0, 13.0, 4.5, 0.0, 2.0 * PI);
        fill(cr, ink);
    }
    // A janela
    let (wx, wy, ww, wh) = (width * 0.05, 46.0, width * if popup { 0.63 } else { 0.90 }, HEIGHT - 110.0);
    rounded(cr, wx + 2.0, wy + 4.0, ww, wh, 10.0);
    cr.set_source_rgba(0.0, 0.0, 0.0, 0.25);
    let _ = cr.fill();
    let _ = cr.save();
    rounded(cr, wx, wy, ww, wh, 10.0);
    cr.clip();
    cr.rectangle(wx, wy, ww, wh);
    fill(cr, base);
    let places = [tr("Home"), tr("Documents"), tr("Downloads")];
    let side = side_width(ww, places.iter().map(|p| text_width(area, p, 9, false)).fold(0.0, f64::max));
    cr.rectangle(wx, wy, ww, 30.0);
    fill(cr, bg);
    cr.rectangle(wx, wy + 30.0, side, wh - 30.0);
    fill(cr, bg);
    let _ = cr.restore();
    let title = tr("Documents");
    text(area, cr, wx + (ww - text_width(area, &title, 9, true)) / 2.0, wy + 7.0, &title, fg, 9, true);
    for (index, label) in places.iter().enumerate() {
        let ry = wy + 40.0 + index as f64 * 25.0;
        if index == 1 {
            rounded(cr, wx + 6.0, ry - 3.0, side - 12.0, 22.0, 5.0);
            fill(cr, accent);
        }
        text(area, cr, wx + 14.0, ry, label, if index == 1 { &on } else { fg }, 9, false);
    }
    let content = wx + side + 18.0;
    let folders = [("folder-documents", tr("Documents")), ("folder-music", tr("Music")), ("folder-pictures", tr("Pictures"))];
    let widest = folders.iter().map(|(_, label)| text_width(area, label, 8, false)).fold(0.0, f64::max);
    let step = (widest + 14.0).max(82.0);
    for (index, (name, label)) in folders.iter().enumerate() {
        let x = content + index as f64 * step;
        if x + 56.0_f64.max(widest) > wx + ww {
            break;
        }
        paint(cr, art.icon(area, look, name), x, wy + 42.0, 56.0);
        text(area, cr, x + 2.0, wy + 102.0, label, fg, 8, false);
    }
    // Um botão de ação e um interruptor
    let by = wy + wh - 40.0;
    let apply = tr("Apply");
    let button = (text_width(area, &apply, 9, false) + 36.0).max(82.0);
    rounded(cr, content, by, button, 26.0, 6.0);
    fill(cr, accent);
    text(area, cr, content + 18.0, by + 5.0, &apply, &on, 9, false);
    rounded(cr, content + button + 12.0, by + 4.0, 38.0, 18.0, 9.0);
    fill(cr, accent);
    cr.arc(content + button + 41.0, by + 13.0, 7.0, 0.0, 2.0 * PI);
    fill(cr, "#ffffff");
    if popup {
        let labels = [tr("Speakers"), tr("Headphones")];
        let widest = labels.iter().map(|label| text_width(area, label, 8, false)).fold(0.0, f64::max);
        let pw = (width * 0.26).max(widest + 40.0);
        let px = width * 0.98 - pw;
        rounded(cr, px, 36.0, pw, 100.0, 10.0);
        fill(cr, shell);
        text(area, cr, px + 12.0, 44.0, &tr("Output"), ink, 9, false);
        rounded(cr, px + 12.0, 66.0, pw - 24.0, 4.0, 2.0);
        fill(cr, &mix(shell, ink, 0.25));
        rounded(cr, px + 12.0, 66.0, (pw - 24.0) * 0.7, 4.0, 2.0);
        fill(cr, accent);
        rounded(cr, px + 8.0, 78.0, pw - 16.0, 50.0, 7.0);
        fill(cr, card);
        rounded(cr, px + 12.0, 82.0, pw - 24.0, 20.0, 5.0);
        fill(cr, accent);
        text(area, cr, px + 20.0, 85.0, &labels[0], &on, 8, false);
        text(area, cr, px + 20.0, 107.0, &labels[1], ink, 8, false);
    }
    // A dock
    let dock = APPS.len() as f64 * 40.0 + 10.0;
    let x = (width - dock) / 2.0;
    rounded(cr, x, HEIGHT - 52.0, dock, 44.0, 12.0);
    fill(cr, shell);
    for (index, name) in APPS.iter().enumerate() {
        paint(cr, art.icon(area, look, name), x + 9.0 + index as f64 * 40.0, HEIGHT - 46.0, 32.0);
    }
}

/// Os ícones do Papirus: sem um tema conhecido (vazio ou "?"), também.
fn papirus(icons: &str) -> bool {
    icons.is_empty() || icons == "?" || sp::is_papirus(icons)
}

/// Só as pastas do Papirus mudam com a cor: os outros ícones são lidos uma vez.
fn icon_key(icons: &str, color: &str, name: &str) -> (String, String, String) {
    let color = if papirus(icons) && name.starts_with("folder") { color } else { "" };
    (icons.to_string(), color.to_string(), name.to_string())
}

/// A largura da barra lateral da janela desenhada: cabe o rótulo mais largo, sem passar da metade da janela.
fn side_width(window: f64, widest: f64) -> f64 {
    (window * 0.27).min(140.0).max(widest + 28.0).min(window * 0.5)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sidebar_holds_its_widest_label() {
        assert_eq!(side_width(400.0, 40.0), 108.0);
        // "Carpeta personal" não cabe nos 27%
        assert_eq!(side_width(300.0, 100.0), 128.0);
        assert_eq!(side_width(300.0, 400.0), 150.0);
    }

    #[test]
    fn only_the_papirus_folders_are_read_again_for_each_color() {
        // Cada cor nova relia todos os ícones, com um tema de ícones novo para cada um: a janela parava
        assert_eq!(icon_key("Papirus", "red", "firefox"), icon_key("Papirus", "blue", "firefox"));
        assert_eq!(icon_key("Yaru", "red", "folder"), icon_key("Yaru", "blue", "folder"));
        assert_ne!(icon_key("Papirus", "red", "folder"), icon_key("Papirus", "blue", "folder"));
        assert_ne!(icon_key("?", "red", "folder-music"), icon_key("?", "blue", "folder-music"));
    }

    #[test]
    fn a_theme_without_colors_uses_adwaita() {
        let colors = theme_colors(None, Style::Dark);
        assert_eq!((colors["bg"].as_str(), colors["fg"].as_str(), colors["base"].as_str()), ("#353535", "#eeeeec", "#2d2d2d"));
        assert_eq!(theme_colors(None, Style::Light)["bg"], "#fafafa");
    }
}
