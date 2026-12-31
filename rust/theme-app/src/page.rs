//! A página do Tema do Desktop, a mesma na janela do app (swaydesk-theme-app) e no painel Aparência da Central
//! de Configurações. Na janela, o Aplicar e o Voltar ficam na barra de título, e o Esc com a busca vazia fecha;
//! no painel, numa linha acima do conteúdo, e o Esc só limpa a busca.
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::rc::{Rc, Weak};
use std::time::Duration;

use crate::choice::{Choice, Custom};
use crate::pending::{Group, Wait};
use crate::{choice, columns, components, cursor, effects, layout, outside, plan, preview};
use gtk4::prelude::*;
use gtk4::{gdk, gio, glib, pango};
use swaydesk_common::config::{self, load_config, papirus_color, Config, PAPIRUS_COLORS};
use swaydesk_common::i18n::tr;
use swaydesk_common::tokens;
use swaydesk_theme::families::{self as sf, Family, Style};
use swaydesk_theme::themes::{self as st, Theme};
use swaydesk_theme::icon_themes::{self as it, IconTheme};
use swaydesk_theme::{desktop as dc, fill, fill_one, papirus as sp, wallpaper_accent as wa};

const SWATCH: i32 = 30;
const INFO_SECONDS: u32 = 8;
/// O domínio do log de depuração (G_MESSAGES_DEBUG=swaydesk-theme-app)
const LOG: &str = "swaydesk-theme-app";
/// O lado de cada ícone da faixa e o espaço entre eles
const STRIP_ICON: i32 = 16;
const STRIP_GAP: i32 = 4;
/// A faixa de ícones de cada tema na lista: os mais diferentes entre os temas, a pasta primeiro
const ICON_STRIP: [&str; 5] = ["folder", "user-home", "text-x-generic", "utilities-terminal", "preferences-system"];
const CSS: &str = r#"
.theme-page .theme-section { font-weight: bold; margin-top: 10px; }
.theme-card, .theme-cards > flowboxchild, .theme-modes > button { background-color: alpha(white, 0.05); border: 1px solid alpha(currentColor, 0.10); border-radius: $r-panel; }
.theme-light .theme-card, .theme-light .theme-cards > flowboxchild, .theme-light .theme-modes > button { background-color: white; }
.theme-card { padding: 10px 14px; }
.theme-cards > flowboxchild { padding: 7px; }
.theme-modes > button { padding: 8px; background-image: none; }
.theme-columns > flowboxchild, .theme-cards { padding: 0; margin: 0; }
/* As colunas não se clicam: sem o realce do mouse */
.theme-columns > flowboxchild:hover, .theme-columns > flowboxchild:active { background: transparent; box-shadow: none; }
.theme-swatches flowboxchild { padding: 2px; border-radius: 999px; }
.theme-swatches > flowboxchild:selected:selected { background: transparent; }
.theme-swatches.theme-auto { opacity: 0.45; }
.theme-summary { padding: 8px 20px; border-top: 1px solid alpha(currentColor, 0.12); }
"#;
/// O modo marcado e o tema escolhido com um contorno no destaque: a miniatura fica como é. Depois do
/// config::accent_css, que define o @accent (o mesmo provider).
const CHOSEN_CSS: &str = "
button.theme-link, button.theme-link label { color: @accent; }
/* Aberto, sem o fundo de botão marcado (no Claro e no Misto ficava um cinza pesado) */
button.theme-link:checked { background: transparent; box-shadow: none; }
.theme-cursor button:checked { background: transparent; box-shadow: 0 0 0 2px @accent; }
.theme-modes > button:checked:not(:disabled) { box-shadow: 0 0 0 3px @accent; border-color: transparent; }
.theme-cards > flowboxchild:selected { box-shadow: 0 0 0 3px @accent; border-color: transparent; background-color: alpha(white, 0.05); color: inherit; }
.theme-light .theme-cards > flowboxchild:selected { background-color: white; }
";

/// O círculo da cor, com uma marca quando é a escolhida.
fn swatch(name: &str) -> (gtk4::FlowBoxChild, gtk4::DrawingArea) {
    let color = papirus_color(name).unwrap_or(config::DEFAULT_ACCENT).to_string();
    let (child, area) = swatch_of(Rc::new(RefCell::new(color)));
    let text = format!("{} · {}", choice::color_label(name), papirus_color(name).unwrap_or_default());
    child.set_tooltip_text(Some(&text));
    // A dica é só a descrição; o nome para o leitor de tela vai à parte
    child.update_property(&[gtk4::accessible::Property::Label(&text)]);
    (child, area)
}

/// O círculo de uma cor que pode mudar (a amostra da cor própria).
fn swatch_of(color: Rc<RefCell<String>>) -> (gtk4::FlowBoxChild, gtk4::DrawingArea) {
    let child = gtk4::FlowBoxChild::new();
    let area = gtk4::DrawingArea::new();
    area.set_content_width(SWATCH);
    area.set_content_height(SWATCH);
    let weak_child = child.downgrade();
    area.set_draw_func(move |area, cr, width, height| {
        let color = color.borrow().clone();
        let (x, y) = (width as f64 / 2.0, height as f64 / 2.0);
        let radius = (width.min(height) as f64) / 2.0 - 3.0;
        let selected = weak_child.upgrade().is_some_and(|c| c.is_selected());
        let fg = area.color();
        cr.arc(x, y, radius, 0.0, std::f64::consts::TAU);
        preview::set_rgb(cr, &color);
        let _ = cr.fill_preserve();
        cr.set_source_rgba(fg.red() as f64, fg.green() as f64, fg.blue() as f64, 0.25);
        cr.set_line_width(1.0);
        let _ = cr.stroke();
        if selected {
            cr.arc(x, y, radius + 2.0, 0.0, std::f64::consts::TAU);
            cr.set_source_rgba(fg.red() as f64, fg.green() as f64, fg.blue() as f64, 0.9);
            cr.set_line_width(2.0);
            let _ = cr.stroke();
            preview::set_rgb(cr, &preview::on_accent(&color));
            cr.set_line_width(2.2);
            cr.move_to(x - radius * 0.38, y + radius * 0.02);
            cr.line_to(x - radius * 0.08, y + radius * 0.32);
            cr.line_to(x + radius * 0.42, y - radius * 0.3);
            let _ = cr.stroke();
        }
    });
    child.set_child(Some(&area));
    (child, area)
}

/// Um cartão de tema: uma família ou um tema de fora delas, com a miniatura nas cores dele.
struct Card {
    child: gtk4::FlowBoxChild,
    family: Option<Family>,
    theme: Option<Theme>,
    label: String,
    /// Os nomes que a busca procura: o do cartão e os das variantes
    names: Vec<String>,
    preview: Rc<preview::Preview>,
    caption: gtk4::Label,
    /// A posição na lista sem o tema em uso na frente
    at: usize,
}

impl Card {
    fn new(art: &Rc<preview::Art>, family: Option<Family>, theme: Option<Theme>) -> Card {
        let label = family.as_ref().map(|f| f.name.clone()).or_else(|| theme.as_ref().map(|t| t.name.clone())).unwrap_or_default();
        let mut names = vec![label.clone()];
        if let Some(f) = &family {
            names.extend(f.variants.iter().map(|v| v.theme.clone()));
        }
        let content = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
        let preview = preview::Preview::new(art, 176, 104, false);
        content.append(&preview.area);
        let name = gtk4::Label::new(Some(&label));
        name.set_xalign(0.0);
        name.set_ellipsize(pango::EllipsizeMode::End);
        name.set_max_width_chars(20);
        name.add_css_class("heading");
        content.append(&name);
        let caption = gtk4::Label::new(None);
        caption.set_xalign(0.0);
        caption.set_ellipsize(pango::EllipsizeMode::End);
        caption.set_max_width_chars(20);
        caption.add_css_class("dim-label");
        content.append(&caption);
        let child = gtk4::FlowBoxChild::new();
        child.set_child(Some(&content));
        Card { child, family, theme, label, names, preview, caption, at: 0 }
    }

    fn has_style(&self, style: Style) -> bool {
        self.family.as_ref().map_or_else(|| self.theme.as_ref().is_some_and(|t| sf::style_of(t) == style), |f| f.has_style(style))
    }

    fn set_current(&self, current: bool) {
        let styles = match (self.has_style(Style::Light), self.has_style(Style::Dark)) {
            (true, true) => tr("Light and dark"),
            (true, false) => tr("Light only"),
            _ => tr("Dark only"),
        };
        let caption = if current { format!("✓ {}", tr("In use")) } else { styles.clone() };
        self.caption.set_text(&caption);
        // O nome do cartão para o leitor de tela: a miniatura não diz nada
        let name = if current { format!("{}, {styles}, {}", self.label, tr("In use")) } else { format!("{}, {styles}", self.label) };
        self.child.update_property(&[gtk4::accessible::Property::Label(&name)]);
    }
}

