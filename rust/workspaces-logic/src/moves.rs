//! As janelas de uma tela que saiu ou voltou: que comandos as levam para a área certa sem desfazer o arranjo.
//!
//! O Sway põe o que chega ao lado do que tem o foco, desfaz um grupo levado sozinho para uma área vazia e tira a tela cheia da
//! janela que já estava lá. Por isso: a área de uma tela que continua é sempre renomeada, nunca movida; o que chega vai para
//! uma marca, de trás para a frente, para sair na ordem; e quem perde a tela cheia é quem chega, que a recupera na volta.
use std::collections::{HashMap, HashSet};

use serde_json::Value;

use super::{area_name, area_of, existing, number_of, quotable, Change, Workspace};

/// A marca que diz ao Sway onde pôr uma janela (o "_" a esconde da barra de título).
const MARK: &str = "_swaydesk_workspaces";

/// Uma janela que levamos para outra tela: de onde saiu e onde a pusemos.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Moved {
    screen: String,
    area: u32,
    placed: String,
    /// A janela ou o grupo que estava em tela cheia e a perdeu na mudança
    fullscreen: Option<i64>,
}

/// O que lembramos entre uma mudança e outra. Vazia (o processo reiniciou), nenhuma janela volta sozinha, e só.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Memory(HashMap<i64, Moved>);

/// Uma janela ou um grupo da árvore.
#[derive(Clone, Debug)]
struct Node {
    id: i64,
    fullscreen: bool,
    children: Vec<Node>,
}

impl Node {
    fn read(value: &Value) -> Option<Node> {
        Some(Node {
            id: value.get("id")?.as_i64()?,
            fullscreen: value.get("fullscreen_mode").and_then(Value::as_i64).unwrap_or(0) != 0,
            children: Node::list(value, "nodes"),
        })
    }

    fn list(value: &Value, key: &str) -> Vec<Node> {
        value.get(key).and_then(Value::as_array).into_iter().flatten().filter_map(Node::read).collect()
    }

    fn windows(&self) -> Vec<&Node> {
        if self.children.is_empty() { vec![self] } else { self.children.iter().flat_map(Node::windows).collect() }
    }

    /// O que está em tela cheia dentro dele: uma janela ou um grupo inteiro.
    fn covering(&self) -> Option<&Node> {
        if self.fullscreen { Some(self) } else { self.children.iter().find_map(Node::covering) }
    }

    fn find(&self, id: i64) -> Option<&Node> {
        if self.id == id { Some(self) } else { self.children.iter().find_map(|c| c.find(id)) }
    }

    /// Um grupo de uma janela só vale como ela, e a tela cheia dele também.
    fn core(&self) -> Node {
        match self.children.as_slice() {
            [only] => {
                let inner = only.core();
                Node { fullscreen: self.fullscreen || inner.fullscreen, ..inner }
            }
            _ => self.clone(),
        }
    }

    /// Os dois primeiros itens do grupo mais fundo com mais de uma janela: de preferência um em que elas estão soltas.
    fn pair(&self) -> Option<(&Node, &Node)> {
        fn find<'a>(node: &'a Node, single: &dyn Fn(&Node) -> bool) -> Option<(&'a Node, &'a Node)> {
            match node.children.as_slice() {
                [a, b, ..] if node.children.iter().all(single) => Some((a, b)),
                children => children.iter().find_map(|c| find(c, single)),
            }
        }
        find(self, &|c| c.children.is_empty()).or_else(|| find(self, &|c| c.windows().len() == 1))
    }

    /// Os comandos que soltam a única janela dele: um grupo à volta de cada vez.
    fn unwrap(&self) -> Vec<String> {
        let depth = std::iter::successors(Some(self), |n| n.children.first()).count() - 1;
        vec![format!("[con_id={}] split none", self.windows()[0].id); depth]
    }
}

#[derive(Clone, Debug)]
struct Area {
    name: String,
    layout: String,
    tiled: Vec<Node>,
    floating: Vec<Node>,
    /// As flutuantes fixas: estão sempre na área à vista, e seguem a tela, não uma área
    sticky: Vec<Node>,
}

impl Area {
    fn tops(&self) -> impl Iterator<Item = &Node> {
        self.tiled.iter().chain(&self.floating)
    }

    /// O que cobre a área em tela cheia.
    fn covering(&self) -> impl Iterator<Item = &Node> {
        self.tops().chain(&self.sticky).filter_map(Node::covering)
    }

