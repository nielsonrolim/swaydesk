//! O painel Janelas: a organização automática (o auto_tiling do config.toml) e os ajustes das janelas no
//! config.d/40-sway-tweaks.conf, o mesmo arquivo do Sway Tweaks, que não precisa estar instalado. Cada mudança grava
//! só as linhas dela, com a trava dos dois apps, e vai à sessão aberta pelo `swaymsg`. O que o outro app grava aparece
//! aqui na hora; um valor que um arquivo lido depois define aparece travado, com o arquivo e a linha. As regras são do
//! swaydesk-settings-logic (windows, windows_file).
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk4::prelude::*;
use gtk4::{gio, glib};
use swaydesk_common::config_edit::{self, Edit, Value as Toml};
use swaydesk_common::i18n::{ptr, tr};
use swaydesk_common::{config, paths, sway_conf};
pub(crate) use swaydesk_help_logic::parse::real;
use swaydesk_help_logic::parse::{commands_around, read_limited, Around, Command, Doubt, Env};
use swaydesk_settings_logic::desktop::exec_line;
use swaydesk_settings_logic::input::Unread;
use swaydesk_settings_logic::windows::{
    border_parts, border_value, live, modifier_of, read, with_modifier, without_xwayland, Key, Live, Origin, Session, Shown, Value,
    BORDER_WIDTH, FILE,
};
use swaydesk_settings_logic::windows_file::{change, checks, sway_check, Error, Place};

use crate::desktop::{heading_with_note, load, with};
use crate::input::{has_sway, keep_open, swaymsg, typing};
use crate::region::line;

const TWEAKS: &str = "sway-tweaks";
/// Quanto um número ou a barra da opacidade ficam parados antes de gravar.
const SETTLE: Duration = Duration::from_millis(400);

/// O config do Sway como está no disco: os comandos, na ordem da leitura, e onde o nosso arquivo entra.
#[derive(Clone, Debug, Default)]
pub(crate) struct Conf {
    pub commands: Vec<Command>,
    pub doubts: Vec<Doubt>,
    pub place: Option<usize>,
    pub ours: PathBuf,
    /// A posição do 80-input.conf, dos painéis Teclado e Mouse e touchpad.
    pub input_place: Option<usize>,
    /// O config não lê o nosso arquivo, e ele pode ter opções do teclado (só para os painéis delas).
    pub left_out: bool,
    /// O config principal, se não se consegue lê-lo: dele não se sabe nada.
    pub unread: Option<PathBuf>,
    /// A linha que venceria a das opções do teclado onde quer que o painel a gravasse (só para os painéis delas),
    /// e a lista dela, quando é a de um teclado só.
    pub later: Option<(Unread, Option<Vec<String>>)>,
    /// As variáveis que valem no nosso arquivo.
    pub vars: HashMap<String, String>,
}

/// Lê o config (bloqueia: rodar no gio::spawn_blocking).
pub(crate) fn conf() -> Conf {
    conf_of(&main_config())
}

/// O mesmo sem perguntar nada ao Sway, que pode demorar: o que se lê com a trava na mão.
pub(crate) fn conf_of(main: &Path) -> Conf {
    let env = Env::from_process();
    let file = sway_conf::config_d_file(FILE);
    let input = crate::input::file();
    let text = read_limited(main);
    // Sem Sway, um config que não existe não tem nada; o que o Sway carregou e daqui não se lê, não se sabe
    let unread = text.is_none() && (has_sway() || main.exists());
    // Fora de uma sessão do Sway e sem um config da pessoa, vale o do pacote, que lê o config.d
    let text = text.unwrap_or_else(|| if unread { String::new() } else { include_line() });
    let Around { commands, doubts, places, vars } = commands_around(&text, main, &env, &[&file, &input]);
    let unread = unread.then(|| main.into());
    Conf { commands, doubts, place: places[0], ours: real(&file), input_place: places[1], left_out: false, unread, later: None, vars }
}

/// A linha que põe no config do Sway os arquivos dos três painéis.
pub(crate) fn include_line() -> String {
    format!("include {}/*", sway_conf::config_d_file(FILE).parent().unwrap_or(Path::new("")).display())
}

