//! Menu da sessão no estilo dos popups da Waybar: o porte de `home/.local/bin/session-menu`, que passa a
//! vez a este binário (sway_rust).
//!
//! Abre no centro da tela sobre um fundo escurecido (layer-shell overlay, teclado exclusivo): Bloquear ·
//! Sair · Suspender · Reiniciar · Desligar. As teclas são as iniciais em inglês (Lock · Exit · Suspend ·
//! Reboot · Power off: l · e · s · r · p), para não depender do idioma da interface. Setas e Tab navegam,
//! Enter ativa; clicar fora ou Esc fecha. As ações passam pelo session-action, que sabe o que fazer em
//! cada sessão (Sway, Cinnamon, GNOME). Chamado por Ctrl+Alt+Delete e pelo botão de energia da Waybar.
//!
//! `--confirm reboot|poweroff`: a confirmação de um reinício ou desligamento que um app pediu ao
//! sway-sessionmgr (o "Reiniciar e atualizar" da GNOME Software), como o diálogo de fim de sessão do GNOME:
//! contagem de 60 s, "Reiniciar agora" e "Cancelar" (o foco, Esc ou clique fora). Diz se há atualização
//! offline e a trata ao confirmar (swaydesk_common::offline_updates); cancelar não mexe nela.
//!
//! Para as ações de sessão do lançador (os .desktop do pacote): `--confirm logout|reboot|poweroff --wait` abre a
//! mesma confirmação sem a contagem (só o clique age), e `--run lock|suspend` age direto, sem janela. O suspend
//! bloqueia antes e só suspende bloqueado. Sair só existe no lançador: nunca tem contagem.
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::ffi::CStr;
use std::process::ExitCode;
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime};

use gtk4::prelude::*;
use gtk4::{gdk, gio, glib};
use swaydesk_common::i18n::{ntr, tr};
use swaydesk_common::offline_updates::{self, Note, Plan, Request};
use swaydesk_common::resident;
use swaydesk_ui::cmd::{bin, spawn_detached};
use swaydesk_ui::label;
use swaydesk_ui::locked::{locked, locked_anywhere};
use swaydesk_ui::modal::ModalPanel;

const PROGRAM: &str = "session-menu";

/// Roda a ação à parte, depois de o menu fechar, e avisa se ela falhar: com o menu já fechado, um
/// bloqueio que não aconteceu passaria despercebido. A saída vai para um arquivo, não para um pipe: o
/// bloqueio fica em segundo plano e prenderia o pipe. $0 = session-action, $1 = ação, $2 = nome da ação,
/// $3 = log, $4 = título do aviso, $5 = texto do aviso com %s no lugar do nome. O mesmo texto do Python.
const RUNNER: &str = r#"sleep 0.2
if ! "$0" "$1" >"$3" 2>&1; then
  notify-send -u critical "$4" "$(printf "$5" "$2") $(tail -n 1 "$3")"
fi
"#;

/// (ação do session-action, texto, ícone Material da Nerd Font, tecla, classe). Tecla = inicial do
/// nome em inglês: Lock, Exit, Suspend, Reboot, Power off.
const ACTIONS: [(&str, &str, &str, &str, &str); 5] = [
    ("lock", "Lock", "\u{f033e}", "l", ""),
    ("logout", "Log out", "\u{f0343}", "e", ""),
    ("suspend", "Suspend", "\u{f0904}", "s", ""),
    ("reboot", "Restart", "\u{f0709}", "r", "warn"),
    ("poweroff", "Shut down", "\u{f0425}", "p", "danger"),
];
const I_USER: &str = "\u{f0006}";
/// A contagem do diálogo de fim de sessão do GNOME
const CONFIRM_SECONDS: u64 = 60;
/// A saída da confirmação que não chegou a abrir (o GTK sem tela): só com ela o sway-sessionmgr age sem
/// perguntar. Qualquer outra (o GTK sai com 1 quando o Sway some, um panic dá 101) não age: depois de a
/// confirmação aparecer, sair por erro nunca pode virar um reinício que ninguém confirmou
const CONFIRM_UNAVAILABLE: u8 = 3;

