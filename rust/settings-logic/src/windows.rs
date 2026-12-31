//! O painel Janelas: os ajustes do config.d/40-sway-tweaks.conf, o arquivo que a Central divide com o Sway Tweaks.
//!
//! Uma mudança troca só as linhas do ajuste dela, e todas as outras ficam byte por byte, também as que nenhum dos dois
//! apps conhece. Os exemplos em tests/windows-samples dizem o resultado de cada mudança, e o Sway Tweaks tem os mesmos.

use std::path::{Path, PathBuf};

use swaydesk_help_logic::parse::Command;


/// O arquivo, na pasta config.d do Sway.
pub const FILE: &str = "40-sway-tweaks.conf";

/// O começo de um arquivo novo, igual ao do Sway Tweaks.
const HEADER: &str =
    "# Written by Sway Tweaks: changes made here by hand are lost.\n# Put your own lines in a file read after this one.\n";

/// Um ajuste do arquivo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Border,
    FloatingBorder,
    GapsInner,
    GapsOuter,
    SmartGaps,
    /// Em por cento: a opacidade de todas as janelas.
    Opacity,
    FocusFollowsMouse,
    FloatingModifier,
    /// A lista inteira de opções do teclado, separadas por vírgula.
    XkbOptions,
}

pub const KEYS: [Key; 9] = [
    Key::Border,
    Key::FloatingBorder,
    Key::GapsInner,
    Key::GapsOuter,
    Key::SmartGaps,
    Key::Opacity,
    Key::FocusFollowsMouse,
    Key::FloatingModifier,
    Key::XkbOptions,
];

/// Por que uma mudança não foi feita.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// Um valor que o painel não escreve.
    Value,
    /// O arquivo termina dentro de um bloco `{`: não há onde pôr uma linha.
    OpenBlock,
}

impl Key {
    /// O nome do ajuste nos exemplos.
    pub fn name(self) -> &'static str {
        match self {
            Key::Border => "default_border",
            Key::FloatingBorder => "default_floating_border",
            Key::GapsInner => "gaps inner",
            Key::GapsOuter => "gaps outer",
            Key::SmartGaps => "smart_gaps",
            Key::Opacity => "opacity",
            Key::FocusFollowsMouse => "focus_follows_mouse",
            Key::FloatingModifier => "floating_modifier",
            Key::XkbOptions => "xkb_options",
        }
    }

    pub fn named(name: &str) -> Option<Key> {
        KEYS.into_iter().find(|key| key.name() == name)
    }

    /// Se o valor é um que os dois apps escrevem e leem.
    fn accepts(self, value: &str) -> bool {
        let words: Vec<&str> = value.split(' ').collect();
        let number = |text: &str, min: i32, max: i32| {
            // O parse aceita "+5" e "05", que não são a forma em que se grava
            text.parse::<i32>().is_ok_and(|n| (min..=max).contains(&n) && n.to_string() == text)
        };
        match self {
            Key::Border | Key::FloatingBorder => match words[..] {
                ["none"] => true,
                ["normal" | "pixel", width] => number(width, 0, 100),
                _ => false,
            },
            Key::GapsInner => number(value, 0, 500),
            Key::GapsOuter => number(value, -500, 500),
            Key::SmartGaps => matches!(value, "on" | "off" | "inverse_outer"),
            Key::Opacity => number(value, 80, 100),
            Key::FocusFollowsMouse => matches!(value, "yes" | "no" | "always"),
            Key::FloatingModifier => match words[..] {
                ["none"] => true,
                [key, "normal" | "inverse"] => matches!(key, "Mod1" | "Mod4" | "Alt" | "Super" | "Ctrl" | "Control" | "Shift"),
                _ => false,
            },
            Key::XkbOptions => value.is_empty() || value.split(',').all(xkb_name),
        }
    }

    /// A linha do ajuste, com um valor que passou no [`Key::accepts`].
    fn line(self, value: &str) -> String {
        match self {
            Key::Opacity => {
                let percent: u32 = value.parse().unwrap_or(100);
                format!("for_window [all] opacity {}.{:02}", percent / 100, percent % 100)
            }
            Key::XkbOptions => format!("input type:keyboard xkb_options \"{value}\""),
            _ => format!("{} {value}", self.name()),
        }
    }

    /// O valor quando nenhuma linha o diz.
    fn sway_default(self) -> &'static str {
        match self {
            Key::Border | Key::FloatingBorder => "normal 2",
            Key::GapsInner | Key::GapsOuter => "0",
            Key::SmartGaps => "off",
            Key::Opacity => "100",
            Key::FocusFollowsMouse => "yes",
            Key::FloatingModifier => "none",
            Key::XkbOptions => "",
        }
    }

    /// O valor de uma linha deste ajuste.
    fn value(self, line: &str) -> Value {
        let words: Vec<&str> = line.split_whitespace().collect();
        let rest = |from: usize| words.get(from..).unwrap_or_default().join(" ");
        let value = match self {
            Key::GapsInner => rest(2),
            // Um lado só não é o espaçamento de fora inteiro
            Key::GapsOuter if words[1].eq_ignore_ascii_case("outer") => rest(2),
            Key::GapsOuter => String::new(),
            Key::Opacity => words.last().and_then(|v| v.parse::<f64>().ok()).map_or(String::new(), |v| format!("{:.0}", v * 100.0)),
            Key::XkbOptions => rest(3).trim_matches(['"', '\'']).to_string(),
            Key::SmartGaps => match rest(1).to_ascii_lowercase().as_str() {
                "1" | "yes" | "on" | "true" | "enable" | "enabled" | "active" => "on".into(),
                "0" | "no" | "off" | "false" | "disable" | "disabled" | "inactive" => "off".into(),
                other => other.into(),
            },
            Key::FloatingModifier if words.len() == 2 && !words[1].eq_ignore_ascii_case("none") => format!("{} normal", words[1]),
            _ => rest(1),
        };
        if self.accepts(&value) { Value::Known(value) } else { Value::Custom(line.trim().to_string()) }
    }

    /// Se a linha, fora de blocos, é deste ajuste. O Sway não diferencia maiúsculas no nome do comando.
    fn owns(self, line: &str) -> bool {
        let words: Vec<String> = line.split_whitespace().map(str::to_ascii_lowercase).collect();
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        match self {
            Key::GapsOuter => matches!(
                words[..],
                ["gaps", "outer" | "horizontal" | "vertical" | "top" | "right" | "bottom" | "left", ..]
            ),
            Key::GapsInner => matches!(words[..], ["gaps", "inner", ..]),
            Key::Opacity => matches!(words[..], ["for_window", "[all]", "opacity", _] | ["for_window", "[all]", "opacity", "set", _]),
            Key::XkbOptions => matches!(words[..], ["input", "type:keyboard" | "\"type:keyboard\"", "xkb_options", ..]),
            _ => words.first() == Some(&self.name()),
        }
    }

    /// Se a linha dá o valor deste ajuste, também numa forma que não é a do nosso arquivo: o `input *` vale para os
    /// teclados, por exemplo.
    fn counts(self, line: &str) -> bool {
        let mut words = line.split_whitespace();
        let mut is = |word: &str| words.next().is_some_and(|w| w.trim_matches('"').eq_ignore_ascii_case(word));
        let mut is_line = |first: &str, then: &[&str]| is(first) && then.iter().all(|word| is(word));
        self.owns(line)
            || match self {
                Key::XkbOptions => is_line("input", &["*", "xkb_options"]),
                // Os nomes que vieram do i3
                Key::Border => is_line("new_window", &[]),
                Key::FloatingBorder => is_line("new_float", &[]),
                Key::Opacity => for_every_window(line),
                _ => false,
            }
    }
}

