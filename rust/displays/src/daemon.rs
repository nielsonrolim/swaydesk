//! O serviço de perfis (`sway-displays daemon`, no laço do config do Sway) e o `sway-displays apply` (a
//! tampa do notebook, pelo bindswitch do config do Sway). O serviço: quando o conjunto de monitores
//! muda (plugar, desplugar) ou o config é relido, aplica o perfil guardado para o conjunto, como o kanshi.
//! Sem perfil, fica o que o Sway escolheu. Uma mudança feita à mão (swaymsg, o bindswitch da tampa) com o
//! mesmo conjunto não é desfeita: só a troca de conjunto e o reload contam.
//! Antes do perfil, o serviço e o apply desfazem uma prévia que ficou sem resposta (o app caiu com a pergunta
//! aberta), pelo arquivo pendente. Depois do perfil (aplicado agora ou não), as linhas `output` de layout do
//! 99-local.conf do usuário valem de novo: o que está escrito à mão vence o app, no login, no reload e ao plugar um
//! monitor.
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::mpsc;
use std::time::Duration;

use swaydesk_common::i18n::tr;
use swaydesk_common::resident;
use swaydesk_displays_logic::config::{commands, OutputConfig};
use swaydesk_displays_logic::local;
use swaydesk_displays_logic::outputs;
use swaydesk_displays_logic::pending;
use swaydesk_displays_logic::plan::{self, Plan};
use swaydesk_displays_logic::profiles::{self, Profiles};

use crate::sway::{self, Event};
use crate::{given_up, preview_active, take_preview_lock, wake, warn, PROGRAM};

/// Espera depois do último evento: plugar um monitor gera vários seguidos
const SETTLE: Duration = Duration::from_millis(500);

