//! A linha que os programas dos módulos escrevem: o JSON de hoje da Waybar, ou texto puro.
use serde_json::Value;

/// O que um módulo mostra.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Update {
    /// Marcação Pango; vazio esconde o módulo
    pub text: String,
    pub tooltip: String,
    pub classes: Vec<String>,
    pub alt: String,
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('\'', "&apos;").replace('"', "&quot;")
}

/// `escape`: o texto e a dica vêm sem marcação.
pub fn parse(line: &str, escape: bool) -> Update {
    let line = line.trim_end_matches(['\n', '\r']);
    let clean = |text: &str| if escape { escaped(text) } else { text.to_string() };
    let Ok(Value::Object(data)) = serde_json::from_str(line) else {
        return Update { text: clean(line), ..Update::default() };
    };
    let text = |key: &str| data.get(key).and_then(Value::as_str).unwrap_or_default();
    let classes = match data.get("class") {
        Some(Value::String(class)) => vec![class.clone()],
        Some(Value::Array(list)) => list.iter().filter_map(Value::as_str).map(str::to_string).collect(),
        _ => Vec::new(),
    };
    Update { text: clean(text("text")), tooltip: clean(text("tooltip")), classes, alt: text("alt").to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_json_line_of_a_module() {
        let update = parse(r#"{"text":"<b>9</b>","tooltip":"a\nb","class":"warn","alt":"none"}"#, false);
        assert_eq!((update.text.as_str(), update.tooltip.as_str(), update.alt.as_str()), ("<b>9</b>", "a\nb", "none"));
        assert_eq!(update.classes, ["warn"]);
        assert_eq!(parse(r#"{"text":"x","class":["a","b"]}"#, false).classes, ["a", "b"]);
    }

    #[test]
    fn plain_text_and_escaping() {
        assert_eq!(parse("<span>\u{2600}</span> 21C\n", false).text, "<span>\u{2600}</span> 21C");
        assert_eq!(parse(r#"{"text":"<a&'\">","tooltip":"<i>"}"#, true).text, "&lt;a&amp;&apos;&quot;&gt;");
        assert_eq!(parse(r#"{"tooltip":"<i>"}"#, true).tooltip, "&lt;i&gt;");
        // Um número ou uma lista soltos são texto, não a linha em JSON
        assert_eq!(parse("42", false).text, "42");
        assert_eq!(parse("", false), Update::default());
    }
}