    fn windows(&self) -> impl Iterator<Item = &Node> {
        self.tops().flat_map(Node::windows)
    }
}

/// Um comando da mudança num grupo que já não existe: a organização automática o refez no meio dela. O mesmo comando, para cada janela
/// que o grupo tinha na `tree` do começo; na marca, só a primeira, onde as outras se juntam. Nada se ele ainda está em `now`: o Sway
/// recusou ou demorou, e soltar as janelas desfaria as abas.
pub fn instead(command: &str, tree: &Value, now: &Value) -> Vec<String> {
    let Some((id, action)) = command.strip_prefix("[con_id=").and_then(|rest| rest.split_once("] ")) else { return Vec::new() };
    let Ok(id) = id.parse() else { return Vec::new() };
    if areas(now).iter().flat_map(Area::tops).any(|top| top.find(id).is_some()) {
        return Vec::new();
    }
    let areas = areas(tree);
    let Some(group) = areas.iter().flat_map(Area::tops).find_map(|top| top.find(id)).filter(|node| !node.children.is_empty()) else { return Vec::new() };
    let count = if action.starts_with("move container to ") { usize::MAX } else { usize::from(action.starts_with("mark ")) };
    let mut out: Vec<String> = group.windows().iter().take(count).map(|window| format!("[con_id={}] {action}", window.id)).collect();
    if action.starts_with("move container to mark ") {
        out.reverse(); // cada uma entra logo depois da marcada
    }
    out
}

/// As áreas da árvore. A do scratchpad não entra.
fn areas(tree: &Value) -> Vec<Area> {
    let nodes = |v: &Value| v.get("nodes").and_then(Value::as_array).cloned().unwrap_or_default();
    nodes(tree)
        .iter()
        .flat_map(nodes)
        .filter(|w| w.get("type").and_then(Value::as_str) == Some("workspace"))
        .filter_map(|w| {
            let name = w.get("name")?.as_str()?.to_string();
            // Uma que já foi fixa e voltou ao mosaico continua com a marca no Sway, sem valer
            let fixed = |n: &&Value| n.get("sticky").and_then(Value::as_bool) == Some(true);
            let (sticky, floating): (Vec<&Value>, Vec<&Value>) =
                w.get("floating_nodes").and_then(Value::as_array).into_iter().flatten().partition(fixed);
            let read = |list: Vec<&Value>| list.into_iter().filter_map(Node::read).collect();
            (!name.starts_with("__i3")).then(|| Area {
                name,
                layout: w.get("layout").and_then(Value::as_str).unwrap_or("splith").to_string(),
                tiled: Node::list(&w, "nodes"),
                floating: read(floating),
                sticky: read(sticky),
            })
        })
        .collect()
}

/// A área `area` do grupo entre as que existem: a que a pessoa nomeou com esse número, ou a nossa. Um nome com aspas não cabe
/// num comando do Sway.
fn place(areas: &[Area], group: usize, area: u32) -> String {
    let name = area_name(group, area);
    let named = |n: &&String| area_of(n).is_none() && quotable(n);
    existing(areas.iter().map(|a| &a.name), &name).filter(named).cloned().unwrap_or(name)
}

/// Uma área cujo arranjo (abas, pilha) é o dela mesma, sem um grupo, perderia as abas ao se juntar a outra: antes de tudo,
/// estes comandos põem as janelas dela num grupo. Depois deles, a árvore muda.
pub fn wraps(change: &Change, tree: &Value) -> Vec<String> {
    let areas = areas(tree);
    let goes = |a: &Area| {
        let (owner, area) = change.owner(&a.name)?;
        let group = change.after.group(owner);
        Some((group.is_some(), place(&areas, group.unwrap_or(0), area)))
    };
    areas
        .iter()
        .filter(|a| a.layout != "splith" && a.tiled.len() > 1)
        .filter(|a| {
            // Só a de uma tela que saiu, e que vai achar outra no destino
            let Some((false, to)) = goes(a) else { return false };
            areas.iter().any(|other| other.name != a.name && other.windows().next().is_some() && goes(other).map_or(other.name == to, |(_, t)| t == to))
        })
        // O `layout` vale para o pai de uma janela, e para o próprio grupo se é um: só uma janela solta serve
        .filter_map(|a| Some((a, a.tiled.iter().find(|n| n.children.is_empty())?)))
        .flat_map(|(a, window)| {
            let layout = if a.layout == "stacked" { "stacking" } else { &a.layout };
            ["splith", layout].map(|l| format!("[con_id={}] layout {l}", window.id))
        })
        .collect()
}

