use serde_json::json;

use super::*;

fn output(name: &str, identity: &str, x: i64) -> Output {
    let pin = (!identity.ends_with("Unknown")).then(|| identity.to_string());
    Output { name: name.into(), identity: identity.into(), pin, active: true, x }
}
fn laptop() -> Output {
    output("eDP-1", "AU Optronics 0x1 Unknown", 0)
}
fn lg() -> Output {
    output("HDMI-A-5", "LG Electronics LG ULTRAWIDE 0x2", 2048)
}
fn dell() -> Output {
    output("DP-3", "Dell U2720 77", 4096)
}
/// As mudanças sem janelas abertas no meio delas
fn plan(before: &Screens, after: &Screens, tree: &Value, memory: &Memory) -> (Vec<String>, Memory) {
    super::plan(&Change::new(before, after, None, &[], &HashMap::new()), tree, memory)
}
fn wraps(before: &Screens, after: &Screens, tree: &Value) -> Vec<String> {
    super::wraps(&Change::new(before, after, None, &[], &HashMap::new()), tree)
}
fn renamed(before: &Screens, after: &Screens, name: &str) -> String {
    Change::new(before, after, None, &[], &HashMap::new()).renamed(name)
}
fn in_view(before: &Screens, after: &Screens, w: &Workspace) -> String {
    Change::new(before, after, None, &[], &HashMap::new()).in_view(w)
}
fn empties(before: &Screens, after: &Screens, now: &[Workspace]) -> Vec<String> {
    Change::new(before, after, None, &[], &HashMap::new()).empties(now)
}
fn start(all: &[Output]) -> Screens {
    Screens::default().update(all, None, None)
}
fn win(id: i64) -> Value {
    json!({"id": id, "type": "con", "nodes": [], "floating_nodes": []})
}
fn full(id: i64) -> Value {
    json!({"id": id, "type": "con", "fullscreen_mode": 1, "nodes": [], "floating_nodes": []})
}
fn con(id: i64, nodes: Vec<Value>) -> Value {
    json!({"id": id, "type": "con", "nodes": nodes, "floating_nodes": []})
}
/// Uma árvore com as áreas numa saída só: a saída não importa para o plano
fn tree(areas: &[(&str, Vec<Value>)]) -> Value {
    let list: Vec<Value> = areas
        .iter()
        .enumerate()
        .map(|(i, (name, nodes))| json!({"id": 1000 + i, "type": "workspace", "name": name, "nodes": nodes, "floating_nodes": []}))
        .collect();
    json!({"nodes": [{"type": "output", "name": "X", "nodes": list}]})
}
fn sticky(id: i64) -> Value {
    json!({"id": id, "type": "floating_con", "sticky": true, "nodes": [], "floating_nodes": []})
}
/// O mesmo que `tree`, com janelas flutuantes na primeira área
fn floating(areas: &[(&str, Vec<Value>)], nodes: Vec<Value>) -> Value {
    let mut tree = tree(areas);
    tree["nodes"][0]["nodes"][0]["floating_nodes"] = json!(nodes);
    tree
}
/// Os comandos numa linha, curtos: "2>3" vai para a área 3, "2" vai para a marca, "@1" é a marca
fn short(commands: &[String]) -> String {
    let one = |c: &String| {
        let id = |c: &str| c.split(['=', ']']).nth(1).unwrap_or_default().to_string();
        let last = c.rsplit([' ']).next().unwrap_or_default().trim_matches('"').to_string();
        match c {
            c if c.starts_with("rename") => format!("{}={last}", c.split('"').nth(1).unwrap_or_default()),
            c if c.contains("mark --add") => format!("@{}", id(c)),
            c if c.contains("container to mark") => id(c),
            c if c.contains("container to workspace") => format!("{}>{}", id(c), c.split('"').nth(1).unwrap_or_default()),
            c if c.contains("container to output") => format!("{}>>{last}", id(c)),
            c if c.contains("swap") => format!("{}x{last}", id(c)),
            c if c.contains("fullscreen") => format!("{}{}", id(c), if last == "enable" { "!" } else { "-" }),
            c if c.starts_with("unmark") => ".".into(),
            c => c.clone(),
        }
    };
    commands.iter().map(one).collect::<Vec<_>>().join(" ")
}
fn mv(id: i64, to: &str) -> String {
    format!("[con_id={id}] move container to workspace \"{to}\"")
}

#[test]
fn reads_the_outputs() {
    let value = json!([{"name": "HDMI-A-5", "make": "LG Electronics", "model": "LG ULTRAWIDE", "serial": "0x2", "active": true,
        "rect": {"x": 2048, "y": 0}}, {"name": "DP-1", "active": false}]);
    let all = outputs(&value);
    assert_eq!(all[0], lg());
    assert_eq!((all[1].active, all[1].identity.as_str()), (false, "Unknown Unknown Unknown"));
}

#[test]
fn the_first_screen() {
    let name = |all: &[Output], primary, remembered| first(all, primary, remembered).map(|o| o.name.clone()).unwrap();
    assert_eq!(name(&[lg(), laptop()], None, None), "eDP-1");
    assert_eq!(name(&[dell(), lg()], None, None), "HDMI-A-5"); // a mais à esquerda
    assert_eq!(name(&[dell(), lg()], None, Some("Dell U2720 77")), "DP-3");
    assert_eq!(name(&[lg(), laptop()], Some("HDMI-A-5"), None), "HDMI-A-5");
    assert_eq!(name(&[lg(), laptop()], Some("LG Electronics LG ULTRAWIDE 0x2"), None), "HDMI-A-5");
    // A tela interna vem antes da lembrada
    let known = lg().identity;
    assert_eq!(name(&[lg(), laptop()], None, Some(&known)), "eDP-1");
    // Entrou com a tampa fechada: a interna aparece na lista, desligada
    let closed = Output { active: false, x: 0, ..laptop() };
    assert_eq!(name(&[closed.clone(), dell(), lg()], None, None), "HDMI-A-5");
    assert_eq!(start(&[closed, dell(), lg()]).groups(), [("HDMI-A-5".to_string(), 0), ("DP-3".to_string(), 1)]);
    // O do primary_monitor não está ligado: vale o padrão
    assert_eq!(name(&[Output { active: false, ..lg() }, laptop()], Some("HDMI-A-5"), None), "eDP-1");
    assert_eq!(first(&[], None, None), None);
}

#[test]
fn names_of_the_areas() {
    assert_eq!((area_name(0, 3), area_name(1, 3), area_name(2, 9)), ("3".into(), "13:3".into(), "29:9".into()));
    assert_eq!(area_of("3"), Some((0, 3)));
    assert_eq!(area_of("13:3"), Some((1, 3)));
    assert_eq!(area_of("13"), None);
    for other in ["10", "20", "0", "web", "", "-1", "3a"] {
        assert_eq!(area_of(other), None, "{other}");
    }
}

#[test]
fn one_screen_uses_the_plain_names_whichever_it_is() {
    assert_eq!(start(&[laptop()]).groups(), [("eDP-1".to_string(), 0)]);
    assert_eq!(start(&[lg()]).groups(), [("HDMI-A-5".to_string(), 0)]);
    let both = start(&[laptop(), lg()]);
    assert_eq!(both.groups(), [("eDP-1".to_string(), 0), ("HDMI-A-5".to_string(), 1)]);
    let closed = both.update(&[lg()], None, None);
    assert_eq!(closed.groups(), [("HDMI-A-5".to_string(), 0)]);
    assert_eq!(closed.update(&[laptop(), lg()], None, None), both);
    // Sem nenhuma ligada, espera
    assert_eq!(both.update(&[], None, None), both);
}

