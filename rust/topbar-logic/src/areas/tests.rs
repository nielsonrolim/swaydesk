use serde_json::json;
use swaydesk_workspaces_logic::workspaces;

use super::*;

fn ws(name: &str, output: &str) -> Workspace {
    Workspace { name: name.into(), output: output.into(), visible: false, focused: false, urgent: false, empty: false, tops: vec![7] }
}
/// À vista e com o foco
fn on(name: &str, output: &str) -> Workspace {
    Workspace { visible: true, focused: true, ..ws(name, output) }
}
/// À vista, com o foco em outro monitor
fn seen(name: &str, output: &str) -> Workspace {
    Workspace { visible: true, ..ws(name, output) }
}
fn one() -> Vec<(String, usize)> {
    vec![("eDP-1".into(), 0)]
}
fn two() -> Vec<(String, usize)> {
    vec![("eDP-1".into(), 0), ("DP-1".into(), 1)]
}
fn names(list: &[Button]) -> Vec<&str> {
    list.iter().map(|b| b.name.as_str()).collect()
}
fn labels(list: &[Button]) -> String {
    list.iter().map(|b| b.label.as_str()).collect::<Vec<_>>().join(" ")
}
fn find<'a>(list: &'a [Button], name: &str) -> &'a Button {
    list.iter().find(|b| b.name == name).unwrap_or_else(|| panic!("no {name} in {:?}", names(list)))
}
fn click(list: &[Button], name: &str, output: &str) -> String {
    go(find(list, name), output).unwrap()
}
fn step(list: &[Button], next: bool) -> Option<&str> {
    scroll(list, None, next).map(|b| b.name.as_str())
}
const NINE: &str = "1 2 3 4 5 6 7 8 9";

#[test]
fn nine_buttons_are_always_there() {
    let list = buttons(&[on("2", "eDP-1"), ws("5", "eDP-1")], &one(), "eDP-1");
    assert_eq!(labels(&list), NINE);
    assert!(find(&list, "2").focused && find(&list, "2").visible && !find(&list, "2").empty);
    assert!(!find(&list, "5").empty && !find(&list, "5").visible);
    assert!(find(&list, "3").empty && !find(&list, "3").visible);
}

#[test]
fn before_sway_answers_there_are_nine_empty_ones() {
    let list = buttons(&[], &[], "eDP-1");
    assert_eq!(labels(&list), NINE);
    assert!(list.iter().all(|b| b.empty && !b.focused && !b.visible && !b.urgent));
}

#[test]
fn each_monitor_shows_its_own_without_the_prefix() {
    let all = [seen("3", "eDP-1"), on("13:3", "DP-1"), ws("14:4", "DP-1")];
    let (first, second) = (buttons(&all, &two(), "eDP-1"), buttons(&all, &two(), "DP-1"));
    assert_eq!((labels(&first).as_str(), labels(&second).as_str()), (NINE, NINE));
    assert_eq!(second[0].name, "11:1");
    assert!(find(&first, "3").visible && !find(&first, "3").focused && find(&second, "13:3").focused);
    assert!(find(&first, "4").empty && !find(&second, "14:4").empty);
}

#[test]
fn the_third_monitor_too() {
    let groups = [two(), vec![("HDMI-A-1".into(), 2)]].concat();
    let list = buttons(&[seen("29:9", "HDMI-A-1")], &groups, "HDMI-A-1");
    assert_eq!((labels(&list).as_str(), list[8].name.as_str()), (NINE, "29:9"));
}

