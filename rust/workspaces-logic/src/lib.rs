//! Áreas de trabalho separadas por monitor: a lógica, sem o Sway.
//!
//! As áreas do Sway são globais. Aqui cada tela ganha as suas, de 1 a 9: a primeira usa os nomes simples ("3") e as
//! outras um prefixo ("13:3", "23:3"), que a barra não mostra. A ordem das telas (`Screens`) vale pela sessão inteira:
//! mudar uma de lugar, ou plugar outra, não renumera nada.
//!
//! Quem usa os nomes simples é sempre a primeira tela *ligada*: com uma tela só, qualquer que seja, tudo é 1 a 9, e os
//! atalhos e regras da pessoa valem. Quando uma tela sai, as janelas dela entram na área de mesmo número da que hospeda;
//! quando volta, voltam as que continuam onde as pusemos (`plan`). As outras ficam na tela em que estão.
use std::collections::{HashMap, HashSet};

use serde_json::{json, Value};

mod moves;
pub use moves::{instead, plan, unhide, wraps, Memory};
mod usage;
pub use usage::{Usage, PAUSE};

/// Uma saída do Sway.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Output {
    pub name: String,
    /// Marca, modelo e série, como o Sway os escreve ("Unknown" no que falta)
    pub identity: String,
    /// A identidade como um `workspace N output` a compara, sem arrumar nada; None sem número de série (outra tela igual teria a
    /// mesma) ou quando não cabe num comando
    pub pin: Option<String>,
    pub active: bool,
    pub x: i64,
}

impl Output {
    /// Uma tela de notebook
    fn internal(&self) -> bool {
        ["eDP", "LVDS", "DSI"].iter().any(|kind| self.name.starts_with(kind))
    }
}

/// As saídas do `swaymsg -t get_outputs`.
pub fn outputs(value: &Value) -> Vec<Output> {
    let raw = |o: &Value, key: &str| o.get(key).and_then(Value::as_str).unwrap_or("Unknown").to_string();
    let text = |o: &Value, key: &str| o.get(key).and_then(Value::as_str).map(str::trim).filter(|t| !t.is_empty()).unwrap_or("Unknown").to_string();
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|o| {
            Some(Output {
                name: o.get("name")?.as_str()?.to_string(),
                identity: format!("{} {} {}", text(o, "make"), text(o, "model"), text(o, "serial")),
                pin: Some(format!("{} {} {}", raw(o, "make"), raw(o, "model"), raw(o, "serial")))
                    .filter(|id| text(o, "serial") != "Unknown" && quotable(id)),
                active: o.get("active").and_then(Value::as_bool).unwrap_or(false),
                x: o.pointer("/rect/x").and_then(Value::as_i64).unwrap_or(0),
            })
        })
        .collect()
}

/// A primeira tela: a do `primary_monitor` (o nome da saída ou a identidade), a interna, a lembrada de outra sessão ou a
/// mais à esquerda. Só entre as ligadas: um `primary_monitor` desligado não conta. `remembered`: uma por linha, e vale a
/// primeira ligada.
pub fn first<'a>(all: &'a [Output], primary: Option<&str>, remembered: Option<&str>) -> Option<&'a Output> {
    let on = || all.iter().filter(|o| o.active);
    let named = |wanted: &str| on().find(|o| o.name == wanted || o.identity == wanted);
    primary
        .and_then(named)
        .or_else(|| on().find(|o| o.internal()))
        .or_else(|| remembered.and_then(|list| list.lines().find_map(|line| named(line.trim()))))
        .or_else(|| on().min_by_key(|o| o.x))
}

/// Onde fica a primeira tela da primeira vez, na pasta de estado: arrastar um monitor para a esquerda não a troca.
pub const FIRST_FILE: &str = "workspaces-first-monitor";

/// Como guardar a primeira tela para a próxima sessão, para o `remembered`: a identidade ou, se outra tela tem a mesma, o
/// nome da saída.
pub fn label(output: &Output, all: &[Output]) -> String {
    let twin = all.iter().any(|o| o.identity == output.identity && o.name != output.name);
    if twin { output.name.clone() } else { output.identity.clone() }
}

/// As telas a lembrar, com a que usa agora os números simples no fim, ou None se uma das lembradas está ligada. Uma trocada por
/// outra não deixa a escolha solta, e uma que só estava desligada continua na frente.
pub fn remember(all: &[Output], now: &Screens, remembered: Option<&str>) -> Option<String> {
    let known = |line: &str| all.iter().any(|o| o.active && (o.name == line || o.identity == line));
    let list = remembered.unwrap_or_default();
    if list.lines().any(|line| known(line.trim())) {
        return None;
    }
    let (_, name) = now.on.first()?;
    let new = label(all.iter().find(|o| o.name == *name)?, all);
    Some(list.lines().map(str::trim).filter(|l| !l.is_empty()).chain([new.as_str()]).collect::<Vec<_>>().join("\n"))
}

/// O nome da área `area` (1 a 9) do grupo: o 0 usa o número simples.
pub fn area_name(group: usize, area: u32) -> String {
    if group == 0 { area.to_string() } else { format!("{group}{area}:{area}") }
}

