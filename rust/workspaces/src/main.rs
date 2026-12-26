//! swaydesk-workspaces: cada monitor com as suas áreas de 1 a 9 (a lógica está em swaydesk-workspaces-logic).
//!
//!   daemon          acompanha os monitores. Com dois ou mais, dá a cada um as suas áreas, fixa-as nele e diz à barra e aos
//!                   atalhos quais são. Quando um sai, junta as janelas dele às da tela que ficou; quando volta, as devolve.
//!   go DESTINO      o Super+1…9 e as setas: N, prev ou next, na tela em uso
//!   move DESTINO    leva a janela junto da mesma forma; com --follow, o foco vai com ela
//!
//! Desligado (`workspaces_per_monitor = false` no [enabled]), com um monitor só, ou sem o serviço, os atalhos valem como no
//! Sway. Quem já fixa áreas no próprio config (`workspace N output …`) fica como está.
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::os::fd::{IntoRawFd, RawFd};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde_json::Value;
use swaydesk_common::i18n::tr;
use swaydesk_common::{config, dirs, paths, resident, text};
use swaydesk_help_logic as help;
use swaydesk_workspaces_logic as logic;
use swaydesk_workspaces_logic::{Change, Go, Memory, Screens, Views};

mod idle;
mod sway;
use sway::Event;

const PROGRAM: &str = "swaydesk-workspaces";
const KEY: &str = "workspaces_per_monitor";
/// As saídas têm de ficar iguais por este tempo antes de as janelas mudarem de lugar: uma troca de modo, a volta da
/// suspensão e o resgate do app Telas desligam e religam telas por alguns segundos
const SETTLE: Duration = Duration::from_secs(3);

/// O que falhou (o Sway sem responder, o servidor de notificações que ainda não subiu) se tenta de novo a cada tanto
const RETRY: Duration = Duration::from_secs(10);
/// Quanto o evento de uma tela pode demorar depois do foco que o Sway mudou por causa dela.
const BURST: Duration = Duration::from_millis(40);
/// Quanto um atalho pode segurar o seguinte (a trava do sway-ws): bem mais do que ele leva com o computador ocupado
const HOLD: Duration = Duration::from_secs(1);
/// E quanto o seguinte espera por ela, se nem isso a soltar
const QUEUE: Duration = Duration::from_secs(2);
/// E o aviso, até este número de vezes: sem servidor nenhum, não insiste a sessão toda
const NOTICE_TRIES: u8 = 12;

const USAGE: &str = concat!(
    "usage: swaydesk-workspaces daemon\n",
    "       swaydesk-workspaces go N|prev|next\n",
    "       swaydesk-workspaces move [--follow] N|prev|next\n",
    "    Separate workspaces 1 to 9 on each monitor. The daemon follows the monitors; go and move are the\n",
    "    keyboard shortcuts, on the monitor in use. Turn it off with workspaces_per_monitor = false in the\n",
    "    [enabled] table of ~/.config/swaydesk/config.toml; primary_monitor picks the monitor that keeps the\n",
    "    plain numbers.",
);

fn warn(text: &str) {
    eprintln!("{PROGRAM}: {text}");
}

