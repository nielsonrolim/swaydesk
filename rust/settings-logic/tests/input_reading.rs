//! As chaves do teclado e do mouse lidas do config inteiro do Sway, com os `include` e as variáveis: a lista de opções da
//! pessoa não se perde por estar num arquivo ou numa forma que os painéis não escrevem.
use std::path::{Path, PathBuf};

use swaydesk_help_logic::parse::{commands_around, Around, Env};
use swaydesk_settings_logic::input::{may_give_options, options_now, options_to_change, Device, InputConf, Layout, Locked, Setting, Unread};

struct Tmp(PathBuf);

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Tmp {
    fn new(tag: &str, files: &[(&str, &str)]) -> Tmp {
        let dir = std::env::temp_dir().join(format!("input-reading-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("config.d")).unwrap();
        for (name, text) in files {
            std::fs::create_dir_all(dir.join(name).parent().unwrap()).unwrap();
            std::fs::write(dir.join(name), text).unwrap();
        }
        Tmp(dir.canonicalize().unwrap())
    }

    fn read(&self, vars: &[(&str, &str)]) -> Around {
        let main = self.0.join("config");
        let mut env = Env { home: self.0.clone(), ..Env::default() };
        env.vars = vars.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        commands_around(&std::fs::read_to_string(&main).unwrap(), &main, &env, &[&self.0.join("config.d/40-sway-tweaks.conf")])
    }

    fn options(&self, env: impl Fn(&str) -> Option<String>) -> Result<Vec<String>, Unread> {
        let read = self.read(&[("HOME", &self.0.to_string_lossy())]);
        options_now(&read.commands, &read.doubts, env)
    }
}

const D: &str = "include config.d/*\n";

fn none(_: &str) -> Option<String> {
    None
}

#[test]
fn the_options_are_found_wherever_sway_reads_them() {
    let line = "input type:keyboard xkb_options";
    for (tag, files) in [
        ("included", vec![("config", "include keyboard.conf\ninclude config.d/*\n"), ("keyboard.conf", "input type:keyboard {\n  xkb_layout br,us\n  xkb_options grp:alt_shift_toggle,lv3:ralt_switch\n}\n")]),
        ("variable", vec![("config", D), ("config.d/10-mine.conf", "set $kbd grp:alt_shift_toggle,lv3:ralt_switch\ninput type:keyboard {\n  xkb_options $kbd\n}\n")]),
        ("quoted-variable", vec![("config", D), ("config.d/10-mine.conf", "set $kbd \"grp:alt_shift_toggle, lv3:ralt_switch\"\ninput * xkb_options $kbd\n")]),
        ("space", vec![("config", D), ("config.d/10-mine.conf", "input type:keyboard {\n  xkb_options \"grp:alt_shift_toggle, lv3:ralt_switch\"\n}\n")]),
        ("quoted-type", vec![("config", D), ("config.d/10-mine.conf", "input \"type:keyboard\" xkb_options 'grp:alt_shift_toggle,lv3:ralt_switch'\n")]),
        ("last-wins", vec![("config", D), ("config.d/10-a.conf", "input type:keyboard xkb_options caps:none\n"), ("config.d/20-b.conf", "input * xkb_options grp:alt_shift_toggle,lv3:ralt_switch\n")]),
        ("one-device", vec![("config", D), ("config.d/10-a.conf", "input * xkb_options grp:alt_shift_toggle,lv3:ralt_switch\ninput 1:1:AT_Keyboard xkb_options caps:none\n")]),
    ] {
        let tmp = Tmp::new(tag, &files);
        assert_eq!(tmp.options(none).unwrap(), ["grp:alt_shift_toggle", "lv3:ralt_switch"], "{tag}");
    }
    let tmp = Tmp::new("empty", &[("config", &format!("{line} caps:none\n{line} \"\"\n"))]);
    assert!(tmp.options(|_| Some("caps:escape".into())).unwrap().is_empty(), "an empty list is a list");
}

#[test]
fn the_layouts_of_an_included_file_are_found_too() {
    let text = "input type:keyboard {\n  xkb_layout br,us\n  xkb_variant abnt2,\n}\n";
    let tmp = Tmp::new("layouts", &[("config", "include keyboard.conf\n"), ("keyboard.conf", text)]);
    let layout = |layout: &str, variant: &str| Layout { layout: layout.into(), variant: variant.into() };
    assert_eq!(
        InputConf::of_commands(&tmp.read(&[]).commands).list(Device::Keyboard),
        [Setting::Layouts(vec![layout("br", "abnt2"), layout("us", "")])]
    );
}

#[test]
fn a_line_that_cannot_be_understood_is_never_an_empty_list() {
    for (tag, last, number) in [
        ("unknown-variable", "input type:keyboard xkb_options $missing\n", 1),
        ("odd-name", "input * {\n  xkb_options \"caps:escape;x\"\n}\n", 2),
        ("a-shell", "include $(some-program)/keyboard.conf\n", 1),
    ] {
        let tmp = Tmp::new(tag, &[("config", D), ("config.d/10-a.conf", "input * xkb_options caps:none\n"), ("config.d/20-b.conf", last)]);
        let unread = tmp.options(none).unwrap_err();
        assert_eq!((unread.file, unread.number), (tmp.0.join("config.d/20-b.conf"), number), "{tag}");
        // Uma lista que vem depois dela é a que vale
        std::fs::write(tmp.0.join("config.d/30-c.conf"), "input * xkb_options compose:menu\n").unwrap();
        assert_eq!(tmp.options(none).unwrap(), ["compose:menu"], "{tag}");
    }
}

#[test]
fn without_a_line_the_options_are_those_of_the_environment() {
    let tmp = Tmp::new("environment", &[("config", D)]);
    let env = |name: &str| (name == "XKB_DEFAULT_OPTIONS").then(|| "grp:alt_shift_toggle, lv3:ralt_switch".to_string());
    assert_eq!(tmp.options(env).unwrap(), ["grp:alt_shift_toggle", "lv3:ralt_switch"]);
    assert!(tmp.options(none).unwrap().is_empty());
}

#[test]
fn the_folder_with_a_default_in_the_include_is_read() {
    for (i, folder) in ["$HOME/.config", "~/.config"].into_iter().enumerate() {
        the_include_is_followed(&format!("xdg-{i}"), &format!("include \"${{XDG_CONFIG_HOME:-{folder}}}/sway/config.d/*\"\n"));
    }
    // Uma reserva que só um shell lê direito não some calada
    for folder in ["'/a b'", "a\\ b", "/x:~/y"] {
        let tmp = Tmp::new("xdg-odd", &[("config", &format!("include ${{XDG_CONFIG_HOME:-{folder}}}/keyboard.conf\n"))]);
        assert_eq!(tmp.options(none).unwrap_err().number, 1, "{folder}");
    }
}

fn the_include_is_followed(tag: &str, include: &str) {
    let tmp = Tmp::new(tag, &[("config", include)]);
    let home = tmp.0.to_string_lossy().into_owned();
    std::fs::create_dir_all(tmp.0.join(".config")).unwrap();
    for folder in [".config/sway", "other/sway"] {
        std::fs::create_dir_all(tmp.0.join(folder)).unwrap();
        std::os::unix::fs::symlink(tmp.0.join("config.d"), tmp.0.join(folder).join("config.d")).unwrap();
    }
    std::fs::write(tmp.0.join("config.d/10-a.conf"), "input * xkb_options compose:menu\n").unwrap();
    for vars in [vec![("HOME", home.as_str())], vec![("HOME", "/nowhere"), ("XDG_CONFIG_HOME", &format!("{home}/other"))]] {
        let read = tmp.read(&vars);
        assert_eq!(read.places, [Some(1)], "{vars:?}: {read:?}");
        assert_eq!(options_now(&read.commands, &read.doubts, none).unwrap(), ["compose:menu"]);
    }
}

#[test]
fn a_device_of_an_included_file_is_named() {
    let tmp = Tmp::new("device", &[("config", "include k.conf\n"), ("k.conf", "input \"1:1:AT Keyboard\" {\n  xkb_layout fr\n}\n")]);
    assert_eq!(InputConf::device_specific(&tmp.read(&[]).commands, &[Device::Keyboard]), ["1:1:AT Keyboard"]);
    assert!(Path::new(&tmp.0).exists());
}

/// Cada forma de `options-forms.json`, com o que o Sway leu (tests/test_keyboard_options_forms.py pergunta a ele): o
/// painel lê a mesma lista ou diz que não a leu, e nunca uma outra.
#[test]
fn every_form_is_read_as_sway_does_or_said_to_be_unread() {
    let forms: serde_json::Value = serde_json::from_str(include_str!("options-forms.json")).unwrap();
    for (i, form) in forms.as_array().unwrap().iter().enumerate() {
        let text = |value: &serde_json::Value| value.as_str().unwrap_or_default().to_string();
        let files: Vec<(String, String)> = form["files"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), text(v))).collect();
        let files: Vec<(&str, &str)> = files.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        let read = Tmp::new(&format!("form-{i}"), &files).options(none);
        let name = &form["name"];
        if form["unread"] == true {
            assert!(read.is_err(), "{name}: {read:?}");
        } else {
            let sway: Vec<String> = text(&form["sway"]).split(',').map(|o| o.trim().to_string()).filter(|o| !o.is_empty()).collect();
            assert_eq!(read, Ok(sway), "{name}");
        }
    }
}

