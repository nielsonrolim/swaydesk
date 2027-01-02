//! O foco antes de desligar uma tela. O Sway (1.10.1, 1.11 e 1.12) usa memória já liberada, e cai ao religar, quando a
//! área em uso é destruída na retirada da saída e ele não consegue focar outra coisa (o escolhido está atrás de uma
//! tela cheia). Saber de fora qual ele escolheria não dá. Uma área só é destruída se está vazia ou só tem janelas
//! fixas: quando a em uso é assim e vai sair, o foco vai antes para a tela que fica, cuja área visível não é destruída.

use serde_json::Value;

use crate::config::safe_name;

/// O que mandar antes dos comandos, e a janela que tinha o foco.
#[derive(Debug, PartialEq, Eq)]
pub struct Plan {
    pub away: String,
    window: Option<i64>,
    moved_to: Option<i64>,
}

/// Vale consultar o Sway? Só se os comandos desligam alguma saída.
pub fn turns_off(commands: &str) -> bool {
    outputs(commands).any(|(_, on)| !on)
}

/// O plano, ou None se a área em uso (`workspaces`, o `get_workspaces`) não vai ser destruída. `tree` é o `get_tree`.
pub fn plan(commands: &str, workspaces: &Value, tree: &Value) -> Option<Plan> {
    // A última linha de cada saída vale
    let off = |output: &Value| {
        outputs(commands).filter(|(criteria, _)| named(output, criteria)).last().is_some_and(|(_, on)| !on)
    };
    let screens: Vec<&Value> = list(tree, "nodes").filter(|o| o["type"] == "output" && o["name"] != "__i3").collect();
    let used = workspaces.as_array()?.iter().find(|w| w["focused"] == true)?;
    let shown = screens
        .iter()
        .filter(|o| o["name"] == used["output"] && off(o))
        .flat_map(|o| list(o, "nodes"))
        .find(|w| w["name"] == used["name"])?;
    // Com uma janela que não é fixa ela sobrevive, só muda de tela
    if list(shown, "nodes").next().is_some() || !list(shown, "floating_nodes").all(|w| w["sticky"] == true) {
        return None;
    }
    let mut staying: Vec<(&Value, &Value)> = screens
        .iter()
        .filter(|o| !off(o))
        .filter_map(|&o| Some((o, list(o, "nodes").find(|w| w["name"] == o["current_workspace"])?)))
        .collect();
    // A usada por último primeiro (o `focus` da raiz)
    let recent = |o: &Value| list(tree, "focus").position(|id| *id == o["id"]).unwrap_or(usize::MAX);
    staying.sort_by_key(|(o, _)| recent(o));
    // Uma fixa em tela cheia vai por cima das outras na tela que fica: com o foco fora dela (numa área vazia), o Sway o
    // recusaria e cairia. Com o foco nela, nada a fazer
    if let Some(full) = fullscreen_in(shown, 1) {
        staying.first()?;
        let away = focus(last_focused(full))?;
        return find(full, &|n| n["focused"] == true).is_none().then_some(Plan { away, window: None, moved_to: None });
    }
    // Com uma tela cheia global, o Sway só deixa focar nela; senão, uma tela sem tela cheia de preferência
    let (output, visible) = staying.iter().find(|(_, w)| fullscreen_in(w, 1).is_none()).or(staying.first())?;
    // E o nó em que o foco vai ficar: o `away` vai junto com os comandos, sem momento de perguntar ao Sway
    let target = match screens.iter().find_map(|o| fullscreen_in(o, 2)).or_else(|| fullscreen_in(visible, 1)) {
        Some(full) => last_focused(full),
        None => last_focused(visible),
    };
    // Pelo id: um `focus output` pode escolher uma janela escondida
    let away = match target {
        window if window["type"] != "workspace" => focus(window)?,
        _ => format!("focus output {}", output["name"].as_str().filter(|name| safe_name(name))?),
    };
    // Bloqueada, ou com um menu no teclado, nenhum nó tem o foco: vale a última janela da área
    let had = find(tree, &|n| n["focused"] == true).map_or_else(|| Some(last_focused(shown)), |_| find(shown, &|n| n["focused"] == true));
    let window = had.filter(|n| n["type"] != "workspace").and_then(|n| n["id"].as_i64());
    Some(Plan { away, window, moved_to: target["id"].as_i64() })
}

impl Plan {
    /// Há uma janela a que voltar?
    pub fn returns(&self) -> bool {
        self.window.is_some()
    }

}

