//! O serviço de perfis (`sway-displays daemon`, no laço do config do Sway) e o `sway-displays apply` (a
//! tampa do notebook, pelo bindswitch do config do Sway). O serviço: quando o conjunto de monitores
//! muda (plugar, desplugar) ou o config é relido, aplica o perfil guardado para o conjunto, como o kanshi.
//! Sem perfil, fica o que o Sway escolheu. Uma mudança feita à mão (swaymsg, o bindswitch da tampa) com o
//! mesmo conjunto não é desfeita: só a troca de conjunto e o reload contam.
//! Antes do perfil, o serviço e o apply desfazem uma prévia que ficou sem resposta (o app caiu com a pergunta
//! aberta), pelo arquivo pendente. Depois do perfil (aplicado agora ou não), as linhas `output` de layout do
//! 99-local.conf do usuário valem de novo: o que está escrito à mão vence o app, no login, no reload e ao plugar um
//! monitor.
use std::process::ExitCode;
use std::sync::mpsc;
use std::time::Duration;

use swaydesk_common::resident;
use swaydesk_displays_logic::config::{commands, OutputConfig};
use swaydesk_displays_logic::local;
use swaydesk_displays_logic::outputs;
use swaydesk_displays_logic::pending;
use swaydesk_displays_logic::plan::{self, Plan};
use swaydesk_displays_logic::profiles::{self, Profiles};

use crate::sway::{self, Event};
use crate::{preview_active, take_preview_lock, warn, PROGRAM};

/// Espera depois do último evento: plugar um monitor gera vários seguidos
const SETTLE: Duration = Duration::from_millis(500);

/// Cada saída ligada ou desligada, para conferir depois de aplicar
pub fn switches(configs: &[(String, OutputConfig)]) -> Vec<(String, bool)> {
    configs.iter().map(|(name, config)| (name.clone(), config.enabled)).collect()
}

/// O conjunto atual, ordenado
fn current_set(list: &[outputs::Output]) -> Vec<String> {
    profiles::set_of(&outputs::keys(list))
}

/// Aplica o perfil do conjunto, se houver e se for preciso, e depois confere que alguma tela ficou ligada.
/// Devolve o conjunto visto (None: não leu).
pub fn apply_profile(why: &str) -> Option<Vec<String>> {
    let list = sway::get_outputs()?;
    let set = current_set(&list);
    let profiles = Profiles::load(&profiles::path()).unwrap_or_else(|err| {
        warn(&format!("ignoring the profiles: {err}"));
        Profiles::default()
    });
    match plan::plan(&list, &profiles, plan::lid_closed(plan::LID_ROOT.as_ref())) {
        Plan::NoProfile | Plan::Already => {}
        Plan::Refused => warn("the profile would turn every screen off: not applied"),
        Plan::Apply(configs) => match sway::run_checked(&commands(&configs), &switches(&configs)) {
            Ok(()) => warn(&format!("applied the profile for {} screen(s) ({why})", configs.len())),
            Err(err) => warn(&format!("could not apply the profile: {err}")),
        },
    }
    // Também sem perfil aplicado agora: no login e no reload, o Sway leu o 90-displays.conf, e um `output *
    // allow_tearing` do usuário só vence mandado pelo nome (local::commands)
    apply_local(why);
    // A rede de segurança: nenhuma tela ligada (um perfil ou um config de outro conjunto) liga todas. O
    // Aplicar do app tem a volta em 15 s; isto cobre o que o Sway e o serviço fazem sozinhos
    rescue_screens(why);
    Some(set)
}

/// As linhas `output` de layout do 99-local.conf, de novo por cima do perfil (o Sway as leu depois do
/// 90-displays.conf, e o perfil acabou de passar por cima delas). Sem o arquivo, nada.
fn apply_local(why: &str) {
    let Ok(text) = std::fs::read_to_string(local::path()) else { return };
    let list = sway::get_outputs().unwrap_or_default();
    let internal: Vec<String> = list.iter().filter(|o| outputs::is_internal(&o.name)).map(|o| o.identity()).collect();
    let lines = local::with_lid(local::layout_lines(&text), plan::lid_closed(plan::LID_ROOT.as_ref()), &internal);
    let names: Vec<String> = list.iter().map(|o| o.name.clone()).collect();
    let command = local::commands(&lines, &names);
    if command.is_empty() {
        return;
    }
    let numbers: Vec<String> = lines.iter().map(|l| l.line.to_string()).collect();
    match sway::run(&command) {
        Ok(()) => warn(&format!("99-local.conf wins over the profile: lines {} ({why})", numbers.join(", "))),
        Err(err) => warn(&format!("99-local.conf, lines {}: {err}", numbers.join(", "))),
    }
}