#[test]
fn moving_a_monitor_or_a_late_primary_renumbers_nothing() {
    for primary in [None, Some("eDP-1"), Some("HDMI-A-5")] {
        let before = Screens::default().update(&[laptop(), lg()], primary, None);
        let dragged = before.update(&[laptop(), Output { x: -2560, ..lg() }], primary, None);
        assert_eq!(before, dragged, "{primary:?}");
    }
    // Dois monitores de mesa: arrastar o segundo para a esquerda não o faz o primeiro
    let desk = start(&[lg(), dell()]);
    assert_eq!(desk, desk.update(&[lg(), Output { x: 0, ..dell() }], None, None));
    // Entrou com a tampa fechada e a abriu; ou o do primary_monitor chegou depois
    assert_eq!(start(&[lg()]).update(&[laptop(), lg()], None, None).group_of_output("eDP-1"), 1);
    assert_eq!(start(&[laptop()]).update(&[laptop(), lg()], Some("HDMI-A-5"), None).group_of_output("HDMI-A-5"), 1);
}

#[test]
fn another_port_is_the_same_screen_but_twins_go_by_port() {
    let both = start(&[laptop(), lg()]);
    let port = both.update(&[laptop(), Output { name: "DP-9".into(), ..lg() }], None, None);
    assert_eq!(port.groups(), [("eDP-1".to_string(), 0), ("DP-9".to_string(), 1)]);
    let twins = [output("DP-1", "Acer X Unknown", 0), output("DP-2", "Acer X Unknown", 1920)];
    assert_eq!((label(&twins[1], &twins), label(&lg(), &twins)), ("DP-2".into(), lg().identity));
    let desk = start(&twins);
    assert_eq!(desk.groups(), [("DP-1".to_string(), 0), ("DP-2".to_string(), 1)]);
    // Um sai de vez da lista e volta: cada um continua o mesmo
    for gone in 0..2 {
        let left = desk.update(&twins[1 - gone..2 - gone], None, None);
        assert_eq!(left.groups(), [(twins[1 - gone].name.clone(), 0)]);
        assert_eq!(left.update(&twins, None, None), desk, "{gone}");
    }
    // O segundo chega depois do primeiro
    assert_eq!(start(&twins[1..]).update(&twins, None, None).groups(), [("DP-2".to_string(), 0), ("DP-1".to_string(), 1)]);
}

#[test]
fn the_cable_out_joins_the_equivalent_areas_and_back() {
    let both = start(&[laptop(), lg()]);
    let one = both.update(&[laptop()], None, None);
    // A 3 existe nas duas; a 4 só no monitor: renomear guarda o layout dela
    let out = tree(&[("3", vec![win(1)]), ("13:3", vec![win(2), con(9, vec![win(3), win(4)])]), ("14:4", vec![win(5), win(6)])]);
    let (commands, memory) = plan(&both, &one, &out, &Memory::default());
    assert_eq!(short(&commands), "14:4=4 @1 9 2 ."); // de trás para a frente: 1, 2, 9
    // De volta: a 1 é do notebook, a 7 é nova, e a pessoa levou a 3 para a 5; a 4 e o par 5 e 6 voltam
    let back = tree(&[("3", vec![win(1), win(2), win(4), win(7)]), ("4", vec![win(5), win(6)]), ("5", vec![win(3)])]);
    let (commands, memory) = plan(&one, &both, &back, &memory);
    assert_eq!(short(&commands), "4=14:4 2>13:3 @2 4 .");
    assert_eq!(memory, Memory::default());
}

#[test]
fn a_workspace_the_user_named_receives_the_windows_and_keeps_its_name() {
    let both = start(&[laptop(), lg()]);
    let one = both.update(&[laptop()], None, None);
    // O Super+3 acha a "3: web": um "3" ao lado dela esconderia a janela 2
    let (commands, memory) = plan(&both, &one, &tree(&[("3: web", vec![]), ("13:3", vec![win(2)])]), &Memory::default());
    assert_eq!(commands, [mv(2, "3: web")]);
    let (commands, _) = plan(&one, &both, &tree(&[("3: web", vec![win(2)])]), &memory);
    assert_eq!(commands, [mv(2, "13:3")]);
    // A tampa: o monitor continua ligado e passa a usar os nomes simples; ao abrir, a janela dele volta para ele
    let closed = both.update(&[lg()], None, None);
    let (commands, memory2) = plan(&both, &closed, &tree(&[("3: web", vec![]), ("13:3", vec![win(2)])]), &Memory::default());
    assert_eq!(commands, [mv(2, "3: web")]);
    let (commands, memory2) = plan(&closed, &closed, &tree(&[("3: web", vec![win(2)])]), &memory2);
    assert!(commands.is_empty());
    let (commands, _) = plan(&closed, &both, &tree(&[("3: web", vec![win(2)])]), &memory2);
    assert_eq!(commands, [mv(2, "13:3")]);
    // Um "13" dela não recebe a que volta para o monitor, nem uma área com aspas no nome
    let (commands, _) = plan(&one, &both, &tree(&[("3: web", vec![win(2)]), ("13", vec![win(8)])]), &memory);
    assert_eq!(commands, [mv(2, "13:3")]);
    let (commands, _) = plan(&both, &one, &tree(&[("3: \"web\"", vec![win(1)]), ("13:3", vec![win(2)])]), &Memory::default());
    assert_eq!(commands, ["rename workspace \"13:3\" to \"3\""]);
    // As dela não são levadas, nem quando a nossa volta
    let (commands, _) = plan(&one, &both, &tree(&[("3: web", vec![win(1), win(2)])]), &memory);
    assert_eq!(commands, [mv(2, "13:3")]);
}

#[test]
fn the_lid_closed_keeps_what_is_opened_meanwhile_on_the_monitor() {
    let both = start(&[laptop(), lg()]);
    let closed = both.update(&[lg()], None, None);
    let (commands, memory) = plan(&both, &closed, &tree(&[("3", vec![win(1)]), ("13:3", vec![win(2)]), ("12:2", vec![win(5)])]), &Memory::default());
    assert_eq!(short(&commands), "3=_3 13:3=3 12:2=2 @2 1 .");
    // Aberta: só a 1 é da tela interna. A 2 já era do monitor e a 7 abriu nele
    let (commands, _) = plan(&closed, &both, &tree(&[("3", vec![win(1), win(2), win(7)]), ("2", vec![win(5)])]), &memory);
    assert_eq!(short(&commands), "3=13:3 2=12:2 1>3");
}

#[test]
fn without_the_memory_nothing_comes_back_by_itself() {
    let both = start(&[laptop(), lg()]);
    let one = both.update(&[laptop()], None, None);
    let (commands, _) = plan(&one, &both, &tree(&[("3", vec![win(1), win(2)])]), &Memory::default());
    assert!(commands.is_empty(), "{commands:?}");
}

#[test]
fn a_fullscreen_window_does_not_undo_the_other() {
    let both = start(&[laptop(), lg()]);
    let one = both.update(&[laptop()], None, None);
    let (commands, memory) = plan(&both, &one, &tree(&[("5", vec![full(1)]), ("15:5", vec![full(2), win(3)])]), &Memory::default());
    assert_eq!(short(&commands), "2- @1 3 2 .");
    let (commands, _) = plan(&one, &both, &tree(&[("5", vec![full(1), win(2), win(3)])]), &memory);
    assert_eq!(short(&commands), "2>15:5 @2 3 . 2!");
}

#[test]
fn a_window_the_user_moved_does_not_go_back_to_fullscreen() {
    let all = start(&[laptop(), lg(), dell()]);
    let two = all.update(&[laptop(), dell()], None, None);
    let (_, memory) = plan(&all, &two, &tree(&[("3", vec![full(1)]), ("13:3", vec![full(2)])]), &Memory::default());
    // A pessoa a levou para a 5 do Dell, e o Dell sai
    let one = two.update(&[laptop()], None, None);
    let (commands, _) = plan(&two, &one, &tree(&[("3", vec![full(1)]), ("25:5", vec![win(2)]), ("5", vec![win(9)])]), &memory);
    assert_eq!(short(&commands), "@9 2 .");
}

