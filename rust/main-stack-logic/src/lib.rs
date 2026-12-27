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
    /// O modo da tela cheia: 0, nenhum; 1, na área; 2, em todos os monitores.
    pub fullscreen: i64,
    /// O filho que teve o foco por último.
    pub last_focused: Option<Window>,
    /// Os filhos, do último a ter o foco ao primeiro.
    pub focus: Vec<Window>,
    pub children: Vec<Node>,
}

impl Node {
    fn read(value: &Value) -> Node {
        Node {
            id: value["id"].as_i64().unwrap_or_default(),
            layout: value["layout"].as_str().unwrap_or_default().to_string(),
            width: value["rect"]["width"].as_i64().unwrap_or_default(),
            focused: value["focused"].as_bool().unwrap_or(false),
            fullscreen: value["fullscreen_mode"].as_i64().unwrap_or(0),
            last_focused: value["focus"][0].as_i64(),
            focus: list(value, "focus").iter().filter_map(Value::as_i64).collect(),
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

    fn find(&self, id: Window) -> Option<&Node> {
        self.children.iter().find_map(|c| if c.id == id { Some(c) } else { c.find(id) })
    }

    /// O contêiner dentro deste que tem todas estas janelas como filhas, a não ser que as ponha lado a lado.
    fn holding(&self, windows: &[Window]) -> Option<Window> {
        self.children.iter().find_map(|c| {
            let all = c.layout != "splith" && !windows.is_empty() && windows.iter().all(|w| c.children.iter().any(|child| child.id == *w));
            if all { Some(c.id) } else { c.holding(windows) }
        })
    }

    /// Se é a janela `id`, ou a tem dentro.
    fn has(&self, id: Window) -> bool {
        self.id == id || self.find(id).is_some()
    }

    /// Se o foco é dele, ou de algo dentro dele.
    fn has_focus(&self) -> bool {
        self.focused || self.children.iter().any(Node::has_focus)
    }

    /// A janela com o foco, se é ele ou está nele.
    fn focused_window(&self) -> Option<Window> {
        if self.focused && self.children.is_empty() {
            return Some(self.id);
        }
        self.children.iter().find_map(Node::focused_window)
    }

    /// O contêiner dentro dele que está em tela cheia, com outros ou com janelas dentro.
    fn whole(&self) -> Option<&Node> {
        let groups = || self.children.iter().filter(|c| !c.children.is_empty());
        groups().find(|c| c.fullscreen != 0).or_else(|| groups().find_map(Node::whole))
    }

    /// Se algo dentro dele tem largura negativa.
    fn lost_width(&self) -> bool {
        self.children.iter().any(|c| c.width < 0 || c.lost_width())
    }

    /// Se tem duas janelas ou mais.
    fn several(&self) -> bool {
        let mut found = Vec::new();
        self.leaves(&mut found);
        found.len() > 1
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

/// Onde o foco está numa área: a janela que o tem, ou que o terá depois de um lote.
struct Focused {
    window: Window,
    /// Quantos níveis há dela até a área.
    depth: usize,
    /// Se o foco é da própria janela, e não de um contêiner em volta dela.
    itself: bool,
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
    /// As flutuantes desta área.
    pub floating: Vec<Node>,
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
    fn focused_window(&self) -> Option<Focused> {
        fn find(node: &Node, depth: usize) -> Option<(&Node, usize)> {
            if node.focused {
                return Some((node, depth));
            }
            node.children.iter().find_map(|c| find(c, depth + 1))
        }
        let (mut node, mut depth) = find(&self.root, 0)?;
        let itself = node.children.is_empty();
        while !node.children.is_empty() {
            node = node.children.iter().find(|c| Some(c.id) == node.last_focused).unwrap_or(&node.children[0]);
            depth += 1;
        }
        (depth > 0).then_some(Focused { window: node.id, depth, itself })
    }

    /// A janela lado a lado usada por último, e os níveis dela até a área; None se foi uma flutuante, ou numa área vazia.
    fn last_used(&self) -> Option<(Window, usize)> {
        let (mut node, mut depth) = (&self.root, 0);
        while !node.children.is_empty() {
            node = node.children.iter().find(|c| Some(c.id) == node.last_focused)?;
            depth += 1;
        }
        (depth > 0).then_some((node.id, depth))
    }

    /// As outras janelas da área, na ordem em que o Sway lhes dá o foco quando `window` sai, e se cada uma é flutuante: as
    /// irmãs dela primeiro, depois as dos contêineres em volta; em cada um, da última a ter o foco à primeira.
    fn used_before(&self, window: Window) -> Vec<(Window, bool)> {
        fn read<'a>(children: impl Iterator<Item = &'a Node> + Clone, focus: &[Window], window: Window, found: &mut Vec<Window>) {
            let used = focus.iter().filter_map(|id| children.clone().find(|c| c.id == *id));
            let (around, others): (Vec<&Node>, Vec<&Node>) = used.partition(|c| c.has(window));
            for child in around.into_iter().chain(others) {
                if child.children.is_empty() {
                    found.push(child.id);
                } else {
                    read(child.children.iter(), &child.focus, window, found);
                }
            }
        }
        let mut found = Vec::new();
        read(self.root.children.iter().chain(&self.floating), &self.root.focus, window, &mut found);
        found.into_iter().filter(|w| *w != window).map(|w| (w, self.floats(w))).collect()
    }

    /// Se `window` é uma flutuante, ou está dentro de uma.
    fn floats(&self, window: Window) -> bool {
        self.floating.iter().any(|f| f.has(window))
    }

    /// Se o contêiner `stack` está na área: o layout de abas dele, como o comando `layout` o escreve, ou nenhum.
    fn tabs(&self, stack: Window) -> Option<Option<&'static str>> {
        // Em qualquer lugar da área: uma tecla pode tê-lo embrulhado desde a última leitura
        let found = self.root.find(stack)?;
        Some(match found.layout.as_str() {
            "tabbed" => Some("tabbed"),
            "stacked" => Some("stacking"),
            _ => None,
        })
    }

    /// A largura de uma janela ou contêiner da área.
    pub fn width(&self, id: Window) -> Option<i64> {
        self.root.find(id).map(|c| c.width)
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
            [main, _, ..] if area.layout == "splith" && Some(main.id) != stack => main.several(),
            _ => false,
        }
    }

    /// O contêiner em que a principal foi dividida, ao lado da pilha `stack`.
    fn split_main(&self, stack: Option<Window>) -> Option<Window> {
        match self.area().children.as_slice() {
            [main, beside] if Some(beside.id) == stack && main.several() => Some(main.id),
            _ => None,
        }
    }

    /// Se a principal dividida em `split` continua dividida e no lugar da principal: antes das outras janelas da área, ou da
    /// pilha com que uma tecla a embrulhou. Noutro lugar, já não é a principal.
    fn still_split(&self, split: Window) -> bool {
        let mut node = &self.root;
        let mut first = false;
        while node.id != split {
            let Some(at) = node.children.iter().position(|c| c.id == split || c.find(split).is_some()) else { return false };
            if node.children.len() > 1 {
                first = at == 0;
            }
            node = &node.children[at];
        }
        first && node.several()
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
    /// O nome da área, para reconhecê-la se o Sway a refizer com outro id.
    name: String,
    order: Vec<Window>,
    stack: Option<Window>,
    /// `tabbed` ou `stacking`, se o usuário deixou a pilha assim.
    tabs: Option<&'static str>,
    /// A largura da principal e a da área onde foi vista: noutro monitor, vale a mesma parte.
    main_width: Option<(i64, i64)>,
    tries: u32,
    /// Se a área já foi lida com janelas.
    seen: bool,
    /// O contêiner em que o usuário dividiu a principal: uma tecla na pilha pode embrulhar os dois.
    split: Option<Window>,
    /// O foco no último lote.
    held: Option<Held>,
    /// A que abriu a pilha no último lote, e a que ficou na área durante ele.
    head: Option<Window>,
    kept: Option<Window>,
    /// Se o que o último lote deixou ainda não foi visto (`look`).
    sent: bool,
    /// Se ele deixou outra forma, porque algo mudou entre a leitura e ele: é nossa, e se refaz, mesmo que pareça um gesto.
    again: bool,
    /// Se a largura da principal, que o último lote deu, ainda não se conferiu: sob uma tela cheia, ou com a mantida ainda ao
    /// lado das duas, o Sway a reparte de outro jeito.
    resize: bool,
}

/// O foco na hora de um lote.
#[derive(Debug)]
struct Held {
    window: Window,
    /// As que o teriam sem ela, na ordem, e se eram flutuantes.
    before: Vec<(Window, bool)>,
}

impl Area {
    /// Se a área fica como está até o usuário desfazer o que fez (`Workspace::paused` e `foreign_group`).
    fn paused(&self, workspace: &Workspace) -> bool {
        // Com um lote a caminho, ou a refazer, a forma lida não é do usuário
        !self.sent
            && !self.again
            && (workspace.foreign_group(self.stack, &self.order)
                || workspace.paused(self.stack)
                || self.split.is_some_and(|split| workspace.still_split(split)))
    }

    /// A largura que a principal deve ter: a última, na proporção da área.
    fn width(&self, workspace: &Workspace) -> Option<i64> {
        let (main, of) = self.main_width?;
        let now = workspace.root.width;
        Some(if of > 0 && now > 0 { (main * now + of / 2) / of } else { main }).filter(|w| *w > 0)
    }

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

    /// O que o último lote deixou, numa árvore pedida junto com ele: outra forma é uma sobra, e não um gesto (só uma tecla que o
    /// Sway atendesse entre os dois pedidos passaria por uma, e se desfaz). Devolve o que o lote tirou, se tirou: o foco, a largura
    /// da principal ou a tela cheia.
    fn look(&mut self, workspace: &Workspace) -> Option<String> {
        if !std::mem::take(&mut self.sent) {
            return None;
        }
        let present = workspace.windows();
        let here: Vec<Window> = self.order.iter().copied().filter(|w| present.contains(w)).collect();
        // O lote refez a pilha noutro contêiner: com o de antes, as abas dela passariam depois por abas do usuário. Um que tem a
        // principal também não é a pilha: sem a primeira dela, ele não fez nenhuma, e as abas de antes valem
        if let [main, stacked @ ..] = self.order.as_slice() {
            let stacked: Vec<Window> = stacked.iter().copied().filter(|w| present.contains(w)).collect();
            let new = workspace.root.holding(&stacked).filter(|id| !workspace.root.find(*id).is_some_and(|c| c.has(*main)));
            // Sem pilha nova, o de antes, a não ser que ainda exista com outro layout: o lote fez dele outra coisa
            self.stack = new.or(self.stack.filter(|old| workspace.tabs(*old).is_none_or(|tabs| tabs == self.tabs)));
        }
        self.again = present.len() != here.len() || !workspace.arranged(&here);
        if workspace.visible && !workspace.fullscreen {
            let focus = self.focus_back(workspace, true);
            let width = if self.again { None } else { self.width_back(workspace) };
            let back: Vec<String> = focus.into_iter().chain(width).collect();
            return (!back.is_empty()).then(|| back.join("; "));
        }
        self.unseen(workspace);
        // Os `split` do lote passaram ao contêiner novo a tela cheia que a janela acabou de ganhar: volta a ela. O da área em splitv
        // foi aberto por quem ficou nela, que pode ser a principal
        let whole = workspace.root.whole()?;
        let window = if Some(whole.id) == self.stack { self.head } else { self.kept }.filter(|w| whole.has(*w))?;
        let everywhere = if whole.fullscreen == 2 { " global" } else { "" };
        Some(format!("{} fullscreen enable{everywhere}", still(window, &workspace.name)))
    }

    /// Uma área escondida ou em tela cheia pode ficar assim por muito tempo, e o usuário mexer nela: do último lote só conta a
    /// sobra que já se vê e que, depois, pausaria a área.
    fn unseen(&mut self, workspace: &Workspace) {
        self.again = std::mem::take(&mut self.again) && self.paused(workspace);
    }

    /// A largura da principal, uma vez depois de cada lote, se a que ficou não é a que ele deu.
    fn width_back(&mut self, workspace: &Workspace) -> Option<String> {
        if !std::mem::take(&mut self.resize) {
            return None;
        }
        let (main, wanted) = (workspace.main_beside(self.stack?)?, self.width(workspace)?);
        // Uma largura perdida (negativa) não se acerta assim: `step` refaz a área
        (main.width >= 0 && (main.width - wanted).abs() > 2).then(|| format!("{} resize set width {wanted} px", still(self.order[0], &workspace.name)))
    }

    /// A janela em uso saiu entre a última leitura e o lote, que então tirou todas da área: o Sway deixou o foco nela, ou na
    /// flutuante usada por último. Volta à que ele teria dado. `now`: logo atrás do lote; depois, uma flutuante com o foco já é
    /// do usuário.
    fn focus_back(&mut self, workspace: &Workspace, now: bool) -> Option<String> {
        let Held { window, before } = self.held.take()?;
        let present = workspace.windows();
        if present.contains(&window) || workspace.floats(window) {
            return None;
        }
        let mut here = before.iter().filter(|(w, _)| present.contains(w) || workspace.floats(*w));
        let next = here.clone().next().filter(|(w, _)| !workspace.floats(*w));
        let floating = here.find(|(w, was)| *was && workspace.floats(*w));
        let lost = workspace.root.focused
            || (now && floating.is_some_and(|(w, _)| workspace.floating.iter().any(|f| f.has(*w) && f.has_focus())));
        next.filter(|_| lost).map(|(next, _)| format!("{} focus", still(*next, &workspace.name)))
    }

    /// Os comandos que faltam para a área ficar arrumada, se ela pode ser mexida.
    pub fn step(&mut self, workspace: &Workspace, left: bool) -> Option<String> {
        // Esvaziada, a área não guarda nada: as próximas janelas começam do zero
        if workspace.windows().is_empty() {
            *self = Area::default();
            return None;
        }
        self.name.clone_from(&workspace.name);
        let present = workspace.windows();
        // Se a árvore pedida com o lote não se leu, esta é a primeira
        if let Some(back) = self.look(workspace) {
            return Some(back);
        }
        if !workspace.visible || workspace.fullscreen {
            self.unseen(workspace);
            return None;
        }
        if let Some(back) = self.focus_back(workspace, false) {
            return Some(back);
        }
        // Uma conta do Sway que deu 0/0 deixa as janelas sem largura, e só as que saem da área a recuperam: saem todas
        let lost = workspace.root.lost_width();
        // Uma vez por lote, e só se algo mudou entre a leitura e ele: não há laço
        let leftover = std::mem::take(&mut self.again);
        // Na primeira leitura (a opção acabou de ser escolhida), splits de antes (o `spiral`) se refazem; abas não
        let first = !std::mem::replace(&mut self.seen, true);
        if !leftover && !lost && (workspace.foreign_group(self.stack, &self.order) || (!first && self.paused(workspace))) {
            self.split = workspace.split_main(self.stack).or(self.split);
            self.resize = false;
            return None;
        }
        self.split = None;
        // Numa sobra, a largura e as abas são as de antes do lote
        let stack = self.stack.filter(|_| !leftover);
        if let Some(main) = stack.and_then(|stack| workspace.main_beside(stack)).filter(|_| !self.resize && !lost) {
            self.main_width = Some((main.width, workspace.root.width));
        }
        // O layout da pilha se lê agora: o comando `layout` não emite evento
        if let Some(tabs) = stack.and_then(|stack| workspace.tabs(stack)) {
            self.tabs = tabs;
        }
        let gesture = if leftover { None } else { self.moved(workspace, &present, left) };
        let order = gesture.unwrap_or_else(|| order(&self.order, &present));
        if order != self.order {
            self.order = order;
            self.tries = 0;
        }
        if !lost && workspace.arranged(&self.order) {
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
            self.tries = 0;
            if let Some(back) = self.width_back(workspace) {
                return Some(back);
            }
            let main = self.stack.and_then(|stack| workspace.main_beside(stack));
            self.main_width = main.map(|m| (m.width, workspace.root.width)).or(self.main_width);
            return None;
        }
        if self.tries == TRIES {
            return None;
        }
        self.tries += 1;
        let focused = workspace.focused_window();
        let vertical = workspace.root.layout == "splitv";
        let width = self.width(workspace);
        // Sem o foco nesta área, a usada por último: ele pode chegar antes do lote
        let in_use = focused.as_ref().map(|f| f.window).or_else(|| workspace.floating.iter().find_map(Node::focused_window));
        let held = in_use.or(workspace.last_used().map(|(window, _)| window)).map(|window| Held { window, before: workspace.used_before(window) });
        // A janela com o foco, ou a usada por último numa área sem ele, não sai da área (ver `rebuild`): nenhuma outra
        // recebe o foco no meio (uma urgente perderia a marca), a ordem do Alt+Tab fica, e o ponteiro também
        let (window, depth) = focused.as_ref().map(|f| (f.window, f.depth)).or_else(|| workspace.last_used()).unzip();
        let kept = window.zip(depth).filter(|_| !lost);
        let mut commands = rebuild(&workspace.name, vertical, &self.order, kept, width);
        // Se todas saíram, o foco volta no fim
        let focus_back = focused.as_ref().filter(|_| lost).map(|f| format!("; {} focus", still(f.window, &workspace.name)));
        // O foco num contêiner, que o lote desfaz, passa antes para a janela dele. Nunca um `focus parent`: sem critério, subiria
        // o foco de outra área, se ela já tivesse saído desta
        if let Some(Focused { window, itself: false, .. }) = focused {
            if !commands.is_empty() {
                commands = format!("{} focus; {commands}", still(window, &workspace.name));
            }
        }
        if commands.is_empty() {
            return None;
        }
        (self.held, self.sent, self.resize) = (held, true, width.is_some());
        // Por quem abriu a pilha: se ela saiu da área antes do lote, o `layout` da primeira, solta, embrulharia a área toda
        self.kept = kept.map(|(w, _)| w).filter(|w| self.order.contains(w));
        self.head = head(&self.order, self.kept);
        if let (Some(tabs), Some(head)) = (self.tabs, self.head) {
            commands = format!("{commands}; {} layout {tabs}", still(head, &workspace.name));
        }
        Some(commands + &focus_back.unwrap_or_default())
    }
}

/// O que se lembra de cada área, pelo id dela no Sway: o nome muda (`rename workspace`), o id não.
pub type Areas = HashMap<Window, Area>;

/// `auto_tiling_workspaces`, pelo número como no `autotiling -w`; sem lista, todas.
fn listed(workspace: &Workspace, only: &[i64]) -> bool {
    only.is_empty() || only.contains(&workspace.num)
}

/// Leva uma janela a uma área: pelo nome ou, se ele não se escreve, por uma marca numa janela lado a lado de lá.
fn bring(window: Window, workspace: &Workspace) -> Option<String> {
    if let Some(name) = quoted(&workspace.name) {
        return Some(format!("{} move container to workspace {name}", still(window, SCRATCH)));
    }
    // Vazia, só dá para chegar a ela se for a que tem o foco
    let current = || workspace.root.focused.then(|| format!("{} move container to workspace current", still(window, SCRATCH)));
    workspace.windows().first().map(|beside| after(*beside, &workspace.name, window)).or_else(current)
}

/// O critério de uma janela, só enquanto ela está lado a lado na área `place`. Entre a leitura da árvore e o lote, o
/// usuário pode tê-la levado a outra área, guardado ou posto a flutuar: só pelo id, o lote a traria de volta. O Sway roda um
/// lote de uma vez, então nada muda no meio dele. O nome vai numa expressão regular entre aspas, com os
/// sinais pelo código (`\x22`): nenhum encerra as aspas nem muda o sentido dela. O que não é UTF-8 (U+FFFD) não casa com nada:
/// aí, só o id.
fn still(window: Window, place: &str) -> String {
    if place.contains('\u{fffd}') {
        return format!("[con_id={window} tiling]");
    }
    let mut pattern = String::new();
    for c in place.chars() {
        match c {
            ' ' | ':' | '-' | '_' => pattern.push(c),
            c if c.is_ascii() && !c.is_ascii_alphanumeric() => pattern.push_str(&format!("\\x{:02x}", u32::from(c))),
            c => pattern.push(c),
        }
    }
    format!("[con_id={window} workspace=\"^{pattern}$\" tiling]")
}

/// Traz `window`, da área de passagem, para logo depois de `beside`, que está na área `name`.
fn after(beside: Window, name: &str, window: Window) -> String {
    let (beside, window) = (still(beside, name), still(window, SCRATCH));
    format!("{beside} mark --add {SCRATCH}; {window} move container to mark {SCRATCH}; {beside} unmark {SCRATCH}")
}

/// Os comandos de cada área de trabalho da árvore.
pub fn step_all(areas: &mut Areas, tree: &Value, only: &[i64], left: bool) -> Vec<String> {
    let mut found = workspaces(tree);
    let mut commands = Vec::new();
    // Uma janela que fechou no meio do lote do `rebuild` pode deixar outra no workspace de passagem, que não se vê
    if let Some(at) = found.iter().position(|w| w.name == SCRATCH) {
        let scratch = found.remove(at);
        for window in scratch.windows() {
            let own = found.iter().filter(|w| areas.get(&w.root.id).is_some_and(|a| a.order.contains(&window)));
            let in_use = found.iter().filter(|w| w.visible && (w.root.focused || w.focused_window().is_some()));
            let back = own.chain(in_use).chain(found.iter().filter(|w| w.visible)).find_map(|w| bring(window, w));
            // Nenhuma serve: a área em uso, a não ser que seja a própria de passagem (aí a janela está à vista)
            let current = || (!scratch.visible).then(|| format!("{} move container to workspace current", still(window, SCRATCH)));
            commands.extend(back.or_else(current));
        }
    }
    // Uma área escondida que o lote esvaziou some, e volta com outro id: é a mesma, com o nome e janelas de antes
    for workspace in found.iter() {
        let windows = workspace.windows();
        let gone = areas.iter().find(|(id, area)| {
            area.name == workspace.name
                && !found.iter().any(|w| w.root.id == **id)
                && area.order.iter().any(|w| windows.contains(w))
        });
        if let Some(area) = gone.map(|(id, _)| *id).filter(|_| !areas.contains_key(&workspace.root.id)).and_then(|id| areas.remove(&id)) {
            areas.insert(workspace.root.id, area);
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

/// O que falta logo depois dos comandos de `step_all`, numa árvore pedida junto com eles.
pub fn look_all(areas: &mut Areas, tree: &Value) -> Vec<String> {
    workspaces(tree).iter().filter_map(|w| areas.get_mut(&w.root.id)?.look(w)).collect()
}

/// Se vale reler a árvore de tempos em tempos (soltar um arrasto muitas vezes não emite evento): há o que arrastar
/// quando uma área arrumada à vista tem duas janelas ou mais, ou quando duas saídas mostram janelas e uma delas é
/// arrumada. Fora disso, ou com a tela desligada, em tela cheia ou com a área pausada ou de um nome que não se escreve, o componente não acorda. Arrastos testados no Sway 1.10.1, 1.11 e 1.12.
pub fn armed(tree: &Value, only: &[i64], areas: &Areas) -> bool {
    let shown: Vec<(bool, usize)> = workspaces(tree)
        .iter()
        .filter(|w| {
            let paused = areas.get(&w.root.id).map_or_else(|| Area::default().paused(w), |a| a.paused(w));
            w.visible && !w.fullscreen && !paused
        })
        .map(|w| (listed(w, only) && quoted(&w.name).is_some(), w.windows().len()))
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

/// Remonta a área num só lote (o Sway desenha uma vez): tira as janelas e as devolve na ordem, só as que ainda estão ali
/// (`still`). Testado com árvores
/// sorteadas no Sway 1.10.1. Só serve para uma área visível: uma escondida some ao esvaziar e voltaria noutra saída.
/// `kept`, com os níveis dela até a área, fica lá o lote todo: um que a esvazia faz o Sway pôr o foco na própria área, e
/// ir para aquele monitor depois não leva a janela nenhuma; trazer o foco de volta à janela levaria o ponteiro
/// ao meio dela, com `mouse_warping container`.
/// É ela, e não a primeira, que abre o contêiner da pilha: só o `split` da janela em uso põe um contêiner novo à frente na ordem
/// de uso (as listas `focus` da árvore), e sem isso a ordem levaria à principal. Depois ela vai para o lugar dela.
pub fn rebuild(
    name: &str,
    vertical: bool,
    order: &[Window],
    kept: Option<(Window, usize)>,
    main_width: Option<i64>,
) -> String {
    let [main, first, ..] = order else { return String::new() };
    let Some(target) = quoted(name) else { return String::new() };
    let here = |window: Window| still(window, name);
    let (kept, depth) = kept.filter(|(w, _)| order.contains(w)).unzip();
    let head = head(order, kept).unwrap_or(*first);
    let mut commands: Vec<String> = order.iter().filter(|w| kept != Some(**w)).map(|w| format!("{} move container to workspace {SCRATCH}", here(*w))).collect();
    // A mantida tem de estar solta na área: o que a embrulhava sobrou só com ela, e as que voltam cairiam dentro
    if let Some(window) = kept {
        commands.extend(std::iter::repeat_n(format!("{} split none", here(window)), depth.unwrap_or(1) - 1));
    }
    commands.extend([*main, head].into_iter().filter(|w| kept != Some(*w)).map(|w| format!("{} move container to workspace {target}", still(w, SCRATCH))));
    // Põe `window` logo depois de `beside`. Pela marca: sem `beside` ali, não sai do lugar. E não com um `swap`, que tira o foco
    // de uma área vazia, se o usuário já foi para uma
    let place = |window: Window, beside: Window| {
        [
            format!("{} mark --add {SCRATCH}", here(beside)),
            format!("{} move container to mark {SCRATCH}", here(window)),
            format!("{} unmark {SCRATCH}", here(beside)),
        ]
    };
    match kept {
        // O contêiner que ocupa uma área em splitv também é a mantida que abre, e a outra entra nele
        Some(window) if vertical => {
            commands.push(format!("{} splith", here(window)));
            commands.extend(place(if window == *main { head } else { *main }, window));
        }
        None if vertical => commands.push(format!("{} layout splith", here(*main))),
        _ => {}
    }
    // A principal entrou logo depois da mantida, que é da pilha
    if kept == Some(head) {
        commands.extend(place(head, *main));
    }
    // Antes de a pilha ter um contêiner: se uma janela acabou de entrar em tela cheia, ele teria largura 0, e o Sway dividiria 0
    // por 0, o que deixa a área toda sem tamanho e a árvore dele ilegível
    commands.extend(main_width.map(|px| format!("{} resize set width {px} px", here(*main))));
    commands.push(format!("{} splitv", here(head)));
    // As outras entram depois da que abriu a pilha, que na vez dela passa para depois da anterior. A marca passa a cada uma: se
    // uma saiu da área antes do lote, a seguinte entra depois da última que ficou
    if order.len() > 2 {
        commands.push(format!("{} mark --add {SCRATCH}", here(head)));
        for window in order[1..].iter().filter(|w| **w != head || head != *first) {
            let from = still(*window, if *window == head { name } else { SCRATCH });
            commands.push(format!("{from} move container to mark {SCRATCH}"));
            commands.push(format!("{} mark --add {SCRATCH}", here(*window)));
        }
        commands.push(format!("[con_mark=\"^{SCRATCH}$\"] unmark {SCRATCH}"));
    }
    // As que ficaram sem vizinha (ela saiu da área antes do lote) voltam assim mesmo; a próxima leitura as arruma
    commands.push(format!("[workspace=\"^{SCRATCH}$\"] move container to workspace {target}"));
    commands.join("; ")
}

/// A janela que abre o contêiner da pilha: a mantida, se é da pilha, ou a primeira dela.
fn head(order: &[Window], kept: Option<Window>) -> Option<Window> {
    let [_, stack @ ..] = order else { return None };
    kept.filter(|w| stack.contains(w)).or(stack.first().copied())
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
            floating: list(w, "floating_nodes").iter().map(Node::read).collect(),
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

    /// Os comandos sem a condição de cada janela (`still`) nem a volta das que sobraram, que têm os testes delas.
    fn plain(commands: &str) -> String {
        let one = |c: &str| match (c.find(" workspace=\"^"), c.find(" tiling]")) {
            (Some(from), Some(to)) => format!("{}{}", &c[..from], &c[to + " tiling".len()..]),
            _ => c.replace(" tiling]", "]"),
        };
        commands.split("; ").filter(|c| !c.starts_with("[workspace=")).map(one).collect::<Vec<_>>().join("; ")
    }

    #[test]
    fn rebuilds_the_area_in_one_batch() {
        assert_eq!(
            rebuild("2: web", false, &[3, 1, 2], None, None),
            "[con_id=3 workspace=\"^2: web$\" tiling] move container to workspace __main_stack; \
             [con_id=1 workspace=\"^2: web$\" tiling] move container to workspace __main_stack; \
             [con_id=2 workspace=\"^2: web$\" tiling] move container to workspace __main_stack; \
             [con_id=3 workspace=\"^__main_stack$\" tiling] move container to workspace \"2: web\"; \
             [con_id=1 workspace=\"^__main_stack$\" tiling] move container to workspace \"2: web\"; \
             [con_id=1 workspace=\"^2: web$\" tiling] splitv; \
             [con_id=1 workspace=\"^2: web$\" tiling] mark --add __main_stack; \
             [con_id=2 workspace=\"^__main_stack$\" tiling] move container to mark __main_stack; \
             [con_id=2 workspace=\"^2: web$\" tiling] mark --add __main_stack; \
             [con_mark=\"^__main_stack$\"] unmark __main_stack; \
             [workspace=\"^__main_stack$\"] move container to workspace \"2: web\""
        );
    }

    // Uma janela que o usuário levou embora entre a leitura e o lote não volta: nenhum comando a pega só pelo id
    #[test]
    fn every_command_only_reaches_windows_still_in_place() {
        let kept = [None, Some((3, 1)), Some((1, 3)), Some((2, 3))];
        for (kept, vertical) in kept.into_iter().flat_map(|k| [(k, false), (k, true)]) {
            let commands = rebuild("13:3", vertical, &[3, 1, 2], kept, Some(800));
            for command in commands.split("; ") {
                let criteria = &command[..command.find(']').unwrap()];
                let own_mark = command == "[con_mark=\"^__main_stack$\"] unmark __main_stack";
                assert!(own_mark || criteria.contains("workspace=\"^13:3$\"") || criteria.contains("workspace=\"^__main_stack$\""), "{command}");
                assert!(!command.contains("with con_id"), "{command}");
            }
        }
    }

    // A principal saiu da área entre a leitura e o lote: o `layout` das abas, sem ela, embrulha a área toda. É a pilha, e não
    // abas do usuário: a área segue arrumada
    #[test]
    fn tabs_around_everything_after_the_main_window_left_are_the_stack() {
        for layout in ["tabbed", "stacked"] {
            let mut area = Area::default();
            assert_eq!(step(&mut area, vec![leaf(1), con(layout, leaves(&[2, 3]))]), None);
            assert!(step(&mut area, vec![leaf(1), leaf(4), con(layout, leaves(&[2, 3]))]).is_some());
            let commands = step(&mut area, vec![con(layout, leaves(&[1, 2, 3]))]).expect(layout);
            let wanted = if layout == "stacked" { "stacking" } else { layout };
            assert!(plain(&commands).ends_with(&format!("[con_id=2] layout {wanted}")), "{commands}");
            // Com a principal lá, ou sem um lote antes, foram postas pelo usuário
            assert!(step(&mut area, vec![leaf(5), leaf(1), con(layout, leaves(&[2, 3]))]).is_some());
            assert_eq!(step(&mut area, vec![leaf(5), con(layout, leaves(&[1, 2, 3]))]), None);
            assert_eq!(step(&mut area, vec![con(layout, leaves(&[5, 1, 2, 3]))]), None);
            let mut users = con(layout, leaves(&[1, 2, 3]));
            users["id"] = json!(77);
            assert_eq!(step(&mut area, vec![users]), None);
        }
    }

    // A mantida não passa pela área de passagem: é na própria área que o lote a encontra, para pô-la no lugar dela na pilha
    #[test]
    fn the_kept_window_is_looked_for_where_it_stayed() {
        for (kept, place) in [(None, "__main_stack"), (Some((1, 2)), "__main_stack"), (Some((2, 2)), "1")] {
            let commands = rebuild("1", false, &[3, 1, 2], kept, None);
            let wanted = format!("[con_id=2 workspace=\"^{place}$\" tiling] move container to mark __main_stack");
            assert!(commands.contains(&wanted), "{kept:?}: {commands}");
        }
    }

    // Uma janela do meio da pilha saiu antes do lote: a seguinte entra depois da última que ficou, e não fora da pilha
    #[test]
    fn the_stack_is_rebuilt_without_a_window_that_left() {
        let commands = plain(&rebuild("1", false, &[4, 3, 2, 1], None, None));
        let chain = "[con_id=3] mark --add __main_stack; \
                     [con_id=2] move container to mark __main_stack; [con_id=2] mark --add __main_stack; \
                     [con_id=1] move container to mark __main_stack; [con_id=1] mark --add __main_stack; \
                     [con_mark=\"^__main_stack$\"] unmark __main_stack";
        assert!(commands.ends_with(chain), "{commands}");
    }

    // Escondida e esvaziada no meio do lote, o Sway a desfaz e a cria de novo, com outro id: o que se lembrava dela segue
    #[test]
    fn a_workspace_made_again_keeps_what_was_remembered() {
        let shown = |id: i64, name: &str, nodes: Vec<Value>| {
            let mut w = workspace(name, "splith", nodes, vec![]);
            w["id"] = json!(id);
            tree(vec![w])
        };
        let tabbed = |windows: &[i64]| con("tabbed", leaves(windows));
        let sent = || {
            let mut areas = Areas::new();
            assert!(step_all(&mut areas, &shown(50, "1", vec![leaf(3), tabbed(&[2, 1])]), &[], false).is_empty());
            assert_eq!(step_all(&mut areas, &shown(50, "1", vec![leaf(3), leaf(4), tabbed(&[2, 1])]), &[], false).len(), 1);
            areas
        };
        let mut areas = sent();
        let commands = step_all(&mut areas, &shown(51, "1", vec![tabbed(&[3, 2, 1])]), &[], false);
        assert!(commands.len() == 1 && plain(&commands[0]).contains("[con_id=2] layout tabbed"), "{commands:?}");
        assert!(!areas.contains_key(&50));
        // Outra área, ou a mesma com outras janelas, começa do zero: as abas são do usuário
        assert!(step_all(&mut sent(), &shown(51, "2", vec![tabbed(&[3, 2, 1])]), &[], false).is_empty());
        assert!(step_all(&mut sent(), &shown(51, "1", vec![tabbed(&[7, 8])]), &[], false).is_empty());
    }

    // O nome vira uma expressão regular entre aspas: nada nele a encerra nem muda o sentido dela
    #[test]
    fn any_workspace_name_fits_in_a_criterion() {
        for (name, wanted) in [
            ("a\"'b]", r"a\x22\x27b\x5d"), ("a\\^[\t", r"a\x5c\x5e\x5b\x09"), ("1.*|café $x", r"1\x2e\x2a\x7ccafé \x24x"),
            ("1:a", "1:a"), ("1-a", "1-a"), ("♫", "♫"), ("(a+b)?{}", r"\x28a\x2bb\x29\x3f\x7b\x7d"), ("__main_stack", "__main_stack"),
        ] {
            assert_eq!(still(7, name), format!("[con_id=7 workspace=\"^{wanted}$\" tiling]"));
        }
    }

    // Sem o foco nesta área, tirar todas as janelas faria o Sway pôr o foco na própria área: a usada por último não sai
    #[test]
    fn the_last_used_window_stays_in_a_workspace_without_the_focus() {
        let out = |ids: &[i64]| ids.iter().map(|w| format!("[con_id={w}] move container to workspace __main_stack; ")).collect::<String>();
        let back = |ids: &[i64]| ids.iter().map(|w| format!("[con_id={w}] move container to workspace \"1\"; ")).collect::<String>();
        let flat = |w: i64| format!("[con_id={w}] split none; [con_id={w}] split none; ");
        let stacked = "[con_id=1] mark --add __main_stack; [con_id=2] move container to mark __main_stack; \
                       [con_id=2] mark --add __main_stack; [con_mark=\"^__main_stack$\"] unmark __main_stack";
        // A principal é a mantida
        assert_eq!(plain(&rebuild("1", false, &[3, 1, 2], Some((3, 1)), None)), format!("{}{}[con_id=1] splitv; {stacked}", out(&[1, 2]), back(&[1])));
        // Da pilha: solta, passa para depois da principal e abre a pilha, para a ordem de uso levar a ela
        let beside = |w: i64| format!("[con_id=3] mark --add __main_stack; [con_id={w}] move container to mark __main_stack; [con_id=3] unmark __main_stack; ");
        assert_eq!(
            plain(&rebuild("1", false, &[3, 1, 2], Some((1, 3)), None)),
            format!("{}{}{}{}[con_id=1] splitv; {stacked}", out(&[3, 2]), flat(1), back(&[3]), beside(1))
        );
        // Outra da pilha: abre a pilha, a primeira entra depois dela, e ela passa para depois da primeira
        assert_eq!(
            plain(&rebuild("1", false, &[3, 1, 2], Some((2, 3)), None)),
            format!(
                "{}{}{}{}[con_id=2] splitv; [con_id=2] mark --add __main_stack; [con_id=1] move container to mark __main_stack; \
                 [con_id=1] mark --add __main_stack; [con_id=2] move container to mark __main_stack; [con_id=2] mark --add __main_stack; \
                 [con_mark=\"^__main_stack$\"] unmark __main_stack",
                out(&[3, 1]), flat(2), back(&[3]), beside(2)
            )
        );
    }

    // Só o `split` da janela em uso põe o contêiner novo à frente na ordem de uso: o que ocupa a área em splitv também, ou uma
    // flutuante ficaria à frente dele
    #[test]
    fn the_window_in_use_opens_every_container_around_it() {
        for (vertical, order, kept) in [false, true].into_iter().flat_map(|v| [(v, [3, 1, 2], 1), (v, [3, 1, 2], 2), (v, [3, 1, 2], 3)]) {
            let commands = plain(&rebuild("1", vertical, &order, Some((kept, 1)), None));
            let opened: Vec<&str> = commands.split("; ").filter(|c| c.contains(" split") || c.contains(" layout")).collect();
            let head = if kept == 3 { 1 } else { kept };
            let mut wanted = vec![format!("[con_id={head}] splitv")];
            if vertical {
                wanted.insert(0, format!("[con_id={kept}] splith"));
            }
            assert_eq!(opened, wanted, "{commands}");
        }
    }

    // Uma área em splitv continua em splitv vazia: as duas primeiras são embrulhadas num splith
    #[test]
    fn a_splitv_workspace_is_wrapped() {
        assert_eq!(
            plain(&rebuild("1", true, &[3, 1], None, None)),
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
            let wanted = format!("[con_id=3 workspace=\"^__main_stack$\" tiling] move container to workspace {quoted};");
            assert!(rebuild(name, false, &[3, 1], None, None).contains(&wanted), "{name}");
        }
        assert_eq!(rebuild("a\"'b", false, &[3, 1], None, None), "");
        // Acabando em barra invertida, a aspa que fecha seria escapada
        assert_eq!(rebuild("a\\", false, &[3, 1], None, None), "");
        // Um nome que não era UTF-8 chega trocado: o `move` criaria outra área
        assert_eq!(rebuild("caf\u{fffd}", false, &[3, 1], None, None), "");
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
        assert!(plain(&rebuild("1", false, &[3, 1], None, Some(800)))
            .ends_with("[con_id=3] resize set width 800 px; [con_id=1] splitv"));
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
        assert_eq!(step(&mut area, vec![leaf(1), leaf(2)]), Some(rebuild("1", false, &[1, 2], None, None)));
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
        assert_eq!(commands, Some(rebuild("1", false, &[3, 1, 2], Some((3, 2)), Some(700))));
        // O foco estava na principal: a janela nova nasce ao lado dela e vale a última largura vista
        let mut area = Area::default();
        step(&mut area, vec![wide(leaf(1), 900), stack(vec![leaf(2)])]);
        let commands = step(&mut area, vec![wide(leaf(1), 400), leaf(3), stack(vec![leaf(2)])]);
        assert_eq!(commands, Some(rebuild("1", false, &[3, 1, 2], None, Some(900))));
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
            let commands = plain(&step(&mut area, vec![leaf(1), con(layout, vec![leaf(2), leaf(3)])]).unwrap());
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
        assert_eq!(step(&mut area, vec![leaf(3), leaf(4)]), Some(rebuild("1", false, &[3, 4], None, None)));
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
        assert_eq!(step_all(&mut areas, &tree(vec![again]), &[], false), [rebuild("2", false, &[3, 4], None, None)]);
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
        Some(rebuild("1", false, order, None, None))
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
        assert_eq!(commands.iter().map(|c| plain(c)).collect::<Vec<_>>(), [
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
        assert_eq!(commands, Some(rebuild("1", false, &[3, 1, 2], None, Some(800))));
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

    // A janela com o foco não sai da área: nenhum comando de foco, que com `mouse_warping container` leva o ponteiro ao
    // meio da janela, e que numa área sem o foco o traria de outro monitor
    #[test]
    fn a_rebuild_never_touches_the_focus_of_a_window() {
        let run = |nodes: Vec<Value>| step_all(&mut Areas::new(), &tree(vec![workspace("1", "splith", nodes, vec![])]), &[], false).remove(0);
        assert!(!run(leaves(&[1, 2, 3])).contains("focus"));
        for at in 0..3 {
            let mut nodes = leaves(&[1, 2, 3]);
            nodes[at]["focused"] = json!(true);
            let commands = plain(&run(nodes));
            assert!(!commands.contains("focus"), "{commands}");
            assert!(!commands.contains(&format!("[con_id={}] move container to workspace", at + 1)), "{commands}");
        }
    }

    // A janela em uso fechou entre a leitura e o lote: tiradas todas, o Sway deixou o foco na própria área
    #[test]
    fn a_focused_window_closed_meanwhile_leaves_the_focus_on_the_one_used_before() {
        let shown = |nodes: Vec<Value>, focus: Value, focused: bool| {
            let mut w = workspace("1", "splith", nodes, vec![]);
            w["focus"] = focus;
            w["focused"] = json!(focused);
            workspaces(&tree(vec![w])).remove(0)
        };
        let closing = || {
            let mut nodes = leaves(&[1, 2, 3]);
            nodes[2]["focused"] = json!(true);
            shown(nodes, json!([3, 2, 1]), false)
        };
        let arranged = |windows: &[i64]| vec![leaf(windows[0]), stack(leaves(&windows[1..]))];
        let mut area = Area::default();
        assert!(area.step(&closing(), false).is_some());
        let left = || shown(arranged(&[1, 2]), json!([800, 1]), true);
        assert_eq!(area.step(&left(), false), Some("[con_id=2 workspace=\"^1$\" tiling] focus".to_string()));
        // Uma vez só: o foco na área também se pede (`focus parent`)
        assert_eq!(area.step(&left(), false), None);
        // Com a janela ainda lá, foi pedido
        let mut area = Area::default();
        assert!(area.step(&closing(), false).is_some());
        assert_eq!(area.step(&shown(arranged(&[1, 2, 3]), json!([800, 1]), true), false), None);
    }

    /// Uma área como o Sway a dá, com a ordem de uso e o foco: `focused` é a janela, a flutuante ou, com 0, a própria área.
    fn used(nodes: Vec<Value>, floating: &[i64], focus: &[i64], focused: i64) -> Workspace {
        used_with(nodes, leaves(floating), focus, focused)
    }

    fn used_with(nodes: Vec<Value>, floating: Vec<Value>, focus: &[i64], focused: i64) -> Workspace {
        fn put(node: &mut Value, focused: i64) {
            if node["id"] == focused {
                node["focused"] = json!(true);
            }
            for key in ["nodes", "floating_nodes"] {
                node[key].as_array_mut().into_iter().flatten().for_each(|c| put(c, focused));
            }
        }
        let mut w = workspace("1", "splith", nodes, floating);
        w["focus"] = json!(focus);
        put(&mut w, focused);
        w["focused"] = json!(focused == 0);
        workspaces(&tree(vec![w])).remove(0)
    }

    // Com uma flutuante na área, é nela que o Sway deixa o foco quando a em uso sai antes do lote. Volta à que ele teria dado
    #[test]
    fn a_floating_window_does_not_take_the_focus_of_the_one_that_left() {
        let after = |focus: &[i64]| {
            let mut area = Area::default();
            assert!(area.step(&used(leaves(&[1, 2, 3]), &[9], focus, 3), false).is_some());
            area
        };
        let arranged = |windows: &[i64]| vec![leaf(windows[0]), stack(leaves(&windows[1..]))];
        let given = |w: i64| Some(format!("[con_id={w} workspace=\"^1$\" tiling] focus"));
        let left = || used(arranged(&[1, 2]), &[9], &[9, 1, 800], 9);
        assert_eq!(after(&[3, 2, 1, 9]).step(&left(), false), given(2));
        // Saíram duas seguidas: a usada antes das duas
        assert_eq!(after(&[3, 2, 1, 9]).step(&used(leaves(&[1]), &[9], &[9, 1], 9), false), given(1));
        // A flutuante era a usada antes dela: o foco é mesmo dela
        assert_eq!(after(&[3, 9, 2, 1]).step(&left(), false), None);
        // A em uso virou flutuante: o foco é dela
        assert_eq!(after(&[3, 2, 1, 9]).step(&used(arranged(&[1, 2]), &[9, 3], &[3, 9, 1, 800], 3), false), None);
        // A em uso saiu, e a usada antes dela virou flutuante: o foco já é dela
        assert_eq!(after(&[3, 2, 1, 9]).step(&used(vec![leaf(1)], &[9, 2], &[2, 9, 1], 2), false), None);
        // A em uso continua ali: foi o usuário quem focou a flutuante
        assert_eq!(after(&[3, 2, 1, 9]).step(&used(arranged(&[1, 2, 3]), &[9], &[9, 1, 800], 9), false), None);
        // O usuário foi para outra área e voltou: o foco é o que ele deixou
        let mut area = after(&[3, 2, 1, 9]);
        let mut hidden = left();
        hidden.visible = false;
        assert_eq!(area.step(&hidden, false), None);
        assert_eq!(area.step(&left(), false), None);
    }

    // O foco só volta quando foi o lote que o deixou numa flutuante
    #[test]
    fn a_floating_window_the_batch_did_not_focus_keeps_the_focus() {
        let after = |floating: &[i64], focus: &[i64]| {
            let mut area = Area::default();
            assert!(area.step(&used(leaves(&[1, 2, 3]), floating, focus, 3), false).is_some());
            area
        };
        let arranged = || vec![leaf(1), stack(leaves(&[2]))];
        let given = |w: i64| Some(format!("[con_id={w} workspace=\"^1$\" tiling] focus"));
        // Um diálogo que abriu depois do lote
        assert_eq!(after(&[], &[3, 2, 1]).step(&used(arranged(), &[9], &[9, 1, 800], 9), false), None);
        assert_eq!(after(&[8], &[3, 2, 1, 8]).step(&used(arranged(), &[8, 9], &[9, 8, 1, 800], 9), false), None);
        // Outra que não a que o Sway daria: foi o usuário
        assert_eq!(after(&[8, 9], &[3, 2, 1, 8, 9]).step(&used(arranged(), &[8, 9], &[9, 8, 1, 800], 9), false), None);
        // Um grupo que virou flutuante com a janela em uso dentro
        let mut group = stack(leaves(&[3, 2]));
        group["focus"] = json!([3, 2]);
        for focused in [800, 3] {
            assert_eq!(after(&[], &[3, 2, 1]).step(&used_with(vec![leaf(1)], vec![group.clone()], &[800, 1], focused), false), None);
        }
        // A flutuante usada antes dela saiu junto: a seguinte
        assert_eq!(after(&[9], &[3, 9, 2, 1]).step(&used(arranged(), &[], &[1, 800], 0), false), given(2));
        // Uma tela cheia no meio: o foco de um lote antigo não vale para uma flutuante
        let mut area = after(&[9], &[3, 2, 1, 9]);
        let mut full = used(leaves(&[1, 2, 3]), &[9], &[3, 2, 1, 9], 3);
        full.fullscreen = true;
        assert_eq!(area.step(&full, false), None);
        assert_eq!(area.step(&used(arranged(), &[9], &[9, 1, 800], 9), false), None);
    }

    // Uma área em tela cheia, ou escondida, logo depois do lote: com as mesmas janelas ele rodou inteiro, e o que vier é do usuário
    #[test]
    fn tabs_made_under_a_fullscreen_window_are_not_a_leftover() {
        for hide in [false, true] {
            let mut area = Area::default();
            assert!(area.step(&used(leaves(&[3, 2, 1]), &[], &[3, 2, 1], 3), false).is_some());
            let mut full = used(vec![leaf(3), stack(leaves(&[2, 1]))], &[], &[3, 800], 3);
            (full.fullscreen, full.visible) = (!hide, !hide);
            assert_eq!(area.step(&full, false), None);
            let mut tabs = stack(leaves(&[3, 2, 1, 4]));
            (tabs["id"], tabs["layout"]) = (json!(900), json!("tabbed"));
            assert_eq!(area.step(&used(vec![tabs], &[], &[900], 4), false), None);
        }
    }

    // O mesmo com uma janela a mais nessa leitura: só uma sobra que já se vê nela continua a ser do lote
    #[test]
    fn a_window_that_opened_in_fullscreen_does_not_make_later_tabs_a_leftover() {
        let tabs = |windows: &[i64]| {
            let mut tabs = stack(leaves(windows));
            (tabs["id"], tabs["layout"]) = (json!(900), json!("tabbed"));
            tabs
        };
        let read = |under: Vec<Value>, after: Vec<Value>| {
            let mut area = Area::default();
            assert!(area.step(&used(leaves(&[3, 2, 1]), &[], &[3, 2, 1], 3), false).is_some());
            let mut full = used(under, &[], &[3, 800], 3);
            full.fullscreen = true;
            assert_eq!(area.step(&full, false), None);
            area.step(&used(after, &[], &[900], 4), false)
        };
        assert_eq!(read(vec![leaf(3), stack(leaves(&[2, 1, 4]))], vec![tabs(&[3, 2, 1, 4])]), None);
        // Vista à vista, mas a tela cheia veio antes de ela se refazer: a mesma regra
        let mut area = Area::default();
        assert!(area.step(&used(leaves(&[3, 2, 1]), &[], &[3, 2, 1], 3), false).is_some());
        let mut seen = used(vec![leaf(3), stack(leaves(&[2, 1, 4]))], &[], &[3, 800], 3);
        assert_eq!(area.look(&seen), None);
        seen.fullscreen = true;
        assert_eq!(area.step(&seen, false), None);
        assert_eq!(area.step(&used(vec![tabs(&[3, 2, 1, 4])], &[], &[900], 4), false), None);
        // A sobra do lote, vista em tela cheia, ainda se refaz
        assert!(read(vec![tabs(&[3, 2])], vec![tabs(&[3, 2])]).is_some());
    }

    // O lote refaz a pilha com outro contêiner: se a primeira leitura é em tela cheia, é nela que se aprende qual é
    #[test]
    fn the_stack_made_by_a_batch_is_known_even_under_a_fullscreen_window() {
        let tabbed = |id: i64, nodes: Vec<Value>| {
            let mut tabs = stack(nodes);
            (tabs["id"], tabs["layout"]) = (json!(id), json!("tabbed"));
            tabs
        };
        let sent = || {
            let mut area = Area::default();
            // Arrumada, com a pilha em abas; abre a 3
            assert_eq!(area.step(&used(vec![leaf(5), stack(leaves(&[2, 1]))], &[], &[5, 800], 5), false), None);
            assert_eq!(area.step(&used(vec![leaf(5), tabbed(800, leaves(&[2, 1]))], &[], &[5, 800], 5), false), None);
            assert!(area.step(&used(vec![leaf(3), leaf(5), tabbed(800, leaves(&[2, 1]))], &[], &[3, 5, 800], 3), false).is_some());
            area
        };
        let under = |nodes: Vec<Value>, area: &mut Area| {
            let mut full = used(nodes, &[], &[3], 3);
            full.fullscreen = true;
            assert_eq!(area.step(&full, false), None);
        };
        // Com as mesmas janelas, ou com uma a mais, a principal fecha: as abas que sobram são as nossas
        for extra in [vec![], vec![leaf(4)]] {
            let mut area = sent();
            under([vec![leaf(3)], extra, vec![tabbed(801, leaves(&[5, 2, 1]))]].concat(), &mut area);
            let commands = area.step(&used(vec![tabbed(801, leaves(&[5, 2, 1]))], &[], &[801], 5), false).expect("parada");
            assert!(commands.ends_with("layout tabbed"), "{commands}");
        }
        // Uma da pilha fechou antes dessa leitura
        let mut area = sent();
        under(vec![leaf(3), tabbed(801, leaves(&[5, 2]))], &mut area);
        assert!(area.step(&used(vec![tabbed(801, leaves(&[5, 2]))], &[], &[801], 5), false).is_some());
        // O layout que o usuário deu à pilha logo depois do lote, antes dessa leitura, é o que vale
        let mut area = sent();
        let mut split = stack(leaves(&[5, 2, 1]));
        split["id"] = json!(801);
        under(vec![leaf(3), split.clone()], &mut area);
        let commands = area.step(&used(vec![leaf(4), leaf(3), split], &[], &[4, 3, 801], 4), false).expect("parada");
        assert!(!commands.contains("tabbed"), "{commands}");
        // A primeira da pilha saiu antes do lote, que então não fez pilha nenhuma: as abas são as de antes dele
        for layout in ["splith", "splitv"] {
            let mut area = sent();
            let mut wrapper = stack(leaves(&[3, 2, 1]));
            wrapper["layout"] = json!(layout);
            under(vec![wrapper.clone()], &mut area);
            let commands = area.step(&used(vec![wrapper], &[], &[800], 3), false).expect("parada");
            assert!(commands.ends_with("layout tabbed"), "{layout}: {commands}");
        }
        // Uma pilha de uma janela, que a troca das duas desfaz logo depois do lote: a troca vale
        let mut area = Area::default();
        assert_eq!(area.step(&used(vec![leaf(3), stack(leaves(&[2, 1]))], &[], &[3, 800], 3), false), None);
        assert!(area.step(&used(vec![stack(leaves(&[2, 1]))], &[], &[800], 2), false).is_some());
        assert_eq!(area.look(&used(vec![leaf(2), stack(leaves(&[1]))], &[], &[2, 800], 2)), None);
        under(leaves(&[1, 2]), &mut area);
        assert!(area.step(&used(leaves(&[1, 2]), &[], &[2, 1], 2), false).is_some());
        assert_eq!(area.order, [1, 2]);
        // O contêiner de antes sobreviveu com todas dentro, a principal também: não é a pilha nova, mas as abas dele são as nossas
        let mut area = Area::default();
        assert_eq!(area.step(&used(vec![leaf(5), stack(leaves(&[2, 1]))], &[], &[5, 800], 5), false), None);
        assert!(area.step(&used(vec![leaf(5), tabbed(800, leaves(&[3, 2, 1]))], &[], &[800, 5], 3), false).is_some());
        under(vec![tabbed(800, leaves(&[3, 4, 2, 1]))], &mut area);
        assert!(area.step(&used(vec![tabbed(800, leaves(&[3, 4, 2, 1]))], &[], &[800], 3), false).is_some());
        // Abriu outra no contêiner de antes, e uma saiu: ele ficou em volta da pilha nova, e essa sobra já se vê nesta leitura
        let mut area = Area::default();
        assert_eq!(area.step(&used(vec![leaf(5), stack(leaves(&[3, 2, 1]))], &[], &[5, 800], 5), false), None);
        assert_eq!(area.step(&used(vec![leaf(5), tabbed(800, leaves(&[3, 2, 1]))], &[], &[5, 800], 5), false), None);
        assert!(area.step(&used(vec![tabbed(800, leaves(&[3, 2, 1]))], &[], &[800], 3), false).is_some());
        let left = || vec![tabbed(800, vec![leaf(3), leaf(4), tabbed(801, leaves(&[2]))])];
        under(left(), &mut area);
        assert!(area.step(&used(left(), &[], &[800], 4), false).is_some());
        // O contêiner antigo continua ali, mas já não é a pilha: o layout dele não é o dela
        let mut area = sent();
        let odd = || {
            let mut old = stack(vec![leaf(3), tabbed(801, leaves(&[5, 2, 1])), leaf(4)]);
            old["layout"] = json!("splith");
            old
        };
        under(vec![odd()], &mut area);
        let commands = area.step(&used(vec![odd()], &[], &[800], 3), false).expect("parada");
        assert!(commands.ends_with("layout tabbed"), "{commands}");
    }

    // Uma janela que entrou em tela cheia entre a leitura e o lote. O `resize` vem antes de a pilha ter um contêiner: um criado sob
    // a tela cheia tem largura 0, e o Sway dividiria 0 por 0 (as janelas da área sem tamanho, e um NaN na árvore)
    #[test]
    fn the_width_is_set_before_the_stack_has_a_container() {
        for vertical in [false, true] {
            let commands = plain(&rebuild("1", vertical, &[3, 1, 2], Some((3, 1)), Some(800)));
            let at = |what: &str| commands.find(what).unwrap_or_else(|| panic!("{what}: {commands}"));
            assert!(at("[con_id=1] move container to workspace \"1\"") < at("[con_id=3] resize set width 800 px"));
            assert!(at("[con_id=3] resize set width 800 px") < at("[con_id=1] splitv"));
            assert!(!vertical || at("[con_id=3] splith") < at("[con_id=3] resize"));
        }
    }

    // O `splitv` passa a tela cheia da primeira da pilha ao contêiner: ela volta à janela
    #[test]
    fn a_fullscreen_the_batch_moved_to_the_stack_goes_back_to_its_window() {
        let sent = || {
            let mut area = Area::default();
            assert_eq!(area.step(&used(vec![leaf(2), stack(leaves(&[1]))], &[], &[2, 800], 2), false), None);
            assert!(area.step(&used(vec![leaf(3), leaf(2), stack(leaves(&[1]))], &[], &[3, 2, 800], 3), false).is_some());
            area
        };
        let read = |id: i64, full: i64| {
            let mut made = stack(leaves(&[2, 1]));
            made["id"] = json!(id);
            if full == id { made["fullscreen_mode"] = json!(1) } else { made["nodes"][0]["fullscreen_mode"] = json!(1) }
            used(vec![leaf(3), made], &[], &[3, id], 3)
        };
        assert_eq!(sent().step(&read(801, 801), false).as_deref(), Some("[con_id=2 workspace=\"^1$\" tiling] fullscreen enable"));
        // Uma vez só: a da pilha inteira, depois disso, é do usuário
        let mut area = sent();
        assert!(area.step(&read(801, 801), false).is_some());
        assert_eq!(area.step(&read(801, 801), false), None);
        // A da própria janela fica como está
        assert_eq!(sent().step(&read(801, 2), false), None);
        // A de todos os monitores volta a ser de todos; e com a área já escondida, também volta
        let mut all = read(801, 801);
        all.root.children[1].fullscreen = 2;
        assert_eq!(sent().look(&all).as_deref(), Some("[con_id=2 workspace=\"^1$\" tiling] fullscreen enable global"));
        let mut hidden = read(801, 801);
        hidden.visible = false;
        assert!(sent().look(&hidden).is_some());
        // A em uso, na pilha, é quem a abre; numa área em splitv, também o contêiner em volta de tudo
        let kept = |layout: &str, window: i64| {
            let mut area = Area::default();
            let whole = |nodes| if layout == "splitv" { vec![con("splith", nodes)] } else { nodes };
            let read = |nodes| {
                let mut w = used(whole(nodes), &[], &[], window);
                w.root.layout = layout.into();
                w
            };
            assert_eq!(area.step(&read(vec![leaf(3), stack(leaves(&[2, 1]))]), false), None);
            assert!(area.step(&read(vec![leaf(4), leaf(3), stack(leaves(&[2, 1]))]), false).is_some());
            (area, read(vec![leaf(4), stack(leaves(&[3, 2, 1]))]))
        };
        let given = |w: i64| Some(format!("[con_id={w} workspace=\"^1$\" tiling] fullscreen enable"));
        let (mut area, mut left) = kept("splith", 1);
        (left.root.children[1].fullscreen, left.fullscreen) = (1, true);
        assert_eq!(area.look(&left), given(1));
        for window in [1, 4] {
            let (mut area, mut left) = kept("splitv", window);
            (left.root.children[0].fullscreen, left.fullscreen) = (1, true);
            assert_eq!(area.look(&left), given(window));
        }
    }

    // Sob a tela cheia, o `resize` do lote não acerta a largura: ela se refaz quando a tela cheia acaba, e não se aprende
    #[test]
    fn the_main_width_survives_a_batch_under_a_fullscreen_window() {
        let arranged = |main: i64, id: i64, windows: &[i64], width: i64, full: bool| {
            let mut first = leaf(main);
            first["rect"] = json!({"width": width});
            first["fullscreen_mode"] = json!(full as i64);
            let mut made = stack(leaves(windows));
            made["id"] = json!(id);
            let mut w = used(vec![first, made], &[], &[main, id], main);
            w.root.width = 1000;
            w
        };
        let sent = |width: i64| {
            let mut area = Area::default();
            assert_eq!(area.step(&arranged(2, 800, &[1], width, false), false), None);
            let mut w = used(vec![leaf(3), leaf(2), stack(leaves(&[1]))], &[], &[3, 2, 800], 3);
            w.root.width = 1000;
            assert!(area.step(&w, false).unwrap().contains(&format!("resize set width {width} px")));
            assert_eq!(area.step(&arranged(3, 801, &[2, 1], 1000, true), false), None);
            area
        };
        let mut area = sent(700);
        assert_eq!(
            area.step(&arranged(3, 801, &[2, 1], 250, false), false).as_deref(),
            Some("[con_id=3 workspace=\"^1$\" tiling] resize set width 700 px")
        );
        // Uma vez só; daí em diante a largura que se vê é a do usuário
        assert_eq!(area.step(&arranged(3, 801, &[2, 1], 600, false), false), None);
        assert_eq!(area.main_width, Some((600, 1000)));
        // Já certa, nada se manda
        assert_eq!(sent(700).step(&arranged(3, 801, &[2, 1], 699, false), false), None);
    }

    // Uma tecla entre a leitura e o lote põe a janela em uso mais fundo do que se leu: o lote refaz tudo dentro do que a embrulha.
    // Vista logo atrás dele, essa forma é nossa, e se refaz com os níveis de agora
    #[test]
    fn what_a_batch_left_is_ours_even_with_the_same_windows() {
        for layout in ["tabbed", "stacked"] {
            let tabs = |id: i64, windows: &[i64]| json!({"id": id, "type": "con", "layout": layout, "nodes": leaves(windows), "fullscreen_mode": 0});
            let mut area = Area::default();
            assert_eq!(area.step(&used(vec![leaf(2), tabs(800, &[1])], &[], &[2, 800], 2), false), None);
            assert!(area.step(&used(vec![leaf(3), leaf(2), tabs(800, &[1])], &[], &[3, 2, 800], 3), false).is_some());
            let mut around = tabs(800, &[3]);
            around["nodes"].as_array_mut().unwrap().push(tabs(801, &[2, 1]));
            let left = used(vec![around], &[], &[800], 3);
            assert_eq!(area.look(&left), None);
            let commands = area.step(&left, false).expect("paused");
            assert!(commands.contains("[con_id=3 workspace=\"^1$\" tiling] split none"), "{commands}");
            assert!(commands.ends_with(&format!("layout {}", if layout == "tabbed" { "tabbed" } else { "stacking" })), "{commands}");
        }
    }

    // A pilha ganha outro contêiner em cada lote: conhecido logo, uma tecla em seguida não faz as abas dela passarem por do usuário
    #[test]
    fn a_move_key_right_after_a_batch_does_not_pause() {
        let tabs = |id: i64, windows: &[i64]| json!({"id": id, "type": "con", "layout": "tabbed", "nodes": leaves(windows), "fullscreen_mode": 0});
        let sent = || {
            let mut area = Area::default();
            assert_eq!(area.step(&used(vec![leaf(2), tabs(800, &[1])], &[], &[2, 800], 2), false), None);
            assert!(area.step(&used(vec![leaf(3), leaf(2), tabs(800, &[1])], &[], &[3, 2, 800], 3), false).is_some());
            assert_eq!(area.look(&used(vec![leaf(3), tabs(801, &[2, 1])], &[], &[3, 801], 3)), None);
            area
        };
        // `move right` na principal: entra na pilha
        assert!(sent().step(&used(vec![tabs(801, &[3, 2, 1])], &[], &[801], 3), false).is_some());
        // `move down`: a área passa a splitv, com a pilha embrulhada
        let mut down = used(vec![json!({"id": 900, "type": "con", "layout": "splith", "nodes": [tabs(801, &[2, 1])], "fullscreen_mode": 0}), leaf(3)], &[], &[3, 900], 3);
        down.root.layout = "splitv".into();
        assert!(sent().step(&down, false).is_some());
        // As abas que o usuário põe em volta de tudo depois do lote pausam, como sempre
        let mut around = tabs(802, &[3]);
        around["nodes"].as_array_mut().unwrap().push(tabs(801, &[2, 1]));
        assert_eq!(sent().step(&used(vec![around], &[], &[802], 3), false), None);
    }

    // A flutuante em uso saiu entre a leitura e o lote, que tirou todas as outras da área: o foco vai à usada antes dela
    #[test]
    fn the_focus_comes_back_when_a_floating_window_in_use_left() {
        let sent = || {
            let mut area = Area::default();
            assert_eq!(area.step(&used(vec![leaf(2), stack(leaves(&[1]))], &[9], &[9, 2, 800], 9), false), None);
            assert!(area.step(&used(vec![leaf(3), leaf(2), stack(leaves(&[1]))], &[9], &[9, 3, 2, 800], 9), false).is_some());
            area
        };
        let read = |windows: &[i64], root: bool| {
            let mut made = stack(leaves(&[2, 1]));
            made["id"] = json!(801);
            let mut w = used(vec![leaf(3), made], windows, &[801, 3], if root { 0 } else { 9 });
            w.root.focused = root;
            w
        };
        assert_eq!(sent().look(&read(&[], true)).as_deref(), Some("[con_id=3 workspace=\"^1$\" tiling] focus"));
        assert_eq!(sent().look(&read(&[9], false)), None);
        // O foco chegou à área depois da leitura, e a mantida, a usada por último, saiu: a seguinte
        let mut area = Area::default();
        let mut stacked = stack(leaves(&[1]));
        stacked["focus"] = json!([1]);
        let mut down = used(vec![stacked, leaf(2)], &[], &[2, 800], 0);
        (down.root.layout, down.root.focused) = ("splitv".into(), false);
        assert!(area.step(&down, false).is_some());
        let mut alone = used(leaves(&[1]), &[], &[1], 0);
        alone.root.focused = true;
        assert_eq!(area.look(&alone).as_deref(), Some("[con_id=1 workspace=\"^1$\" tiling] focus"));
        // Escondida: levá-la ao foco traria o usuário de volta; fica para quando ela aparecer
        let mut area = sent();
        let mut away = read(&[], false);
        away.visible = false;
        assert_eq!(area.look(&away), None);
        assert_eq!(area.step(&read(&[], true), false).as_deref(), Some("[con_id=3 workspace=\"^1$\" tiling] focus"));
    }

    // Com a mantida na pilha, ela ainda está ao lado das duas quando a largura se dá, e o Sway a reparte de novo depois: a que
    // ficou se confere logo atrás do lote
    #[test]
    fn a_width_sway_changed_during_the_batch_is_set_again() {
        let sized = |main: i64, windows: &[i64], width: i64| {
            let mut first = leaf(main);
            first["rect"] = json!({"width": width});
            let mut w = used(vec![first, stack(leaves(windows))], &[], &[800, main], windows[0]);
            w.root.width = 1000;
            w
        };
        let again = |width: i64| {
            let mut area = Area::default();
            assert_eq!(area.step(&sized(4, &[3, 2, 1], 700), false), None);
            let mut w = used(vec![stack(leaves(&[3, 2, 1]))], &[], &[800], 3);
            w.root.width = 1000;
            assert!(area.step(&w, false).is_some());
            let back = area.look(&sized(3, &[2, 1], width));
            (back, area)
        };
        let (back, mut area) = again(824);
        assert_eq!(back.as_deref(), Some("[con_id=3 workspace=\"^1$\" tiling] resize set width 700 px"));
        // Daí em diante a largura que se vê é a do usuário
        assert_eq!(area.step(&sized(3, &[2, 1], 600), false), None);
        assert_eq!(area.main_width, Some((600, 1000)));
        assert_eq!(again(701).0, None);
    }

    // A largura a refazer não sobrevive a uma pausa, nem existe quando nenhuma se conhecia
    #[test]
    fn a_width_the_user_gave_later_is_kept() {
        let sized = |nodes: Vec<Value>, width: i64| {
            let mut nodes = nodes;
            nodes[0]["rect"] = json!({"width": width});
            let mut w = used(nodes, &[], &[3], 3);
            w.root.width = 1000;
            w
        };
        let arranged = || vec![leaf(3), stack(leaves(&[2, 1]))];
        let under = |mut w: Workspace| {
            w.fullscreen = true;
            w
        };
        let mut area = Area::default();
        assert!(area.step(&sized(leaves(&[3, 2, 1]), 333), false).is_some());
        assert_eq!(area.look(&under(sized(arranged(), 500))), None);
        assert_eq!(area.step(&sized(arranged(), 500), false), None);
        assert_eq!(area.step(&sized(arranged(), 800), false), None);
        assert_eq!(area.main_width, Some((800, 1000)));

        let mut area = Area::default();
        assert_eq!(area.step(&sized(vec![leaf(2), stack(leaves(&[1]))], 700), false), None);
        assert!(area.step(&sized(vec![leaf(3), leaf(2), stack(leaves(&[1]))], 333), false).is_some());
        assert_eq!(area.look(&under(sized(arranged(), 500))), None);
        let split = vec![json!({"id": 900, "type": "con", "layout": "splitv", "nodes": leaves(&[3, 4]), "fullscreen_mode": 0}), stack(leaves(&[2, 1]))];
        assert_eq!(area.step(&sized(split, 500), false), None);
        assert_eq!(area.step(&sized(arranged(), 500), false), None);
        assert_eq!(area.main_width, Some((500, 1000)));

        // Um nome que não se escreve: nenhum lote saiu, e não há largura a conferir
        let odd = |mut w: Workspace| {
            w.name = "a'b\"c".into();
            w
        };
        assert_eq!(area.step(&odd(sized(vec![leaf(4), leaf(3), stack(leaves(&[2, 1]))], 333)), false), None);
        assert_eq!(area.step(&odd(sized(arranged(), 800)), false), None);
        assert_eq!(area.main_width, Some((800, 1000)));
    }

    // As larguras que o Sway perdeu (0/0) só voltam se a janela sai da área: nenhuma pode ficar, nem a em uso
    #[test]
    fn a_workspace_whose_widths_sway_lost_is_rebuilt_from_scratch() {
        let sized = |node: Value, width: i64| {
            let mut node = node;
            node["rect"] = json!({"width": width});
            node
        };
        let read = |width: i64, layout: &str| {
            let mut made = stack(leaves(&[2, 1]));
            made["layout"] = json!(layout);
            let mut w = used(vec![sized(leaf(3), width), sized(made, width)], &[], &[3, 800], 3);
            w.root.width = 1000;
            w
        };
        let mut area = Area::default();
        assert_eq!(area.step(&read(500, "tabbed"), false), None);
        for _ in 0..TRIES {
            let commands = area.step(&read(-2147483648, "tabbed"), false).unwrap();
            for id in [1, 2, 3] {
                assert!(commands.contains(&format!("[con_id={id} workspace=\"^1$\" tiling] move container to workspace __main_stack")), "{commands}");
            }
            assert!(commands.contains("resize set width 500 px") && commands.contains("layout tabbed"), "{commands}");
            assert!(commands.ends_with("[con_id=3 workspace=\"^1$\" tiling] focus"), "{commands}");
        }
        // Se não voltam, não insiste
        assert_eq!(area.step(&read(-2147483648, "tabbed"), false), None);
        // Nem as abas que o usuário pôs em volta de tudo ficam: assim não se vê janela nenhuma
        let mut area = Area::default();
        let tabs = || {
            let mut w = used(vec![sized(stack(leaves(&[3, 2, 1])), -5)], &[], &[800], 3);
            w.root.children[0].layout = "tabbed".into();
            w
        };
        assert!(area.step(&tabs(), false).is_some());
        // Com uma em tela cheia, espera
        let mut full = read(-5, "splitv");
        full.fullscreen = true;
        assert_eq!(Area::default().step(&full, false), None);
    }

    // A em uso sai da pilha: o Sway dá o foco à usada antes dela ali dentro, e só depois às de fora
    #[test]
    fn the_focus_stays_in_the_stack_when_its_window_leaves() {
        let stacked = |focus: &[i64]| {
            let mut stack = stack(leaves(&[3, 2, 1]));
            stack["focus"] = json!(focus);
            stack
        };
        let look = |nodes: Vec<Value>, floating: &[i64], focus: &[i64], focused: i64| used(nodes, floating, focus, focused);
        let after = |floating: &[i64], focus: &[i64]| {
            let mut area = Area::default();
            // Um `move down` na principal: a área volta a ser arrumada, com o foco na pilha
            let mut w = look(vec![stacked(&[3, 1, 2]), leaf(4)], floating, focus, 3);
            w.root.layout = "splitv".into();
            assert!(area.step(&w, false).is_some());
            area
        };
        let left = |floating: &[i64], focused: i64| look(vec![leaf(4), stack(leaves(&[2, 1]))], floating, &[4, 800], focused);
        let given = |w: i64| Some(format!("[con_id={w} workspace=\"^1$\" tiling] focus"));
        // O `move down` deixa a principal como a última usada da área, com o foco ainda na pilha
        assert_eq!(after(&[], &[4, 800]).step(&left(&[], 0), false), given(1));
        // Nem uma flutuante usada há menos tempo passa à frente das da pilha
        assert_eq!(after(&[9], &[9, 4, 800]).step(&left(&[9], 9), false), given(1));
    }

    // Saiu uma janela no meio do lote e a sobra parece um gesto do usuário (a principal dividida, abas): é refeita
    #[test]
    fn what_a_batch_left_without_a_window_is_not_a_pause() {
        let group = |id: i64, layout: &str, nodes: Vec<Value>| json!({"id": id, "type": "con", "layout": layout, "nodes": nodes, "fullscreen_mode": 0});
        let odd = |windows: &[i64]| vec![group(900, "splitv", leaves(&windows[1..])), leaf(windows[0])];
        let sent = || {
            let mut area = settled(&[5, 4, 3, 2, 1]);
            assert!(step(&mut area, leaves(&[4, 3, 2, 1])).is_some());
            area
        };
        let mut area = sent();
        let commands = plain(&step(&mut area, odd(&[4, 3, 1])).expect("a sobra é refeita"));
        assert_eq!(commands, plain(&rebuild("1", false, &[4, 3, 1], None, None)));
        // Uma vez por lote: vista a forma que ele deixou, a mesma sobra depois dela é do usuário
        assert_eq!(step(&mut area, vec![leaf(4), stack(leaves(&[3, 1]))]), None);
        assert_eq!(step(&mut area, odd(&[4, 3, 1])), None);
        assert_eq!(step(&mut area, odd(&[4, 3, 1])), None);
        // Se nem refeita ela se arruma, não insiste
        let mut area = sent();
        let sent_again = (0..9).filter(|_| step(&mut area, vec![group(900, "tabbed", leaves(&[4, 3, 2, 1]))]).is_some()).count();
        assert_eq!(sent_again, TRIES as usize - 1);
        // Lida arrumada, a sobra acabou, e o split que veio depois é do usuário
        let mut area = sent();
        assert_eq!(step(&mut area, vec![leaf(4), stack(leaves(&[3, 2, 1]))]), None);
        assert_eq!(step(&mut area, vec![group(900, "splitv", leaves(&[4, 6])), stack(leaves(&[3, 2, 1]))]), None);
    }

    // Outra janela abre entre a leitura e o lote, com a pilha empilhada: ela cai dentro da pilha, com outra pilha dentro
    #[test]
    fn two_windows_opening_together_keep_the_layout_of_the_stack() {
        let group = |id: i64, layout: &str, nodes: Vec<Value>| json!({"id": id, "type": "con", "layout": layout, "nodes": nodes, "fullscreen_mode": 0});
        for (layout, wanted) in [("stacked", "stacking"), ("tabbed", "tabbed")] {
            let mut area = Area::default();
            assert_eq!(step(&mut area, vec![leaf(3), group(800, layout, leaves(&[2, 1]))]), None);
            assert!(step(&mut area, vec![leaf(3), leaf(4), group(800, layout, leaves(&[2, 1]))]).is_some());
            let nested = vec![group(901, layout, vec![leaf(4), leaf(5), group(902, layout, leaves(&[3, 2, 1]))])];
            let commands = step(&mut area, nested).expect(layout);
            assert!(commands.ends_with(&format!("layout {wanted}")), "{commands}");
        }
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

    // Com o foco num contêiner (`focus parent`), que o lote desfaz, ele passa para a janela dele, que fica na área. Um
    // `focus parent` solto subiria o foco de outra área, se a janela já tivesse saído desta
    #[test]
    fn the_focus_of_a_container_goes_to_its_window() {
        let mut both = stack(leaves(&[2, 3]));
        both["focused"] = json!(true);
        both["focus"] = json!([2, 3]);
        let nodes = vec![leaf(1), both, leaf(4)];
        let commands = step_all(&mut Areas::new(), &tree(vec![workspace("1", "splith", nodes, vec![])]), &[], false).remove(0);
        assert!(commands.starts_with("[con_id=2 workspace=\"^1$\" tiling] focus; ") && !commands.contains("parent"), "{commands}");
        assert!(!plain(&commands).contains("[con_id=2] move container to workspace"), "{commands}");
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
        assert_eq!(commands, Some(rebuild("1", true, &[1, 2, 3], None, None)));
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

    // A área das janelas presas tem um nome que não se escreve: elas voltam por uma marca numa janela de lá
    #[test]
    fn stuck_windows_come_back_to_a_workspace_whose_name_cannot_be_written() {
        let scratch = || workspace("__main_stack", "splith", leaves(&[7]), vec![]);
        let run_on = |t: &Value| step_all(&mut Areas::new(), t, &[], false).iter().map(|c| plain(c)).collect::<Vec<_>>();
        let run = |shown: Value| run_on(&tree(vec![shown, scratch()]));
        for name in ["a\"'b", "a\\", "caf\u{fffd}"] {
            // Um nome que não é UTF-8 nunca casa com o critério: ali, só o id
            let beside = &step_all(&mut Areas::new(), &tree(vec![workspace(name, "splith", leaves(&[1]), vec![]), scratch()]), &[], false)[0];
            assert_eq!(beside.starts_with("[con_id=1 tiling] mark"), name.contains('\u{fffd}'), "{beside}");
            let by_mark = "[con_id=1] mark --add __main_stack; [con_id=7] move container to mark __main_stack; [con_id=1] unmark __main_stack";
            assert_eq!(run(workspace(name, "splith", vec![con("splitv", leaves(&[1, 2]))], vec![])), [by_mark], "{name}");
            // Vazia, ou só com flutuantes: não há janela que sirva de marca, e resta a área em uso
            let current = ["[con_id=7] move container to workspace current"];
            assert_eq!(run(workspace(name, "splith", vec![], vec![leaf(9)])), current, "{name}");
            // Vazia e em uso, é ela, e não a área à vista noutro monitor
            let mut own = workspace(name, "splith", vec![], vec![]);
            own["focused"] = json!(true);
            let other = json!({"type": "output", "current_workspace": "2", "nodes": [workspace("2", "splith", leaves(&[1]), vec![])]});
            let mut two = tree(vec![own, scratch()]);
            two["nodes"].as_array_mut().unwrap().insert(0, other);
            assert_eq!(run_on(&two), current, "{name}");
        }
    }

    // Mas ela conta como o outro monitor: uma janela arrastada de lá para uma área arrumada não emite evento
    #[test]
    fn a_window_dragged_from_a_workspace_whose_name_cannot_be_written_is_seen() {
        let on = |name: &str, windows: &[i64]| {
            json!({"type": "output", "current_workspace": name, "nodes": [workspace(name, "splith", leaves(windows), vec![])]})
        };
        let two = |a: Value, b: Value| json!({"type": "root", "nodes": [a, b]});
        assert!(armed(&two(on("1", &[1]), on("caf\u{fffd}", &[2])), &[], &Areas::new()));
        assert!(!armed(&two(on("a\"'b", &[1]), on("caf\u{fffd}", &[2])), &[], &Areas::new()));
    }

    // A área de passagem à vista e nenhuma outra que sirva: a janela já está onde o usuário a vê
    #[test]
    fn a_window_in_the_passage_workspace_on_screen_stays_there() {
        let scratch = workspace("__main_stack", "splith", leaves(&[7]), vec![]);
        assert!(step_all(&mut Areas::new(), &tree(vec![scratch]), &[], false).is_empty());
    }

    // Uma área cujo nome não se escreve nunca é arrumada: relê-la a cada 0,5 s não serve de nada
    #[test]
    fn a_workspace_whose_name_cannot_be_written_is_not_reread() {
        for (name, wanted) in [("caf\u{fffd}", false), ("a\"'b", false), ("a\\", false), ("café", true)] {
            assert_eq!(armed(&tree(vec![workspace(name, "splith", leaves(&[1, 2]), vec![])]), &[], &Areas::new()), wanted, "{name}");
        }
    }

    // `move down` numa aba da pilha, com a principal dividida: o Sway embrulha as duas e a área fica em splitv
    #[test]
    fn a_split_in_the_main_area_survives_a_tab_leaving_the_stack() {
        let group = |id: i64, layout: &str, windows: &[i64]| json!({"id": id, "type": "con", "layout": layout, "nodes": leaves(windows), "fullscreen_mode": 0});
        let see = |areas: &mut Areas, layout: &str, nodes: Vec<Value>| {
            let t = tree(vec![workspace("1", layout, nodes, vec![])]);
            (step_all(areas, &t, &[], false), armed(&t, &[], areas))
        };
        let mut areas = Areas::new();
        assert!(see(&mut areas, "splith", vec![leaf(1), group(800, "tabbed", &[2, 3, 4])]).0.is_empty());
        let split = |stack: &[i64]| vec![group(900, "splitv", &[1, 5]), group(800, "tabbed", stack)];
        assert_eq!(see(&mut areas, "splith", split(&[2, 3, 4])), (vec![], false));
        let moved = || vec![con("splith", split(&[2, 4])), leaf(3)];
        assert_eq!(see(&mut areas, "splitv", moved()), (vec![], false));
        assert_eq!(see(&mut areas, "splitv", moved()), (vec![], false));
        // Desfeito o split, a área volta a ser arrumada
        let undone = vec![con("splith", vec![group(900, "splitv", &[1]), group(800, "tabbed", &[2, 4])]), leaf(3)];
        assert_eq!(see(&mut areas, "splitv", undone).0.len(), 1);
    }

    // A janela da pilha passou para a esquerda do split: ele virou a pilha, e a área se arruma
    #[test]
    fn a_split_that_is_no_longer_the_main_area_does_not_pause() {
        let split = || json!({"id": 900, "type": "con", "layout": "splitv", "nodes": leaves(&[2, 3]), "fullscreen_mode": 0});
        let mut area = settled(&[2, 1]);
        assert_eq!(step(&mut area, vec![split(), stack(leaves(&[1]))]), None);
        let mut areas = Areas::from([(50, area)]);
        let moved = vec![leaf(1), split()];
        let mut w = workspace("1", "splith", moved, vec![]);
        w["id"] = json!(50);
        let t = tree(vec![w]);
        assert!(armed(&t, &[], &areas));
        assert_eq!(step_all(&mut areas, &t, &[], false).len(), 1);
    }

    // Fechada toda a pilha, a principal dividida é tudo o que há: arrumada como sempre
    #[test]
    fn a_split_main_area_left_alone_is_arranged() {
        let mut area = settled(&[1, 2]);
        let split = || con("splitv", leaves(&[1, 3]));
        assert_eq!(step(&mut area, vec![split(), stack(leaves(&[2]))]), None);
        assert!(step(&mut area, vec![split()]).is_some());
    }

    // A pilha posta em abas e embrulhada antes da leitura seguinte: as abas são lidas onde ela estiver
    #[test]
    fn the_tabs_of_a_nested_stack_are_kept() {
        for (layout, wanted) in [("tabbed", "tabbed"), ("stacked", "stacking")] {
            let mut area = settled(&[1, 2, 3]);
            let tabs = json!({"id": 800, "type": "con", "layout": layout, "nodes": leaves(&[2, 3]), "fullscreen_mode": 0});
            let commands = step(&mut area, vec![con("splitv", vec![leaf(1), con("splith", vec![tabs])])]).unwrap();
            assert!(commands.ends_with(&format!("layout {wanted}")), "{commands}");
        }
    }

    // Um grupo em abas que o usuário fez dentro da nossa pilha
    #[test]
    fn a_tabbed_group_inside_our_stack_leaves_the_workspace_alone() {
        for layout in ["tabbed", "stacked"] {
            let group = json!({"id": 900, "type": "con", "layout": layout, "nodes": leaves(&[3, 4]), "fullscreen_mode": 0});
            let nodes = || vec![leaf(1), stack(vec![leaf(2), group.clone()])];
            assert_eq!(step(&mut settled(&[1, 2, 3, 4]), nodes()), None, "{layout}");
            assert_eq!(step(&mut Area::default(), nodes()), None, "{layout}");
        }
    }
}