/// Se a linha dá a opacidade de toda janela por um critério que casa com qualquer uma, no lugar do `[all]`. O Sway
/// lê como vazio o nome que a janela não tem (o `class` das nativas, o `app_id` das do XWayland), e o `.*` casa com ele.
fn for_every_window(line: &str) -> bool {
    let words: Vec<String> = line.split_whitespace().map(str::to_ascii_lowercase).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let (["for_window", windows, "opacity", _] | ["for_window", windows, "opacity", "set", _]) = words[..] else { return false };
    let rule = windows.strip_prefix('[').and_then(|w| w.strip_suffix(']')).and_then(|w| w.split_once('='));
    rule.is_some_and(|(what, which)| {
        matches!(what, "app_id" | "class" | "title") && matches!(which.trim_matches(['"', '\'']), ".*" | "^.*$")
    })
}

/// O valor que está valendo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    /// Na forma que o [`edit`] recebe.
    Known(String),
    /// A linha como está, com um valor que o painel não escreve: fica até a pessoa escolher outro.
    Custom(String),
}

/// De onde vem o valor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    /// Do nosso arquivo: o painel oferece o Restaurar.
    Ours,
    /// Do que o config diz antes dele, ou do próprio Sway.
    Default,
    /// De uma linha lida depois do nosso arquivo, que vence o que o painel escrever.
    Locked { file: PathBuf, number: usize },
    /// O config do Sway não lê o nosso arquivo: nada do que o painel escrever valeria.
    NotRead,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub value: Value,
    pub from: Origin,
}

/// O valor de um ajuste, dos comandos do config e da posição em que o nosso arquivo é lido
/// (`parse::commands_around`). `ours` é o caminho canônico do arquivo.
pub fn read(commands: &[Command], place: Option<usize>, ours: &Path, key: Key) -> Shown {
    let last = commands.iter().enumerate().rfind(|(_, command)| key.counts(&command.line));
    let value = last.map_or_else(|| Value::Known(key.sway_default().into()), |(_, command)| key.value(&command.line));
    let from = match (place, last) {
        (None, _) => Origin::NotRead,
        (_, Some((_, command))) if command.file == ours && key.owns(&command.line) => Origin::Ours,
        // À mão no nosso arquivo, sem uma linha nossa: a do painel iria para o fim dele, e venceria
        (_, Some((_, command))) if command.file == ours && key == Key::Border && !commands.iter().any(|c| c.file == ours && key.owns(&c.line)) => {
            Origin::Default
        }
        // Também uma no nosso arquivo, escrita à mão numa forma que os apps não mudam
        (Some(place), Some((at, command))) if at >= place => {
            Origin::Locked { file: command.file.clone(), number: command.number }
        }
        _ => Origin::Default,
    };
    Shown { value, from }
}

/// Como uma mudança já gravada chega à sessão aberta.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Live {
    Commands(Vec<String>),
    /// O valor de antes é um que o painel não sabe escrever: só o `reload` o lê.
    Reload,
}

