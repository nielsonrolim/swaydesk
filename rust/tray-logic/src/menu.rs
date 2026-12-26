//! A árvore de um com.canonical.dbusmenu: o nó (ia{sv}av) do GetLayout.
use gio::glib::{Variant, VariantDict};

const MAX_DEPTH: usize = 8;
const MAX_NODES: usize = 500;
/// A figura de uma linha (icon-data), e a soma das do menu: além disto, a linha fica sem ela.
const MAX_ICON: usize = 256 * 1024;
const MAX_ICONS: usize = 2 * 1024 * 1024;
const MAX_NAME: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Standard,
    Separator,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Toggle {
    None,
    Check(bool),
    Radio(bool),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: i32,
    pub label: String,
    pub kind: Kind,
    pub enabled: bool,
    pub toggle: Toggle,
    /// Tem (ou vai ter, depois do AboutToShow) um submenu.
    pub submenu: bool,
    pub children: Vec<Entry>,
    /// Nome de tema ou caminho; vazio se não veio.
    pub icon_name: String,
    /// Um PNG.
    pub icon_data: Option<Vec<u8>>,
}

/// Um rótulo vem de outro programa e a linha do menu mostra bem menos que isto.
const MAX_LABEL: usize = 200;

/// "_Sair" -> "Sair"; "a__b" -> "a_b".
fn without_mnemonic(label: &str) -> String {
    let mut out = String::new();
    let mut chars = label.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '_' {
            out.push(c);
        } else if chars.next_if_eq(&'_').is_some() {
            out.push('_');
        }
    }
    out
}

fn parse_node(node: &Variant, depth: usize, budget: &mut usize, icons: &mut usize) -> Option<(Entry, bool)> {
    if node.type_().as_str() != "(ia{sv}av)" {
        return None;
    }
    let d = VariantDict::new(Some(&node.child_value(1)));
    let text = |k: &str| d.lookup_value(k, None).and_then(|v| v.str().map(str::to_string)).unwrap_or_default();
    let flag = |k: &str| d.lookup_value(k, None).and_then(|v| v.get::<bool>()).unwrap_or(true);
    let on = d.lookup_value("toggle-state", None).and_then(|v| v.get::<i32>()) == Some(1);
    let mut children = vec![];
    if depth < MAX_DEPTH {
        for child in node.child_value(2).iter() {
            if *budget == 0 {
                break;
            }
            *budget -= 1;
            match child.as_variant().and_then(|c| parse_node(&c, depth + 1, budget, icons)) {
                Some((entry, true)) => children.push(entry),
                _ => {}
            }
        }
    }
    // Separador nunca no começo, no fim ou dobrado
    children.dedup_by(|a, b| a.kind == Kind::Separator && b.kind == Kind::Separator);
    let separator = |e: Option<&Entry>| e.is_some_and(|e| e.kind == Kind::Separator);
    if separator(children.last()) {
        children.pop();
    }
    if separator(children.first()) {
        children.remove(0);
    }
    let icon_data = d.lookup_value("icon-data", None).filter(|v| v.type_().as_str() == "ay").and_then(|v| {
        let data = v.fixed_array::<u8>().ok()?;
        if data.is_empty() || data.len() > MAX_ICON || data.len() > *icons {
            return None;
        }
        *icons -= data.len();
        Some(data.to_vec())
    });
    let entry = Entry {
        icon_name: Some(text("icon-name")).filter(|n| n.len() <= MAX_NAME).unwrap_or_default(),
        icon_data,
        id: node.child_value(0).get::<i32>()?,
        label: without_mnemonic(&text("label").chars().take(MAX_LABEL).collect::<String>()),
        kind: if text("type") == "separator" { Kind::Separator } else { Kind::Standard },
        enabled: flag("enabled"),
        toggle: match text("toggle-type").as_str() {
            "checkmark" => Toggle::Check(on),
            "radio" => Toggle::Radio(on),
            _ => Toggle::None,
        },
        submenu: text("children-display") == "submenu" || !children.is_empty(),
        children,
    };
    Some((entry, flag("visible")))
}

impl Entry {
    pub fn parse(node: &Variant) -> Option<Entry> {
        parse_node(node, 0, &mut { MAX_NODES }, &mut { MAX_ICONS }).map(|(entry, _)| entry)
    }

    pub fn find(&self, id: i32) -> Option<&Entry> {
        if self.id == id {
            return Some(self);
        }
        self.children.iter().find_map(|c| c.find(id))
    }
}