/// O aviso de um config principal que não se consegue ler: a linha do `include` não o resolveria.
pub(crate) fn unread_text(main: &Path) -> String {
    let text = tr("Settings can't read %(file)s, so it can't tell which of these settings the login will use");
    with(text, "file", &main.display().to_string())
}

/// O config principal que o Sway carregou; sem ele, o que a sessão usaria. Pergunta ao Sway: antes de pegar a trava.
pub(crate) fn main_config() -> PathBuf {
    let loaded = has_sway()
        .then(|| swaymsg(&["-r", "-t", "get_version"]).ok())
        .flatten()
        .and_then(|out| serde_json::from_str::<serde_json::Value>(&out).ok())
        .and_then(|version| version.get("loaded_config_file_name")?.as_str().map(PathBuf::from))
        .filter(|path| path.is_absolute());
    loaded.unwrap_or_else(|| {
        swaydesk_help_logic::main_config_path(&Env::from_process(), paths::package_session(), std::env::current_exe().ok().as_deref())
    })
}

/// O arquivo e a trava, e a conferência pelo Sway.
pub(crate) fn place() -> Result<(Place, PathBuf), String> {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|p| p.is_absolute());
    let runtime = runtime.ok_or("XDG_RUNTIME_DIR is not set")?;
    Ok((Place::of_session(&runtime), runtime))
}

/// Confere o arquivo novo em até `limit`, contando a leitura do config principal, `main`.
pub(crate) fn check(runtime: &Path, main: &Path, new: &Path, limit: Duration) -> Result<(), String> {
    let start = Instant::now();
    // O config inteiro só é lido se uma linha da pessoa usa uma variável dele
    let vars = if read_limited(new).is_some_and(|text| text.contains('$')) { conf_of(main).vars } else { HashMap::new() };
    sway_check(Path::new("sway"), runtime, limit.saturating_sub(start.elapsed()), new, &vars)
}

pub(crate) fn error_text(error: &Error) -> String {
    match error {
        Error::Io(err) => err.to_string(),
        Error::OldLine(err) => with(tr("the old line is still in 80-input.conf and wins: %(error)s"), "error", &err.to_string()),
        Error::Busy => tr("Sway Tweaks is saving; try again"),
        Error::Locked(locked) => crate::input::locked_text(locked),
        Error::Refused(_) => tr("The settings file can't take this change"),
        Error::Sway(text) => text.clone(),
    }
}

fn could_not_save(error: &str) -> String {
    with(tr("Could not save:\n%(error)s"), "error", error)
}

/// Uma mudança que a pessoa fez.
#[derive(Clone, Debug)]
enum Change {
    Window(Key, Option<String>),
    /// O auto_tiling do config.toml.
    Tiling(Option<String>),
}

impl Change {
    fn same_setting(&self, other: &Change) -> bool {
        match (self, other) {
            (Change::Window(a, _), Change::Window(b, _)) => a == b,
            (Change::Tiling(_), Change::Tiling(_)) => true,
            _ => false,
        }
    }

    /// Grava e aplica (bloqueia). O erro é a mensagem inteira para a pessoa.
    fn run(&self) -> Result<(), String> {
        match self {
            Change::Window(key, value) => {
                let (place, runtime) = place().map_err(|err| could_not_save(&err))?;
                let main = main_config();
                change(&place, *key, value.as_deref(), checks(|new, limit| check(&runtime, &main, new, limit)))
                    .map_err(|err| could_not_save(&error_text(&err)))?;
                if !has_sway() {
                    return Ok(());
                }
                apply(*key).map_err(|err| with(tr("Saved, but not applied:\n%(error)s"), "error", &err))
            }
            Change::Tiling(value) => {
                let key = "auto_tiling".to_string();
                let edit = match value {
                    Some(value) => Edit::Set(key, Toml::Str(value.clone())),
                    None => Edit::Remove(key),
                };
                config_edit::write(&config::path(), &[edit]).map_err(|err| could_not_save(&err))?;
                // Pelo Sway: o programa que arruma as janelas nasce com o ambiente da sessão, e não filho da Central
                let Some(program) = autotiling().filter(|_| has_sway()) else { return Ok(()) };
                let line = exec_line(&program, &["apply"]).ok_or_else(|| tr("The change was saved, but not applied"))?;
                swaymsg(&["exec", &line]).map(|_| ()).map_err(|err| with(tr("Saved, but not applied:\n%(error)s"), "error", &err))
            }
        }
    }
}