/// O comando que devolve o foco à fixa, com a árvore de depois dos comandos.
pub fn back(plan: &Plan, tree: &Value) -> Option<String> {
    // Só se o foco ainda está onde o deixamos: a troca de modo leva segundos, e a pessoa pode ter ido para outro lugar
    let id = plan.window.filter(|_| focused_node(tree) == plan.moved_to)?;
    let has = |node: &Value| find(node, &|n| n["id"] == id).is_some();
    let workspaces = || list(tree, "nodes").flat_map(|o| list(o, "nodes")).filter(|w| w["type"] == "workspace");
    let home = workspaces().find(|w| has(w))?;
    // O `focus` desfaz a tela cheia que esconde o alvo: aí o foco fica onde está
    let full = fullscreen_in(home, 1).or_else(|| workspaces().find_map(|w| fullscreen_in(w, 2)));
    full.is_none_or(has).then(|| format!("[con_id={id}] focus"))
}

fn focused_node(tree: &Value) -> Option<i64> {
    find(tree, &|n| n["focused"] == true)?["id"].as_i64()
}

/// (critério, ligada) de cada `output` que liga ou desliga
fn outputs(commands: &str) -> impl Iterator<Item = (&str, bool)> {
    commands.split(';').filter_map(|command| {
        let rest = command.trim().strip_prefix("output ")?;
        let (criteria, args) = match rest.strip_prefix('"') {
            Some(quoted) => quoted.split_once('"')?,
            None => rest.split_once(' ')?,
        };
        let mut words = args.split_whitespace();
        let mut on = None;
        while let Some(word) = words.next() {
            match word {
                "enable" => on = Some(true),
                "disable" => on = Some(false),
                // Estes levam um valor, que também pode ser "enable" ou "disable"
                "adaptive_sync" | "allow_tearing" | "hdr" | "power" | "dpms" => _ = words.next(),
                _ => {}
            }
        }
        Some((criteria, on?))
    })
}

fn named(output: &Value, criteria: &str) -> bool {
    // A identidade como o Sway a compara: "Fabricante Modelo Serial", com Unknown no que falta
    let field = |key: &str| output[key].as_str().filter(|s| !s.is_empty()).unwrap_or("Unknown");
    criteria == "*"
        || output["name"] == criteria
        || criteria == format!("{} {} {}", field("make"), field("model"), field("serial"))
}

/// A janela em tela cheia (no modo `mode` ou acima) dentro de `node`, sem contar ele: o Sway marca a própria área
fn fullscreen_in(node: &Value, mode: i64) -> Option<&Value> {
    list(node, "nodes")
        .chain(list(node, "floating_nodes"))
        .find_map(|child| {
            let full = child["type"] != "workspace" && child["fullscreen_mode"].as_i64().is_some_and(|m| m >= mode);
            if full { Some(child) } else { fullscreen_in(child, mode) }
        })
}

/// A janela que o foco teria num grupo (um contêiner não recebe o teclado)
fn last_focused(node: &Value) -> &Value {
    let next = node["focus"][0].as_i64().and_then(|id| {
        list(node, "nodes").chain(list(node, "floating_nodes")).find(|child| child["id"] == id)
    });
    next.map_or(node, last_focused)
}

fn focus(node: &Value) -> Option<String> {
    Some(format!("[con_id={}] focus", node["id"].as_i64()?))
}

fn list<'a>(node: &'a Value, key: &str) -> std::slice::Iter<'a, Value> {
    node[key].as_array().map(Vec::as_slice).unwrap_or_default().iter()
}