/// O grupo e a área de um nome nosso, exato. As áreas que a pessoa criou ("web", "3: web", "14") não são: não mudam de nome,
/// e as janelas delas não são levadas.
pub fn area_of(name: &str) -> Option<(usize, u32)> {
    number_of(name).filter(|(group, area)| area_name(*group, *area) == name)
}

/// O grupo e a área pelo número, como o Sway acha uma área no `workspace number`: o "3: web" é a 3. Para andar entre elas.
fn number_of(name: &str) -> Option<(usize, u32)> {
    let digits = name.split(':').next()?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let number: usize = digits.parse().ok()?;
    let area = u32::try_from(number % 10).ok()?;
    (area != 0).then_some((number / 10, area))
}

/// As telas da sessão, na ordem dos grupos, e as ligadas agora.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Screens {
    order: Vec<String>,
    /// Como fixar uma área em cada tela, na mesma ordem: a identidade no Sway ou, sem uma só dela, a última saída
    pins: Vec<String>,
    /// (a tela, o nome da saída), na ordem dos grupos
    on: Vec<(String, String)>,
}

impl Screens {
    /// Depois de uma mudança nas saídas. Quem já tinha um lugar fica nele; as novas entram no fim, a primeira antes.
    /// Sem nenhuma ligada, nada muda: é o meio de uma troca.
    pub fn update(&self, all: &[Output], primary: Option<&str>, remembered: Option<&str>) -> Screens {
        let mut new: Vec<&Output> = all.iter().filter(|o| o.active).collect();
        if new.is_empty() {
            return self.clone();
        }
        let first = first(all, primary, remembered).map(|o| o.name.clone());
        new.sort_by_key(|o| (Some(&o.name) != first.as_ref(), o.x));
        // Uma tela é lembrada pela identidade, que não muda com a porta. Só a porta separa duas iguais sem série: a
        // segunda é lembrada pelo nome da saída, e continua assim quando a outra sai
        let (mut order, mut pins) = (self.order.clone(), self.pins.clone());
        let mut on: Vec<(String, String)> = Vec::new();
        // As que continuam ligadas na mesma saída ficam com a chave que têm; as outras escolhem depois delas
        let stays = |o: &Output| self.on.iter().find(|(k, name)| *name == o.name && (*k == o.name || *k == o.identity));
        for output in new.iter().filter(|o| stays(o).is_some()).chain(new.iter().filter(|o| stays(o).is_none())) {
            let taken = |key: &str| on.iter().any(|(k, _)| k == key);
            let key = match stays(output) {
                Some((key, _)) => key.clone(),
                None if order.contains(&output.name) || taken(&output.identity) => output.name.clone(),
                None if output.identity.starts_with("Unknown Unknown") => output.name.clone(),
                None => output.identity.clone(),
            };
            let twin = all.iter().any(|o| o.identity == output.identity && o.name != output.name);
            let pin = output.pin.clone().filter(|_| !twin).unwrap_or_else(|| output.name.clone());
            match order.iter().position(|k| *k == key) {
                Some(place) => pins[place] = pin,
                None => {
                    order.push(key.clone());
                    pins.push(pin);
                }
            }
            on.push((key, output.name.clone()));
        }
        on.sort_by_key(|(key, _)| order.iter().position(|k| k == key));
        Screens { order, pins, on }
    }

    /// O grupo que a tela usa agora: a primeira ligada usa o 0, as outras o do lugar delas.
    fn group(&self, screen: &str) -> Option<usize> {
        if self.on.first().is_some_and(|(k, _)| k == screen) {
            return Some(0);
        }
        self.on.iter().any(|(k, _)| k == screen).then(|| self.order.iter().position(|k| k == screen))?
    }

    /// A tela que usa o grupo agora.
    fn owner(&self, group: usize) -> Option<&str> {
        self.on.iter().map(|(k, _)| k.as_str()).find(|k| self.group(k) == Some(group))
    }

    /// A tela da saída.
    pub fn screen(&self, output: &str) -> Option<&str> {
        self.on.iter().find(|(_, name)| name == output).map(|(k, _)| k.as_str())
    }

    /// A saída em que a tela está ligada.
    pub fn output(&self, screen: &str) -> Option<&str> {
        self.on.iter().find(|(k, _)| k == screen).map(|(_, name)| name.as_str())
    }

    /// A saída, ligada, ainda é da tela que conhecemos nela, e não de outro monitor na mesma porta.
    pub fn still(&self, all: &[Output], output: &str) -> bool {
        self.screen(output).is_some_and(|k| self.update(all, None, None).screen(output) == Some(k))
    }

    /// O grupo da saída, para os atalhos: Super+3 nela é a `area_name(grupo, 3)`.
    pub fn group_of_output(&self, output: &str) -> usize {
        self.screen(output).and_then(|k| self.group(k)).unwrap_or(0)
    }

    /// (o nome da saída, o grupo) de cada tela ligada, para a barra e para fixar as áreas.
    pub fn groups(&self) -> Vec<(String, usize)> {
        self.on.iter().map(|(k, name)| (name.clone(), self.group(k).unwrap_or(0))).collect()
    }

