//! O JSON que o Sway manda. Quase sempre é válido; mas com uma janela em tela cheia uma conta dele pode dar 0/0, e ele
//! escreve `NaN` no `percent` das janelas da área, que o JSON não tem: a árvore inteira ficava ilegível para nós.

use serde_json::Value;

/// Uma resposta ou um evento do Sway. Um número que o JSON não tem (`NaN`, `Infinity`) vira `null`, e um título que não é
/// UTF-8 (janela X11 em Latin-1) não impede a leitura.
pub fn read(bytes: &[u8]) -> Option<Value> {
    if let Ok(value) = serde_json::from_slice(bytes) {
        return Some(value);
    }
    serde_json::from_str(&without_bad_numbers(&String::from_utf8_lossy(bytes))).ok()
}

/// O texto com `null` no lugar dos números que o JSON não tem; o que está entre aspas fica como está.
fn without_bad_numbers(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let (mut quoted, mut escaped) = (false, false);
    let mut word = String::new();
    // Uma palavra fora das aspas acaba no primeiro sinal que não é dela; o espaço no fim fecha a última
    for c in text.chars().chain(std::iter::once(' ')) {
        if !quoted && (c.is_alphanumeric() || matches!(c, '-' | '+' | '.' | '_')) {
            word.push(c);
            continue;
        }
        let bad = matches!(word.trim_start_matches('-').to_ascii_lowercase().as_str(), "nan" | "inf" | "infinity");
        out.push_str(if bad { "null" } else { &word });
        word.clear();
        out.push(c);
        if escaped {
            escaped = false;
        } else if quoted && c == '\\' {
            escaped = true;
        } else if c == '"' {
            quoted = !quoted;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn what_is_valid_is_read_as_it_is() {
        assert_eq!(read(br#"{"percent": 0.5, "name": "NaN -Infinity \" NaN", "nodes": []}"#), Some(json!({"percent": 0.5, "name": "NaN -Infinity \" NaN", "nodes": []})));
        assert_eq!(read(b" [1, null]\n"), Some(json!([1, null])));
    }

    #[test]
    fn a_number_json_does_not_have_becomes_null() {
        for bad in ["NaN", "-NaN", "nan", "-nan", "Infinity", "-Infinity", "inf", "-inf"] {
            let text = format!(r#"{{"percent": {bad}, "name": "a \\\" {bad}, b\\", "nodes": [{bad},{bad}], "width": -2147483648}}"#);
            let wanted = json!({"percent": null, "name": format!("a \\\" {bad}, b\\"), "nodes": [null, null], "width": -2147483648i64});
            assert_eq!(read(text.as_bytes()), Some(wanted), "{text}");
        }
    }

    #[test]
    fn a_title_that_is_not_utf8_is_read_too() {
        assert_eq!(read(b"{\"name\": \"caf\xe9 NaN\", \"percent\": NaN}"), Some(json!({"name": "caf\u{fffd} NaN", "percent": null})));
    }

    #[test]
    fn what_is_not_json_is_not_read() {
        for bad in [&b""[..], b"not json", b"{\"a\": NaNo}", b"{\"a\": ", b"\"NaN"] {
            assert_eq!(read(bad), None, "{bad:?}");
        }
    }
}
