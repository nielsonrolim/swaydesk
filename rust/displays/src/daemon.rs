//! O serviço de perfis (`sway-displays daemon`, no laço do config do Sway) e o `sway-displays apply` (a
//! tampa do notebook, pelo bindswitch do config do Sway). O serviço: quando o conjunto de monitores
//! muda (plugar, desplugar) ou o config é relido, aplica o perfil guardado para o conjunto, como o kanshi.
//! Sem perfil, fica o que o Sway escolheu. Uma mudança feita à mão (swaymsg, o bindswitch da tampa) com o
//! mesmo conjunto não é desfeita: só a troca de conjunto e o reload contam.
//! Antes do perfil, o serviço e o apply desfazem uma prévia que ficou sem resposta (o app caiu com a pergunta
//! aberta), pelo arquivo pendente. Depois do perfil (aplicado agora ou não), as linhas `output` de layout do
//! 99-local.conf do usuário valem de novo: o que está escrito à mão vence o app, no login, no reload e ao plugar um
//! monitor.
use std::fs::File;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use swaydesk_common::i18n::tr;
use swaydesk_common::resident;
use swaydesk_displays_logic::config::{commands, OutputConfig};
use swaydesk_displays_logic::lid::{self, Step};
use swaydesk_displays_logic::local;
use swaydesk_displays_logic::outputs;
use swaydesk_displays_logic::pending;
use swaydesk_displays_logic::plan::{self, Plan};
use swaydesk_displays_logic::profiles::{self, Profiles};
use swaydesk_displays_logic::resume;

use crate::sway::{self, Event};
use crate::{given_up, lid_mark, preview_active, take_preview_lock, wake, warn, PROGRAM};

/// Espera depois do último evento: plugar um monitor gera vários seguidos
const SETTLE: Duration = Duration::from_millis(500);
/// De quanto em quanto tempo, nessa espera, ver se a tampa fechada ficou sem nenhuma tela: o Sway avisa antes de a saída sair da lista
const LOOK_IN_SETTLE: Duration = Duration::from_millis(100);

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

/// As pausas (ms) antes de cada tentativa. O Sway responde "ok" mesmo quando o backend recusa ligar a tela: é preciso conferir e repetir
const PAUSES: [u64; 4] = [0, 300, 1000, 2000];

/// A vez de mexer nas telas: o serviço, o `apply` da tampa e o app decidem e mandam um de cada vez. Sem ela em 15 s, segue mesmo assim:
/// uma tela apagada é pior que dois comandos juntos
pub fn take_turn() -> Option<File> {
    resident::take_lock(&resident::lockfile("sway-displays-turn"), Duration::from_secs(15))
}

fn load_profiles() -> Profiles {
    Profiles::load(&profiles::path()).unwrap_or_else(|err| {
        warn(&format!("ignoring the profiles: {err}"));
        Profiles::default()
    })
}

/// O perfil do conjunto. Cada tentativa decide de novo: a tampa ou o cabo podem ter mudado desde a anterior, e repetir o comando de antes
/// apagaria uma tela que acabou de voltar
fn run_plan(why: &str) {
    for (attempt, pause) in PAUSES.iter().enumerate() {
        std::thread::sleep(Duration::from_millis(*pause));
        let Some(list) = sway::get_outputs() else { return };
        let (profiles, closed) = (load_profiles(), lid_closed());
        let plan = if closed && !may_turn_off() { plan::plan_beside(&list, &profiles) } else { plan::plan(&list, &profiles, closed, &unlit()) };
        let configs = match plan {
            Plan::Already if attempt > 0 => return warn(&format!("applied the profile for {} screen(s) ({why})", list.len())),
            Plan::NoProfile | Plan::Already => return,
            Plan::Refused => return warn("the profile would turn every screen off: not applied"),
            Plan::Apply(configs) => configs,
        };
        // Depois da primeira vez, só importa o que não ligou ou não desligou: um modo ou uma escala que o Sway arredonda fica
        let off = |o: &&outputs::Output| configs.iter().any(|(name, config)| *name == o.name && config.enabled != o.active);
        let missing: Vec<&str> = list.iter().filter(off).map(|o| o.name.as_str()).collect();
        if attempt > 0 && missing.is_empty() {
            return warn(&format!("applied the profile for {} screen(s) ({why})", configs.len()));
        }
        if attempt + 1 == PAUSES.len() {
            return warn(&format!("could not apply the profile: the screen did not switch: {}", missing.join(", ")));
        }
        if configs.iter().any(|(name, config)| !config.enabled && outputs::is_internal(name)) {
            if let Some(mark) = plan::profile_mark(&list, &profiles, closed) {
                lid_mark::store(Some(&mark));
            }
        }
        if let Err(err) = sway::run(&commands(&configs)) {
            return warn(&format!("could not apply the profile: {err}"));
        }
    }
}