pub(crate) struct Page {
    /// O conteúdo inteiro: o filho da janela do app, ou o painel da Central
    pub(crate) root: gtk4::Box,
    /// A janela do app; nenhuma no painel
    window: Option<gtk4::ApplicationWindow>,
    /// O CSS da página, tirado do display quando ela some (a Central continua aberta)
    provider: gtk4::CssProvider,
    me: Weak<Page>,
    choice: RefCell<Choice>,
    themes: RefCell<HashMap<String, Theme>>,
    papirus: Cell<bool>,
    colors: Vec<String>,
    config: RefCell<Config>,
    /// A lupa da busca na cor de destaque (config::accent_css): recarregado a cada leitura do config
    accent_provider: gtk4::CssProvider,
    /// O tema da config, que pode não estar instalado
    wanted: RefCell<String>,
    /// O tema em uso
    current: RefCell<String>,
    current_color: RefCell<String>,
    /// O accent_auto em uso
    current_auto: Cell<bool>,
    note: RefCell<Option<String>>,
    /// Sem tema aplicado (um Sway puro): a página mostra os padrões, e a dica diz isso (st::unapplied_note)
    unapplied: RefCell<Option<String>>,
    icons_cache: RefCell<HashMap<String, String>>,
    applying: Cell<bool>,
    /// Evita que os sinais disparem de volta enquanto a janela é posta de acordo com a escolha
    updating: Cell<bool>,
    info_stamp: Cell<u64>,
    hide_source: RefCell<Option<glib::SourceId>>,
    config_changed: RefCell<Option<glib::SourceId>>,
    settings_handler: RefCell<Option<glib::SignalHandlerId>>,
    monitor: RefCell<Option<gio::FileMonitor>>,
    apply_button: gtk4::Button,
    revert_button: gtk4::Button,
    spinner: gtk4::Spinner,
    entry: gtk4::SearchEntry,
    themes_box: gtk4::FlowBox,
    /// "Ver todos (N)": sem ele, só a primeira linha de cartões (layout::shown)
    see_all: gtk4::ToggleButton,
    visible: RefCell<Vec<usize>>,
    /// O texto da lista vazia: nenhum tema instalado, ou só a busca sem resultado (empty_text)
    empty: gtk4::Label,
    no_theme_folder: Cell<bool>,
    /// Se algum config já foi lido (um quebrado depois não troca pelo padrão)
    config_read: Cell<bool>,
    scroller: gtk4::ScrolledWindow,
    content: gtk4::Box,
    cards: RefCell<Vec<Card>>,
    /// O que as miniaturas dividem (papel, cores e ícones lidos)
    art: Rc<preview::Art>,
    /// As miniaturas dos três modos, na ordem dos style_buttons
    mode_previews: Vec<Rc<preview::Preview>>,
    more_colors: gtk4::ToggleButton,
    /// A última cor vista pelo refresh (layout::opens_more)
    last_color: RefCell<String>,
    custom_row: gtk4::Box,
    hex: gtk4::Entry,
    hex_note: gtk4::Label,
    picker: gtk4::ColorDialogButton,
    /// As amostras de ícones do tema de ícones escolhido
    icon_samples: gtk4::Box,
    #[allow(deprecated)] // sem substituto pronto no GTK 4.18; o do Python é o GtkInfoBar
    info: gtk4::InfoBar,
    info_label: gtk4::Label,
    preview: Rc<preview::Preview>,
    /// Os botões Claro, Misto e Escuro: o estilo do tema e, no claro, se os componentes também
    style_buttons: Vec<(Style, bool, gtk4::ToggleButton)>,
    style_note: gtk4::Label,
    /// O aviso do adw-gtk3 com o snapd-desktop-integration, enquanto ele está escolhido (antes de Aplicar)
    snap_note: gtk4::Label,
    snaps: Cell<bool>,
    color_name: gtk4::Label,
    /// "Do papel de parede": o accent_auto
    auto_switch: gtk4::ToggleButton,
    auto_dot: gtk4::DrawingArea,
    auto_note: gtk4::Label,
    flowbox: gtk4::FlowBox,
    swatches: Vec<(String, gtk4::FlowBoxChild, gtk4::DrawingArea)>,
    /// A amostra da cor própria (choice::Custom), antes das outras; escondida sem ela
    custom_swatch: (gtk4::FlowBoxChild, gtk4::DrawingArea),
    custom_color: Rc<RefCell<String>>,
    /// A cor própria da config, com as pastas em uso
    current_custom: RefCell<Option<Custom>>,
    summary: gtk4::Label,
    hint: gtk4::Label,
    /// Os temas de ícones da lista, na ordem dela, e os ícones em uso (a entrada)
    icon_themes: RefCell<Vec<IconTheme>>,
    current_icons: RefCell<String>,
    icons_model: gtk4::StringList,
    icons_dropdown: gtk4::DropDown,
    /// O que as seções abaixo e o tamanho do cursor esperam do Aplicar (pending.rs)
    wait: Rc<Wait>,
    /// O tamanho do cursor, numa seção própria (cursor.rs)
    cursor_size: Rc<cursor::CursorSize>,
    outside: Rc<outside::OutsideApps>,
    /// Os cantos e a opacidade dos componentes (components.rs)
    components: Rc<components::ComponentsSection>,
    /// Os efeitos do SwayFX, só no SwayFX (effects.rs)
    effects: Rc<effects::EffectsSection>,
    /// Os temas de ícones da faixa, um por nome (a busca de cada ícone usa a herança do tema)
    icon_lookups: RefCell<HashMap<String, gtk4::IconTheme>>,
    /// As linhas da lista de ícones à espera da faixa, montadas uma por vez (queue_strip)
    strip_queue: RefCell<VecDeque<glib::WeakRef<gtk4::ListItem>>>,
    /// O Papirus da faixa: o que contrasta com o fundo da janela, não o do estilo escolhido
    strip_papirus: RefCell<String>,
    folders_note: gtk4::Label,
    /// Por que a cor não vai para os gtk.css (st::gtk_css_status): fica à vista, não só depois de Aplicar
    css_note: gtk4::Label,
    css_notes: RefCell<Vec<String>>,
}

fn load_themes() -> (Vec<Theme>, Vec<Family>, Vec<Theme>) {
    let themes = st::discover();
    let (families, others) = sf::group(&themes);
    (themes, families, others)
}

fn margins(widget: &impl IsA<gtk4::Widget>, size: i32) {
    widget.set_margin_top(size);
    widget.set_margin_bottom(size);
    widget.set_margin_start(size);
    widget.set_margin_end(size);
}

fn section(text: &str) -> gtk4::Label {
    let label = gtk4::Label::new(Some(text));
    label.set_xalign(0.0);
    label.add_css_class("theme-section");
    label
}

fn card() -> gtk4::Box {
    let card = gtk4::Box::new(gtk4::Orientation::Vertical, 8);
    card.add_css_class("theme-card");
    card
}

/// Duas colunas lado a lado que viram uma numa janela estreita.
fn columns() -> gtk4::FlowBox {
    let flow = gtk4::FlowBox::new();
    flow.set_selection_mode(gtk4::SelectionMode::None);
    flow.set_min_children_per_line(1);
    flow.set_max_children_per_line(2);
    flow.set_column_spacing(12);
    flow.set_row_spacing(12);
    flow.add_css_class("theme-columns");
    flow
}

/// Uma coluna: o título em cima do cartão.
fn titled(title: &str, card: &gtk4::Box) -> gtk4::Box {
    let column = gtk4::Box::new(gtk4::Orientation::Vertical, 8);
    column.set_hexpand(true);
    card.set_vexpand(true);
    column.append(&section(title));
    column.append(card);
    column
}

fn column(flow: &gtk4::FlowBox, widget: &impl IsA<gtk4::Widget>) {
    flow.insert(widget, -1);
    if let Some(child) = widget.parent() {
        child.set_focusable(false);
    }
}

fn dim(label: &gtk4::Label) {
    label.add_css_class("dim-label");
}

