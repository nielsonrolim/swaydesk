//! O que os painéis Teclado e Mouse e touchpad dividem: o 80-input.conf (gravado pelo sway_conf, que recusa um
//! config.d ligado a um repositório git), o que o Sway diz agora (GET_INPUTS, GET_CONFIG) e a aplicação ao vivo
//! pelo `swaymsg`, uma por vez: as chaves mudadas durante uma aplicação se juntam e vão na seguinte.
//! As regras são do swaydesk-settings-logic (input, keyboard, mouse).
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{gio, glib};
use swaydesk_common::i18n::tr;
use swaydesk_common::sway_conf;
use swaydesk_help_logic::parse::{commands, read_limited, Env};
use swaydesk_settings_logic::input::{self as logic, gives_options, may_give_options, options_to_change, own_options, Device, InputConf, Locked, Setting, Unread, FILE_NAME};
use swaydesk_settings_logic::windows_file::{change_options, checks, hold, Options, Order};

use crate::desktop::{read, with};
use crate::windows::Conf;

pub(crate) fn file() -> PathBuf {
    sway_conf::config_d_file(FILE_NAME)
}

/// Se há um Sway para falar com ele agora.
pub(crate) fn has_sway() -> bool {
    std::env::var_os("SWAYSOCK").is_some_and(|s| !s.is_empty())
}

/// A saída do `swaymsg` com estes argumentos, se ele saiu bem.
pub(crate) fn swaymsg(args: &[&str]) -> Result<String, String> {
    let mut command = std::process::Command::new("swaymsg");
    command.args(args).stdin(std::process::Stdio::null());
    let output = swaydesk_ui::cmd::child_env(&mut command).output().map_err(|err| format!("swaymsg: {err}"))?;
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    if output.status.success() {
        Ok(text)
    } else {
        // Um comando recusado: o swaymsg imprime a lista de resultados, cada um com o "error" dele
        let errors: Vec<String> = serde_json::from_str::<serde_json::Value>(&text)
            .ok()
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default()
            .iter()
            .filter_map(|r| r.get("error").and_then(|e| e.as_str()).map(str::to_string))
            .collect();
        let err = String::from_utf8_lossy(&output.stderr);
        Err(match errors.is_empty() {
            false => errors.join("\n"),
            true if !err.trim().is_empty() => format!("swaymsg: {}", err.trim()),
            true => format!("swaymsg: {}", text.trim()),
        })
    }
}

/// O que o Sway diz agora, os dispositivos, e o config no disco.
#[derive(Clone, Debug, Default)]
pub(crate) struct Snapshot {
    pub inputs: serde_json::Value,
    pub conf: Conf,
}

/// Lê o Sway (bloqueia: rodar no gio::spawn_blocking).
pub(crate) fn snapshot() -> Snapshot {
    let mut conf = whole(&crate::windows::main_config());
    if !has_sway() {
        return Snapshot { conf, ..Snapshot::default() };
    }
    let json = |args: &[&str]| swaymsg(args).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
    let inputs = json(&["-r", "-t", "get_inputs"]).unwrap_or_default();
    let devices = inputs.as_array().map(Vec::as_slice).unwrap_or_default();
    let keyboards: Vec<&str> = devices.iter().filter(|d| d["type"] == "keyboard").filter_map(|d| d["identifier"].as_str()).collect();
    conf.later = conf.later.or_else(|| own_options(&conf.commands, &keyboards).map(|(line, list)| (line, Some(list))));
    Snapshot { inputs, conf }
}

/// O config inteiro (não pergunta nada ao Sway), com o nosso arquivo no fim se ele não o lê: o painel mostra o que
/// gravou, e a dica embaixo dele diz o que falta para valer no login.
fn whole(main: &std::path::Path) -> Conf {
    let mut conf = crate::windows::conf_of(main);
    if conf.input_place.is_none() {
        let file = file();
        let text = read_limited(&file).unwrap_or_default();
        conf.commands.extend(commands(&text, &file, &Env::from_process()));
    }
    conf.left_out = conf.place.is_none() && may_give_options(&conf.ours);
    conf.later = options_of(&conf).ok().and_then(|_| order(&conf).beaten_by()).map(|line| (line, None));
    conf
}

/// O que diz em qual dos dois arquivos as opções do teclado valem.
fn order(conf: &Conf) -> Order {
    Order {
        commands: conf.commands.clone(),
        places: [conf.place, conf.input_place],
        files: [conf.ours.clone(), crate::windows::real(&file())],
        vars: conf.vars.clone(),
    }
}