// O do Python, trocando o box-shadow do GTK 3 pelo do GTK 4 (igual) e tirando o padrão do Adwaita
const CSS: &str = r#"
window { background: rgba(0, 0, 0, 0.45); }
.card {
  margin: 24px;
  background: $bg-modal;
  border: 1px solid rgba(255, 255, 255, 0.06);
  border-radius: $r-panel;
  padding: 18px 20px;
  color: #dadada;
  box-shadow: 0 4px 18px rgba(0, 0, 0, 0.5);
}
.head-icon { font-family: "Symbols Nerd Font"; font-size: 30px; color: @accent_text; }
.title  { font-size: 16px; font-weight: bold; color: #ffffff; }
.sub    { color: $dim; font-size: 12px; }
.hint   { color: $dim; font-size: 11px; }
button.act {
  background: $bg-card; border: none; box-shadow: none; color: $fg-card; outline: none;
  border-radius: $r-box; padding: 16px 8px 12px 8px; min-width: 104px;
}
/* Só o botão com o foco tem cor: é o que o Enter ativa */
button.act:hover { background: $bg-hover; color: #ffffff; }
button.act:focus { background: @accent; color: @on_accent; }
button.act.warn:focus { background: #f27835; color: #ffffff; }
button.act.danger:focus { background: #fc4138; color: #ffffff; }
button.act:focus { box-shadow: inset 0 0 0 2px rgba(255, 255, 255, 0.5); }
.a-icon { font-family: "Symbols Nerd Font"; font-size: 32px; }
.a-name { font-size: 13px; }
.key {
  font-size: 10px; color: $dim-card; background: rgba(0, 0, 0, 0.25);
  border-radius: $r-chip; padding: 0 5px;
}
button.act:hover .key, button.act.warn:focus .key, button.act.danger:focus .key { color: #ffffff; }
button.act:focus .key { color: @on_accent; }
.note { color: #dadada; font-size: 13px; }
button.choice {
  background: $bg-card; border: none; box-shadow: none; color: $fg-card; outline: none;
  border-radius: $r-box; padding: 10px 18px; min-width: 120px;
}
button.choice:hover { background: $bg-hover; color: #ffffff; }
button.choice:focus { background: @accent; color: @on_accent; box-shadow: inset 0 0 0 2px rgba(255, 255, 255, 0.5); }
button.choice.warn:focus { background: #f27835; color: #ffffff; }
button.choice.danger:focus { background: #fc4138; color: #ffffff; }
"#;

/// "up 2 days 3 h", "up 5 h 12 min" ou "up 7 min": no máximo duas partes, como no Python.
fn uptime_text(secs: u64) -> String {
    let (days, rem) = (secs / 86400, secs % 86400);
    let (hours, minutes) = (rem / 3600, rem % 3600 / 60);
    let mut parts = Vec::new();
    if days > 0 {
        parts.push(ntr("%d day", "%d days", days));
    }
    if hours > 0 {
        parts.push(format!("{hours} h"));
    }
    parts.push(format!("{minutes} min"));
    parts.truncate(2);
    tr("up %s").replace("%s", &parts.join(" "))
}

fn read_uptime() -> Option<u64> {
    let text = std::fs::read_to_string("/proc/uptime").ok()?;
    text.split_whitespace().next()?.parse::<f64>().ok().map(|s| s as u64)
}

/// O nome de quem está na sessão (o primeiro campo do GECOS, ou o login) e o login.
fn user_names() -> (String, String) {
    // SAFETY: getpwuid devolve um ponteiro para dados estáticos da libc, copiados logo em seguida, na
    // linha principal, sem outra chamada de passwd no meio
    unsafe {
        let pw = libc::getpwuid(libc::getuid());
        if pw.is_null() {
            let login = std::env::var("USER").unwrap_or_default();
            return (login.clone(), login);
        }
        let login = CStr::from_ptr((*pw).pw_name).to_string_lossy().into_owned();
        let gecos = if (*pw).pw_gecos.is_null() { String::new() } else { CStr::from_ptr((*pw).pw_gecos).to_string_lossy().into_owned() };
        (real_name(&gecos, &login), login)
    }
}

fn real_name(gecos: &str, login: &str) -> String {
    let first = gecos.split(',').next().unwrap_or("").trim();
    if first.is_empty() { login.trim().to_string() } else { first.to_string() }
}

/// A ação de uma tecla: só a letra sozinha. Sem confirmação, Super+P ou Shift+P desligariam a máquina;
/// Caps Lock e Num Lock não contam como modificadores.
fn action_for_key(name: &str, modifiers: bool) -> Option<usize> {
    if modifiers {
        return None;
    }
    ACTIONS.iter().position(|a| a.3 == name)
}

/// Se a tela da janela está acesa, pelo `swaymsg -t get_outputs`: a da saída `connector`; sem saber qual, todas as
/// ligadas. Sem resposta legível, não: agir sem ser visto é pior que não agir
fn screen_lit(outputs: &str, connector: Option<&str>) -> bool {
    let Ok(value) = serde_json::from_str(outputs) else { return false };
    let outputs = swaydesk_displays_logic::outputs::parse(&value);
    let lit = |o: &swaydesk_displays_logic::outputs::Output| o.active && o.power;
    match connector {
        Some(name) => outputs.iter().any(|o| o.name == name && lit(o)),
        None => outputs.iter().any(lit) && outputs.iter().filter(|o| o.active).all(lit),
    }
}

/// Roda `argv` sem travar a janela: a resposta (o código de saída e a saída) chega depois; None: nem rodou ou morreu
/// por um sinal
fn ask(argv: &[&str], then: impl FnOnce(Option<(i32, String)>) + 'static) {
    let argv: Vec<&std::ffi::OsStr> = argv.iter().map(std::ffi::OsStr::new).collect();
    let flags = gio::SubprocessFlags::STDOUT_PIPE | gio::SubprocessFlags::STDERR_SILENCE;
    let Ok(query) = gio::Subprocess::newv(&argv, flags) else { return then(None) };
    let child = query.clone();
    query.communicate_utf8_async(None, gio::Cancellable::NONE, move |out| {
        let out = out.ok().filter(|_| child.has_exited()).map(|(out, _)| out.map(|o| o.to_string()).unwrap_or_default());
        then(out.map(|out| (child.exit_status(), out)));
    });
}

/// Pergunta ao Sway (`swaymsg -t TIPO`); uma resposta que passe de 0,5 s é descartada, que já pode ser velha
fn ask_sway(kind: &str, then: impl FnOnce(Option<String>) + 'static) {
    ask(&["timeout", "-k", "1", "0.5", "swaymsg", "-r", "-t", kind], move |out| then(out.filter(|(code, _)| *code == 0).map(|(_, out)| out)));
}

/// Se a tela da janela está acesa: o `output * power off` (a ociosidade, o atalho) não muda nada que o GDK veja. Fora do
/// Sway, não há a quem perguntar
fn ask_lit(panel: &Rc<ModalPanel>, then: impl FnOnce(Option<bool>) + 'static) {
    if !on_sway() {
        return then(Some(true));
    }
    let panel = panel.clone();
    ask_sway("get_outputs", move |out| then(out.map(|out| screen_lit(&out, panel.output_name().as_deref()))));
}

fn on_sway() -> bool {
    swaydesk_ui::output::on_layer_shell() && std::env::var_os("SWAYSOCK").is_some_and(|s| !s.is_empty())
}

/// Nenhum assento do Sway tem teclado (só toque ou ponteiro). O GDK diz que há um sempre
fn no_keyboard(seats: &str) -> bool {
    const KEYBOARD: u64 = 2; // wl_seat.capability
    serde_json::from_str::<serde_json::Value>(seats).ok().as_ref().and_then(|v| v.as_array()).is_some_and(|seats| {
        !seats.is_empty() && seats.iter().all(|s| s["capabilities"].as_u64().is_some_and(|c| c & KEYBOARD == 0))
    })
}

/// Quanto uma tela que esteve apagada tem de estar acesa: um monitor externo leva alguns segundos para mostrar algo
const LIT_AGAIN: Duration = Duration::from_secs(3);

/// Depois de a janela aparecer, o tempo para o GDK dizer em que monitor ela está
const FIRST_NOTE: Duration = Duration::from_millis(250);

/// Quanto se espera pelo quadro que prova que a janela está à vista, e por quanto tempo um vale na contagem
const FRAME_WAIT: Duration = Duration::from_secs(2);

/// Se o compositor mostrou a janela: ele só devolve os quadros do que está à vista (o Sway, só do que algo não cobre). É a
/// prova de que a sessão está desbloqueada: um bloqueio que morreu deixa o Sway bloqueado, e nenhum processo o diz. Uma
/// tecla não prova nada: o Sway bloqueado pode dar o teclado a uma camada
struct Frames {
    window: glib::WeakRef<gtk4::Window>,
    /// O que muda a cada pedido, sem que se veja: um redesenho igual ao anterior o GTK não manda
    mark: glib::WeakRef<gtk4::Widget>,
    /// O contador do relógio na hora do pedido: só vale um quadro começado depois
    asked: Cell<i64>,
    seen: Cell<Option<Instant>>,
}

impl Frames {
    fn new(panel: &ModalPanel) -> Frames {
        let mark = panel.card.last_child().unwrap_or_else(|| panel.card.clone().upcast());
        let frames = Frames { window: panel.window.downgrade(), mark: mark.downgrade(), asked: Cell::new(0), seen: Cell::new(None) };
        frames.request();
        frames
    }

    /// Esquece o que viu e pede um quadro novo
    fn request(&self) {
        self.seen.set(None);
        if let (Some(window), Some(mark)) = (self.window.upgrade(), self.mark.upgrade()) {
            self.asked.set(window.frame_clock().map_or(0, |clock| clock.frame_counter()));
            // Mais de dois valores: um segundo pedido antes do quadro do primeiro não volta ao que já está na tela
            let step = ((1.0 - mark.opacity()) * 255.0).round() as u32;
            mark.set_opacity(1.0 - f64::from((step + 1) % 6) / 255.0);
        }
    }

    /// Um quadro pedido por último já foi mostrado
    fn arrived(&self) -> bool {
        let clock = self.window.upgrade().filter(|w| w.is_mapped()).and_then(|w| w.frame_clock());
        clock.is_some_and(|clock| {
            (clock.history_start().max(self.asked.get() + 1)..=clock.frame_counter()).any(|n| clock.timings(n).is_some_and(|t| t.is_complete()))
        })
    }

    /// Para a contagem, a cada olhada dela: se a janela foi vista há pouco
    fn recent(&self) -> bool {
        if !on_sway() {
            return true;
        }
        if self.arrived() {
            self.request();
            self.seen.set(Some(Instant::now()));
        }
        self.seen.get().is_some_and(|at| at.elapsed() < FRAME_WAIT)
    }

    /// Para uma ação: `then(true)` quando um quadro pedido agora aparece; sem nenhum em [`FRAME_WAIT`], `then(false)`
    fn prove(panel: &ModalPanel, then: impl FnOnce(bool) + 'static) {
        if !on_sway() {
            return then(true);
        }
        let (frames, since, then) = (Frames::new(panel), Instant::now(), Cell::new(Some(then)));
        glib::timeout_add_local(Duration::from_millis(10), move || {
            let arrived = frames.arrived();
            if !arrived && since.elapsed() < FRAME_WAIT {
                return glib::ControlFlow::Continue;
            }
            if let Some(then) = then.take() {
                then(arrived);
            }
            glib::ControlFlow::Break
        });
    }
}

/// A tela do menu ou da confirmação. Só a anotação periódica (ao abrir e a cada segundo) diz se ela está acesa, nunca
/// uma tecla. Uma tecla, um clique ou o fim da contagem só agem se, na hora deles, a anotação a vê acesa (e, se esteve
/// apagada, há três segundos) e a resposta pedida ali confirma: a tecla que a acorda (o swayidle a religa com a mesma
/// tecla, e pode chegar antes dela) não age, nem a seguinte ou a repetição. Na dúvida, não age
struct Screen {
    panel: std::rc::Weak<ModalPanel>,
    /// Desde quando é vista acesa; None: apagada, sem resposta, ou a máquina acabou de acordar
    lit_since: Cell<Option<Instant>>,
    dark: Cell<bool>,
    /// Sem teclado nenhum e sem bloqueio no ar: a janela nunca tem o foco, e a contagem não o exige
    keyboardless: Cell<bool>,
    /// Quantas vezes apagou: uma entre a pergunta de uma ação e a resposta a anula
    offs: Cell<u64>,
    /// Um bloqueio a escondeu: daí em diante, só vale com a prova dos quadros ([`Frames`]). Sem bloqueio nenhum, a prova
    /// não entra: num compositor que não mandasse os quadros, ninguém desligaria a máquina pelo menu
    after_lock: Cell<bool>,
    watching: Cell<bool>,
    warned: Cell<bool>,
    /// Os dois relógios da última olhada: o do calendário anda enquanto a máquina dorme; o monotônico para no S3, mas pode
    /// andar no s2idle
    clocks: Cell<(Instant, SystemTime)>,
}

/// Entre duas olhadas passa no máximo 1 s; mais que isto, em qualquer dos relógios, é a máquina dormindo num s2idle. Um laço
/// atrasado alguns segundos (a máquina ocupada) não chega aqui: a contagem nunca acabaria
const LONG_GAP: Duration = Duration::from_secs(4);

/// A máquina dormiu entre duas olhadas (ou acertaram o relógio para a frente: aí só se recomeça, o que é seguro)
fn slept(monotonic: Duration, wall: Duration) -> bool {
    wall > monotonic + Duration::from_secs(2) || monotonic > LONG_GAP || wall > LONG_GAP
}

impl Screen {
    fn watch(panel: &Rc<ModalPanel>) -> Rc<Screen> {
        let screen = Rc::new(Screen {
            panel: Rc::downgrade(panel),
            lit_since: Cell::new(Some(Instant::now())),
            dark: Cell::new(false),
            keyboardless: Cell::new(false),
            offs: Cell::new(0),
            after_lock: Cell::new(false),
            watching: Cell::new(false),
            warned: Cell::new(false),
            clocks: Cell::new((Instant::now(), SystemTime::now())),
        });
        let weak = Rc::downgrade(&screen);
        glib::timeout_add_local(Duration::from_secs(1), move || {
            let Some(screen) = weak.upgrade() else { return glib::ControlFlow::Break };
            let Some(panel) = screen.panel.upgrade() else { return glib::ControlFlow::Break };
            // Escondida (sem saída), não há o que perguntar, e ao voltar vale a dúvida
            if panel.window.is_mapped() {
                screen.note();
            } else {
                screen.off();
            }
            glib::ControlFlow::Continue
        });
        // A primeira, com a janela já no monitor dela: sem saber qual, outra tela apagada contaria
        let weak = Rc::downgrade(&screen);
        panel.window.connect_map(move |_| {
            let weak = weak.clone();
            glib::timeout_add_local_once(FIRST_NOTE, move || {
                if let Some(screen) = weak.upgrade() {
                    screen.note();
                }
            });
        });
        screen
    }

    fn off(&self) {
        if self.lit_since.take().is_some() {
            self.offs.set(self.offs.get() + 1);
        }
        self.dark.set(true);
    }

    fn check_sleep(&self) {
        let (monotonic, wall) = self.clocks.replace((Instant::now(), SystemTime::now()));
        if slept(monotonic.elapsed(), wall.elapsed().unwrap_or_default()) {
            self.off();
        }
    }

    /// A anotação, uma de cada vez
    fn note(self: &Rc<Self>) {
        self.check_sleep();
        let Some(panel) = self.panel.upgrade() else { return };
        if on_sway() && !panel.has_keyboard() {
            let screen = self.clone();
            ask_sway("get_seats", move |out| {
                if !out.is_some_and(|out| no_keyboard(&out)) {
                    return screen.keyboardless.set(false);
                }
                // Sem teclado nenhum, o foco não diz se a tela está bloqueada. Nem se a sessão à vista é outra: num tty que não
                // está à vista o Sway fica sem teclado, e um bloqueio na outra também segura a contagem
                screen.keyboardless.set(!locked_anywhere());
            });
        }
        if self.watching.replace(true) {
            return;
        }
        let screen = self.clone();
        ask_lit(&panel, move |answer| {
            screen.watching.set(false);
            if answer.is_none() && !screen.warned.replace(true) {
                eprintln!("{PROGRAM}: sem resposta do swaymsg sobre a tela: só o bloqueio age");
            }
            // Sem resposta, nada se sabe de novo: a ação daquela hora é recusada pela pergunta dela
            match answer {
                Some(false) => screen.off(),
                Some(true) if screen.lit_since.get().is_none() => screen.lit_since.set(Some(Instant::now())),
                _ => {}
            }
        });
    }

    fn lit(&self) -> bool {
        self.check_sleep();
        self.lit_since.get().is_some()
    }

    /// `then(true)` se uma ação pedida agora pode rodar
    fn ask(self: &Rc<Self>, then: impl FnOnce(bool) + 'static) {
        self.check_sleep();
        let settled = self.lit_since.get().is_some_and(|since| !self.dark.get() || since.elapsed() >= LIT_AGAIN);
        let Some(panel) = self.panel.upgrade().filter(|_| settled) else { return then(false) };
        let (screen, offs) = (self.clone(), self.offs.get());
        // A segunda pergunta é a tela na hora de agir: a primeira resposta pode ter vindo de antes de ela apagar
        let again = panel.clone();
        ask_lit(&panel, move |answer| {
            if answer != Some(true) {
                return then(false);
            }
            ask_lit(&again, move |answer| {
                let Some(panel) = screen.panel.upgrade().filter(|_| answer == Some(true)) else { return then(false) };
                let after_lock = screen.after_lock.get();
                let done = move |seen: bool| {
                    // A resposta de antes de a máquina dormir pode ser lida só ao acordar, à frente da olhada periódica
                    screen.check_sleep();
                    then(seen && screen.offs.get() == offs);
                };
                if after_lock { Frames::prove(&panel, done) } else { done(true) }
            });
        });
    }
}

/// As teclas seguradas: a repetição de uma não age de novo
#[derive(Default)]
struct Held(RefCell<HashSet<u32>>);

impl Held {
    /// Liga à janela e devolve o conjunto; `press` diz se a tecla é um aperto novo
    fn watch(window: &gtk4::Window, keys: &gtk4::EventControllerKey) -> Rc<Held> {
        let held = Rc::new(Held::default());
        let released = held.clone();
        keys.connect_key_released(move |_, _, code, _| {
            released.0.borrow_mut().remove(&code);
        });
        let unfocused = held.clone();
        window.connect_is_active_notify(move |window| {
            if !window.is_active() {
                unfocused.0.borrow_mut().clear();
            }
        });
        held
    }

    fn press(&self, code: u32) -> bool {
        self.0.borrow_mut().insert(code)
    }
}

fn modified(state: gdk::ModifierType) -> bool {
    state.intersects(gtk4::accelerator_get_default_mod_mask() | gdk::ModifierType::SUPER_MASK)
}

/// Enter e espaço: acionam o botão focado no próprio aperto, e não no `clicked` que o GTK emite 250 ms depois
fn activates(key: gdk::Key) -> bool {
    matches!(key, gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::ISO_Enter | gdk::Key::space)
}

/// O próximo botão das setas, em círculo.
fn next_index(current: Option<usize>, right: bool, len: usize) -> usize {
    let i = current.unwrap_or(0);
    if right { (i + 1) % len } else { (i + len - 1) % len }
}

/// Outro session-menu abriu no lugar deste: o arquivo de PID nomeia outro vivo. Com a trava, espera quem está
/// abrindo gravar o dele. Sem ninguém nomeado (arquivo perdido, vazio ou que não pôde ser gravado), não: recusar aí
/// deixaria o clique sem efeito e a contagem de um reinício pedido sem cumprir
fn replaced() -> bool {
    let _lock = resident::take_lock(&resident::lockfile(PROGRAM), Duration::from_secs(2));
    resident::names_another(&resident::pidfile(PROGRAM), PROGRAM)
}

/// Fecha sem agir e avisa: quem pediu a ação não pode achar que ela foi feita
fn refuse(panel: &ModalPanel, reason: &str) {
    panel.close(&format!("{reason}: não é mais o atual"));
    let body = tr("Not done: another session window is open.");
    if let Err(err) = spawn_detached("notify-send", &["-u", "critical", &tr("Session"), &body]) {
        eprintln!("{PROGRAM}: notify-send: {err}");
    }
}

struct Menu {
    panel: Rc<ModalPanel>,
    screen: Rc<Screen>,
    /// A ação mais nova à espera da resposta sobre a tela: as anteriores não agem
    question: Cell<u64>,
    buttons: Vec<gtk4::Button>,
}

impl Menu {
    fn new(main_loop: &glib::MainLoop) -> Rc<Menu> {
        let panel = ModalPanel::new(PROGRAM, "session-menu", CSS, 14, main_loop);
        let card = &panel.card;

        // Cabeçalho: usuário, máquina e há quanto tempo está ligada
        let (name, login) = user_names();
        let host = glib::host_name();
        let head = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
        head.append(&label(I_USER, &["head-icon"], 0.5));
        let col = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        col.set_valign(gtk4::Align::Center);
        col.append(&label(&name, &["title"], 0.0));
        let uptime = read_uptime().map(uptime_text).unwrap_or_default();
        col.append(&label(&format!("{login}@{host} · {uptime}"), &["sub"], 0.0));
        head.append(&col);
        card.append(&head);

        let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
        row.set_homogeneous(true);
        let mut buttons = Vec::new();
        for (_, text, icon, key, class) in ACTIONS {
            let button = gtk4::Button::new();
            button.add_css_class("act");
            if !class.is_empty() {
                button.add_css_class(class);
            }
            let content = gtk4::Box::new(gtk4::Orientation::Vertical, 8);
            content.append(&label(icon, &["a-icon"], 0.5));
            content.append(&label(&tr(text), &["a-name"], 0.5));
            let k = label(key, &["key"], 0.5);
            k.set_halign(gtk4::Align::Center);
            content.append(&k);
            button.set_child(Some(&content));
            // O nome para o leitor de tela: o glifo, o texto e a tecla ficam em rótulos dentro do botão
            button.update_property(&[gtk4::accessible::Property::Label(&tr(text))]);
            row.append(&button);
            buttons.push(button);
        }
        card.append(&row);
        card.append(&label(&tr("arrows and Enter · click outside or Esc to close"), &["hint"], 0.5));

        let menu = Rc::new(Menu { screen: Screen::watch(&panel), panel, question: Cell::new(0), buttons });
        for (i, button) in menu.buttons.iter().enumerate() {
            let weak = Rc::downgrade(&menu);
            button.connect_clicked(move |_| {
                if let Some(m) = weak.upgrade() {
                    m.run(i);
                }
            });
        }

        // Na captura: as setas chegam aqui antes da navegação de foco do GTK, que não anda em círculo
        let keys = gtk4::EventControllerKey::new();
        keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let weak = Rc::downgrade(&menu);
        let held = Held::watch(&menu.panel.window, &keys);
        keys.connect_key_pressed(move |_, key, code, state| {
            let Some(m) = weak.upgrade() else { return glib::Propagation::Proceed };
            if !held.press(code) {
                return glib::Propagation::Stop;
            }
            m.on_key(key, state)
        });
        menu.panel.window.add_controller(keys);

        menu.panel.show();
        menu.buttons[0].grab_focus();
        menu
    }

    fn on_key(self: &Rc<Self>, key: gdk::Key, state: gdk::ModifierType) -> glib::Propagation {
        let name = key.to_lower().name().map(|n| n.to_lowercase()).unwrap_or_default();
        let modifiers = modified(state);
        if let Some(i) = action_for_key(&name, modifiers) {
            self.run(i);
            return glib::Propagation::Stop;
        }
        let focus = gtk4::prelude::GtkWindowExt::focus(&self.panel.window);
        let current = self.buttons.iter().position(|b| focus.as_ref().is_some_and(|f| f == b || f.is_ancestor(b)));
        if let Some(i) = current.filter(|_| activates(key)) {
            // Com um modificador, nem o GTK aciona o botão
            if !modifiers {
                self.run(i);
            }
            return glib::Propagation::Stop;
        }
        if name == "left" || name == "right" {
            self.buttons[next_index(current, name == "right", self.buttons.len())].grab_focus();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed // Tab, Enter e espaço: a navegação normal do GTK; Esc: o ModalPanel
    }

    /// Só age com a tela acesa: uma tecla apertada para acordá-la não age. O bloqueio nunca espera nem é barrado:
    /// recusá-lo deixaria a sessão aberta para quem passar
    fn run(self: &Rc<Self>, i: usize) {
        if self.panel.is_closing() {
            return; // já rodou uma ação: duas ativações juntas dariam, por exemplo, dois suspends
        }
        if ACTIONS[i].0 == "lock" {
            return self.act(i);
        }
        let question = self.question.get() + 1;
        self.question.set(question);
        let menu = self.clone();
        self.screen.ask(move |lit| {
            if lit && menu.question.get() == question && !menu.panel.is_closing() {
                menu.act(i);
            }
        });
    }

    /// Fecha antes (o bloqueio não deve abrir com o menu por cima) e roda a ação à parte.
    fn act(&self, i: usize) {
        let (action, text, ..) = ACTIONS[i];
        // Por baixo do bloqueio, nada age, venha de onde vier
        if action != "lock" && locked() {
            return self.panel.close(swaydesk_ui::LOCKED);
        }
        if action != "lock" && replaced() {
            return refuse(&self.panel, action);
        }
        spawn_action(action, &tr(text));
        self.panel.close(action);
    }
}


/// O título, o botão, o ícone e a classe do pedido.
fn confirm_texts(request: Request) -> (String, String, &'static str, &'static str) {
    match request {
        Request::Reboot => (tr("Restart"), tr("Restart now"), "\u{f0709}", "warn"),
        Request::Shutdown => (tr("Shut down"), tr("Shut down now"), "\u{f0425}", "danger"),
        Request::Logout => (tr("Log out"), tr("Log out now"), "\u{f0343}", ""),
    }
}

/// "O sistema vai reiniciar automaticamente em %d segundos", como no GNOME. None para sair, que não tem contagem.
fn countdown_text(request: Request, seconds: u64) -> Option<String> {
    Some(match request {
        Request::Reboot => ntr("The system will restart automatically in %d second",
                               "The system will restart automatically in %d seconds", seconds),
        Request::Shutdown => ntr("The system will power off automatically in %d second",
                                 "The system will power off automatically in %d seconds", seconds),
        Request::Logout => return None,
    })
}

/// A ação roda sozinha no fim da contagem? Só no pedido de um app (sway-sessionmgr): o do lançador vem com
/// --wait e espera o clique para sempre.
fn timed(request: Request, args: &[String]) -> bool {
    countdown_text(request, CONFIRM_SECONDS).is_some() && !args.iter().any(|a| a == "--wait")
}

fn note_text(note: Note) -> Option<String> {
    match note {
        Note::None => None,
        Note::InstallOnRestart => Some(tr("Updates will be installed during the restart.")),
        Note::InstallThenPowerOff => Some(tr("The computer will restart to install the updates and then power off.")),
        Note::InstallOnNextBoot => Some(tr("Updates will be installed the next time the computer starts.")),
    }
}

/// Os segundos que faltam, arredondados para cima: 60 logo ao abrir, 0 só no fim.
fn seconds_left(elapsed: Duration) -> u64 {
    CONFIRM_SECONDS.saturating_sub(elapsed.as_secs()).min(CONFIRM_SECONDS)
}

struct Confirm {
    panel: Rc<ModalPanel>,
    request: Request,
    plan: Plan,
    bus: Option<gio::DBusConnection>,
    screen: Rc<Screen>,
    countdown: Option<gtk4::Label>,
    started: Cell<Instant>,
    /// Uma pergunta sobre a tela já feita: a contagem não faz outra por cima
    asking: Cell<bool>,
    done: Cell<bool>,
    /// Escondida até a tela desbloquear
    locked_out: Cell<bool>,
    cancel: gtk4::Button,
    accept: gtk4::Button,
}

impl Confirm {
    fn new(main_loop: &glib::MainLoop, request: Request, timed: bool) -> Rc<Confirm> {
        let panel = ModalPanel::new(PROGRAM, "session-menu", CSS, 14, main_loop);
        let bus = gtk4::gio::bus_get_sync(gtk4::gio::BusType::Session, gtk4::gio::Cancellable::NONE).ok();
        let plan = offline_updates::plan(request, offline_updates::query(bus.as_ref()));
        let (title, button, icon, class) = confirm_texts(request);
        let card = &panel.card;

        let head = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
        head.append(&label(icon, &["head-icon"], 0.5));
        let col = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        col.set_valign(gtk4::Align::Center);
        col.append(&label(&title, &["title"], 0.0));
        let countdown = countdown_text(request, CONFIRM_SECONDS).filter(|_| timed).map(|text| label(&text, &["sub"], 0.0));
        if let Some(countdown) = &countdown {
            col.append(countdown);
        }
        head.append(&col);
        card.append(&head);
        if let Some(text) = note_text(plan.note) {
            let note = label(&text, &["note"], 0.0);
            note.set_wrap(true);
            note.set_max_width_chars(48);
            card.append(&note);
        }

        let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
        row.set_homogeneous(true);
        row.set_halign(gtk4::Align::End);
        let cancel = gtk4::Button::with_label(&tr("Cancel"));
        cancel.add_css_class("choice");
        let accept = gtk4::Button::with_label(&button);
        accept.add_css_class("choice");
        if !class.is_empty() {
            accept.add_css_class(class);
        }
        row.append(&cancel);
        row.append(&accept);
        card.append(&row);
        let hint = if plan.kept_on_cancel {
            tr("If you cancel, the updates stay downloaded; nothing is installed now.")
        } else {
            tr("click outside or Esc to cancel")
        };
        let hint = label(&hint, &["hint"], 0.5);
        hint.set_wrap(true);
        hint.set_max_width_chars(48);
        card.append(&hint);

        let confirm = Rc::new(Confirm { screen: Screen::watch(&panel), panel, request, plan, bus, countdown, started: Cell::new(Instant::now()), asking: Cell::new(false), done: Cell::new(false), locked_out: Cell::new(false), cancel, accept });
        let weak = Rc::downgrade(&confirm);
        confirm.cancel.connect_clicked(move |_| {
            if let Some(c) = weak.upgrade() {
                c.panel.close("cancelar");
            }
        });
        let weak = Rc::downgrade(&confirm);
        confirm.accept.connect_clicked(move |_| {
            if let Some(c) = weak.upgrade() {
                c.run("agora");
            }
        });

        // As setas trocam de botão; sem as letras do menu: aqui uma tecla solta não age
        let keys = gtk4::EventControllerKey::new();
        keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let weak = Rc::downgrade(&confirm);
        let held = Held::watch(&confirm.panel.window, &keys);
        keys.connect_key_pressed(move |_, key, code, state| {
            let Some(c) = weak.upgrade() else { return glib::Propagation::Proceed };
            if !held.press(code) {
                return glib::Propagation::Stop;
            }
            if activates(key) && c.accept.has_focus() {
                if !modified(state) {
                    c.run("agora");
                }
                return glib::Propagation::Stop;
            }
            if matches!(key, gdk::Key::Left | gdk::Key::Right | gdk::Key::KP_Left | gdk::Key::KP_Right) {
                let target = if c.cancel.has_focus() { &c.accept } else { &c.cancel };
                target.grab_focus();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        confirm.panel.window.add_controller(keys);

        if confirm.countdown.is_some() {
            let (weak, frames) = (Rc::downgrade(&confirm), Frames::new(&confirm.panel));
            glib::timeout_add_local(Duration::from_millis(250), move || {
                let Some(c) = weak.upgrade() else { return glib::ControlFlow::Break };
                if c.panel.is_closing() || c.done.get() {
                    return glib::ControlFlow::Break;
                }
                // Só conta à vista: fora da tela, com ela apagada, sem o teclado (a tela bloqueada por cima) ou coberta (um
                // bloqueio que morreu), volta aos 60 s
                let seen = !c.screen.after_lock.get() || frames.recent();
                if !c.panel.on_screen() || !c.screen.lit() || !c.has_keyboard() || !seen {
                    c.started.set(Instant::now());
                }
                let left = seconds_left(c.started.get().elapsed());
                if left == 0 {
                    c.run("contagem");
                    return glib::ControlFlow::Continue;
                }
                if let (Some(label), Some(text)) = (&c.countdown, countdown_text(c.request, left)) {
                    label.set_text(&text);
                }
                glib::ControlFlow::Continue
            });
        }

        let weak = Rc::downgrade(&confirm);
        confirm.panel.set_on_lock(move || {
            if let Some(c) = weak.upgrade() {
                c.wait_unlock();
            }
        });
        // Se a saída dela sumir, o painel pode fechá-la, como o Cancelar: sempre no Sway 1.10, onde, levada a outra, ficava
        // sem teclado; do 1.11 em diante, o compositor pode levá-la a outra saída a tempo, e ela segue
        confirm.panel.show();
        // O foco no Cancelar: um Enter digitado para outra janela não reinicia a máquina
        confirm.cancel.grab_focus();
        confirm
    }

    /// Bloqueada, a confirmação espera escondida, sem o teclado, e volta com a contagem do começo: o pedido (o reinício de
    /// uma atualização) não se perde. Só pergunta enquanto espera, e só volta com a tela livre em duas olhadas seguidas (um
    /// bloqueio que caiu dá lugar a outro)
    fn wait_unlock(self: &Rc<Self>) {
        self.panel.window.set_visible(false);
        self.screen.after_lock.set(true);
        self.started.set(Instant::now());
        if self.locked_out.replace(true) {
            return;
        }
        let (weak, free) = (Rc::downgrade(self), Cell::new(false));
        glib::timeout_add_local(Duration::from_secs(1), move || {
            let Some(c) = weak.upgrade() else { return glib::ControlFlow::Break };
            if c.panel.is_closing() || c.done.get() {
                return glib::ControlFlow::Break;
            }
            let unlocked = !locked();
            if !(free.replace(unlocked) && unlocked) {
                return glib::ControlFlow::Continue;
            }
            c.locked_out.set(false);
            c.started.set(Instant::now());
            c.panel.show();
            c.cancel.grab_focus();
            glib::ControlFlow::Break
        });
    }

    /// Esconde o diálogo, trata a atualização offline (o SetAction) e roda a ação à parte, como o menu.
    fn run(self: &Rc<Self>, reason: &'static str) {
        if self.panel.is_closing() || self.done.get() || self.asking.replace(true) {
            return;
        }
        let confirm = self.clone();
        self.screen.ask(move |lit| {
            confirm.answered(reason, lit);
        });
    }

    fn answered(&self, reason: &str, lit: bool) {
        self.asking.set(false);
        if self.panel.is_closing() || self.done.get() {
            return;
        }
        // Com a tela apagada, ninguém viu: nada feito, e a contagem volta ao começo. O mesmo se a tela foi bloqueada ou
        // sumiu enquanto a resposta vinha
        let unseen = reason == "contagem" && !(self.panel.on_screen() && self.has_keyboard());
        // O lit de agora: a máquina pode ter dormido enquanto a resposta vinha. Bloqueada, nem a contagem nem uma tecla agem
        if !lit || unseen || !self.screen.lit() || locked() {
            self.started.set(Instant::now());
            return;
        }
        self.done.set(true);
        self.act(reason);
    }

    /// Nada tirou o teclado da confirmação (a tela bloqueada por cima o tira)
    fn has_keyboard(&self) -> bool {
        self.panel.has_keyboard() || self.screen.keyboardless.get()
    }

    fn act(&self, reason: &str) {
        // A contagem age sozinha: fora da tela, ninguém a veria para cancelar
        if (reason == "contagem" && !self.panel.window.is_mapped()) || replaced() {
            return refuse(&self.panel, reason);
        }
        self.panel.window.set_visible(false);
        let action = offline_updates::confirm(self.bus.as_ref(), &self.plan);
        let (title, ..) = confirm_texts(self.request);
        spawn_action(action, &title);
        self.panel.close(&format!("{reason}: {action}"));
    }
}

/// O RUNNER de uma ação do --run: o suspend bloqueia antes (no Sway, o único desktop das entradas do
/// lançador, o session-action lock é o sway-lock, que só volta com a tela bloqueada) e não suspende se o
/// bloqueio falhar, mesmo sem o swayidle e o before-sleep dele.
fn run_script(action: &str) -> String {
    if action == "suspend" {
        RUNNER.replace(r#""$0" "$1" >"$3" 2>&1"#, r#"{ "$0" lock && "$0" "$1"; } >"$3" 2>&1"#)
    } else {
        RUNNER.to_string()
    }
}

/// O session-action à parte, pelo RUNNER: avisa se falhar.
fn spawn_action(action: &str, text: &str) {
    spawn_script(RUNNER, action, text)
}

fn spawn_script(script: &str, action: &str, text: &str) {
    let log = resident::runtime_dir().join("session-action.log");
    let args = [
        "-c".to_string(),
        script.to_string(),
        bin("session-action").to_string_lossy().into_owned(),
        action.to_string(),
        text.to_string(),
        log.to_string_lossy().into_owned(),
        tr("Session"),
        tr("Could not run: %s."),
    ];
    if let Err(err) = spawn_detached("sh", &args) {
        eprintln!("{PROGRAM}: could not run session-action {action}: {err}");
    }
}

/// O pedido do `--confirm`: Some(Ok) com a ação, Some(Err) se ela não existe, None sem o `--confirm`.
fn confirm_arg(args: &[String]) -> Option<Result<Request, String>> {
    let at = args.iter().position(|a| a == "--confirm")?;
    let action = args.get(at + 1).cloned().unwrap_or_default();
    Some(Request::from_action(&action).ok_or(action))
}

/// A ação do `--run`: Some(Ok) para lock e suspend, Some(Err) para qualquer outra (as que perdem trabalho só
/// pelo --confirm), None sem o `--run`.
fn run_arg(args: &[String]) -> Option<Result<&'static str, String>> {
    let at = args.iter().position(|a| a == "--run")?;
    let action = args.get(at + 1).cloned().unwrap_or_default();
    Some(["lock", "suspend"].into_iter().find(|a| *a == action).ok_or(action))
}

const USAGE: &str = "usage: swaydesk-session-menu [--confirm logout|reboot|poweroff [--wait] | --run lock|suspend]\n\
    Opens the session menu (lock, log out, suspend, reboot, power off); with --confirm, only the confirmation\n\
    (--wait: no countdown); with --run, locks or suspends (locking first) without a window.";

fn main() -> ExitCode {
    // O --help/-h só mostra o uso: sem isso, ele abria o menu (visto ao rodar à mão, num Sway comum)
    swaydesk_common::early_args!(USAGE);
    if std::env::args().nth(1).as_deref() == Some("--check") {
        return ExitCode::SUCCESS; // o session-menu em Python confere que o binário carrega
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run_arg(&args) {
        Some(Err(action)) => {
            eprintln!("{PROGRAM}: --run takes lock or suspend, not '{action}'");
            return ExitCode::from(2);
        }
        Some(Ok(action)) => {
            let title = if action == "lock" { tr("Lock") } else { tr("Suspend") };
            spawn_script(&run_script(action), action, &title);
            return ExitCode::SUCCESS;
        }
        None => {}
    }
    let confirm = match confirm_arg(&args) {
        Some(Err(action)) => {
            eprintln!("{PROGRAM}: --confirm takes logout, reboot or poweroff, not '{action}'");
            return ExitCode::from(2);
        }
        Some(Ok(request)) => Some((request, timed(request, &args))),
        None => None,
    };
    // Abrir o menu de novo só fecha; não fecha os popups da barra (o menu fica por cima deles). A
    // confirmação sempre abre: no lugar do menu, ou de outra confirmação (que é cancelada, sem agir), e o
    // menu aberto sobre uma confirmação a cancela. Sem a trava em 2 s (outro pedido abrindo junto), sai
    // com 0 sem mostrar nada: o pedido se perde, mas sem agir, e a atualização agendada continua
    let shown = Rc::new(Cell::new(false));
    let built = shown.clone();
    let nowhere = Rc::new(Cell::new(false));
    let unseen = nowhere.clone();
    let code = swaydesk_ui::run_single(PROGRAM, &[], |open| confirm.is_none() && confirm_arg(open).is_none(), |main_loop| {
        // Sem monitor nenhum a confirmação não abre nem age. Não é a saída 3: com ela o sway-sessionmgr age sem perguntar
        if confirm.is_some() && gdk::Display::default().is_none_or(|d| d.monitors().n_items() == 0) {
            eprintln!("{PROGRAM}: no monitor: the confirmation was not opened");
            built.set(true);
            unseen.set(true);
            return None;
        }
        let window: Rc<dyn std::any::Any> = match confirm {
            Some((request, timed)) => Confirm::new(main_loop, request, timed),
            None => Menu::new(main_loop),
        };
        built.set(true);
        Some(window)
    }, || {});
    if confirm.is_some() && !shown.get() && code == ExitCode::FAILURE {
        return ExitCode::from(CONFIRM_UNAVAILABLE); // o GTK não iniciou: nada apareceu
    }
    if nowhere.get() {
        return ExitCode::SUCCESS;
    }
    code
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_lit_screen_lets_it_act() {
        let lit = r#"[{"name":"A","active":true,"power":true},{"name":"B","active":true,"power":false}]"#;
        assert!(screen_lit(lit, Some("A")));
        assert!(!screen_lit(lit, Some("B")));
        assert!(!screen_lit(lit, Some("C")));
        assert!(!screen_lit(lit, None)); // sem saber qual, todas as ligadas têm de estar acesas
        assert!(screen_lit(r#"[{"name":"A","active":true,"power":true},{"name":"B","active":false,"power":false}]"#, None));
        assert!(!screen_lit(r#"[{"name":"A","active":false,"power":false}]"#, None));
        assert!(!screen_lit("[]", None));
        assert!(!screen_lit("", Some("A")));
    }

    #[test]
    fn a_jump_of_the_wall_clock_or_a_long_gap_is_a_sleep() {
        let s = Duration::from_secs;
        assert!(slept(s(1), s(3600))); // S3: só o do calendário
        assert!(slept(s(56), s(56))); // s2idle: os dois
        assert!(slept(s(5), Duration::ZERO)); // s2idle, com o relógio acertado para trás ao acordar
        assert!(!slept(s(1), s(1)));
        assert!(!slept(s(3), s(3))); // a máquina ocupada
        assert!(!slept(s(1), Duration::ZERO)); // o relógio voltou
    }

    #[test]
    fn only_a_seat_without_a_keyboard_drops_the_focus_rule() {
        assert!(no_keyboard(r#"[{"name":"seat0","capabilities":1}]"#));
        assert!(no_keyboard(r#"[{"capabilities":4},{"capabilities":1}]"#));
        assert!(!no_keyboard(r#"[{"capabilities":3}]"#));
        assert!(!no_keyboard(r#"[{"capabilities":1},{"capabilities":2}]"#));
        assert!(!no_keyboard("[]"));
        assert!(!no_keyboard(""));
    }

    #[test]
    fn uptime_keeps_two_parts() {
        assert_eq!(uptime_text(7 * 60 + 30), "up 7 min");
        assert_eq!(uptime_text(5 * 3600 + 12 * 60), "up 5 h 12 min");
        assert_eq!(uptime_text(86400 + 3 * 3600 + 59), "up 1 day 3 h");
        assert_eq!(uptime_text(2 * 86400 + 4 * 60), "up 2 days 4 min");
        assert_eq!(uptime_text(0), "up 0 min");
    }

    #[test]
    fn the_name_comes_from_gecos_or_login() {
        assert_eq!(real_name("Nome Sobrenome,,,", "nome"), "Nome Sobrenome");
        assert_eq!(real_name(",,,", "nome"), "nome");
        assert_eq!(real_name("", "nome"), "nome");
    }

    #[test]
    fn confirm_takes_logout_too() {
        assert_eq!(confirm_arg(&args(&["--confirm", "logout"])), Some(Ok(Request::Logout)));
        assert_eq!(confirm_texts(Request::Logout).0, "Log out");
        assert_eq!(confirm_texts(Request::Logout).1, "Log out now");
        assert_eq!(countdown_text(Request::Logout, 60), None);
    }

    /// Decisão do usuário (04/12): o que veio do lançador (--wait) espera o clique para sempre. Só o pedido de um
    /// app, pelo sway-sessionmgr, tem a contagem; sair só existe no lançador
    #[test]
    fn the_launcher_confirmations_never_act_on_their_own() {
        for action in ["reboot", "poweroff", "logout"] {
            let a = args(&["--confirm", action, "--wait"]);
            let request = confirm_arg(&a).unwrap().unwrap();
            assert!(!timed(request, &a), "{action}");
        }
        assert!(timed(Request::Reboot, &args(&["--confirm", "reboot"])));
        assert!(timed(Request::Shutdown, &args(&["--confirm", "poweroff"])));
        assert!(!timed(Request::Logout, &args(&["--confirm", "logout"])));
    }

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    /// O --run (o lançador) só aceita o que não perde nada: desligar, reiniciar e sair sempre pelo --confirm
    #[test]
    fn run_takes_only_lock_and_suspend() {
        assert_eq!(run_arg(&args(&["--run", "lock"])), Some(Ok("lock")));
        assert_eq!(run_arg(&args(&["--run", "suspend"])), Some(Ok("suspend")));
        for action in ["poweroff", "reboot", "logout", "x", ""] {
            assert_eq!(run_arg(&args(&["--run", action])), Some(Err(action.to_string())), "{action}");
        }
        assert_eq!(run_arg(&args(&["--confirm", "reboot"])), None);
    }

    /// Suspender pelo lançador bloqueia antes, e só suspende se o bloqueio deu certo
    #[test]
    fn suspend_locks_first() {
        let dir = std::env::temp_dir().join(format!("session-run-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (fake, calls, log) = (dir.join("session-action"), dir.join("calls"), dir.join("log"));
        for (lock_ok, expected) in [(true, "lock\nsuspend\n"), (false, "lock\n")] {
            let _ = std::fs::remove_file(&calls);
            let fail = if lock_ok { "" } else { "[ \"$1\" = lock ] && exit 1\n" };
            std::fs::write(&fake, format!("echo \"$1\" >> '{}'\n{fail}exit 0\n", calls.display())).unwrap();
            // O mesmo texto do --run, com o falso rodado pelo sh e um notify-send que não avisa ninguém (o
            // PATH só tem ele e o sleep e o tail do sistema)
            std::os::unix::fs::symlink("/bin/true", dir.join("notify-send")).ok();
            let status = std::process::Command::new("sh")
                .env("PATH", format!("{}:/usr/bin:/bin", dir.display()))
                .args(["-c", &run_script("suspend").replace("\"$0\"", "sh \"$0\"")])
                .args([fake.to_str().unwrap(), "suspend", "Suspend", log.to_str().unwrap(), "t", "%s"])
                .status()
                .unwrap();
            assert!(status.success());
            assert_eq!(std::fs::read_to_string(&calls).unwrap(), expected);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Sem o bloqueio (ou sem o próprio session-action), o --run avisa e não suspende
    #[test]
    fn a_run_that_cannot_start_says_so() {
        let dir = std::env::temp_dir().join(format!("session-run-missing-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (notice, log) = (dir.join("notice"), dir.join("log"));
        let notify = dir.join("notify-send");
        std::fs::write(&notify, format!("#!/bin/sh\necho \"$*\" >> '{}'\n", notice.display())).unwrap();
        std::fs::set_permissions(&notify, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        for action in ["lock", "suspend"] {
            let _ = std::fs::remove_file(&notice);
            let status = std::process::Command::new("sh")
                .env("PATH", format!("{}:/usr/bin:/bin", dir.display()))
                .args(["-c", &run_script(action), "/nonexistent/session-action", action, "Name", log.to_str().unwrap(),
                       "Session", "Could not run: %s."])
                .status()
                .unwrap();
            assert!(status.success(), "{action}");
            let said = std::fs::read_to_string(&notice).unwrap_or_default();
            assert!(said.contains("-u critical Session Could not run: Name."), "{action}: {said}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_the_bare_letter_runs_an_action() {
        assert_eq!(action_for_key("p", false), Some(4));
        assert_eq!(action_for_key("p", true), None);
        assert_eq!(action_for_key("l", false), Some(0));
        assert_eq!(action_for_key("x", false), None);
    }

    #[test]
    fn arrows_go_around() {
        assert_eq!(next_index(Some(4), true, 5), 0);
        assert_eq!(next_index(Some(0), false, 5), 4);
        assert_eq!(next_index(None, true, 5), 1);
    }

    #[test]
    fn the_confirm_argument() {
        assert_eq!(confirm_arg(&args(&["--confirm", "reboot"])), Some(Ok(Request::Reboot)));
        assert_eq!(confirm_arg(&args(&["--confirm", "poweroff"])), Some(Ok(Request::Shutdown)));
        assert_eq!(confirm_arg(&args(&["--confirm", "suspend"])), Some(Err("suspend".into())));
        assert_eq!(confirm_arg(&args(&["--confirm"])), Some(Err(String::new())));
        assert_eq!(confirm_arg(&args(&[])), None);
    }

    #[test]
    fn the_countdown_starts_at_60_and_ends_at_0() {
        assert_eq!(seconds_left(Duration::ZERO), 60);
        assert_eq!(seconds_left(Duration::from_millis(999)), 60);
        assert_eq!(seconds_left(Duration::from_millis(59_001)), 1);
        assert_eq!(seconds_left(Duration::from_secs(60)), 0);
        assert_eq!(seconds_left(Duration::from_secs(90)), 0);
        assert_eq!(countdown_text(Request::Reboot, 1).as_deref(), Some("The system will restart automatically in 1 second"));
        assert_eq!(countdown_text(Request::Shutdown, 42).as_deref(), Some("The system will power off automatically in 42 seconds"));
    }

    #[test]
    fn same_texts_and_runner_as_python() {
        let Some(path) = swaydesk_common::reference::repo_file(env!("CARGO_MANIFEST_DIR"), "home/.local/bin/session-menu") else { return };
        let python = std::fs::read_to_string(path).unwrap();
        for (action, text, _, key, _) in ACTIONS {
            assert!(python.contains(&format!("(\"{action}\", _(\"{text}\")")), "{action}");
            assert!(python.contains(&format!("\"{key}\", ")), "{key}");
        }
        assert!(python.contains(&format!("RUNNER = \"\"\"{RUNNER}\"\"\"")));
        for text in ["Restart now", "Shut down now", "Cancel", "Updates will be installed during the restart.",
                     "The computer will restart to install the updates and then power off.",
                     "Updates will be installed the next time the computer starts.",
                     "If you cancel, the updates stay downloaded; nothing is installed now.",
                     "click outside or Esc to cancel", "The system will restart automatically in %d seconds",
                     "The system will power off automatically in %d seconds"] {
            assert!(python.contains(&format!("\"{text}\"")), "{text}");
        }
        assert!(python.contains(&format!("CONFIRM_SECONDS = {CONFIRM_SECONDS}")));
        assert!(python.contains(&format!("CONFIRM_UNAVAILABLE = {CONFIRM_UNAVAILABLE}")));
    }
}