/// Sem nenhuma tela ligada, com duas placas: a pausa antes de olhar de novo sem evento (`plan::look_again`)
const LOOK: Duration = Duration::from_secs(2);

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
    keep_given_up(true, true);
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
/// de cada vez (`plan::rescue_step`), até o `--custom`. Com duas placas de vídeo, desiste antes das telas da segunda.
/// Devolve se há alguma tela ligada no fim (ou se o Sway não respondeu).
pub fn rescue_screens(why: &str) -> bool {
    // O serviço e o apply da tampa ao mesmo tempo: um de cada vez, e o segundo já encontra a tela ligada
    let _turn = resident::take_lock(&resident::lockfile("sway-displays-rescue"), Duration::from_secs(10));
    let mut step = 0;
    loop {
        std::thread::sleep(Duration::from_millis(match step {
            0 => 0,
            1 => 1000,
            _ => 700,
        }));
        let Some(now) = sway::get_outputs() else { return true };
        let second = second_card(&now);
        let Some(command) = plan::rescue_step(&now, &second, step) else {
            if !plan::needs_rescue(&now) {
                if step > 0 {
                    report_rescue(&now, &second, why);
                }
                return true;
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
        Some(now) if now.iter().any(|o| o.active) => {
            report_rescue(&now, &second_card(&now), why);
            true
        }
        _ => {
            warn(&format!("no screen is on, and Sway did not turn any on ({why})"));
            false
        }
    }
}

/// O WLR_DRM_DEVICES do Sway, que o passa a este serviço
pub fn devices() -> Option<String> {
    std::env::var("WLR_DRM_DEVICES").ok()
}

/// O /sys/class/drm; o headless-displays.sh põe outro no lugar
pub fn drm_root() -> PathBuf {
    std::env::var_os("SWAYDESK_DRM_ROOT").map_or_else(|| plan::DRM_ROOT.into(), PathBuf::from)
}

/// As telas ligadas à segunda placa de vídeo
fn second_card(now: &[outputs::Output]) -> Vec<String> {
    plan::second_card_outputs(now, devices().as_deref(), &drm_root())
}

/// O Sway abriu mais de uma placa de vídeo?
fn two_cards() -> bool {
    devices().is_some_and(|d| d.contains(':'))
}

/// O Sway tentou a segunda placa outra vez (o reload esquece o `disable` do resgate)? A que acendeu sai da lista; a que
/// continua sem mostrar nada volta a ficar desligada, mesmo com a tela da principal ligada (`plan::drop_again`). Devolve se
/// mandou desligar; com `may_drop` falso, só tira da lista as que acenderam
fn keep_given_up(reread: bool, may_drop: bool) -> bool {
    let given = given_up::load();
    if given.is_empty() {
        return false;
    }
    let Some(list) = sway::get_outputs() else { return false };
    let left = plan::still_given_up(&given, &list);
    if left != given {
        given_up::store(&left);
    }
    if !may_drop {
        return false;
    }
    let Some(command) = plan::drop_again(&list, &left, reread) else { return false };
    warn(&format!("the other graphics card still can't show the desktop: {} stays off", left.join(", ")));
    if let Err(err) = sway::run(&command) {
        warn(&format!("could not turn it off: {err}"));
    }
    true
}

/// O que a rede de segurança fez, no log. Se as telas da segunda placa ficaram desligadas, também um aviso: sem ele, o
/// monitor ligado ao computador só pareceria quebrado
fn report_rescue(now: &[outputs::Output], second: &[String], why: &str) {
    let off: Vec<&str> = now.iter().filter(|o| !o.active && second.contains(&o.name)).map(|o| o.name.as_str()).collect();
    let names: Vec<String> = off.iter().map(|name| name.to_string()).collect();
    given_up::store(&plan::given_up_after(&given_up::load(), now, &names));
    if off.is_empty() {
        warn(&format!("no screen was on: turned every screen on ({why})"));
        return;
    }
    warn(&format!(
        "no screen was on: turned on only the main graphics card's ({why}); off until the next login or reload, on the other card: {}",
        off.join(", ")
    ));
    swaydesk_common::i18n::init(&swaydesk_common::config::load());
    let title = tr("The external monitor could not be turned on");
    let body = tr("The graphics card it is connected to (%s) could not show the desktop. It stays off until you log in again.")
        .replacen("%s", &off.join(", "), 1);
    // Um processo à parte, que o apply da tampa não espera; no login, o serviço de notificações pode ainda estar abrindo
    let child = sway::child_env(&mut std::process::Command::new("timeout"))
        .args(["30", "sh", "-c", "until notify-send \"$@\"; do sleep 2; done", "sh"])
        .args(["-a", "Swaydesk", "-i", "video-display", &title, &body])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    if let Ok(mut child) = child {
        std::thread::spawn(move || child.wait());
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
    let two_cards = two_cards();
    if two_cards {
        wake::watch();
    }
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
    let mut gave_up = false;
    let mut looks = 0;
    // Quantas vezes seguidas foi preciso desligar de novo sem um reload: o `disable` também gera um evento, e um que o Sway
    // não consegue cumprir se repetiria sem fim
    let mut dropped = 0;
    loop {
        let again = two_cards && sway::get_outputs().is_some_and(|list| plan::look_again(&list, two_cards, looks));
        let first = if again { rx.recv_timeout(LOOK) } else { rx.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected) };
        let mut reload = first == Ok(Event::Reload);
        match first {
            Err(mpsc::RecvTimeoutError::Timeout) => looks += 1,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Ok(_) => {
                looks = 0;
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
            }
        }
        // O app Telas está mostrando uma prévia ("Manter ou desfazer"): ele cuida do resultado. O conjunto de
        // antes fica guardado: depois da prévia, só um monitor plugado ou tirado nesse meio tempo (o conjunto
        // diferente) ou um reload aplicam o perfil. Sem isso, a próxima mudança à mão seria desfeita
        if preview_active() {
            continue;
        }
        restore_pending(if reload { "reload" } else { "screens changed" });
        if reload {
            dropped = 0; // o apply_profile, abaixo, cuida delas
        } else if keep_given_up(false, dropped < 3) {
            dropped += 1;
        } else if dropped < 3 {
            dropped = 0;
        }
        let Some(list) = sway::get_outputs() else { continue };
        let set = current_set(&list);
        if reload || last.as_ref() != Some(&set) {
            last = apply_profile(if reload { "reload" } else { "screens changed" });
            gave_up = false;
        } else if !plan::needs_rescue(&list) {
            gave_up = false;
        } else if plan::rescue_between_sets(&list, &second_card(&list), gave_up) {
            gave_up = !rescue_screens("no screen on");
        }
    }
    // O swaymsg terminou: o Sway saiu ou reiniciou o IPC. O laço do config decide se abre de novo
    let _ = child.kill();
    let _ = child.wait();
    ExitCode::FAILURE
}