#[test]
fn a_window_already_in_its_area_gets_fullscreen_back() {
    let both = start(&[laptop(), lg()]);
    let one = both.update(&[laptop()], None, None);
    let before = tree(&[("3: web", vec![full(1)]), ("13:3", vec![full(2)])]);
    let (_, memory) = plan(&both, &one, &before, &Memory::default());
    // O cabo troca as telas: a do monitor é a única, e a área em que a janela está já é a dela
    let other = one.update(&[lg()], None, None);
    // Coberta por outra, espera; e volta quando dá
    let (commands, memory) = plan(&one, &other, &tree(&[("3: web", vec![full(1), win(2)])]), &memory);
    assert!(commands.is_empty(), "{commands:?}");
    let (commands, _) = plan(&other, &both, &tree(&[("3: web", vec![full(1), win(2)])]), &memory);
    assert_eq!(commands, [mv(2, "13:3"), "[con_id=2] fullscreen enable".to_string()]);
    let (commands, memory) = plan(&other, &other, &tree(&[("3: web", vec![win(1), win(2)])]), &memory);
    assert_eq!(commands, ["[con_id=2] fullscreen enable"]);
    let (commands, _) = plan(&other, &other, &tree(&[("3: web", vec![win(1), win(2)])]), &memory);
    assert!(commands.is_empty(), "só uma vez: {commands:?}");
}

#[test]
fn a_mixed_container_is_taken_apart_and_other_names_stay() {
    let both = start(&[laptop(), lg()]);
    let one = both.update(&[laptop()], None, None);
    let (_, memory) = plan(&both, &one, &tree(&[("3", vec![win(1)]), ("13:3", vec![win(2)])]), &Memory::default());
    let (commands, _) = plan(&one, &both, &tree(&[("3", vec![con(9, vec![win(1), win(2)])]), ("web", vec![win(8)]), ("10", vec![win(7)])]), &memory);
    assert_eq!(commands, [mv(2, "13:3")]);
}

#[test]
fn three_screens_leave_and_return_one_by_one() {
    let all = start(&[laptop(), lg(), dell()]);
    let two = all.update(&[laptop(), dell()], None, None);
    assert_eq!(two.groups(), [("eDP-1".to_string(), 0), ("DP-3".to_string(), 2)]);
    let (commands, memory) = plan(&all, &two, &tree(&[("1", vec![win(1)]), ("11:1", vec![win(2)]), ("21:1", vec![win(3)])]), &Memory::default());
    assert_eq!(short(&commands), "@1 2 .");
    // Sai o notebook: o Dell passa a hospedar, e a janela do LG continua lembrada
    let dell_only = two.update(&[dell()], None, None);
    let (commands, memory) = plan(&two, &dell_only, &tree(&[("1", vec![win(1), win(2)]), ("21:1", vec![win(3)])]), &memory);
    assert_eq!(short(&commands), "1=_1 21:1=1 @3 2 1 .");
    let (commands, memory) = plan(&dell_only, &all, &tree(&[("1", vec![win(1), win(2), win(3)])]), &memory);
    assert_eq!(short(&commands), "1=21:1 1>1 2>11:1");
    assert_eq!(memory, Memory::default());
}

fn ws(name: &str, output: &str) -> Workspace {
    Workspace { name: name.into(), output: output.into(), visible: false, focused: false, urgent: false, empty: false, tops: Vec::new() }
}
fn at(name: &str, output: &str, others: &[Workspace]) -> Vec<Workspace> {
    let mut all = others.to_vec();
    all.push(Workspace { visible: true, focused: true, ..ws(name, output) });
    all
}
fn two() -> Vec<(String, usize)> {
    start(&[laptop(), lg()]).groups()
}

#[test]
fn the_state_file_reads_back() {
    assert_eq!(groups_of(&state(&two())), two());
    assert_eq!((groups_of(""), groups_of("{\"groups\": 3}")), (vec![], vec![]));
}

#[test]
fn each_bar_shows_only_the_areas_of_its_output() {
    let areas = persistent(&two()).unwrap();
    assert_eq!((areas.as_object().unwrap().len(), &areas["3"], &areas["13:3"]), (18, &json!(["eDP-1"]), &json!(["HDMI-A-5"])));
    assert_eq!(persistent(&[]), None);
}

#[test]
fn every_area_is_pinned_to_its_screen_in_the_order_of_the_groups() {
    let (h, d) = (lg().identity, dell().identity);
    let lines = start(&[laptop(), lg()]).pins();
    // A tela interna, sem número de série, pela porta
    assert_eq!((lines.len(), &lines[2], &lines[11]), (18, &format!("workspace \"3\" output \"eDP-1\" \"{h}\""), &format!("workspace \"13:3\" output \"{h}\"")));
    // O Sway soma as linhas: as de antes e as de depois de uma tela sair têm de ser as mesmas
    let all = start(&[laptop(), lg(), dell()]);
    let closed = all.update(&[lg(), dell()], None, None);
    assert_eq!((closed.pins(), &all.pins()[0]), (all.pins(), &format!("workspace \"1\" output \"eDP-1\" \"{h}\" \"{d}\"")));
    // Duas iguais, com o mesmo número de série: pela porta
    let twins = [output("DP-1", "Acer X 1", 0), output("DP-2", "Acer X 1", 1920)];
    assert_eq!(start(&twins).pins()[0], "workspace \"1\" output \"DP-1\" \"DP-2\"");
    // A identidade vai como o Sway a compara; a que não cabe num comando, pela porta
    let read = |model: &str, serial: &str| outputs(&json!([{"name": "DP-1", "make": "A", "model": model, "serial": serial, "active": true}]));
    assert_eq!(start(&read("X ", "7 ")).pins()[0], "workspace \"1\" output \"A X  7 \"");
    assert_eq!(start(&read("27\"", "7")).pins()[0], "workspace \"1\" output \"DP-1\"");
    assert_eq!(start(&read("X", "")).pins()[0], "workspace \"1\" output \"DP-1\"");
    assert!(start(&[laptop()]).alone() && !closed.alone() && !start(&[laptop(), lg()]).update(&[lg()], None, None).alone());
}

#[test]
fn a_replaced_monitor_does_not_leave_the_first_one_loose() {
    let id = |o: Output| o.identity;
    let desk = start(&[lg(), dell()]);
    assert_eq!(remember(&[lg(), dell()], &desk, None), Some(id(lg())));
    assert_eq!(remember(&[lg(), dell()], &desk, Some(&format!("{}\n", id(lg())))), None);
    // O LG foi trocado por um à esquerda: os números simples passam ao Dell, e o LG, se voltar, continua na frente
    let all = [output("DP-7", "New One 1", 0), dell()];
    let list = remember(&all, &desk.update(&all, None, Some(&id(lg()))), Some(&id(lg()))).unwrap();
    assert_eq!(list, format!("{}\n{}", id(lg()), id(dell())));
    let dragged = [dell(), output("DP-7", "New One 1", 0)];
    assert_eq!(first(&dragged, None, Some(&list)), Some(&dell()));
    assert_eq!(first(&[dell(), lg()], None, Some(&list)), Some(&lg()));
}

#[test]
fn turning_on_and_off_renames_the_areas_in_use() {
    let empty = Workspace { empty: true, ..ws("2", "HDMI-A-5") };
    assert_eq!(adopt(&two(), &[ws("1", "eDP-1"), empty]), ["rename workspace \"2\" to \"11:1\""]);
    // O "1" nasceu na segunda tela, e o "2" na primeira
    let born = |name: &str, output: &str| Workspace { empty: true, ..ws(name, output) };
    assert_eq!(
        adopt(&two(), &[born("2", "eDP-1"), born("1", "HDMI-A-5")]),
        ["rename workspace \"1\" to \"11:1\"", "rename workspace \"2\" to \"1\""]
    );
    assert_eq!(adopt(&two(), &[ws("1", "eDP-1"), ws("5", "HDMI-A-5"), ws("web", "HDMI-A-5")]), ["rename workspace \"5\" to \"15:5\""]);
    assert!(adopt(&two(), &[ws("5", "HDMI-A-5"), ws("15:5", "HDMI-A-5")]).is_empty());
    let now = [ws("1", "eDP-1"), ws("11:1", "HDMI-A-5"), ws("15:5", "HDMI-A-5"), ws("14", "HDMI-A-5")];
    assert_eq!(release(&now), ["rename workspace \"11:1\" to \"2\"", "rename workspace \"15:5\" to \"5\""]);
}