/// O programa da sessão do Swaydesk que liga e desliga a organização automática.
fn autotiling() -> Option<PathBuf> {
    paths::in_session_loop("sway-autotiling")
}

fn apply(key: Key) -> Result<(), String> {
    let conf = conf();
    let stamp = glib::real_time().to_string();
    let tree = swaymsg(&["-r", "-t", "get_tree"]).ok().and_then(|tree| serde_json::from_str(&tree).ok()).unwrap_or_default();
    let commands = match live(&conf.commands, conf.place, &conf.ours, key, &Session::of(&tree), &stamp) {
        Live::Commands(commands) => commands,
        Live::Reload => return swaymsg(&["reload"]).map(|_| ()),
    };
    let send = |commands: &[String]| match swaymsg(&[&commands.join("; ")]) {
        // Um critério sem janela nenhuma aberta não é erro
        Err(err) if err.lines().all(|l| l == "No matching node.") => Ok(()),
        other => other.map(|_| ()),
    };
    match send(&commands) {
        // Um Sway sem o XWayland para a lista no primeiro critério que não conhece
        Err(err) if err.contains("is not recognized") => send(&without_xwayland(&commands)),
        other => other,
    }
}

/// O controle de um ajuste.
enum Control {
    /// Uma lista fixa, com o valor de cada item.
    Choice(gtk4::DropDown, &'static [&'static str]),
    /// A tecla do mouse: a posição na lista do with_modifier.
    Modifier(gtk4::DropDown),
    Number(gtk4::SpinButton, u32),
    Border(gtk4::DropDown, gtk4::SpinButton),
    Percent(gtk4::Scale),
}

struct Row {
    key: Key,
    control: Control,
    /// O que fica travado quando outro arquivo vence.
    widget: gtk4::Widget,
    restore: gtk4::Button,
    /// De onde vem um valor travado, ou o valor que o painel não sabe escrever.
    warning: gtk4::Label,
    note: gtk4::Label,
    /// Quantos itens a lista tem sem o "Personalizado".
    items: u32,
    shown: RefCell<Option<Shown>>,
    settling: RefCell<Option<glib::SourceId>>,
    /// Um valor novo chegou no meio da digitação: a linha é preenchida quando a pessoa sair do campo.
    stale: Cell<bool>,
}

struct Panel {
    tiling: gtk4::DropDown,
    tiling_restore: gtk4::Button,
    /// O programa da organização escolhida, se ele falta.
    tiling_warning: gtk4::Label,
    rows: Vec<Rc<Row>>,
    borders_note: gtk4::Label,
    hint: gtk4::Label,
    status: gtk4::Label,
    filling: Cell<bool>,
    pending: RefCell<Vec<Change>>,
    running: RefCell<Option<Change>>,
    /// Uma leitura velha não pinta por cima de uma mais nova.
    reading: Cell<u32>,
}

/// O que o painel mostra, lido fora da thread da janela.
struct Now {
    conf: Conf,
    tiling: Option<String>,
}

const TILINGS: [&str; 3] = ["none", "spiral", "main-stack"];
/// O programa de cada uma, que o sway-autotiling inicia.
const TILING_PROGRAMS: [Option<&str>; 3] = [None, Some("autotiling"), Some("swaydesk-main-stack")];
const SMART_GAPS: [&str; 3] = ["off", "on", "inverse_outer"];
const FOCUS: [&str; 3] = ["yes", "no", "always"];

fn button_note(inverse: bool) -> String {
    if inverse {
        tr("While it's held, the right button moves the window and the left one resizes it")
    } else {
        tr("While it's held, the left button moves the window and the right one resizes it")
    }
}

impl Row {
    fn spin(&self) -> Option<&gtk4::SpinButton> {
        match &self.control {
            Control::Number(spin, _) | Control::Border(_, spin) => Some(spin),
            _ => None,
        }
    }