#[test]
fn a_command_of_the_lid_does_not_give_the_options() {
    let line = "exec swaymsg input type:keyboard xkb_options caps:none";
    let tmp = Tmp::new("lid", &[("config", &format!("bindswitch lid:on {line}\n"))]);
    assert_eq!(tmp.options(none), Ok(vec![]));
    // Este roda também quando o config é lido de novo
    std::fs::write(tmp.0.join("config"), format!("bindswitch --reload lid:on {line}\n")).unwrap();
    assert!(tmp.options(none).is_err());
}

/// Um config que só lê um dos dois arquivos, e o que dizem os dois.
#[test]
fn the_options_are_locked_when_a_file_that_gives_them_is_not_read() {
    let options = |list: &str| format!("input type:keyboard {{\n    xkb_options \"{list}\"\n}}\n");
    let (forty, eighty) = ("config.d/40-sway-tweaks.conf", "config.d/80-input.conf");
    let mine = options("lv3:ralt_switch");
    let read = |tag: &str, main: &str, shared: Option<&str>| {
        let mut files = vec![("config", main), (eighty, mine.as_str())];
        files.extend(shared.map(|text| (forty, text)));
        let tmp = Tmp::new(tag, &files);
        let paths = [tmp.0.join(forty), tmp.0.join(eighty)];
        let env = Env { home: tmp.0.clone(), ..Env::default() };
        let around = commands_around(main, &tmp.0.join("config"), &env, &[&paths[0], &paths[1]]);
        let left_out = around.places[0].is_none() && may_give_options(&paths[0]);
        options_to_change(&around.commands, &around.doubts, around.places[1].is_some(), left_out, none)
    };
    let only_80 = format!("include {eighty}\n");
    assert_eq!(read("only-40", &format!("include {forty}\n"), None), Err(Locked::NotRead), "80 isn't read");
    assert_eq!(read("neither", "gaps inner 5\n", Some("gaps inner 8\n")), Err(Locked::NotRead), "neither is read");
    assert_eq!(read("left-out", &only_80, Some(&options("compose:menu"))), Err(Locked::NotRead), "40 has a list and isn't read");
    for doubt in ["include \"$(echo x.conf)\"\n", "input type:keyboard { xkb_options caps:none }\n"] {
        assert_eq!(read("doubt", &only_80, Some(doubt)), Err(Locked::NotRead), "40 can't be understood: {doubt}");
    }
    // Também com uma linha que não se lê no próprio config: ela não esconde o arquivo que falta
    let unread = "include \"$(echo x.conf)\"\n";
    assert_eq!(read("unread-40", &format!("include {forty}\n{unread}"), None), Err(Locked::NotRead));
    assert_eq!(read("unread-80", &format!("{only_80}{unread}"), Some(&options("compose:menu"))), Err(Locked::NotRead));
    assert!(matches!(read("unread", &format!("include config.d/*\n{unread}"), None), Err(Locked::Line(_))));
    // Quem seguiu a dica da 0.2.5, que só pedia o 80-input.conf
    assert_eq!(read("hint-025", &only_80, None), Ok(vec!["lv3:ralt_switch".into()]));
    assert_eq!(read("nothing-in-40", &only_80, Some("gaps inner 8\n")), Ok(vec!["lv3:ralt_switch".into()]));
    assert_eq!(read("both", "include config.d/*\n", Some(&options("compose:menu"))), Ok(vec!["lv3:ralt_switch".into()]));
}

#[test]
fn a_file_that_cannot_be_opened_may_give_the_options() {
    let big = "#".repeat((1 << 20) + 1);
    let tmp = Tmp::new("closed", &[("config", ""), ("config.d/40-sway-tweaks.conf", &big)]);
    assert!(may_give_options(&tmp.0.join("config.d/40-sway-tweaks.conf")));
    assert!(may_give_options(&tmp.0.join("config.d")), "a folder in its place");
    assert!(!may_give_options(&tmp.0.join("none.conf")));
    std::os::unix::fs::symlink("/dev/null", tmp.0.join("off.conf")).unwrap();
    assert!(!may_give_options(&tmp.0.join("off.conf")));
}
