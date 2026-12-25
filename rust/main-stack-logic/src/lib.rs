//! A lógica do "principal e pilha": o que se decide a partir da árvore do Sway, sem falar com ele.

use std::collections::HashMap;

use serde_json::Value;

/// O `con_id` de uma janela no Sway.
pub type Window = i64;

/// Um contêiner lado a lado da árvore; sem filhos, é uma janela.
#[derive(Debug)]
pub struct Node {
    pub id: Window,
    pub layout: String,
    pub width: i64,
    pub focused: bool,
    /// O filho que teve o foco por último.
    pub last_focused: Option<Window>,
    pub children: Vec<Node>,
}

impl Node {
    fn read(value: &Value) -> Node {
        Node {
            id: value["id"].as_i64().unwrap_or_default(),
            layout: value["layout"].as_str().unwrap_or_default().to_string(),
            width: value["rect"]["width"].as_i64().unwrap_or_default(),
            focused: value["focused"].as_bool().unwrap_or(false),
            last_focused: value["focus"][0].as_i64(),
            children: list(value, "nodes").iter().map(Node::read).collect(),
        }
    }

    /// Embaixo de contêineres de um item só: na tela é o mesmo que o item.
    fn sole(&self) -> &Node {
        match self.children.as_slice() {
            [only] => only.sole(),
            _ => self,
        }
    }

    fn leaves(&self, found: &mut Vec<Window>) {
        for child in &self.children {
            if child.children.is_empty() {
                found.push(child.id);
            } else {
                child.leaves(found);
            }
        }
    }
}

/// Uma área de trabalho: as flutuantes ficam fora de `root`, mas contam para `fullscreen`.
#[derive(Debug)]
pub struct Workspace {
    pub name: String,
    /// O número do Sway; -1 numa área só com nome.
    pub num: i64,
    pub root: Node,
    pub fullscreen: bool,
    /// Se é a área que a sua saída mostra agora.
    pub visible: bool,
}

impl Workspace {
    /// As janelas lado a lado, na ordem da árvore.
    pub fn windows(&self) -> Vec<Window> {
        let mut found = Vec::new();
        self.root.leaves(&mut found);
        found
    }

    /// A principal à esquerda da pilha `stack`, se as duas ainda estão lá.
    fn main_beside(&self, stack: Window) -> Option<&Node> {
        match self.area().children.as_slice() {
            [main, beside] if beside.id == stack => Some(main),
            _ => None,
        }
    }

    /// Onde a arrumação lado a lado vive: a área, ou o contêiner splith que ocupa uma área em splitv.
    fn area(&self) -> &Node {
        match self.root.children.as_slice() {
            [only] if self.root.layout == "splitv" && only.layout == "splith" => only,
            _ => &self.root,
        }
    }

    /// A árvore já é a desejada: a principal à esquerda e o resto, na ordem, num contêiner à direita.
    pub fn arranged(&self, order: &[Window]) -> bool {
        order.len() < 2 || self.stack_container(order).is_some()
    }

    /// O contêiner da pilha, se a área está arrumada nesta ordem.
    pub fn stack_container(&self, order: &[Window]) -> Option<Window> {
        let area = self.area();
        let [main, stack] = area.children.as_slice() else { return None };
        let mut found = Vec::new();
        main.leaves(&mut found);
        if main.children.is_empty() {
            found.push(main.id);
        }
        let wanted = area.layout == "splith"
            && order.len() > 1
            && found == order[..1]
            && matches!(stack.layout.as_str(), "splitv" | "tabbed" | "stacked")
            && stack.children.iter().all(|w| w.children.is_empty())
            && stack.children.iter().map(|w| w.id).eq(order[1..].iter().copied());
        wanted.then_some(stack.id)
    }

    /// A janela que o foco deve ter depois de um lote, se ele está nesta área, e quantos níveis há dela até a área: a
    /// focada, ou a última de um contêiner (`focus parent`) ou da área focada, que o lote desfaz.
    fn focused_window(&self) -> Option<(Window, usize)> {
        fn find(node: &Node, depth: usize) -> Option<(&Node, usize)> {
            if node.focused {
                return Some((node, depth));
            }
            node.children.iter().find_map(|c| find(c, depth + 1))
        }
        let (mut node, mut depth) = find(&self.root, 0)?;
        while !node.children.is_empty() {
            node = node.children.iter().find(|c| Some(c.id) == node.last_focused).unwrap_or(&node.children[0]);
            depth += 1;
        }
        (depth > 0).then_some((node.id, depth))
    }

    /// A janela lado a lado usada por último; None se foi uma flutuante, ou numa área vazia.
    fn last_used(&self) -> Option<Window> {
        let mut node = &self.root;
        while !node.children.is_empty() {
            node = node.children.iter().find(|c| Some(c.id) == node.last_focused)?;
        }
        (node.id != self.root.id).then_some(node.id)
    }

    /// Se o contêiner `stack` está na área: o layout de abas dele, como o comando `layout` o escreve, ou nenhum.
    fn tabs(&self, stack: Window) -> Option<Option<&'static str>> {
        let found = self.area().children.iter().find(|c| c.id == stack)?;
        Some(match found.layout.as_str() {
            "tabbed" => Some("tabbed"),
            "stacked" => Some("stacking"),
            _ => None,
        })
    }

    /// A largura de uma janela ou contêiner da área.
    pub fn width(&self, id: Window) -> Option<i64> {
        fn find(node: &Node, id: Window) -> Option<i64> {
            node.children.iter().find_map(|c| if c.id == id { Some(c.width) } else { find(c, id) })
        }
        find(&self.root, id)
    }

    /// Um grupo em abas ou empilhado, de duas janelas ou mais, que não é a pilha: a área fica como está até o usuário
    /// desfazê-lo. A pilha é o contêiner de id `stack`, onde quer que o Sway o ponha e como quer que embrulhe as
    /// janelas dele; sem id conhecido, um contêiner só de janelas ao lado da principal: o que tem todas as da pilha
    /// de `order` (um lote acabou de criá-lo) ou, ao iniciar, o da forma arrumada.
    fn foreign_group(&self, stack: Option<Window>, order: &[Window]) -> bool {
        let area = self.area();
        let present = self.windows();
        let stacked: Vec<&Window> = order.iter().skip(1).filter(|w| present.contains(w)).collect();
        let ours = |node: &Node| {
            Some(node.id) == stack
                || node.children.iter().all(|w| w.children.is_empty())
                && area.children.iter().any(|c| c.id == node.id)
                && ((!stacked.is_empty() && stacked.iter().all(|w| node.children.iter().any(|c| c.id == **w)))
                    || (order.is_empty()
                        && area.layout == "splith"
                        && matches!(area.children.as_slice(), [main, beside]
                            if main.sole().children.is_empty() && beside.id == node.id)))
        };
        fn find(node: &Node, ours: &dyn Fn(&Node) -> bool) -> bool {
            let mut windows = Vec::new();
            node.leaves(&mut windows);
            let group = matches!(node.layout.as_str(), "tabbed" | "stacked") && windows.len() > 1;
            (group && !ours(node)) || node.children.iter().any(|c| find(c, ours))
        }
        find(&self.root, &ours)
    }

    /// Abas ou split feitos pelo usuário na principal ou na área toda: a área fica como está até desfazerem.
    /// `stack` é o contêiner da pilha conhecido da última arrumação (`None` ao iniciar). O Sway não muda o layout da
    /// área: embrulha o que há nela num contêiner novo, com o mesmo desenho de uma pilha que ficou sozinha.
    /// Uma área em `splitv` não pausa: é o que o Sway faz num monitor em pé ou num `move down` da principal.
    pub fn paused(&self, stack: Option<Window>) -> bool {
        if matches!(self.root.layout.as_str(), "tabbed" | "stacked") {
            return self.windows().len() > 1;
        }
        // Numa área em splitv, a arrumação lado a lado vive num contêiner splith que ocupa a área toda
        let area = match self.root.children.as_slice() {
            [only] if self.root.layout == "splitv" && only.layout == "splith" && Some(only.id) != stack => only,
            _ => &self.root,
        };
        match area.children.as_slice() {
            // Só as abas em volta de tudo são do usuário: um embrulho lado a lado se refaz
            [only] => {
                matches!(only.layout.as_str(), "tabbed" | "stacked") && Some(only.id) != stack && self.windows().len() > 1
            }
            // A pilha à esquerda não é um split da principal: é um arrasto, que `moved` resolve
            [main, ..] if area.layout == "splith" && Some(main.id) != stack => {
                let mut found = Vec::new();
                main.leaves(&mut found);
                found.len() > 1
            }
            _ => false,
        }
    }
}