#[test]
fn an_area_on_the_wrong_screen_goes_home() {
    let now = [ws("3", "HDMI-A-5"), ws("13:3", "HDMI-A-5"), ws("web", "HDMI-A-5"), ws("4", "eDP-1")];
    assert_eq!(strays(&two(), &now), ["[workspace=\"^3$\"] move workspace to output \"eDP-1\""]);
}

#[test]
fn the_keys_stay_on_the_screen_in_use() {
    let go = |go, now: &[Workspace]| target(go, &two(), now);
    assert_eq!(go(Go::Area(3), &at("1", "eDP-1", &[])).as_deref(), Some("number 3"));
    assert_eq!(go(Go::Area(3), &at("12:2", "HDMI-A-5", &[])).as_deref(), Some("\"13:3\""));
    assert_eq!(go(Go::Area(3), &at("web", "HDMI-A-5", &[])).as_deref(), Some("\"13:3\""));
    assert_eq!(go(Go::Next, &at("12:2", "HDMI-A-5", &[ws("3", "eDP-1")])).as_deref(), Some("\"13:3\""));
    assert_eq!(go(Go::Prev, &at("11:1", "HDMI-A-5", &[])), None);
    assert_eq!(go(Go::Next, &at("19:9", "HDMI-A-5", &[])), None);
    assert_eq!(go(Go::Next, &at("web", "HDMI-A-5", &[])).as_deref(), Some("next_on_output"));
    assert_eq!(go(Go::Area(10), &at("1", "eDP-1", &[])), None);
}

#[test]
fn next_does_not_skip_for_a_number_of_the_users() {
    let mine = at("12:2", "HDMI-A-5", &[ws("13", "eDP-1")]);
    assert_eq!(target(Go::Next, &two(), &mine).as_deref(), Some("\"13:3\""));
}

#[test]
fn the_state_says_when_the_users_own_pins_keep_it_off() {
    assert!(pinned(&state_pinned()));
    assert!(groups_of(&state_pinned()).is_empty());
    assert!(!pinned(&state(&two())) && !pinned(""));
}

#[test]
fn without_the_groups_the_keys_are_those_of_sway() {
    let now = at("1", "eDP-1", &[ws("2", "HDMI-A-5")]);
    assert_eq!(target(Go::Area(2), &[], &now).as_deref(), Some("number 2"));
    assert_eq!(target(Go::Next, &[], &now).as_deref(), Some("number 3")); // a 2 está na outra tela
}

#[test]
fn the_area_in_view_keeps_its_place_after_a_change() {
    let both = start(&[laptop(), lg()]);
    let closed = both.update(&[lg()], None, None);
    assert_eq!((renamed(&both, &closed, "12:2"), renamed(&closed, &both, "2")), ("2".into(), "12:2".into()));
    assert_eq!((renamed(&both, &closed, "3"), renamed(&both, &closed, "web")), ("3".into(), "web".into()));
    // As vazias: a tampa fechada, e a primeira vez que um monitor chega na sessão
    let empty = |name: &str, output: &str| Workspace { empty: true, visible: true, ..ws(name, output) };
    assert_eq!(empties(&both, &closed, &[empty("12:2", "HDMI-A-5")]), ["rename workspace \"12:2\" to \"2\""]);
    assert!(empties(&both, &closed, &[empty("12:2", "HDMI-A-5"), ws("2", "HDMI-A-5")]).is_empty());
    // A tampa se abre: a externa sai do "1", e a do notebook, que nasceu no "2", o recebe
    let now = [empty("2", "eDP-1"), empty("1", "HDMI-A-5")];
    assert_eq!(empties(&closed, &both, &now), ["rename workspace \"1\" to \"11:1\"", "rename workspace \"2\" to \"1\""]);
    let alone = start(&[laptop()]);
    // Uma tela no lugar da outra, ou a mesma em outra porta: o que se via continua à vista
    let swapped = alone.update(&[lg()], None, None);
    assert_eq!(in_view(&alone, &swapped, &ws("4", "HDMI-A-5")), "4");
    let moved = both.update(&[laptop(), Output { name: "DP-9".into(), ..lg() }], None, None);
    assert_eq!(in_view(&both, &moved, &empty("12:2", "DP-9")), "12:2");
    let now = [empty("1", "eDP-1"), empty("2", "HDMI-A-5"), empty("web", "HDMI-A-5")];
    assert_eq!(empties(&alone, &alone.update(&[laptop(), lg()], None, None), &now), ["rename workspace \"2\" to \"11:1\""]);
}

#[test]
fn the_workspaces_the_user_named_are_left_alone() {
    assert_eq!((area_of("3: web"), area_of("14"), area_of("13:3"), area_of("3")), (None, None, Some((1, 3)), Some((0, 3))));
    assert!(adopt(&two(), &[ws("3: web", "HDMI-A-5"), ws("14", "eDP-1")]).is_empty());
    // Ao desligar, um segundo "3" ficaria fora do alcance do Super+3
    assert_eq!(release(&[ws("3: web", "eDP-1"), ws("13:3", "HDMI-A-5")]), ["rename workspace \"13:3\" to \"1\""]);
    // O atalho continua a achá-las pelo número
    assert_eq!(target(Go::Next, &two(), &at("3: web", "eDP-1", &[])).as_deref(), Some("number 4"));
}

#[test]
fn a_split_is_never_moved_alone_into_an_empty_area() {
    let both = start(&[laptop(), lg()]);
    let one = both.update(&[laptop()], None, None);
    let go = |nodes: Vec<Value>| {
        let (_, memory) = plan(&both, &one, &tree(&[("3", vec![win(1)]), ("13:3", nodes.clone())]), &Memory::default());
        let mut joined = vec![win(1)];
        joined.extend(nodes);
        short(&plan(&one, &both, &tree(&[("3", joined)]), &memory).0)
    };
    // Uma solta e um grupo; o grupo e depois a solta; só o grupo; um grupo dentro de outro
    assert_eq!(go(vec![win(2), con(9, vec![win(3), win(4)])]), "2>13:3 @2 9 .");
    assert_eq!(go(vec![con(9, vec![win(3), win(4)]), win(2)]), "2>13:3 @2 9 2x9 .");
    assert_eq!(go(vec![con(9, vec![win(3), win(4)])]), "3>13:3 @3 9 @4 3 3x4 .");
    assert_eq!(go(vec![con(9, vec![con(8, vec![win(2)]), con(7, vec![win(3), win(4)])])]), "3>13:3 @3 9 @4 3 3x4 .");
    // Sem duas soltas num grupo, a que está num grupo só dela sai dele
    let wrapped = go(vec![con(9, vec![win(2), con(8, vec![con(7, vec![win(3)])])])]);
    let none = "[con_id=3] split none";
    assert_eq!(wrapped, format!("{none} {none} 2>13:3 @2 9 @3 2 2x3 ."));
    // Um grupo de uma janela só vale como ela
    assert_eq!(go(vec![con(9, vec![con(8, vec![win(2)])])]), "2>13:3");
}

#[test]
fn a_fullscreen_split_counts_too() {
    let both = start(&[laptop(), lg()]);
    let one = both.update(&[laptop()], None, None);
    let group = |full: bool| json!({"id": 9, "type": "con", "fullscreen_mode": i32::from(full), "nodes": [win(2), win(3)], "floating_nodes": []});
    let (commands, memory) = plan(&both, &one, &tree(&[("3", vec![group(true), win(4)]), ("13:3", vec![full(1)])]), &Memory::default());
    assert_eq!(short(&commands), "1- @4 1 .");
    assert_eq!(short(&plan(&one, &both, &tree(&[("3", vec![group(true), win(4), win(1)])]), &memory).0), "1>13:3 1!");
    // O grupo em tela cheia é o que chega
    let (commands, memory) = plan(&both, &one, &tree(&[("3", vec![full(1)]), ("13:3", vec![group(true)])]), &Memory::default());
    assert_eq!(short(&commands), "9- @1 9 .");
    assert_eq!(short(&plan(&one, &both, &tree(&[("3", vec![full(1), group(false)])]), &memory).0), "2>13:3 @2 9 @3 2 2x3 . 9!");
}