/// As opções do teclado que valem, ou por que não podem mudar aqui.
pub(crate) fn options_of(conf: &Conf) -> Result<Vec<String>, Locked> {
    // Um include a mais não resolve um config que não se lê: o aviso é outro
    if let Some(main) = &conf.unread {
        return Err(Locked::Line(Unread { file: main.clone(), number: 0 }));
    }
    let list = options_to_change(&conf.commands, &conf.doubts, conf.input_place.is_some(), conf.left_out, |name| std::env::var(name).ok())?;
    match &conf.later {
        Some((line, own)) => Err(Locked::Later { line: line.clone(), list: own.clone().unwrap_or(list) }),
        None => Ok(list),
    }
}

/// Por que as opções do teclado não podem mudar aqui.
pub(crate) fn locked_text(locked: &Locked) -> String {
    let line = match locked {
        Locked::NotRead => {
            let text = tr("Your Sway config may not read all of these settings, so the keyboard options can't be changed here. To change them, add this line to it, in place of any include of a single file from the same folder:\n%(line)s");
            return with(text, "line", &crate::windows::include_line());
        }
        Locked::Later { line, .. } => {
            let text = tr("The keyboard options can't be changed here: line %(line)s of %(file)s sets them and wins over this panel");
            return with(with(text, "line", &line.number.to_string()), "file", &line.file.display().to_string());
        }
        Locked::Line(line) => line,
    };
    if line.number == 0 {
        let text = tr("The keyboard options can't be changed here: Settings can't read %(file)s, which may set them");
        return with(text, "file", &line.file.display().to_string());
    }
    let text = tr("The keyboard options can't be changed here: line %(line)s of %(file)s may set them, and Settings can't read it");
    with(with(text, "line", &line.number.to_string()), "file", &line.file.display().to_string())
}

/// O nosso arquivo, como está.
pub(crate) fn ours() -> InputConf {
    InputConf::parse(&read(&file()).unwrap_or_default())
}

/// Os avisos embaixo do painel (`panel`: os tipos dele): as linhas lidas depois do nosso arquivo, que valem mais, um bloco
/// de um dispositivo só, que vale mais que o painel para ele, e um config do Sway que não lê o arquivo no login. None:
/// nada a dizer.
pub(crate) fn notes(snapshot: &Snapshot, panel: &[Device]) -> Option<String> {
    let conf = &snapshot.conf;
    let mut out = Vec::new();
    let after = conf.input_place.and_then(|place| conf.commands.get(place..)).unwrap_or_default();
    let ours = [&conf.ours, &crate::windows::real(&file())];
    let mut lines: Vec<(&PathBuf, Vec<String>)> = Vec::new();
    // As opções têm o aviso delas (`locked_text`); sem ele, nenhuma linha vence a do painel
    for line in InputConf::panel_lines(after, panel).into_iter().filter(|line| !ours.contains(&&line.file) && !gives_options(line)) {
        match lines.iter_mut().find(|(file, _)| *file == &line.file) {
            Some((_, numbers)) => numbers.push(line.number.to_string()),
            None => lines.push((&line.file, vec![line.number.to_string()])),
        }
    }
    for (file, numbers) in lines {
        let text = with(tr("Set in %(file)s, which wins over this panel. Lines: %(lines)s"), "lines", &numbers.join(", "));
        out.push(with(text, "file", &file.display().to_string()));
    }
    let devices = InputConf::device_specific(&conf.commands, panel);
    if !devices.is_empty() {
        out.push(with(
            tr("A setting for a single device in your Sway config wins over this panel for it: %(devices)s"),
            "devices",
            &devices.join(", "),
        ));
    }
    // O Teclado já diz que arquivo é, no aviso das opções
    if let Some(main) = conf.unread.as_ref().filter(|_| !panel.contains(&Device::Keyboard)) {
        out.push(crate::windows::unread_text(main));
    }
    // Com as opções travadas por isso, o painel já dá a linha que falta
    let told = panel.contains(&Device::Keyboard) && options_of(conf) == Err(Locked::NotRead);
    if conf.input_place.is_none() && conf.unread.is_none() && !told {
        out.push(with(
            tr("Your Sway config may not read these settings at login. To keep them, add this line to it:\n%(line)s"),
            "line",
            &crate::windows::include_line(),
        ));
    }
    (!out.is_empty()).then(|| out.join("\n\n"))
}