/// Se nenhuma tela está ligada, liga todas e confere no Sway que ligou. O Sway responde "ok" mesmo quando o
/// backend recusa (o "Backend commit failed" do sway.log, visto numa VM logo depois de um disable, e o modo
/// preferido enorme, que ele não liga): tenta de novo depois de uma pausa e, depois, com um modo explícito
/// de cada vez (`plan::rescue_step`), até o `--custom`.
pub fn rescue_screens(why: &str) {
    let mut step = 0;
    loop {
        std::thread::sleep(Duration::from_millis(match step {
            0 => 0,
            1 => 1000,
            _ => 700,
        }));
        let Some(now) = sway::get_outputs() else { return };
        let Some(command) = plan::rescue_step(&now, step) else {
            if !plan::needs_rescue(&now) {
                if step > 0 {
                    warn(&format!("no screen was on: turned every screen on ({why})"));
                }
                return;
            }
            break; // todos os passos tentados
        };
        if let Err(err) = sway::run(&command) {
            warn(&format!("no screen is on, and turning them on failed: {err}"));
        }
        step += 1;
    }
    std::thread::sleep(Duration::from_millis(500));
    match sway::get_outputs() {
        Some(now) if now.iter().any(|o| o.active) => warn(&format!("no screen was on: turned every screen on ({why})")),
        _ => warn(&format!("no screen is on, and Sway did not turn any on ({why})")),
    }
}

/// Volta ao layout de antes, agora; se nem isso pega, a rede de segurança
pub fn undo(previous: &[(String, OutputConfig)], why: &str) {
    if let Err(err) = sway::run_checked(&commands(previous), &switches(previous)) {
        warn(&format!("could not restore: {err}"));
        rescue_screens(why);
    }
}

/// Uma prévia que ficou sem resposta (o app caiu com a pergunta aberta) volta ao layout de antes: ao abrir o
/// app e, no serviço, a cada evento das telas, no reload e no apply (o app pode não abrir de novo, e a tela
/// pode estar apagada). Só se nenhuma janela segura a trava (a dela ainda está na tela). A trava vem antes da
/// leitura: um Manter no meio apaga o arquivo, e o texto lido antes desfaria um layout já confirmado
pub fn restore_pending(why: &str) {
    let Some(file) = pending::path() else { return };
    if !file.exists() {
        return;
    }
    let Some(_lock) = take_preview_lock() else { return };
    let Ok(text) = std::fs::read_to_string(&file) else { return };
    let names: Option<Vec<String>> = sway::get_outputs().map(|list| list.into_iter().map(|o| o.name).collect());
    match (pending::from_json(&text), names) {
        (Some(previous), Some(names)) if pending::same_outputs(&previous, &names) => {
            warn(&format!("a preview was left without an answer: undoing ({why})"));
            undo(&previous, "pending");
        }
        (Some(_), Some(_)) => warn("a preview was left without an answer, but the screens changed: not undoing"),
        (Some(_), None) => return, // sem o Sway agora: fica para a próxima vez
        (None, _) => warn(&format!("ignoring an unreadable {}", file.display())),
    }
    let _ = std::fs::remove_file(&file);
}

/// `apply`: aplica o perfil do conjunto agora (a tampa abriu ou fechou, ou chamado à mão). Fora da prévia do app.
pub fn apply_now() -> ExitCode {
    if !preview_active() {
        restore_pending("apply");
        apply_profile("apply");
    }
    ExitCode::SUCCESS
}

pub fn run() -> ExitCode {
    resident::set_process_name(PROGRAM);
    // Um só serviço por sessão: o segundo sai com o 4, que a unit do systemd não reabre (o laço da sessão
    // só para no 3). Este não grava arquivo de PID
    let Some(_lock) = resident::take_lock(&resident::lockfile("sway-displays-daemon"), Duration::ZERO) else {
        return resident::another_instance("swaydesk-displays", PROGRAM, None);
    };
    let (mut child, mut reader) = match sway::subscribe() {
        Ok(pair) => pair,
        Err(err) => {
            warn(&format!("swaymsg: {err}"));
            return ExitCode::FAILURE;
        }
    };
    let (tx, rx) = mpsc::channel::<Event>();
    std::thread::spawn(move || {
        while let Some(line) = sway::next_line(&mut reader) {
            if let Some(event) = sway::event(&line) {
                if tx.send(event).is_err() {
                    break;
                }
            }
        }
    });
    // Assinado antes de ler: um monitor plugado no meio não se perde
    let mut last = if preview_active() {
        sway::get_outputs().map(|list| current_set(&list))
    } else {
        restore_pending("start");
        apply_profile("start")
    };
    while let Ok(first) = rx.recv() {
        let mut reload = first == Event::Reload;
        loop {
            match rx.recv_timeout(SETTLE) {
                Ok(event) => reload |= event == Event::Reload,
                Err(mpsc::RecvTimeoutError::Timeout) => break,
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return ExitCode::FAILURE;
                }
            }
        }
        // O app Telas está mostrando uma prévia ("Manter ou desfazer"): ele cuida do resultado. O conjunto de
        // antes fica guardado: depois da prévia, só um monitor plugado ou tirado nesse meio tempo (o conjunto
        // diferente) ou um reload aplicam o perfil. Sem isso, a próxima mudança à mão seria desfeita
        if preview_active() {
            continue;
        }
        restore_pending(if reload { "reload" } else { "screens changed" });
        let Some(list) = sway::get_outputs() else { continue };
        let set = current_set(&list);
        if reload || last.as_ref() != Some(&set) {
            last = apply_profile(if reload { "reload" } else { "screens changed" });
        }
    }
    // O swaymsg terminou: o Sway saiu ou reiniciou o IPC. O laço do config decide se abre de novo
    let _ = child.kill();
    let _ = child.wait();
    ExitCode::FAILURE
}
