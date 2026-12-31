//! Os exemplos divididos com o Sway Tweaks (tests/windows-samples): os dois apps mudam o mesmo arquivo, e cada
//! mudança tem de dar o mesmo texto nos dois.
use std::path::Path;

use swaydesk_settings_logic::windows::{edit, Key};

#[test]
fn every_sample_gives_its_result() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/windows-samples");
    let mut names: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).filter(|p| p.is_dir()).collect();
    names.sort();
    assert!(names.len() >= 20, "the samples are there");
    for case in names {
        let read = |name: &str| std::fs::read_to_string(case.join(name)).ok();
        let change = read("change").unwrap();
        let (key, value) = change.trim().split_once('=').unwrap();
        let key = Key::named(key.trim()).unwrap_or_else(|| panic!("{}: {key}", case.display()));
        let value = Some(value.trim()).filter(|v| !v.is_empty()).map(|v| v.trim_matches('"'));
        let got = edit(read("before.conf").as_deref(), key, value);
        assert_eq!(got.ok(), read("after.conf"), "{}", case.display());
        // Repetida, a mudança não muda mais nada
        if let Some(after) = read("after.conf") {
            assert_eq!(edit(Some(&after), key, value).as_deref(), Ok(after.as_str()), "{} again", case.display());
        }
    }
}
