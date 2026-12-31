//! Os layouts das janelas: os nomes no Sway, o que está em uso e as formas dos desenhos (o swaydesk_ui::layouts os desenha,
//! no indicador da tela).
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    Beside,
    Above,
    Stacked,
    Tabs,
}

impl Layout {
    pub const ALL: [Layout; 4] = [Layout::Beside, Layout::Above, Layout::Stacked, Layout::Tabs];

    /// O nome na árvore do Sway e no comando `layout`.
    pub fn from_sway(name: &str) -> Option<Layout> {
        match name {
            "splith" => Some(Layout::Beside),
            "splitv" => Some(Layout::Above),
            "stacked" | "stacking" => Some(Layout::Stacked),
            "tabbed" => Some(Layout::Tabs),
            _ => None,
        }
    }
}

/// O layout que o comando `layout` muda, e onde.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InUse {
    pub layout: Layout,
    pub output: String,
    /// Uma janela do lugar, e quantos níveis acima dela ele está: o arranjo automático refaz um grupo com outro número, e
    /// só as janelas continuam as mesmas. Numa área de trabalho, a própria área.
    from: (i64, usize),
    workspace: i64,
}

impl InUse {
    /// Se é na mesma área de trabalho: a janela que foi para outra está num layout que ninguém mudou agora.
    pub fn same_workspace(&self, other: &InUse) -> bool {
        self.workspace == other.workspace
    }
}

/// O layout em volta da janela (ou do grupo) em foco, na árvore do Sway (`get_tree`): o que o comando `layout` mudou. Com
/// a área vazia, o da área. `None` numa janela solta, que não tem um, ou sem nada em foco. Com um menu ou outra camada no
/// teclado, nenhum nó tem o foco: vale a ponta das listas "focus", para onde ele volta.
pub fn in_use(tree: &Value) -> Option<InUse> {
    read(&path(tree, &|node| node["focused"].as_bool() == Some(true)).unwrap_or_else(|| last_focused(tree)))
}

/// O de agora no mesmo lugar, com ou sem o foco. `None` se a janela fechou.
pub fn again(tree: &Value, before: &InUse) -> Option<InUse> {
    let (id, up) = before.from;
    let path = path(tree, &|node| node["id"].as_i64() == Some(id))?;
    // Um grupo que se desfez: no lugar dele ficou a janela, logo abaixo da área
    let top = path.iter().position(|node| is_workspace(node)).map_or(1, |workspace| workspace + 2).min(path.len());
    read(&path[..path.len().saturating_sub(up).max(top)])
}

fn is_workspace(node: &Value) -> bool {
    node["type"].as_str() == Some("workspace")
}

fn children<'a>(node: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    node[key].as_array().into_iter().flatten()
}

/// Da raiz até o nó, os dois incluídos.
fn path<'a>(node: &'a Value, wanted: &dyn Fn(&Value) -> bool) -> Option<Vec<&'a Value>> {
    if wanted(node) {
        return Some(vec![node]);
    }
    let mut below = children(node, "nodes").chain(children(node, "floating_nodes")).find_map(|child| path(child, wanted))?;
    below.insert(0, node);
    Some(below)
}

/// Da raiz até a ponta das listas "focus".
fn last_focused(tree: &Value) -> Vec<&Value> {
    let mut path = vec![tree];
    let mut node = tree;
    while let Some(first) = node["focus"].as_array().and_then(|list| list.first()) {
        let Some(next) = children(node, "nodes").chain(children(node, "floating_nodes")).find(|child| child["id"] == *first) else { break };
        path.push(next);
        node = next;
    }
    path
}

/// O layout em volta do último do caminho; numa área de trabalho, o dela.
fn read(path: &[&Value]) -> Option<InUse> {
    let (node, above) = path.split_last()?;
    let around = if is_workspace(node) { node } else { above.last()? };
    // Uma janela solta não tem nada em volta
    if children(around, "floating_nodes").any(|child| std::ptr::eq(child, *node)) {
        return None;
    }
    let (mut window, mut up) = (*node, 0);
    while let Some(first) = children(window, "nodes").next().filter(|_| !is_workspace(node)) {
        (window, up) = (first, up + 1);
    }
    let output = path.iter().find(|n| n["type"].as_str() == Some("output"));
    let workspace = path.iter().find(|n| is_workspace(n));
    Some(InUse {
        layout: Layout::from_sway(around["layout"].as_str()?)?,
        output: output.and_then(|o| o["name"].as_str()).unwrap_or_default().to_string(),
        from: (window["id"].as_i64().unwrap_or_default(), up),
        workspace: workspace.and_then(|w| w["id"].as_i64()).unwrap_or_default(),
    })
}