    /// Só uma tela até agora nesta sessão: tudo fica como no Sway.
    pub fn alone(&self) -> bool {
        self.order.len() < 2
    }

    /// As linhas que fixam cada área na tela dela: a área nasce nela de onde quer que se peça. O Sway soma as saídas de cada
    /// linha nova às anteriores e usa a primeira ligada: as de números simples, que são da primeira tela ligada, levam todas
    /// as telas, na ordem.
    pub fn pins(&self) -> Vec<String> {
        let safe: Vec<(usize, &String)> = self.pins.iter().enumerate().filter(|(_, id)| quotable(id)).collect();
        if safe.is_empty() {
            return Vec::new();
        }
        let every: String = safe.iter().map(|(_, id)| format!(" \"{id}\"")).collect();
        let plain = (1..=9).map(|area| format!("workspace \"{area}\" output{every}"));
        let others = safe.iter().filter(|(place, _)| *place > 0);
        plain.chain(others.flat_map(|(place, id)| (1..=9).map(move |area| format!("workspace \"{}\" output \"{id}\"", area_name(*place, area))))).collect()
    }

    /// As ligadas são as mesmas (a ordem dos grupos não muda sozinha).
    pub fn same_on(&self, other: &Screens) -> bool {
        self.on == other.on
    }
}

/// O arquivo do serviço, um por sessão do Sway (`sock`: o SWAYSOCK), na pasta `runtime`.
pub fn state_file(runtime: &std::path::Path, sock: &str) -> std::path::PathBuf {
    let name = std::path::Path::new(sock).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    runtime.join(format!("swaydesk-workspaces-{name}.json"))
}

/// O `persistent-workspaces` da Waybar: as áreas de 1 a 9 de cada tela, só na barra dela. None sem os grupos.
pub fn persistent(groups: &[(String, usize)]) -> Option<Value> {
    let areas = groups.iter().flat_map(|(output, group)| (1..=9).map(move |area| (area_name(*group, area), json!([output]))));
    (!groups.is_empty()).then(|| Value::Object(areas.collect()))
}

/// O arquivo que o serviço deixa para os atalhos e a barra: que grupo cada saída usa.
pub fn state(groups: &[(String, usize)]) -> String {
    let list: Vec<Value> = groups.iter().map(|(output, group)| json!({"output": output, "group": group})).collect();
    json!({ "groups": list }).to_string()
}

/// O mesmo, com o arranjo, as áreas levadas para outra tela (`away`) e a sessão do Sway: o serviço que cai e reabre continua dele. No
/// meio de uma mudança, também o arranjo de antes.
pub fn state_of(groups: &[(String, usize)], screens: &Screens, before: Option<&Screens>, away: &HashMap<String, String>, session: &str) -> String {
    let list: Vec<Value> = groups.iter().map(|(output, group)| json!({"output": output, "group": group})).collect();
    let arrangement = |s: &Screens| json!({ "order": s.order, "pins": s.pins, "on": s.on });
    json!({ "groups": list, "session": session, "screens": arrangement(screens), "before": before.map(arrangement), "away": away }).to_string()
}

/// De onde o serviço que reabre continua.
#[derive(Clone, Debug, PartialEq)]
pub struct Saved {
    pub screens: Screens,
    pub away: HashMap<String, String>,
    /// Ele caiu no meio de uma mudança
    pub halfway: bool,
}

impl Saved {
    /// Desfaz os nomes que a mudança deixou no meio: as que ela pôs de lado (`_3`) voltam ao nome delas, e um "4" simples numa tela
    /// que não é a primeira volta a ser dela. Uma que a pessoa levou fica com o nome.
    pub fn recover(&self, now: &[Workspace]) -> Vec<String> {
        if !self.halfway || self.screens.alone() {
            return Vec::new();
        }
        let ours: Vec<Workspace> = now.iter().filter(|w| self.away.get(&w.name) != Some(&w.output)).cloned().collect();
        let aside = now.iter().filter_map(|w| w.name.strip_prefix('_').filter(|name| area_of(name).is_some()).map(|name| rename(&w.name, name)));
        adopt(&self.screens.groups(), &ours).into_iter().chain(aside).collect()
    }
}

/// O que o arquivo diz, se é desta sessão: numa nova, a ordem das telas se escolhe outra vez. De uma queda no meio de uma mudança em que
/// uma tela saía, o arranjo é o de antes, e a mudança se refaz; se uma voltava, o novo: as janelas que já voltaram ficam onde estão.
pub fn saved(text: &str, session: &str) -> Option<Saved> {
    let value: Value = serde_json::from_str(text).ok()?;
    if session.is_empty() || value.get("session")?.as_str()? != session {
        return None;
    }
    let screens = arrangement_of(value.get("screens")?)?;
    let place = |(name, output): (&String, &Value)| Some((name.clone(), output.as_str()?.to_string()));
    let away = value.get("away")?.as_object()?.iter().map(place).collect::<Option<HashMap<_, _>>>()?;
    let Some(before) = value.get("before").filter(|v| !v.is_null()) else { return Some(Saved { screens, away, halfway: false }) };
    let before = arrangement_of(before)?;
    let leaving = before.on.iter().any(|(k, _)| !screens.on.iter().any(|(new, _)| new == k));
    Some(Saved { screens: if leaving { before } else { screens }, away, halfway: true })
}