fn list<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value[key].as_array().map_or(&[], Vec::as_slice)
}

fn any_fullscreen(value: &Value) -> bool {
    list(value, "nodes")
        .iter()
        .chain(list(value, "floating_nodes"))
        .any(|child| child["fullscreen_mode"].as_i64().unwrap_or(0) != 0 || any_fullscreen(child))
}

/// Se o evento (um JSON da inscrição no IPC) pode ter mudado a árvore. Um título que muda sem parar não
/// muda nada, e cada leitura custa um `get_tree`; `mark` é o próprio `rebuild`. Na dúvida, sim.
pub fn matters(event: &[u8]) -> bool {
    let Ok(event) = serde_json::from_slice::<Value>(event) else { return true };
    if let Some(command) = event["binding"]["command"].as_str() {
        // De uma tecla, só o que mexe nas janelas (`layout` e `split` não emitem outro evento)
        let words = command.split(|c: char| c.is_whitespace() || c == ';' || c == ',');
        return words.into_iter().any(|w| matches!(w, "move" | "swap" | "layout" | "split" | "splitv" | "splith"));
    }
    !matches!(event["change"].as_str(), Some("title" | "urgent" | "mark"))
}

/// Se o evento é uma tecla com `move left` (o evento `binding`). Um `move` por script não o emite.
pub fn moves_left(event: &[u8]) -> bool {
    let Ok(event) = serde_json::from_slice::<Value>(event) else { return false };
    let command = event["binding"]["command"].as_str().unwrap_or_default().replace("move container", "move");
    let words: Vec<&str> = command.split(|c: char| c.is_whitespace() || c == ';' || c == ',').collect();
    words.windows(2).any(|pair| pair == ["move", "left"])
}

/// Tentativas seguidas com as mesmas janelas antes de desistir, para não entrar em laço.
const TRIES: u32 = 3;

/// O que se lembra de uma área de trabalho entre uma leitura da árvore e a outra.
#[derive(Debug, Default)]
pub struct Area {
    order: Vec<Window>,
    stack: Option<Window>,
    /// `tabbed` ou `stacking`, se o usuário deixou a pilha assim.
    tabs: Option<&'static str>,
    /// A largura da principal e a da área onde foi vista: noutro monitor, vale a mesma parte.
    main_width: Option<(i64, i64)>,
    tries: u32,
    /// Se a área já foi lida com janelas.
    seen: bool,
}

impl Area {
    /// Com as mesmas janelas noutros lugares (`move`, arrasto, `swap`): a ordem que o gesto pediu, se pediu alguma;
    /// sem ela, a árvore volta ao que era. As formas são as que o Sway 1.10.1 deixa numa área arrumada. `left`: se a
    /// última tecla foi um `move left`.
    fn moved(&self, workspace: &Workspace, present: &[Window], left: bool) -> Option<Vec<Window>> {
        let (main, stacked) = self.order.split_first()?;
        let same = present.len() == self.order.len() && self.order.iter().all(|w| present.contains(w));
        if !same || stacked.is_empty() {
            return None;
        }
        let stack = self.stack?;
        let area = workspace.area();
        let windows: Vec<Window> = area
            .children
            .iter()
            .filter(|c| c.id != stack)
            .map(Node::sole)
            .filter(|c| c.children.is_empty())
            .map(|c| c.id)
            .collect();
        let Some(at) = area.children.iter().position(|c| c.id == stack) else {
            // A pilha de uma janela só se desfaz com o `move` dela: para a esquerda ou para a direita, a mesma
            // árvore. Arrastada para antes da principal, a ordem da árvore diz
            return match (stacked, windows.as_slice()) {
                ([lone], [a, b]) if area.layout == "splith" && a == lone && b == main => Some(vec![*lone, *main]),
                ([lone], [a, b]) if area.layout == "splith" && a == main && b == lone && left => {
                    Some(vec![*lone, *main])
                }
                _ => None,
            };
        };
        // Uma janela da pilha embrulhada (uma tecla de split): o id do embrulho não entra na ordem
        if area.children[at].children.iter().any(|c| !c.children.is_empty()) {
            return None;
        }
        let inside: Vec<Window> = area.children[at].children.iter().map(|c| c.id).collect();
        if windows.len() + 1 != area.children.len() || windows.len() + inside.len() != present.len() {
            return None;
        }
        match (at, windows.len(), windows.as_slice()) {
            // `move right` na principal, ou ela arrastada para depois da pilha (Sway 1.12, na divisa): troca com a
            // primeira da pilha
            (0, n, after) if n == 0 || after == [*main] => {
                let first = stacked[0];
                Some([first, *main].into_iter().chain(stacked[1..].iter().copied()).collect())
            }
            // A forma arrumada, com outra principal ou outra ordem na pilha
            (1, 1, [only]) => Some([*only].into_iter().chain(inside).collect()),
            // `move left` numa janela da pilha
            (2, 2, [a, b]) if a == main || b == main => {
                let new = if a == main { *b } else { *a };
                let rest = self.order.iter().copied().filter(|w| *w != new);
                Some([new].into_iter().chain(rest).collect())
            }
            _ => None,
        }
    }

    /// Os comandos que faltam para a área ficar arrumada, se ela pode ser mexida.
    pub fn step(&mut self, workspace: &Workspace, left: bool) -> Option<String> {
        // Esvaziada, a área não guarda nada: as próximas janelas começam do zero
        if workspace.windows().is_empty() {
            *self = Area::default();
            return None;
        }
        if !workspace.visible || workspace.fullscreen {
            return None;
        }
        // Na primeira leitura (a opção acabou de ser escolhida), splits de antes (o `spiral`) se refazem; abas não
        let first = !std::mem::replace(&mut self.seen, true);
        if workspace.foreign_group(self.stack, &self.order) || (!first && workspace.paused(self.stack)) {
            return None;
        }
        if let Some(main) = self.stack.and_then(|stack| workspace.main_beside(stack)) {
            self.main_width = Some((main.width, workspace.root.width));
        }
        // O layout da pilha se lê agora: o comando `layout` não emite evento
        if let Some(tabs) = self.stack.and_then(|stack| workspace.tabs(stack)) {
            self.tabs = tabs;
        }
        let present = workspace.windows();
        let order = self.moved(workspace, &present, left).unwrap_or_else(|| order(&self.order, &present));
        if order != self.order {
            self.order = order;
            self.tries = 0;
        }
        if workspace.arranged(&self.order) {
            // A sobra de uma pilha com uma janela, sem estado (reinício): adotada, para não pausar depois
            if let [only] = workspace.area().children.as_slice() {
                if self.order.len() == 1 && only.children.len() == 1 {
                    self.stack = Some(only.id);
                    self.tabs = workspace.tabs(only.id).flatten();
                }
            }
            // Com uma janela só, o contêiner da pilha pode continuar na área: não o esquecer
            if let Some(stack) = workspace.stack_container(&self.order) {
                self.stack = Some(stack);
                self.tabs = workspace.tabs(stack).flatten();
            }
            let main = self.stack.and_then(|stack| workspace.main_beside(stack));
            self.main_width = main.map(|m| (m.width, workspace.root.width)).or(self.main_width);
            self.tries = 0;
            return None;
        }
        if self.tries == TRIES {
            return None;
        }
        self.tries += 1;
        let focused = workspace.focused_window();
        let vertical = workspace.root.layout == "splitv";
        let now = workspace.root.width;
        let width = self.main_width.map(|(main, of)| if of > 0 && now > 0 { (main * now + of / 2) / of } else { main });
        // Sem o foco aqui, a usada por último não sai da área (ver `rebuild`)
        let kept = if focused.is_none() { workspace.last_used() } else { None };
        let commands =
            rebuild(&workspace.name, vertical, &self.order, focused.map(|(w, _)| w), kept, width.filter(|w| *w > 0));
        // Com o foco na própria área, tirar as janelas não o passa a nenhuma outra (nem a uma flutuante, que
        // perderia a marca de urgente) e a ordem do Alt+Tab fica
        let commands = match focused {
            Some((window, depth)) if !commands.is_empty() => {
                format!("[con_id={window}] focus; {}{commands}", "focus parent; ".repeat(depth))
            }
            _ => commands,
        };
        match (commands.is_empty(), self.tabs, self.order.get(1)) {
            (true, ..) => None,
            (false, Some(tabs), Some(first)) => Some(format!("{commands}; [con_id={first}] layout {tabs}")),
            _ => Some(commands),
        }
    }
}