/// O primeiro nó da subárvore que passa
fn find<'a>(node: &'a Value, wanted: &dyn Fn(&Value) -> bool) -> Option<&'a Value> {
    if wanted(node) {
        return Some(node);
    }
    list(node, "nodes").chain(list(node, "floating_nodes")).find_map(|child| find(child, wanted))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const OFF: &str = "output HDMI-A-1 enable mode 1920x1080@60.000Hz pos 0 0; output DSI-1 disable";

    fn window(id: i64, focused: bool, fullscreen: i64) -> Value {
        json!({"id": id, "type": "con", "focused": focused, "fullscreen_mode": fullscreen, "nodes": [], "floating_nodes": []})
    }

    fn sticky(id: i64, focused: bool) -> Value {
        let mut w = window(id, focused, 0);
        w["sticky"] = json!(true);
        w
    }

    // O Sway marca a própria área com fullscreen_mode 1
    fn workspace(name: &str, tiled: Vec<Value>, floating: Vec<Value>) -> Value {
        let focus: Vec<Value> = tiled.iter().chain(&floating).map(|n| n["id"].clone()).collect();
        json!({"id": 90, "type": "workspace", "name": name, "fullscreen_mode": 1, "focus": focus, "nodes": tiled, "floating_nodes": floating})
    }

    fn output(name: &str, current: &str, workspaces: Vec<Value>) -> Value {
        json!({"type": "output", "name": name, "make": "Make", "model": name, "current_workspace": current, "nodes": workspaces})
    }

    fn tree(outputs: Vec<Value>) -> Value {
        let mut nodes = vec![output("__i3", "__i3_scratch", vec![workspace("__i3_scratch", vec![], vec![window(70, false, 1)])])];
        nodes.extend(outputs);
        json!({"type": "root", "nodes": nodes})
    }

    /// A tela que sai, com a área em uso só com uma fixa (o caso da queda)
    fn laptop() -> Value {
        output("DSI-1", "1", vec![workspace("1", vec![], vec![sticky(5, true)])])
    }

    fn monitor(windows: Vec<Value>) -> Value {
        output("HDMI-A-1", "11", vec![workspace("11", windows, vec![])])
    }

    fn used(name: &str, output: &str) -> Value {
        json!([{"name": "x", "output": "DP-9", "focused": false}, {"name": name, "output": output, "focused": true}])
    }

    fn away(commands: &str, workspaces: &Value, tree: &Value) -> Option<String> {
        plan(commands, workspaces, tree).map(|p| p.away)
    }

    #[test]
    fn only_a_command_that_turns_a_screen_off_asks_sway() {
        assert!(turns_off(OFF) && turns_off("output * disable") && turns_off("output \"Dell U 7\" scale 1 disable"));
        assert!(!turns_off("output DP-1 enable; output DP-1 adaptive_sync disable; workspace \"disable\""));
        assert!(!turns_off("output DP-1 allow_tearing no"));
    }

    #[test]
    fn the_focus_leaves_a_workspace_that_would_be_destroyed() {
        let here = used("1", "DSI-1");
        // para a janela visível da tela que fica, pelo id (um `focus output` pode escolher uma escondida)
        let t = tree(vec![laptop(), monitor(vec![window(7, false, 0)])]);
        assert_eq!(away(OFF, &here, &t).as_deref(), Some("[con_id=7] focus"));
        // sem janela nenhuma nela, à própria saída
        let t = tree(vec![laptop(), monitor(vec![])]);
        assert_eq!(away(OFF, &here, &t).as_deref(), Some("focus output HDMI-A-1"));
        // a área vazia também some
        let empty = output("DSI-1", "1", vec![workspace("1", vec![], vec![])]);
        let t = tree(vec![empty, monitor(vec![window(7, false, 1)])]);
        assert_eq!(away(OFF, &here, &t).as_deref(), Some("[con_id=7] focus"));
    }

    #[test]
    fn a_workspace_with_a_window_of_its_own_stays_focused() {
        // Ela só muda de tela: o foco não é mexido
        let here = used("1", "DSI-1");
        for shown in [workspace("1", vec![window(6, true, 0)], vec![]), workspace("1", vec![], vec![sticky(5, true), window(6, false, 0)])] {
            let t = tree(vec![output("DSI-1", "1", vec![shown]), monitor(vec![window(7, false, 1)])]);
            assert_eq!(away(OFF, &here, &t), None);
        }
    }

    #[test]
    fn a_full_screen_sticky_window_needs_nothing() {
        // O Sway não cai: ela segue em tela cheia e com o foco; mexer o levaria a uma janela escondida atrás dela
        let mut full = sticky(5, true);
        full["fullscreen_mode"] = json!(1);
        let t = tree(vec![output("DSI-1", "1", vec![workspace("1", vec![], vec![full])]), monitor(vec![window(7, false, 1)])]);
        assert_eq!(away(OFF, &used("1", "DSI-1"), &t), None);
    }

    #[test]
    fn a_full_screen_sticky_window_without_the_focus_gets_it() {
        // Acompanhou a pessoa para uma área vazia: ao sair, cairia por cima das outras e o Sway recusaria o foco
        let mut full = sticky(5, false);
        full["fullscreen_mode"] = json!(1);
        let mut empty = workspace("4", vec![], vec![full]);
        empty["focused"] = json!(true);
        let t = tree(vec![output("DSI-1", "4", vec![empty]), monitor(vec![window(7, false, 0)])]);
        let plan = plan(OFF, &used("4", "DSI-1"), &t).unwrap();
        assert_eq!((plan.away.as_str(), plan.returns()), ("[con_id=5] focus", false));
    }

    #[test]
    fn under_a_lock_the_last_window_of_the_workspace_comes_back() {
        // Bloqueada (ou com um menu no teclado), nenhum nó tem `focused`
        let shown = workspace("1", vec![], vec![sticky(5, false)]);
        let t = tree(vec![output("DSI-1", "1", vec![shown]), monitor(vec![window(7, false, 0)])]);
        assert!(plan(OFF, &used("1", "DSI-1"), &t).unwrap().returns());
    }

    #[test]
    fn the_screen_used_last_comes_first() {
        let third = output("DP-3", "21", vec![workspace("21", vec![window(31, false, 0)], vec![])]);
        let mut second = monitor(vec![window(7, false, 0)]);
        let mut third = third;
        (second["id"], third["id"]) = (json!(100), json!(200));
        let mut t = tree(vec![laptop(), second, third]);
        t["focus"] = json!([200, 100]);
        assert_eq!(away(OFF, &used("1", "DSI-1"), &t).as_deref(), Some("[con_id=31] focus"));
    }

    #[test]
    fn a_screen_without_full_screen_comes_first() {
        let third = output("DP-3", "21", vec![workspace("21", vec![], vec![])]);
        let t = tree(vec![laptop(), monitor(vec![window(7, false, 1)]), third]);
        assert_eq!(away(OFF, &used("1", "DSI-1"), &t).as_deref(), Some("focus output DP-3"));
    }

    #[test]
    fn a_full_screen_group_gives_the_focus_to_its_last_window() {
        let group = json!({"id": 8, "type": "con", "fullscreen_mode": 1, "focus": [12, 11],
                           "nodes": [window(11, false, 0), window(12, false, 0)], "floating_nodes": []});
        let t = tree(vec![laptop(), monitor(vec![group])]);
        assert_eq!(away(OFF, &used("1", "DSI-1"), &t).as_deref(), Some("[con_id=12] focus"));
    }

    #[test]
    fn a_global_full_screen_window_takes_the_focus_wherever_it_is() {
        let leaving = output("DSI-1", "1", vec![workspace("1", vec![], vec![sticky(5, true)]), workspace("2", vec![window(9, false, 2)], vec![])]);
        let t = tree(vec![leaving, monitor(vec![window(7, false, 0)])]);
        assert_eq!(away(OFF, &used("1", "DSI-1"), &t).as_deref(), Some("[con_id=9] focus"));
    }

    #[test]
    fn otherwise_the_focus_stays() {
        let t = tree(vec![laptop(), monitor(vec![])]);
        // a área em uso fica
        assert_eq!(away(OFF, &used("11", "HDMI-A-1"), &t), None);
        // nenhuma fica ligada, ou o Sway não disse a área
        assert_eq!(away("output * disable", &used("1", "DSI-1"), &t), None);
        assert_eq!(away(OFF, &json!([]), &t), None);
    }

    #[test]
    fn the_last_line_of_each_screen_wins() {
        let t = tree(vec![laptop(), monitor(vec![])]);
        let here = used("1", "DSI-1");
        // o 99-local.conf: aspas, identidade, tudo desligado e uma religada
        let moved = Some("focus output HDMI-A-1");
        assert_eq!(away("output * disable; output \"HDMI-A-1\" enable", &here, &t).as_deref(), moved);
        assert_eq!(away("output \"Make DSI-1 Unknown\" disable", &here, &t).as_deref(), moved);
        assert_eq!(away("output DSI-1 disable; output DSI-1 scale 2", &here, &t).as_deref(), moved);
        assert_eq!(away("output DSI-1 disable; output DSI-1 enable", &here, &t), None);
        assert_eq!(away("output DSI-1 adaptive_sync disable", &here, &t), None);
    }

    #[test]
    fn the_focus_goes_back_to_the_sticky_window_when_nothing_hides_it() {
        let t = tree(vec![laptop(), monitor(vec![])]);
        // o foco vai para a área vazia do monitor (id 90)
        let empty = plan(OFF, &used("1", "DSI-1"), &t).unwrap();
        let on_area = json!({"type": "root", "nodes": [output("HDMI-A-1", "11", vec![json!({"id": 90, "type": "workspace", "focused": true, "fullscreen_mode": 1, "nodes": [], "floating_nodes": [sticky(5, false)]})])]});
        assert_eq!(back(&empty, &on_area).as_deref(), Some("[con_id=5] focus"));
        let t = tree(vec![laptop(), monitor(vec![window(7, false, 0)])]);
        let plan = plan(OFF, &used("1", "DSI-1"), &t).unwrap();
        let moved = |behind: i64| tree(vec![output("HDMI-A-1", "11", vec![workspace("11", vec![window(7, true, behind)], vec![sticky(5, false)])])]);
        assert_eq!(back(&plan, &moved(0)).as_deref(), Some("[con_id=5] focus"));
        // atrás de uma tela cheia, o `focus` a desfaria
        assert_eq!(back(&plan, &moved(1)), None);
        // a pessoa foi para outra janela enquanto as telas trocavam: fica lá
        let elsewhere = tree(vec![monitor(vec![window(7, false, 0), window(8, true, 0), sticky(5, false)])]);
        assert_eq!(back(&plan, &elsewhere), None);
        // a janela fechou no meio
        assert_eq!(back(&plan, &tree(vec![monitor(vec![])])), None);
    }
}
