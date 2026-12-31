//! As opções do teclado (xkb_options): mudam onde valem, no 80-input.conf ou no arquivo dividido com o Sway Tweaks.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use swaydesk_help_logic::parse::{commands, commands_around, real, Env};
use swaydesk_settings_logic::input::{options_to_change, own_options, Device, InputConf, Locked, Setting, Unread};
use swaydesk_settings_logic::windows_file::{change_options, Error, Options, Order, Place};

struct Tmp(PathBuf);

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const OLD: &str = "input type:keyboard {\n    xkb_layout \"br,us\"\n    xkb_variant \",intl\"\n    xkb_options \"grp:alt_shift_toggle,lv3:ralt_switch,caps:escape\"\n    repeat_rate 40\n}\n";

impl Tmp {
    fn new(tag: &str, input: Option<&str>, tweaks: Option<&str>) -> Tmp {
        let dir = std::env::temp_dir().join(format!("windows-options-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for (name, text) in [("80-input.conf", input), ("40-sway-tweaks.conf", tweaks)] {
            if let Some(text) = text {
                std::fs::write(dir.join(name), text).unwrap();
            }
        }
        Tmp(dir)
    }

    fn place(&self) -> Place {
        Place { file: self.0.join("40-sway-tweaks.conf"), lock: self.0.join("lock"), wait: Duration::from_secs(20) }
    }

    fn text(&self, name: &str) -> String {
        std::fs::read_to_string(self.0.join(name)).unwrap_or_default()
    }

    /// As opções que valem, como qualquer versão da Central as lê: a última do config.d.
    fn options(&self) -> Option<Vec<String>> {
        let conf = InputConf::of_commands(&self.now("include *.conf\n").order.commands);
        conf.list(Device::Keyboard).iter().find_map(|s| match s {
            Setting::Options(list) => Some(list.clone()),
            _ => None,
        })
    }

    /// Como o painel lê o config principal com este texto.
    fn now(&self, main: &str) -> Options {
        now_in(&self.0, main, &self.place().file, &self.0.join("80-input.conf"))
    }

    fn change(&self, edit: impl FnOnce(&[String]) -> Option<Vec<String>>) -> Result<(), Error> {
        self.change_with(edit, |_| Ok(()), |text| std::fs::write(self.0.join("80-input.conf"), text))
    }

    fn change_with(
        &self,
        edit: impl FnOnce(&[String]) -> Option<Vec<String>>,
        check: impl Fn(&Path) -> Result<(), String>,
        save: impl Fn(&str) -> std::io::Result<()>,
    ) -> Result<(), Error> {
        change_options(&self.place(), &self.0.join("80-input.conf"), || self.now("include *.conf\n"), edit, check, save)
    }
}

fn now_in(dir: &Path, main: &str, shared: &Path, input: &Path) -> Options {
    let around = commands_around(main, &dir.join("config"), &Env { home: dir.into(), ..Env::default() }, &[shared, input]);
    let list = options_to_change(&around.commands, &around.doubts, around.places[1].is_some(), false, |_| None);
    let order = Order { commands: around.commands, places: [around.places[0], around.places[1]], files: [real(shared), real(input)], vars: around.vars };
    Options { list, order }
}

fn opts(list: &[&str]) -> Vec<String> {
    list.iter().map(|o| o.to_string()).collect()
}

fn add_compose(now: &[String]) -> Option<Vec<String>> {
    Some([now, &opts(&["compose:menu"])].concat())
}

const NEW: [&str; 4] = ["grp:alt_shift_toggle", "lv3:ralt_switch", "caps:escape", "compose:menu"];

#[test]
fn without_the_list_of_now_nothing_is_written_but_ours_can_go() {
    let tmp = Tmp::new("unread", Some(OLD), Some("gaps inner 8\n"));
    let unread = Locked::Line(Unread { file: "/home/a/keyboard.conf".into(), number: 7 });
    let now = || Options { list: Err(unread.clone()), order: Order::default() };
    let input = tmp.0.join("80-input.conf");
    let save = |text: &str| std::fs::write(&input, text);
    let result = change_options(&tmp.place(), &input, now, add_compose, |_| Ok(()), save);
    assert!(matches!(result, Err(Error::Locked(line)) if line == unread));
    assert_eq!((tmp.text("80-input.conf").as_str(), tmp.text("40-sway-tweaks.conf").as_str()), (OLD, "gaps inner 8\n"));
    change_options(&tmp.place(), &input, now, |_| None, |_| Ok(()), save).unwrap();
    assert!(!tmp.text("80-input.conf").contains("xkb_options"));
}

#[test]
fn a_file_that_is_not_read_keeps_its_options() {
    let shared = "input type:keyboard xkb_options compose:menu\n";
    let tmp = Tmp::new("not-read", Some(OLD), Some(shared));
    let now = || Options { list: Err(Locked::NotRead), order: Order::default() };
    let input = tmp.0.join("80-input.conf");
    for choose in [add_compose, |_: &[String]| None] {
        let result = change_options(&tmp.place(), &input, now, choose, |_| Ok(()), |text| std::fs::write(&input, text));
        assert!(matches!(result, Err(Error::Locked(Locked::NotRead))));
        assert_eq!((tmp.text("80-input.conf").as_str(), tmp.text("40-sway-tweaks.conf").as_str()), (OLD, shared));
    }
}

#[test]
fn a_list_in_the_old_file_is_changed_there() {
    // Um Sway Tweaks antes do 0.2.1, já aberto, regrava o arquivo dividido com o que leu ao abrir: a lista da pessoa
    // sumiria dos dois arquivos se saísse deste
    let stale = "gaps inner 8\n";
    let tmp = Tmp::new("in-place", Some(OLD), Some(stale));
    tmp.change(add_compose).unwrap();
    assert_eq!(tmp.text("40-sway-tweaks.conf"), stale);
    let old = tmp.text("80-input.conf");
    for kept in ["xkb_layout \"br,us\"", "xkb_variant \",intl\"", "repeat_rate 40"] {
        assert!(old.contains(kept), "{kept}: {old}");
    }
    std::fs::write(tmp.0.join("40-sway-tweaks.conf"), stale).unwrap();
    assert_eq!(tmp.options(), Some(opts(&NEW)));
}

#[test]
fn a_list_in_both_files_is_changed_in_the_one_that_wins() {
    let shared = "input type:keyboard xkb_options \"caps:none\"\n";
    let tmp = Tmp::new("both", Some(OLD), Some(shared));
    tmp.change(add_compose).unwrap();
    assert_eq!((tmp.options(), tmp.text("40-sway-tweaks.conf")), (Some(opts(&NEW)), shared.into()));
}

#[test]
fn a_list_not_in_the_old_file_goes_to_the_shared_one() {
    let input = "input type:keyboard {\n    repeat_rate 40\n}\n";
    for before in ["gaps inner 8\n", "gaps inner 8\ninput type:keyboard xkb_options \"caps:none\"\n"] {
        let tmp = Tmp::new(&format!("shared-{}", before.len()), Some(input), Some(before));
        tmp.change(|_| Some(opts(&["compose:menu"]))).unwrap();
        assert_eq!(tmp.text("40-sway-tweaks.conf"), "gaps inner 8\ninput type:keyboard xkb_options \"compose:menu\"\n");
        assert_eq!(tmp.text("80-input.conf"), input);
    }
}

#[test]
fn an_empty_list_is_written_so_an_earlier_one_does_not_come_back() {
    for input in [Some(OLD), None] {
        let tmp = Tmp::new(&format!("empty-{}", input.is_some()), input, None);
        tmp.change(|_| Some(vec![])).unwrap();
        assert_eq!(tmp.options(), Some(vec![]));
    }
}

#[test]
fn going_back_to_the_system_removes_both_lines() {
    let both = "gaps inner 8\ninput type:keyboard xkb_options \"caps:none\"\n";
    let tmp = Tmp::new("reset", Some(OLD), Some(both));
    tmp.change(|_| None).unwrap();
    assert_eq!((tmp.options(), tmp.text("40-sway-tweaks.conf")), (None, "gaps inner 8\n".into()));
}

#[test]
fn a_failure_on_the_way_never_loses_the_options() {
    // O Sway recusa o texto novo do arquivo dividido: ele não muda
    let shared = "input type:keyboard xkb_options \"caps:none\"\n";
    let tmp = Tmp::new("fail-check", None, Some(shared));
    let got = tmp.change_with(add_compose, |_| Err("no".into()), |_| panic!("the old file has nothing to change"));
    assert!(matches!(got, Err(Error::Sway(_))));
    assert_eq!(tmp.text("40-sway-tweaks.conf"), shared);
    // O 80 não se deixa gravar: a lista antiga ainda vale, e a pessoa fica sabendo
    let read_only = |_: &str| Err(std::io::Error::other("read-only"));
    let tmp = Tmp::new("fail-old", Some(OLD), None);
    assert!(matches!(tmp.change_with(add_compose, |_| Ok(()), read_only), Err(Error::Io(_))));
    assert_eq!(tmp.options(), Some(opts(&NEW[..3])));
    assert!(matches!(tmp.change_with(|_| None, |_| Ok(()), read_only), Err(Error::OldLine(_))));
    assert_eq!(tmp.options(), Some(opts(&NEW[..3])));
}

#[test]
fn an_option_that_would_break_the_config_is_refused() {
    let tmp = Tmp::new("bad", Some(OLD), None);
    assert!(matches!(tmp.change(|_| Some(opts(&["a\" ; exec x"]))), Err(Error::Refused(_))));
    assert_eq!(tmp.text("80-input.conf"), OLD);
}

#[test]
fn an_older_settings_reads_the_shared_options_and_can_change_them() {
    let tmp = Tmp::new("downgrade", None, None);
    tmp.change(|_| Some(opts(&["caps:none"]))).unwrap();
    assert!(tmp.text("40-sway-tweaks.conf").contains("caps:none"));
    // A de antes lê todo o config.d, mostra a mesma lista e grava a dela no 80, que vale mais
    assert_eq!(tmp.options(), Some(opts(&["caps:none"])));
    let mut old = InputConf::default();
    old.set(Device::Keyboard, Setting::Options(opts(&["grp:caps_toggle"])));
    std::fs::write(tmp.0.join("80-input.conf"), old.render()).unwrap();
    // De volta à nova, a lista em vigor é a que se muda
    tmp.change(add_compose).unwrap();
    assert_eq!(tmp.options(), Some(opts(&["grp:caps_toggle", "compose:menu"])));
}

#[test]
fn a_line_kept_after_ours_in_the_shared_file_sends_the_options_to_the_old_one() {
    for kept in ["Input * XKB_OPTIONS caps:none\n", "input * xkb_options caps:none\n", "input type:keyboard {\n    xkb_options caps:none\n}\n"] {
        let shared = format!("input type:keyboard xkb_options \"lv3:ralt_switch\"\n{kept}");
        let tmp = Tmp::new("kept", None, Some(&shared));
        tmp.change(|_| Some(opts(&["compose:menu"]))).unwrap();
        assert_eq!(tmp.text("40-sway-tweaks.conf"), shared);
        assert!(tmp.text("80-input.conf").contains("compose:menu"), "{kept}");
    }
}

/// Os arquivos sem os comentários: o cabeçalho dos nossos não importa aqui.
fn texts(dir: &Path, names: &[String]) -> BTreeMap<String, String> {
    let bare = |text: String| text.split_inclusive('\n').filter(|line| !line.starts_with('#')).collect::<String>();
    names.iter().map(|name| (name.clone(), bare(std::fs::read_to_string(dir.join(name)).unwrap_or_default()))).collect()
}

/// A tabela de options-homes.json: cada ordem de leitura, com uma lista em cada lugar. O tests/test_keyboard_options_forms.py
/// confere as mesmas linhas com o Sway de verdade.
#[test]
fn the_choice_goes_where_sway_ends_with_it_and_no_file_loses_a_list() {
    let rows: serde_json::Value = serde_json::from_str(include_str!("options-homes.json")).unwrap();
    let rows = rows.as_array().unwrap();
    assert!(rows.len() > 25);
    for (at, row) in rows.iter().enumerate() {
        let name = row["name"].as_str().unwrap();
        let tmp = Tmp::new(&format!("home-{at}"), None, None);
        std::fs::create_dir_all(tmp.0.join("config.d")).unwrap();
        let mut expected = BTreeMap::new();
        for (file, text) in row["files"].as_object().unwrap() {
            std::fs::write(tmp.0.join(file), text.as_str().unwrap()).unwrap();
            expected.insert(file.clone(), text.as_str().unwrap().to_string());
        }
        for (file, text) in row["after"].as_object().into_iter().flatten() {
            expected.insert(file.clone(), text.as_str().unwrap().to_string());
        }
        let names: Vec<String> = expected.keys().cloned().collect();
        let (shared, input) = (tmp.0.join("config.d/40-sway-tweaks.conf"), tmp.0.join("config.d/80-input.conf"));
        let main = std::fs::read_to_string(tmp.0.join("config")).unwrap();
        let place = Place { file: shared.clone(), lock: tmp.0.join("lock"), wait: Duration::from_secs(20) };
        let now = || now_in(&tmp.0, &main, &shared, &input);
        let list = now().list.unwrap();
        assert_eq!(list.join(","), row["sway"], "{name}");
        let caps = |now: &[String]| Some([now, &opts(&["caps:escape"])].concat());
        let result = change_options(&place, &input, now, caps, |_| Ok(()), |text| std::fs::write(&input, text));
        match row["locked"].as_str() {
            Some(at) => {
                let (file, number) = at.split_once(':').unwrap();
                let line = Unread { file: real(&tmp.0.join(file)), number: number.parse().unwrap() };
                // O painel já o sabe antes de uma escolha
                assert_eq!(now().order.beaten_by(), Some(line.clone()), "{name}");
                assert!(matches!(result, Err(Error::Locked(got)) if got == Locked::Later { line, list }), "{name}");
            }
            None => {
                assert_eq!(now().order.beaten_by(), None, "{name}");
                assert!(result.is_ok(), "{name}: {result:?}");
            }
        }
        assert_eq!(texts(&tmp.0, &names), expected, "{name}");
    }
}

#[test]
fn a_shared_file_turned_off_sends_the_options_to_the_other_one() {
    let tmp = Tmp::new("null", Some("input type:keyboard {\n    repeat_rate 40\n}\n"), None);
    std::os::unix::fs::symlink("/dev/null", tmp.place().file).unwrap();
    tmp.change(add_compose).unwrap();
    assert!(tmp.text("80-input.conf").contains("xkb_options \"compose:menu\""));
    tmp.change(|_| None).unwrap();
    assert!(!tmp.text("80-input.conf").contains("xkb_options"));
    assert!(tmp.place().file.is_symlink());
}

#[test]
fn only_a_list_of_its_own_in_every_keyboard_locks_the_options() {
    let text = "input \"1:1:Inner\" xkb_options compose:menu\ninput \"2:2:Outer\" {\n    xkb_options caps:none\n}\ninput type:keyboard xkb_options \"\"\ninput \"3:3:Layout\" xkb_layout br\n";
    let commands_of = |text: &str| commands(text, Path::new("/c/config"), &Env::default());
    let commands = commands_of(text);
    let own = |keyboards: &[&str]| own_options(&commands, keyboards).map(|(line, list)| (line.number, list.join(",")));
    let line = |number, list: &str| Some((number, list.to_string()));
    assert_eq!(own(&["1:1:Inner"]), line(1, "compose:menu"));
    assert_eq!(own(&["2:2:Outer", "1:1:Inner"]), line(3, "caps:none"));
    assert_eq!(own(&["1:1:Inner", "3:3:Layout"]), None, "this one follows the panel");
    // Os botões do computador, que o Sway também diz que são teclados
    assert_eq!(own(&["0:1:Power_Button", "0:3:Sleep_Button", "0:6:Video_Bus", "1:1:Inner"]), line(1, "compose:menu"));
    // Um que pode não ser um teclado conta como um
    assert_eq!(own(&["1:1:Inner", "0:0:Intel_HID_events"]), None);
    assert_eq!(own(&[]), None);
    // Uma linha que o Sway recusa não dá a lista: vale a de antes dela, ou a do painel
    let refused = "input \"1:1:Inner\" xkb_options grp:alt_shift_toggle, lv3:ralt_switch\n";
    let refused = [refused, "input \"1:1:Inner\" xkb_options $missing\n"].map(|line| commands_of(line));
    for line in &refused {
        assert_eq!(own_options(line, &["1:1:Inner"]), None);
        let (line, list) = own_options(&[commands.clone(), line.clone()].concat(), &["1:1:Inner"]).unwrap();
        assert_eq!((line.number, list.join(",").as_str()), (1, "compose:menu"));
    }
    assert_eq!(own(&["0:1:Power_Button"]), None);
}