/// O que se lembra de cada área, pelo id dela no Sway: o nome muda (`rename workspace`), o id não.
pub type Areas = HashMap<Window, Area>;

/// `auto_tiling_workspaces`, pelo número como no `autotiling -w`; sem lista, todas.
fn listed(workspace: &Workspace, only: &[i64]) -> bool {
    only.is_empty() || only.contains(&workspace.num)
}

/// Os comandos de cada área de trabalho da árvore.
pub fn step_all(areas: &mut Areas, tree: &Value, only: &[i64], left: bool) -> Vec<String> {
    let mut found = workspaces(tree);
    let mut commands = Vec::new();
    // Uma janela que fechou no meio do lote do `rebuild` pode deixar outra no workspace de passagem, que não se vê
    if let Some(at) = found.iter().position(|w| w.name == SCRATCH) {
        let scratch = found.remove(at);
        for window in scratch.windows() {
            let back = found
                .iter()
                .find(|w| areas.get(&w.root.id).is_some_and(|a| a.order.contains(&window)))
                .or_else(|| found.iter().find(|w| w.visible && w.focused_window().is_some()))
                .or_else(|| found.iter().find(|w| w.visible));
            if let Some(name) = back.and_then(|w| quoted(&w.name)) {
                commands.push(format!("[con_id={window}] move container to workspace {name}"));
            }
        }
    }
    areas.retain(|id, _| found.iter().any(|w| w.root.id == *id));
    // Até as presas voltarem, nada se arruma: a ordem lembrada de cada área fica como está
    if !commands.is_empty() {
        return commands;
    }
    commands.extend(
        found.iter().filter(|w| listed(w, only)).filter_map(|w| areas.entry(w.root.id).or_default().step(w, left)),
    );
    commands
}

/// Se vale reler a árvore de tempos em tempos (soltar um arrasto muitas vezes não emite evento): há o que arrastar
/// quando uma área arrumada à vista tem duas janelas ou mais, ou quando duas saídas mostram janelas e uma delas é
/// arrumada. Fora disso, ou com a tela desligada, em tela cheia ou com a área pausada, o componente não acorda. Arrastos testados no Sway 1.10.1, 1.11 e 1.12.
pub fn armed(tree: &Value, only: &[i64], areas: &Areas) -> bool {
    let shown: Vec<(bool, usize)> = workspaces(tree)
        .iter()
        .filter(|w| {
            let (stack, order) = areas.get(&w.root.id).map_or((None, [].as_slice()), |a| (a.stack, a.order.as_slice()));
            w.visible && !w.fullscreen && !w.paused(stack) && !w.foreign_group(stack, order)
        })
        .map(|w| (listed(w, only), w.windows().len()))
        .filter(|(_, windows)| *windows > 0)
        .collect();
    shown.iter().any(|(listed, windows)| *listed && *windows > 1) || (shown.len() > 1 && shown.iter().any(|(l, _)| *l))
}

/// Área e marca de passagem, só durante o lote de `rebuild`.
const SCRATCH: &str = "__main_stack";

/// O nome de uma área num comando. O Sway não desfaz escapes: com os dois tipos de aspas, ou acabando em barra
/// invertida (que levaria a aspa que fecha), não há como escrevê-lo, e a área não é mexida.
fn quoted(name: &str) -> Option<String> {
    let quote = ['"', '\''].into_iter().find(|q| !name.contains(*q))?;
    // U+FFFD: o nome não era UTF-8, e o comando iria para uma área nova
    (!name.ends_with('\\') && !name.contains('\u{fffd}')).then(|| format!("{quote}{name}{quote}"))
}

/// Remonta a área num só lote (o Sway desenha uma vez): tira as janelas e as devolve na ordem. Testado com árvores
/// sorteadas no Sway 1.10.1. Só serve para uma área visível: uma escondida some ao esvaziar e voltaria noutra saída.
/// `kept` fica na área o lote todo: um que a esvazia, sem o foco nela, faz o Sway pôr o foco na própria área, e ir
/// para aquele monitor depois não leva a janela nenhuma.
pub fn rebuild(name: &str, vertical: bool, order: &[Window], focused: Option<Window>, kept: Option<Window>, main_width: Option<i64>) -> String {
    let [main, first, rest @ ..] = order else { return String::new() };
    let Some(name) = quoted(name) else { return String::new() };
    let to = |window: &Window, target: &str| format!("[con_id={window}] move container to workspace {target}");
    let kept = kept.filter(|w| order.contains(w));
    let mut commands: Vec<String> = order.iter().filter(|w| kept != Some(**w)).map(|w| to(w, SCRATCH)).collect();
    // A mantida tem de estar solta na área: o que a embrulhava sobrou só com ela, e as que voltam cairiam dentro
    if let Some(window) = kept {
        commands.extend(std::iter::repeat_n(format!("[con_id={window}] split none"), 2));
    }
    // Cada uma entra logo depois da mantida: sendo ela outra da pilha, a principal volta por último para ficar antes
    let back = if kept.is_some_and(|w| w != *main && w != *first) { [first, main] } else { [main, first] };
    commands.extend(back.into_iter().filter(|w| kept != Some(**w)).map(|w| to(w, &name)));
    if kept == Some(*first) {
        commands.push(format!("[con_id={main}] swap container with con_id {first}"));
    }
    if vertical {
        commands.push(format!("[con_id={main}] layout splith"));
    }
    commands.push(format!("[con_id={first}] splitv"));
    let mut previous = first;
    for window in rest {
        commands.push(format!("[con_id={previous}] mark --add {SCRATCH}"));
        commands.push(format!("[con_id={window}] move container to mark {SCRATCH}"));
        commands.push(format!("[con_id={previous}] unmark {SCRATCH}"));
        previous = window;
    }
    commands.extend(main_width.map(|px| format!("[con_id={main}] resize set width {px} px")));
    commands.extend(focused.map(|w| format!("[con_id={w}] focus")));
    commands.join("; ")
}

/// As áreas de trabalho da árvore (`get_tree`), sem o scratchpad.
pub fn workspaces(tree: &Value) -> Vec<Workspace> {
    list(tree, "nodes")
        .iter()
        .flat_map(|output| list(output, "nodes").iter().map(move |w| (output, w)))
        .filter(|(_, w)| w["type"] == "workspace" && w["name"] != "__i3_scratch")
        .map(|(output, w)| Workspace {
            name: w["name"].as_str().unwrap_or_default().to_string(),
            num: w["num"].as_i64().unwrap_or(-1),
            root: Node::read(w),
            fullscreen: any_fullscreen(w),
            // Uma tela desligada (power = false) não mostra nada
            visible: output["current_workspace"] == w["name"] && output["power"] != false,
        })
        .collect()
}

