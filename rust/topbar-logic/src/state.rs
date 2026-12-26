//! O que a barra sabe do Sway, a partir das respostas do swaymsg.
use serde_json::Value;
use swaydesk_workspaces_logic::{workspaces, Workspace};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub workspaces: Vec<Workspace>,
    /// O modo de atalhos em uso; "default" é o normal. None quando só esta pergunta ficou sem resposta
    pub mode: Option<String>,
}

/// Das respostas de `get_workspaces` e `get_binding_state`. None sem a lista: a barra fica com o que já mostrava.
pub fn parse(areas: &Value, binding: Option<&Value>) -> Option<State> {
    areas.as_array()?;
    let mode = binding.and_then(|b| b.get("name")).and_then(Value::as_str);
    Some(State { workspaces: workspaces(areas), mode: mode.map(str::to_string) })
}

impl State {
    /// A leitura nova no lugar desta; o modo que ela não soube fica o de antes.
    pub fn replace(&mut self, new: State) {
        let mode = new.mode.or_else(|| self.mode.take());
        *self = State { mode, ..new };
    }
}

/// Se a linha de um evento pode mudar a barra. Das janelas, o título, o foco, as marcas e a tela cheia não mudam (e o
/// título muda o tempo todo); abrir, fechar e mover mudam quais áreas estão vazias.
pub fn matters(event: &str) -> bool {
    let value: Value = serde_json::from_str(event.trim()).unwrap_or_default();
    let change = value.get("change").and_then(Value::as_str).unwrap_or_default();
    value.get("container").is_none() || !["title", "focus", "mark", "fullscreen_mode"].contains(&change)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn workspaces_and_binding_mode() {
        let areas = json!([{"name": "13:3", "output": "DP-1", "visible": true, "focused": true, "focus": [7]}]);
        let state = parse(&areas, Some(&json!({"name": "resize"}))).unwrap();
        assert_eq!(state.workspaces.len(), 1);
        assert_eq!((state.workspaces[0].name.as_str(), state.workspaces[0].focused), ("13:3", true));
        assert_eq!(state.mode.as_deref(), Some("resize"));
    }

    #[test]
    fn the_events_that_can_change_the_bar() {
        assert!(matters(r#"{"change":"focus","current":{},"old":{}}"#));
        assert!(matters(r#"{"change":"resize","pango_markup":false}"#));
        for change in ["new", "close", "move", "floating", "urgent"] {
            assert!(matters(&format!(r#"{{"change":"{change}","container":{{}}}}"#)), "{change}");
        }
        for change in ["title", "focus", "mark", "fullscreen_mode"] {
            assert!(!matters(&format!(r#"{{"change":"{change}","container":{{}}}}"#)), "{change}");
        }
        assert!(matters("garbage"));
    }

    #[test]
    fn no_mode_answer_keeps_the_mode_and_a_bad_list_is_nothing() {
        let mut state = parse(&json!([]), Some(&json!({"name": "resize"}))).unwrap();
        let areas = json!([{"name": "1", "output": "DP-1", "visible": true, "focused": true, "focus": []}]);
        for binding in [None, Some(json!({"success": false}))] {
            state.replace(parse(&areas, binding.as_ref()).unwrap());
            assert_eq!((state.mode.as_deref(), state.workspaces.len()), (Some("resize"), 1));
        }
        state.replace(parse(&areas, Some(&json!({"name": "default"}))).unwrap());
        assert_eq!(state.mode.as_deref(), Some("default"));
        assert_eq!(parse(&json!({"success": false}), None), None);
    }
}
