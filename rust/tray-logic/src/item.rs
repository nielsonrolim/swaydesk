//! As propriedades de um StatusNotifierItem, como o GetAll as devolve (a{sv}).
use gio::glib::{Variant, VariantDict};

/// Um ícone de bandeja maior que isto é erro ou abuso.
const MAX_SIDE: i32 = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Status {
    Passive,
    #[default]
    Active,
    NeedsAttention,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pixmap {
    pub width: i32,
    pub height: i32,
    /// RGBA sem pré-multiplicar, linhas sem sobra.
    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Icon {
    Name(String),
    Pixmap(Pixmap),
}

#[derive(Debug, Clone, Default)]
pub struct Props {
    pub status: Status,
    pub item_is_menu: bool,
    /// Caminho do com.canonical.dbusmenu.
    pub menu: Option<String>,
    pub icon_theme_path: String,
    title: String,
    tooltip: String,
    name: String,
    pixmaps: Vec<Pixmap>,
    attention_name: String,
    attention_pixmaps: Vec<Pixmap>,
}

/// Os textos de um item são de outro programa: cortados antes de qualquer conta com eles.
const MAX_BODY: usize = 4000;
const MAX_TITLE: usize = 500;
const MAX_PATH: usize = 4096;

fn capped(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// Um caminho ou nome cortado seria outro: grande demais, fica vazio.
fn whole(text: String) -> String {
    if text.len() > MAX_PATH {
        String::new()
    } else {
        text
    }
}

/// O menor que cobre o tamanho, senão o maior.
fn best(list: &[Pixmap], size: i32) -> Option<Pixmap> {
    let covering = list.iter().filter(|p| p.width >= size).min_by_key(|p| p.width);
    covering.or_else(|| list.iter().max_by_key(|p| p.width)).cloned()
}

/// O corpo do ToolTip pode trazer a marcação da especificação (b, i, u, a, img, br).
fn without_markup(body: &str) -> String {
    let mut out = String::new();
    let mut rest = body;
    while let Some(at) = rest.find('<') {
        out.push_str(&rest[..at]);
        let tag = &rest[at + 1..];
        let name: String = tag.trim_start_matches('/').chars().take_while(char::is_ascii_alphabetic).collect();
        match tag.find('>') {
            Some(end) if ["b", "i", "u", "a", "img", "br"].contains(&name.as_str()) => {
                if name == "br" {
                    out.push('\n');
                }
                rest = &tag[end + 1..];
            }
            _ => {
                out.push('<');
                rest = tag;
            }
        }
    }
    out.push_str(rest);
    out.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

fn tooltip((title_of_tip, body): &(String, String), title: &str) -> String {
    let body = without_markup(body);
    let text: Vec<&str> = [title_of_tip.as_str(), body.as_str()].into_iter().filter(|t| !t.is_empty()).collect();
    if text.is_empty() {
        title.to_string()
    } else {
        text.join("\n")
    }
}

fn string(d: &VariantDict, key: &str) -> String {
    d.lookup_value(key, None).and_then(|v| v.str().map(str::to_string)).unwrap_or_default()
}

/// a(iiay), em ARGB32 na ordem de rede.
/// Guardados por lista de um item: os menores primeiro, que são os que um ícone de barra usa.
const MAX_PIXMAPS: usize = 8;
const MAX_PIXMAP_BYTES: usize = 4 * 1024 * 1024;

fn pixmaps(d: &VariantDict, key: &str) -> Vec<Pixmap> {
    let Some(list) = d.lookup_value(key, None).filter(|v| v.type_().as_str() == "a(iiay)") else {
        return vec![];
    };
    let mut found: Vec<(i32, i32, Variant)> = list
        .iter()
        .filter_map(|p| {
            let (width, height) = (p.child_value(0).get::<i32>()?, p.child_value(1).get::<i32>()?);
            if !(1..=MAX_SIDE).contains(&width) || !(1..=MAX_SIDE).contains(&height) {
                return None;
            }
            let data = p.child_value(2);
            (data.fixed_array::<u8>().ok()?.len() == (width * height * 4) as usize).then_some((width, height, data))
        })
        .collect();
    found.sort_by_key(|p| p.0);
    let mut bytes = 0;
    found
        .into_iter()
        .take(MAX_PIXMAPS)
        .take_while(|&(width, height, _)| {
            bytes += (width * height * 4) as usize;
            bytes <= MAX_PIXMAP_BYTES
        })
        .filter_map(|(width, height, data)| {
            let argb = data.fixed_array::<u8>().ok()?;
            let rgba = argb.chunks_exact(4).flat_map(|c| [c[1], c[2], c[3], c[0]]).collect();
            Some(Pixmap { width, height, rgba })
        })
        .collect()
}

impl Props {
    pub fn parse(dict: &Variant) -> Props {
        if dict.type_().as_str() != "a{sv}" {
            return Props::default();
        }
        let d = VariantDict::new(Some(dict));
        let tip = d
            .lookup_value("ToolTip", None)
            .filter(|v| v.type_().as_str() == "(sa(iiay)ss)")
            .map(|v| {
                let text = |i, max| capped(v.child_value(i).str().unwrap_or_default(), max);
                (text(2, MAX_TITLE), text(3, MAX_BODY))
            })
            .unwrap_or_default();
        let mut props = Props {
            status: match string(&d, "Status").as_str() {
                "Passive" => Status::Passive,
                "NeedsAttention" => Status::NeedsAttention,
                _ => Status::Active,
            },
            item_is_menu: d.lookup_value("ItemIsMenu", None).and_then(|v| v.get::<bool>()).unwrap_or(false),
            // "/NO_DBUSMENU" é o que o Qt e o KDE mandam para "sem menu"
            menu: Some(whole(string(&d, "Menu"))).filter(|p| !p.is_empty() && p != "/" && p != "/NO_DBUSMENU"),
            icon_theme_path: whole(string(&d, "IconThemePath")),
            title: capped(&string(&d, "Title"), MAX_TITLE),
            tooltip: String::new(),
            name: whole(string(&d, "IconName")),
            pixmaps: pixmaps(&d, "IconPixmap"),
            attention_name: whole(string(&d, "AttentionIconName")),
            attention_pixmaps: pixmaps(&d, "AttentionIconPixmap"),
        };
        props.tooltip = tooltip(&tip, &props.title);
        props
    }

    /// O ícone a desenhar em `size` pixels: o nome vale mais que o pixmap; pedindo atenção, o de atenção.
    pub fn icon(&self, size: i32) -> Option<Icon> {
        let pick = |name: &str, list: &[Pixmap]| {
            if !name.is_empty() {
                return Some(Icon::Name(name.into()));
            }
            best(list, size).map(Icon::Pixmap)
        };
        let attention = (self.status == Status::NeedsAttention)
            .then(|| pick(&self.attention_name, &self.attention_pixmaps))
            .flatten();
        attention.or_else(|| pick(&self.name, &self.pixmaps))
    }

    /// O pixmap, para quando o nome do ícone não existe no tema.
    pub fn pixmap(&self, size: i32) -> Option<Pixmap> {
        let attention = (self.status == Status::NeedsAttention).then(|| best(&self.attention_pixmaps, size)).flatten();
        attention.or_else(|| best(&self.pixmaps, size))
    }

    /// Texto puro: o título e o corpo do ToolTip, ou o Title.
    pub fn tooltip(&self) -> &str {
        &self.tooltip
    }

    pub fn pixmap_bytes(&self) -> usize {
        self.pixmaps.iter().chain(&self.attention_pixmaps).map(|p| p.rgba.len()).sum()
    }
}