impl Page {
    /// Monta a página. Com a janela do app, os botões vão para a barra de título dela; sem, para uma linha
    /// acima do conteúdo. Falta o refresh: quem monta chama depois de mostrar (o fundo da janela decide a faixa)
    #[allow(deprecated)]
    pub(crate) fn new(window: Option<&gtk4::ApplicationWindow>) -> Rc<Page> {
        let provider = gtk4::CssProvider::new();
        // Janela de app: os cantos não seguem a chave corners
        provider.load_from_string(&tokens::expand(CSS));
        let accent_provider = gtk4::CssProvider::new();
        if let Some(display) = gdk::Display::default() {
            gtk4::style_context_add_provider_for_display(&display, &provider, gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION);
            gtk4::style_context_add_provider_for_display(&display, &accent_provider, gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION);
        }
        let (themes, families, others) = load_themes();
        let mut colors = sp::available_colors(sp::theme_dir("Papirus").as_deref());
        if colors.is_empty() {
            colors = PAPIRUS_COLORS.iter().map(|(n, _)| n.to_string()).collect();
        }

        let apply_button = gtk4::Button::with_label(&tr("Apply"));
        apply_button.add_css_class("suggested-action");
        let spinner = gtk4::Spinner::new();
        let revert_button = gtk4::Button::with_label(&tr("Back to the theme in use"));
        // No painel, a linha dos botões fica acima do conteúdo, à direita da lateral
        let actions = gtk4::CenterBox::new();
        if let Some(window) = window {
            let header = gtk4::HeaderBar::new();
            window.set_titlebar(Some(&header));
            header.pack_end(&apply_button);
            header.pack_end(&spinner);
            header.pack_start(&revert_button);
        } else {
            margins(&actions, 8);
            actions.set_start_widget(Some(&revert_button));
            let end = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
            end.append(&spinner);
            end.append(&apply_button);
            actions.set_end_widget(Some(&end));
        }

        let art = Rc::new(preview::Art::default());
        // A busca fica ao lado do título dos temas
        let entry = swaydesk_ui::search_entry(false, swaydesk_ui::SearchSize::Regular);
        // Um clique só escolhe, para ver a prévia; aplicar reinicia a barra: duplo clique ou Enter
        let themes_box = gtk4::FlowBox::new();
        themes_box.set_activate_on_single_click(false);
        themes_box.set_selection_mode(gtk4::SelectionMode::Browse);
        themes_box.set_homogeneous(true);
        themes_box.set_min_children_per_line(1);
        themes_box.set_max_children_per_line(layout::FIRST_THEMES as u32);
        themes_box.set_column_spacing(12);
        themes_box.set_row_spacing(12);
        themes_box.add_css_class("theme-cards");
        let empty = gtk4::Label::new(Some(&tr("No theme found")));
        empty.set_wrap(true);
        empty.set_justify(gtk4::Justification::Center);
        margins(&empty, 24);
        dim(&empty);
        empty.set_visible(false);

        // O conteúdo
        let outer = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        outer.set_hexpand(true);
        if window.is_none() {
            outer.append(&actions);
            outer.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));
        }
        let info = gtk4::InfoBar::new();
        info.set_show_close_button(true);
        let info_label = gtk4::Label::new(None);
        info_label.set_xalign(0.0);
        info_label.set_wrap(true);
        info_label.set_selectable(true);
        info.add_child(&info_label);
        info.set_visible(false);
        outer.append(&info);
        let content_scroller = gtk4::ScrolledWindow::new();
        content_scroller.set_vexpand(true);
        content_scroller.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
        outer.append(&content_scroller);
        let content = gtk4::Box::new(gtk4::Orientation::Vertical, 10);
        margins(&content, 20);
        content.add_css_class("theme-page");
        content_scroller.set_child(Some(&content));

        // A prévia grande e, ao lado (ou embaixo, numa janela estreita), os três modos
        let top = columns();
        let preview = preview::Preview::new(&art, 440, 320, true);
        preview.area.set_hexpand(true);
        column(&top, &preview.area);
        let modes = gtk4::Box::new(gtk4::Orientation::Vertical, 10);
        modes.add_css_class("theme-modes");
        let mut style_buttons = Vec::new();
        let mut mode_previews = Vec::new();
        for (style, light, text, detail) in [
            (Style::Light, true, tr("Light"), tr("All light")),
            (Style::Light, false, tr("Mixed"), tr("Light windows; dark bar, dock and popups")),
            (Style::Dark, false, tr("Dark"), tr("All dark")),
        ] {
            let button = gtk4::ToggleButton::new();
            let inner = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
            let thumb = preview::Preview::new(&art, 150, 92, false);
            inner.append(&thumb.area);
            let words = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
            words.set_valign(gtk4::Align::Center);
            let title = gtk4::Label::new(Some(&text));
            title.set_xalign(0.0);
            title.add_css_class("heading");
            let about = gtk4::Label::new(Some(&detail));
            about.set_xalign(0.0);
            about.set_wrap(true);
            about.set_width_chars(14);
            about.set_max_width_chars(18);
            dim(&about);
            words.append(&title);
            words.append(&about);
            inner.append(&words);
            button.set_child(Some(&inner));
            // O nome acessível: o texto fica em rótulos dentro do botão, ao lado da miniatura
            button.update_property(&[gtk4::accessible::Property::Label(&text)]);
            modes.append(&button);
            style_buttons.push((style, light, button));
            mode_previews.push(thumb);
        }
        column(&top, &modes);
        content.append(&top);
        let style_note = gtk4::Label::new(None);
        style_note.set_xalign(0.0);
        style_note.set_wrap(true);
        dim(&style_note);
        content.append(&style_note);
        let snap_note = gtk4::Label::new(None);
        snap_note.set_xalign(0.0);
        snap_note.set_wrap(true);
        snap_note.set_visible(false);
        dim(&snap_note);
        content.append(&snap_note);

        // Os temas
        let themes_title = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
        let themes_label = section(&tr("Themes"));
        themes_label.set_hexpand(true);
        themes_title.append(&themes_label);
        // Numa janela estreita a busca encolhe, em vez de empurrar a página para fora
        entry.set_width_chars(8);
        entry.set_max_width_chars(22);
        themes_title.append(&entry);
        let see_all = gtk4::ToggleButton::new();
        see_all.add_css_class("flat");
        see_all.add_css_class("theme-link");
        themes_title.append(&see_all);
        content.append(&themes_title);
        content.append(&themes_box);
        content.append(&empty);

        let color_title = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        color_title.append(&section(&tr("Accent color")));
        let color_name = gtk4::Label::new(None);
        color_name.set_xalign(0.0);
        color_name.set_valign(gtk4::Align::End);
        dim(&color_name);
        color_title.append(&color_name);
        content.append(&color_title);
        let color_card = card();
        // A cor do papel de parede primeiro: a amostra da cor que ela daria agora e o porquê, quando não há
        let auto_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
        let auto_switch = gtk4::ToggleButton::new();
        let chip = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        let auto_dot = gtk4::DrawingArea::new();
        auto_dot.set_content_width(18);
        auto_dot.set_content_height(18);
        auto_dot.set_valign(gtk4::Align::Center);
        chip.append(&auto_dot);
        // Em até duas linhas: numa linha só, o rótulo alargava a página inteira
        let chip_label = gtk4::Label::new(Some(&tr("Use the wallpaper's color")));
        chip_label.set_wrap(true);
        chip_label.set_max_width_chars(28);
        chip_label.set_width_chars(14);
        chip_label.set_xalign(0.0);
        chip.append(&chip_label);
        auto_switch.set_child(Some(&chip));
        auto_switch.update_property(&[gtk4::accessible::Property::Label(&tr("Use the wallpaper's color"))]);
        let auto_note = gtk4::Label::new(None);
        auto_note.set_xalign(0.0);
        auto_note.set_wrap(true);
        dim(&auto_note);
        auto_switch.set_valign(gtk4::Align::Start);
        auto_row.append(&auto_switch);
        auto_row.append(&gtk4::Separator::new(gtk4::Orientation::Vertical));
        let more_colors = gtk4::ToggleButton::with_label(&tr("More colors"));
        more_colors.add_css_class("flat");
        more_colors.add_css_class("theme-link");
        more_colors.set_valign(gtk4::Align::Start);
        let flowbox = gtk4::FlowBox::new();
        flowbox.set_selection_mode(gtk4::SelectionMode::Single);
        flowbox.set_homogeneous(true);
        flowbox.set_activate_on_single_click(true);
        flowbox.set_max_children_per_line(14);
        flowbox.set_min_children_per_line(4);
        flowbox.set_column_spacing(4);
        flowbox.set_row_spacing(4);
        flowbox.add_css_class("theme-swatches");
        flowbox.set_hexpand(true);
        flowbox.set_valign(gtk4::Align::Center);
        let custom_color = Rc::new(RefCell::new(config::DEFAULT_ACCENT.to_string()));
        let custom_swatch = swatch_of(custom_color.clone());
        custom_swatch.0.set_visible(false);
        custom_swatch.0.set_halign(gtk4::Align::Center);
        flowbox.insert(&custom_swatch.0, -1);
        let mut swatches = Vec::new();
        // As da primeira linha, na ordem dela, e depois as outras
        let mut ordered: Vec<&String> = layout::MAIN_COLORS.iter().filter_map(|m| colors.iter().find(|c| c == m)).collect();
        ordered.extend(colors.iter().filter(|c| !layout::MAIN_COLORS.contains(&c.as_str())));
        for name in ordered {
            let (child, area) = swatch(name);
            flowbox.insert(&child, -1);
            child.set_halign(gtk4::Align::Center);
            swatches.push((name.clone(), child, area));
        }
        auto_row.append(&flowbox);
        auto_row.append(&more_colors);
        color_card.append(&auto_row);
        // Por que não há cor do papel
        color_card.append(&auto_note);
        let custom_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        let custom_label = gtk4::Label::new(Some(&tr("Custom color")));
        let hex = gtk4::Entry::new();
        hex.set_placeholder_text(Some("#rrggbb"));
        hex.set_width_chars(9);
        custom_label.set_mnemonic_widget(Some(&hex));
        let picker = gtk4::ColorDialogButton::new(Some(gtk4::ColorDialog::builder().with_alpha(false).build()));
        picker.update_property(&[gtk4::accessible::Property::Label(&tr("Custom color"))]);
        custom_row.append(&custom_label);
        custom_row.append(&hex);
        custom_row.append(&picker);
        color_card.append(&custom_row);
        // Com o hex pela metade, o porquê de o Aplicar estar desligado
        let hex_note = gtk4::Label::new(Some(&tr("Type the six digits of the color: #rrggbb")));
        hex_note.set_xalign(0.0);
        hex_note.set_wrap(true);
        hex_note.set_visible(false);
        dim(&hex_note);
        color_card.append(&hex_note);
        content.append(&color_card);
        // Com outros ícones, a cor muda só o destaque
        let folders_note = gtk4::Label::new(None);
        folders_note.set_xalign(0.0);
        folders_note.set_wrap(true);
        dim(&folders_note);
        content.append(&folders_note);
        let css_note = gtk4::Label::new(None);
        css_note.set_xalign(0.0);
        css_note.set_wrap(true);
        css_note.set_visible(false);
        dim(&css_note);
        content.append(&css_note);
        let papirus = sp::theme_dir("Papirus").is_some();
        if !papirus {
            let note = gtk4::Label::new(Some(&tr(
                "The Papirus icons are not installed: the color changes the accent, but not the folders. Install the papirus-icon-theme package.",
            )));
            note.set_xalign(0.0);
            note.set_wrap(true);
            dim(&note);
            content.append(&note);
        }
        // Ícones e cursor, componentes e apps de fora, e os efeitos (só no SwayFX): em duas metades
        let sections = columns::halves();
        let icons_column = gtk4::Box::new(gtk4::Orientation::Vertical, 8);
        let icons_label = section(&tr("Icons"));
        icons_column.append(&icons_label);
        let icons_card = card();
        icons_card.set_vexpand(true);
        let icon_samples = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        icons_card.append(&icon_samples);
        let icons_model = gtk4::StringList::new(&[]);
        let icons_dropdown = gtk4::DropDown::new(Some(icons_model.clone()), None::<gtk4::Expression>);
        icons_label.set_mnemonic_widget(Some(&icons_dropdown));
        icons_card.append(&icons_dropdown);
        icons_column.append(&icons_card);
        sections.append(&icons_column);
        let wait = Rc::new(Wait::default());
        let cursor_size = cursor::CursorSize::new(wait.clone());
        let cursor_card = card();
        cursor_card.append(&cursor_size.row);
        sections.append(&titled(&tr("Cursor"), &cursor_card));
        let components = components::ComponentsSection::new(wait.clone());
        components.root.add_css_class("theme-card");
        sections.append(&titled(&tr("Components"), &components.root));
        let outside = outside::OutsideApps::new(wait.clone());
        outside.section.add_css_class("theme-card");
        let apps = titled(&tr("Outside apps"), &outside.section);
        sections.append(&apps);
        // Sem apps de fora, a coluna deles some; os componentes ficam na metade deles
        outside.section.bind_property("visible", &apps, "visible").sync_create().build();
        let effects = effects::EffectsSection::new(wait.clone());
        effects.root.add_css_class("theme-card");
        let effects_column = titled(&tr("SwayFX effects"), &effects.root);
        effects.root.bind_property("visible", &effects_column, "visible").sync_create().build();
        sections.append(&effects_column);
        content.append(&sections);
        let summary = gtk4::Label::new(None);
        summary.set_xalign(0.0);
        summary.set_wrap(true);
        summary.set_selectable(true);
        summary.add_css_class("theme-summary");
        outer.append(&summary);
        let hint = gtk4::Label::new(None);
        hint.set_xalign(0.0);
        hint.set_wrap(true);
        dim(&hint);
        content.append(&hint);

        let paned = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        paned.append(&outer);

        let this = Rc::new_cyclic(|me| Page {
            root: paned,
            window: window.cloned(),
            provider,
            me: me.clone(),
            choice: RefCell::new(Choice::new(families.clone(), others.clone(), &colors)),
            themes: RefCell::new(themes.into_iter().map(|t| (t.name.clone(), t)).collect()),
            papirus: Cell::new(papirus),
            colors,
            config: RefCell::new(Config::default()),
            accent_provider,
            wanted: RefCell::new(String::new()),
            current: RefCell::new(String::new()),
            current_color: RefCell::new(String::new()),
            current_auto: Cell::new(false),
            note: RefCell::new(None),
            unapplied: RefCell::new(None),
            icons_cache: RefCell::new(HashMap::new()),
            applying: Cell::new(false),
            updating: Cell::new(false),
            info_stamp: Cell::new(0),
            hide_source: RefCell::new(None),
            config_changed: RefCell::new(None),
            settings_handler: RefCell::new(None),
            monitor: RefCell::new(None),
            apply_button,
            revert_button,
            spinner,
            entry,
            themes_box,
            see_all,
            visible: RefCell::new(Vec::new()),
            empty,
            no_theme_folder: Cell::new(false),
            config_read: Cell::new(false),
            scroller: content_scroller,
            content,
            cards: RefCell::new(Vec::new()),
            art,
            mode_previews,
            more_colors,
            last_color: RefCell::new(String::new()),
            custom_row,
            hex,
            hex_note,
            picker,
            icon_samples,
            info,
            info_label,
            preview,
            style_buttons,
            style_note,
            snap_note,
            snaps: Cell::new(false),
            color_name,
            auto_switch,
            auto_dot,
            auto_note,
            flowbox,
            swatches,
            custom_swatch,
            custom_color,
            current_custom: RefCell::new(None),
            summary,
            hint,
            icon_themes: RefCell::new(Vec::new()),
            current_icons: RefCell::new(String::new()),
            icons_model,
            icons_dropdown,
            wait,
            cursor_size,
            outside,
            components,
            effects,
            icon_lookups: RefCell::new(HashMap::new()),
            strip_queue: RefCell::new(VecDeque::new()),
            strip_papirus: RefCell::new(String::new()),
            folders_note,
            css_note,
            css_notes: RefCell::new(Vec::new()),
        });
        this.set_icons_factory();
        // Depois do config: a língua dos nomes vem dele
        this.read_config();
        this.fill_icon_themes();
        this.load_choice();
        let me = this.me.clone();
        this.auto_dot.set_draw_func(move |area, cr, width, height| {
            let Some(w) = me.upgrade() else { return };
            let accent = w.choice.borrow().accent_for_auto();
            let (x, y, radius) = (width as f64 / 2.0, height as f64 / 2.0, width.min(height) as f64 / 2.0 - 1.0);
            cr.arc(x, y, radius, 0.0, std::f64::consts::TAU);
            preview::set_rgb(cr, &accent);
            let _ = cr.fill_preserve();
            let fg = area.color();
            cr.set_source_rgba(fg.red() as f64, fg.green() as f64, fg.blue() as f64, 0.25);
            cr.set_line_width(1.0);
            let _ = cr.stroke();
        });
        this.fill_cards(&families, &others);
        this.connect();
        this
    }

    /// Um closure que chama `f` com a janela, se ela ainda existir.
    fn with<A>(&self, f: impl Fn(&Rc<Page>, A) + 'static) -> impl Fn(A) + 'static {
        let me = self.me.clone();
        move |arg| {
            if let Some(w) = me.upgrade() {
                f(&w, arg);
            }
        }
    }

    #[allow(deprecated)]
    fn connect(self: &Rc<Self>) {
        // Uma escolha nas seções: o resumo, a nota dos cantos e os botões acompanham
        let waiting = self.with(|w, ()| {
            w.effects.update_corner_note(&w.config.borrow());
            w.refresh(false);
        });
        self.wait.on_change(move || waiting(()));
        let apply = self.with(|w, ()| w.apply_selected());
        self.apply_button.connect_clicked(move |_| apply(()));
        let icons = self.with(|w, ()| w.on_icons_selected());
        self.icons_dropdown.connect_selected_notify(move |_| icons(()));
        let revert = self.with(|w, ()| w.revert());
        self.revert_button.connect_clicked(move |_| revert(()));

        let me = self.me.clone();
        self.themes_box.set_filter_func(move |child| {
            let Some(w) = me.upgrade() else { return true };
            let visible = w.visible.borrow();
            let cards = w.cards.borrow();
            cards.iter().position(|c| c.child == *child).is_none_or(|i| visible.contains(&i))
        });
        let selected = self.with(|w, ()| w.on_card_selected());
        self.themes_box.connect_selected_children_changed(move |_| selected(()));
        let activated = self.with(|w, ()| w.apply_selected());
        self.themes_box.connect_child_activated(move |_, _| activated(()));
        let all = self.with(|w, ()| w.update_cards());
        self.see_all.connect_toggled(move |_| all(()));
        let more = self.with(|w, ()| w.update_colors());
        self.more_colors.connect_toggled(move |_| more(()));
        // A cor vale assim que fica inteira (o Aplicar não precisa do Enter); o Enter ou a saída do campo com uma
        // cor pela metade o marca
        let typed = self.with(|w, ()| w.on_custom_typed());
        self.hex.connect_changed(move |_| typed(()));
        let done = self.with(|w, ()| w.check_typed());
        self.hex.connect_activate(move |_| done(()));
        let left = self.with(|w, ()| w.check_typed());
        let focus = gtk4::EventControllerFocus::new();
        focus.connect_leave(move |_| left(()));
        self.hex.add_controller(focus);
        let picked = self.with(|w, ()| w.on_custom_picked());
        self.picker.connect_rgba_notify(move |_| picked(()));
        let me = self.me.clone();
        self.flowbox.set_filter_func(move |child| {
            let Some(w) = me.upgrade() else { return true };
            w.swatches.iter().find(|(_, c, _)| c == child).is_none_or(|(name, _, _)| {
                layout::MAIN_COLORS.contains(&name.as_str()) || w.more_colors.is_active()
            })
        });

        let search = self.with(|w, ()| w.on_search());
        self.entry.connect_search_changed(move |_| search(()));
        // Enter só aplica o que a busca mostra: um tema escondido por ela não é o que se quer
        let activate = self.with(|w, ()| {
            if w.selection_visible() {
                w.apply_selected();
            }
        });
        self.entry.connect_activate(move |_| activate(()));
        let keys = gtk4::EventControllerKey::new();
        keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let me = self.me.clone();
        keys.connect_key_pressed(move |_, key, _, _| match me.upgrade() {
            Some(w) if key == gdk::Key::Down || key == gdk::Key::Up => {
                w.move_selection(key == gdk::Key::Down);
                glib::Propagation::Stop
            }
            _ => glib::Propagation::Proceed,
        });
        self.entry.add_controller(keys);

        // O Esc limpa a busca antes de fechar
        let keys = gtk4::EventControllerKey::new();
        keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let me = self.me.clone();
        keys.connect_key_pressed(move |_, key, _, _| {
            let Some(w) = me.upgrade() else { return glib::Propagation::Proceed };
            if key != gdk::Key::Escape {
                return glib::Propagation::Proceed;
            }
            if !w.entry.text().is_empty() {
                w.entry.set_text("");
            } else if let Some(window) = &w.window {
                window.close();
            } else {
                return glib::Propagation::Proceed; // no painel, o Esc com a busca vazia é da Central
            }
            glib::Propagation::Stop
        });
        // Na janela, o Esc vale com o foco em qualquer lugar dela, a barra de título inclusive
        match &self.window {
            Some(window) => window.add_controller(keys),
            None => self.root.add_controller(keys),
        }

        for (style, light, button) in &self.style_buttons {
            let (style, light) = (*style, *light);
            let toggled = self.with(move |w, active: bool| w.on_style_toggled(style, light, active));
            button.connect_toggled(move |b| toggled(b.is_active()));
        }
        let color = self.with(|w, ()| w.on_color_selected());
        self.flowbox.connect_selected_children_changed(move |_| color(()));
        // Um clique numa amostra com o interruptor ligado também é escolher à mão: o selected-children-changed não
        // vem quando a amostra já era a marcada
        let clicked = self.with(|w, ()| w.on_color_selected());
        self.flowbox.connect_child_activated(move |_, _| clicked(()));
        let auto = self.with(|w, active: bool| w.on_auto_toggled(active));
        self.auto_switch.connect_active_notify(move |s| auto(s.is_active()));

        let info = self.info.clone();
        self.info.connect_response(move |_, _| info.set_visible(false));

        // O tema também pode mudar fora daqui, com o sway-theme ou à mão. A cor das pastas muda só o
        // config.toml: o tema GTK pode continuar o mesmo
        if let Some(settings) = gtk4::Settings::default() {
            swaydesk_ui::stand_in_theme(&settings);
            let changed = self.with(|w, ()| w.on_theme_changed());
            *self.settings_handler.borrow_mut() = Some(settings.connect_gtk_theme_name_notify(move |s| {
                swaydesk_ui::stand_in_theme(s);
                changed(())
            }));
            swaydesk_ui::follow_session_theme(&settings);
        }
        if let Ok(monitor) = gio::File::for_path(config::path()).monitor_file(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE) {
            let changed = self.with(|w, ()| w.on_config_file_changed());
            monitor.connect_changed(move |_, _, _, _| changed(()));
            *self.monitor.borrow_mut() = Some(monitor);
        }
        let stop = self.with(|w, ()| w.stop_watching());
        self.root.connect_destroy(move |_| stop(()));
    }

    /// Na saída: um aviso atrasado do config.toml não pode atualizar widgets destruídos.
    fn stop_watching(&self) {
        if let Some(monitor) = self.monitor.borrow_mut().take() {
            monitor.cancel();
        }
        if let (Some(settings), Some(id)) = (gtk4::Settings::default(), self.settings_handler.borrow_mut().take()) {
            settings.disconnect(id);
        }
        for source in [&self.config_changed, &self.hide_source] {
            if let Some(id) = source.borrow_mut().take() {
                id.remove();
            }
        }
        if let Some(display) = gdk::Display::default() {
            gtk4::style_context_remove_provider_for_display(&display, &self.provider);
            gtk4::style_context_remove_provider_for_display(&display, &self.accent_provider);
        }
    }

    fn fill_cards(&self, families: &[Family], others: &[Theme]) {
        let old = std::mem::take(&mut *self.cards.borrow_mut());
        for card in old {
            self.themes_box.remove(&card.child);
        }
        let mut cards: Vec<Card> = families
            .iter()
            .map(|f| Card::new(&self.art, Some(f.clone()), None))
            .chain(others.iter().map(|t| Card::new(&self.art, None, Some(t.clone()))))
            .collect();
        for (at, card) in cards.iter_mut().enumerate() {
            card.at = at;
        }
        // Só o Adwaita embutido (sem pasta de tema nenhuma) conta como nenhum instalado
        self.no_theme_folder.set(!cards.is_empty() && !self.themes.borrow().keys().any(|name| dc::theme_installed(name)));
        self.empty.set_text(&empty_text(!cards.is_empty() && !self.no_theme_folder.get()));
        self.see_all.set_label(&fill_one(&tr("See all (%s)"), &cards.len().to_string()));
        self.see_all.set_visible(cards.len() > layout::FIRST_THEMES);
        // A lista antes das crianças: o filtro a lê quando o cartão entra
        let widgets: Vec<gtk4::FlowBoxChild> = cards.iter().map(|c| c.child.clone()).collect();
        *self.visible.borrow_mut() = (0..cards.len()).collect();
        *self.cards.borrow_mut() = cards;
        for child in widgets {
            self.themes_box.insert(&child, -1);
        }
    }

    /// O cartão do tema em uso na frente; os outros, na ordem deles.
    fn order_cards(&self, in_use: &str) {
        let (mut cards, moved) = {
            let mut cards = std::mem::take(&mut *self.cards.borrow_mut());
            cards.sort_by_key(|c| c.at);
            let order = layout::order(cards.len(), cards.iter().position(|c| c.label == in_use));
            let shown: Vec<gtk4::FlowBoxChild> = order.iter().map(|&i| cards[i].child.clone()).collect();
            let moved = shown.iter().enumerate().any(|(i, c)| self.themes_box.child_at_index(i as i32).as_ref() != Some(c));
            let mut slots: Vec<Option<Card>> = cards.into_iter().map(Some).collect();
            let cards: Vec<Card> = order.into_iter().filter_map(|i| slots[i].take()).collect();
            (cards, moved)
        };
        if !moved {
            *self.cards.borrow_mut() = std::mem::take(&mut cards);
            return;
        }
        let focused = cards.iter().find(|c| c.child.has_focus()).map(|c| c.child.clone());
        for card in &cards {
            self.themes_box.remove(&card.child);
        }
        let widgets: Vec<gtk4::FlowBoxChild> = cards.iter().map(|c| c.child.clone()).collect();
        *self.visible.borrow_mut() = (0..cards.len()).collect();
        *self.cards.borrow_mut() = cards;
        for child in widgets {
            self.themes_box.insert(&child, -1);
        }
        if let Some(child) = focused {
            child.grab_focus();
        }
    }

    fn selected_card(&self) -> Option<usize> {
        let child = self.themes_box.selected_children().into_iter().next()?;
        self.cards.borrow().iter().position(|c| c.child == child)
    }

    /// Quais cartões aparecem (layout::shown).
    fn update_cards(&self) {
        let text = self.entry.text();
        let matched: Vec<bool> = self.cards.borrow().iter().map(|c| choice::matches(&c.names, &text)).collect();
        let list = layout::shown(&matched, self.selected_card(), self.see_all.is_active(), !text.trim().is_empty());
        self.empty.set_visible(list.is_empty() || self.no_theme_folder.get());
        if *self.visible.borrow() != list {
            *self.visible.borrow_mut() = list;
            self.themes_box.invalidate_filter();
        }
    }

    /// O "Mais cores", com a cor digitada; aberto, o botão fecha.
    fn update_colors(&self) {
        let open = self.more_colors.is_active();
        self.more_colors.set_label(&if open { tr("Fewer colors") } else { tr("More colors") });
        self.custom_row.set_visible(open);
        self.flowbox.invalidate_filter();
        // Com o campo escondido, um hex pela metade não segura o Aplicar
        self.update_buttons();
    }

    fn on_custom_typed(&self) {
        if self.updating.get() {
            return;
        }
        self.hex.remove_css_class("error");
        if let Some(hex) = layout::typed_hex(&self.hex.text()) {
            self.pick_custom(&hex);
        }
        self.update_buttons();
    }

    /// O campo à vista com uma cor pela metade: o Aplicar espera.
    fn partial_hex(&self) -> bool {
        let text = self.hex.text();
        self.more_colors.is_active() && !text.trim().is_empty() && layout::typed_hex(&text).is_none()
    }

    fn on_custom_picked(&self) {
        if !self.updating.get() {
            self.clear_partial_hex();
        }
        let rgba = self.picker.rgba();
        let byte = |v: f32| (v * 255.0).round() as u8;
        let hex = format!("#{:02x}{:02x}{:02x}", byte(rgba.red()), byte(rgba.green()), byte(rgba.blue()));
        self.pick_custom(&hex);
    }

    fn check_typed(&self) {
        let text = self.hex.text();
        if !text.is_empty() && layout::typed_hex(&text).is_none() {
            self.hex.add_css_class("error");
        }
    }

    fn pick_custom(&self, hex: &str) {
        if self.updating.get() || self.applying.get() || !config::is_accent(hex) {
            return;
        }
        self.choice.borrow_mut().pick_custom(hex, &sp::nearest_color(hex, &self.colors));
        self.refresh(false);
    }

    /// As cinco amostras dos ícones que vão valer, com a pasta na cor.
    fn show_icon_samples(&self, look: &preview::Look) {
        while let Some(child) = self.icon_samples.first_child() {
            self.icon_samples.remove(&child);
        }
        for name in preview::APPS {
            let Some(pixbuf) = self.art.icon(&self.preview.area, look, name) else { continue };
            let image = gtk4::Image::from_paintable(Some(&gdk::Texture::for_pixbuf(&pixbuf)));
            image.set_pixel_size(36);
            self.icon_samples.append(&image);
        }
    }

    /// Um tema instalado depois de abrir a janela, e aplicado pelo terminal: as linhas e o resumo o
    /// conhecem só depois de procurar de novo. Uma escolha que sumiu vira a em uso.
    fn reload_themes(&self) {
        let (themes, families, others) = load_themes();
        *self.themes.borrow_mut() = themes.into_iter().map(|t| (t.name.clone(), t)).collect();
        self.art.forget();
        self.fill_icon_themes();
        self.papirus.set(sp::theme_dir("Papirus").is_some());
        {
            let mut choice = self.choice.borrow_mut();
            let name = choice.family.as_ref().map(|f| f.name.clone());
            choice.families = families.clone();
            choice.others = others.clone();
            choice.family = families.iter().find(|f| Some(&f.name) == name.as_ref()).cloned();
            let other_gone = choice.other.as_ref().is_none_or(|o| !self.themes.borrow().contains_key(o));
            if choice.family.is_none() && other_gone {
                choice.load(&self.current.borrow(), &self.current_color.borrow(), self.current_auto.get());
            }
        }
        self.updating.set(true);
        self.fill_cards(&families, &others);
        self.updating.set(false);
    }

    fn load_sections(&self, config: &Config) {
        self.cursor_size.load(config);
        self.outside.load(config);
        self.components.load(config);
        self.effects.load(config);
    }

    fn read_config(&self) {
        let (config, problems) = load_config(&config::path());
        // Um config salvo pela metade daria os padrões: com um já lido, ele continua valendo (as seções voltam a ele,
        // para o Voltar), e a escolha espera. Sem nenhum ainda, os padrões
        let broken = problems.iter().any(|p| p.contains("could not read"));
        if self.config_read.get() && broken {
            let last = self.config.borrow().clone();
            self.load_sections(&last);
            return;
        }
        self.config_read.set(!broken);
        *self.wanted.borrow_mut() = config.gtk_theme.clone();
        *self.current.borrow_mut() = dc::effective_gtk_theme(&config);
        *self.note.borrow_mut() = st::missing_note(&config);
        *self.unapplied.borrow_mut() = st::unapplied_note(&config::path());
        // Nunca aplicado: o estilo marcado é o que a sessão mostra, não o padrão do config
        if self.unapplied.borrow().is_some() {
            if let Some(shown) = st::session_theme() {
                *self.current.borrow_mut() = shown;
            }
        }
        // Sem o Papirus em uso, a cor mais perto do destaque, entre as que o app mostra; o destaque padrão exato
        // (que não é amostra), com o modo desligado, carrega como nenhuma ("")
        let folders = st::folder_color(&config).unwrap_or_else(|| sp::nearest_color(&config.accent, &self.colors));
        // O modo em vigor: sem a chave no config e sem o arquivo do papel, desligado (Config::accent_auto_for)
        let auto = config.accent_auto_for(wa::wallpaper().exists());
        *self.current_color.borrow_mut() = choice::loaded_color(&config.accent, &config.folder_color, auto, &folders);
        self.current_auto.set(auto);
        *self.css_notes.borrow_mut() = st::gtk_css_status();
        self.snaps.set(dc::snap_theme_prompt());
        // A cor do próprio tema (sway-theme set sem --accent) leva o nome dele; outra, "Custom"
        let own = self.themes.borrow().get(&*self.current.borrow()).and_then(|t| t.accent.clone());
        *self.current_custom.borrow_mut() = choice::custom_accent(&config.accent, auto, &config.folder_color, &folders).map(|accent| Custom {
            theme: own.as_deref().is_some_and(|o| o.eq_ignore_ascii_case(&accent)).then(|| self.current.borrow().clone()),
            accent,
            folders,
        });
        *self.current_icons.borrow_mut() = it::entry_of(&dc::installed_icon_theme(&config)).to_string();
        self.accent_provider.load_from_string(&format!("{}{CHOSEN_CSS}", config::accent_css(&config::palette(&config))));
        self.load_sections(&config);
        // Sem a chave no config, o interruptor desligado e intocado não grava o false no Aplicar
        self.choice.borrow_mut().auto_inferred = !config.accent_auto_set;
        *self.config.borrow_mut() = config;
        // O papel pode ter mudado (o do dia): a cor que o interruptor daria agora
        self.choice.borrow_mut().wallpaper = wa::current_color();
        self.auto_dot.queue_draw();
        self.icons_cache.borrow_mut().clear();
    }

    /// A escolha do tema, da cor, do modo e dos ícones em uso.
    fn load_choice(&self) {
        let (current, color) = (self.current.borrow().clone(), self.current_color.borrow().clone());
        let mut choice = self.choice.borrow_mut();
        choice.custom = self.current_custom.borrow().clone();
        choice.load(&current, &color, self.current_auto.get());
        choice.load_icons(&self.current_icons.borrow());
        choice.load_light(self.config.borrow().light_components);
    }

    /// Os temas de ícones da lista, de novo (um instalado com a janela aberta). A escolha fica, se ainda existe.
    fn fill_icon_themes(&self) {
        let env: HashMap<String, String> = std::env::vars().collect();
        let lang = config::message_languages(&self.config.borrow(), &env).into_iter().next().unwrap_or_default();
        let themes = it::installed(&lang);
        let ids: Vec<String> = themes.iter().map(|t| t.id.clone()).collect();
        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
        // Os nomes antes das linhas: o splice já desenha as linhas, que leem o nome daqui
        *self.icon_themes.borrow_mut() = themes;
        self.icon_lookups.borrow_mut().clear();
        self.updating.set(true);
        self.icons_model.splice(0, self.icons_model.n_items(), &ids);
        self.updating.set(false);
    }

    /// O nome na lista: o do index.theme; o do Papirus diz que segue o estilo.
    fn icon_label(&self, id: &str) -> String {
        if id == it::PAPIRUS {
            return tr("Papirus (light or dark, with the style)");
        }
        self.icon_themes.borrow().iter().find(|t| t.id == id).map_or_else(|| id.to_string(), |t| t.label.clone())
    }

    /// O nome de uns ícones no resumo e na nota: o rótulo da lista ("GNOME", não "gnome"). O Papirus fica com a
    /// variante (Papirus-Dark), que é o que vai ser gravado.
    fn icons_display(&self, name: &str) -> String {
        if sp::is_papirus(name) {
            return name.to_string();
        }
        self.icon_themes.borrow().iter().find(|t| t.id == name).map_or_else(|| name.to_string(), |t| t.label.clone())
    }

    /// O Papirus que se lê no fundo da janela agora: o escuro (ícones claros) com texto claro.
    fn papirus_for_window(&self) -> String {
        let fg = self.root.color();
        let light_text = 0.299 * fg.red() + 0.587 * fg.green() + 0.114 * fg.blue() > 0.5;
        let wanted = sf::icons_for_style(if light_text { Style::Dark } else { Style::Light }, true);
        if dc::icons_installed(wanted) { wanted.to_string() } else { sp::THEMES.iter().find(|n| dc::icons_installed(n)).unwrap_or(&wanted).to_string() }
    }

    /// Com o fundo da janela trocado (outro tema GTK aplicado), as linhas já desenhadas refazem a faixa do Papirus.
    fn sync_strips(&self) {
        let name = self.papirus_for_window();
        // Os cartões brancos numa janela clara
        let fg = self.root.color();
        if 0.299 * fg.red() + 0.587 * fg.green() + 0.114 * fg.blue() > 0.5 {
            self.root.remove_css_class("theme-light");
        } else {
            self.root.add_css_class("theme-light");
        }
        if *self.strip_papirus.borrow() == name {
            return;
        }
        *self.strip_papirus.borrow_mut() = name;
        let n = self.icons_model.n_items();
        if n == 0 {
            return;
        }
        // Trocar as linhas pelas mesmas refaz o bind de cada uma (o queue_draw só redesenha as imagens antigas)
        let ids: Vec<String> = (0..n).filter_map(|i| self.icons_model.string(i)).map(|s| s.to_string()).collect();
        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
        let selected = self.icons_dropdown.selected();
        let updating = self.updating.replace(true);
        self.icons_model.splice(0, n, &ids);
        self.icons_dropdown.set_selected(selected);
        self.updating.set(updating);
    }

    /// A busca dos ícones de um tema da lista, sem o gerado nem as reservas: a faixa mostra o tema como ele é. O
    /// Papirus vem na variante que contrasta com o fundo da lista.
    fn icon_lookup(&self, id: &str) -> gtk4::IconTheme {
        let name = if id == it::PAPIRUS {
            let mut name = self.strip_papirus.borrow().clone();
            if name.is_empty() {
                name = self.papirus_for_window();
                *self.strip_papirus.borrow_mut() = name.clone();
            }
            name
        } else {
            id.to_string()
        };
        self.icon_lookups
            .borrow_mut()
            .entry(name.clone())
            .or_insert_with(|| {
                let theme = gtk4::IconTheme::new();
                theme.set_theme_name(Some(&name));
                theme
            })
            .clone()
    }

    /// Cada linha da lista: o nome e, quando ela aparece, a faixa de ícones do tema. O GTK liga as linhas da lista
    /// ainda fechada, e ler os ícones de todos os temas ali atrasava a janela (0,8 s com 43 temas).
    fn set_icons_factory(&self) {
        let factory = gtk4::SignalListItemFactory::new();
        let me = self.me.clone();
        factory.connect_setup(move |_, item| {
            let Some(item) = item.downcast_ref::<gtk4::ListItem>() else { return };
            let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
            let label = gtk4::Label::new(None);
            label.set_xalign(0.0);
            row.append(&label);
            let strip = gtk4::Box::new(gtk4::Orientation::Horizontal, STRIP_GAP);
            // O lugar da faixa inteira desde o começo: a lista aberta não muda de largura enquanto elas chegam
            let icons = ICON_STRIP.len() as i32;
            strip.set_size_request(icons * STRIP_ICON + (icons - 1) * STRIP_GAP, STRIP_ICON);
            row.append(&strip);
            item.set_child(Some(&row));
            let (me, weak) = (me.clone(), item.downgrade());
            row.connect_map(move |_| {
                if let (Some(w), Some(item)) = (me.upgrade(), weak.upgrade()) {
                    w.queue_strip(&item);
                }
            });
        });
        let me = self.me.clone();
        factory.connect_bind(move |_, item| {
            let Some(w) = me.upgrade() else { return };
            let Some(item) = item.downcast_ref::<gtk4::ListItem>() else { return };
            let Some(id) = item.item().and_downcast::<gtk4::StringObject>().map(|o| o.string().to_string()) else { return };
            let Some(row) = item.child().and_downcast::<gtk4::Box>() else { return };
            let Some(label) = row.first_child().and_downcast::<gtk4::Label>() else { return };
            let Some(strip) = row.last_child().and_downcast::<gtk4::Box>() else { return };
            label.set_text(&w.icon_label(&id));
            while let Some(child) = strip.first_child() {
                strip.remove(&child);
            }
            strip.set_widget_name("");
            if row.is_mapped() {
                w.queue_strip(item);
            }
        });
        self.icons_dropdown.set_list_factory(Some(&factory));
        // No botão, só o nome: as amostras grandes já estão em cima
        let name = gtk4::SignalListItemFactory::new();
        name.connect_setup(|_, item| {
            let Some(item) = item.downcast_ref::<gtk4::ListItem>() else { return };
            let label = gtk4::Label::new(None);
            label.set_xalign(0.0);
            label.set_ellipsize(pango::EllipsizeMode::End);
            item.set_child(Some(&label));
        });
        let me = self.me.clone();
        name.connect_bind(move |_, item| {
            let Some(w) = me.upgrade() else { return };
            let Some(item) = item.downcast_ref::<gtk4::ListItem>() else { return };
            let Some(id) = item.item().and_downcast::<gtk4::StringObject>().map(|o| o.string().to_string()) else { return };
            let Some(label) = item.child().and_downcast::<gtk4::Label>() else { return };
            label.set_text(&w.icon_label(&id));
        });
        self.icons_dropdown.set_factory(Some(&name));
    }

    /// Põe uma linha à vista na fila das faixas. Uma por vez, com o laço livre: a janela aparece antes, e a lista
    /// aberta responde enquanto as faixas chegam, de cima para baixo.
    fn queue_strip(&self, item: &gtk4::ListItem) {
        let idle = self.strip_queue.borrow().is_empty();
        self.strip_queue.borrow_mut().push_back(item.downgrade());
        if !idle {
            return;
        }
        let me = self.me.clone();
        glib::idle_add_local_full(glib::Priority::DEFAULT_IDLE, move || {
            let Some(w) = me.upgrade() else { return glib::ControlFlow::Break };
            // Fora da fila só depois de montada: com ela vazia, o próximo queue_strip começa outro idle
            let next = w.strip_queue.borrow().front().cloned();
            if let Some(item) = next.and_then(|i| i.upgrade()) {
                w.fill_strip(&item);
            }
            let mut queue = w.strip_queue.borrow_mut();
            queue.pop_front();
            if queue.is_empty() { glib::ControlFlow::Break } else { glib::ControlFlow::Continue }
        });
    }

    /// A faixa de uma linha (um ícone que o tema não tem fica de fora), se ela ainda aparece e não a tem. O nome do
    /// widget guarda de qual tema ela é: a lista reaproveita as linhas.
    fn fill_strip(&self, item: &gtk4::ListItem) {
        let Some(id) = item.item().and_downcast::<gtk4::StringObject>().map(|o| o.string().to_string()) else { return };
        let Some(row) = item.child().and_downcast::<gtk4::Box>() else { return };
        let Some(strip) = row.last_child().and_downcast::<gtk4::Box>() else { return };
        if !row.is_mapped() || strip.widget_name() == id {
            return;
        }
        glib::g_debug!(LOG, "icon strip of {id}");
        let lookup = self.icon_lookup(&id);
        for name in ICON_STRIP.iter().filter(|n| lookup.has_icon(n)) {
            let paintable = lookup.lookup_icon(name, &[], STRIP_ICON, self.root.scale_factor(), gtk4::TextDirection::None, gtk4::IconLookupFlags::empty());
            let image = gtk4::Image::from_paintable(Some(&paintable));
            image.set_pixel_size(STRIP_ICON);
            strip.append(&image);
        }
        strip.set_widget_name(&id);
    }

    fn on_icons_selected(&self) {
        if self.updating.get() || self.applying.get() {
            return;
        }
        let position = self.icons_dropdown.selected();
        let Some(id) = self.icon_themes.borrow().get(position as usize).map(|t| t.id.clone()) else { return };
        self.choice.borrow_mut().icons = id;
        self.refresh(false);
    }

    /// Nada a aplicar: o tema em uso e nada esperando nas seções.
    fn applied(&self) -> bool {
        self.theme_applied() && self.wait.pending.borrow().is_empty()
    }

    fn theme_applied(&self) -> bool {
        plan::theme_applied(&self.choice.borrow(), &self.wanted.borrow(), &self.current_color.borrow(), self.current_auto.get(), &self.current_icons.borrow())
    }

    /// Uma mudança de fora (terminal, config editado). Se a escolha era a aplicada, ela acompanha: senão
    /// o Aplicar ligaria e desfaria a mudança. Numa escolha em andamento, só o que a pessoa mexeu fica.
    pub(crate) fn on_theme_changed(&self) {
        // O CSS do tema novo vale depois deste aviso: a cor do texto da janela muda só no próximo quadro
        let strips = self.with(|w, ()| w.sync_strips());
        glib::timeout_add_local_once(Duration::from_millis(300), move || strips(()));
        if self.applying.get() {
            return; // o fim da aplicação passa por aqui
        }
        self.sync(self.theme_applied());
    }

    /// Relê o config e põe a janela de acordo. follow: a escolha passa a ser a aplicada.
    fn sync(&self, follow: bool) {
        self.read_config();
        let current = self.current.borrow().clone();
        if !self.themes.borrow().contains_key(&current) && dc::theme_installed(&current) {
            self.reload_themes();
        }
        if follow {
            self.load_choice();
        } else {
            // Com uma escolha em andamento, os campos que a pessoa não mexeu acompanham a mudança de fora
            let (current, color, icons) = (self.current.borrow().clone(), self.current_color.borrow().clone(), self.current_icons.borrow().clone());
            let mut choice = self.choice.borrow_mut();
            choice.follow_custom(self.current_custom.borrow().clone());
            choice.follow(&current, &color, self.current_auto.get());
            choice.follow_icons(&icons);
            choice.follow_light(self.config.borrow().light_components);
        }
        self.refresh(false);
    }

    /// Uma gravação dá vários eventos: espera eles acabarem.
    fn on_config_file_changed(&self) {
        if let Some(id) = self.config_changed.borrow_mut().take() {
            id.remove();
        }
        let me = self.me.clone();
        let id = glib::timeout_add_local_once(Duration::from_millis(300), move || {
            if let Some(w) = me.upgrade() {
                w.config_changed.borrow_mut().take();
                w.on_theme_changed();
            }
        });
        *self.config_changed.borrow_mut() = Some(id);
    }

    #[allow(deprecated)]
    fn revert(&self) {
        self.wait.pending.borrow_mut().clear();
        self.read_config(); // os controles das seções voltam ao que está em uso
        self.load_choice();
        self.clear_partial_hex();
        self.info.set_visible(false);
        self.refresh(true);
    }

    /// Põe a janela de acordo com a escolha.
    pub(crate) fn refresh(&self, scroll: bool) {
        self.updating.set(true);
        let current = self.current.borrow().clone();
        let current_name = sf::family_of(&current).map(|(f, _)| f.to_string()).unwrap_or(current);
        let (custom, is_custom) = {
            let c = self.choice.borrow();
            (c.custom.clone(), c.is_custom())
        };
        let (family_name, other, style, color, theme, accent, has_family, exact, family_accents, auto, wallpaper, default_accent) = {
            let c = self.choice.borrow();
            // A cor das pastas: a do Papirus que vale ou, sem ela (o destaque padrão), a mais perto dele
            let name = c.color_name();
            let default_accent = name.is_empty();
            (
                c.family.as_ref().map(|f| f.name.clone()),
                c.other.clone(),
                c.style,
                if name.is_empty() { sp::nearest_color(&c.accent(), &self.colors) } else { name },
                c.theme(),
                c.accent(),
                c.family.is_some(),
                c.exact(),
                c.family.as_ref().map(|f| f.accents().len()).unwrap_or(0),
                c.auto,
                c.wallpaper,
                default_accent,
            )
        };
        self.order_cards(&current_name);
        let mut chosen_card = None;
        for card in self.cards.borrow().iter() {
            card.set_current(card.label == current_name);
            let chosen = (card.family.is_some() && family_name.as_deref() == Some(card.label.as_str()))
                || (card.theme.is_some() && other.as_deref() == Some(card.label.as_str()));
            if chosen {
                self.themes_box.select_child(&card.child);
                chosen_card = Some(card.child.clone());
            }
        }
        self.update_cards();
        if let Some(target) = chosen_card.filter(|_| scroll) {
            let me = self.me.clone();
            glib::idle_add_local_once(move || {
                if let Some(w) = me.upgrade() {
                    w.scroll_to(&target);
                }
            });
        }
        let name = family_name.clone().or_else(|| other.clone()).unwrap_or_default();
        let light = self.choice.borrow().light;
        for (s, l, button) in &self.style_buttons {
            let available = self.choice.borrow().offers(*s);
            button.set_active(*s == style && (*s == Style::Dark || *l == light));
            button.set_sensitive(available && !self.applying.get());
            let tip = (!available).then(|| fill(&tr("%(theme)s has no %(style)s version"), &[("theme", &name), ("style", &s.label())]));
            button.set_tooltip_text(tip.as_deref());
        }
        self.style_note.set_text(&if has_family { String::new() } else { tr("This theme has a fixed style") });
        self.style_note.set_visible(!has_family);
        // Com o interruptor ligado, as amostras ficam esmaecidas, com a cor do papel marcada (se ela está entre
        // elas); continuam clicáveis: escolher uma desliga o modo
        self.auto_switch.set_active(auto);
        self.auto_switch.set_sensitive(!self.applying.get());
        if auto {
            self.flowbox.add_css_class("theme-auto");
        } else {
            self.flowbox.remove_css_class("theme-auto");
        }
        // A amostra da cor própria, quando a config tem uma
        self.custom_swatch.0.set_visible(custom.is_some());
        if let Some(custom) = &custom {
            *self.custom_color.borrow_mut() = custom.accent.clone();
            self.custom_swatch.0.set_tooltip_text(Some(&custom.caption()));
            self.custom_swatch.0.update_property(&[gtk4::accessible::Property::Label(&custom.caption())]);
        }
        // O destaque padrão exato não é uma das amostras: nenhuma marcada (a mais perto só dá a cor das pastas)
        if is_custom {
            self.flowbox.select_child(&self.custom_swatch.0);
        } else {
            match self.swatches.iter().find(|(n, _, _)| *n == color).filter(|_| !default_accent) {
                Some((_, child, _)) => self.flowbox.select_child(child),
                None => self.flowbox.unselect_all(),
            }
        }
        // Os ícones escolhidos na lista; os em uso fora dela (não instalados), nenhum
        let chosen_icons = self.choice.borrow().icons.clone();
        let position = self.icon_themes.borrow().iter().position(|t| t.id == chosen_icons);
        self.icons_dropdown.set_selected(position.map_or(gtk4::INVALID_LIST_POSITION, |p| p as u32));
        self.icons_dropdown.set_sensitive(!self.applying.get() && self.icons_model.n_items() > 0);
        self.sync_strips();
        // Uma cor que passou a ser uma das escondidas abre o resto; fechar depois é com a pessoa
        let chosen_color = self.choice.borrow().color.clone();
        if *self.last_color.borrow() != chosen_color {
            if layout::opens_more(&chosen_color) {
                self.more_colors.set_active(true);
            }
            *self.last_color.borrow_mut() = chosen_color;
        }
        self.update_colors();
        for (_, _, area) in &self.swatches {
            area.queue_draw();
        }
        self.custom_swatch.1.queue_draw();
        let css_notes = self.css_notes.borrow().join("\n");
        self.css_note.set_text(&css_notes);
        self.css_note.set_visible(!css_notes.is_empty());
        self.auto_dot.queue_draw();
        self.auto_note.set_text(&auto_note(wallpaper));
        self.auto_note.set_visible(!matches!(wallpaper, Some(Some(_))));
        self.auto_switch.set_tooltip_text(Some(&auto_note(wallpaper)));
        self.updating.set(false);
        // O padrão não é uma cor do Papirus: só o hex
        self.color_name.set_text(&if default_accent {
            accent.clone()
        } else if let Some(custom) = custom.as_ref().filter(|_| is_custom) {
            custom.caption()
        } else {
            format!("{color} · {accent}")
        });
        let snap = st::snap_note_with(theme.as_deref().unwrap_or_default(), self.snaps.get());
        self.snap_note.set_text(snap.as_deref().unwrap_or_default());
        self.snap_note.set_visible(snap.is_some());
        let chosen = theme.as_ref().and_then(|t| self.themes.borrow().get(t).cloned());
        let icons = chosen.as_ref().map_or_else(|| "?".to_string(), |t| self.icons_for(t));
        // A barra da prévia só fica clara se os componentes ficam: um tema sem a cor do fundo legível os deixa escuros
        let light_bar = style == Style::Light && swaydesk_common::gtk_theme::lit(theme.as_deref().unwrap_or_default(), light);
        let look = preview::Look { theme: theme.clone(), style, light: light_bar, accent: accent.clone(), color: color.clone(), icons: icons.clone() };
        self.preview.set(look.clone());
        self.update_thumbnails(&look);
        self.show_icon_samples(&look);
        // O foco de um GtkEntry é o do GtkText dentro dele: o has_focus() é sempre falso. Uma cor pela metade
        // também fica: a janela pode perder o teclado no meio da digitação
        let text = self.hex.text();
        let partial = !text.is_empty() && layout::typed_hex(&text).is_none();
        if !partial && !self.hex.state_flags().contains(gtk4::StateFlags::FOCUS_WITHIN) {
            let was = self.updating.replace(true);
            self.hex.set_text(if is_custom { &accent } else { "" });
            self.hex.remove_css_class("error");
            self.updating.set(was);
        }
        // O seletor começa na cor em uso, sem contar como escolha
        if let Ok(rgba) = gdk::RGBA::parse(&accent) {
            let was = self.updating.replace(true);
            self.picker.set_rgba(&rgba);
            self.updating.set(was);
        }
        // A cor das pastas só com o Papirus: com outros ícones, a nota diz que a cor muda só o destaque
        let papirus_icons = sp::is_papirus(&icons);
        let icons_label = self.icons_display(&icons);
        // O "?" (nenhum tema escolhido, ou nenhum tema de ícones) é só interno: o resumo diz "(none)"
        let folder_label = choice::color_label(&color);
        let folders = (self.papirus.get() && papirus_icons).then_some(folder_label.as_str());
        let mut parts = st::summary_parts(theme.as_deref(), Some(icons_label.as_str()).filter(|_| icons != "?"), folders);
        if let Some(new) = layout::new_accent(&self.config.borrow().accent, &accent, self.theme_applied()) {
            parts.push(fill_one(&tr("accent %s"), new));
        }
        // O que as seções esperam, também no resumo: quem fecha a janela sabe que havia pendência
        let mut sections = Vec::new();
        {
            let pending = self.wait.pending.borrow();
            for (group, name) in [(Group::Component, tr("Components")), (Group::App, tr("Outside apps")), (Group::Effect, tr("SwayFX effects"))] {
                let count = pending.count(group);
                if count > 0 {
                    sections.push(format!("{name} ({count})"));
                }
            }
            if pending.count(Group::Cursor) > 0 {
                sections.push(fill_one(&tr("cursor %s px"), pending.value(Group::Cursor, "cursor_size").unwrap_or_default()));
            }
        }
        let (parts, held) = plan::summary(&self.choice.borrow(), self.theme_applied(), parts, sections);
        let folders_note = (self.papirus.get() && !papirus_icons && icons != "?")
            .then(|| fill_one(&tr("The folders of %s don't change color: the color changes the accent only."), &icons_label));
        self.folders_note.set_visible(folders_note.is_some());
        self.folders_note.set_text(folders_note.as_deref().unwrap_or(""));
        let mut markup = format!("<b>{}</b> {}", glib::markup_escape_text(&tr("Will apply:")), glib::markup_escape_text(&parts.join(" · ")));
        if let Some(reason) = &held {
            markup = format!("{markup}\n{}", glib::markup_escape_text(reason));
        }
        self.summary.set_markup(&markup);
        // No destaque padrão, o aviso de variante fala do hex, não da amostra mais perto
        // A cor padrão e a própria não são amostras: o hex
        let hint_color = if default_accent || is_custom { accent.clone() } else { choice::color_label(&color) };
        // As pastas só pegam a cor com o Papirus instalado e em uso (a mesma condição do "pastas" do resumo)
        // Com a cor própria, as pastas ficam na cor delas: a dica não diz que elas pegam a exata
        let folders = self.papirus.get() && papirus_icons && !is_custom;
        self.hint.set_text(&self.hint_text(theme.as_deref().unwrap_or(""), &family_name, &hint_color, exact, family_accents, other.is_some(), folders));
        self.update_buttons();
    }

    /// Os modos com o tema escolhido (cada um na variante do estilo dele) e os cartões nas cores de cada tema.
    fn update_thumbnails(&self, look: &preview::Look) {
        let choice = self.choice.borrow();
        for ((style, light, _), thumb) in self.style_buttons.iter().zip(&self.mode_previews) {
            let theme = choice.family.as_ref().and_then(|f| sf::resolve(f, *style, &look.accent, &look.color)).or_else(|| look.theme.clone());
            thumb.set(preview::Look { theme, style: *style, light: *light, ..look.clone() });
        }
        for card in self.cards.borrow().iter() {
            let style = if card.has_style(look.style) { look.style } else if card.has_style(Style::Dark) { Style::Dark } else { Style::Light };
            let theme = card.family.as_ref().and_then(|f| sf::resolve(f, style, &look.accent, &look.color)).or_else(|| card.theme.as_ref().map(|t| t.name.clone()));
            let own = theme.as_ref().and_then(|t| self.themes.borrow().get(t).and_then(|t| t.accent.clone()));
            card.preview.set(preview::Look { theme, style, light: style == Style::Light && look.light, accent: own.unwrap_or_else(|| look.accent.clone()), ..look.clone() });
        }
    }

    /// Os ícones que o apply vai gravar: os escolhidos na lista ou, sem mudança nela, os que a troca de tema dá.
    /// Guardados por tema: o refresh roda a cada tecla da busca.
    fn icons_for(&self, chosen: &Theme) -> String {
        // O fundo que os componentes ficam com o tema, e não só o modo escolhido
        let light = swaydesk_common::gtk_theme::lit(&chosen.name, self.choice.borrow().light);
        if let Some(wanted) = self.choice.borrow().wanted_icons() {
            return st::resolve_icons(&wanted, chosen, light).unwrap_or(wanted);
        }
        let key = format!("{}\n{light}", chosen.name);
        if let Some(icons) = self.icons_cache.borrow().get(&key) {
            return icons.clone();
        }
        let icons = st::chosen_icons(chosen, &self.config.borrow(), light);
        self.icons_cache.borrow_mut().insert(key, icons.clone());
        icons
    }

    /// O aviso de outro desktop vem antes de tudo, somado ao do tema.
    fn hint_text(&self, theme: &str, family: &Option<String>, color: &str, exact: bool, family_accents: usize, other: bool, folders: bool) -> String {
        let foreign = st::foreign_desktop_note_here().map(|note| format!("{note}."));
        let theme_hint = self.theme_hint(theme, family, color, exact, family_accents, other, folders);
        foreign.into_iter().chain(Some(theme_hint)).filter(|line| !line.is_empty()).collect::<Vec<_>>().join("\n")
    }

    /// folders: as pastas pegam a cor (ícones Papirus); sem isso, a dica não fala delas.
    fn theme_hint(&self, theme: &str, family: &Option<String>, color: &str, exact: bool, family_accents: usize, other: bool, folders: bool) -> String {
        // Antes do tema que falta: num Sway puro, o padrão que falta nunca foi pedido
        if let Some(note) = self.unapplied.borrow().as_ref() {
            return format!("{note}.");
        }
        if let Some(note) = self.note.borrow().as_ref() {
            return fill_one(&tr("%s. Choose a theme to save it in the config."), note);
        }
        if let Some(note) = st::kde_colors_note(theme) {
            return format!("{note}."); // o mais importante: o estilo escolhido não vale para os apps GTK 3
        }
        if let Some(family) = family {
            if !exact && family_accents > 0 {
                let text = if folders {
                    tr("%(family)s has no %(color)s variant: it uses %(theme)s. The bar, the folders and the GTK 4 apps get the exact color.")
                } else {
                    tr("%(family)s has no %(color)s variant: it uses %(theme)s. The bar and the GTK 4 apps get the exact color.")
                };
                return fill(
                    &text,
                    &[("family", family), ("color", color), ("theme", theme)],
                );
            }
        }
        if (family.is_some() && family_accents == 0) || other {
            return if folders {
                tr("This theme keeps its own colors: the accent changes the bar, the folders and the GTK 4 apps.")
            } else {
                tr("This theme keeps its own colors: the accent changes the bar and the GTK 4 apps.")
            };
        }
        String::new()
    }

    fn update_buttons(&self) {
        let partial = self.partial_hex();
        self.hex_note.set_visible(partial);
        let invalid = if partial { gtk4::AccessibleInvalidState::True } else { gtk4::AccessibleInvalidState::False };
        self.hex.update_state(&[gtk4::accessible::State::Invalid(invalid)]);
        let pending = !self.wait.pending.borrow().is_empty();
        let (apply, revert) = plan::buttons(&self.choice.borrow(), self.theme_applied(), pending, partial, self.applying.get());
        self.apply_button.set_sensitive(apply);
        self.revert_button.set_sensitive(revert);
    }

    fn on_card_selected(&self) {
        if self.updating.get() {
            return;
        }
        let Some(index) = self.selected_card() else { return };
        if self.applying.get() {
            self.refresh(false); // a escolha é a que está sendo aplicada: os cartões voltam para ela
            return;
        }
        let picked = self.cards.borrow().get(index).map(|c| (c.family.clone(), c.theme.clone()));
        match picked {
            Some((Some(family), _)) => self.choice.borrow_mut().pick_family(&family),
            Some((None, Some(theme))) => self.choice.borrow_mut().pick_other(&theme),
            _ => return,
        }
        self.refresh(false);
    }

    fn on_style_toggled(&self, style: Style, light: bool, active: bool) {
        if self.updating.get() {
            return;
        }
        if !self.applying.get() && active {
            let mut choice = self.choice.borrow_mut();
            choice.style = style;
            if style == Style::Light {
                choice.light = light;
            }
        }
        self.refresh(false);
    }

    fn on_color_selected(&self) {
        if self.updating.get() {
            return;
        }
        if self.applying.get() {
            self.refresh(false);
            return;
        }
        let selected = self.flowbox.selected_children();
        let Some(child) = selected.first() else { return };
        if *child == self.custom_swatch.0 {
            let hex = self.choice.borrow().custom.as_ref().map(|c| c.accent.clone());
            if let Some(hex) = hex {
                self.choice.borrow_mut().pick_color(&hex);
                self.clear_partial_hex();
                self.refresh(false);
            }
            return;
        }
        if let Some((name, _, _)) = self.swatches.iter().find(|(_, c, _)| c == child) {
            self.choice.borrow_mut().pick_color(name); // uma cor escolhida à mão desliga o modo
            self.clear_partial_hex();
            self.refresh(false);
        }
    }

    fn clear_partial_hex(&self) {
        let text = self.hex.text();
        if !text.is_empty() && layout::typed_hex(&text).is_none() {
            let was = self.updating.replace(true);
            self.hex.set_text("");
            self.hex.remove_css_class("error");
            self.updating.set(was);
        }
    }

    fn on_auto_toggled(&self, active: bool) {
        if self.updating.get() {
            return;
        }
        self.clear_partial_hex();
        if !self.applying.get() {
            self.choice.borrow_mut().set_auto(active);
        }
        self.refresh(false);
    }

    fn visible_cards(&self) -> Vec<gtk4::FlowBoxChild> {
        let cards = self.cards.borrow();
        self.visible.borrow().iter().filter_map(|&i| cards.get(i).map(|c| c.child.clone())).collect()
    }

    fn selection_visible(&self) -> bool {
        self.themes_box.selected_children().first().is_some_and(|s| self.visible_cards().contains(s))
    }

    /// O primeiro resultado vira a escolha, se a de antes sumiu: a prévia e o Enter vão com a busca.
    /// Limpar a busca só muda o que aparece: a escolha fica.
    fn on_search(&self) {
        self.update_cards();
        if self.applying.get() || self.entry.text().trim().is_empty() {
            return;
        }
        if let Some(first) = self.visible_cards().first() {
            if !self.selection_visible() {
                self.themes_box.select_child(first);
            }
        }
    }

    /// As setas na busca andam pelos cartões que ela mostra.
    fn move_selection(&self, down: bool) {
        let visible = self.visible_cards();
        if visible.is_empty() {
            return;
        }
        let selected = self.themes_box.selected_children().into_iter().next();
        let at = selected.and_then(|s| visible.iter().position(|c| *c == s)).map_or(-1, |i| i as i64);
        let at = (at + if down { 1 } else { -1 }).clamp(0, visible.len() as i64 - 1) as usize;
        self.themes_box.select_child(&visible[at]);
        self.scroll_to(&visible[at]);
    }

    fn scroll_to(&self, card: &gtk4::FlowBoxChild) {
        let adjustment = self.scroller.vadjustment();
        let Some(bounds) = card.compute_bounds(&self.content) else { return };
        let (y, height) = (bounds.y() as f64, bounds.height() as f64);
        let (top, page) = (adjustment.value(), adjustment.page_size());
        if y < top || y + height > top + page {
            adjustment.set_value((y - page / 2.0).max(0.0));
        }
    }

    fn apply_selected(&self) {
        if self.applying.get() || self.applied() || self.partial_hex() {
            return;
        }
        // O tema só vai se mudou; das seções, só as chaves mudadas
        let pending = !self.wait.pending.borrow().is_empty();
        let action = plan::action(&self.choice.borrow(), self.theme_applied(), pending);
        let name = action.as_ref().and_then(|_| self.choice.borrow().theme()).unwrap_or_default();
        let extras = self.wait.pending.borrow().extras();
        let sent = extras.clone();
        if action.is_none() && extras.is_empty() {
            return;
        }
        self.set_applying(true);
        self.spinner.start();
        self.update_buttons();
        for (_, _, button) in &self.style_buttons {
            button.set_sensitive(false);
        }
        let text = if name.is_empty() { tr("Applying the changes...") } else { fill_one(&tr("Applying %s..."), &name) };
        #[allow(deprecated)]
        self.show_info(gtk4::MessageType::Info, &text, false);
        let me = self.me.clone();
        // Fechar a janela no meio não mata o trabalho: o aplicativo fica até o fim dele
        let hold = gio::Application::default().map(|app| app.hold());
        glib::MainContext::default().spawn_local(async move {
            let result = gio::spawn_blocking(move || choice::apply(action.as_ref(), &extras)).await;
            drop(hold);
            let Some(w) = me.upgrade() else { return };
            match result {
                // 1: aplicado, mas algum programa não acompanhou; 2: nada mudou, e a escolha fica para tentar de
                // novo. Sempre relê: uma mudança de fora durante a aplicação foi ignorada
                Ok((_, code, message, retry)) => {
                    w.finish(&name, code == 0, &message, code != 2);
                    // O que foi mandado sai; o que não valeu continua marcado, com o Aplicar ativo
                    w.wait.pending.borrow_mut().settle(&sent, &retry);
                    w.read_config();
                    w.refresh(false);
                }
                Err(_) => w.finish(&name, false, &fill_one(&tr("Could not update: %s"), if name.is_empty() { "config.toml" } else { &name }), false),
            }
        });
    }

    /// Durante o Aplicar, as seções não aceitam escolha: a que desfizesse a que está indo se perderia.
    fn set_applying(&self, applying: bool) {
        self.applying.set(applying);
        for widget in [self.cursor_size.row.upcast_ref::<gtk4::Widget>(), self.components.root.upcast_ref(), self.outside.section.upcast_ref(), self.effects.root.upcast_ref()] {
            widget.set_sensitive(!applying);
        }
    }

    #[allow(deprecated)]
    fn finish(&self, name: &str, ok: bool, message: &str, follow: bool) {
        self.set_applying(false);
        self.spinner.stop();
        // Uma escolha que esperou fica na tela, e o aviso não a dá por aplicada
        self.sync(follow && !self.choice.borrow().held());
        let held = plan::summary(&self.choice.borrow(), self.theme_applied(), Vec::new(), Vec::new()).1;
        let message = match held {
            Some(reason) if ok => format!("{message}\n{reason}").trim_start().to_string(),
            _ => message.to_string(),
        };
        let message = message.as_str();
        if ok {
            // Mais de uma nota (um aviso do gtk.css, os ícones): fica até a pessoa fechar. O do gtk.css também fica
            // à vista embaixo das amostras
            let text = if name.is_empty() {
                fill_one(&tr("Changes applied. %s"), message).trim_end().to_string()
            } else {
                fill(&tr("%(theme)s applied. %(message)s"), &[("theme", name), ("message", message)])
            };
            self.show_info(gtk4::MessageType::Info, &text, !message.contains('\n'));
        } else {
            self.show_info(gtk4::MessageType::Warning, message, false);
        }
    }

    #[allow(deprecated)]
    fn show_info(&self, kind: gtk4::MessageType, text: &str, hide: bool) {
        self.info.set_message_type(kind);
        self.info_label.set_text(text);
        self.info.set_visible(true);
        // Uma mensagem nova cancela o fechamento da anterior
        let stamp = self.info_stamp.get() + 1;
        self.info_stamp.set(stamp);
        if let Some(id) = self.hide_source.borrow_mut().take() {
            id.remove();
        }
        if hide {
            let me = self.me.clone();
            let id = glib::timeout_add_seconds_local_once(INFO_SECONDS, move || {
                if let Some(w) = me.upgrade() {
                    w.hide_source.borrow_mut().take();
                    if w.info_stamp.get() == stamp && !w.applying.get() {
                        w.info.set_visible(false);
                    }
                }
            });
            *self.hide_source.borrow_mut() = Some(id);
        }
    }
}