/// Os comandos que levam as janelas de um arranjo para o outro, e a memória nova.
///
/// Cada janela tem um destino: a tela de onde a tiramos, se ela voltou e a janela continua onde a pusemos; senão a
/// tela em que está; e, se essa saiu, a que hospeda, na mesma área.
pub fn plan(change: &Change, tree: &Value, memory: &Memory) -> (Vec<String>, Memory) {
    let mut areas = areas(tree);
    let after = change.after;
    if after.on.is_empty() {
        return (Vec::new(), memory.clone());
    }
    let mut kept = HashMap::new();
    // A janela -> o nome da área de destino, e a tela dela, para lembrar uma tela cheia
    let mut goes: HashMap<i64, String> = HashMap::new();
    let mut homes: HashMap<i64, (String, u32)> = HashMap::new();
    // As que voltam para a tela delas e tinham perdido a tela cheia: (a janela, o que estava em tela cheia, o destino)
    let mut waiting: Vec<(i64, i64, String)> = Vec::new();
    let mut last = Vec::new();
    for area in &areas {
        let name = &area.name;
        for top in &area.sticky {
            follow(change, name, top.id, memory, &mut kept, &mut last);
        }
        // Quem já está em tela cheia não espera por ela
        let covering: HashSet<i64> = area.covering().flat_map(Node::windows).map(|w| w.id).collect();
        for window in area.windows() {
            let ours = memory.0.get(&window.id).filter(|m| m.placed == *name).cloned();
            let ours = ours.map(|m| Moved { fullscreen: m.fullscreen.filter(|_| !covering.contains(&window.id)), ..m });
            let back = ours.as_ref().and_then(|m| Some((m, after.group(&m.screen)?)));
            if let Some((m, group)) = back {
                let to = if number_of(name) == Some((group, m.area)) { name.clone() } else { place(&areas, group, m.area) };
                // Numa área que a pessoa nomeou, só a memória diz que a janela é nossa
                if area_of(&to).is_none() {
                    kept.insert(window.id, Moved { placed: to.clone(), fullscreen: None, ..m.clone() });
                }
                if let Some(node) = m.fullscreen {
                    waiting.push((window.id, node, to.clone()));
                }
                homes.insert(window.id, (m.screen.clone(), m.area));
                goes.insert(window.id, to);
                continue;
            }
            // Numa área que a pessoa nomeou, só mexemos nas que pusemos lá
            let Some((owner, area)) = change.owner(name) else {
                if let Some(m) = ours {
                    kept.insert(window.id, m.clone());
                }
                continue;
            };
            let to = place(&areas, after.group(owner).unwrap_or(0), area);
            if let Some(m) = ours {
                kept.insert(window.id, Moved { placed: to.clone(), ..m.clone() });
            } else if after.group(owner).is_none() || (area_of(&to).is_none() && to != *name) {
                kept.insert(window.id, Moved { screen: owner.to_string(), area, placed: to.clone(), fullscreen: None });
            }
            homes.insert(window.id, (owner.to_string(), area));
            goes.insert(window.id, to);
        }
    }
    // As fixas que voltam com a tela delas, e o grupo dela: a área em que estão pode ir inteira
    let back = |top: &Node| Some((top.id, after.group(&memory.0.get(&top.id)?.screen)?));
    let sticky: HashMap<i64, usize> = areas.iter().flat_map(|a| &a.sticky).filter_map(back).collect();
    let mut out = renames(change, &mut areas, &goes, &sticky);
    let mut full: HashSet<String> = areas
        .iter()
        .filter(|a| a.covering().any(|c| c.windows().iter().any(|w| goes.get(&w.id).is_none_or(|to| *to == a.name))))
        .map(|a| a.name.clone())
        .collect();
    // De cada destino, o que chega: em grupos inteiros quando o grupo vai todo para lá
    let mut dests: Vec<(String, Vec<Node>, Vec<Node>)> = Vec::new();
    for area in &areas {
        for (tops, floats) in [(&area.tiled, false), (&area.floating, true)] {
            for (dest, unit) in units(tops, &area.name, &goes) {
                let i = dests.iter().position(|(d, ..)| *d == dest).unwrap_or_else(|| {
                    dests.push((dest, Vec::new(), Vec::new()));
                    dests.len() - 1
                });
                if floats { dests[i].2.push(unit) } else { dests[i].1.push(unit) }
            }
        }
    }
    let mut enable: Vec<(i64, i64, String)> = Vec::new();
    for (dest, tiled, floating) in &dests {
        for unit in tiled.iter().chain(floating) {
            if let Some(node) = unit.covering() {
                out.push(format!("[con_id={}] fullscreen disable", node.id));
                enable.push((node.windows()[0].id, node.id, dest.clone()));
            }
        }
        let stays = |n: &Node| n.windows().iter().all(|w| goes.get(&w.id).is_none_or(|to| to == dest));
        let there = areas.iter().find(|a| a.name == *dest);
        arrange(dest, tiled, there.map_or(&[], |a| &a.tiled), stays, &mut out);
        out.extend(floating.iter().map(|unit| format!("[con_id={}] move container to workspace \"{dest}\"", unit.id)));
    }
    // Com tudo no lugar, a tela cheia de quem chegou com ela e de quem a esperava. Coberta por outra, fica lembrada
    // Um grupo que esperava só vale se foi inteiro: um que ganhou outra janela ficou na outra tela
    let whole = |node: i64, dest: &String| {
        let found = areas.iter().flat_map(Area::tops).find_map(|n| n.find(node))?;
        found.windows().iter().all(|w| goes.get(&w.id) == Some(dest)).then(|| found.core().id)
    };
    enable.extend(waiting.into_iter().filter_map(|(window, node, dest)| Some((window, whole(node, &dest)?, dest))));
    for (window, node, dest) in enable {
        if full.insert(dest.clone()) {
            out.push(format!("[con_id={node}] fullscreen enable"));
        } else if let Some((screen, area)) = homes.get(&window) {
            let new = Moved { screen: screen.clone(), area: *area, placed: dest, fullscreen: None };
            kept.entry(window).or_insert(new).fullscreen = Some(node);
        }
    }
    out.extend(last);
    (out, Memory(kept))
}