fn arrangement_of(value: &Value) -> Option<Screens> {
    let texts = |v: &Value| v.as_array()?.iter().map(|t| Some(t.as_str()?.to_string())).collect::<Option<Vec<String>>>();
    let (order, pins) = (texts(value.get("order")?)?, texts(value.get("pins")?)?);
    let on = value.get("on")?.as_array()?.iter().map(|pair| <[String; 2]>::try_from(texts(pair)?).ok().map(|[k, name]| (k, name)));
    let on = on.collect::<Option<Vec<_>>>()?;
    let sound = order.len() == pins.len() && !on.is_empty() && on.iter().all(|(k, _)| order.contains(k));
    sound.then_some(Screens { order, pins, on })
}

/// O nome de uma área como a pessoa a vê: a "13:3" é a 3. Os nomes que ela deu ficam.
pub fn shown(name: &str) -> String {
    area_of(name).map_or_else(|| name.to_string(), |(_, area)| area.to_string())
}

/// Os grupos do arquivo; vazio (sem o serviço, ou desligado) é o Sway de sempre.
pub fn groups_of(text: &str) -> Vec<(String, usize)> {
    let value: Value = serde_json::from_str(text).unwrap_or_default();
    let list = value.get("groups").and_then(Value::as_array).cloned().unwrap_or_default();
    list.iter().filter_map(|g| Some((g.get("output")?.as_str()?.to_string(), usize::try_from(g.get("group")?.as_u64()?).ok()?))).collect()
}

/// O arquivo quando a pessoa já prende áreas a saídas: sem grupos (o Sway de sempre), e com o motivo, para os Ajustes.
pub fn state_pinned() -> String {
    json!({ "groups": [], "pinned": true }).to_string()
}

pub fn pinned(text: &str) -> bool {
    serde_json::from_str::<Value>(text).is_ok_and(|v| v.get("pinned").and_then(Value::as_bool) == Some(true))
}

/// Uma área de trabalho do `swaymsg -t get_workspaces`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Workspace {
    pub name: String,
    pub output: String,
    pub visible: bool,
    pub focused: bool,
    /// Uma janela dela pede atenção
    pub urgent: bool,
    /// Sem janelas
    pub empty: bool,
    /// O que está direto na área: janelas e grupos
    pub tops: Vec<i64>,
}

pub fn workspaces(value: &Value) -> Vec<Workspace> {
    let on = |w: &Value, key: &str| w.get(key).and_then(Value::as_bool).unwrap_or(false);
    let none = |w: &Value, key: &str| w.get(key).and_then(Value::as_array).is_none_or(|list| list.is_empty());
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|w| {
            Some(Workspace {
                name: w.get("name")?.as_str()?.to_string(),
                output: w.get("output")?.as_str()?.to_string(),
                visible: on(w, "visible"),
                focused: on(w, "focused"),
                urgent: on(w, "urgent"),
                empty: none(w, "focus"),
                tops: w.get("focus").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_i64).collect(),
            })
        })
        .collect()
}

/// A área que o `workspace number` acha para o nome `wanted`: ela, ou uma que a pessoa nomeou com o mesmo número ("3: web").
/// Um segundo "3" ao lado dessa ficaria fora do alcance do Super+3. Só na primeira tela: os nomes das outras são sempre os
/// nossos, e um "13" da pessoa pode estar em qualquer tela.
pub fn existing<'a>(names: impl IntoIterator<Item = &'a String> + Clone, wanted: &str) -> Option<&'a String> {
    let number = number_of(wanted).filter(|(group, _)| *group == 0);
    names.clone().into_iter().find(|n| *n == wanted).or_else(|| names.into_iter().find(|n| number.is_some() && number_of(n) == number))
}

/// O que tem o foco na árvore: uma janela, um grupo ou uma área vazia. Pela ordem de foco de cada nó, e não pelo `focused`: com a
/// tela bloqueada ou um menu aberto, o Sway não marca nenhum, mas a ordem fica.
pub fn focused(tree: &Value) -> Option<i64> {
    let first = tree.get("focus").and_then(Value::as_array).and_then(|order| order.first());
    let child = first.and_then(|id| ["nodes", "floating_nodes"].iter().filter_map(|key| tree.get(key)?.as_array()).flatten().find(|n| n.get("id") == Some(id)));
    child.map_or_else(|| tree.get("id")?.as_i64(), focused)
}

fn children(tree: &Value) -> impl Iterator<Item = &Value> {
    ["nodes", "floating_nodes"].into_iter().filter_map(|key| tree.get(key)?.as_array()).flatten()
}

/// O nó da área `name`, em qualquer tela.
pub fn area_in<'a>(tree: &'a Value, name: &str) -> Option<&'a Value> {
    children(tree).flat_map(children).find(|n| n.get("type").and_then(Value::as_str) == Some("workspace") && n.get("name").and_then(Value::as_str) == Some(name))
}