/// As saídas que não mostram nada, mesmo que o Sway as dê como acesas
fn unlit() -> Vec<String> {
    let mut names = given_up::load();
    names.extend(given_up::dark());
    names.extend(given_up::falling());
    names
}

/// A tampa sem perfil salvo ([`lid`]): apaga ou religa a tela interna, e confere. `moved`: veja o `lid::State`
fn settle_lid(moved: bool, why: &str) {
    settle_lid_with(moved, true, why);
}

/// `use_profile` falso: só a marca conta, mesmo que o conjunto tenha um perfil
fn settle_lid_with(moved: bool, use_profile: bool, why: &str) {
    let (mut turned_off, mut asked_profile) = (false, false);
    for pause in PAUSES {
        std::thread::sleep(Duration::from_millis(pause));
        let Some(list) = sway::get_outputs() else { return };
        let (mark, given_up, closed) = (lid_mark::load(), unlit(), lid_closed());
        // Com a pergunta do app na tela, o perfil inteiro passaria por cima da prévia: só a interna, pela marca
        let profile = if !use_profile || preview_active() { None } else { plan::wish(&list, &load_profiles()) };
        let state = lid::State { outputs: &list, lid_closed: closed, profile, mark: mark.as_ref(), given_up: &given_up, moved };
        let command = match lid::step(&state) {
            Step::Nothing => return,
            // Com a pergunta do app na tela, o Desfazer ainda pode apagar a interna de novo: a marca espera
            Step::Forget if preview_active() => return,
            Step::Forget => {
                lid_mark::store(None);
                return;
            }
            // Uma vez só: uma linha do 99-local.conf pode desligar a interna por cima do perfil, e aí foi a pessoa
            Step::Profile if asked_profile => {
                if !lid_closed() && !preview_active() {
                    lid_mark::store(None);
                }
                return;
            }
            Step::Profile => {
                asked_profile = true;
                run_plan(why);
                apply_local(why);
                continue;
            }
            Step::Off { .. } if !may_turn_off() => return,
            Step::Off { mark, names } => {
                if !lid_mark::store(Some(&mark)) {
                    return;
                }
                turned_off = true;
                warn(&format!("the lid is closed: turning {} off ({why})", names.join(", ")));
                let safe = names.iter().filter(|name| swaydesk_displays_logic::config::safe_name(name));
                safe.map(|name| format!("output {name} disable")).collect::<Vec<_>>().join("; ")
            }
            Step::On(configs) => {
                if let (true, true, Some(mark)) = (turned_off, closed, mark) {
                    // O monitor caiu quando a interna apagou (e não foi a tampa que abriu): com ele, não outra vez
                    lid_mark::store(Some(&lid::Mark { refused: true, ..mark }));
                }
                if !given_up::dark().is_empty() {
                    given_up::set_lit_for_dark(true);
                }
                warn(&format!("turning the laptop screen on ({why})"));
                let safe = configs.iter().filter(|(name, _)| swaydesk_displays_logic::config::safe_name(name));
                safe.map(|(name, args)| format!("output {name} {args}")).collect::<Vec<_>>().join("; ")
            }
        };
        if let Err(err) = sway::run(&command) {
            warn(&format!("the lid: {err}"));
        }
    }
}