/// A ordem de uma área de trabalho: a primeira é a principal, o resto é a pilha, de cima para baixo. `previous` é
/// a ordem conhecida (vazia ao iniciar) e `present` as janelas lado a lado que a árvore tem agora, na ordem dela.
pub fn order(previous: &[Window], present: &[Window]) -> Vec<Window> {
    if previous.is_empty() {
        return present.to_vec();
    }
    let new = present.iter().rev().filter(|w| !previous.contains(w));
    new.chain(previous.iter().filter(|w| present.contains(w))).copied().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn at_start_the_order_is_the_trees() {
        assert_eq!(order(&[], &[1, 2, 3]), [1, 2, 3]);
    }

    #[test]
    fn a_new_window_becomes_the_main_one() {
        assert_eq!(order(&[1, 2], &[1, 2, 3]), [3, 1, 2]);
        // Onde o Sway a pôs na árvore não importa
        assert_eq!(order(&[1, 2], &[3, 1, 2]), [3, 1, 2]);
    }

    #[test]
    fn closing_the_main_one_promotes_the_first_of_the_stack() {
        assert_eq!(order(&[1, 2, 3], &[2, 3]), [2, 3]);
        assert_eq!(order(&[1, 2, 3], &[1, 3]), [1, 3]);
    }

    #[test]
    fn a_change_of_place_in_the_tree_keeps_the_order() {
        assert_eq!(order(&[1, 2, 3], &[3, 2, 1]), [1, 2, 3]);
    }

    #[test]
    fn several_windows_at_once_the_last_of_the_tree_is_the_main_one() {
        assert_eq!(order(&[1], &[1, 2, 3]), [3, 2, 1]);
    }

    // O desenho aceito pelo usuário: quem sai da ordem (flutuar, outra área, scratchpad) e volta é janela nova
    #[test]
    fn a_window_that_left_and_came_back_is_the_main_one() {
        let without = order(&[1, 2, 3], &[1, 3]);
        assert_eq!(order(&without, &[1, 2, 3]), [2, 1, 3]);
    }
}

#[cfg(test)]
mod tree_tests {
    use super::*;
    use serde_json::{json, Value};

    fn leaf(id: i64) -> Value {
        json!({"id": id, "type": "con", "layout": "none", "nodes": [], "floating_nodes": [], "fullscreen_mode": 0})
    }

    fn con(layout: &str, nodes: Vec<Value>) -> Value {
        json!({"id": 1000 + nodes.len(), "type": "con", "layout": layout, "nodes": nodes, "fullscreen_mode": 0})
    }

    // O `fullscreen_mode` de uma área de trabalho é 1 mesmo sem janela em tela cheia
    fn workspace(name: &str, layout: &str, nodes: Vec<Value>, floating: Vec<Value>) -> Value {
        let id = 500 + name.bytes().map(u64::from).sum::<u64>();
        json!({"id": id, "type": "workspace", "name": name, "layout": layout, "nodes": nodes,
               "floating_nodes": floating, "fullscreen_mode": 1})
    }

    fn tree(workspaces: Vec<Value>) -> Value {
        let scratch = workspace("__i3_scratch", "splith", vec![], vec![leaf(90)]);
        json!({"type": "root", "nodes": [
            {"type": "output", "name": "__i3", "nodes": [scratch]},
            {"type": "output", "name": "HEADLESS-1", "current_workspace": workspaces.first().map(|w| w["name"].clone()),
             "nodes": workspaces},
        ]})
    }

    #[test]
    fn reads_the_tiled_windows_of_each_workspace_in_tree_order() {
        let found = workspaces(&tree(vec![
            workspace("1", "splith", vec![leaf(1), con("splitv", vec![leaf(2), leaf(3)])], vec![leaf(9)]),
            workspace("2: web", "splith", vec![], vec![]),
        ]));
        let summary: Vec<(&str, Vec<Window>, bool)> =
            found.iter().map(|w| (w.name.as_str(), w.windows(), w.fullscreen)).collect();
        assert_eq!(summary, [("1", vec![1, 2, 3], false), ("2: web", vec![], false)]);
    }

    #[test]
    fn sees_a_fullscreen_window_tiled_or_floating() {
        let mut full = leaf(2);
        full["fullscreen_mode"] = json!(1);
        let found = workspaces(&tree(vec![
            workspace("1", "splith", vec![leaf(1), con("splitv", vec![full.clone()])], vec![]),
            workspace("2", "splith", vec![leaf(3)], vec![full]),
        ]));
        assert!(found.iter().all(|w| w.fullscreen));
    }

    fn paused_knowing(stack: Option<Window>, layout: &str, nodes: Vec<Value>) -> bool {
        workspaces(&tree(vec![workspace("1", layout, nodes, vec![])]))[0].paused(stack)
    }

    fn paused_with(layout: &str, nodes: Vec<Value>) -> bool {
        paused_knowing(None, layout, nodes)
    }

    #[test]
    fn tabs_or_a_split_in_the_main_area_pause_the_workspace() {
        for layout in ["splith", "splitv", "tabbed", "stacked"] {
            let main = con(layout, vec![leaf(1), leaf(2)]);
            assert!(paused_with("splith", vec![main, con("splitv", vec![leaf(3)])]), "{layout}");
        }
    }

    #[test]
    fn tabs_over_the_whole_area_pause_the_workspace() {
        assert!(paused_with("tabbed", vec![leaf(1), leaf(2)]));
        assert!(paused_with("stacked", vec![leaf(1), leaf(2)]));
        // Uma janela só em abas não tem o que arrumar nem o que pausar
        assert!(!paused_with("tabbed", vec![leaf(1)]));
    }

    #[test]
    fn what_the_component_arranges_does_not_pause() {
        // A pilha em abas é mantida
        assert!(!paused_with("splith", vec![leaf(1), con("tabbed", vec![leaf(2), leaf(3)])]));
        // Fechada a principal (ou movida para dentro da pilha), sobra só a pilha que já se conhecia (id 1002)
        for layout in ["splitv", "tabbed", "stacked"] {
            assert!(!paused_knowing(Some(1002), "splith", vec![con(layout, vec![leaf(2), leaf(3)])]), "{layout}");
        }
        // Um split com uma janela só na principal
        assert!(!paused_with("splith", vec![con("splitv", vec![leaf(1)]), leaf(2)]));
        // `move down` na principal: a área vira splitv e é arrumada de novo
        assert!(!paused_with("splitv", vec![con("splith", vec![leaf(2), leaf(3)]), leaf(1)]));
    }


    // `layout tabbed` numa área lado a lado não muda o layout dela: o Sway embrulha as janelas num contêiner novo.
    // Um embrulho lado a lado não é nada que se desfaça (a volta das abas, o spiral de antes): a área é refeita
    #[test]
    fn only_tabs_around_the_whole_area_pause_the_workspace() {
        for (layout, pauses) in [("tabbed", true), ("stacked", true), ("splith", false), ("splitv", false)] {
            let all = vec![con(layout, vec![leaf(5), leaf(6)])];
            assert_eq!(paused_knowing(Some(77), "splith", all.clone()), pauses, "{layout}");
            assert_eq!(paused_with("splith", all), pauses, "{layout}");
        }
    }

    // `layout splith` numa área em splitv (monitor em pé, `move down`) não muda a área: embrulha num splith
    #[test]
    fn looks_through_the_splith_container_of_a_splitv_workspace() {
        let flat = con("splith", vec![leaf(1), leaf(2), leaf(3), leaf(4)]);
        assert!(!paused_with("splitv", vec![flat]));
        let arranged = con("splith", vec![leaf(1), con("splitv", vec![leaf(2), leaf(3)])]);
        assert!(!paused_with("splitv", vec![arranged]));
        let tabs = con("tabbed", vec![leaf(1), leaf(2)]);
        let with_tabs = con("splith", vec![tabs.clone(), con("splitv", vec![leaf(3)])]);
        assert!(paused_with("splitv", vec![with_tabs]));
        assert!(paused_with("splitv", vec![con("splith", vec![tabs])]));
    }


    fn arranged(layout: &str, nodes: Vec<Value>, order: &[Window]) -> bool {
        workspaces(&tree(vec![workspace("1", layout, nodes, vec![])]))[0].arranged(order)
    }