/// Uma janela flutuante fixa: segue a tela dela. A da tela que saiu foi para outra, numa área escondida, e fixá-la de novo a põe
/// na que está à vista.
fn follow(change: &Change, name: &str, id: i64, memory: &Memory, kept: &mut HashMap<i64, Moved>, out: &mut Vec<String>) {
    let after = change.after;
    let output = |screen: &str| after.on.iter().find(|(k, _)| k == screen).map(|(_, name)| name.as_str()).filter(|n| quotable(n));
    if let Some(m) = memory.0.get(&id) {
        if let Some(name) = output(&m.screen) {
            out.push(format!("[con_id={id}] move container to output \"{name}\""));
            return;
        }
        kept.insert(id, m.clone());
    } else if let Some((owner, area)) = change.owner(name) {
        if after.group(owner).is_none() {
            kept.insert(id, Moved { screen: owner.to_string(), area, placed: String::new(), fullscreen: None });
        }
    }
    if change.before.on.iter().any(|(k, _)| after.group(k).is_none()) {
        out.push(format!("[con_id={id}] sticky enable"));
    }
}

/// Uma fixa numa área escondida: o Sway só a leva junto quando se troca de área, e a tela pode ter mudado de outro jeito. Fixá-la
/// de novo a põe na que está à vista.
pub fn unhide(tree: &Value, now: &[Workspace]) -> Vec<String> {
    let hidden = |name: &String| now.iter().any(|w| w.name == *name && !w.visible);
    areas(tree).iter().filter(|a| hidden(&a.name)).flat_map(|a| &a.sticky).map(|n| format!("[con_id={}] sticky enable", n.id)).collect()
}