/// Alguma janela ou área tem o teclado. Com a tela bloqueada, ou um menu aberto, nenhuma tem.
pub fn has_keyboard(tree: &Value) -> bool {
    tree.get("focused").and_then(Value::as_bool) == Some(true) || children(tree).any(has_keyboard)
}

/// (a saída, a área) em que o nó está, se é uma área ou algo dentro dela.
pub fn home_of(tree: &Value, id: i64) -> Option<(String, String)> {
    let name = |n: &Value| n.get("name").and_then(Value::as_str).map(str::to_string);
    children(tree).find_map(|o| children(o).find(|w| ids(w).contains(&id)).and_then(|w| Some((name(o)?, name(w)?))))
}

/// O nó da saída `name`.
pub fn output_in<'a>(tree: &'a Value, name: &str) -> Option<&'a Value> {
    children(tree).find(|n| n.get("name").and_then(Value::as_str) == Some(name))
}

/// Outra coisa na área, que não tem a janela `id` dentro, está em tela cheia.
pub fn covered(area: &Value, id: i64) -> bool {
    let full = |n: &Value| n.get("fullscreen_mode").and_then(Value::as_i64).unwrap_or(0) != 0;
    children(area).any(|n| (full(n) && !ids(n).contains(&id)) || covered(n, id))
}

/// Os nós da árvore: janelas, grupos, áreas e telas.
pub fn ids(tree: &Value) -> HashSet<i64> {
    children(tree).flat_map(ids).chain(tree.get("id").and_then(Value::as_i64)).collect()
}

/// O nó é uma área, e não uma janela.
pub fn is_area(tree: &Value, id: i64) -> bool {
    children(tree).flat_map(children).any(|n| n.get("id").and_then(Value::as_i64) == Some(id))
}

/// O nome cabe entre aspas num comando do Sway (que também troca os `$variável`).
pub fn quotable(name: &str) -> bool {
    !name.is_empty() && !name.contains(['"', '\\', '$']) && !name.contains(char::is_control)
}

fn rename(from: &str, to: &str) -> String {
    format!("rename workspace \"{from}\" to \"{to}\"")
}

/// Os nomes de um comando do `rename`: o antigo e o novo.
pub fn renaming(command: &str) -> Option<(&str, &str)> {
    command.strip_prefix("rename workspace \"")?.strip_suffix('"')?.split_once("\" to \"")
}

/// O que está direto na área, na ordem da tela: janelas e grupos.
pub fn tops(area: &Value) -> Vec<i64> {
    children(area).filter_map(|n| n.get("id")?.as_i64()).collect()
}

/// Ao ligar (no login ou no meio da sessão), as áreas de cada tela ganham o nome do grupo dela. Uma tela que só tem uma
/// área vazia, a que o Sway cria ao ligá-la, começa na 1.
pub fn adopt(groups: &[(String, usize)], now: &[Workspace]) -> Vec<String> {
    let mut names: Vec<String> = now.iter().map(|w| w.name.clone()).collect();
    let mut out = Vec::new();
    let group_of = |w: &Workspace| groups.iter().find(|(output, _)| *output == w.output).map(|(_, group)| *group);
    // A primeira tela por último: as outras deixam livres os números simples (no login, o "1" pode ter nascido na segunda)
    let mut order: Vec<&Workspace> = now.iter().collect();
    order.sort_by_key(|w| std::cmp::Reverse(group_of(w)));
    for w in order {
        let Some(group) = group_of(w) else { continue };
        let Some((0, area)) = area_of(&w.name) else { continue };
        let alone = w.empty && now.iter().filter(|o| o.output == w.output).count() == 1;
        let to = area_name(group, if alone { 1 } else { area });
        if to != w.name && existing(&names, &to).is_none() {
            out.push(rename(&w.name, &to));
            names.retain(|name| *name != w.name);
            names.push(to);
        }
    }
    out
}

/// Uma tela que não é a primeira ficou sem áreas, porque a pessoa levou a única para outra: o Sway cria uma nela, e o 1.10 lhe dá o
/// primeiro número simples livre, que é da primeira tela. Vazia e fora do foco, ganha o primeiro nome livre da tela em que está.
/// Uma vazia que a pessoa pôs ali também: não há janelas nela, e o Super+3 da primeira tela não pula para a outra.
pub fn sway_made(groups: &[(String, usize)], now: &[Workspace]) -> Vec<String> {
    let names: Vec<String> = now.iter().map(|w| w.name.clone()).collect();
    let plain = |w: &&Workspace| w.visible && w.empty && !w.focused && area_of(&w.name).is_some_and(|(group, _)| group == 0);
    let named = |w: &Workspace| {
        let (_, group) = groups.iter().find(|(output, group)| *output == w.output && *group > 0)?;
        let free = (1..=9).map(|area| area_name(*group, area)).find(|name| existing(&names, name).is_none())?;
        Some(rename(&w.name, &free))
    };
    now.iter().filter(plain).filter_map(named).collect()
}