    #[test]
    fn knows_when_the_tree_already_is_the_wanted_one() {
        for layout in ["splitv", "tabbed", "stacked"] {
            let nodes = vec![leaf(3), con(layout, vec![leaf(1), leaf(2)])];
            assert!(arranged("splith", nodes.clone(), &[3, 1, 2]), "{layout}");
            assert!(arranged("splitv", vec![con("splith", nodes.clone())], &[3, 1, 2]), "{layout}");
            assert!(!arranged("splith", nodes, &[3, 2, 1]), "{layout}");
        }
        assert!(arranged("splith", vec![con("splitv", vec![leaf(1)]), con("splitv", vec![leaf(2)])], &[1, 2]));
        assert!(arranged("splitv", vec![leaf(1)], &[1]));
        assert!(arranged("splith", vec![], &[]));
    }

    #[test]
    fn any_other_shape_is_not_arranged() {
        assert!(!arranged("splith", vec![leaf(1), leaf(2), leaf(3)], &[1, 2, 3]));
        assert!(!arranged("splith", vec![leaf(1), leaf(2)], &[1, 2]));
        assert!(!arranged("splitv", vec![leaf(1), con("splitv", vec![leaf(2)])], &[1, 2]));
        let split_in_stack = con("splitv", vec![con("splith", vec![leaf(2)]), leaf(3)]);
        assert!(!arranged("splith", vec![leaf(1), split_in_stack], &[1, 2, 3]));
        assert!(!arranged("splith", vec![leaf(1), con("splith", vec![leaf(2), leaf(3)])], &[1, 2, 3]));
    }

    #[test]
    fn rebuilds_the_area_in_one_batch() {
        assert_eq!(
            rebuild("2: web", false, &[3, 1, 2], Some(1), None, None),
            "[con_id=3] move container to workspace __main_stack; \
             [con_id=1] move container to workspace __main_stack; \
             [con_id=2] move container to workspace __main_stack; \
             [con_id=3] move container to workspace \"2: web\"; \
             [con_id=1] move container to workspace \"2: web\"; \
             [con_id=1] splitv; \
             [con_id=1] mark --add __main_stack; [con_id=2] move container to mark __main_stack; [con_id=1] unmark __main_stack; \
             [con_id=1] focus"
        );
    }

    // Sem o foco nesta área, tirar todas as janelas faria o Sway pôr o foco na própria área: a usada por último não sai
    #[test]
    fn the_last_used_window_stays_in_a_workspace_without_the_focus() {
        let out = |ids: &[i64]| ids.iter().map(|w| format!("[con_id={w}] move container to workspace __main_stack; ")).collect::<String>();
        let back = |ids: &[i64]| ids.iter().map(|w| format!("[con_id={w}] move container to workspace \"1\"; ")).collect::<String>();
        let flat = |w: i64| format!("[con_id={w}] split none; [con_id={w}] split none; ");
        let stacked = "[con_id=1] mark --add __main_stack; [con_id=2] move container to mark __main_stack; [con_id=1] unmark __main_stack";
        // A principal é a mantida
        assert_eq!(rebuild("1", false, &[3, 1, 2], None, Some(3), None), format!("{}{}{}[con_id=1] splitv; {stacked}", out(&[1, 2]), flat(3), back(&[1])));
        // A primeira da pilha: a principal volta depois dela, e as duas trocam de lugar
        assert_eq!(
            rebuild("1", false, &[3, 1, 2], None, Some(1), None),
            format!("{}{}{}[con_id=3] swap container with con_id 1; [con_id=1] splitv; {stacked}", out(&[3, 2]), flat(1), back(&[3]))
        );
        // Outra da pilha: solta, vai para o lugar dela na vez dela
        assert_eq!(rebuild("1", false, &[3, 1, 2], None, Some(2), None), format!("{}{}{}[con_id=1] splitv; {stacked}", out(&[3, 1]), flat(2), back(&[1, 3])));
    }

    // Uma área em splitv continua em splitv vazia: as duas primeiras são embrulhadas num splith
    #[test]
    fn a_splitv_workspace_is_wrapped() {
        assert_eq!(
            rebuild("1", true, &[3, 1], None, None, None),
            "[con_id=3] move container to workspace __main_stack; \
             [con_id=1] move container to workspace __main_stack; \
             [con_id=3] move container to workspace \"1\"; \
             [con_id=1] move container to workspace \"1\"; \
             [con_id=3] layout splith; \
             [con_id=1] splitv"
        );
    }

    // O Sway não desfaz escapes: o nome vai cru, entre as aspas que ele não tem
    #[test]
    fn the_workspace_name_is_quoted_without_escapes() {
        for (name, quoted) in [("a\"b", "'a\"b'"), ("it's", "\"it's\""), ("a\\b; c, d", "\"a\\b; c, d\"")] {
            let wanted = format!("[con_id=3] move container to workspace {quoted};");
            assert!(rebuild(name, false, &[3, 1], None, None, None).contains(&wanted), "{name}");
        }
        assert_eq!(rebuild("a\"'b", false, &[3, 1], None, None, None), "");
        // Acabando em barra invertida, a aspa que fecha seria escapada
        assert_eq!(rebuild("a\\", false, &[3, 1], None, None, None), "");
        // Um nome que não era UTF-8 chega trocado: o `move` criaria outra área
        assert_eq!(rebuild("caf\u{fffd}", false, &[3, 1], None, None, None), "");
    }

    #[test]
    fn tells_the_stack_container_and_the_main_width() {
        let mut main = leaf(3);
        main["rect"] = json!({"x": 0, "y": 0, "width": 800, "height": 700});
        let nodes = vec![main, con("splitv", vec![leaf(1), leaf(2)])];
        let found = &workspaces(&tree(vec![workspace("1", "splith", nodes, vec![])]))[0];
        assert_eq!(found.stack_container(&[3, 1, 2]), Some(1002));
        assert_eq!(found.stack_container(&[1, 3, 2]), None);
        assert_eq!(found.width(3), Some(800));
        assert_eq!(found.width(9), None);
    }

    #[test]
    fn rebuilding_keeps_the_width_of_the_main_area() {
        assert!(rebuild("1", false, &[3, 1], Some(3), None, Some(800))
            .ends_with("[con_id=1] splitv; [con_id=3] resize set width 800 px; [con_id=3] focus"));
    }


    fn wide(mut node: Value, width: i64) -> Value {
        node["rect"] = json!({"x": 0, "y": 0, "width": width, "height": 700});
        node
    }

    fn stack(nodes: Vec<Value>) -> Value {
        json!({"id": 800, "type": "con", "layout": "splitv", "nodes": nodes, "fullscreen_mode": 0})
    }

    fn step(area: &mut Area, nodes: Vec<Value>) -> Option<String> {
        area.step(&workspaces(&tree(vec![workspace("1", "splith", nodes, vec![])]))[0], false)
    }

    #[test]
    fn rebuilds_until_arranged_and_then_stays_quiet() {
        let mut area = Area::default();
        assert_eq!(step(&mut area, vec![leaf(1), leaf(2)]), Some(rebuild("1", false, &[1, 2], None, None, None)));
        assert_eq!(step(&mut area, vec![leaf(1), stack(vec![leaf(2)])]), None);
    }

    #[test]
    fn a_new_window_takes_the_main_area_with_the_width_the_user_gave_it() {
        let mut area = Area::default();
        assert_eq!(step(&mut area, vec![wide(leaf(1), 900), stack(vec![leaf(2)])]), None);
        let mut new = leaf(3);
        new["focused"] = json!(true);
        // O foco estava na pilha: a janela nova nasce lá, e a largura atual da principal é a que vale
        let commands = step(&mut area, vec![wide(leaf(1), 700), stack(vec![leaf(2), new])]);
        let waiting = "[con_id=3] focus; focus parent; focus parent; ";
        assert_eq!(commands, Some(format!("{waiting}{}", rebuild("1", false, &[3, 1, 2], Some(3), None, Some(700)))));
        // O foco estava na principal: a janela nova nasce ao lado dela e vale a última largura vista
        let mut area = Area::default();
        step(&mut area, vec![wide(leaf(1), 900), stack(vec![leaf(2)])]);
        let commands = step(&mut area, vec![wide(leaf(1), 400), leaf(3), stack(vec![leaf(2)])]);
        assert_eq!(commands, Some(rebuild("1", false, &[3, 1, 2], None, None, Some(900))));
    }