    /// Põe o valor no controle, sem gravar (o painel está enchendo).
    fn fill(&self, shown: Shown) {
        let (known, custom) = match &shown.value {
            Value::Known(value) => (value.as_str(), None),
            Value::Custom(line) => ("", Some(line)),
        };
        match &self.control {
            Control::Choice(list, values) => self.select(list, values.iter().position(|v| *v == known)),
            Control::Modifier(list) => self.select(list, modifier_of(known)),
            Control::Number(spin, top) => {
                let value = known.parse().unwrap_or(0.0);
                // Um valor de fora da faixa do painel aparece como está
                spin.set_range(f64::min(value, 0.0), f64::max(value, f64::from(*top)));
                spin.set_value(value);
            }
            Control::Border(list, spin) => {
                let parts = border_parts(known);
                self.select(list, parts.map(|(style, _)| style));
                if let Some((_, Some(width))) = parts {
                    spin.set_range(0.0, f64::from(width.max(20)));
                    spin.set_value(f64::from(width));
                } else if spin.value() == 0.0 {
                    // Sem borda agora: a linha que a pessoa escolher tem de se ver
                    spin.set_value(f64::from(BORDER_WIDTH));
                }
                spin.set_sensitive(matches!(parts, Some((_, Some(_)))));
            }
            Control::Percent(scale) => scale.set_value(known.parse().unwrap_or(100.0)),
        }
        if self.key == Key::FloatingModifier {
            self.note.set_text(&button_note(known.ends_with(" inverse")));
        }
        let locked = matches!(shown.from, Origin::Locked { .. } | Origin::NotRead);
        self.widget.set_sensitive(!locked);
        self.restore.set_visible(shown.from == Origin::Ours);
        let mut notes = Vec::new();
        if let Some(line) = custom {
            notes.push(with(tr("Custom: %(line)s"), "line", line));
        }
        if let Origin::Locked { file, number } = &shown.from {
            let name = file.file_name().unwrap_or_default().to_string_lossy();
            let text = with(tr("Set in %(file)s, line %(line)s, which wins over this setting"), "line", &number.to_string());
            notes.push(with(text, "file", &name));
        }
        self.warning.set_text(&notes.join("\n"));
        self.warning.set_visible(!notes.is_empty());
        *self.shown.borrow_mut() = Some(shown);
    }

    /// Escolhe o item, ou o "Personalizado", que só existe enquanto é o valor.
    fn select(&self, list: &gtk4::DropDown, at: Option<usize>) {
        let Some(model) = list.model().and_downcast::<gtk4::StringList>() else { return };
        if at.is_none() && model.n_items() == self.items {
            model.append(&tr("Custom"));
        }
        list.set_selected(at.map_or(self.items, |at| at as u32));
        if at.is_some() && model.n_items() > self.items {
            model.remove(self.items);
        }
    }

    /// O valor escolhido no controle; None no "Personalizado", que não é uma escolha.
    fn chosen(&self) -> Option<String> {
        let item = |list: &gtk4::DropDown| Some(list.selected()).filter(|at| *at < self.items).map(|at| at as usize);
        match &self.control {
            Control::Choice(list, values) => item(list).map(|at| values[at].to_string()),
            Control::Modifier(list) => {
                let shown = self.shown.borrow();
                let current = match shown.as_ref().map(|s| &s.value) {
                    Some(Value::Known(value)) => value.as_str(),
                    _ => "",
                };
                item(list).map(|at| with_modifier(current, at))
            }
            Control::Number(spin, _) => Some(spin.value_as_int().to_string()),
            Control::Border(list, spin) => item(list).map(|at| border_value(at, spin.value_as_int().max(0) as u32)),
            Control::Percent(scale) => Some(format!("{:.0}", scale.value())),
        }
    }
}