/// Grava as opções do teclado (bloqueia).
fn save_options(edit: impl FnOnce(&[String]) -> Option<Vec<String>>) -> Result<(), String> {
    let (place, runtime) = crate::windows::place()?;
    let input = file();
    // O que se pergunta ao Sway vem antes da trava: um Sway que demora não a prende
    let main = crate::windows::main_config();
    let now = || {
        let conf = whole(&main);
        // Quem vence depende da lista nova: o `change_options` o decide
        Options { list: options_of(&Conf { later: None, ..conf.clone() }), order: order(&conf) }
    };
    let check = checks(|new, limit| crate::windows::check(&runtime, &main, new, limit));
    change_options(&place, &input, now, edit, check, |text| sway_conf::save(&input, text))
        .map_err(|err| crate::windows::error_text(&err))
}

/// Grava uma mudança no 80-input.conf (bloqueia).
fn save(edit: impl FnOnce(&mut InputConf)) -> Result<(), String> {
    // A trava dos dois arquivos: o Sway Tweaks também muda este, ao levar as opções do teclado para o dele
    let (place, _) = crate::windows::place()?;
    let _lock = hold(&place).map_err(|err| crate::windows::error_text(&err))?;
    // Um arquivo que não se consegue ler não é um arquivo vazio: gravar por cima perderia o que há nele
    let mut conf = InputConf::parse(&read(&file())?);
    let before = conf.clone();
    edit(&mut conf);
    // Sem mudança, o arquivo fica como está, também um só de leitura
    if conf == before {
        return Ok(());
    }
    sway_conf::save(&file(), &conf.render()).map_err(|err| err.to_string())
}