/// O texto de um config.toml com um erro em algum lugar tem a linha que desliga `key`?
pub fn turned_off(text: &str, key: &str) -> bool {
    text.lines().filter_map(|line| line.split('#').next()?.split_once('=')).any(|(k, value)| k.trim() == key && value.trim() == "false")
}

/// Ao desligar, cada área volta a um número simples: o dela, ou o primeiro livre. Sem número livre, fica como está.
pub fn release(now: &[Workspace]) -> Vec<String> {
    let mut names: Vec<String> = now.iter().map(|w| w.name.clone()).collect();
    let mut out = Vec::new();
    for w in now {
        let Some((_, area)) = area_of(&w.name).filter(|(group, _)| *group > 0) else { continue };
        let Some(to) = std::iter::once(area).chain(1..=9).map(|n| n.to_string()).find(|n| existing(&names, n).is_none()) else { continue };
        out.push(rename(&w.name, &to));
        names.push(to);
    }
    out
}

/// As áreas com janelas que estão numa tela que não é a do grupo delas, e essa tela.
fn far<'a>(groups: &'a [(String, usize)], now: &'a [Workspace]) -> impl Iterator<Item = (&'a str, &'a str)> {
    now.iter().filter(|w| !w.empty).filter_map(|w| {
        let (group, _) = area_of(&w.name)?;
        let (home, _) = groups.iter().find(|(_, g)| *g == group)?;
        (*home != w.output).then_some((w.name.as_str(), home.as_str()))
    })
}

/// As áreas que a pessoa levou para outra tela, e a saída em que estão. Também uma vazia: a janela que ela abrir ali não nos é dita.
pub fn away(groups: &[(String, usize)], now: &[Workspace]) -> HashMap<String, String> {
    let away = |w: &&Workspace| area_of(&w.name).is_some_and(|(group, _)| groups.iter().any(|(home, g)| *g == group && *home != w.output));
    now.iter().filter(away).map(|w| (w.name.clone(), w.output.clone())).collect()
}

/// As que estão numa tela que não é a do grupo delas voltam para ela.
pub fn strays(groups: &[(String, usize)], now: &[Workspace]) -> Vec<String> {
    far(groups, now).filter(|(_, home)| quotable(home)).map(|(name, home)| format!("[workspace=\"^{name}$\"] move workspace to output \"{home}\"")).collect()
}

/// Um passo dos atalhos de ir e mover.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Go {
    Area(u32),
    Prev,
    Next,
}

/// Uma área num comando do Sway. Na primeira tela pelo número, que acha a "3: web" da pessoa; nas outras pelo nome exato, que
/// não se confunde com um "13" dela.
fn reach(group: usize, area: u32) -> String {
    let name = area_name(group, area);
    if group == 0 { format!("number {name}") } else { format!("\"{name}\"") }
}

/// O destino de um atalho, como o Sway o recebe (`number 3`, `"13:3"`), ou None se não há para onde ir. Sem os grupos (o
/// recurso desligado), as áreas são as do Sway, e andar pula os números que estão em outra tela.
pub fn target(go: Go, groups: &[(String, usize)], now: &[Workspace]) -> Option<String> {
    let current = now.iter().find(|w| w.focused);
    let group = current.and_then(|c| groups.iter().find(|(output, _)| *output == c.output)).map_or(0, |(_, group)| *group);
    let (step, on_output): (i64, _) = match go {
        Go::Area(area) => return (1..=9).contains(&area).then(|| reach(group, area)),
        Go::Prev => (-1, "prev_on_output"),
        Go::Next => (1, "next_on_output"),
    };
    let current = current?;
    let Some(mut area) = number_of(&current.name).filter(|(g, _)| *g == group).map(|(_, area)| i64::from(area)) else {
        return Some(on_output.into());
    };
    loop {
        area += step;
        let next = u32::try_from(area).ok().filter(|a| (1..=9).contains(a))?;
        // Como o `reach` a acha: pelo número na primeira tela, pelo nome exato nas outras
        let same = |w: &Workspace| if group == 0 { number_of(&w.name) == Some((0, next)) } else { w.name == area_name(group, next) };
        if !now.iter().any(|w| same(w) && w.output != current.output) {
            return Some(reach(group, next));
        }
    }
}

/// Uma mudança nas telas, do arranjo `before` para o `after`.
pub struct Change<'a> {
    before: &'a Screens,
    after: &'a Screens,
    /// As áreas de número simples que ganharam janelas no meio da mudança, e a tela em que estão. O Sway dá um número desses à
    /// área que cria numa tela que chega: uma janela aberta ali é dessa tela, e não da que usa os números simples
    born: HashMap<String, String>,
    /// As que a pessoa levou para outra tela, e que ficam nela: nem a do nome nem essa saiu
    taken: HashMap<String, String>,
}