/// Um pedaço do desenho: x, y, largura e altura.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    pub at: (f64, f64, f64, f64),
    /// A janela em uso, ou o título dela.
    pub in_use: bool,
}

/// A altura de uma barra de título.
const TITLE: f64 = 0.17;

pub fn pieces(layout: Layout) -> Vec<Piece> {
    let plain = |at, in_use| Piece { at, in_use };
    match layout {
        Layout::Beside => vec![plain((0.0, 0.0, 0.5, 1.0), true), plain((0.5, 0.0, 0.5, 1.0), false)],
        Layout::Above => vec![plain((0.0, 0.0, 1.0, 0.5), true), plain((0.0, 0.5, 1.0, 0.5), false)],
        // Os títulos um embaixo do outro, e a janela em uso aberta
        Layout::Stacked => vec![
            plain((0.0, 0.0, 1.0, TITLE), false),
            plain((0.0, TITLE, 1.0, TITLE), false),
            plain((0.0, 2.0 * TITLE, 1.0, TITLE), true),
            plain((0.0, 3.0 * TITLE, 1.0, 1.0 - 3.0 * TITLE), false),
        ],
        // Os títulos numa fileira
        Layout::Tabs => vec![
            plain((0.0, 0.0, 1.0 / 3.0, TITLE), true),
            plain((1.0 / 3.0, 0.0, 1.0 / 3.0, TITLE), false),
            plain((2.0 / 3.0, 0.0, 1.0 / 3.0, TITLE), false),
            plain((0.0, TITLE, 1.0, 1.0 - TITLE), false),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn node(kind: &str, layout: &str, focused: bool, nodes: Vec<Value>) -> Value {
        let mut node = json!({"type": kind, "name": "DP-1", "layout": layout, "focused": focused, "nodes": nodes, "floating_nodes": []});
        // Só uma janela tem um processo
        if kind != "output" && kind != "workspace" && node["nodes"].as_array().unwrap().is_empty() {
            node["pid"] = json!(7);
        }
        node
    }

    fn on(workspace: Value) -> Value {
        json!({"type": "root", "layout": "splith", "focused": false, "floating_nodes": [], "nodes": [node("output", "output", false, vec![workspace])]})
    }

    #[test]
    fn the_layout_in_use_is_the_one_around_the_focused_window() {
        let got = |workspace| in_use(&on(workspace)).map(|found| { assert_eq!(found.output, "DP-1"); found.layout });
        let window = |focused| node("con", "none", focused, vec![]);
        assert_eq!(got(node("workspace", "tabbed", false, vec![window(true)])), Some(Layout::Tabs));
        // Numa divisão, o dela, e não o da área
        let split = node("con", "splitv", false, vec![window(false), window(true)]);
        assert_eq!(got(node("workspace", "splith", false, vec![window(false), split])), Some(Layout::Above));
        // Com o foco na divisão inteira (focus parent), o comando muda o que está em volta dela
        let split = node("con", "stacked", true, vec![window(false), window(false)]);
        assert_eq!(got(node("workspace", "tabbed", false, vec![split.clone()])), Some(Layout::Tabs));
        // Um grupo solto, em foco: o Sway recusa o comando
        let mut area = node("workspace", "splith", false, vec![]);
        area["floating_nodes"] = json!([split]);
        assert_eq!(got(area), None);
        // A área vazia, em foco
        assert_eq!(got(node("workspace", "splitv", true, vec![])), Some(Layout::Above));
        // Uma janela solta não tem layout; nem há o que dizer sem nada em foco
        let mut area = node("workspace", "splith", false, vec![window(false)]);
        assert_eq!(got(area.clone()), None);
        area["floating_nodes"] = json!([node("floating_con", "none", true, vec![])]);
        assert_eq!(got(area), None);
        assert_eq!(in_use(&Value::Null), None);
    }

    /// Com um menu aberto, nenhum nó tem o foco: valem as listas "focus".
    #[test]
    fn with_a_menu_open_the_layout_is_the_one_of_the_last_focused_window() {
        let listed = |mut node: Value, id: i64, focus: &[i64]| {
            (node["id"], node["focus"]) = (json!(id), json!(focus));
            node
        };
        let tabs = |focus| listed(node("con", "tabbed", false, vec![window(1, false), window(2, false)]), 10, focus);
        let tree = |area: Value| {
            let output = listed(node("output", "output", false, vec![area]), 30, &[20]);
            json!({"id": 1000, "type": "root", "layout": "splith", "focused": false, "focus": [30], "nodes": [output], "floating_nodes": []})
        };
        let area = |focus| listed(node("workspace", "splith", false, vec![tabs(&[2, 1]), window(3, false)]), 20, focus);
        assert_eq!(in_use(&tree(area(&[10, 3]))).map(|found| (found.layout, found.output)), Some((Layout::Tabs, "DP-1".into())));
        assert_eq!(in_use(&tree(area(&[3, 10]))).map(|found| found.layout), Some(Layout::Beside));
        let empty = listed(node("workspace", "splitv", false, vec![]), 20, &[]);
        assert_eq!(in_use(&tree(empty)).map(|found| found.layout), Some(Layout::Above));
        let mut floating = listed(node("workspace", "splith", false, vec![]), 20, &[4]);
        floating["floating_nodes"] = json!([window(4, false)]);
        assert_eq!(in_use(&tree(floating)), None);
    }

    #[test]
    fn a_window_that_went_to_another_workspace_is_not_in_the_same_place() {
        let area = |id: i64, layout, nodes| {
            let mut area = node("workspace", layout, false, nodes);
            area["id"] = json!(id);
            area
        };
        let tree = |first: Value, second: Value| {
            json!({"type": "root", "layout": "splith", "focused": false, "floating_nodes": [], "nodes": [node("output", "output", false, vec![first, second])]})
        };
        let found = in_use(&tree(area(20, "tabbed", vec![window(1, true)]), area(21, "splitv", vec![window(2, false)]))).unwrap();
        let moved = again(&tree(area(20, "tabbed", vec![]), area(21, "splitv", vec![window(2, false), window(1, true)])), &found).unwrap();
        assert!(!found.same_workspace(&moved));
        let changed = again(&tree(area(20, "splith", vec![window(1, true)]), area(21, "splitv", vec![])), &found).unwrap();
        assert!(found.same_workspace(&changed));
        assert_eq!(changed.layout, Layout::Beside);
    }

    fn window(id: i64, focused: bool) -> Value {
        let mut window = node("con", "none", focused, vec![]);
        window["id"] = json!(id);
        window
    }

    #[test]
    fn the_layout_around_a_window_is_found_after_the_focus_moves() {
        let tree = |first| {
            let tabs = node("con", "tabbed", false, vec![window(1, first)]);
            on(node("workspace", "splith", false, vec![tabs, window(2, !first)]))
        };
        let found = in_use(&tree(true)).unwrap();
        assert_eq!(found.layout, Layout::Tabs);
        assert_eq!(in_use(&tree(false)).unwrap().layout, Layout::Beside);
        assert_eq!(again(&tree(false), &found).unwrap(), found);
        // Fechada: nada, e não o layout da que ficou com o foco
        assert_eq!(again(&on(node("workspace", "splith", false, vec![window(2, true)])), &found), None);
    }

    #[test]
    fn the_layout_around_a_group_is_found_after_it_is_rebuilt() {
        let tree = |workspace, id, on_group: bool, stack| {
            let mut group = node("con", stack, on_group, vec![window(2, !on_group), window(3, false)]);
            group["id"] = json!(id);
            on(node("workspace", workspace, false, vec![window(1, false), group]))
        };
        let found = in_use(&tree("splitv", 10, true, "splitv")).unwrap();
        assert_eq!(found.layout, Layout::Above);
        // O grupo novo tem outro número, e o foco ficou numa janela dele: vale o layout em volta do grupo
        assert_eq!(again(&tree("splith", 11, false, "splitv"), &found).unwrap().layout, Layout::Beside);
        // Sem o grupo, a janela tomou o lugar dele
        let alone = on(node("workspace", "tabbed", false, vec![window(1, false), window(2, true)]));
        assert_eq!(again(&alone, &found).unwrap().layout, Layout::Tabs);
    }

    #[test]
    fn every_drawing_fills_its_frame_and_shows_one_window_in_use() {
        for shape in Layout::ALL {
            let found = pieces(shape);
            let area: f64 = found.iter().map(|p| p.at.2 * p.at.3).sum();
            assert!((area - 1.0).abs() < 1e-9, "{shape:?}: {area}");
            assert!(found.iter().all(|p| p.at.0 + p.at.2 <= 1.0 + 1e-9 && p.at.1 + p.at.3 <= 1.0 + 1e-9), "{shape:?}");
            assert_eq!(found.iter().filter(|p| p.in_use).count(), 1, "{shape:?}");
        }
    }
}