/// O que a sessão aberta tem agora.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Session {
    /// As janelas flutuantes que usam a borda do Sway: as que desenham a moldura delas ficam de fora.
    pub floating: Vec<u64>,
    /// O nome da área de trabalho em uso.
    pub workspace: String,
}

impl Session {
    /// Do `get_tree`.
    pub fn of(tree: &serde_json::Value) -> Session {
        fn children<'a>(node: &'a serde_json::Value, key: &str) -> &'a [serde_json::Value] {
            node[key].as_array().map_or(&[], Vec::as_slice)
        }
        fn floating(node: &serde_json::Value, out: &mut Vec<u64>) {
            let window = children(node, "nodes").is_empty() && node["border"] != "csd";
            if node["type"] == "floating_con" && window {
                out.extend(node["id"].as_u64());
            }
            children(node, "nodes").iter().chain(children(node, "floating_nodes")).for_each(|n| floating(n, out));
        }
        let mut session = Session::default();
        floating(tree, &mut session.floating);
        // A área em uso é a primeira do foco da primeira tela do foco
        let mut node = tree;
        while node["type"] != "workspace" {
            let first = &node["focus"][0];
            let Some(next) = children(node, "nodes").iter().find(|n| !first.is_null() && n["id"] == *first) else { return session };
            node = next;
        }
        session.workspace = node["name"].as_str().unwrap_or_default().into();
        session
    }
}

/// Aplica o ajuste como o config, lido de novo depois da gravação, o diz agora. As bordas e os espaçamentos valem
/// também para as janelas abertas. `stamp`, só letras e números, é diferente a cada chamada.
pub fn live(commands: &[Command], place: Option<usize>, ours: &Path, key: Key, session: &Session, stamp: &str) -> Live {
    if key == Key::Opacity {
        return Live::Commands(live_opacity(commands, stamp));
    }
    let Value::Known(value) = read(commands, place, ours, key).value else { return Live::Reload };
    let mut out = vec![key.line(&value)];
    match key {
        Key::Border => out.push(format!("[tiling] border {value}")),
        Key::FloatingBorder => out.extend(session.floating.iter().map(|id| format!("[con_id={id}] border {value}"))),
        Key::GapsInner | Key::GapsOuter => {
            // Todas, também as vazias; e as que têm as delas no config, que só as lê ao criar a área, as recebem de volta.
            // Pelo nome da área, que também a acha pelas janelas: um con_id de uma janela escondida no scratchpad, que
            // não está em área nenhuma, derruba o Sway. Só uma vazia, à vista noutro monitor, fica sem as dela até ser
            // criada de novo: para a alcançar seria preciso levar o foco até ela
            out.push(format!("{} all set {value}", key.name()));
            for (name, side, own) in own_gaps(commands, key) {
                let command = format!("gaps {side} current set {own}");
                out.push(format!("[workspace=\"{}\"] {command}", exactly(&name)));
                // Vazia, nenhuma janela a acha, mas a área em uso é a atual sem critério nenhum
                out.extend(Some(command).filter(|_| name == session.workspace));
            }
        }
        _ => {}
    }
    if matches!(key, Key::Border | Key::FloatingBorder) {
        // As janelas com uma borda só delas no config ficam com ela
        let own = commands.iter().flat_map(|command| window_rules(&command.line, is_border));
        out.extend(own.map(|(windows, rule)| format!("{windows} {rule}")));
    }
    Live::Commands(out)
}

/// As regras de opacidade de todo o config, na ordem da leitura, a partir dos 100% do Sway: a última que casa vale, e o
/// resultado é o de um config relido, sem o `reload`, que não muda as janelas abertas. O Sway ignora um `for_window`
/// igual a um que já tem, e a regra ficaria no lugar antigo: o `nop` com o `stamp` as deixa diferentes.
fn live_opacity(commands: &[Command], stamp: &str) -> Vec<String> {
    let mut rules = vec![("[all]".to_string(), "opacity 1.00".to_string())];
    rules.extend(commands.iter().flat_map(|command| window_rules(&command.line, is_opacity)));
    let future = rules.iter().enumerate().map(|(i, (windows, rule))| format!("for_window {windows} \"{rule}, nop {stamp}-{i}\""));
    // As das janelas abertas ficam juntas, no fim: nenhuma pisca com um valor do meio
    let open = rules.iter().map(|(windows, rule)| format!("{windows} {rule}"));
    future.chain(open).collect()
}

fn is_opacity(command: &str) -> bool {
    command.to_ascii_lowercase().starts_with("opacity ")
}

/// Uma borda que se pode mandar de novo: o `toggle` alternaria, e o `csd` é um erro numa janela que não o aceita.
fn is_border(command: &str) -> bool {
    let mut words = command.split(' ');
    words.next().is_some_and(|w| w.eq_ignore_ascii_case("border")) && words.next().is_some_and(|style| BORDERS.contains(&style))
}

/// O nome, o lado e o valor de cada espaçamento que o config dá a uma área de trabalho só (`workspace NOME gaps inner 20`).
fn own_gaps(commands: &[Command], key: Key) -> Vec<(String, String, i32)> {
    let own = commands.iter().filter_map(|command| {
        let (first, rest) = command.line.trim().split_once(char::is_whitespace)?;
        let (rest, value) = rest.trim_end().rsplit_once(char::is_whitespace).filter(|_| first.eq_ignore_ascii_case("workspace"))?;
        let (rest, side) = rest.trim_end().rsplit_once(char::is_whitespace)?;
        let (name, gaps) = rest.trim_end().rsplit_once(char::is_whitespace)?;
        if !gaps.eq_ignore_ascii_case("gaps") || !key.owns(&format!("gaps {side}")) {
            return None;
        }
        let value = value.parse().ok()?;
        Some((name.trim().trim_matches(['"', '\'']).to_string(), side.to_ascii_lowercase(), value))
    });
    own.collect()
}