#[test]
fn the_screen_that_stays_is_renamed_and_keeps_its_fullscreen() {
    let both = start(&[laptop(), lg()]);
    let closed = both.update(&[lg()], None, None);
    let (commands, memory) = plan(&both, &closed, &tree(&[("3", vec![full(1)]), ("13:3", vec![full(2), con(9, vec![win(3), win(4)])])]), &Memory::default());
    assert_eq!(short(&commands), "3=_3 13:3=3 1- @2 1 .");
    let (commands, _) = plan(&closed, &both, &tree(&[("3", vec![full(2), win(1), con(9, vec![win(3), win(4)])])]), &memory);
    assert_eq!(short(&commands), "3=13:3 1>3 1!");
}

#[test]
fn an_area_in_tabs_is_wrapped_only_to_join_another() {
    let both = start(&[laptop(), lg()]);
    let one = both.update(&[laptop()], None, None);
    let tabs = |areas: &[(&str, Vec<Value>)], which: usize| {
        let mut tree = tree(areas);
        tree["nodes"][0]["nodes"][which]["layout"] = json!("stacked");
        tree
    };
    let two = || vec![win(2), win(3)];
    assert_eq!(wraps(&both, &one, &tabs(&[("3", vec![win(1)]), ("13:3", two())], 1)), ["[con_id=2] layout splith", "[con_id=2] layout stacking"]);
    assert!(wraps(&both, &one, &tabs(&[("4", vec![win(1)]), ("13:3", two())], 1)).is_empty());
    assert!(wraps(&both, &one, &tabs(&[("3", vec![]), ("13:3", two())], 1)).is_empty());
    assert!(wraps(&both, &one, &tabs(&[("3", two()), ("13:3", vec![win(1)])], 0)).is_empty()); // a que fica não muda
    assert!(wraps(&both, &both, &tabs(&[("3", vec![win(1)]), ("13:3", two())], 1)).is_empty());
}

#[test]
fn a_sticky_window_follows_its_screen_and_not_an_area() {
    let both = start(&[laptop(), lg()]);
    let one = both.update(&[laptop()], None, None);
    let (commands, memory) = plan(&both, &one, &floating(&[("13:3", vec![win(2)]), ("3", vec![win(1)])], vec![sticky(5)]), &Memory::default());
    assert_eq!(short(&commands), "@1 2 . [con_id=5] sticky enable");
    // Ela anda pelas áreas da tela que ficou, e volta de onde estiver
    let (commands, memory) = plan(&one, &one, &floating(&[("7", vec![])], vec![sticky(5)]), &memory);
    assert!(commands.is_empty(), "{commands:?}");
    let (commands, memory) = plan(&one, &both, &floating(&[("web", vec![])], vec![sticky(5), sticky(6)]), &memory);
    assert_eq!((short(&commands).as_str(), memory), ("5>>HDMI-A-5", Memory::default()));
    // Na área que volta inteira, vai com ela; uma que é da tela que ficou a segura
    let (_, memory) = plan(&both, &one, &floating(&[("13:3", vec![win(2)])], vec![sticky(5)]), &Memory::default());
    let back = |fixed: Vec<Value>| short(&plan(&one, &both, &floating(&[("3", vec![win(2)])], fixed), &memory).0);
    assert_eq!(back(vec![sticky(5)]), "3=13:3 5>>HDMI-A-5");
    assert_eq!(back(vec![sticky(5), sticky(6)]), "2>13:3 5>>HDMI-A-5");
}

#[test]
fn the_names_of_a_rename() {
    assert_eq!(renaming(&rename("3", "13:3")), Some(("3", "13:3")));
    assert_eq!(renaming("workspace \"3\" output \"DP-1\""), None);
}

#[test]
fn an_area_and_what_is_in_it() {
    let mut tree = floating(&[("3", vec![con(7, vec![win(1), win(2)])]), ("13:3", vec![])], vec![win(6)]);
    tree["nodes"][0]["nodes"][0]["id"] = json!(91);
    tree["nodes"][0]["nodes"][1]["id"] = json!(92);
    let area = area_in(&tree, "3").unwrap();
    assert_eq!(tops(area), [7, 6]);
    assert_eq!(ids(area), HashSet::from([91, 7, 1, 2, 6]));
    assert!(area_in(&tree, "4").is_none() && area_in(&tree, "X").is_none());
    assert!(is_area(&tree, 92) && !is_area(&tree, 7));
}

#[test]
fn who_has_the_keyboard_and_where_it_is() {
    let mut tree = tree(&[("3", vec![con(7, vec![win(1), win(2)])]), ("4", vec![])]);
    assert!(!has_keyboard(&tree));
    tree["nodes"][0]["name"] = json!("DP-1");
    tree["nodes"][0]["nodes"][0]["nodes"][0]["nodes"][1]["focused"] = json!(true);
    assert!(has_keyboard(&tree));
    assert_eq!(home_of(&tree, 2), Some(("DP-1".into(), "3".into())));
    assert_eq!(home_of(&tree, 9), None);
}

/// Uma árvore com as janelas dadas, o foco na `at`, e se ela tem o teclado (se não, a tela está bloqueada).
fn using(windows: &[i64], at: i64, open: bool) -> Value {
    let mut tree = tree(&[("3", windows.iter().map(|id| win(*id)).collect())]);
    tree["id"] = json!(100);
    tree["nodes"][0]["id"] = json!(101);
    tree["nodes"][0]["nodes"][0]["id"] = json!(102);
    tree["focus"] = json!([101]);
    tree["nodes"][0]["focus"] = json!([102]);
    tree["nodes"][0]["nodes"][0]["focus"] = json!([at]);
    tree["focused"] = json!(open);
    tree
}

#[test]
fn typing_counts_only_after_a_pause_in_an_unlocked_session() {
    let s = std::time::Duration::from_secs;
    let (open, locked) = (using(&[1], 1, true), using(&[1], 1, false));
    let mut u = Usage::default();
    u.resumed(&open, s(8));
    assert!(!u.in_use(true, s(9), s(0)), "no pause was seen yet");
    u.idled(&open, s(0));
    assert!(!u.in_use(true, s(9), s(0)), "nobody there");
    u.resumed(&open, s(8));
    assert!(u.in_use(true, s(9), s(0)));
    assert!(!u.in_use(false, s(9), s(0)), "locked now");
    assert!(!u.in_use(true, s(9), s(60)), "it slept meanwhile");
    u.idled(&locked, s(0));
    u.resumed(&locked, s(8));
    assert!(!u.in_use(true, s(9), s(0)), "that was the password");
    u.idled(&open, s(60));
    u.resumed(&open, s(8));
    assert!(u.in_use(true, s(9), s(60)));
    // Bloqueou no meio da pausa
    u.idled(&open, s(60));
    u.resumed(&locked, s(8));
    assert!(!u.in_use(true, s(9), s(60)), "the password again");
}

#[test]
fn a_video_that_comes_back_into_view_is_not_someone() {
    let ms = std::time::Duration::from_millis;
    let open = using(&[1], 1, true);
    let mut u = Usage::default();
    u.idled(&open, ms(0));
    u.resumed(&open, ms(8000));
    assert!(!u.in_use(true, ms(8100), ms(0)), "with version 1 it can be the inhibitor");
    assert!(u.in_use(true, ms(9000), ms(0)));
    u.started(true, ms(0), ms(0));
    u.idled(&open, ms(0));
    u.resumed(&open, ms(8000));
    assert!(u.in_use(true, ms(8100), ms(0)));
}