/// O pacote que a lista vazia sugere: um tema GTK dos repositórios do Debian, do Ubuntu e do Arch
const SUGGESTED_THEME_PACKAGE: &str = "gnome-themes-extra";

/// O texto da lista de temas sem nenhuma linha: com temas, é a busca que não achou nada; sem nenhum, diz o que
/// instalar. O pacote do app depende do gnome-themes-extra no Arch e o recomenda no Debian e no Ubuntu: a lista
/// fica sem temas com ele removido, ou instalado sem os Recommends
pub(crate) fn empty_text(any_theme: bool) -> String {
    if any_theme {
        tr("No theme found")
    } else {
        fill_one(&tr("No GTK themes are installed. Install one, such as %s."), SUGGESTED_THEME_PACKAGE)
    }
}

/// O que a amostra ao lado do interruptor mostra: a cor do papel ou por que vale o destaque padrão.
fn auto_note(wallpaper: Option<Option<&'static str>>) -> String {
    match wallpaper {
        Some(Some(name)) => format!("{} · {}", choice::color_label(name), papirus_color(name).unwrap_or_default()),
        Some(None) => fill_one(&tr("The wallpaper has no color: the default accent %s"), config::DEFAULT_ACCENT),
        None => fill_one(&tr("Wallpaper not found or not readable: %s"), &wa::wallpaper().display().to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_empty_list_says_what_to_install_only_without_any_theme() {
        // Sem catálogo (o i18n sem init), o inglês do código: o mesmo do empty_text do sway-theme-app
        assert_eq!(empty_text(true), "No theme found");
        assert_eq!(empty_text(false), "No GTK themes are installed. Install one, such as gnome-themes-extra.");
    }
}