impl<'a> Change<'a> {
    /// `at_first`: as áreas de quando ela começou, ou None se não as temos; `now`: as de agora; `away`: as que a pessoa levou para
    /// outra tela, e a saída. Se uma das duas telas sai, as janelas são da tela em que a pessoa as pôs.
    pub fn new(before: &'a Screens, after: &'a Screens, at_first: Option<&[Workspace]>, now: &[Workspace], away: &HashMap<String, String>) -> Change<'a> {
        // As de prefixo continuam da tela do prefixo, mesmo que ela já tenha saído
        let new = |w: &&Workspace| area_of(&w.name).is_some_and(|(group, _)| group == 0) && opened(at_first, w);
        let mut born: HashMap<String, String> = now.iter().filter(new).filter_map(|w| Some((w.name.clone(), after.screen(&w.output)?.to_string()))).collect();
        let mut taken = HashMap::new();
        for (name, output) in away {
            let (Some(place), Some((group, _))) = (before.screen(output), area_of(name)) else { continue };
            if after.group(place).is_some() && before.owner(group).is_some_and(|owner| after.group(owner).is_some()) {
                taken.insert(name.clone(), output.clone());
            } else {
                born.insert(name.clone(), place.to_string());
            }
        }
        Change { before, after, born, taken }
    }

    /// De que tela é a área `name`, uma das nossas, e o número dela.
    fn owner(&self, name: &str) -> Option<(&str, u32)> {
        let (group, area) = area_of(name)?;
        let born = self.born.get(name).map(String::as_str);
        let owner = born.or_else(|| self.before.owner(group)).or_else(|| self.after.owner(group));
        Some((owner.or_else(|| self.host())?, area))
    }

    /// A tela que recebe as janelas das que saíram.
    fn host(&self) -> Option<&str> {
        self.after.on.first().map(|(k, _)| k.as_str())
    }

    /// O nome que a área `name` passa a ter.
    fn renamed(&self, name: &str) -> String {
        self.owner(name).map_or_else(|| name.to_string(), |(screen, area)| area_name(self.after.group(screen).unwrap_or(0), area))
    }

    /// A área `name`, com o nome de agora, é uma que a pessoa levou para outra tela, e fica nela.
    pub fn stays_away(&self, name: &str) -> bool {
        self.taken.keys().any(|old| self.renamed(old) == name)
    }

    /// Essas, com o nome de agora e a saída. Só elas: uma que o Sway não levou para casa não é da pessoa, e fica para a próxima mudança.
    pub fn away(&self) -> HashMap<String, String> {
        self.taken.iter().map(|(old, output)| (self.renamed(old), output.clone())).collect()
    }

    /// A tela da saída acabou de ligar.
    pub fn arrived(&self, output: &str) -> bool {
        self.after.screen(output).is_some_and(|k| self.before.group(k).is_none())
    }

    /// O nome da área à vista `w` depois da mudança. Uma tela que acabou de ligar começa na 1, no lugar da área vazia que o Sway
    /// criou nela; uma com janelas veio da tela que saiu, e continua à vista.
    pub fn in_view(&self, w: &Workspace) -> String {
        match area_of(&w.name) {
            Some(_) if w.empty && self.arrived(&w.output) => area_name(self.after.group_of_output(&w.output), 1),
            Some((_, area)) if w.empty => area_name(self.after.group_of_output(&w.output), area),
            _ => self.renamed(&w.name),
        }
    }

    /// As áreas vazias à vista ganham o nome do grupo da tela delas: as que o Sway criou no meio da mudança, que o `plan` não viu.
    pub fn empties(&self, now: &[Workspace]) -> Vec<String> {
        let mut names: Vec<String> = now.iter().map(|w| w.name.clone()).collect();
        let mut out = Vec::new();
        // A primeira tela por último, como no `adopt`: as outras deixam livres os números simples
        let mut order: Vec<&Workspace> = now.iter().filter(|w| w.empty).collect();
        order.sort_by_key(|w| std::cmp::Reverse(self.after.group_of_output(&w.output)));
        for w in order {
            let to = self.in_view(w);
            if to != w.name && existing(&names, &to).is_none() {
                out.push(rename(&w.name, &to));
                names.retain(|name| *name != w.name);
                names.push(to);
            }
        }
        out
    }
}

/// A área ganhou janelas depois do começo da mudança (`at_first`: as áreas de então, ou None se não as temos).
pub fn opened(at_first: Option<&[Workspace]>, w: &Workspace) -> bool {
    !w.empty && at_first.is_some_and(|list| !list.iter().any(|o| o.name == w.name && !o.empty))
}

/// Uma janela se abriu na área depois do começo da mudança, mesmo que ela já tivesse outras: a pessoa está ali.
pub fn in_use(at_first: Option<&[Workspace]>, w: &Workspace) -> bool {
    at_first.is_some_and(|list| w.tops.iter().any(|id| !list.iter().any(|o| o.tops.contains(id))))
}