#[test]
fn typing_without_a_pause_counts_too() {
    let s = std::time::Duration::from_secs;
    let mut u = Usage::default();
    u.started(true, s(10), s(0));
    assert!(!u.in_use(true, s(12), s(0)), "too soon to know");
    assert!(u.in_use(true, s(13), s(0)));
    assert!(!u.in_use(true, s(13), s(60)));
    u.idled(&using(&[1], 1, true), s(0));
    assert!(!u.in_use(true, s(30), s(0)));
    let mut locked = Usage::default();
    locked.started(false, s(10), s(0));
    assert!(!locked.in_use(true, s(30), s(0)));
}

#[test]
fn a_window_that_opens_with_nobody_there() {
    let s = std::time::Duration::from_secs;
    let mut u = Usage::default();
    assert!(!u.by_itself(1, &using(&[1, 2], 2, true)), "no pause: it was the user");
    u.idled(&using(&[1], 1, true), s(0));
    assert!(u.by_itself(1, &using(&[1, 2], 2, true)));
    assert!(!u.by_itself(1, &using(&[1], 1, true)), "nothing moved");
    assert!(!u.by_itself(9, &using(&[1, 2], 2, true)), "the user had already left the 9");
    // Depois dela, o uso volta, e outra se abre noutra pausa
    u.resumed(&using(&[1, 2], 2, true), s(8));
    assert!(u.by_itself(1, &using(&[1, 2], 2, true)));
    u.idled(&using(&[1, 2], 2, true), s(0));
    assert!(u.by_itself(1, &using(&[1, 2, 3], 3, true)));
    u.resumed(&using(&[1, 2, 3], 3, true), s(8));
    assert!(!u.by_itself(1, &using(&[1, 2, 3], 1, true)), "the user went back to the 1");
    // A tecla que acaba com a pausa vai para uma que já existia
    let mut key = Usage::default();
    key.idled(&using(&[1, 2], 1, true), s(0));
    key.resumed(&using(&[1, 2], 2, true), s(8));
    assert!(!key.by_itself(1, &using(&[1, 2], 2, true)));
}

#[test]
fn a_window_under_a_full_screen_one() {
    let area = |nodes| area_in(&tree(&[("3", nodes)]), "3").unwrap().clone();
    let beside = area(vec![win(1), con(7, vec![win(2), full(3)])]);
    assert!(covered(&beside, 1) && covered(&beside, 2) && !covered(&beside, 3));
    let mut group = con(7, vec![win(2), win(3)]);
    group["fullscreen_mode"] = json!(1);
    let group = area(vec![win(1), group]);
    assert!(covered(&group, 1) && !covered(&group, 2));
    assert!(!covered(&area(vec![win(1), win(2)]), 1));
}

#[test]
fn the_window_in_use() {
    // Nenhum nó com "focused": é assim com a tela bloqueada
    let mut tree = floating(&[("3", vec![con(7, vec![win(1), win(2)])])], vec![win(6)]);
    tree["nodes"][0]["id"] = json!(90);
    tree["nodes"][0]["nodes"][0]["id"] = json!(91);
    tree["focus"] = json!([90]);
    tree["nodes"][0]["focus"] = json!([91]);
    assert_eq!(focused(&tree), Some(91));
    tree["nodes"][0]["nodes"][0]["focus"] = json!([6, 7]);
    assert_eq!(focused(&tree), Some(6));
    tree["nodes"][0]["nodes"][0]["focus"] = json!([7, 6]);
    tree["nodes"][0]["nodes"][0]["nodes"][0]["focus"] = json!([2, 1]);
    assert_eq!(focused(&tree), Some(2));
}

#[test]
fn the_line_that_turns_it_off_counts_in_a_broken_file() {
    let off = |text| turned_off(text, "workspaces_per_monitor");
    assert!(off("[enabled]\nworkspaces_per_monitor = false # no\ndock = \n"));
    assert!(!off("[enabled]\n# workspaces_per_monitor = false\ndock = \n"));
    assert!(!off("[enabled]\nworkspaces_per_monitor = true\nx = false\n"));
}

#[test]
fn a_sticky_window_in_a_hidden_area_comes_into_view() {
    let tree = floating(&[("17:7", vec![win(1)])], vec![sticky(5), win(6)]);
    let shown = Workspace { visible: true, ..ws("17:7", "HDMI-A-5") };
    assert_eq!(unhide(&tree, &[ws("17:7", "HDMI-A-5")]), ["[con_id=5] sticky enable"]);
    assert!(unhide(&tree, &[shown]).is_empty() && unhide(&tree, &[]).is_empty());
}

#[test]
fn a_window_that_is_tiled_again_is_not_sticky() {
    let both = start(&[laptop(), lg()]);
    let one = both.update(&[laptop()], None, None);
    let was = json!({"id": 2, "type": "con", "sticky": true, "nodes": [], "floating_nodes": []});
    assert_eq!(short(&plan(&both, &one, &tree(&[("3", vec![win(1)]), ("13:3", vec![was])]), &Memory::default()).0), "@1 2 .");
}

#[test]
fn an_area_without_tiled_windows_changes_its_name_with_the_screen() {
    let both = start(&[laptop(), lg()]);
    let closed = both.update(&[lg()], None, None);
    let only = |name: &str, nodes: Vec<Value>| floating(&[(name, vec![])], nodes);
    assert_eq!(short(&plan(&closed, &both, &only("3", vec![sticky(5)]), &Memory::default()).0), "3=13:3");
    assert_eq!(short(&plan(&both, &closed, &only("13:3", vec![sticky(5)]), &Memory::default()).0), "13:3=3 [con_id=5] sticky enable");
    // Se tudo nela volta para a outra tela, vai inteira (o `strays` a leva); com uma fixa desta, só as janelas
    let (_, memory) = plan(&both, &closed, &tree(&[("3", vec![win(1)]), ("13:3", vec![])]), &Memory::default());
    assert!(plan(&closed, &both, &tree(&[("3", vec![win(1)])]), &memory).0.is_empty());
    assert_eq!(short(&plan(&closed, &both, &floating(&[("3", vec![win(1)])], vec![sticky(5)]), &memory).0), "3=13:3 1>3");
}

#[test]
fn a_sticky_window_is_shown_again_when_a_second_screen_leaves() {
    let all = start(&[laptop(), lg(), dell()]);
    let two = all.update(&[laptop(), dell()], None, None);
    let (_, memory) = plan(&all, &two, &floating(&[("11:1", vec![])], vec![sticky(5)]), &Memory::default());
    let one = two.update(&[dell()], None, None);
    let (commands, memory) = plan(&two, &one, &floating(&[("1", vec![])], vec![sticky(5)]), &memory);
    assert_eq!(short(&commands), "[con_id=5] sticky enable");
    assert_eq!(short(&plan(&one, &all, &floating(&[("web", vec![])], vec![sticky(5)]), &memory).0), "5>>HDMI-A-5");
}

#[test]
fn fullscreen_is_given_back_once_and_only_to_what_returned() {
    let both = start(&[laptop(), lg()]);
    let one = both.update(&[laptop()], None, None);
    let (_, memory) = plan(&both, &one, &tree(&[("3", vec![full(1)]), ("13:3", vec![full(2)])]), &Memory::default());
    // A pessoa já a pôs em tela cheia: volta com ela, e nada fica lembrado
    let (commands, memory) = plan(&one, &both, &tree(&[("3", vec![win(1), full(2)])]), &memory);
    assert_eq!((short(&commands).as_str(), memory), ("2- 2>13:3 2!", Memory::default()));
    // O grupo ganhou uma janela, que fica: as duas voltam sem ele
    let group = |nodes: Vec<Value>, full: i32| json!({"id": 9, "type": "con", "fullscreen_mode": full, "nodes": nodes, "floating_nodes": []});
    let (_, memory) = plan(&both, &one, &tree(&[("3", vec![full(1)]), ("13:3", vec![group(vec![win(2), win(3)], 1)])]), &Memory::default());
    let (commands, _) = plan(&one, &both, &tree(&[("3", vec![full(1), group(vec![win(2), win(7), win(3)], 0)])]), &memory);
    assert_eq!(short(&commands), "2>13:3 @2 3 .");
}

