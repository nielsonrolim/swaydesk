use gio::glib::{self, prelude::*, Variant};
use swaydesk_tray_logic::item::{Icon, Pixmap, Props, Status};

fn dict(entries: &[(&str, Variant)]) -> Variant {
    let d = glib::VariantDict::new(None);
    for (k, v) in entries {
        d.insert_value(k, v);
    }
    d.end()
}

fn pixmaps(list: &[(i32, i32, Vec<u8>)]) -> Variant {
    list.to_vec().to_variant()
}

#[test]
fn argb_in_network_order_becomes_rgba() {
    let p = Props::parse(&dict(&[("IconPixmap", pixmaps(&[(1, 1, vec![0x80, 1, 2, 3])]))]));
    assert_eq!(p.icon(16), Some(Icon::Pixmap(Pixmap { width: 1, height: 1, rgba: vec![1, 2, 3, 0x80] })));
}

#[test]
fn the_smallest_pixmap_that_covers_the_size_wins_else_the_largest() {
    let sizes = [(8, 8, vec![0; 256]), (32, 32, vec![0; 4096]), (64, 64, vec![0; 16384])];
    let p = Props::parse(&dict(&[("IconPixmap", pixmaps(&sizes))]));
    let width = |n| match p.icon(n) {
        Some(Icon::Pixmap(px)) => px.width,
        other => panic!("{other:?}"),
    };
    assert_eq!((width(16), width(32), width(40), width(128)), (32, 32, 64, 64));
}

#[test]
fn broken_pixmaps_are_dropped() {
    let bad = [(0, 0, vec![]), (-1, -1, vec![0; 4]), (2, 2, vec![0; 15]), (100_000, 100_000, vec![0; 4])];
    let p = Props::parse(&dict(&[("IconPixmap", pixmaps(&bad))]));
    assert_eq!(p.icon(16), None);
}

#[test]
fn a_name_beats_the_pixmap() {
    let p = Props::parse(&dict(&[
        ("IconName", "nm-signal".to_variant()),
        ("IconThemePath", "/usr/share/x".to_variant()),
        ("IconPixmap", pixmaps(&[(1, 1, vec![0; 4])])),
    ]));
    assert_eq!(p.icon(16), Some(Icon::Name("nm-signal".into())));
    assert_eq!(p.icon_theme_path, "/usr/share/x");
}

#[test]
fn needs_attention_uses_the_attention_icon_and_falls_back() {
    let with = Props::parse(&dict(&[
        ("Status", "NeedsAttention".to_variant()),
        ("IconName", "normal".to_variant()),
        ("AttentionIconName", "alert".to_variant()),
    ]));
    assert_eq!(with.icon(16), Some(Icon::Name("alert".into())));
    let without = Props::parse(&dict(&[("Status", "NeedsAttention".to_variant()), ("IconName", "normal".to_variant())]));
    assert_eq!(without.icon(16), Some(Icon::Name("normal".into())));
}

#[test]
fn status_menu_and_tooltip() {
    let empty = Props::parse(&dict(&[]));
    assert_eq!((empty.status, empty.item_is_menu, empty.menu.clone()), (Status::Active, false, None));
    let path = glib::variant::ObjectPath::try_from("/menu".to_string()).unwrap();
    let tip = ("", Vec::<(i32, i32, Vec<u8>)>::new(), "Wi-Fi", "rede <casa>").to_variant();
    let p = Props::parse(&dict(&[
        ("Status", "Passive".to_variant()),
        ("ItemIsMenu", true.to_variant()),
        ("Menu", path.to_variant()),
        ("ToolTip", tip),
        ("Title", "nm".to_variant()),
    ]));
    assert_eq!((p.status, p.item_is_menu, p.menu.as_deref()), (Status::Passive, true, Some("/menu")));
    assert_eq!(p.tooltip(), "Wi-Fi\nrede <casa>");
    // sem ToolTip, o Title
    assert_eq!(Props::parse(&dict(&[("Title", "nm".to_variant())])).tooltip(), "nm");
}

#[test]
fn wrong_types_and_the_no_menu_path_are_ignored() {
    let no_menu = glib::variant::ObjectPath::try_from("/NO_DBUSMENU".to_string()).unwrap();
    let p = Props::parse(&dict(&[("IconName", 3u32.to_variant()), ("IconPixmap", "x".to_variant()), ("Menu", no_menu.to_variant())]));
    assert_eq!((p.icon(16), p.menu), (None, None));
}

#[test]
fn the_tooltip_loses_the_markup_of_the_spec() {
    let tip = ("", Vec::<(i32, i32, Vec<u8>)>::new(), "a < b", "<b>2</b> new<br/>for <a href=\"x\">you</a> &amp; &lt;me&gt;");
    let p = Props::parse(&dict(&[("ToolTip", tip.to_variant())]));
    assert_eq!(p.tooltip(), "a < b\n2 new\nfor you & <me>");
}

#[test]
fn the_pixmap_is_there_for_a_name_the_theme_does_not_have() {
    let p = Props::parse(&dict(&[("IconName", "gone".to_variant()), ("IconPixmap", pixmaps(&[(1, 1, vec![0; 4])]))]));
    assert_eq!(p.pixmap(16).map(|x| x.width), Some(1));
}

#[test]
fn a_hostile_tooltip_is_capped_and_parsed_quickly() {
    use gio::glib::{prelude::ToVariant, VariantDict};
    let dict = VariantDict::new(None);
    let tip = ("", Vec::<(i32, i32, Vec<u8>)>::new(), "t", "<".repeat(1_000_000));
    dict.insert_value("ToolTip", &tip.to_variant());
    dict.insert_value("Title", &"x".repeat(1_000_000).to_variant());
    let start = std::time::Instant::now();
    let props = swaydesk_tray_logic::item::Props::parse(&dict.end());
    assert!(props.tooltip().chars().count() <= 4010);
    assert!(start.elapsed().as_millis() < 1000, "{:?}", start.elapsed());
}

#[test]
fn an_item_keeps_a_bounded_amount_of_pixmaps() {
    let mut list: Vec<(i32, i32, Vec<u8>)> = (0..12).map(|n| (512 - n, 512, vec![0; (512 - n as usize) * 512 * 4])).collect();
    list.push((22, 22, vec![0; 22 * 22 * 4]));
    let p = Props::parse(&dict(&[("IconPixmap", pixmaps(&list)), ("AttentionIconPixmap", pixmaps(&list))]));
    assert!(p.pixmap_bytes() <= 2 * 4 * 1024 * 1024, "{}", p.pixmap_bytes());
    let Some(Icon::Pixmap(small)) = p.icon(22) else { panic!("sem ícone") };
    assert_eq!((small.width, small.height), (22, 22));
    let Some(Icon::Pixmap(big)) = p.icon(48) else { panic!("sem ícone") };
    assert!(big.width >= 48);
}
