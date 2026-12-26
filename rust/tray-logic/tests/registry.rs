use swaydesk_tray_logic::registry::{Item, Registry};

fn item(service: &str, path: &str) -> Item {
    Item { service: service.into(), path: path.into() }
}

#[test]
fn a_bus_name_gets_the_default_path() {
    // Qt e Electron: registram o nome
    let got = Item::from_registration("org.kde.StatusNotifierItem-12-1", ":1.9");
    assert_eq!(got, Some(item("org.kde.StatusNotifierItem-12-1", "/StatusNotifierItem")));
}

#[test]
fn a_bare_path_belongs_to_the_sender() {
    // AppIndicator: registra só o caminho
    let got = Item::from_registration("/org/ayatana/NotificationItem/nm_applet", ":1.9");
    assert_eq!(got, Some(item(":1.9", "/org/ayatana/NotificationItem/nm_applet")));
}

#[test]
fn a_listed_entry_splits_at_the_first_slash() {
    // RegisteredStatusNotifierItems de um watcher que já existia
    assert_eq!(Item::from_listed(":1.9/a/b"), Some(item(":1.9", "/a/b")));
    assert_eq!(Item::from_listed(":1.9"), Some(item(":1.9", "/StatusNotifierItem")));
    assert_eq!(item(":1.9", "/a/b").id(), ":1.9/a/b");
}

#[test]
fn garbage_is_refused() {
    for bad in ["", "/", "//a", "/a/", "/a b", "no dots", ".a.b", "a..b", ":", "a.b/c d"] {
        assert_eq!(Item::from_registration(bad, ":1.9"), None, "{bad:?}");
    }
}

#[test]
fn registering_twice_keeps_one() {
    let mut r = Registry::default();
    assert!(r.add(item(":1.9", "/a"), ":1.9"));
    assert!(!r.add(item(":1.9", "/a"), ":1.9"));
    assert_eq!(r.ids(), [":1.9/a"]);
}

#[test]
fn a_vanished_owner_takes_all_of_its_items() {
    let mut r = Registry::default();
    r.add(item(":1.9", "/a"), ":1.9");
    r.add(item("org.example.Tray", "/StatusNotifierItem"), ":1.9"); // nome conhecido do mesmo dono
    r.add(item(":1.10", "/a"), ":1.10");
    assert_eq!(r.owner_gone(":1.9"), [":1.9/a", "org.example.Tray/StatusNotifierItem"]);
    assert_eq!(r.ids(), [":1.10/a"]);
}

#[test]
fn a_released_name_takes_its_items_even_with_the_owner_alive() {
    let mut r = Registry::default();
    r.add(item("org.example.Tray", "/StatusNotifierItem"), ":1.9");
    assert_eq!(r.owner_gone("org.example.Tray"), ["org.example.Tray/StatusNotifierItem"]);
    assert!(r.ids().is_empty());
}

#[test]
fn a_flood_of_registrations_is_capped() {
    let mut r = Registry::default();
    for n in 0..1000 {
        let owner = format!(":1.{n}");
        r.add(item(&owner, "/a"), &owner);
    }
    assert_eq!(r.ids().len(), swaydesk_tray_logic::registry::MAX_ITEMS);
}

#[test]
fn an_item_that_has_not_answered_is_asked_again_with_a_growing_wait_and_then_left() {
    let waits: Vec<Option<u32>> = (0..6).map(swaydesk_tray_logic::registry::retry_after).collect();
    assert_eq!(waits, [Some(1), Some(2), Some(4), Some(8), Some(16), None]);
}

#[test]
fn one_program_cannot_take_the_whole_tray() {
    let mut registry = swaydesk_tray_logic::registry::Registry::default();
    let item = |n: usize| swaydesk_tray_logic::registry::Item::from_registration(&format!("/item/{n}"), ":1.5").unwrap();
    let added = (0..20).filter(|&n| registry.add(item(n), ":1.5")).count();
    assert_eq!(added, swaydesk_tray_logic::registry::MAX_PER_OWNER);
    let other = swaydesk_tray_logic::registry::Item::from_registration("/item/0", ":1.6").unwrap();
    assert!(registry.add(other, ":1.6"));
}

#[test]
fn at_a_programs_limit_its_oldest_item_leaves_for_the_new_one() {
    use swaydesk_tray_logic::registry::{Item, Registry, MAX_PER_OWNER};
    let mut registry = Registry::default();
    let item = |n: usize| Item::from_registration(&format!("/item/{n}"), ":1.5").unwrap();
    for n in 0..MAX_PER_OWNER {
        assert_eq!(registry.evict_for(&item(n), ":1.5"), None);
        assert!(registry.add(item(n), ":1.5"));
    }
    // Registrado de novo, ninguém sai
    assert_eq!(registry.evict_for(&item(3), ":1.5"), None);
    assert_eq!(registry.evict_for(&item(MAX_PER_OWNER), ":1.5"), Some(item(0)));
    assert!(registry.add(item(MAX_PER_OWNER), ":1.5"));
}