/// A expressão regular que casa só com este nome, sem nada que o Sway leia de outro jeito dentro das aspas.
fn exactly(name: &str) -> String {
    let letter = |c: char| match c {
        '"' | '\\' | '[' | ']' | '^' => ".".to_string(),
        c if c.is_ascii() && !c.is_ascii_alphanumeric() => format!("[{c}]"),
        c => c.to_string(),
    };
    format!("^{}$", name.chars().map(letter).collect::<String>())
}

/// Os comandos sem os de critérios que só um Sway com XWayland conhece: num sem ele, o primeiro pararia a lista toda.
pub fn without_xwayland(commands: &[String]) -> Vec<String> {
    const ONLY_X: [&str; 5] = ["class", "instance", "window_role", "window_type", "id"];
    let only_x = |command: &&String| {
        let windows = command.strip_prefix("for_window ").unwrap_or(command);
        let Some(inside) = criteria_end(windows).map(|end| &windows[1..end]) else { return false };
        // Fora das aspas: um valor pode ter o nome de um critério
        let bare: String = inside.split('"').step_by(2).collect::<Vec<_>>().join(" ");
        bare.split([' ', '\t']).any(|word| ONLY_X.contains(&word.split('=').next().unwrap_or_default()))
    };
    commands.iter().filter(|c| !only_x(c)).cloned().collect()
}

/// Onde está o `]` do critério que começa o texto.
fn criteria_end(text: &str) -> Option<usize> {
    let mut quoted = false;
    let end = text.char_indices().find(|&(_, c)| {
        quoted ^= c == '"';
        c == ']' && !quoted
    });
    end.map(|(at, _)| at).filter(|_| text.starts_with('['))
}

/// O critério e cada comando de um `for_window` que `wanted` aceita. Depois de um `;`, um comando pode trazer o critério dele,
/// que vale até o `;` seguinte: esses ficam de fora.
fn window_rules(line: &str, wanted: fn(&str) -> bool) -> Vec<(String, String)> {
    let line = line.trim();
    let Some((name, rest)) = line.split_once(char::is_whitespace) else { return Vec::new() };
    let rest = rest.trim_start();
    let Some(end) = criteria_end(rest).filter(|_| name.eq_ignore_ascii_case("for_window")) else { return Vec::new() };
    let (windows, commands) = rest.split_at(end + 1);
    // Só palavras simples: o comando volta ao Sway entre aspas
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '+' | '-' | ' ');
    commands
        .trim()
        .trim_matches(['"', '\''])
        .split(';')
        .filter(|list| !list.trim_start().starts_with('['))
        .flat_map(|list| list.split(','))
        .map(|command| command.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|command| wanted(command) && command.chars().all(plain))
        // O Sway troca `\\\\` por `\\` ao ler um arquivo, e não num comando
        .map(|command| (windows.replace("\\\\", "\\"), command))
        .collect()
}

/// Os estilos de borda, na ordem da lista do painel.
const BORDERS: [&str; 3] = ["pixel", "normal", "none"];

/// A espessura com que uma borda começa quando não havia nenhuma: a do próprio Sway.
pub const BORDER_WIDTH: u32 = 2;

/// O estilo (a posição na lista) e a espessura de uma borda.
pub fn border_parts(value: &str) -> Option<(usize, Option<u32>)> {
    let (style, width) = value.split_once(' ').map_or((value, None), |(style, width)| (style, width.parse().ok()));
    BORDERS.iter().position(|b| *b == style).map(|at| (at, width))
}

pub fn border_value(style: usize, width: u32) -> String {
    match BORDERS.get(style) {
        Some(&"none") | None => "none".into(),
        Some(style) => format!("{style} {width}"),
    }
}

/// As teclas que movem e redimensionam com o mouse, na ordem da lista do painel, com os outros nomes delas no Sway.
const MODIFIERS: [&[&str]; 5] = [&["Mod4", "Super"], &["Mod1", "Alt"], &["Ctrl", "Control"], &["Shift"], &["none"]];

pub fn modifier_of(value: &str) -> Option<usize> {
    let key = value.split(' ').next()?;
    MODIFIERS.iter().position(|names| names.contains(&key))
}

/// A tecla trocada. Qual botão move e qual redimensiona fica como estava: isso se escolhe no Sway Tweaks.
pub fn with_modifier(current: &str, at: usize) -> String {
    let key = MODIFIERS.get(at).map_or("none", |names| names[0]);
    let buttons = if current.ends_with(" inverse") { "inverse" } else { "normal" };
    if key == "none" { key.into() } else { format!("{key} {buttons}") }
}

/// Um nome do xkeyboard-config: nada que feche as aspas ou separe comandos.
fn xkb_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ':' | '+' | '(' | ')'))
}

/// Uma linha como o Sway a lê (a barra invertida do fim junta a seguinte), com o texto exato dela no arquivo.
struct Line {
    raw: String,
    text: String,
    /// Dentro de um bloco `{ }`, ou uma das linhas que o abrem e fecham.
    block: bool,
}