impl Panel {
    fn refresh(self: &Rc<Self>) {
        let turn = self.reading.get().wrapping_add(1);
        self.reading.set(turn);
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let now = gio::spawn_blocking(|| Now { conf: conf(), tiling: load().value("auto_tiling") }).await;
            let (Ok(now), Some(panel)) = (now, weak.upgrade()) else { return };
            if panel.reading.get() == turn {
                panel.fill(now);
            }
        });
    }

    /// Se uma mudança deste ajuste ainda não foi gravada: o controle fica com o que a pessoa escolheu.
    fn busy(&self, change: &Change) -> bool {
        self.pending.borrow().iter().chain(self.running.borrow().iter()).any(|c| c.same_setting(change))
    }

    fn fill(&self, now: Now) {
        self.filling.set(true);
        if !self.busy(&Change::Tiling(None)) {
            let value = now.tiling.as_deref();
            let at = value.and_then(|v| TILINGS.iter().position(|t| *t == v)).unwrap_or(0);
            self.tiling.set_selected(at as u32);
            self.tiling_restore.set_visible(value.is_some());
            let missing = TILING_PROGRAMS[at].filter(|program| !crate::installed(program));
            let text = tr("This arrangement needs %(program)s, which isn't installed");
            self.tiling_warning.set_text(&missing.map(|program| with(text, "program", program)).unwrap_or_default());
            self.tiling_warning.set_visible(missing.is_some());
        }
        for row in &self.rows {
            if row.settling.borrow().is_some() || self.busy(&Change::Window(row.key, None)) {
                continue;
            }
            if row.spin().is_some_and(typing) {
                row.stale.set(true);
                continue;
            }
            row.fill(read(&now.conf.commands, now.conf.place, &now.conf.ours, row.key));
        }
        self.borders_note.set_visible(smart_borders(&now.conf.commands));
        self.hint.set_visible(now.conf.place.is_none());
        if let Some(main) = &now.conf.unread {
            self.hint.set_text(&unread_text(main));
        } else if now.conf.place.is_none() {
            self.hint.set_text(&with(
                tr("Your Sway config may not read these settings. To use them, add this line to it, in place of any include of a single file from the same folder:\n%(line)s"),
                "line",
                &include_line(),
            ));
        }
        self.filling.set(false);
    }

    fn say(&self, result: &Result<(), String>) {
        match result {
            Ok(()) if has_sway() => self.status.set_text(&tr("Changes apply at once")),
            Ok(()) => self.status.set_text(&tr("Saved. Changes apply at the next login")),
            Err(err) => self.status.set_text(err),
        }
        if result.is_err() {
            self.status.add_css_class("error");
        } else {
            self.status.remove_css_class("error");
        }
        self.status.set_visible(true);
    }

    /// Entra na fila: uma gravação por vez, e a última escolha de cada ajuste.
    fn change(self: &Rc<Self>, change: Change) {
        {
            let mut pending = self.pending.borrow_mut();
            pending.retain(|c| !c.same_setting(&change));
            pending.push(change);
        }
        if self.running.borrow().is_none() {
            self.next();
        }
    }

    fn next(self: &Rc<Self>) {
        let change = {
            let mut pending = self.pending.borrow_mut();
            if pending.is_empty() {
                return;
            }
            pending.remove(0)
        };
        *self.running.borrow_mut() = Some(change.clone());
        // Forte: a mudança termina de gravar e de se aplicar mesmo com a página fora da tela
        let (panel, open) = (Rc::clone(self), keep_open());
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(move || change.run()).await.unwrap_or_else(|_| Err(could_not_save("")));
            *panel.running.borrow_mut() = None;
            panel.say(&result);
            // Também num erro: o controle volta ao que vale
            panel.refresh();
            panel.next();
            drop(open);
        });
    }

    fn row_changed(self: &Rc<Self>, row: &Rc<Row>, settle: bool) {
        if self.filling.get() {
            return;
        }
        if let Some(source) = row.settling.borrow_mut().take() {
            source.remove();
        }
        // Forte, com a Central aberta: um número é gravado também se a janela fechar antes
        let (panel, row_then, open) = (Rc::clone(self), Rc::clone(row), keep_open());
        let value = row.chosen();
        let save = move || {
            row_then.settling.borrow_mut().take();
            if let Some(value) = value {
                panel.change(Change::Window(row_then.key, Some(value)));
            }
            drop(open);
        };
        if settle {
            *row.settling.borrow_mut() = Some(glib::timeout_add_local_once(SETTLE, save));
        } else {
            save();
        }
    }
}

/// Se uma janela sozinha fica sem borda (o smart_borders do config do Swaydesk).
fn smart_borders(commands: &[Command]) -> bool {
    let words = |line: &str| line.split_whitespace().map(str::to_ascii_lowercase).collect::<Vec<_>>();
    let last = commands.iter().rev().map(|c| words(&c.line)).find(|w| w.first().is_some_and(|w| w == "smart_borders"));
    last.is_some_and(|w| w.get(1).is_some_and(|v| matches!(v.as_str(), "on" | "yes" | "true" | "enable" | "enabled" | "no_gaps")))
}

