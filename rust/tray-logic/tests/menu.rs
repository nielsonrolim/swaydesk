use gio::glib::{self, prelude::*, Variant};
use swaydesk_tray_logic::menu::{Entry, Kind, Toggle};

/// Um nó de GetLayout: (ia{sv}av)
fn node(id: i32, props: &[(&str, Variant)], children: Vec<Variant>) -> Variant {
    let d = glib::VariantDict::new(None);
    for (k, v) in props {
        d.insert_value(k, v);
    }
    let boxed = children.iter().map(Variant::from_variant);
    let array = Variant::array_from_iter_with_type(glib::VariantTy::VARIANT, boxed);
    Variant::tuple_from_iter([id.to_variant(), d.end(), array])
}

fn label(id: i32, text: &str) -> Variant {
    node(id, &[("label", text.to_variant())], vec![])
}

fn separator(id: i32) -> Variant {
    node(id, &[("type", "separator".to_variant())], vec![])
}

fn parse(children: Vec<Variant>) -> Vec<Entry> {
    Entry::parse(&node(0, &[], children)).unwrap().children
}

#[test]
fn mnemonics_leave_the_label() {
    let got = parse(vec![label(1, "_Sair"), label(2, "a__b"), label(3, "fim_")]);
    assert_eq!(got.iter().map(|e| e.label.as_str()).collect::<Vec<_>>(), ["Sair", "a_b", "fim"]);
}

#[test]
fn hidden_entries_go_and_disabled_stay() {
    let got = parse(vec![
        node(1, &[("label", "x".to_variant()), ("visible", false.to_variant())], vec![]),
        node(2, &[("label", "y".to_variant()), ("enabled", false.to_variant())], vec![]),
    ]);
    assert_eq!(got.len(), 1);
    assert_eq!((got[0].id, got[0].enabled), (2, false));
}

#[test]
fn separators_never_lead_trail_or_double() {
    let got = parse(vec![separator(1), label(2, "a"), separator(3), separator(4), label(5, "b"), separator(6)]);
    assert_eq!(got.iter().map(|e| e.id).collect::<Vec<_>>(), [2, 3, 5]);
    assert_eq!(got[1].kind, Kind::Separator);
}

#[test]
fn checkmarks_and_radios() {
    let toggle = |id, kind: &str, state: i32| {
        node(id, &[("toggle-type", kind.to_variant()), ("toggle-state", state.to_variant()), ("label", "t".to_variant())], vec![])
    };
    let got = parse(vec![toggle(1, "checkmark", 1), toggle(2, "checkmark", 0), toggle(3, "radio", 1), label(4, "n")]);
    let want = [Toggle::Check(true), Toggle::Check(false), Toggle::Radio(true), Toggle::None];
    assert_eq!(got.iter().map(|e| e.toggle).collect::<Vec<_>>(), want);
}

#[test]
fn a_submenu_may_still_be_empty() {
    // os que preenchem no AboutToShow
    let lazy = node(1, &[("label", "m".to_variant()), ("children-display", "submenu".to_variant())], vec![]);
    let full = node(2, &[("label", "n".to_variant())], vec![label(3, "c")]);
    let got = parse(vec![lazy, full]);
    assert!(got[0].submenu && got[0].children.is_empty());
    assert!(got[1].submenu);
    assert_eq!(got[1].children[0].id, 3);
}

#[test]
fn finds_a_node_at_any_depth() {
    let root = Entry::parse(&node(0, &[], vec![node(2, &[], vec![label(3, "c")])])).unwrap();
    assert_eq!(root.find(3).map(|e| e.label.as_str()), Some("c"));
    assert!(root.find(9).is_none());
}

#[test]
fn a_hostile_tree_is_capped() {
    let mut deep = label(100, "x");
    for id in 0..40 {
        deep = node(id, &[], vec![deep]);
    }
    let root = Entry::parse(&deep).unwrap();
    assert!(root.find(100).is_none(), "depth cap");
    let wide = parse((1..2000).map(|n| label(n, "x")).collect());
    assert!(wide.len() < 600, "width cap: {}", wide.len());
}

#[test]
fn something_that_is_not_a_node_is_refused() {
    assert!(Entry::parse(&"x".to_variant()).is_none());
}

#[test]
fn a_row_carries_its_icon_name_and_picture() {
    let data = vec![1u8, 2, 3].to_variant();
    let got = parse(vec![node(1, &[("label", "a".to_variant()), ("icon-name", "folder".to_variant())], vec![]),
        node(2, &[("label", "b".to_variant()), ("icon-data", data)], vec![]), label(3, "c")]);
    assert_eq!(got[0].icon_name, "folder");
    assert_eq!(got[1].icon_data.as_deref(), Some(&[1u8, 2, 3][..]));
    assert_eq!((got[2].icon_name.as_str(), &got[2].icon_data), ("", &None));
}

#[test]
fn row_pictures_and_names_are_capped() {
    let big = |n: usize| vec![0u8; n].to_variant();
    let one = |id, d| node(id, &[("icon-data", d)], vec![]);
    let long = node(1, &[("icon-name", "x".repeat(10_000).to_variant())], vec![]);
    let got = parse(vec![long, one(2, big(300 * 1024))]);
    assert_eq!((got[0].icon_name.as_str(), &got[1].icon_data), ("", &None));
    // O menu inteiro não passa de 2 MiB de figuras
    let many = parse((0..20).map(|id| one(id, big(200 * 1024))).collect());
    assert_eq!(many.iter().filter(|e| e.icon_data.is_some()).count(), 10);
}