    #[test]
    fn the_stack_left_alone_by_a_closed_main_does_not_pause_later() {
        let mut area = Area::default();
        step(&mut area, vec![leaf(1), stack(vec![leaf(2)])]);
        assert_eq!(step(&mut area, vec![stack(vec![leaf(2)])]), None);
        assert!(step(&mut area, vec![stack(vec![leaf(2), leaf(3)])]).is_some());
    }

    #[test]
    fn leaves_alone_what_is_hidden_fullscreen_or_paused() {
        let mut area = Area::default();
        let mut full = leaf(2);
        full["fullscreen_mode"] = json!(1);
        assert_eq!(step(&mut area, vec![leaf(1), full]), None);
        assert_eq!(step(&mut area, vec![con("tabbed", vec![leaf(1), leaf(2)])]), None);
        let hidden = tree(vec![
            workspace("1", "splith", vec![], vec![]),
            workspace("2", "splith", vec![leaf(1), leaf(2)], vec![]),
        ]);
        assert_eq!(area.step(&workspaces(&hidden)[1], false), None);
    }

    #[test]
    fn gives_up_after_three_tries_until_the_windows_change() {
        let mut area = Area::default();
        for _ in 0..3 {
            assert!(step(&mut area, vec![leaf(1), leaf(2)]).is_some());
        }
        assert_eq!(step(&mut area, vec![leaf(1), leaf(2)]), None);
        assert!(step(&mut area, vec![leaf(1), leaf(2), leaf(3)]).is_some());
    }


    #[test]
    fn a_tabbed_or_stacked_stack_stays_so_after_a_rebuild() {
        for layout in ["tabbed", "stacked"] {
            let mut area = Area::default();
            assert_eq!(step(&mut area, vec![leaf(1), con(layout, vec![leaf(2)])]), None);
            let commands = step(&mut area, vec![leaf(1), con(layout, vec![leaf(2), leaf(3)])]).unwrap();
            let wanted = if layout == "stacked" { "stacking" } else { layout };
            assert!(commands.contains(&format!("[con_id=1] layout {wanted}")), "{commands}");
        }
    }


    // `layout tabbed` não emite evento: as abas só se veem na leitura que a janela nova provoca
    #[test]
    fn tabs_first_seen_with_the_new_window_are_kept() {
        let mut area = Area::default();
        assert_eq!(step(&mut area, vec![leaf(1), stack(vec![leaf(2)])]), None);
        let tabbed = json!({"id": 800, "type": "con", "layout": "tabbed", "nodes": [leaf(2), leaf(3)], "fullscreen_mode": 0});
        assert!(step(&mut area, vec![leaf(1), tabbed]).unwrap().contains("layout tabbed"));
    }

    #[test]
    fn an_emptied_workspace_forgets_the_tabbed_stack() {
        let mut area = Area::default();
        assert_eq!(step(&mut area, vec![leaf(1), con("tabbed", vec![leaf(2)])]), None);
        assert_eq!(step(&mut area, vec![]), None);
        assert_eq!(step(&mut area, vec![leaf(3), leaf(4)]), Some(rebuild("1", false, &[3, 4], None, None, None)));
    }