fn boxed_list() -> gtk4::ListBox {
    let list = gtk4::ListBox::new();
    list.set_selection_mode(gtk4::SelectionMode::None);
    list.add_css_class("boxed-list");
    list
}

fn append(list: &gtk4::ListBox, child: &impl IsA<gtk4::Widget>) {
    let item = gtk4::ListBoxRow::new();
    item.set_activatable(false);
    item.set_child(Some(child));
    list.append(&item);
}

fn drop_down(items: &[String]) -> gtk4::DropDown {
    let items: Vec<&str> = items.iter().map(String::as_str).collect();
    gtk4::DropDown::from_strings(&items)
}

fn restore_button() -> gtk4::Button {
    let button = swaydesk_ui::icon_button("edit-undo-symbolic", &tr("Restore"));
    button.add_css_class("flat");
    button.set_valign(gtk4::Align::Center);
    button.set_visible(false);
    button
}

/// Uma linha do painel: o nome, a nota, o Restaurar e o controle, com o aviso embaixo da nota.
fn row(list: &gtk4::ListBox, key: Key, name: &str, note: &str, control: Control) -> Rc<Row> {
    let (widget, items): (gtk4::Widget, u32) = match &control {
        Control::Choice(drop, values) => (drop.clone().upcast(), values.len() as u32),
        Control::Modifier(drop) => (drop.clone().upcast(), drop.model().map_or(0, |m| m.n_items())),
        Control::Number(spin, _) => (spin.clone().upcast(), 0),
        Control::Percent(scale) => (scale.clone().upcast(), 0),
        Control::Border(drop, spin) => {
            let both = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
            both.append(drop);
            both.append(spin);
            (both.upcast(), 3)
        }
    };
    let line = line(name, note, &widget);
    // O leitor de tela lê o controle, e não a caixa dos dois da borda
    if let Control::Border(drop, spin) = &control {
        drop.update_property(&[gtk4::accessible::Property::Label(&format!("{name}: {}", tr("Style")))]);
        spin.update_property(&[gtk4::accessible::Property::Label(&format!("{name}: {}", tr("Width, in pixels")))]);
    }
    let restore = restore_button();
    line.insert_child_after(&restore, line.first_child().as_ref());
    let note = line.first_child().and_then(|texts| texts.last_child()).and_downcast::<gtk4::Label>().unwrap_or_default();
    let warning = warning_label(&line);
    append(list, &line);
    let (shown, settling, stale) = Default::default();
    Rc::new(Row { key, control, widget, restore, warning, note, items, shown, settling, stale })
}

/// O aviso de uma linha, embaixo da nota dela.
fn warning_label(line: &gtk4::Box) -> gtk4::Label {
    let warning = gtk4::Label::new(None);
    warning.add_css_class("setting-warning");
    warning.add_css_class("caption");
    warning.set_xalign(0.0);
    warning.set_wrap(true);
    warning.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
    warning.set_visible(false);
    if let Some(texts) = line.first_child().and_downcast::<gtk4::Box>() {
        texts.append(&warning);
    }
    warning
}

fn spin(top: u32) -> gtk4::SpinButton {
    gtk4::SpinButton::with_range(0.0, f64::from(top), 1.0)
}

fn border() -> Control {
    Control::Border(drop_down(&[tr("Line"), tr("Title bar"), tr("No border")]), spin(20))
}

fn percent() -> gtk4::Scale {
    let scale = gtk4::Scale::with_range(gtk4::Orientation::Horizontal, 80.0, 100.0, 1.0);
    scale.update_property(&[gtk4::accessible::Property::Label(&tr("App windows"))]);
    scale.set_width_request(200);
    scale.set_draw_value(true);
    scale.set_value_pos(gtk4::PositionType::Left);
    scale.set_format_value_func(|_, value| format!("{value:.0}%"));
    scale
}

