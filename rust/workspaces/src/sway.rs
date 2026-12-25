//! A conversa com o Sway pelo swaymsg.
use std::io::{BufRead, BufReader};
use std::process::{Child, ChildStdout, Command, Stdio};

use serde_json::Value;

/// A resposta de um `swaymsg -t <what>`, ou None se o Sway não respondeu em 3 s.
pub fn get(what: &str) -> Option<Value> {
    let out = Command::new("timeout")
        .args(["-k", "1", "3", "swaymsg", "-r", "-t", what])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    serde_json::from_slice(&out.stdout).ok()
}

/// Roda um comando; Err com o que o Sway disse.
pub fn run(command: &str) -> Result<(), String> {
    let out = Command::new("timeout")
        .args(["-k", "1", "5", "swaymsg", "-r", "--", command])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|err| format!("swaymsg: {err}"))?;
    let replies: Vec<Value> = serde_json::from_slice(&out.stdout).map_err(|_| "no answer from Sway".to_string())?;
    let failed = |r: &&Value| r.get("success").and_then(Value::as_bool) != Some(true);
    match replies.iter().find(failed) {
        Some(reply) => Err(reply.get("error").and_then(Value::as_str).unwrap_or("?").to_string()),
        None => Ok(()),
    }
}

/// Pede ao Sway que ponha uma marca nos eventos: os de antes dela são do que já aconteceu.
pub fn tick(text: &str) -> bool {
    let sent = Command::new("timeout").args(["-k", "1", "3", "swaymsg", "-q", "-t", "send_tick", text]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
    sent.is_ok_and(|status| status.success())
}

/// O que interessa ao serviço.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// Uma saída entrou, saiu ou mudou
    Output,
    /// O config foi relido: as áreas que fixamos por comando se perderam
    Reload,
    /// Uma área mudou de tela
    Move,
    /// Uma área mudou de nome
    Rename,
    /// Uma área nasceu ou sumiu
    Came,
    /// Uma área veio à vista
    Focus { output: String, name: String },
    /// Uma marca que pedimos (`tick`)
    Tick(String),
}

impl Event {
    /// As telas ou o config mudaram.
    pub fn changes(&self) -> bool {
        matches!(self, Event::Output | Event::Reload)
    }
}

pub fn event(line: &str) -> Option<Event> {
    let value: Value = serde_json::from_str(line.trim()).ok()?;
    if let Some(payload) = value.get("payload").and_then(Value::as_str) {
        return Some(Event::Tick(payload.to_string()));
    }
    match value.get("change")?.as_str()? {
        "reload" => Some(Event::Reload),
        "move" => Some(Event::Move),
        "rename" => Some(Event::Rename),
        "init" | "empty" => Some(Event::Came),
        "focus" => {
            let text = |key: &str| Some(value.get("current")?.get(key)?.as_str()?.to_string());
            Some(Event::Focus { output: text("output")?, name: text("name")? })
        }
        _ => (value.get("current").is_none() && value.get("old").is_none()).then_some(Event::Output),
    }
}

/// O swaymsg que assina os eventos; o setpriv o faz morrer com este processo.
pub fn subscribe() -> std::io::Result<(Child, BufReader<ChildStdout>)> {
    let mut child = Command::new("setpriv")
        .args(["--pdeathsig", "TERM", "swaymsg", "-r", "-t", "subscribe", "-m", r#"["output","workspace","tick"]"#])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let stdout = child.stdout.take().ok_or_else(|| std::io::Error::other("no stdout"))?;
    Ok((child, BufReader::new(stdout)))
}

pub fn next_line(reader: &mut BufReader<ChildStdout>) -> Option<String> {
    let mut line = Vec::new();
    match reader.read_until(b'\n', &mut line) {
        Ok(n) if n > 0 => Some(String::from_utf8_lossy(&line).into_owned()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{event, Event};

    #[test]
    fn only_outputs_reloads_and_the_area_in_view_matter() {
        assert_eq!(event(r#"{"change": "unspecified"}"#), Some(Event::Output));
        assert_eq!(event(r#"{"change": "reload", "current": null, "old": null}"#), Some(Event::Reload));
        assert_eq!(event(r#"{"change": "focus", "current": {}, "old": {}}"#), None);
        assert_eq!(
            event(r#"{"change": "focus", "current": {"name": "13:3", "output": "DP-1"}, "old": {}}"#),
            Some(Event::Focus { output: "DP-1".into(), name: "13:3".into() })
        );
        assert_eq!(event(r#"{"change": "init", "current": {"name": "3", "output": "DP-1"}, "old": null}"#), Some(Event::Came));
        assert_eq!(event(r#"{"change": "rename", "current": {"name": "3: web", "output": "DP-1"}, "old": null}"#), Some(Event::Rename));
        assert_eq!(event(r#"{"change": "move", "current": {"name": "13:3", "output": "DP-1"}, "old": null}"#), Some(Event::Move));
        assert_eq!(event(r#"{"first": false, "payload": "x-1"}"#), Some(Event::Tick("x-1".into())));
        assert_eq!((event(r#"{"success": true}"#), event("garbage")), (None, None));
    }
}