/// Renomear uma área guarda tudo: os grupos, os tamanhos, a tela cheia. Vale para as de uma tela que continua com outro número, e
/// para a que vai inteira para um nome livre. As que estão no caminho saem dele com um nome provisório, e as janelas delas vão
/// depois. Uma que a pessoa nomeou não perde o nome.
fn renames(change: &Change, areas: &mut [Area], goes: &HashMap<i64, String>, sticky: &HashMap<i64, usize>) -> Vec<String> {
    let names: Vec<String> = areas.iter().map(|a| a.name.clone()).collect();
    let mut taken: HashSet<String> = HashSet::new();
    let mut new: Vec<Option<String>> = vec![None; areas.len()];
    // As telas que continuam escolhem antes das que saíram
    for staying in [true, false] {
        for (i, area) in areas.iter().enumerate() {
            let Some((owner, number)) = change.owner(&area.name) else { continue };
            let after = change.after;
            let mut dests = area.windows().map(|w| goes.get(&w.id));
            if after.group(owner).is_some() != staying {
                continue;
            }
            let own = || place(areas, after.group(owner).unwrap_or(0), number);
            let to = match dests.next().flatten() {
                // Inteira para outra tela só se não tem uma fixa que fica
                Some(first) if (!staying || area.sticky.iter().all(|s| area_of(first).is_some_and(|(g, _)| sticky.get(&s.id) == Some(&g)))) && dests.all(|d| d == Some(first)) => first.clone(),
                Some(_) => own(),
                // Sem janelas, ou só com uma fixa
                None if staying => own(),
                None => continue,
            };
            if area_of(&to).is_some() && taken.insert(to.clone()) {
                new[i] = Some(to);
            }
        }
    }
    let mut out = Vec::new();
    let rename = |from: &str, to: &str| format!("rename workspace \"{from}\" to \"{to}\"");
    // No caminho: o nome é o novo de outra
    for (i, area) in areas.iter_mut().enumerate() {
        let wanted = new.iter().enumerate().any(|(j, to)| j != i && to.as_ref() == Some(&names[i]));
        if wanted && new[i].as_ref() != Some(&names[i]) {
            area.name = format!("_{}", names[i]);
            out.push(rename(&names[i], &area.name));
        }
    }
    for (area, to) in areas.iter_mut().zip(new) {
        if let Some(to) = to.filter(|to| *to != area.name) {
            out.push(rename(&area.name, &to));
            area.name = to;
        }
    }
    out
}

/// O que sai da área, com o destino: um grupo que vai todo para o mesmo lugar vai inteiro.
fn units(tops: &[Node], name: &str, goes: &HashMap<i64, String>) -> Vec<(String, Node)> {
    let mut out = Vec::new();
    for node in tops {
        let windows = node.windows();
        let to = |w: &Node| goes.get(&w.id).cloned();
        let first = to(windows[0]);
        if windows.iter().all(|w| to(w) == first) {
            out.extend(first.filter(|dest| dest != name).map(|dest| (dest, node.core())));
        } else {
            out.extend(units(&node.children, name, goes));
        }
    }
    out
}

/// Põe os grupos `units` na área `dest`, na ordem, depois do que já está nela (`there`, só o que `stays`).
///
/// Só uma janela solta serve de referência: o que vai para a marca de uma janela fica logo depois dela, e o que vai para a de
/// um grupo entra nele.
fn arrange(dest: &str, units: &[Node], there: &[Node], stays: impl Fn(&Node) -> bool, out: &mut Vec<String>) {
    let to_area = |id: i64| format!("[con_id={id}] move container to workspace \"{dest}\"");
    let mark = |id: i64| format!("[con_id={id}] mark --add {MARK}");
    let to_mark = |id: i64| format!("[con_id={id}] move container to mark {MARK}");
    let swap = |a: i64, b: i64| format!("[con_id={a}] swap container with con_id {b}");
    if units.is_empty() {
        return;
    }
    // A última janela que fica: a solta ou, se a área é um grupo só, a de dentro dele
    let loose = there.iter().rev().find(|n| n.children.is_empty() && stays(n));
    let anchor = loose.or_else(|| there.iter().rev().flat_map(|n| n.windows().into_iter().rev()).find(|w| stays(w)));
    if let Some(anchor) = anchor {
        out.push(mark(anchor.id));
        out.extend(units.iter().rev().map(|u| to_mark(u.id)));
    } else if let Some(i) = units.iter().position(|u| u.children.is_empty()) {
        // Uma área vazia: a primeira janela solta abre o caminho, e depois troca de lugar com o que vinha antes dela
        out.push(to_area(units[i].id));
        if units.len() == 1 {
            return;
        }
        out.push(mark(units[i].id));
        out.extend(units.iter().enumerate().rev().filter(|(j, _)| *j != i).map(|(_, u)| to_mark(u.id)));
        out.extend(units[..i].iter().map(|u| swap(units[i].id, u.id)));
    } else if let Some((x, next)) = units.iter().find_map(Node::pair) {
        // Só grupos: uma janela sai do dela, abre o caminho e volta ao lugar. Sozinho numa área vazia, o grupo se desfaria
        out.extend(x.unwrap().into_iter().chain(next.unwrap()));
        let (x, next) = (x.windows()[0].id, next.windows()[0].id);
        out.extend([to_area(x), mark(x)]);
        out.extend(units.iter().rev().map(|u| to_mark(u.id)));
        out.extend([mark(next), to_mark(x), swap(x, next)]);
    }
    out.push(format!("unmark {MARK}"));
}