#[test]
fn without_the_service_every_monitor_shows_the_plain_ones() {
    let all = [on("1", "eDP-1"), seen("2", "DP-1")];
    let list = buttons(&all, &[], "DP-1");
    assert_eq!(names(&list).join(" "), NINE);
    // A 1 está no outro: aqui é um botão apagado, que leva até lá
    assert!(find(&list, "1").empty && !find(&list, "1").focused);
    assert_eq!(click(&list, "1", "DP-1"), "workspace --no-auto-back-and-forth \"1\"");
    // Uma nova nasce aqui, ou no monitor em que a pessoa a prendeu
    assert_eq!(click(&list, "5", "DP-1"), "focus output \"DP-1\"; workspace --no-auto-back-and-forth \"5\"");
    // A rolagem não vai até a do outro: levaria o foco embora e, com a 2 ainda à vista aqui, ficaria presa nela
    assert_eq!(step(&list, false), Some("9"));
}

#[test]
fn a_short_drop_changes_nothing_when_it_ends() {
    // Menos de 3 s: o Sway leva a área para o monitor que ficou e o serviço ainda não mexeu nos grupos
    let before = [seen("3", "eDP-1"), on("13:3", "DP-1")];
    let during = [ws("3", "eDP-1"), on("13:3", "eDP-1")];
    let list = buttons(&during, &two(), "eDP-1");
    // A janela em uso continua com um botão aceso, depois dos nove
    assert_eq!(names(&list).join(" "), format!("{NINE} 13:3"));
    assert_eq!(list.iter().filter(|b| b.focused).count(), 1);
    assert!(list[9].focused && list[9].label == "3");
    let after = buttons(&before, &two(), "eDP-1");
    assert_eq!((labels(&after).as_str(), labels(&buttons(&before, &two(), "DP-1")).as_str()), (NINE, NINE));
}

#[test]
fn a_long_drop_leaves_the_nine_of_the_one_that_stays() {
    // Mais de 3 s: as janelas entraram na 3 do que ficou
    assert_eq!(labels(&buttons(&[on("3", "eDP-1")], &one(), "eDP-1")), NINE);
    // A primeira tela saiu: a outra passa a usar os números simples
    let now = vec![("DP-1".to_string(), 0)];
    let list = buttons(&[on("3", "DP-1")], &now, "DP-1");
    assert_eq!(names(&list).join(" "), NINE);
}

#[test]
fn a_first_monitor_that_left_shows_plain_and_prefixed_until_the_groups_change() {
    let all = [ws("3", "DP-1"), on("13:3", "DP-1")];
    let list = buttons(&all, &two(), "DP-1");
    assert_eq!(names(&list), ["3", "11:1", "12:2", "13:3", "14:4", "15:5", "16:6", "17:7", "18:8", "19:9"]);
}

#[test]
fn a_monitor_that_came_back_before_the_groups_shows_only_what_it_has() {
    let all = [seen("3", "eDP-1"), on("11:1", "DP-1")];
    let list = buttons(&all, &one(), "DP-1");
    assert_eq!(names(&list), ["11:1"]);
}

#[test]
fn with_every_monitor_off_there_is_still_a_list() {
    // O Sway não lista área nenhuma; os grupos ficam os de antes
    assert_eq!(labels(&buttons(&[], &two(), "DP-1")), NINE);
    assert_eq!(step(&buttons(&[], &two(), "DP-1"), true), None);
}

#[test]
fn urgent_is_of_the_area_with_the_window() {
    let all = [on("1", "eDP-1"), Workspace { urgent: true, ..ws("14:4", "DP-1") }];
    assert!(buttons(&all, &two(), "eDP-1").iter().all(|b| !b.urgent));
    let list = buttons(&all, &two(), "DP-1");
    assert_eq!(list.iter().filter(|b| b.urgent).map(|b| b.name.as_str()).collect::<Vec<_>>(), ["14:4"]);
}

#[test]
fn urgent_comes_from_sway() {
    let all = workspaces(&json!([
        {"name": "1", "output": "eDP-1", "visible": true, "focused": true, "urgent": false, "focus": [4]},
        {"name": "2", "output": "eDP-1", "visible": false, "focused": false, "urgent": true, "focus": [5]},
        {"name": "3", "output": "eDP-1"}
    ]));
    assert_eq!(all.iter().map(|w| w.urgent).collect::<Vec<_>>(), [false, true, false]);
    assert!(find(&buttons(&all, &one(), "eDP-1"), "2").urgent);
}