    // Um título que muda sem parar (spinner no terminal) não muda a árvore
    #[test]
    fn knows_the_move_left_key() {
        let binding = |command: &str| format!(r#"{{ "change": "run", "binding": {{ "command": "{command}" }} }}"#);
        for command in ["move left", "move container left", "move left 20px", "focus up; move left"] {
            assert!(moves_left(binding(command).as_bytes()), "{command}");
        }
        for command in ["move right", "focus left", "move container to workspace left", "exec remove-left"] {
            assert!(!moves_left(binding(command).as_bytes()), "{command}");
        }
        assert!(!moves_left(br#"{ "change": "move" }"#));
    }

    #[test]
    fn title_urgency_and_mark_events_are_noise() {
        for change in ["title", "urgent", "mark"] {
            assert!(!matters(format!(r#"{{ "change": "{change}", "container": {{}} }}"#).as_bytes()), "{change}");
        }
        // Uma tecla só interessa se move algo: volume e brilho não custam um `get_tree`
        let key = |command: &str| format!(r#"{{ "change": "run", "binding": {{ "command": "{command}" }} }}"#);
        assert!(!matters(key("exec swayosd-client --output-volume raise").as_bytes()));
        assert!(!matters(key("focus left").as_bytes()));
        for command in ["move left", "swap container with mark x", "layout toggle split", "splitv"] {
            assert!(matters(key(command).as_bytes()), "{command}");
        }
        for change in ["new", "close", "move", "focus", "floating", "fullscreen_mode", "init", "empty"] {
            assert!(matters(format!(r#"{{ "change": "{change}" }}"#).as_bytes()), "{change}");
        }
        // Um título com UTF-8 inválido: na dúvida, ler a árvore
        assert!(matters(b"{ \"change\": \"new\", \"name\": \"\xff\" }"));
    }

    // O Sway destrói uma área escondida ao esvaziar; recriada com o mesmo nome, é outra
    #[test]
    fn a_workspace_that_disappeared_is_forgotten() {
        let mut areas = HashMap::new();
        let tabbed = workspace("2", "splith", vec![leaf(1), con("tabbed", vec![leaf(2)])], vec![]);
        assert_eq!(step_all(&mut areas, &tree(vec![tabbed]), &[], false), Vec::<String>::new());
        step_all(&mut areas, &tree(vec![workspace("1", "splith", vec![], vec![])]), &[], false);
        let again = workspace("2", "splith", vec![leaf(3), leaf(4)], vec![]);
        assert_eq!(step_all(&mut areas, &tree(vec![again]), &[], false), [rebuild("2", false, &[3, 4], None, None, None)]);
    }

    // `auto_tiling_workspaces`: como no `autotiling -w`, pelo número; uma área só com nome tem -1
    #[test]
    fn only_the_listed_workspaces_are_arranged() {
        let numbered = |name: &str, num: i64| {
            let mut w = workspace(name, "splith", vec![leaf(1), leaf(2)], vec![]);
            w["num"] = json!(num);
            tree(vec![w])
        };
        let count = |tree: &Value, only: &[i64]| step_all(&mut HashMap::new(), tree, only, false).len();
        assert_eq!(count(&numbered("3: web", 3), &[1, 3]), 1);
        assert_eq!(count(&numbered("2", 2), &[1, 3]), 0);
        assert_eq!(count(&numbered("web", -1), &[1, 3]), 0);
        assert_eq!(count(&numbered("web", -1), &[]), 1);
    }

    // Uma área já arrumada com `windows`, a primeira na principal
    fn settled(windows: &[i64]) -> Area {
        let mut area = Area::default();
        let others = windows[1..].iter().map(|w| leaf(*w)).collect();
        assert_eq!(step(&mut area, vec![leaf(windows[0]), stack(others)]), None);
        area
    }

    fn leaves(windows: &[i64]) -> Vec<Value> {
        windows.iter().map(|w| leaf(*w)).collect()
    }

    fn rebuilt(order: &[i64]) -> Option<String> {
        Some(rebuild("1", false, order, None, None, None))
    }

    // As formas são as que o Sway 1.10.1 deixa depois de cada `move` numa área arrumada
    #[test]
    fn move_left_from_the_stack_takes_the_main_area() {
        for nodes in [vec![leaf(1), leaf(3), stack(leaves(&[2, 4]))], vec![leaf(3), leaf(1), stack(leaves(&[2, 4]))]] {
            assert_eq!(step(&mut settled(&[1, 2, 3, 4]), nodes), rebuilt(&[3, 1, 2, 4]));
        }
    }

    #[test]
    fn move_right_from_the_main_area_swaps_with_the_first_of_the_stack() {
        let moved = vec![stack(leaves(&[2, 1, 3]))];
        assert_eq!(step(&mut settled(&[1, 2, 3]), moved), rebuilt(&[2, 1, 3]));
        assert_eq!(step(&mut settled(&[1, 2]), vec![stack(leaves(&[1, 2]))]), rebuilt(&[2, 1]));
    }

    // Subir e descer na pilha, e também o `swap` e o arrasto que mantêm a forma: a árvore já é a nova ordem
    #[test]
    fn a_new_place_that_keeps_the_shape_is_kept() {
        for (nodes, order) in [
            (vec![leaf(1), stack(leaves(&[3, 2]))], [1, 3, 2]),
            (vec![leaf(2), stack(leaves(&[1, 3]))], [2, 1, 3]),
        ] {
            let mut area = settled(&[1, 2, 3]);
            assert_eq!(step(&mut area, nodes), None);
            let next = vec![leaf(order[0]), leaf(4), stack(leaves(&order[1..]))];
            assert_eq!(step(&mut area, next), rebuilt(&[4, order[0], order[1], order[2]]));
        }
    }

    // Sway 1.12: arrastar a principal para a divisa solta-a à direita da pilha, que fica onde seria a principal. É o
    // `move right` dela, e não um split que o usuário fez na principal
    #[test]
    fn the_main_window_dragged_past_the_stack_swaps_with_its_first() {
        let dragged = vec![stack(leaves(&[2, 3])), leaf(1)];
        assert_eq!(step(&mut settled(&[1, 2, 3]), dragged), rebuilt(&[2, 1, 3]));
        assert_eq!(step(&mut settled(&[1, 2]), vec![stack(leaves(&[2])), leaf(1)]), rebuilt(&[2, 1]));
        // Outra janela à direita da pilha: volta ao que era
        let other = vec![stack(leaves(&[1, 3])), leaf(2)];
        assert_eq!(step(&mut settled(&[1, 2, 3]), other), rebuilt(&[1, 2, 3]));
    }

    // `split`/`layout toggle split` numa janela da pilha a embrulha: o id do embrulho não é o de uma janela
    #[test]
    fn a_split_key_on_a_stack_window_is_undone_without_changing_the_order() {
        let wrapped = vec![leaf(1), stack(vec![con("splith", vec![leaf(2)]), leaf(3)])];
        assert_eq!(step(&mut settled(&[1, 2, 3]), wrapped), rebuilt(&[1, 2, 3]));
    }

    // Sem estado (reinício, área renomeada), a sobra da pilha numa caixa de abas é adotada como pilha
    #[test]
    fn a_leftover_stack_container_with_one_window_is_adopted() {
        let tabbed = |nodes: Vec<Value>| json!({"id": 801, "type": "con", "layout": "tabbed", "nodes": nodes, "fullscreen_mode": 0});
        let mut area = Area::default();
        assert_eq!(step(&mut area, vec![tabbed(vec![leaf(2)])]), None);
        assert!(step(&mut area, vec![tabbed(vec![leaf(2), leaf(3)])]).unwrap().contains("layout tabbed"));
    }

    // O `rename workspace` (o swaydesk-workspaces troca os nomes entre as áreas) não leva a ordem de uma para a outra
    #[test]
    fn the_order_follows_the_workspace_when_it_is_renamed() {
        let arranged = |id: i64, name: &str, main: i64, other: i64| {
            let mut w = workspace(name, "splith", vec![leaf(main), stack(vec![leaf(other)])], vec![]);
            w["id"] = json!(id);
            w
        };
        // Cada uma à vista na sua saída
        let two = |a: Value, b: Value| {
            let output = |w: Value| json!({"type": "output", "name": w["name"], "current_workspace": w["name"], "nodes": [w]});
            json!({"type": "root", "nodes": [output(a), output(b)]})
        };
        let mut areas = HashMap::new();
        assert!(step_all(&mut areas, &two(arranged(501, "1", 1, 2), arranged(502, "2", 3, 4)), &[], false).is_empty());
        let swapped = two(arranged(501, "2", 1, 2), arranged(502, "1", 3, 4));
        assert!(step_all(&mut areas, &swapped, &[], false).is_empty());
    }

    // `split` na principal a embrulha; o primeiro mover para cima na pilha continua valendo
    #[test]
    fn a_one_window_split_on_the_main_window_keeps_the_moves() {
        let nodes = vec![con("splitv", vec![leaf(1)]), stack(leaves(&[3, 2]))];
        assert_eq!(step(&mut settled(&[1, 2, 3]), nodes), None);
    }

    // Uma janela que fechou no meio do lote pode deixar outra no workspace de passagem, que não se vê: ela volta
    #[test]
    fn a_window_left_in_the_scratch_workspace_comes_back() {
        let t = tree(vec![
            workspace("1", "splith", vec![leaf(1)], vec![]),
            workspace("__main_stack", "splith", vec![leaf(7), leaf(8)], vec![]),
        ]);
        let commands = step_all(&mut Areas::new(), &t, &[], false);
        assert_eq!(commands, [
            "[con_id=7] move container to workspace \"1\"",
            "[con_id=8] move container to workspace \"1\"",
        ]);
    }

    // Noutro monitor a área tem outra largura: a principal fica com a mesma parte dela
    #[test]
    fn the_main_width_follows_the_area_width() {
        let wide = |mut node: Value, width: i64| {
            node["rect"] = json!({"x": 0, "y": 0, "width": width, "height": 700});
            node
        };
        let step_on = |area: &mut Area, width: i64, nodes: Vec<Value>| {
            area.step(&workspaces(&tree(vec![wide(workspace("1", "splith", nodes, vec![]), width)]))[0], false)
        };
        let mut area = Area::default();
        assert_eq!(step_on(&mut area, 1000, vec![wide(leaf(1), 400), stack(vec![leaf(2)])]), None);
        let commands = step_on(&mut area, 2000, vec![leaf(1), leaf(2), leaf(3)]);
        assert_eq!(commands, Some(rebuild("1", false, &[3, 1, 2], None, None, Some(800))));
    }

    // Um lote que não foi até o fim deixa janelas no workspace de passagem: até voltarem, a ordem lembrada não muda
    #[test]
    fn the_order_survives_windows_stuck_in_the_scratch_workspace() {
        let arranged = vec![leaf(1), stack(leaves(&[2, 3]))];
        let mut areas = Areas::new();
        let at = |nodes: Vec<Value>, scratch: Vec<Value>| {
            tree(vec![workspace("1", "splith", nodes, vec![]), workspace("__main_stack", "splith", scratch, vec![])])
        };
        assert!(step_all(&mut areas, &at(arranged.clone(), vec![]), &[], false).is_empty());
        let stuck = step_all(&mut areas, &at(leaves(&[1]), leaves(&[2, 3])), &[], false);
        assert_eq!(stuck.len(), 2, "{stuck:?}");
        assert!(step_all(&mut areas, &at(arranged, vec![]), &[], false).is_empty());
    }

    // O Sway nem sempre avisa o foco: um `focus` numa área onde ele não está o levaria para outro monitor
    #[test]
    fn a_rebuild_only_focuses_where_the_focus_already_is() {
        let run = |nodes: Vec<Value>| step_all(&mut Areas::new(), &tree(vec![workspace("1", "splith", nodes, vec![])]), &[], false);
        assert!(!run(leaves(&[1, 2, 3]))[0].ends_with(" focus"), "{:?}", run(leaves(&[1, 2, 3])));
        let mut two = leaf(2);
        two["focused"] = json!(true);
        let commands = run(vec![leaf(1), two, leaf(3)]).remove(0);
        assert_eq!(commands.matches("[con_id=2] focus").count(), 2, "{commands}");
        assert_eq!(commands.matches("] focus").count(), 2, "{commands}");
        assert!(commands.ends_with("[con_id=2] focus"), "{commands}");
    }

    // `focus parent`: o contêiner focado some no lote, e o foco fica na janela que ele tinha por última
    #[test]
    fn a_focused_container_leaves_the_focus_on_its_window() {
        let mut both = con("splitv", vec![leaf(2), leaf(3)]);
        both["focused"] = json!(true);
        both["focus"] = json!([3, 2]);
        let t = tree(vec![workspace("1", "splith", vec![leaf(1), both, leaf(4)], vec![])]);
        let commands = step_all(&mut Areas::new(), &t, &[], false).remove(0);
        assert!(commands.ends_with("[con_id=3] focus"), "{commands}");
    }

    // Vindo do `spiral`, a área está cheia de splits: na primeira leitura eles se refazem; abas, não
    #[test]
    fn splits_found_on_the_first_read_are_rearranged() {
        let spiral = vec![con("splitv", vec![leaf(1), leaf(4)]), con("splitv", vec![leaf(2), leaf(3)])];
        assert!(step(&mut Area::default(), spiral.clone()).is_some());
        let tabs = vec![con("tabbed", vec![leaf(1), leaf(4)]), con("splitv", vec![leaf(2), leaf(3)])];
        assert_eq!(step(&mut Area::default(), tabs), None);
        assert_eq!(step(&mut settled(&[1, 2, 3, 4]), spiral), None);
    }

    // Com o foco na área (tantos `focus parent` quantos os níveis), tirar as janelas não passa o foco a nenhuma
    // outra, nem a uma flutuante, que perderia a marca de urgente
    #[test]
    fn the_focus_waits_on_the_workspace_while_the_windows_move() {
        let mut two = leaf(2);
        two["focused"] = json!(true);
        let nodes = vec![leaf(1), stack(vec![two, leaf(3)]), leaf(4)];
        let commands = step_all(&mut Areas::new(), &tree(vec![workspace("1", "splith", nodes, vec![])]), &[], false).remove(0);
        let start = "[con_id=2] focus; focus parent; focus parent; [con_id=";
        assert!(commands.starts_with(start) && commands.ends_with("[con_id=2] focus"), "{commands}");
    }

    // O grupo em abas do usuário, em qualquer lugar da área, fica: na primeira leitura e nas outras
    #[test]
    fn a_tabbed_group_that_is_not_the_stack_leaves_the_workspace_alone() {
        for layout in ["tabbed", "stacked"] {
            let group = || json!({"id": 900, "type": "con", "layout": layout, "nodes": [leaf(3), leaf(4)], "fullscreen_mode": 0});
            for nodes in [vec![leaf(1), con("splitv", vec![leaf(2), group()])], vec![leaf(1), leaf(2), group()]] {
                let mut area = Area::default();
                assert_eq!(step(&mut area, nodes.clone()), None, "{layout}");
                assert_eq!(step(&mut area, nodes.clone()), None, "{layout}");
                assert_eq!(step(&mut settled(&[1, 2, 3, 4]), nodes), None, "{layout}");
            }
        }
    }

    // A nossa pilha em abas continua nossa onde quer que o Sway a ponha e como quer que embrulhe as janelas dela
    #[test]
    fn our_tabbed_stack_stays_ours_after_ordinary_keys() {
        let group = |layout: &str, nodes: Vec<Value>| json!({"id": 800, "type": "con", "layout": layout, "nodes": nodes, "fullscreen_mode": 0});
        for layout in ["tabbed", "stacked"] {
            let whole = group(layout, leaves(&[3, 2, 1]));
            let without_2 = group(layout, leaves(&[3, 1]));
            let cases = [
                ("move up numa aba", "splitv", vec![leaf(2), con("splith", vec![leaf(4), without_2.clone()])]),
                ("move down na principal", "splitv", vec![con("splith", vec![whole.clone()]), leaf(4)]),
                ("split numa aba", "splith", vec![leaf(4), group(layout, vec![leaf(3), con("splith", vec![leaf(2)]), leaf(1)])]),
                ("embrulho na área toda", "splith", vec![con("splith", vec![leaf(4), whole.clone()])]),
            ];
            for (name, workspace_layout, nodes) in cases {
                let mut area = Area::default();
                assert_eq!(step(&mut area, vec![leaf(4), whole.clone()]), None);
                let t = tree(vec![workspace("1", workspace_layout, nodes, vec![])]);
                let commands = area.step(&workspaces(&t)[0], false).unwrap_or_else(|| panic!("{layout}: {name}"));
                let kept = if layout == "stacked" { "layout stacking" } else { "layout tabbed" };
                assert!(commands.contains(kept), "{layout}: {name}: {commands}");
            }
        }
    }

    #[test]
    fn any_other_move_goes_back() {
        // `move right` numa janela da pilha
        assert_eq!(step(&mut settled(&[1, 2, 3, 4]), vec![leaf(1), stack(leaves(&[3, 4])), leaf(2)]), rebuilt(&[1, 2, 3, 4]));
        // `move up` e `move down` na principal
        let mut area = settled(&[1, 2, 3]);
        let flat = tree(vec![workspace("1", "splitv", leaves(&[1, 3, 2]), vec![])]);
        let commands = area.step(&workspaces(&flat)[0], false);
        assert_eq!(commands, Some(rebuild("1", true, &[1, 2, 3], None, None, None)));
    }

    // Com uma janela só na pilha, `move left` e `move right` nela deixam a mesma árvore: vale a tecla
    #[test]
    fn the_lone_stack_window_takes_the_main_area_only_with_move_left() {
        assert_eq!(step(&mut settled(&[1, 2]), leaves(&[1, 2])), rebuilt(&[1, 2]));
        let flat = tree(vec![workspace("1", "splith", leaves(&[1, 2]), vec![])]);
        assert_eq!(settled(&[1, 2]).step(&workspaces(&flat)[0], true), rebuilt(&[2, 1]));
        // Arrastada para a esquerda da principal, a árvore já diz
        assert_eq!(step(&mut settled(&[1, 2]), leaves(&[2, 1])), rebuilt(&[2, 1]));
    }

    // Só há o que arrastar com 2+ janelas numa área arrumada, ou janelas em duas saídas
    #[test]
    fn rereading_is_armed_only_when_a_drag_could_change_something() {
        let shown = |name: &str, num: i64, windows: &[i64]| {
            let mut w = workspace(name, "splith", leaves(windows), vec![]);
            w["num"] = json!(num);
            w
        };
        let outputs = |workspaces: Vec<Value>| {
            let nodes: Vec<Value> = workspaces
                .into_iter()
                .map(|w| json!({"type": "output", "current_workspace": w["name"].clone(), "nodes": [w]}))
                .collect();
            json!({"type": "root", "nodes": nodes})
        };
        assert!(!armed(&outputs(vec![shown("1", 1, &[1])]), &[], &Areas::new()));
        assert!(armed(&outputs(vec![shown("1", 1, &[1, 2])]), &[], &Areas::new()));
        assert!(armed(&outputs(vec![shown("1", 1, &[1]), shown("2", 2, &[2])]), &[], &Areas::new()));
        assert!(!armed(&outputs(vec![shown("1", 1, &[1]), shown("2", 2, &[])]), &[], &Areas::new()));
        // Nenhuma das áreas à vista está na lista
        assert!(!armed(&outputs(vec![shown("2", 2, &[1, 2]), shown("3", 3, &[3])]), &[1], &Areas::new()));
        assert!(armed(&outputs(vec![shown("1", 1, &[1]), shown("3", 3, &[3])]), &[1], &Areas::new()));
        // Escondida não se arrasta
        let hidden = tree(vec![shown("1", 1, &[]), shown("2", 2, &[1, 2])]);
        assert!(!armed(&hidden, &[], &Areas::new()));
    }

    // Cada releitura custa: nada a fazer com a área pausada, em tela cheia, ou com a tela desligada
    #[test]
    fn rereading_stops_when_nothing_could_be_arranged() {
        let one = |nodes: Vec<Value>, power: bool| {
            let w = workspace("1", "splith", nodes, vec![]);
            json!({"type": "root", "nodes": [{"type": "output", "power": power, "current_workspace": "1", "nodes": [w]}]})
        };
        let armed_on = |t: Value| armed(&t, &[], &Areas::new());
        assert!(armed_on(one(leaves(&[1, 2]), true)));
        assert!(!armed_on(one(leaves(&[1, 2]), false)));
        assert!(!armed_on(one(vec![con("tabbed", leaves(&[1, 2]))], true)));
        let mut full = leaf(2);
        full["fullscreen_mode"] = json!(1);
        assert!(!armed_on(one(vec![leaf(1), full], true)));
    }
}