/// A mudança `before` para `after`, com as áreas de quando ela começou
fn change<'a>(before: &'a Screens, after: &'a Screens, first: &[Workspace], now: &[Workspace]) -> Change<'a> {
    Change::new(before, after, Some(first), now, &HashMap::new())
}
fn empty(name: &str, output: &str) -> Workspace {
    Workspace { empty: true, visible: true, ..ws(name, output) }
}

#[test]
fn a_screen_that_flickers_keeps_its_names() {
    // Saiu e voltou antes da espera: o Sway a põe numa área de número simples, vazia ou já com uma janela nova
    let both = start(&[laptop(), lg()]);
    let first = [ws("3", "eDP-1"), ws("13:3", "HDMI-A-5")];
    let fix = |first: Option<&[Workspace]>, more: &[Workspace], views: &Views| repair(&both, first, &[&first_areas(), more].concat(), views, |_| false);
    fn first_areas() -> Vec<Workspace> {
        vec![ws("3", "eDP-1"), ws("13:3", "HDMI-A-5")]
    }
    let none = Views::default();
    assert_eq!(fix(Some(&first), &[empty("1", "HDMI-A-5")], &none), ["rename workspace \"1\" to \"11:1\""]);
    assert_eq!(fix(Some(&first), &[ws("1", "HDMI-A-5")], &none), ["rename workspace \"1\" to \"11:1\""]);
    // O número já em uso nela: o primeiro livre
    assert_eq!(fix(Some(&first), &[ws("1", "HDMI-A-5"), ws("11:1", "HDMI-A-5")], &none), ["rename workspace \"1\" to \"12:2\""]);
    // A área vazia que se via sumiu com a tela, e volta; com uma janela, é uma área nova
    let mut views = Views::default();
    views.saw(&both, "HDMI-A-5", "14:4");
    assert_eq!(fix(Some(&first), &[empty("1", "HDMI-A-5")], &views), ["rename workspace \"1\" to \"14:4\""]);
    assert_eq!(fix(Some(&first), &[ws("1", "HDMI-A-5")], &views), ["rename workspace \"1\" to \"11:1\""]);
    // Uma de prefixo, com uma janela nova, que foi parar na primeira: volta com a tela dela, e não muda de nome
    assert!(fix(Some(&first), &[ws("12:2", "eDP-1")], &none).is_empty());
    assert_eq!(fix(Some(&first), &[empty("12:2", "eDP-1")], &none), ["rename workspace \"12:2\" to \"2\""]);
    // O nome já é da tela (o Sway 1.12): só a que piscou volta à que se via, se ela sumiu
    let flicker = |more: &[Workspace], back: bool| repair(&both, Some(&first), &[&first_areas(), more].concat(), &views, |_| back);
    assert_eq!(flicker(&[empty("11:1", "HDMI-A-5")], true), ["rename workspace \"11:1\" to \"14:4\""]);
    assert!(flicker(&[empty("11:1", "HDMI-A-5")], false).is_empty() && flicker(&[empty("14:4", "HDMI-A-5")], true).is_empty());
    assert!(flicker(&[ws("14:4", "HDMI-A-5"), empty("11:1", "HDMI-A-5")], true).is_empty());
    // Se a 1 já tinha janelas, foi a pessoa que a levou para lá; sem saber, também fica. As dela e as do lugar certo, idem
    assert!(fix(Some(&[ws("1", "HDMI-A-5")]), &[ws("1", "HDMI-A-5")], &none).is_empty());
    assert!(fix(None, &[ws("1", "HDMI-A-5")], &none).is_empty());
    assert!(fix(Some(&first), &[empty("web", "HDMI-A-5"), empty("5", "eDP-1"), empty("2", "DP-9")], &none).is_empty());
}

#[test]
fn another_monitor_on_the_same_port_is_not_the_one_that_left() {
    let both = start(&[laptop(), lg()]);
    let on = |o: Output| Output { name: "HDMI-A-5".into(), ..o };
    assert!(both.still(&[laptop(), lg()], "HDMI-A-5") && !both.still(&[laptop(), on(dell())], "HDMI-A-5"));
    assert!(!both.still(&[laptop(), Output { active: false, ..lg() }], "HDMI-A-5") && !both.still(&[laptop(), dell()], "DP-3"));
    // Sem série nem modelo, só a porta a identifica
    let plain = on(output("x", "Unknown Unknown Unknown", 2048));
    assert!(start(&[laptop(), plain.clone()]).still(&[laptop(), plain], "HDMI-A-5"));
}

#[test]
fn a_window_opened_on_a_screen_that_arrives_stays_on_it() {
    let (alone, both) = (start(&[laptop()]), start(&[laptop(), lg()]));
    // No monitor que chega
    let (first, now) = ([ws("1", "eDP-1"), empty("2", "HDMI-A-5")], [ws("1", "eDP-1"), ws("2", "HDMI-A-5")]);
    let opened = tree(&[("1", vec![win(1)]), ("2", vec![win(7)])]);
    let new = change(&alone, &both, &first, &now);
    assert_eq!((short(&super::plan(&new, &opened, &Memory::default()).0).as_str(), new.in_view(&now[1]).as_str()), ("2=12:2", "12:2"));
    // Na tela interna, com a tampa abrindo: a "2" é dela, e não do monitor que usava os números simples
    let closed = both.update(&[lg()], None, None);
    let (first, now) = ([ws("1", "HDMI-A-5"), empty("2", "eDP-1")], [ws("1", "HDMI-A-5"), ws("2", "eDP-1")]);
    let new = change(&closed, &both, &first, &now);
    assert_eq!((short(&super::plan(&new, &opened, &Memory::default()).0).as_str(), new.in_view(&now[1]).as_str()), ("1=11:1", "2"));
    // Uma de prefixo é da tela do prefixo, que saiu, mesmo com janelas novas e já na outra
    let now = [ws("1", "eDP-1"), ws("13:3", "eDP-1")];
    let gone = change(&both, &alone, &[ws("1", "eDP-1")], &now);
    assert_eq!(gone.owner("13:3"), Some(("LG Electronics LG ULTRAWIDE 0x2", 3)));
    assert!(super::opened(Some(&first), &now[1]) && !super::opened(None, &now[1]) && !super::opened(Some(&first), &empty("2", "eDP-1")));
    // Uma janela nova numa área que já tinha outras, e um que só mudou de área
    let with = |name: &str, tops: &[i64]| Workspace { tops: tops.to_vec(), ..ws(name, "eDP-1") };
    let first = [with("3", &[1, 2]), with("4", &[3])];
    assert!(in_use(Some(&first), &with("3", &[1, 9])) && !in_use(Some(&first), &with("3", &[1, 3])) && !in_use(None, &with("3", &[9])));
}

#[test]
fn a_screen_that_returns_shows_what_it_showed() {
    let both = start(&[laptop(), lg()]);
    let mut views = Views::default();
    views.saw(&both, "HDMI-A-5", "13:3");
    views.saw(&both, "eDP-1", "web");
    views.saw(&both, "DP-9", "4"); // uma que não é das telas
    let now = [ws("13:3", "HDMI-A-5"), ws("web", "eDP-1")];
    let last = |screens: &Screens, output: &str, now: &[Workspace]| views.last(screens, output, now);
    assert_eq!((last(&both, "HDMI-A-5", &now), last(&both, "eDP-1", &now), last(&both, "DP-9", &now)), (Some("13:3".into()), Some("web".into()), None));
    let closed = both.update(&[lg()], None, None);
    assert_eq!(last(&closed, "HDMI-A-5", &[ws("3", "HDMI-A-5")]).as_deref(), Some("3"));
    // Uma que a pessoa trouxe de outra tela: ela mesma, e não a de mesmo número
    let mut brought = Views::default();
    brought.saw(&both, "eDP-1", "13:3");
    let now = [ws("3", "eDP-1"), ws("13:3", "eDP-1")];
    assert_eq!(brought.last(&both, "eDP-1", &now).as_deref(), Some("13:3"));
    // Vazia, ou em outra tela, não
    assert_eq!((last(&both, "HDMI-A-5", &[empty("13:3", "HDMI-A-5")]), last(&both, "HDMI-A-5", &[ws("13:3", "eDP-1")])), (None, None));
}