/// As linhas do arquivo, e se ele termina com todos os blocos fechados.
fn lines(text: &str) -> (Vec<Line>, bool) {
    let mut out: Vec<Line> = Vec::new();
    let (mut depth, mut joined) = (0usize, false);
    for raw in text.split_inclusive('\n') {
        let line = raw.strip_suffix('\n').unwrap_or(raw);
        let (line, joins) = line
            .strip_suffix('\\')
            // Um comentário não continua na linha seguinte (o Sway só olha o # na primeira coluna)
            .filter(|_| joined || !line.starts_with('#'))
            .map_or((line, false), |start| (start, true));
        match out.last_mut().filter(|_| joined) {
            Some(last) => {
                last.raw.push_str(raw);
                last.text.push_str(line);
            }
            None => out.push(Line { raw: raw.into(), text: line.into(), block: false }),
        }
        joined = joins;
        if joined {
            continue;
        }
        let Some(last) = out.last_mut() else { continue };
        let text = last.text.trim();
        let comment = text.starts_with('#');
        let (opens, closes) = (!comment && text.ends_with('{'), text == "}");
        last.block = depth > 0 || opens;
        if opens {
            depth += 1;
        } else if closes {
            depth = depth.saturating_sub(1);
        }
    }
    (out, depth == 0 && !joined)
}

/// O texto do arquivo com o ajuste trocado (None: sem ele, e vale o que o config diz antes). `before` é o arquivo como
/// está, ou None se não existe.
pub fn edit(before: Option<&str>, key: Key, value: Option<&str>) -> Result<String, Refused> {
    if value.is_some_and(|value| !key.accepts(value)) {
        return Err(Refused::Value);
    }
    let start = match (before, value) {
        (Some(before), _) => before,
        (None, Some(_)) => HEADER,
        (None, None) => "",
    };
    let (mut lines, closed) = lines(start);
    let mine = |line: &Line| !line.block && key.owns(&line.text);
    let last = lines.iter().rposition(mine);
    let new = value.map(|value| Line { raw: format!("{}\n", key.line(value)), text: String::new(), block: false });
    if let Some(new) = new {
        match last {
            Some(at) => lines[at] = new,
            None => {
                // A opacidade de todas vai antes das regras dos apps, que valem mais, e depois de uma da pessoa também
                // para todas, que venceria a nossa; o resto, no fim
                let rule = |line: &Line| !line.block && is_opacity_rule(&line.text);
                let for_all = |line: &Line| rule(line) && line.text.split_whitespace().nth(1).is_some_and(|w| w.eq_ignore_ascii_case("[all]"));
                let from = lines.iter().rposition(for_all).map_or(0, |at| at + 1);
                let app = lines[from..].iter().position(rule).map(|at| from + at);
                match app.filter(|_| key == Key::Opacity) {
                    Some(at) => lines.insert(at, new),
                    None if !closed => return Err(Refused::OpenBlock),
                    None => {
                        if let Some(end) = lines.last_mut().filter(|line| !line.raw.ends_with('\n')) {
                            end.raw.push('\n');
                        }
                        lines.push(new);
                    }
                }
            }
        }
    }
    Ok(lines.iter().filter(|line| !mine(line)).map(|line| line.raw.as_str()).collect())
}