/// Com as mesmas telas de antes, uma que saiu e voltou depressa pode mostrar uma área com o número de outra: a que o Sway criou
/// nela. Vazia, ou só com o que se abriu nela depois, ganha um nome da tela: a que se via, se sumiu; o mesmo número; ou o
/// primeiro livre. As outras fora do lugar foi a pessoa que levou, e ficam. `back`: a tela da área piscou, e a pessoa ainda não
/// escolheu outra: a vazia que o Sway criou, mesmo com um nome da tela (ele usa os fixados desde o 1.12), também dá lugar à que
/// se via.
pub fn repair(screens: &Screens, at_first: Option<&[Workspace]>, now: &[Workspace], views: &Views, back: impl Fn(&Workspace) -> bool) -> Vec<String> {
    let used: Vec<String> = now.iter().map(|w| w.name.clone()).collect();
    let mut out = Vec::new();
    let wrong = |w: &&Workspace| {
        let group = screens.screen(&w.output).and_then(|k| screens.group(k));
        let lost = || w.empty && back(w) && views.name(screens, &w.output).is_some_and(|name| existing(&used, &name).is_none());
        // Uma de prefixo com janelas é da tela do prefixo, que pode voltar já
        let ours = |g: usize| w.empty || (g == 0 && opened(at_first, w));
        area_of(&w.name).is_some_and(|(g, _)| ours(g) && group.is_some_and(|group| group != g || lost()))
    };
    // A primeira tela por último, como no `adopt`
    let mut order: Vec<&Workspace> = now.iter().filter(wrong).collect();
    let mut names = used.clone();
    order.sort_by_key(|w| std::cmp::Reverse(screens.group_of_output(&w.output)));
    for w in order {
        let Some((_, area)) = area_of(&w.name) else { continue };
        let group = screens.group_of_output(&w.output);
        let view = views.name(screens, &w.output).filter(|name| w.empty && quotable(name));
        let mut free = view.into_iter().chain(std::iter::once(area).chain(1..=9).map(|n| area_name(group, n)));
        let Some(to) = free.find(|to| existing(&names, to).is_none()) else { continue };
        out.push(rename(&w.name, &to));
        names.retain(|name| *name != w.name);
        names.push(to);
    }
    out
}

/// A área que cada tela mostrava, para uma que sai e volta mostrar a mesma.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Views(HashMap<String, View>);

#[derive(Clone, Debug, PartialEq, Eq)]
enum View {
    /// Uma da tela, pelo número: o nome muda com as telas
    Own(u32),
    /// Uma que a pessoa criou, ou que trouxe de outra tela
    Named(String),
}

impl Views {
    pub fn saw(&mut self, screens: &Screens, output: &str, name: &str) {
        if let Some(screen) = screens.screen(output) {
            let own = area_of(name).filter(|(group, _)| screens.group(screen) == Some(*group));
            let view = own.map_or_else(|| View::Named(name.to_string()), |(_, area)| View::Own(area));
            self.0.insert(screen.to_string(), view);
        }
    }

    /// O nome, agora, da que a tela da saída mostrava.
    fn name(&self, screens: &Screens, output: &str) -> Option<String> {
        Some(match self.0.get(screens.screen(output)?)? {
            View::Own(area) => area_name(screens.group_of_output(output), *area),
            View::Named(name) => name.clone(),
        })
    }

    /// A que a tela da saída mostrava, se continua nela e tem janelas.
    pub fn last(&self, screens: &Screens, output: &str, now: &[Workspace]) -> Option<String> {
        let name = self.name(screens, output)?;
        now.iter().any(|w| w.name == name && w.output == output && !w.empty).then_some(name)
    }
}

/// As listas de áreas de cada barra no config (o texto que o swaydesk-desktop-config gerou), ou None sem um config que se leia.
fn bar_lists(config: &str) -> Option<Vec<serde_json::Map<String, Value>>> {
    let json: String = config.lines().filter(|line| !line.trim_start().starts_with("//")).collect();
    let data = serde_json::from_str::<Value>(&json).ok()?;
    let bars = data.as_array().cloned().unwrap_or_else(|| vec![data]);
    Some(bars.iter().filter_map(|bar| bar.pointer("/sway~1workspaces/persistent-workspaces")?.as_object().cloned()).collect())
}

/// Alguma das nossas áreas está presa a uma saída no config da barra? O gerador que não conhece os grupos nunca as prende.
pub fn bar_has_outputs(config: &str) -> bool {
    let tied = |(name, on): (&String, &Value)| area_of(name).is_some() && on.as_array().is_some_and(|on| !on.is_empty());
    bar_lists(config).is_some_and(|lists| lists.iter().any(|list| list.iter().any(tied)))
}

/// O config com que a barra foi aberta já tem as áreas destes grupos? Sem grupos, não pode ter nenhuma presa a uma tela.
pub fn bar_knows(config: &str, groups: &[(String, usize)]) -> bool {
    if groups.is_empty() {
        return !bar_has_outputs(config);
    }
    // Sem a lista, a barra não mostra as áreas vazias, com ou sem os grupos
    bar_lists(config).map_or(groups.len() < 2, |lists| lists.iter().all(|list| {
        // Uma lista de saídas vazia vale em todas
        let shows = |(output, group): &(String, usize)| {
            list.get(&area_name(*group, 1)).and_then(Value::as_array).is_some_and(|on| on.is_empty() || on.iter().any(|o| o == output))
        };
        groups.iter().all(shows)
    }))
}

#[cfg(test)]
mod tests;