/// Avisa quando os arquivos mudam por fora: o Sway Tweaks, ou um editor. Os monitores valem enquanto existirem.
pub(crate) fn watch(changed: impl Fn() + 'static) -> Vec<gio::FileMonitor> {
    let file = sway_conf::config_d_file(FILE);
    let mut folders: Vec<PathBuf> = [Some(file.as_path()), Some(real(&file).as_path()), Some(config::path().as_path())]
        .into_iter()
        .filter_map(|f| f?.parent().map(Path::to_path_buf))
        .collect();
    folders.sort();
    folders.dedup();
    let changed = Rc::new(changed);
    let waiting = Rc::new(Cell::new(false));
    let monitor = |folder: &PathBuf| {
        let monitor = gio::File::for_path(folder).monitor_directory(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE).ok()?;
        let (changed, waiting) = (changed.clone(), waiting.clone());
        monitor.connect_changed(move |_, _, _, _| {
            // Uma gravação dá vários avisos: uma leitura só, um pouco depois
            if !waiting.replace(true) {
                let (changed, waiting) = (changed.clone(), waiting.clone());
                glib::timeout_add_local_once(Duration::from_millis(200), move || {
                    waiting.set(false);
                    changed();
                });
            }
        });
        Some(monitor)
    };
    folders.iter().filter_map(monitor).collect()
}