fn is_opacity_rule(line: &str) -> bool {
    let mut words = line.split(|c: char| c.is_whitespace() || c == ',').filter(|w| !w.is_empty());
    words.next().is_some_and(|w| w.eq_ignore_ascii_case("for_window")) && words.any(|w| w.eq_ignore_ascii_case("opacity"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use swaydesk_help_logic::parse::words;

    const OURS: &str = "/c/config.d/40-sway-tweaks.conf";
    const USER: &str = "/c/config.d/99-local.conf";
    const MAIN: &str = "/c/config";

    /// Uma linha à mão do nosso arquivo que fica antes da que o painel põe no fim: a escolha vale.
    #[test]
    fn a_line_that_ours_would_follow_does_not_lock() {
        let text = "gaps inner 5\nnew_window pixel 4\n";
        let commands = swaydesk_help_logic::parse::commands(text, Path::new(OURS), &Default::default());
        assert_eq!(read(&commands, Some(0), Path::new(OURS), Key::Border).from, Origin::Default);
        let after = edit(Some(text), Key::Border, Some("pixel 1")).unwrap();
        let commands = swaydesk_help_logic::parse::commands(&after, Path::new(OURS), &Default::default());
        assert_eq!(read(&commands, Some(0), Path::new(OURS), Key::Border), Shown { value: Value::Known("pixel 1".into()), from: Origin::Ours });
    }

    /// Uma linha à mão, numa forma que o Restaurar não tira e que vence o que o painel grava.
    #[test]
    fn a_line_of_our_file_that_the_apps_do_not_write_is_not_ours_to_restore() {
        for (key, line) in [(Key::Opacity, r#"for_window [app_id=".*"] opacity 0.9"#), (Key::Border, "new_window pixel 4")] {
            let commands = [cmd(OURS, 3, &key.line(if key == Key::Opacity { "95" } else { "none" })), cmd(OURS, 4, line)];
            assert_eq!(shown(&commands, Some(0), key).from, Origin::Locked { file: OURS.into(), number: 4 }, "{line}");
            assert_eq!(shown(&commands[..1], Some(0), key).from, Origin::Ours);
        }
    }

    fn cmd(file: &str, number: usize, line: &str) -> Command {
        Command { file: file.into(), number, line: line.into(), words: words(line).unwrap_or_default() }
    }

    fn shown(commands: &[Command], place: Option<usize>, key: Key) -> Shown {
        read(commands, place, Path::new(OURS), key)
    }

    #[test]
    fn the_last_line_read_wins_and_says_where_it_is_from() {
        let mut commands = vec![cmd(MAIN, 4, "gaps inner 5"), cmd(MAIN, 5, "gaps outer 6")];
        let from = |value: &str, from: Origin| Shown { value: Value::Known(value.into()), from };
        assert_eq!(shown(&commands, Some(2), Key::GapsInner), from("5", Origin::Default));
        commands.push(cmd(OURS, 3, "gaps inner 8"));
        assert_eq!(shown(&commands, Some(2), Key::GapsInner), from("8", Origin::Ours));
        commands.push(cmd(USER, 7, "gaps inner 10"));
        let locked = Origin::Locked { file: PathBuf::from(USER), number: 7 };
        assert_eq!(shown(&commands, Some(2), Key::GapsInner), from("10", locked));
        assert_eq!(shown(&commands, Some(2), Key::GapsOuter), from("6", Origin::Default), "the others stay free");
    }

    #[test]
    fn a_later_file_locks_the_setting_before_ours_exists() {
        let commands = [cmd(MAIN, 4, "gaps inner 5"), cmd(USER, 1, "gaps inner 10")];
        assert_eq!(shown(&commands, Some(1), Key::GapsInner).from, Origin::Locked { file: USER.into(), number: 1 });
    }

    #[test]
    fn other_lines_that_give_the_same_setting_lock_it_too() {
        for (key, line, value) in [
            (Key::Border, "new_window pixel 1", "pixel 1"),
            (Key::FloatingBorder, "new_float none", "none"),
            (Key::Opacity, r#"for_window [app_id=".*"] opacity 0.9"#, "90"),
            (Key::Opacity, r#"for_window [title="^.*$"] opacity set 0.9"#, "90"),
            (Key::Opacity, r#"for_window [class=".*"] opacity 0.9"#, "90"),
        ] {
            let got = shown(&[cmd("/l", 3, line)], Some(0), key);
            assert_eq!(got.from, Origin::Locked { file: "/l".into(), number: 3 }, "{line}");
            assert_eq!(got.value, Value::Known(value.into()), "{line}");
        }
        // A regra de um app só, ou das janelas que têm um nome, vale mais que a de todas, e não trava nada
        for windows in [r#"[app_id="mpv"]"#, r#"[class=".+"]"#] {
            let one = shown(&[cmd("/l", 3, &format!("for_window {windows} opacity 0.9"))], Some(0), Key::Opacity);
            assert_eq!(one.from, Origin::Default, "{windows}");
        }
    }

    #[test]
    fn a_config_that_does_not_read_our_file_offers_nothing() {
        assert_eq!(shown(&[cmd(MAIN, 4, "gaps inner 5")], None, Key::GapsInner).from, Origin::NotRead);
    }

    #[test]
    fn without_any_line_the_value_is_the_one_of_sway() {
        for (key, value) in [
            (Key::Border, "normal 2"),
            (Key::FloatingBorder, "normal 2"),
            (Key::GapsInner, "0"),
            (Key::GapsOuter, "0"),
            (Key::SmartGaps, "off"),
            (Key::Opacity, "100"),
            (Key::FocusFollowsMouse, "yes"),
            (Key::FloatingModifier, "none"),
            (Key::XkbOptions, ""),
        ] {
            assert_eq!(shown(&[], Some(0), key), Shown { value: Value::Known(value.into()), from: Origin::Default }, "{key:?}");
        }
    }

    #[test]
    fn other_ways_to_write_a_value_are_understood() {
        for (key, line, value) in [
            (Key::FloatingModifier, "floating_modifier Mod4", "Mod4 normal"),
            (Key::FloatingModifier, "Floating_Modifier  Mod1   inverse", "Mod1 inverse"),
            (Key::SmartGaps, "smart_gaps yes", "on"),
            (Key::SmartGaps, "smart_gaps disable", "off"),
            (Key::Opacity, "for_window [all] opacity set 0.9", "90"),
            (Key::Opacity, "for_window [all] opacity 1", "100"),
            (Key::GapsOuter, "gaps outer -3", "-3"),
            (Key::XkbOptions, "input type:keyboard xkb_options \"caps:none,compose:menu\"", "caps:none,compose:menu"),
        ] {
            assert_eq!(shown(&[cmd(MAIN, 1, line)], Some(1), key).value, Value::Known(value.into()), "{line}");
        }
    }

    #[test]
    fn a_value_the_panel_cannot_write_is_shown_as_it_is() {
        for (key, line, text) in [
            (Key::GapsOuter, "gaps top 3", "gaps top 3"),
            (Key::Opacity, "for_window [all] opacity 0.5", "for_window [all] opacity 0.5"),
            (Key::Border, "default_border csd", "default_border csd"),
            (Key::Border, "default_border pixel", "default_border pixel"),
            (Key::FloatingModifier, "floating_modifier Mod3 normal", "floating_modifier Mod3 normal"),
            (Key::GapsInner, "gaps inner $gap", "gaps inner $gap"),
        ] {
            assert_eq!(shown(&[cmd(MAIN, 1, line)], Some(1), key).value, Value::Custom(text.into()), "{line}");
        }
    }

    #[test]
    fn every_value_written_is_read_back() {
        for (key, value) in [
            (Key::Border, "none"),
            (Key::FloatingBorder, "normal 20"),
            (Key::GapsInner, "100"),
            (Key::GapsOuter, "-5"),
            (Key::SmartGaps, "inverse_outer"),
            (Key::Opacity, "80"),
            (Key::Opacity, "100"),
            (Key::FocusFollowsMouse, "always"),
            (Key::FloatingModifier, "none"),
            (Key::FloatingModifier, "Shift inverse"),
            (Key::XkbOptions, ""),
        ] {
            let text = edit(None, key, Some(value)).unwrap();
            let line = text.lines().last().unwrap();
            assert_eq!(shown(&[cmd(OURS, 3, line)], Some(0), key), Shown { value: Value::Known(value.into()), from: Origin::Ours });
        }
    }


    #[test]
    fn the_keyboard_options_of_every_keyboard_count() {
        let commands = [cmd(OURS, 1, "input type:keyboard xkb_options \"caps:none\""), cmd(USER, 2, "input * xkb_options caps:escape")];
        let got = shown(&commands, Some(0), Key::XkbOptions);
        assert_eq!(got.value, Value::Known("caps:escape".into()));
        assert!(matches!(got.from, Origin::Locked { .. }));
    }

    fn now(commands: &[&str]) -> Live {
        Live::Commands(commands.iter().map(|c| c.to_string()).collect())
    }

    #[test]
    fn a_change_reaches_the_open_windows_too() {
        let session = Session { floating: vec![7, 9], ..Session::default() };
        let live = |key, line: &str| live(&[cmd(OURS, 1, line)], Some(0), Path::new(OURS), key, &session, "s");
        assert_eq!(live(Key::Border, "default_border pixel 2"), now(&["default_border pixel 2", "[tiling] border pixel 2"]));
        assert_eq!(live(Key::FloatingBorder, "default_floating_border none"), now(&["default_floating_border none", "[con_id=7] border none", "[con_id=9] border none"]));
        assert_eq!(live(Key::GapsInner, "gaps inner 8"), now(&["gaps inner 8", "gaps inner all set 8"]));
        assert_eq!(live(Key::GapsOuter, "gaps outer -2"), now(&["gaps outer -2", "gaps outer all set -2"]));
        assert_eq!(live(Key::SmartGaps, "smart_gaps on"), now(&["smart_gaps on"]));
        assert_eq!(live(Key::FloatingModifier, "floating_modifier Mod1 normal"), now(&["floating_modifier Mod1 normal"]));
    }

    #[test]
    fn a_restored_value_the_panel_cannot_write_needs_a_reload() {
        assert_eq!(live(&[cmd(MAIN, 1, "gaps top 9")], Some(1), Path::new(OURS), Key::GapsOuter, &Session::default(), "s"), Live::Reload);
        // Restaurar volta ao valor de antes, ou ao do Sway
        assert_eq!(live(&[cmd(MAIN, 1, "smart_gaps on")], Some(1), Path::new(OURS), Key::SmartGaps, &Session::default(), "s"), now(&["smart_gaps on"]));
        assert_eq!(live(&[], Some(0), Path::new(OURS), Key::SmartGaps, &Session::default(), "s"), now(&["smart_gaps off"]));
    }

    #[test]
    fn a_border_keeps_the_windows_that_have_a_rule_of_their_own() {
        let commands = [
            cmd(MAIN, 1, r#"for_window [app_id="mpv"] floating enable, border none"#),
            cmd(MAIN, 2, r#"for_window [app_id="a"] border toggle; border csd, border pixel 1"#),
            cmd(OURS, 1, "default_border pixel 4"),
        ];
        assert_eq!(
            live(&commands, Some(2), Path::new(OURS), Key::Border, &Session::default(), "s"),
            now(&["default_border pixel 4", "[tiling] border pixel 4", r#"[app_id="mpv"] border none"#, r#"[app_id="a"] border pixel 1"#])
        );
    }

    #[test]
    fn gaps_a_workspace_has_of_its_own_stay() {
        let at = |name: &str, own: &str, key| {
            let commands = [cmd(MAIN, 1, own), cmd(OURS, 1, "gaps inner 8"), cmd(OURS, 2, "gaps outer 2")];
            let session = Session { floating: vec![], workspace: name.into() };
            live(&commands, Some(1), Path::new(OURS), key, &session, "s")
        };
        // Todas mudam, também uma vazia, e a que tem as dela as recebe de volta. Nunca por um con_id: o de uma janela
        // escondida no scratchpad, que não está em área nenhuma, derrubaria o Sway
        let own = "workspace \"3: a.b\" gaps  inner\t20";
        let back = r#"[workspace="^3[:][ ]a[.]b$"] gaps inner current set 20"#;
        assert_eq!(at("1", own, Key::GapsInner), now(&["gaps inner 8", "gaps inner all set 8", back]));
        assert_eq!(at("3: a.b", own, Key::GapsInner), now(&["gaps inner 8", "gaps inner all set 8", back, "gaps inner current set 20"]));
        assert_eq!(at("1", own, Key::GapsOuter), now(&["gaps outer 2", "gaps outer all set 2"]));
        assert_eq!(
            at("1", "Workspace é]\\ gaps top -5", Key::GapsOuter),
            now(&["gaps outer 2", "gaps outer all set 2", r#"[workspace="^é..$"] gaps top current set -5"#])
        );
        // Com `px`, o Sway recusa a linha: a área não tem as dela
        for other in ["workspace 3 gaps inner 20px", "workspace 3 output DP-1", "workspace 3 gaps inner x; exec y"] {
            assert_eq!(at("3", other, Key::GapsInner), now(&["gaps inner 8", "gaps inner all set 8"]));
        }
    }

    #[test]
    fn the_session_is_read_from_the_tree() {
        let tree = serde_json::json!({"type": "root", "id": 1, "focus": [3, 2], "nodes": [
            {"type": "output", "id": 2, "focus": [], "nodes": []},
            {"type": "output", "id": 3, "focus": [4, 5], "nodes": [
                {"type": "workspace", "id": 5, "name": "2", "nodes": [], "floating_nodes": []},
                {"type": "workspace", "id": 11, "name": "5", "floating_nodes": [],
                 "nodes": [{"type": "con", "id": 12, "nodes": [{"type": "con", "id": 13, "nodes": []}]}]},
                {"type": "workspace", "id": 4, "name": "3: a b", "focus": [6],
                 "nodes": [{"type": "con", "id": 6, "border": "pixel", "nodes": []}],
                 "floating_nodes": [
                    {"type": "floating_con", "id": 7, "border": "pixel", "nodes": [], "pid": 1},
                    {"type": "floating_con", "id": 8, "border": "csd", "nodes": [], "pid": 1},
                    {"type": "floating_con", "id": 9, "border": "none", "nodes": [{"type": "con", "id": 10, "border": "pixel"}]},
                 ]},
            ]},
        ]});
        // A 8 desenha a moldura dela, e a 9 é um grupo, não uma janela
        assert_eq!(Session::of(&tree), Session { floating: vec![7], workspace: "3: a b".into() });
        assert_eq!(Session::of(&serde_json::Value::Null), Session::default());
    }

    #[test]
    fn a_sway_without_xwayland_gets_no_rule_only_it_reads() {
        let commands: Vec<String> = [
            r#"for_window [class="Steam"] "opacity 1, nop s-1""#,
            r#"[ app_id="class=x" instance=a] opacity 1"#,
            r#"[window_role="r"] border none"#,
            r#"[app_id="class=x"] opacity 1"#,
            "[all] opacity 0.90",
            "gaps inner 5",
        ]
        .map(String::from)
        .into();
        assert_eq!(without_xwayland(&commands), commands[3..]);
    }

    #[test]
    fn the_opacity_sends_every_rule_again_in_the_order_read() {
        let commands = [
            cmd(MAIN, 1, r#"for_window [app_id="^a, b;$"] border none, opacity 0.8, move left; [app_id="x"] floating enable, opacity 0.5; opacity plus 0.1"#),
            cmd(MAIN, 2, "for_window [all] floating enable"),
            cmd(OURS, 1, "for_window [all] opacity 0.90"),
            cmd(OURS, 2, r#"for_window [app_id="^mpv$"] opacity 1.00"#),
        ];
        assert_eq!(
            live(&commands, Some(2), Path::new(OURS), Key::Opacity, &Session::default(), "s"),
            now(&[
                r#"for_window [all] "opacity 1.00, nop s-0""#,
                r#"for_window [app_id="^a, b;$"] "opacity 0.8, nop s-1""#,
                r#"for_window [app_id="^a, b;$"] "opacity plus 0.1, nop s-2""#,
                r#"for_window [all] "opacity 0.90, nop s-3""#,
                r#"for_window [app_id="^mpv$"] "opacity 1.00, nop s-4""#,
                "[all] opacity 1.00",
                r#"[app_id="^a, b;$"] opacity 0.8"#,
                r#"[app_id="^a, b;$"] opacity plus 0.1"#,
                "[all] opacity 0.90",
                r#"[app_id="^mpv$"] opacity 1.00"#,
            ])
        );
    }

    #[test]
    fn a_border_is_a_style_and_a_width() {
        assert_eq!(border_parts("pixel 3"), Some((0, Some(3))));
        assert_eq!(border_parts("normal 20"), Some((1, Some(20))));
        assert_eq!(border_parts("none"), Some((2, None)));
        assert_eq!(border_parts("csd"), None);
        assert_eq!((border_value(0, 4), border_value(1, 0), border_value(2, 4)), ("pixel 4".into(), "normal 0".into(), "none".into()));
    }

    #[test]
    fn the_modifier_is_found_by_any_name_and_keeps_the_buttons() {
        // O perfil dwm escreve Mod1, que é o Alt
        for (value, at) in [("Mod4 normal", 0), ("Super inverse", 0), ("Mod1 normal", 1), ("Alt normal", 1), ("Control normal", 2), ("Ctrl normal", 2), ("Shift normal", 3), ("none", 4)] {
            assert_eq!(modifier_of(value), Some(at), "{value}");
        }
        assert_eq!(with_modifier("Mod4 inverse", 1), "Mod1 inverse");
        assert_eq!(with_modifier("none", 0), "Mod4 normal");
        assert_eq!(with_modifier("Mod4 normal", 4), "none");
        for at in 0..5 {
            assert_eq!(modifier_of(&with_modifier("Mod4 normal", at)), Some(at));
        }
    }
}