type Keys = Vec<(Device, &'static str)>;

/// Uma mudança na fila: a gravação, que diz as chaves gravadas também num erro.
type Save = Box<dyn FnOnce() -> (Keys, Result<(), String>) + Send>;

thread_local! {
    /// Quantos painéis estão gravando, também os de uma janela já fechada.
    static SAVING: Cell<u32> = const { Cell::new(0) };
    /// O que mostrar de novo depois de cada gravação. Um que devolve false (o painel se foi) sai da lista.
    static AFTER: RefCell<Vec<Rc<dyn Fn() -> bool>>> = const { RefCell::new(Vec::new()) };
}

/// Se há uma mudança por gravar ou aplicar: os arquivos ainda não dizem o que a pessoa escolheu.
pub(crate) fn saving() -> bool {
    SAVING.get() > 0
}

/// Roda `show` depois de cada gravação de qualquer painel do 80-input.conf, também de um de uma janela fechada, e também
/// num erro, enquanto ele devolver true.
pub(crate) fn after_each_save(show: impl Fn() -> bool + 'static) {
    AFTER.with_borrow_mut(|all| all.push(Rc::new(show)));
}

fn tell_panels() {
    let all = AFTER.with_borrow(Clone::clone);
    let gone: Vec<_> = all.into_iter().filter(|show| !show()).collect();
    AFTER.with_borrow_mut(|all| all.retain(|show| !gone.iter().any(|gone| Rc::ptr_eq(gone, show))));
}

/// Se a pessoa está digitando neste campo: o texto ainda não é o valor, e preencher o campo o trocaria.
pub(crate) fn typing(spin: &gtk4::SpinButton) -> bool {
    spin.text() != format!("{:.0}", spin.value())
}

/// A Central aberta enquanto existir: uma mudança feita logo antes de fechar a janela ainda é gravada.
pub(crate) fn keep_open() -> Option<gio::ApplicationHoldGuard> {
    gio::Application::default().map(|app| app.hold())
}

/// A gravação e a aplicação ao vivo de um painel, fora da thread da janela e uma de cada vez: as mudanças feitas durante
/// uma se juntam e vão na seguinte.
pub(crate) struct Applier {
    queue: RefCell<Vec<Save>>,
    running: Cell<bool>,
    /// Onde vai o resultado ("vale agora", "no próximo login", o erro)
    pub status: gtk4::Label,
}

impl Applier {
    pub fn new() -> Rc<Applier> {
        let status = gtk4::Label::new(None);
        status.add_css_class("dim-label");
        status.set_xalign(0.0);
        status.set_wrap(true);
        status.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
        status.set_max_width_chars(70);
        status.set_visible(false);
        Rc::new(Applier { queue: RefCell::default(), running: Cell::new(false), status })
    }

    fn say(&self, text: &str, error: bool) {
        self.status.set_text(text);
        if error {
            self.status.add_css_class("error");
        } else {
            self.status.remove_css_class("error");
        }
        self.status.set_visible(true);
    }

    /// Muda o nosso arquivo (`edit`), grava e aplica a chave ao vivo.
    pub fn change(self: &Rc<Self>, key: (Device, &'static str), edit: impl FnOnce(&mut InputConf) + Send + 'static) {
        self.change_all(&[key], edit);
    }

    pub fn change_all(
        self: &Rc<Self>,
        keys: &[(Device, &'static str)],
        edit: impl FnOnce(&mut InputConf) + Send + 'static,
    ) {
        let keys = keys.to_vec();
        self.push(move || saved(keys, save(edit)));
    }

    /// Muda as opções do teclado inteiras (None: nenhuma dos apps), que moram no arquivo dividido com o Sway Tweaks
    /// quando ele as faria valer, e as aplica.
    pub fn change_options(self: &Rc<Self>, edit: impl FnOnce(&[String]) -> Option<Vec<String>> + Send + 'static) {
        self.push(move || saved(vec![(Device::Keyboard, "xkb_options")], save_options(edit)));
    }

    /// Tira os layouts e as opções dos apps, num comando só para o Sway.
    pub fn system_keyboard(self: &Rc<Self>, layouts: &'static [(Device, &'static str)]) {
        let save = move || {
            if let Err(err) = save(|conf| conf.unset(Device::Keyboard, &Setting::Layouts(Vec::new()))) {
                return (Vec::new(), Err(err));
            }
            // As de um arquivo que o config não lê ficam como estão
            if options_of(&whole(&crate::windows::main_config())) == Err(Locked::NotRead) {
                return (layouts.to_vec(), Ok(()));
            }
            let (options, result) = saved(vec![(Device::Keyboard, "xkb_options")], save_options(|_| None));
            ([layouts, &options].concat(), result)
        };
        self.push(save);
    }

    fn push(self: &Rc<Self>, save: impl FnOnce() -> (Keys, Result<(), String>) + Send + 'static) {
        self.queue.borrow_mut().push(Box::new(save));
        if !self.running.replace(true) {
            SAVING.set(SAVING.get() + 1);
            self.next();
        }
    }

    fn next(self: &Rc<Self>) {
        let saves = self.queue.take();
        let applier = Rc::clone(self);
        let open = keep_open();
        glib::spawn_future_local(async move {
            let (text, error) = gio::spawn_blocking(move || {
                let mut keys = Keys::new();
                let mut failed = None;
                for save in saves {
                    let (saved, result) = save();
                    keys.extend(saved.into_iter().filter(|key| !keys.contains(key)).collect::<Keys>());
                    failed = failed.or(result.err());
                }
                let applied = apply(&keys);
                match failed {
                    Some(err) => (with(tr("Could not save:\n%(error)s"), "error", &err), true),
                    None => applied,
                }
            })
            .await
            .unwrap_or_else(|_| (with(tr("Could not save:\n%(error)s"), "error", ""), true));
            applier.say(&text, error);
            let more = !applier.queue.borrow().is_empty();
            applier.running.set(more);
            if more {
                applier.next();
            } else {
                SAVING.set(SAVING.get() - 1);
                tell_panels();
            }
            drop(open);
        });
    }
}

fn saved(keys: Keys, result: Result<(), String>) -> (Keys, Result<(), String>) {
    (if result.is_ok() { keys } else { Keys::new() }, result)
}

/// Aplica ao vivo as chaves já gravadas (bloqueia): a mensagem para a pessoa, e se é um erro.
fn apply(keys: &[(Device, &'static str)]) -> (String, bool) {
    // Sem Sway, ou só o Num Lock (que o Sway só lê no config): vale no próximo login
    if !has_sway() || keys.iter().all(|(_, key)| *key == "xkb_numlock") {
        return (tr("Saved. Changes apply at the next login"), false);
    }
    let conf = snapshot().conf;
    // Opções que não se leram ficam como estão na sessão: mandar uma lista vazia tiraria as da pessoa
    let kept = keys.iter().any(|(_, key)| *key == "xkb_options") && matches!(options_of(&conf), Err(Locked::Line(_) | Locked::NotRead));
    let keys: Vec<_> = keys.iter().copied().filter(|(_, key)| !kept || *key != "xkb_options").collect();
    let command = logic::apply(&InputConf::of_commands(&conf.commands), &keys, |name| std::env::var(name).ok());
    match if command.is_empty() { Ok(String::new()) } else { swaymsg(&[&command]) } {
        // As que ficaram de fora só mudam quando o config for lido de novo
        Ok(_) if kept => (tr("Saved. Changes apply at the next login"), false),
        Ok(_) => (tr("Changes apply at once"), false),
        Err(err) => (with(tr("Saved, but not applied:\n%(error)s"), "error", &err), true),
    }
}