fn main() -> ExitCode {
    swaydesk_common::early_args!(USAGE);
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["daemon"] => daemon(),
        ["go", to] => shortcut(to, |target| format!("workspace {target}")),
        ["move", to] => shortcut(to, |target| format!("move container to workspace {target}")),
        ["move", "--follow", to] => shortcut(to, |target| format!("move container to workspace {target}, workspace {target}")),
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn state_file() -> PathBuf {
    logic::state_file(&resident::runtime_dir(), &std::env::var("SWAYSOCK").unwrap_or_default())
}

/// Qual sessão do Sway é esta: o arquivo do socket dela. O nome dele só tem o PID, que outra pode repetir.
fn session() -> String {
    let socket = std::env::var_os("SWAYSOCK").and_then(|sock| std::fs::metadata(sock).ok());
    socket.map(|m| format!("{}-{}-{}", m.ino(), m.mtime(), m.mtime_nsec())).unwrap_or_default()
}

/// A fila dos atalhos, na ordem das teclas: um "levar a janela" e um "ir" seguidos não podem trocar de lugar. A trava é a do sway-ws,
/// que este processo herda no descritor 9, ou a mesma, tomada aqui, se quem o chamou foi o config do Sway. Um que demora a solta e
/// continua, para os seguintes não esperarem por ele; se um deles passou, este desiste (`overtaken`).
struct Queue {
    file: PathBuf,
    released: Arc<AtomicBool>,
}

impl Queue {
    fn enter() -> Queue {
        let file = resident::runtime_dir().join("swaydesk-ws.lock");
        // Pelo arquivo, e não pelo caminho: o XDG_RUNTIME_DIR pode passar por um link
        let same = |a: std::fs::Metadata, b: std::fs::Metadata| (a.dev(), a.ino()) == (b.dev(), b.ino());
        let inherited = std::fs::metadata("/proc/self/fd/9").is_ok_and(|a| std::fs::metadata(&file).is_ok_and(|b| same(a, b)));
        let lock = if inherited { Some(9) } else { Queue::take(&file) };
        let _ = std::fs::write(&file, std::process::id().to_string());
        let released = Arc::new(AtomicBool::new(false));
        let tell = released.clone();
        std::thread::spawn(move || {
            std::thread::sleep(HOLD);
            tell.store(true, Ordering::SeqCst);
            if let Some(fd) = lock {
                // SAFETY: o descritor é o da trava, e fica aberto até o fim do processo
                unsafe { libc::flock(fd, libc::LOCK_UN) };
            }
        });
        Queue { file, released }
    }

    /// Espera a vez no próprio flock, que atende por ordem de chegada; tentar de tempos em tempos deixaria outro passar na frente.
    fn take(file: &Path) -> Option<RawFd> {
        let fd = std::fs::OpenOptions::new().append(true).create(true).open(file).ok()?.into_raw_fd();
        let (tell, taken) = mpsc::channel();
        std::thread::spawn(move || {
            // SAFETY: o into_raw_fd acima o deixa aberto até o fim do processo
            unsafe { libc::flock(fd, libc::LOCK_EX) };
            let _ = tell.send(());
        });
        let _ = taken.recv_timeout(QUEUE);
        Some(fd)
    }

    /// Este demorou, e um atalho mais novo já entrou: agora ele agiria sobre a janela ou a área que a pessoa escolheu depois.
    fn overtaken(&self) -> bool {
        self.released.load(Ordering::SeqCst) && std::fs::read_to_string(&self.file).ok() != Some(std::process::id().to_string())
    }
}

/// A área nova que o Sway abriu noutra tela vai para a em uso. As que fixamos por comando só se somam: com dois monitores sem número de
/// série que voltam de portas trocadas, vale a porta de antes, até um reload.
fn bring(name: &str, before: &[logic::Workspace]) {
    let Some(output) = before.iter().find(|w| w.focused).map(|w| w.output.clone()).filter(|name| logic::quotable(name)) else { return };
    let now = workspaces();
    // Só a que o atalho pediu: outra que nasceu agora é de quem a abriu
    let Some(area) = now.iter().find(|w| w.name == name && w.output != output) else { return };
    let to = format!("move workspace to output \"{output}\"");
    let view = now.iter().find(|w| w.visible && w.output == output).filter(|w| logic::quotable(&w.name));
    // Vazia, ela é a em uso, e um critério não a acha: ele só vê janelas. Sem o foco, tem a janela que foi levada, e a que estava à
    // vista, se ficou vazia, some quando a nova entra: o Sway a recria na porta de antes, e ela também tem de vir
    let command = match view {
        _ if area.focused => to,
        Some(view) => format!("[workspace=\"^{}$\"] {to}; {VIEW}{}\"; {to}", area.name, view.name),
        None => format!("[workspace=\"^{}$\"] {to}", area.name),
    };
    if let Err(err) = sway::run(&command) {
        warn(&err);
    }
}

fn shortcut(to: &str, command: impl Fn(&str) -> String) -> ExitCode {
    let go = match to {
        "prev" => Go::Prev,
        "next" => Go::Next,
        number => match number.parse() {
            Ok(area @ 1..=9) => Go::Area(area),
            _ => {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
        },
    };
    let queue = Queue::enter();
    let groups = logic::groups_of(&std::fs::read_to_string(state_file()).unwrap_or_default());
    let Some(now) = sway::get("get_workspaces") else {
        warn("no answer from Sway");
        return ExitCode::FAILURE;
    };
    let now = logic::workspaces(&now);
    let Some(target) = logic::target(go, &groups, &now) else { return ExitCode::SUCCESS };
    if queue.overtaken() {
        warn("Sway took too long to answer, and a newer shortcut already ran");
        return ExitCode::FAILURE;
    }
    match sway::run(&command(&target)) {
        Ok(()) => {
            let name = target.trim_start_matches("number ").trim_matches('"');
            if groups.len() > 1 && logic::area_of(name).is_some() && !now.iter().any(|w| w.name == name) && !queue.overtaken() {
                bring(name, &now);
            }
            ExitCode::SUCCESS
        }
        Err(err) => {
            warn(&err);
            ExitCode::FAILURE
        }
    }
}

fn daemon() -> ExitCode {
    if sway::get("get_version").is_none() {
        warn("no answer from Sway");
        return ExitCode::FAILURE;
    }
    let state = state_file();
    let Some(_lock) = resident::take_lock(&state.with_extension("lock"), Duration::from_secs(2)) else {
        return resident::another_instance("swaydesk-workspaces", "swaydesk-worksp", None);
    };
    let (mut child, mut reader) = match sway::subscribe() {
        Ok(pair) => pair,
        Err(err) => {
            warn(&format!("could not listen to Sway: {err}"));
            return ExitCode::FAILURE;
        }
    };
    let (tell, events) = mpsc::channel();
    std::thread::spawn(move || {
        while let Some(line) = sway::next_line(&mut reader) {
            if sway::event(&line).is_some_and(|event| tell.send(event).is_err()) {
                break;
            }
        }
    });
    // O serviço que caiu deixou o arranjo desta sessão: recalculá-lo podia trocar a ordem das telas, com as áreas já nomeadas
    let session = session();
    let saved = std::fs::read_to_string(&state).ok().and_then(|text| logic::saved(&text, &session));
    let halfway = saved.as_ref().is_some_and(|saved| saved.halfway);
    if let Some(saved) = saved.as_ref().filter(|saved| saved.halfway) {
        // Sem as áreas não há o que desfazer, e seguir trocaria as de uma tela pelas de outra: o arquivo fica para a próxima tentativa
        let now = (0..10).find_map(|_| sway::get("get_workspaces"));
        let Some(now) = now else {
            warn("no answer from Sway");
            return ExitCode::FAILURE;
        };
        run_all(&saved.recover(&logic::workspaces(&now)));
    }
    let (screens, away) = saved.map(|saved| (saved.screens, saved.away)).unzip();
    let mut service = Service {
        state: state.clone(),
        session,
        unpinned: screens.is_some(),
        screens,
        last: Screens::default(),
        memory: Memory::default(),
        views: Views::default(),
        at_first: None,
        gone: HashSet::new(),
        given: HashMap::new(),
        away: away.unwrap_or_default(),
        stuck: HashMap::new(),
        decided: false,
        here: None,
        lost: false,
        shelter: None,
        watch: None,
        judged: false,
        on: HashSet::new(),
        ticks: 0,
        bar_tried: Arc::default(),
        notice: 0,
    };
    let after = |settled: bool| (!settled).then(|| Instant::now() + RETRY);
    let reopened = service.screens.is_some();
    if reopened {
        service.begin();
    }
    // As telas mudaram enquanto ele estava fora: espera-as como sempre
    let due_now = !reopened || service.all_on();
    if reopened && due_now && !halfway {
        service.mark_away(); // com as telas de antes, o que está fora do lugar é a pessoa que levou
    }
    let (mut due, mut reloaded) = (if due_now { after(service.update(false)) } else { Some(Instant::now() + SETTLE) }, false);
    let mut queue = VecDeque::new();
    service.fence(&events, &mut queue);
    loop {
        let event = match (queue.pop_front(), due) {
            (Some(event), _) => Ok(event),
            (None, None) => events.recv().map_err(|_| RecvTimeoutError::Disconnected),
            (None, Some(due)) => events.recv_timeout(due.saturating_duration_since(Instant::now())),
        };
        match event {
            Ok(event @ (Event::Focus { .. } | Event::Move | Event::Rename | Event::Came)) => {
                // O foco que o Sway muda porque uma tela caiu ou voltou vem colado ao evento dela
                let mut burst = vec![event];
                while !burst.iter().any(Event::changes) {
                    let Some(next) = queue.pop_front().or_else(|| events.recv_timeout(BURST).ok()) else { break };
                    burst.push(next);
                }
                let cut = burst.iter().position(Event::changes);
                let rest = burst.split_off(cut.unwrap_or(burst.len()));
                let before = rest.first();
                let mut swept = false;
                for event in burst {
                    match event {
                        Event::Focus { output, .. } if before == Some(&Event::Output) && service.by_sway(&output, swept) => swept = true,
                        Event::Focus { output, name } => service.went(&output, &name),
                        Event::Move if before.is_none() => service.moved(),
                        Event::Rename if before.is_none() => service.renamed(),
                        Event::Came if before.is_none() => service.came(),
                        _ => {}
                    }
                }
                if swept {
                    service.lose();
                }
                if rest.is_empty() {
                    service.name_new();
                }
                for event in rest.into_iter().rev() {
                    queue.push_front(event);
                }
            }
            Ok(Event::Tick(_)) => {}
            Ok(event) => {
                reloaded |= event == Event::Reload;
                service.begin();
                service.fence(&events, &mut queue);
                due = Some(Instant::now() + SETTLE);
            }
            Err(RecvTimeoutError::Timeout) => {
                due = after(service.update(std::mem::take(&mut reloaded)));
                service.fence(&events, &mut queue);
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    let _ = child.wait();
    // O fim dos eventos é o fim do Sway, a não ser que ele ainda responda: aí só a escuta morreu, e quem reabrir continua do arquivo
    if sway::get("get_version").is_some() {
        warn("the events of Sway stopped");
        return ExitCode::FAILURE;
    }
    let _ = std::fs::remove_file(&state);
    ExitCode::SUCCESS
}

/// Onde a pessoa está: a última tela e área que ela escolheu, e a janela com o teclado.
#[derive(Clone, Debug)]
struct Place {
    output: String,
    /// A tela, que não muda com a porta; None numa que o arranjo ainda não tem
    screen: Option<String>,
    area: String,
    window: Option<i64>,
}

/// Com a tela do `Place` fora: a janela em que o Sway pôs o teclado, e as que havia então. Outra com o teclado foi a pessoa que
/// escolheu, a não ser que a primeira tenha fechado.
struct Shelter {
    holder: i64,
    all: HashSet<i64>,
}

struct Service {
    state: PathBuf,
    /// A sessão do Sway (`session`)
    session: String,
    /// O arranjo em vigor, ou None com o recurso desligado
    screens: Option<Screens>,
    /// O arranjo de antes de desligar: ligar de novo na mesma sessão não troca a primeira tela
    last: Screens,
    memory: Memory,
    views: Views,
    /// As áreas de quando a mudança em curso começou
    at_first: Option<Vec<logic::Workspace>>,
    /// As saídas que sumiram no meio dela: se voltaram antes do SETTLE, o Sway já mexeu no que elas mostram
    gone: HashSet<String>,
    /// A área que o Sway pôs em cada tela que voltou: se agora é outra, foi a pessoa que a escolheu
    given: HashMap<String, String>,
    /// As áreas que a pessoa levou para outra tela, e a saída: a volta da tela delas não as traz de volta
    away: HashMap<String, String>,
    /// As que o Sway não conseguiu levar para casa, e a saída: não foi a pessoa que as pôs ali
    stuck: HashMap<String, String>,
    /// Já se leu a chave que liga o recurso
    decided: bool,
    /// Onde a pessoa está
    here: Option<Place>,
    /// O teclado saiu de lá sem ela: a tela caiu, ou o Sway o levou. É para voltar
    lost: bool,
    shelter: Option<Shelter>,
    /// Só com o `shelter`
    watch: Option<idle::Watch>,
    /// Com a tela de volta, já se viu se havia alguém usando a outra: o uso daí em diante não conta
    judged: bool,
    /// As saídas ligadas da última vez que as vimos
    on: HashSet<String>,
    /// O número da última marca pedida ao Sway (`fence`)
    ticks: u64,
    /// A barra já foi reaberta com os grupos
    bar_tried: Arc<AtomicBool>,
    /// Quantas vezes o aviso falhou
    notice: u8,
    /// As áreas fixadas no Sway podem não ser as do arranjo em vigor: o config foi relido, ou uma troca parou no meio
    unpinned: bool,
}

impl Service {
    /// As telas estão mudando.
    fn begin(&mut self) {
        let outputs = sway::get("get_outputs").map(|v| logic::outputs(&v));
        self.judge();
        if let Some(outputs) = &outputs {
            self.typing(outputs);
            self.locate(outputs);
            self.on = lit(outputs);
        }
        if self.at_first.is_none() {
            // Sem tela nenhuma ligada, o Sway não diz as áreas: fica para o próximo evento
            self.at_first = sway::get("get_workspaces").map(|v| logic::workspaces(&v)).filter(|list| !list.is_empty());
        }
        let (Some(screens), Some(outputs)) = (&self.screens, outputs) else { return };
        let on = |name: &String| outputs.iter().any(|o| o.active && o.name == *name);
        let known: Vec<String> = screens.groups().into_iter().map(|(name, _)| name).collect();
        self.given.retain(|name, _| on(name));
        // Já: até o fim da espera, o "1" que o Sway criou numa tela que voltou levaria para ela o Super+1 da primeira
        let back: HashSet<&String> = known.iter().filter(|name| self.gone.contains(*name) && screens.still(&outputs, name) && !self.given.contains_key(*name)).collect();
        if !back.is_empty() {
            run_all(&logic::repair(screens, self.at_first.as_deref(), &workspaces(), &self.views, |w| back.contains(&w.output)));
            // O Sway devolve as que nasceram com o nome que têm; a que ganhou o nome depois (a do login) ficaria na outra tela
            let groups: Vec<_> = screens.groups().into_iter().filter(|(name, _)| back.contains(name)).collect();
            let there: Vec<_> = workspaces().into_iter().filter(|w| !self.away.contains_key(&w.name)).collect();
            run_all(&logic::strays(&groups, &there));
        }
        if self.lost || !back.is_empty() {
            self.go_home(&outputs);
        }
        for w in workspaces().into_iter().filter(|w| w.visible && (self.gone.contains(&w.output) || !known.contains(&w.output))) {
            self.given.entry(w.output).or_insert(w.name);
        }
        self.gone.extend(known.into_iter().filter(|name| !on(name)));
        self.greet(&outputs);
        self.take_shelter(&outputs);
    }

    /// Uma tela conhecida que volta depois de uma ausência longa já tem atalhos: sem isso, até o fim da espera, o Super+3 nela seria o
    /// da primeira. Só se ninguém muda de grupo com ela.
    fn greet(&self, outputs: &[logic::Output]) {
        let Some(screens) = &self.screens else { return };
        let (now, next) = (screens.groups(), screens.update(outputs, None, None).groups());
        let same = now.iter().all(|(name, group)| next.iter().all(|(n, g)| n != name || g == group));
        if same && now.iter().any(|(_, group)| *group == 0) && next.iter().any(|entry| !now.contains(entry)) {
            let all: Vec<_> = now.iter().chain(next.iter().filter(|entry| !now.contains(entry))).cloned().collect();
            self.write(&all);
        }
    }

    /// A pessoa foi para outra área ou tela, também no meio de uma mudança.
    fn went(&mut self, output: &str, name: &str) {
        self.saw(output, name);
        let screen = self.screens.as_ref().and_then(|s| s.screen(output)).map(str::to_string);
        self.here = Some(Place { output: output.to_string(), screen, area: name.to_string(), window: None });
        (self.lost, self.shelter, self.watch) = (false, None, None);
    }

    /// O foco que foi para `output` logo antes de as telas mudarem é obra do Sway: ela acabou de voltar, ou a tela em uso caiu e é outra.
    /// `swept`: um foco antes deste já era do Sway. Se nada mudou nas telas até aqui (caiu e voltou, ou só mudou de modo), é dele se
    /// saiu da tela em uso.
    fn by_sway(&self, output: &str, swept: bool) -> bool {
        let Some(now) = sway::get("get_outputs").map(|v| lit(&logic::outputs(&v))) else { return true };
        let Some(here) = self.here.as_ref().map(|place| place.output.as_str()) else { return false };
        if now == self.on {
            return swept || output != here;
        }
        (now.contains(output) && !self.on.contains(output)) || (output != here && self.on.contains(here) && !now.contains(here))
    }

    fn forget(&mut self) {
        (self.here, self.lost, self.shelter, self.watch) = (None, false, None, None);
    }

    /// O teclado saiu de onde a pessoa está, e não foi ela.
    fn lose(&mut self) {
        if !std::mem::replace(&mut self.lost, true) {
            self.window_in_use();
        }
    }

    /// Antes de mexer em algo: se o teclado ainda está na tela da pessoa, onde ele está é onde ela está, com o nome de agora da área e a
    /// janela que ela pode ter trocado sem o Sway nos dizer. Se não está, alguém o levou, e não foi ela: disso haveria um evento.
    fn locate(&mut self, outputs: &[logic::Output]) {
        if self.lost && self.here.as_ref().is_some_and(|place| place.window.is_none()) {
            self.window_in_use(); // caiu com todas as telas: as áreas só aparecem agora, com a primeira que voltou
        }
        let Some(place) = self.here.as_ref().filter(|_| !self.lost && self.screens.is_some()) else { return };
        let home = self.output_of(place).filter(|name| outputs.iter().any(|o| o.active && o.name == *name));
        let Some(home) = home else { return self.lose() };
        match workspaces().into_iter().find(|w| w.focused) {
            Some(w) if w.output == home => {
                if let Some(place) = &mut self.here {
                    (place.area, place.window) = (w.name, None);
                }
                self.window_in_use();
            }
            Some(_) => self.lose(),
            None => {}
        }
    }

    /// Onde o teclado está agora passa a ser onde a pessoa está.
    fn stay(&mut self) {
        if let Some(w) = workspaces().into_iter().find(|w| w.focused) {
            self.went(&w.output, &w.name);
        }
    }

    /// Guarda a janela em uso antes que a mudança mexa nela: uma área levada para outra tela ainda sabe qual era.
    fn window_in_use(&mut self) {
        let Some(place) = &mut self.here else { return };
        if let Some(tree) = sway::get("get_tree") {
            // Sem tela nenhuma ligada, o Sway não mostra as áreas: a guardada pode ser de outra vez, e a área sabe qual era a dela
            place.window = logic::area_in(&tree, &place.area).and_then(logic::focused);
        }
    }

    /// Com a tela em uso fora, a pessoa pode ter trocado de janela sem trocar de área, o que o Sway não nos diz.
    fn judge(&mut self) {
        let Some(shelter) = &self.shelter else { return };
        let Some(tree) = sway::get("get_tree") else { return };
        let Some(now) = logic::focused(&tree) else { return };
        // Uma tela que acabou de voltar pode levar o teclado: com um menu aberto, o Sway 1.10 faz isso
        let kept = |output: &String| logic::output_in(&tree, output).is_some_and(|o| logic::ids(o).contains(&now));
        if now == shelter.holder || !self.on.iter().any(kept) {
            return;
        }
        let all = logic::ids(&tree);
        // A dela fechou, e o Sway passou o teclado para uma que já existia ou para a área vazia
        let closed = !all.contains(&shelter.holder) && (shelter.all.contains(&now) || logic::is_area(&tree, now));
        let alone = self.watch.as_ref().is_some_and(|watch| watch.by_itself(shelter.holder, &tree));
        if closed || alone {
            self.shelter = Some(Shelter { holder: now, all });
        } else {
            self.stay();
        }
    }

    /// A tela da pessoa voltou, mas há alguém usando a outra: o teclado fica onde está.
    fn typing(&mut self, outputs: &[logic::Output]) {
        let (Some(shelter), Some(place), Some(screens)) = (&self.shelter, &self.here, &self.screens) else { return };
        if self.judged || !returned(screens, place, outputs) {
            return;
        }
        self.judged = true;
        // O Sway que não responde uma vez não pode custar o teclado a quem está digitando
        let used = (0..3).find_map(|_| self.watch.as_ref()?.in_use());
        if used != Some(true) {
            return;
        }
        // Pela janela, e não pelo foco: com a volta, o Sway pode já o ter levado
        let holder = shelter.holder;
        let tree = (0..3).find_map(|_| sway::get("get_tree"));
        let Some((output, name)) = tree.and_then(|tree| logic::home_of(&tree, holder)) else { return };
        self.went(&output, &name);
        if let Some(place) = &mut self.here {
            place.window = Some(holder);
        }
    }

    fn take_shelter(&mut self, outputs: &[logic::Output]) {
        let Some(place) = &self.here else { return };
        let on = |name: &str| outputs.iter().any(|o| o.active && o.name == name);
        let out = self.output_of(place).is_none_or(|name| !on(&name));
        let holder = || {
            let tree = sway::get("get_tree")?;
            Some(Shelter { holder: logic::focused(&tree)?, all: logic::ids(&tree) })
        };
        self.shelter = if out && outputs.iter().any(|o| o.active) { holder() } else { None };
        let back = self.screens.as_ref().zip(self.here.as_ref()).is_some_and(|(screens, place)| returned(screens, place, outputs));
        // Uma escuta que começa com a tela já de volta (as duas voltaram juntas) só veria o uso de depois
        self.judged = back && (self.judged || self.watch.is_none());
        if self.shelter.is_none() {
            self.watch = None;
        } else if self.watch.is_none() {
            self.watch = Some(idle::Watch::start());
        }
    }

    /// A saída em que a tela do `Place` está, no arranjo em vigor.
    fn output_of(&self, place: &Place) -> Option<String> {
        let screens = self.screens.as_ref()?;
        match &place.screen {
            Some(screen) => screens.output(screen).map(str::to_string),
            None => Some(place.output.clone()),
        }
    }

    /// Com a tela da pessoa ligada, o teclado volta para onde ela estava: a área e a janela.
    fn go_home(&mut self, outputs: &[logic::Output]) {
        let Some(place) = self.here.clone() else { return };
        let (Some(output), Some(screens)) = (self.output_of(&place), &self.screens) else { return };
        if !outputs.iter().any(|o| o.active && o.name == output) {
            return;
        }
        if screens.screen(&output).is_none() {
            return; // uma tela nova, que ainda não está no arranjo
        }
        let now = workspaces();
        // Uma que a pessoa trouxe de outra tela fica com o nome que tem
        let same = now.iter().any(|w| w.name == place.area && w.output == output);
        let ours = logic::area_of(&place.area).filter(|_| !same);
        let name = ours.map_or_else(|| place.area.clone(), |(_, area)| logic::area_name(screens.group_of_output(&output), area));
        let found = now.iter().find(|w| w.name == name);
        // Uma nossa que o Sway desfez, vazia, nasce de novo na tela dela
        let ours = found.is_none() && logic::area_of(&name).is_some();
        if !logic::quotable(&name) || !(ours || found.is_some_and(|w| w.output == output)) {
            return;
        }
        if !found.is_some_and(|w| w.focused) {
            self.view(&now, &name);
        }
        let Some(tree) = sway::get("get_tree") else { return };
        // Com outra em tela cheia na área, o foco a desfaria
        let inside = |id: &i64| logic::area_in(&tree, &name).is_some_and(|area| logic::ids(area).contains(id) && !logic::covered(area, *id));
        if let Some(id) = place.window.filter(inside).filter(|id| logic::focused(&tree) != Some(*id)) {
            run_all(&[format!("[con_id={id}] focus")]);
        }
        self.here = Some(Place { screen: screens.screen(&output).map(str::to_string), output, area: name, window: place.window });
        self.lost = false;
    }

    /// Tira da fila os eventos dos nossos comandos, para o foco que eles mudaram não valer como escolha da pessoa. O que ela fez no
    /// meio deles vale: a última área que não é das que mexemos, ou outra que não a que pusemos à vista por último.
    fn fence(&mut self, events: &Receiver<Event>, queue: &mut VecDeque<Event>) {
        let Touched { names: ours, shown } = std::mem::take(&mut *touched());
        if ours.is_empty() && shown.is_none() {
            return;
        }
        self.ticks += 1;
        let mark = format!("{PROGRAM}-{}-{}", std::process::id(), self.ticks);
        // Sem a marca, o que chegar logo ainda passa pelos nomes
        let wait = if sway::tick(&mark) { Duration::from_secs(1) } else { Duration::from_millis(200) };
        let end = Instant::now() + wait;
        let (mut chosen, mut kept) = (None, Vec::new());
        while let Some(event) = queue.pop_front().or_else(|| events.recv_timeout(end.saturating_duration_since(Instant::now())).ok()) {
            match event {
                Event::Tick(text) if text == mark => break,
                Event::Focus { output, name } if !ours.contains(&name) => chosen = Some((output, name)),
                event if event.changes() => {
                    if event == Event::Output {
                        chosen = chosen.filter(|(output, _): &(String, String)| !self.by_sway(output, false));
                    }
                    kept.push(event);
                }
                _ => {}
            }
        }
        let quiet = kept.is_empty();
        queue.extend(kept);
        let steady = || sway::get("get_outputs").is_some_and(|v| lit(&logic::outputs(&v)) == self.on);
        if quiet && chosen.is_none() && shown.is_some() && steady() {
            // Uma tecla depois do nosso último comando, para uma das áreas em que mexemos
            let moved = |w: &logic::Workspace| shown.as_ref().is_some_and(|name| *name != w.name);
            chosen = workspaces().into_iter().find(|w| w.focused).filter(moved).map(|w| (w.output, w.name));
        }
        if let Some((output, name)) = chosen {
            self.went(&output, &name);
            if let Some(outputs) = sway::get("get_outputs").map(|v| logic::outputs(&v)) {
                self.go_home(&outputs);
            }
            self.fence(events, queue);
        }
        if quiet && !self.changing() {
            self.mark_away(); // uma área levada para outra tela no meio dos comandos
        }
    }

    /// As telas do arranjo estão todas ligadas.
    fn all_on(&self) -> bool {
        let (Some(screens), Some(outputs)) = (&self.screens, sway::get("get_outputs").map(|v| logic::outputs(&v))) else { return false };
        screens.groups().iter().all(|(name, _)| outputs.iter().any(|o| o.active && o.name == *name))
    }

    /// Uma área mudou de tela. Com uma tela desligada, foi o Sway que a tirou de lá, antes de dizer que ela saiu.
    fn moved(&mut self) {
        if self.changing() {
            return self.brought_back();
        }
        if !self.mark_away() {
            return;
        }
        // O foco vai com a área, sem um evento próprio
        let focused = workspaces().into_iter().find(|w| w.focused);
        if let Some(w) = focused.filter(|_| self.all_on()) {
            self.went(&w.output, &w.name);
        }
    }

    /// Uma área nasceu ou sumiu: a que a pessoa levou e fechou não conta mais, e a que abriu em casa com o mesmo nome também não.
    fn came(&mut self) {
        if !self.changing() {
            self.mark_away();
        }
    }

    /// Uma área mudou de nome, a em uso ou outra: a pessoa não foi a lugar nenhum.
    fn renamed(&mut self) {
        if self.changing() || !self.mark_away() {
            return;
        }
        self.saw_all(); // o que cada tela mostra tem outro nome
        if let Some(outputs) = sway::get("get_outputs").map(|v| logic::outputs(&v)) {
            self.locate(&outputs);
        }
    }

    /// A área que o Sway criou numa tela que ficou sem nenhuma ganha um nome dela. O rename não muda o foco, e não há o que tirar da fila.
    fn name_new(&mut self) {
        let Some(screens) = self.screens.as_ref().filter(|screens| !self.changing() && !screens.alone()) else { return };
        let renames = logic::sway_made(&screens.groups(), &workspaces());
        if !renames.is_empty() && self.all_on() {
            run_all(&renames);
            *touched() = Touched::default();
        }
    }

    /// No meio de uma mudança, a pessoa levou para casa uma área que tinha levado para outra tela. Só com a tela dela ligada: numa que saiu,
    /// foi o Sway que mexeu, e com a outra também: se ela saiu, foi ele que a trouxe.
    fn brought_back(&mut self) {
        let Some(screens) = &self.screens else { return };
        let Some(now) = sway::get("get_workspaces").map(|v| logic::workspaces(&v)) else { return };
        let groups = screens.groups();
        let home = |name: &str| logic::area_of(name).and_then(|(group, _)| groups.iter().find(|(_, g)| *g == group)).map(|(output, _)| output.clone());
        let on = &self.on;
        self.away.retain(|name, output| {
            let home = home(name).filter(|home| on.contains(home) && on.contains(output));
            home.is_none() || !now.iter().any(|w| w.name == *name && Some(&w.output) == home.as_ref())
        });
    }

    /// As áreas que a pessoa levou para outra tela. Com uma tela fora, foi o Sway que as tirou de lá: nada muda, e devolve false. As áreas
    /// se leem antes das telas: ao contrário, uma tela que saísse entre as duas perguntas deixaria as dela como levadas pela pessoa.
    fn mark_away(&mut self) -> bool {
        // Sem resposta do Sway, vale o que já se sabia
        let Some(now) = sway::get("get_workspaces").map(|v| logic::workspaces(&v)) else { return self.all_on() };
        if !self.all_on() {
            return false;
        }
        if let Some(screens) = &self.screens {
            let (groups, was) = (screens.groups(), std::mem::take(&mut self.away));
            self.away = logic::away(&groups, &now);
            let stuck = &mut self.stuck;
            stuck.retain(|name, output| self.away.get(name) == Some(output));
            self.away.retain(|name, _| !stuck.contains_key(name));
            if self.away != was && !screens.alone() {
                self.write(&groups);
            }
        }
        true
    }

    /// Há uma mudança por resolver: também com todas as telas desligadas, ou se o Sway não respondeu.
    fn changing(&self) -> bool {
        self.at_first.is_some() || !self.gone.is_empty()
    }

    fn done(&mut self) {
        self.at_first = None;
        self.gone.clear();
        self.given.clear();
    }

    fn saw(&mut self, output: &str, name: &str) {
        if let Some(screens) = &self.screens {
            self.views.saw(screens, output, name);
        }
    }

    fn saw_all(&mut self) {
        for w in workspaces().iter().filter(|w| w.visible) {
            self.saw(&w.output, &w.name);
        }
        if self.here.is_none() {
            self.stay();
        }
    }

    /// `reloaded`: o Sway releu o config, e as áreas fixadas por comando se perderam.
    /// Devolve false se algo falhou e é para tentar de novo.
    fn update(&mut self, reloaded: bool) -> bool {
        self.unpinned |= reloaded;
        self.judge();
        let Some(outputs) = sway::get("get_outputs").map(|v| logic::outputs(&v)) else { return false };
        self.typing(&outputs);
        self.on = lit(&outputs);
        if !outputs.iter().any(|o| o.active) {
            return true; // o meio de uma troca: espera uma tela
        }
        let config = config::load_quiet();
        let Some(enabled) = self.enabled(&config) else { return true };
        let pinned = enabled && pinned_by_the_user();
        if pinned || !enabled {
            self.off(pinned);
            return true;
        }
        if self.screens.is_none() {
            self.forget(); // o que se anotou com o recurso desligado
        }
        self.locate(&outputs);
        let primary = Some(config.primary_monitor.as_str()).filter(|p| !p.is_empty());
        let remembered = std::fs::read_to_string(first_file()).ok();
        let next = self.screens.as_ref().unwrap_or(&self.last).update(&outputs, primary, remembered.as_deref());
        if self.screens.as_ref().is_some_and(|now| *now == next) {
            if std::mem::take(&mut self.unpinned) {
                run_all(&pins(&next));
                // O serviço pode ter caído depois de uma tela chegar e antes de a barra saber dela
                self.refresh_bar(&if next.alone() { Vec::new() } else { next.groups() });
            }
            if self.at_first.is_some() && !next.alone() {
                let Some(changed) = self.repair(&next) else { return false };
                // Numa releitura do config nada mudou: a janela que a pessoa acabou de escolher fica
                if changed || self.lost {
                    self.go_home(&outputs);
                }
                self.write(&next.groups()); // uma tela que se anunciou e não ficou sai do arquivo
                self.take_shelter(&outputs);
                self.saw_all();
            }
            self.done();
            return next.groups().len() < 2 || self.notice();
        }
        if let Some(list) = logic::remember(&outputs, &next, remembered.as_deref()) {
            remember(&first_file(), &list);
        }
        // Só uma tela na sessão até agora: sem grupos, os atalhos, a barra e as áreas são os do Sway
        let groups = if next.alone() { Vec::new() } else { next.groups() };
        self.unpinned = true;
        if self.screens.is_none() {
            self.write(&groups); // logo: no login, a barra pode estar lendo
        }
        run_all(&pins(&next));
        match self.screens.clone() {
            None => {
                run_all(&logic::adopt(&groups, &workspaces()));
                self.away.clear();
            }
            // Sem a árvore, nada mudou ainda: a próxima tentativa parte do mesmo arranjo
            Some(before) => {
                if !self.rearrange(&before, &next, &groups) {
                    return false;
                }
            }
        }
        self.unpinned = false;
        self.done();
        self.screens = Some(next);
        self.write(&groups); // com o arranjo novo, já em vigor
        self.go_home(&outputs);
        self.take_shelter(&outputs);
        self.saw_all();
        if !groups.is_empty() {
            self.refresh_bar(&groups);
        }
        groups.len() < 2 || self.notice()
    }

    /// O recurso está ligado? Um config.toml que não se lê inteiro (um erro de digitação) daria o padrão, ligado: fica como estava (None:
    /// desligado). Na primeira leitura, vale a linha que o desliga.
    fn enabled(&mut self, config: &config::Config) -> Option<bool> {
        let first = !std::mem::replace(&mut self.decided, true);
        let file = config::path();
        if config::file_is_readable(&file) {
            return Some(config.enabled(KEY));
        }
        if self.screens.is_some() {
            return Some(true);
        }
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        first.then(|| config.enabled(KEY) && !logic::turned_off(&text, KEY))
    }

    /// Uma tela saiu ou voltou: junta ou devolve as janelas, sem mudar o que se vê na tela que ficou.
    fn rearrange(&mut self, before: &Screens, next: &Screens, groups: &[(String, usize)]) -> bool {
        let (Some(mut tree), Some(was)) = (sway::get("get_tree"), sway::get("get_workspaces")) else { return false };
        let was = logic::workspaces(&was);
        let change = Change::new(before, next, self.at_first.as_deref(), &was, &self.away);
        let wraps = logic::wraps(&change, &tree);
        if !wraps.is_empty() {
            run_all(&wraps);
            let Some(new) = sway::get("get_tree") else { return false };
            tree = new;
        }
        let (commands, memory) = logic::plan(&change, &tree, &self.memory);
        self.save(&logic::state_of(groups, next, Some(before), &self.away, &self.session));
        run_in(&commands, Some(&tree));
        let lost = || workspaces().into_iter().filter(|w| !change.stays_away(&w.name)).collect::<Vec<_>>();
        run_all(&logic::strays(groups, &lost()));
        // De novo as que o Sway não levou; se nem assim, ficam para a próxima mudança
        run_all(&logic::strays(groups, &lost()));
        let stuck = logic::away(groups, &lost());
        run_all(&change.empties(&workspaces()));
        self.memory = memory;
        let away = change.away();
        let back = |w: &logic::Workspace| change.arrived(&w.output) || self.gone.contains(&w.output);
        self.show(next, &was, back, |w| Some(change.in_view(w)));
        if let Some(tree) = sway::get("get_tree") {
            run_all(&logic::unhide(&tree, &workspaces()));
        }
        (self.away, self.stuck) = (away, stuck);
        true
    }

    /// As telas são as mesmas, mas uma pode ter saído e voltado antes do SETTLE: o Sway já devolveu as áreas dela, e falta o nome
    /// da que ele criou e a que estava à vista. Numa releitura do config ou numa troca de modo, nada muda.
    /// None se o Sway não respondeu; senão, se algo mudou.
    fn repair(&self, screens: &Screens) -> Option<bool> {
        let was = sway::get("get_workspaces").map(|v| logic::workspaces(&v))?;
        let wrong = logic::repair(screens, self.at_first.as_deref(), &was, &self.views, |w| self.gone.contains(&w.output) && !self.chosen(w));
        if wrong.is_empty() && self.gone.is_empty() {
            return Some(false);
        }
        run_all(&wrong);
        let now = workspaces();
        // Renomear não muda o que está à vista: um nome novo ali é o de uma tela que piscou
        let seen = |list: &[logic::Workspace], output: &str| list.iter().find(|n| n.visible && n.output == output).map(|n| n.name.clone());
        let back = |w: &logic::Workspace| self.gone.contains(&w.output) || seen(&now, &w.output).is_some_and(|name| name != w.name);
        self.show(screens, &was, back, |w| seen(&now, &w.output));
        Some(true)
    }

    /// A pessoa já foi para esta área depois que a tela voltou, ou abriu uma janela nela.
    fn chosen(&self, w: &logic::Workspace) -> bool {
        self.given.get(&w.output).is_some_and(|name| *name != w.name) || logic::in_use(self.at_first.as_deref(), w)
    }

    /// Põe à vista em cada tela a área que `name` diz, a do foco por último. Uma tela que voltou (`back`) mostra o que mostrava, a
    /// não ser que a pessoa já tenha ido para outra, ou aberto uma janela na que o Sway pôs nela.
    fn show(&self, screens: &Screens, was: &[logic::Workspace], back: impl Fn(&logic::Workspace) -> bool, name: impl Fn(&logic::Workspace) -> Option<String>) {
        let mut seen: Vec<_> = was.iter().filter(|w| w.visible).collect();
        seen.sort_by_key(|w| w.focused);
        for w in seen {
            let now = workspaces();
            let names: Vec<String> = now.iter().map(|n| n.name.clone()).collect();
            let returned = back(w) && !self.chosen(w);
            let last = if returned { self.views.last(screens, &w.output, &now) } else { None };
            let Some(wanted) = last.or_else(|| name(w)) else { continue };
            let Some(name) = logic::existing(&names, &wanted).filter(|n| logic::quotable(n)).cloned() else { continue };
            let there = now.iter().any(|n| n.name == name && n.output == w.output);
            if there && !now.iter().any(|n| n.name == name && n.visible && (n.focused || !w.focused)) {
                self.view(&now, &name);
            }
        }
    }

    /// Põe a área à vista, com o teclado.
    fn view(&self, now: &[logic::Workspace], name: &str) {
        // Um grupo que acabou de chegar pode levar o foco para uma área escondida: sem sair dela, o Sway não a mostra
        if let Some(seen) = now.iter().find(|n| n.visible && n.name != name && logic::quotable(&n.name)).filter(|_| !now.iter().any(|n| n.visible && n.focused)) {
            run_all(&[format!("{VIEW}{}\"", seen.name)]);
        }
        run_all(&[format!("{VIEW}{name}\"")]);
    }

    /// O aviso, uma vez só, na primeira sessão com dois monitores. false se falhou e é para tentar de novo: no login, o
    /// servidor de notificações sobe depois deste serviço.
    fn notice(&mut self) -> bool {
        let file = dirs::state_dir().join("workspaces-notice");
        if self.notice >= NOTICE_TRIES || file.exists() {
            return true;
        }
        let body = tr("Each monitor now has its own workspaces 1 to 9. To go back, turn off \"Separate workspaces on each monitor\" in Settings, under Desktop; or set workspaces_per_monitor = false in the [enabled] table of ~/.config/swaydesk/config.toml and run swaymsg reload.");
        // Só com um servidor no ar: sem isso, o notify-send faria o D-Bus abrir outro que esteja instalado (o mako, o dunst), e a
        // central do Swaydesk não receberia nada nesta sessão. O 127 é não haver o programa
        let ran = |args: &[&str]| Command::new("timeout").args(["-k", "1", "5"]).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().ok()?.code();
        let up = matches!(ran(&["busctl", "--user", "status", "org.freedesktop.Notifications"]), Some(0 | 127));
        match up.then(|| ran(&["notify-send", "-a", "Swaydesk", "-i", "video-display", "--", &tr("Separate workspaces"), &body])).flatten() {
            Some(0) => remember(&file, "shown"),
            Some(127) => self.notice = NOTICE_TRIES,
            _ => {
                self.notice += 1;
                return false;
            }
        }
        true
    }

    /// `pinned`: o config da pessoa já prende áreas a saídas, e o arquivo diz isso aos Ajustes.
    fn off(&mut self, pinned: bool) {
        if pinned {
            self.save(&logic::state_pinned());
        } else {
            let _ = std::fs::remove_file(&self.state);
        }
        let Some(last) = self.screens.take() else { return };
        self.last = last;
        self.memory = Memory::default();
        self.forget();
        self.done();
        run_all(&logic::release(&workspaces()));
        self.refresh_bar(&[]);
        self.bar_tried = Arc::default();
    }

    fn write(&self, groups: &[(String, usize)]) {
        self.save(&self.screens.as_ref().map_or_else(|| logic::state(groups), |screens| logic::state_of(groups, screens, None, &self.away, &self.session)));
    }

    fn save(&self, contents: &str) {
        // De uma vez: um atalho que o lesse pela metade iria para a área da primeira tela
        if let Err(err) = text::atomic_write(&self.state, contents.as_bytes(), 0o600) {
            warn(&format!("{}: {err}", self.state.display()));
        }
    }

    /// Reabre a barra só se ela foi aberta sem as áreas de alguma tela: o config dela diz. Uma tela que sai sem mudar as outras
    /// não precisa: a barra dela some sozinha.
    fn refresh_bar(&self, groups: &[(String, usize)]) {
        // A barra da sessão do pacote vigia o arquivo dos grupos; os testes trocam o script
        if swaydesk_common::paths::package_session() && std::env::var_os("SWAYDESK_WORKSPACES_BAR").is_none() {
            return;
        }
        let config = std::fs::read_to_string(dirs::waybar_dir().join("config.jsonc")).unwrap_or_default();
        // Um gerador que não conhece os grupos nunca os escreve: reabrir de novo só faria a barra piscar a cada mudança
        if logic::bar_knows(&config, groups) || (self.bar_tried.load(Ordering::Relaxed) && !groups.is_empty() && !logic::bar_has_outputs(&config)) {
            return;
        }
        // Os testes trocam o script; fora da sessão do Swaydesk não há um
        let script = std::env::var_os("SWAYDESK_WORKSPACES_BAR").map(PathBuf::from).or_else(|| paths::in_session_loop("sway-waybar"));
        let Some(script) = script else { return };
        // À parte: ela leva segundos, e uma tela que pisca nesse tempo tem de ser vista na hora. O script põe os pedidos em fila
        let (tried, with_groups) = (self.bar_tried.clone(), !groups.is_empty());
        std::thread::spawn(move || match Command::new(&script).arg("restart").stdin(Stdio::null()).status() {
            Ok(status) if status.success() => tried.store(with_groups, Ordering::Relaxed),
            Ok(status) => warn(&format!("the bar was not restarted ({status})")),
            Err(err) => warn(&format!("{}: {err}", script.display())),
        });
    }
}

/// As linhas que fixam as áreas, ou nenhuma com uma tela só na sessão.
fn pins(screens: &Screens) -> Vec<String> {
    if screens.alone() { Vec::new() } else { screens.pins() }
}

/// As saídas ligadas.
fn lit(outputs: &[logic::Output]) -> HashSet<String> {
    outputs.iter().filter(|o| o.active).map(|o| o.name.clone()).collect()
}

fn workspaces() -> Vec<logic::Workspace> {
    sway::get("get_workspaces").map(|v: Value| logic::workspaces(&v)).unwrap_or_default()
}

/// Em que os comandos do serviço mexeram desde a última marca.
#[derive(Default)]
struct Touched {
    names: BTreeSet<String>,
    /// A última área que ele pôs à vista
    shown: Option<String>,
}

static TOUCHED: Mutex<Touched> = Mutex::new(Touched { names: BTreeSet::new(), shown: None });

fn touched() -> MutexGuard<'static, Touched> {
    TOUCHED.lock().unwrap_or_else(|e| e.into_inner())
}

/// O comando que põe uma área à vista, até o nome dela.
const VIEW: &str = "workspace --no-auto-back-and-forth \"";

/// A tela da pessoa está no arranjo que as saídas de agora dão.
fn returned(screens: &Screens, place: &Place, outputs: &[logic::Output]) -> bool {
    place.screen.as_deref().is_some_and(|screen| screens.update(outputs, None, None).output(screen).is_some())
}

/// Um comando por vez: um que falha (a janela fechou no meio) não segura os outros.
fn run_all(commands: &[String]) {
    run_in(commands, None);
}

/// `tree`: a árvore de que os comandos saíram, para quando um grupo dela já não existe (`logic::instead`).
fn run_in(commands: &[String], tree: Option<&serde_json::Value>) {
    for command in commands {
        // Fixar uma área numa tela não muda o foco
        if !(command.starts_with("workspace \"") && command.contains("\" output ")) {
            let names = command.split('"').skip(1).step_by(2).map(|name| name.trim_start_matches('^').trim_end_matches('$').to_string());
            touched().names.extend(names.chain([String::new()]));
        }
        let result = sway::run(command);
        if let Some(name) = command.strip_prefix(VIEW).and_then(|rest| rest.strip_suffix('"')) {
            // Um que falhou pode ter valido mesmo assim: não se sabe mais qual está à vista
            touched().shown = result.is_ok().then(|| name.to_string());
        }
        if let Err(err) = result {
            let others = tree.and_then(|tree| Some(logic::instead(command, tree, &sway::get("get_tree")?))).unwrap_or_default();
            if !others.is_empty() {
                run_all(&others);
            } else if !join(command) {
                warn(&format!("{command}: {err}"));
            }
        }
    }
}

/// Um rename que falhou porque um atalho criou a área com o nome novo entre a leitura e o comando: as janelas vão para ela. Deixadas
/// na antiga, iriam com o nome dela para a outra tela.
fn join(command: &str) -> bool {
    let Some((from, to)) = logic::renaming(command) else { return false };
    let Some(tree) = sway::get("get_tree") else { return false };
    if logic::area_in(&tree, to).is_none() {
        return false;
    }
    let Some(area) = logic::area_in(&tree, from) else { return false };
    run_all(&logic::tops(area).into_iter().map(|id| format!("[con_id={id}] move container to workspace \"{to}\"")).collect::<Vec<_>>());
    true
}

/// A pessoa já prende áreas a saídas no config dela: o arranjo é o dela.
fn pinned_by_the_user() -> bool {
    let env = help::Env::from_process();
    let main = help::main_config_path(&env, env.var("SWAYDESK_SESSION").as_deref() == Some("package"), std::env::current_exe().ok().as_deref());
    let text = env.var("SWAYSOCK").and_then(|sock| help::ipc::get_config(Path::new(&sock)).ok());
    let Some(text) = text.or_else(|| help::parse::read_limited(&main)) else { return false };
    help::parse::commands(&text, &main, &env).iter().any(|c| pins_a_workspace(&c.line))
}

fn pins_a_workspace(line: &str) -> bool {
    let mut words = line.split_whitespace();
    words.next().is_some_and(|w| w.eq_ignore_ascii_case("workspace")) && words.skip(1).any(|w| w.eq_ignore_ascii_case("output"))
}

fn first_file() -> PathBuf {
    dirs::state_dir().join(logic::FIRST_FILE)
}

fn remember(file: &Path, text: &str) {
    let saved = file.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(file, format!("{text}\n")));
    if let Err(err) = saved {
        warn(&format!("{}: {err}", file.display()));
    }
}

#[cfg(test)]
mod tests {
    use super::pins_a_workspace;

    #[test]
    fn the_users_own_pins() {
        for line in ["workspace 4 output HDMI-A-1", "workspace \"4: web\" output DP-1 eDP-1", "Workspace 1 OUTPUT eDP-1"] {
            assert!(pins_a_workspace(line), "{line}");
        }
        for line in ["workspace 1", "workspace output", "workspace_layout tabbed", "workspace 1 gaps inner 5", "output HDMI-A-1 scale 1", ""] {
            assert!(!pins_a_workspace(line), "{line}");
        }
    }
}