#[test]
fn the_bar_is_opened_again_only_without_the_areas_of_a_screen() {
    let config = |list: Value| format!("// Generated: \"x\"\n{}\n", json!({"sway/workspaces": {"persistent-workspaces": list}}));
    let plain = config(json!({"1": [], "2": []}));
    let mine = config(persistent(&two()).unwrap());
    let one = &two()[..1];
    assert!(bar_knows(&plain, &[]) && bar_knows(&plain, one) && !bar_knows(&plain, &two()));
    assert!(bar_knows(&mine, &two()) && bar_knows(&mine, one) && !bar_knows(&mine, &[]));
    assert!(!bar_knows(&config(persistent(one).unwrap()), &two()));
    // O modelo da pessoa sem a lista, várias barras, e nenhum config
    assert!(bar_knows("{\"sway/workspaces\": {}}", &two()) && bar_knows(&format!("[{}, {{}}]", mine.lines().last().unwrap()), &two()));
    assert!(bar_knows("", one) && !bar_knows("", &two()));
    // Desligado: nem a lista de uma tela só, que prende as áreas a ela
    assert!(!bar_knows(&config(persistent(one).unwrap()), &[]) && bar_knows("", &[]));
    assert!(bar_has_outputs(&mine) && !bar_has_outputs(&plain) && !bar_has_outputs(""));
}

#[test]
fn the_arrangement_survives_the_service_but_not_the_session() {
    let two = start(&[laptop(), lg()]);
    let away = HashMap::from([("13:3".to_string(), "eDP-1".to_string())]);
    let text = state_of(&two.groups(), &two, None, &away, "7-1-2");
    assert_eq!(groups_of(&text), two.groups());
    assert_eq!(saved(&text, "7-1-2"), Some(Saved { screens: two.clone(), away: away.clone(), halfway: false }));
    // Outra sessão, uma sem socket, o arquivo de uma versão antiga e um estragado: tudo do começo
    let broken = text.replace("\"pins\":[", "\"pins\":[\"x\",");
    let nowhere = state_of(&two.groups(), &two, None, &away, "");
    for (text, session) in [(text.as_str(), "7-1-3"), (&nowhere, ""), (&state(&two.groups()), "7-1-2"), (&broken, "7-1-2"), ("{", "7-1-2")] {
        assert_eq!(saved(text, session), None, "{text}");
    }
}

#[test]
fn a_service_that_died_in_the_middle_of_a_change_knows_where_from() {
    let two = start(&[laptop(), lg()]);
    let one = two.update(&[lg()], None, None);
    let after = |screens: &Screens, before: &Screens| {
        let saved = saved(&state_of(&screens.groups(), screens, Some(before), &HashMap::new(), "7"), "7").unwrap();
        (saved.screens, saved.halfway)
    };
    // Uma tela saía: a mudança se refaz, do arranjo de antes. Voltava: vale o novo
    assert_eq!(after(&one, &two), (two.clone(), true));
    assert_eq!(after(&two, &one), (two.clone(), true));
}

#[test]
fn the_names_a_change_left_halfway_are_undone() {
    // A primeira tela saía: a 13:3 já é a 3, a 3 da primeira está de lado, e a 4 foi a pessoa que levou à segunda
    let now = [ws("3", "HDMI-A-5"), ws("_3", "HDMI-A-5"), ws("4", "HDMI-A-5"), ws("_web", "HDMI-A-5")];
    let away = HashMap::from([("4".to_string(), "HDMI-A-5".to_string())]);
    let saved = |halfway| Saved { screens: start(&[laptop(), lg()]), away: away.clone(), halfway };
    assert_eq!(saved(true).recover(&now), ["rename workspace \"3\" to \"13:3\"", "rename workspace \"_3\" to \"3\""]);
    assert_eq!(saved(false).recover(&now), Vec::<String>::new());
}

#[test]
fn a_group_that_is_gone_is_moved_window_by_window() {
    let tree = tree(&[("3", vec![win(1), con(9, vec![win(2), con(8, vec![win(3), win(4)])])])]);
    let to = |id| format!("[con_id={id}] move container to mark _x");
    let gone = super::tests::tree(&[("3", vec![win(1), win(2), win(3), win(4)])]);
    assert_eq!(instead(&to(9), &tree, &gone), [to(4), to(3), to(2)]); // cada uma entra logo depois da marcada
    let area = |id| format!("[con_id={id}] move container to workspace \"13:3\"");
    assert_eq!(instead(&area(8), &tree, &gone), [area(3), area(4)]);
    assert_eq!(instead("[con_id=8] mark --add _x", &tree, &gone), ["[con_id=3] mark --add _x"]);
    // O grupo ainda está lá: soltá-lo desfaria as abas
    assert_eq!(instead(&to(9), &tree, &tree), Vec::<String>::new());
    // Uma janela que fechou, uma que falhou por outro motivo e o que não leva nada
    for command in [to(7).as_str(), &to(2), "[con_id=9] layout tabbed", "rename workspace \"3\" to \"13:3\""] {
        assert_eq!(instead(command, &tree, &gone), Vec::<String>::new(), "{command}");
    }
}

#[test]
fn the_area_sway_makes_for_an_output_left_without_one_gets_its_name() {
    let empty = |name: &str, output: &str, focused| Workspace { visible: true, empty: true, focused, ..ws(name, output) };
    let groups = two();
    assert_eq!(sway_made(&groups, &[ws("13:3", "eDP-1"), empty("1", "HDMI-A-5", false)]), ["rename workspace \"1\" to \"11:1\""]);
    assert_eq!(sway_made(&groups, &[ws("11:1", "eDP-1"), empty("1", "HDMI-A-5", false)]), ["rename workspace \"1\" to \"12:2\""]);
    assert_eq!(sway_made(&groups, &[ws("13:3", "HDMI-A-5"), empty("5", "eDP-1", false)]), Vec::<String>::new());
    // Uma com janelas, ou com o teclado, foi a pessoa que pôs ali; e na primeira tela o número simples é o dela
    assert_eq!(sway_made(&groups, &[ws("4", "HDMI-A-5"), empty("1", "eDP-1", false)]), Vec::<String>::new());
    assert_eq!(sway_made(&groups, &[empty("4", "HDMI-A-5", true)]), Vec::<String>::new());
}

#[test]
fn the_areas_that_stay_away_keep_their_output() {
    let three = start(&[laptop(), lg(), dell()]);
    let (one, two) = (three.update(&[laptop(), lg()], None, None), three.update(&[laptop(), dell()], None, None));
    let away = HashMap::from([("13:3".to_string(), "eDP-1".to_string())]);
    let now = [ws("13:3", "eDP-1"), ws("23:3", "eDP-1")];
    assert_eq!(Change::new(&three, &one, None, &now, &away).away(), away);
    // A tela do nome saiu: a área é da tela em que está
    assert_eq!(Change::new(&three, &two, None, &now, &away).away(), HashMap::new());
}

#[test]
fn an_empty_area_taken_away_counts_too() {
    let area = |name: &str, output: &str, empty| Workspace { empty, ..ws(name, output) };
    let now = [area("13:3", "eDP-1", true), area("3", "eDP-1", false), area("14:4", "HDMI-A-5", false), area("4", "HDMI-A-5", false), area("web", "HDMI-A-5", false)];
    let wanted = HashMap::from([("13:3".to_string(), "eDP-1".to_string()), ("4".to_string(), "HDMI-A-5".to_string())]);
    assert_eq!(away(&two(), &now), wanted);
}

#[test]
fn an_area_is_shown_by_its_number() {
    for (name, wanted) in [("3", "3"), ("13:3", "3"), ("29:9", "9"), ("3: web", "3: web"), ("13:4", "13:4"), ("14", "14"), ("web", "web")] {
        assert_eq!(shown(name), wanted);
    }
}
