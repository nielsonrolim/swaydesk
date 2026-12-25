//! O monitor principal: o que fica com as áreas de trabalho de números simples quando cada monitor tem as suas
//! (swaydesk-workspaces). É a chave primary_monitor do config.toml, que vale a partir do próximo login: trocá-la com a sessão
//! aberta renumeraria o que está em uso.
use std::path::PathBuf;

use swaydesk_common::config_edit::{self, Edit, Value};
use swaydesk_common::{config, dirs, resident};
use swaydesk_displays_logic::outputs::Output;
use swaydesk_workspaces_logic as areas;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Main {
    /// O nome da saída escolhida, ou do padrão
    pub chosen: String,
    /// O da que tem os números simples nesta sessão
    pub now: String,
}

fn known(outputs: &[Output]) -> Vec<areas::Output> {
    let convert = |o: &Output| areas::Output { name: o.name.clone(), identity: o.identity(), pin: None, active: o.active, x: i64::from(o.x) };
    outputs.iter().map(convert).collect()
}

/// O arquivo que o serviço das áreas mantém enquanto vale: sem ele (desligado, não instalado, ou com áreas presas no config da
/// pessoa), não há o que escolher.
pub fn state_file() -> PathBuf {
    areas::state_file(&resident::runtime_dir(), &std::env::var("SWAYSOCK").unwrap_or_default())
}

/// None quando não há o que escolher: um monitor só, ou as áreas por monitor sem valer nesta sessão.
pub fn current(outputs: &[Output]) -> Option<Main> {
    let config = config::load_quiet();
    if outputs.iter().filter(|o| o.active).count() < 2 || !config.enabled("workspaces_per_monitor") {
        return None;
    }
    let groups = areas::groups_of(&std::fs::read_to_string(state_file()).unwrap_or_default());
    let now = groups.into_iter().find(|(_, group)| *group == 0)?.0;
    let remembered = std::fs::read_to_string(dirs::state_dir().join(areas::FIRST_FILE)).ok();
    let wanted = Some(config.primary_monitor.as_str()).filter(|p| !p.is_empty());
    let chosen = areas::first(&known(outputs), wanted, remembered.as_deref().map(str::trim))?.name.clone();
    Some(Main { chosen, now })
}

/// Grava a escolha: a marca, o modelo e a série, que não mudam com a porta, ou o nome da saída se há outro monitor igual.
pub fn choose(outputs: &[Output], name: &str) -> Result<(), String> {
    let all = known(outputs);
    let Some(output) = all.iter().find(|o| o.name == name) else { return Ok(()) };
    let id = if output.identity.starts_with("Unknown Unknown") { output.name.clone() } else { areas::label(output, &all) };
    config_edit::write(&config::path(), &[Edit::Set("primary_monitor".into(), Value::Str(id))])
}