#[test]
fn an_empty_area_in_view_is_not_one_that_does_not_exist() {
    // O estilo só apaga a que não existe: a vazia à vista no outro monitor continua branca, como hoje
    let all = [on("1", "eDP-1"), Workspace { empty: true, tops: Vec::new(), ..seen("12:2", "DP-1") }];
    let list = buttons(&all, &two(), "DP-1");
    let (shown, missing) = (find(&list, "12:2"), find(&list, "13:3"));
    assert!(shown.empty && shown.visible && missing.empty && !missing.visible);
}

#[test]
fn own_names_come_after_the_numbers_in_sways_order() {
    let all = [on("1", "eDP-1"), ws("web", "eDP-1"), ws("14", "eDP-1"), ws("chat", "eDP-1"), ws("mail", "DP-1")];
    let list = buttons(&all, &two(), "eDP-1");
    assert_eq!(labels(&list), format!("{NINE} 14 web chat"));
    assert!(labels(&buttons(&all, &two(), "DP-1")).ends_with("9 mail"));
}

#[test]
fn a_named_number_takes_the_place_of_the_plain_one() {
    let list = buttons(&[on("3: web", "eDP-1")], &one(), "eDP-1");
    assert_eq!(names(&list), ["1", "2", "3: web", "4", "5", "6", "7", "8", "9"]);
    // Levada para o outro monitor: o 3 da primeira tela leva até ela, como o Super+3
    let all = [on("1", "eDP-1"), seen("3: web", "DP-1")];
    let first = buttons(&all, &two(), "eDP-1");
    assert_eq!((labels(&first).as_str(), click(&first, "3", "eDP-1").as_str()), (NINE, "workspace --no-auto-back-and-forth \"3: web\""));
    // O Sway lê o número sem os dois-pontos também; e a de nome igual vem antes
    let list = buttons(&[on("1", "eDP-1"), seen("3 web", "DP-1")], &two(), "eDP-1");
    assert_eq!(click(&list, "3", "eDP-1"), "workspace --no-auto-back-and-forth \"3 web\"");
    let list = buttons(&[on("1", "eDP-1"), ws("3 web", "DP-1"), seen("3", "DP-1")], &two(), "eDP-1");
    assert_eq!(click(&list, "3", "eDP-1"), "workspace --no-auto-back-and-forth \"3\"");
    let list = buttons(&[on("1", "eDP-1"), seen("3 $web", "DP-1")], &two(), "eDP-1");
    assert_eq!(click(&list, "3", "eDP-1"), "workspace --no-auto-back-and-forth number 3");
    let second = buttons(&all, &two(), "DP-1");
    assert_eq!((second.len(), second[0].name.as_str()), (10, "3: web"));
    // Um "13" da pessoa não é a 3 do segundo monitor
    assert_eq!(buttons(&[seen("13", "DP-1")], &two(), "DP-1").len(), 10);
}

#[test]
fn odd_names_are_only_text() {
    for name in ["<b>&", "_3", "99999999999999999999", "0", "é", "", "a\"b"] {
        let list = buttons(&[on(name, "eDP-1")], &one(), "eDP-1");
        assert_eq!((list.len(), find(&list, name).label.as_str()), (10, name));
    }
}

#[test]
fn a_plain_number_next_to_a_named_one_opens_itself() {
    let list = buttons(&[ws("3", "eDP-1"), on("3: web", "eDP-1")], &one(), "eDP-1");
    assert_eq!(list.len(), 10);
    assert_eq!(click(&list, "3", "eDP-1"), "workspace --no-auto-back-and-forth \"3\"");
    assert_eq!((step(&list, false), step(&list, true)), (Some("3"), Some("4")));
}