/// Aplica o perfil do conjunto, se houver e se for preciso, e depois confere que alguma tela ficou ligada.
/// Devolve o conjunto visto (None: não leu).
fn apply_profile(why: &str) -> Option<Vec<String>> {
    let list = sway::get_outputs()?;
    let set = current_set(&list);
    run_plan(why);
    // Também sem perfil aplicado agora: no login e no reload, o Sway leu o 90-displays.conf, e um `output *
    // allow_tearing` do usuário só vence mandado pelo nome (local::commands)
    apply_local(why);
    keep_given_up(true, true);
    settle_lid(true, why);
    // O arranjo inteiro acabou de valer: com um monitor a mostrar imagem, a interna já está como ele a quer
    if sway::get_outputs().is_some_and(|list| lid::monitor_lit(&list, &unlit())) {
        given_up::set_lit_for_dark(false);
    }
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
    let lines = local::with_lid(local::layout_lines(&text), lid_closed(), &internal);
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

/// A tampa está fechada? O headless-displays-lid.sh põe outra pasta no lugar da do kernel
pub fn lid_closed() -> bool {
    plan::lid_closed(&std::env::var_os("SWAYDESK_LID_ROOT").map_or_else(|| plan::LID_ROOT.into(), PathBuf::from))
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

/// O layout de antes, com a interna que a tampa apagou acesa se ela já abriu (`plan::undone_with_lid`), e sem apagar a única tela acesa: a
/// interna que ele tem desligada só apaga depois de um monitor acender
pub fn switch_back(previous: &[(String, OutputConfig)]) -> Result<(), String> {
    let send = |layout: &[(String, OutputConfig)]| sway::run_checked(&commands(layout), &switches(layout));
    let Some(list) = sway::get_outputs() else { return send(previous) };
    let previous = match (lid_closed(), lid_mark::load()) {
        (false, Some(mark)) => plan::undone_with_lid(&list, previous, &load_profiles(), &mark),
        _ => previous.to_vec(),
    };
    let lit = |list: &[outputs::Output]| lid::monitor_lit(list, &unlit());
    let first = plan::undone_with_a_screen(&list, &previous, lit(&list));
    let result = send(&first);
    if first != previous && sway::get_outputs().is_some_and(|list| lit(&list)) {
        return send(&previous);
    }
    result
}

/// Volta ao layout de antes, agora; se nem isso pega, a rede de segurança
pub fn undo(previous: &[(String, OutputConfig)], why: &str) {
    if let Err(err) = switch_back(previous) {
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

/// Há um serviço no ar, que religa a interna quando a tampa abre ou o monitor some?
fn service_runs() -> bool {
    resident::take_lock(&resident::lockfile("sway-displays-daemon"), Duration::ZERO).is_none()
}

/// A tampa fechada pode apagar a interna? Sem o serviço, ou com displays = false, ela só acende: ninguém a religaria se o cabo saísse
fn may_turn_off() -> bool {
    swaydesk_common::config::load().enabled("displays") && service_runs()
}

/// A tampa mudou com a pergunta do app na tela, e o serviço a deixou passar: vale agora. Com uma pergunta nova na tela (outro Aplicar teve a
/// vez antes), só acende, e o resto espera a resposta: o arranjo guardado passaria por cima do que a pessoa está a ver
pub fn catch_up() {
    let why = "the lid moved during the preview";
    let end = Instant::now() + Duration::from_secs(60);
    let _turn = loop {
        let turn = take_turn();
        if !preview_active() {
            break turn;
        }
        settle_lid(false, why);
        drop(turn);
        if Instant::now() > end {
            return;
        }
        std::thread::sleep(Duration::from_millis(300));
    };
    if may_turn_off() {
        apply_profile(why);
    } else {
        settle_lid_with(false, false, why);
    }
}

/// `apply`: aplica o perfil do conjunto agora (a tampa abriu ou fechou, ou chamado à mão). Com a prévia do app na tela, só acende
/// a interna: a tampa que abre não espera a resposta.
pub fn apply_now() -> ExitCode {
    let _turn = take_turn();
    // A tampa abriu: o monitor que caía cada vez que a interna apagava ganha outra chance quando ela fechar
    if !lid_closed() {
        given_up::set_falling(&[]);
    }
    if preview_active() {
        settle_lid(false, "apply");
    } else {
        restore_pending("apply");
        apply_profile("apply");
    }
    ExitCode::SUCCESS
}

/// A tampa abriu com os perfis automáticos desligados (displays = false): a tela que ela apagou antes disso volta, e nada mais muda
pub fn relight_now() -> ExitCode {
    let _turn = take_turn();
    if !lid_closed() && lid_mark::load().is_some() {
        settle_lid_with(true, false, "lid");
    }
    ExitCode::SUCCESS
}

pub fn run() -> ExitCode {
    resident::set_process_name(PROGRAM);
    // Um só serviço por sessão: o segundo sai com o 4, que a unit do systemd não reabre (o laço da sessão
    // só para no 3). Este não grava arquivo de PID
    // O segundo de espera é pelo app, que pega a trava por um instante para saber se há um serviço
    let Some(_lock) = resident::take_lock(&resident::lockfile("sway-displays-daemon"), Duration::from_secs(1)) else {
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
    let checks = wake::watch(tx.clone(), two_cards);
    std::thread::spawn(move || {
        while let Some(line) = sway::next_line(&mut reader) {
            if let Some(event) = sway::event(&line) {
                if tx.send(event).is_err() {
                    return;
                }
            }
        }
        // O `wake` guarda outro remetente: o canal não fecha sozinho
        let _ = tx.send(Event::Closed);
    });
    // Assinado antes de ler: um monitor plugado no meio não se perde
    let turn = take_turn();
    let mut last = if preview_active() {
        sway::get_outputs().map(|list| current_set(&list))
    } else {
        restore_pending("start");
        apply_profile("start")
    };
    drop(turn);
    // As telas do último olhar
    let mut seen = sway::get_outputs().unwrap_or_default();
    let mut gave_up = false;
    let mut looks = 0;
    // Quantas vezes seguidas foi preciso desligar de novo sem um reload: o `disable` também gera um evento, e um que o Sway
    // não consegue cumprir se repetiria sem fim
    let mut dropped = 0;
    // Nenhum monitor estava aceso no último olhar: com a tampa fechada, a interna apaga quando um voltar, mesmo com o mesmo conjunto. A tampa
    // não entra na conta: ela fecha sem nenhum aviso do Sway
    let without = || sway::get_outputs().is_none_or(|list| !lid::monitor_lit(&list, &unlit()));
    let mut no_monitor = without();
    let mut returns = lid::Returns::default();
    loop {
        let again = two_cards && sway::get_outputs().is_some_and(|list| plan::look_again(&list, two_cards, looks));
        let first = if again { rx.recv_timeout(LOOK) } else { rx.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected) };
        let mut reload = first == Ok(Event::Reload);
        let mut woke = first == Ok(Event::Wake);
        match first {
            Err(mpsc::RecvTimeoutError::Timeout) => looks += 1,
            Err(mpsc::RecvTimeoutError::Disconnected) | Ok(Event::Closed) => break,
            Ok(_) => {
                looks = 0;
                let mut quiet = Duration::ZERO;
                let mut rescued = false;
                loop {
                    match rx.recv_timeout(LOOK_IN_SETTLE) {
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            // O cabo saiu com a tampa fechada: a interna acende já, sem esperar os eventos se juntarem
                            if !rescued && lid_closed() && sway::get_outputs().is_some_and(|list| plan::needs_rescue(&list)) {
                                let _turn = take_turn();
                                settle_lid(false, "no screen on");
                                (rescued, no_monitor) = (true, true);
                            }
                            quiet += LOOK_IN_SETTLE;
                            if quiet >= SETTLE {
                                break;
                            }
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) | Ok(Event::Closed) => {
                            let _ = child.kill();
                            let _ = child.wait();
                            return ExitCode::FAILURE;
                        }
                        Ok(event) => {
                            quiet = Duration::ZERO;
                            reload |= event == Event::Reload;
                            woke |= event == Event::Wake;
                        }
                    }
                }
            }
        }
        // O app Telas está mostrando uma prévia ("Manter ou desfazer"): ele cuida do resultado. O conjunto de
        // antes fica guardado: depois da prévia, só um monitor plugado ou tirado nesse meio tempo (o conjunto
        // diferente) ou um reload aplicam o perfil. Sem isso, a próxima mudança à mão seria desfeita
        // Só a tampa vale: a que abriu, ou o monitor que apagou, acende a interna
        let _turn = take_turn();
        if preview_active() {
            settle_lid(false, "during the preview");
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
        // Com outra sessão na tela, o Sway 1.11 tira todas as telas da lista: nenhum cabo mudou. Na volta, o conjunto é outro, e vale o arranjo
        if list.is_empty() {
            last = Some(set);
            continue;
        }
        // O cabo mudou: o monitor que ficou preto ao acordar ganha outra chance, se o cabo era o dele
        if last.as_ref() != Some(&set) {
            given_up::set_dark(&lid::still_dark(&given_up::dark(), &seen, &list));
            given_up::set_falling(&[]);
        }
        let powered = resume::to_recheck(&given_up::dark(), &seen, &list);
        if !powered.is_empty() {
            let _ = checks.send(wake::Check::Powered(powered));
        }
        seen.clone_from(&list);
        if !lid_closed() {
            given_up::set_falling(&[]);
            returns.forget();
        }
        let returned = no_monitor && lid_closed() && lid::monitor_lit(&list, &unlit());
        let back = returned && returns.again(Instant::now());
        if reload || last.as_ref() != Some(&set) {
            if returned && !back && !reload {
                // Ele cai e volta sem parar: até o cabo ou a tampa mudar outra vez, é como se estivesse preto, e a interna fica
                let names: Vec<String> = list.iter().filter(|o| !outputs::is_internal(&o.name)).map(|o| o.name.clone()).collect();
                warn(&format!("{} keeps coming back: the laptop screen stays on", names.join(", ")));
                given_up::set_falling(&names);
            }
            last = apply_profile(if reload { "reload" } else { "screens changed" });
            gave_up = false;
            no_monitor = without();
            continue;
        }
        // O monitor mostra imagem outra vez, e o arranjo é de só ele. Só a interna: o resto pode ter mudado à mão
        if !lid_closed() && given_up::lit_for_dark() && lid::monitor_lit(&list, &unlit()) && may_turn_off() {
            given_up::set_lit_for_dark(false);
            if plan::wish(&list, &load_profiles()) == Some(lid::Wish::Off) {
                let on = list.iter().filter(|o| o.active && outputs::is_internal(&o.name));
                let off: Vec<(String, OutputConfig)> = on.map(|o| (o.name.clone(), OutputConfig { enabled: false, ..o.config() })).collect();
                warn("the monitor is back: turning the laptop screen off, as in the layout");
                if let Err(err) = sway::run_checked(&commands(&off), &switches(&off)) {
                    warn(&format!("could not turn the laptop screen off again: {err}"));
                }
            }
        }
        // O mesmo conjunto: a tampa pode ter mudado enquanto o computador dormia, ou o monitor ter apagado com ela fechada
        settle_lid(woke || back, if woke { "after sleep" } else { "screens changed" });
        let Some(list) = sway::get_outputs() else { continue };
        no_monitor = !lid::monitor_lit(&list, &unlit());
        if !plan::needs_rescue(&list) {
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