pub fn page() -> gtk4::Widget {
    let content = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
    content.set_margin_top(24);
    content.set_margin_bottom(24);
    content.set_margin_start(24);
    content.set_margin_end(24);
    content.set_halign(gtk4::Align::Center);
    content.set_width_request(560);
    let section = |title: String, note: String| {
        let (header, label) = heading_with_note(&title, &note);
        label.set_visible(!note.is_empty());
        content.append(&header);
        let list = boxed_list();
        content.append(&list);
        (header, label, list)
    };

    let tiling = drop_down(&[ptr("tiling", "None"), tr("Spiral"), tr("Main and stack")]);
    let tiling_restore = restore_button();
    let (header, _, list) = section(tr("Automatic tiling"), String::new());
    let tiling_line = line(&tr("Arrange new windows"), &tr("None: each window opens next to the one in use"), &tiling);
    tiling_line.insert_child_after(&tiling_restore, tiling_line.first_child().as_ref());
    let tiling_warning = warning_label(&tiling_line);
    append(&list, &tiling_line);
    // Num Sway sem a sessão do Swaydesk, nada lê a chave
    let here = autotiling().is_some();
    header.set_visible(here);
    list.set_visible(here);

    let mut rows = Vec::new();
    let (_, borders_note, list) = section(tr("Borders"), tr("A window alone on its workspace has no border"));
    let note = tr("Style and width, in pixels");
    rows.push(row(&list, Key::Border, &tr("Tiled windows"), &note, border()));
    rows.push(row(&list, Key::FloatingBorder, &tr("Floating windows"), &note, border()));

    let (_, _, list) = section(tr("Gaps"), String::new());
    rows.push(row(&list, Key::GapsInner, &tr("Between windows"), &tr("In pixels"), Control::Number(spin(100), 100)));
    let note = tr("In pixels, added to the one between windows");
    rows.push(row(&list, Key::GapsOuter, &tr("At the screen edges"), &note, Control::Number(spin(100), 100)));
    let single = drop_down(&[tr("Keep the gaps"), tr("No gaps"), tr("Only the outer gaps")]);
    rows.push(row(&list, Key::SmartGaps, &tr("With a single window"), "", Control::Choice(single, &SMART_GAPS)));

    let (_, _, list) = section(tr("Opacity"), String::new());
    let note = tr("The whole window, with its text and pictures. The bar, dock and popups have theirs in Appearance");
    rows.push(row(&list, Key::Opacity, &tr("App windows"), &note, Control::Percent(percent())));

    let (_, _, list) = section(tr("Mouse"), String::new());
    let focus = drop_down(&[tr("Yes"), tr("No"), tr("Always, even across screens")]);
    rows.push(row(&list, Key::FocusFollowsMouse, &tr("Focus follows the mouse"), "", Control::Choice(focus, &FOCUS)));
    let keys = drop_down(&["Super".into(), "Alt".into(), "Ctrl".into(), "Shift".into(), ptr("key", "None")]);
    rows.push(row(&list, Key::FloatingModifier, &tr("Key to move and resize"), &button_note(false), Control::Modifier(keys)));

    let more = gtk4::Button::with_label(&tr("More options in Sway Tweaks"));
    more.set_halign(gtk4::Align::Start);
    more.set_visible(crate::installed(TWEAKS));
    content.append(&more);

    let text = || {
        let label = gtk4::Label::new(None);
        label.add_css_class("dim-label");
        label.set_xalign(0.0);
        label.set_wrap(true);
        label.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
        label.set_max_width_chars(70);
        label.set_selectable(true);
        label.set_visible(false);
        content.append(&label);
        label
    };
    let panel = Rc::new(Panel {
        tiling: tiling.clone(),
        tiling_restore: tiling_restore.clone(),
        tiling_warning,
        rows,
        borders_note,
        hint: text(),
        // Embaixo: uma mensagem que aparece não empurra os controles
        status: text(),
        filling: Cell::new(false),
        pending: RefCell::default(),
        running: RefCell::default(),
        reading: Cell::new(0),
    });

    let weak = Rc::downgrade(&panel);
    tiling.connect_selected_notify(move |list| {
        let Some(panel) = weak.upgrade().filter(|p| !p.filling.get()) else { return };
        panel.change(Change::Tiling(TILINGS.get(list.selected() as usize).map(|t| t.to_string())));
    });
    let weak = Rc::downgrade(&panel);
    tiling_restore.connect_clicked(move |_| {
        if let Some(panel) = weak.upgrade() {
            panel.change(Change::Tiling(None));
        }
    });
    for row in &panel.rows {
        let on_change = |settle: bool| {
            let (panel, row) = (Rc::downgrade(&panel), Rc::downgrade(row));
            move || {
                if let (Some(panel), Some(row)) = (panel.upgrade(), row.upgrade()) {
                    panel.row_changed(&row, settle);
                }
            }
        };
        let (at_once, settled) = (on_change(false), on_change(true));
        match &row.control {
            Control::Choice(list, _) | Control::Modifier(list) => {
                list.connect_selected_notify(move |_| at_once());
            }
            Control::Number(spin, _) => {
                spin.connect_value_changed(move |_| settled());
            }
            Control::Border(list, spin) => {
                list.connect_selected_notify(move |_| at_once());
                spin.connect_value_changed(move |_| settled());
            }
            Control::Percent(scale) => {
                scale.connect_value_changed(move |_| settled());
            }
        }
        if let Some(spin) = row.spin() {
            let focus = gtk4::EventControllerFocus::new();
            let (weak, row_then) = (Rc::downgrade(&panel), Rc::downgrade(row));
            focus.connect_leave(move |_| {
                if let (Some(panel), true) = (weak.upgrade(), row_then.upgrade().is_some_and(|row| row.stale.take())) {
                    panel.refresh();
                }
            });
            spin.add_controller(focus);
        }
        let (weak, row_then) = (Rc::downgrade(&panel), Rc::downgrade(row));
        row.restore.connect_clicked(move |_| {
            let (Some(panel), Some(row)) = (weak.upgrade(), row_then.upgrade()) else { return };
            // Um número que ainda ia ser gravado não volta por cima do Restaurar
            if let Some(source) = row.settling.borrow_mut().take() {
                source.remove();
            }
            panel.change(Change::Window(row.key, None));
        });
    }
    let weak = Rc::downgrade(&panel);
    more.connect_clicked(move |_| {
        let Some(panel) = weak.upgrade() else { return };
        if let Err(err) = swaydesk_ui::cmd::spawn_app(TWEAKS, &[] as &[&str]) {
            panel.say(&Err(crate::could_not_open(TWEAKS, &err)));
        }
    });

    let scroll = gtk4::ScrolledWindow::new();
    let weak = Rc::downgrade(&panel);
    let monitors = watch(move || {
        if let Some(panel) = weak.upgrade() {
            panel.refresh();
        }
    });
    scroll.connect_map(move |_| {
        // Os monitores e o painel vivem com a página
        let _ = &monitors;
        panel.refresh();
    });
    scroll.set_hscrollbar_policy(gtk4::PolicyType::Never);
    scroll.set_vexpand(true);
    scroll.set_child(Some(&crate::centered::centered(&content)));
    scroll.upcast()
}