#[test]
fn a_click_asks_for_that_area() {
    let list = buttons(&[on("3", "eDP-1"), seen("13:3", "DP-1")], &two(), "DP-1");
    assert_eq!(click(&list, "13:3", "DP-1"), "workspace --no-auto-back-and-forth \"13:3\"");
    // A que não existe nasce no monitor da barra
    let new = "focus output \"DP-1\"; workspace --no-auto-back-and-forth \"14:4\"; move workspace to output \"DP-1\"";
    assert_eq!(click(&list, "14:4", "DP-1"), new);
    // Nada sai do nome para o comando
    let list = buttons(&[on("a\"; exec x", "eDP-1")], &one(), "eDP-1");
    assert_eq!(go(&list[9], "eDP-1"), None);
}

#[test]
fn an_area_taken_to_another_monitor_opens_there() {
    let all = [on("1", "eDP-1"), ws("14:4", "eDP-1"), seen("13:3", "DP-1")];
    let list = buttons(&all, &two(), "DP-1");
    assert_eq!(click(&list, "14:4", "DP-1"), "workspace --no-auto-back-and-forth \"14:4\"");
    assert_eq!(step(&list, true), Some("15:5"));
}

#[test]
fn scrolling_walks_this_monitor_and_wraps() {
    let all = [on("9", "eDP-1"), seen("11:1", "DP-1")];
    let (first, second) = (buttons(&all, &two(), "eDP-1"), buttons(&all, &two(), "DP-1"));
    assert_eq!((step(&first, true), step(&first, false)), (Some("1"), Some("8")));
    // Com o foco no outro monitor, conta da que está à vista neste; as vazias também entram
    assert_eq!((step(&second, true), step(&second, false)), (Some("12:2"), Some("19:9")));
}

#[test]
fn quick_steps_count_from_the_one_asked_for() {
    let list = buttons(&[on("1", "eDP-1")], &one(), "eDP-1");
    let second = scroll(&list, Some("2"), true).unwrap();
    assert_eq!((second.name.as_str(), scroll(&list, Some(&second.name), true).unwrap().name.as_str()), ("3", "4"));
    // Uma que sumiu: volta a contar da que está à vista
    assert_eq!(scroll(&list, Some("web"), true).unwrap().name, "2");
}

#[test]
fn scrolling_goes_past_a_name_that_no_command_takes() {
    let list = buttons(&[on("9", "eDP-1"), ws("a\"b", "eDP-1")], &one(), "eDP-1");
    assert_eq!(step(&list, true), Some("1"));
    let list = buttons(&[on("1", "eDP-1"), ws("a\"b", "eDP-1")], &one(), "eDP-1");
    assert_eq!(step(&list, false), Some("9"));
}

#[test]
fn scrolling_with_a_single_area_stays() {
    let list = buttons(&[on("11:1", "DP-1")], &one(), "DP-1");
    assert_eq!((step(&list, true), step(&list, false)), (None, None));
}

#[test]
fn a_notch_is_a_step_and_a_gesture_is_not_ten() {
    let mut wheel = Wheel::default();
    assert_eq!((wheel.push(0.0, 1.0, false), wheel.push(0.0, -1.0, false), wheel.push(1.0, 0.0, false)), (Some(true), Some(false), Some(true)));
    // Uma roda de alta resolução: três terços
    assert_eq!([1.0 / 3.0; 3].map(|d| wheel.push(0.0, d, false)), [None, None, Some(true)]);
    // Um touchpad: 10 pontos por evento
    assert_eq!((0..20).filter(|_| wheel.push(0.0, 10.0, true).is_some()).count(), 5);
    // O resto de um gesto não entra no outro, nem no sentido contrário
    assert_eq!((wheel.push(0.0, 30.0, true), wheel.push(0.0, -20.0, true), wheel.push(0.0, -20.0, true)), (None, None, Some(false)));
    wheel.push(0.0, 30.0, true);
    wheel.end();
    assert_eq!(wheel.push(0.0, 30.0, true), None);
}

#[test]
fn the_default_mode_is_hidden() {
    assert_eq!((mode("default"), mode(""), mode("resize")), (None, None, Some("resize")));
}
