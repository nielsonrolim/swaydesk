//! swaydesk-main-stack: mantém cada área visível como "principal e pilha". O que fazer se decide na
//! swaydesk-main-stack-logic; aqui só se fala com o Sway, pelo IPC dele.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::process::ExitCode;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde_json::Value;
use swaydesk_main_stack_logic::{armed, look_all, matters, moves_left, step_all, Areas};

/// Um movimento gera vários eventos: a árvore só se lê depois de um silêncio.
const QUIET: Duration = Duration::from_millis(30);
/// Com eventos que não param, a árvore se lê assim mesmo depois deste tempo.
const LONGEST: Duration = Duration::from_millis(300);
/// A releitura sem evento, só enquanto há o que arrastar (swaydesk_main_stack_logic::armed).
const REREAD: Duration = Duration::from_millis(500);

// Os tipos de mensagem do IPC do Sway (sway-ipc(7))
const RUN_COMMAND: u32 = 0;
const SUBSCRIBE: u32 = 2;
const GET_TREE: u32 = 4;
const MAGIC: &[u8] = b"i3-ipc";

fn message(messages: &mut Vec<u8>, kind: u32, payload: &str) {
    messages.extend(MAGIC);
    messages.extend((payload.len() as u32).to_ne_bytes());
    messages.extend(kind.to_ne_bytes());
    messages.extend(payload.as_bytes());
}

fn send(sway: &mut UnixStream, kind: u32, payload: &str) -> std::io::Result<()> {
    let mut one = Vec::new();
    message(&mut one, kind, payload);
    sway.write_all(&one)
}

fn receive(sway: &mut impl Read) -> std::io::Result<Vec<u8>> {
    let mut header = [0; 14];
    sway.read_exact(&mut header)?;
    if &header[..6] != MAGIC {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    let length = u32::from_ne_bytes(header[6..10].try_into().unwrap_or_default());
    let mut payload = vec![0; length as usize];
    sway.read_exact(&mut payload)?;
    Ok(payload)
}

fn connect() -> std::io::Result<UnixStream> {
    UnixStream::connect(std::env::var_os("SWAYSOCK").unwrap_or_default())
}

/// Uma pergunta ou um comando pela conexão aberta: nenhum processo por leitura.
fn ask(sway: &mut UnixStream, kind: u32, payload: &str) -> Option<Vec<u8>> {
    send(sway, kind, payload).ok()?;
    receive(sway).ok()
}

/// Espera os eventos assentarem, depois do primeiro.
fn settle(changes: &mpsc::Receiver<Vec<u8>>, left: &mut bool) {
    let start = Instant::now();
    while start.elapsed() < LONGEST {
        let Ok(next) = changes.recv_timeout(QUIET) else { break };
        *left |= moves_left(&next);
    }
}

/// A árvore. `None`: a conexão caiu; `Some(None)`: o que veio não se lê (fica para a próxima).
fn tree(sway: &mut UnixStream) -> Option<Option<Value>> {
    act(sway, &[])
}

/// Os comandos, e a árvore que eles deixaram: pedida na mesma escrita, para que quase nada entre no meio. `None` e
/// `Some(None)` como em `tree`.
fn act(sway: &mut UnixStream, commands: &[String]) -> Option<Option<Value>> {
    let mut messages = Vec::new();
    commands.iter().for_each(|command| message(&mut messages, RUN_COMMAND, command));
    message(&mut messages, GET_TREE, "");
    sway.write_all(&messages).ok()?;
    // Um comando que falha (uma janela que fechou no meio) se vê na árvore
    for _ in commands {
        receive(sway).ok()?;
    }
    Some(swaydesk_common::sway_json::read(&receive(sway).ok()?))
}

/// Devolve se é para reler a árvore mesmo sem evento; `None` se o Sway não responde.
fn arrange(sway: &mut UnixStream, changes: &mpsc::Receiver<Vec<u8>>, areas: &mut Areas, only: &[i64], mut left: bool) -> Option<bool> {
    let Some(mut read) = tree(sway)? else { return Some(false) };
    // Eventos chegados enquanto a árvore se lia (um `move left` logo antes da releitura): lê de novo, com eles
    if let Ok(first) = changes.try_recv() {
        left |= moves_left(&first);
        settle(changes, &mut left);
        let Some(again) = tree(sway)? else { return Some(false) };
        read = again;
    }
    let commands = step_all(areas, &read, only, left);
    if !commands.is_empty() {
        if let Some(after) = act(sway, &commands)? {
            for back in look_all(areas, &after) {
                ask(sway, RUN_COMMAND, &back)?;
            }
            read = after;
        }
    }
    Some(armed(&read, only, areas))
}

/// Arruma até o Sway sair. `sway` é a conexão dos comandos e `subscription` a dos eventos; `alive` diz se o Sway
/// ainda aceita conexões: aí uma conexão que caiu é falha, e o componente sai em vez de ficar parado.
fn run(mut sway: UnixStream, mut subscription: UnixStream, only: &[i64], alive: impl Fn() -> bool) -> Result<(), &'static str> {
    let subscribed = ask(&mut subscription, SUBSCRIBE, r#"["window","workspace","binding","output"]"#);
    if !subscribed.is_some_and(|reply| reply.starts_with(br#"{"success": true"#)) {
        return Err("Sway refused the event subscription");
    }
    let (changed, changes) = mpsc::channel();
    std::thread::spawn(move || {
        while let Ok(event) = receive(&mut subscription) {
            if matters(&event) && changed.send(event).is_err() {
                break;
            }
        }
    });
    let ended = |what| if alive() { Err(what) } else { Ok(()) };
    let mut areas = Areas::new();
    let mut left = false;
    loop {
        let Some(armed) = arrange(&mut sway, &changes, &mut areas, only, left) else {
            return ended("Sway stopped answering");
        };
        let next = if armed {
            changes.recv_timeout(REREAD)
        } else {
            changes.recv().map_err(mpsc::RecvTimeoutError::from)
        };
        left = false;
        match next {
            Ok(first) => {
                left = moves_left(&first);
                settle(&changes, &mut left);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return ended("the event subscription ended"),
        }
    }
}

/// O --help (swaydesk_common::early_args!)
const USAGE: &str = concat!(
    "usage: swaydesk-main-stack [-w NUMBER...]\n",
    "    Keeps the newest window in a main area on the left and the others stacked on the right.\n",
    "    -w NUMBER...  only in these workspaces (every workspace without it)",
);

/// `-w 1 3`, como no autotiling: só estas áreas; sem argumentos, todas.
fn only_workspaces(mut args: impl Iterator<Item = String>) -> Option<Vec<i64>> {
    match args.next().as_deref() {
        None => Some(Vec::new()),
        Some("-w") => {
            let numbers: Option<Vec<i64>> = args.map(|a| a.parse().ok()).collect();
            numbers.filter(|n| !n.is_empty())
        }
        Some(_) => None,
    }
}

fn main() -> ExitCode {
    swaydesk_common::early_args!(USAGE);
    if std::env::args().nth(1).as_deref() == Some("--check") {
        return ExitCode::SUCCESS;
    }
    let Some(only) = only_workspaces(std::env::args().skip(1)) else {
        eprintln!("usage: swaydesk-main-stack [-w NUMBER...]");
        return ExitCode::from(2);
    };
    let failed = |what: &str| {
        eprintln!("swaydesk-main-stack: {what}");
        ExitCode::FAILURE
    };
    let (Ok(sway), Ok(subscription)) = (connect(), connect()) else { return failed("Sway does not answer") };
    // Ao sair, o Sway derruba as conexões um instante antes de deixar de aceitar novas
    let alive = || {
        std::thread::sleep(Duration::from_secs(1));
        connect().is_ok()
    };
    match run(sway, subscription, &only, alive) {
        Ok(()) => ExitCode::SUCCESS,
        Err(what) => failed(what),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arguments_are_autotilings() {
        let parse = |args: &[&str]| only_workspaces(args.iter().map(|a| a.to_string()));
        assert_eq!(parse(&[]), Some(vec![]));
        assert_eq!(parse(&["-w", "1", "3"]), Some(vec![1, 3]));
        for wrong in [&["-w"] as &[&str], &["-w", "web"], &["1"], &["--help"]] {
            assert_eq!(parse(wrong), None, "{wrong:?}");
        }
    }

    fn moved_left() -> Vec<u8> {
        br#"{"change":"run","binding":{"command":"move left"}}"#.to_vec()
    }

    #[test]
    fn a_move_left_among_the_events_is_remembered() {
        let (changed, changes) = mpsc::channel();
        changed.send(moved_left()).unwrap();
        changed.send(Vec::new()).unwrap();
        drop(changed);
        let mut left = false;
        settle(&changes, &mut left);
        assert!(left);
    }

    #[test]
    fn events_that_never_stop_do_not_hold_the_arranging() {
        let (changed, changes) = mpsc::channel();
        std::thread::spawn(move || {
            let start = Instant::now();
            while start.elapsed() < Duration::from_secs(3) && changed.send(Vec::new()).is_ok() {
                std::thread::sleep(Duration::from_millis(5));
            }
        });
        let start = Instant::now();
        settle(&changes, &mut false);
        assert!(start.elapsed() < Duration::from_secs(1), "{:?}", start.elapsed());
    }

    /// Um Sway de mentira numa conexão: responde a `replies` pedidos e desliga.
    fn fake(replies: usize, reply: &'static str) -> (UnixStream, std::thread::JoinHandle<UnixStream>) {
        let (ours, mut sway) = UnixStream::pair().unwrap();
        let thread = std::thread::spawn(move || {
            for _ in 0..replies {
                receive(&mut sway).unwrap();
                send(&mut sway, 0, reply).unwrap();
            }
            sway
        });
        (ours, thread)
    }

    // Pedida só depois da resposta, a árvore deixaria tempo para uma tecla entre o lote e ela
    #[test]
    fn the_tree_is_asked_for_before_the_batch_is_answered() {
        let (mut ours, mut sway) = UnixStream::pair().unwrap();
        sway.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let thread = std::thread::spawn(move || {
            let mut asked = Vec::new();
            for _ in 0..3 {
                let mut header = [0; 14];
                sway.read_exact(&mut header).expect("falta um pedido");
                let mut payload = vec![0; u32::from_ne_bytes(header[6..10].try_into().unwrap()) as usize];
                sway.read_exact(&mut payload).unwrap();
                asked.push((u32::from_ne_bytes(header[10..].try_into().unwrap()), String::from_utf8(payload).unwrap()));
            }
            for reply in ["[]", "[]", r#"{"percent": NaN}"#] {
                send(&mut sway, 0, reply).unwrap();
            }
            asked
        });
        let read = act(&mut ours, &["one".into(), "two".into()]);
        assert_eq!(read, Some(Some(serde_json::json!({"percent": null}))));
        assert_eq!(thread.join().unwrap(), [(RUN_COMMAND, "one".into()), (RUN_COMMAND, "two".into()), (GET_TREE, String::new())]);
    }

    #[test]
    fn a_dead_command_connection_ends_the_component() {
        for (alive, wanted) in [(true, Err("Sway stopped answering")), (false, Ok(()))] {
            let (commands, sway) = fake(0, "");
            let (events, subscription) = fake(1, r#"{"success": true}"#);
            drop(sway.join().unwrap());
            assert_eq!(run(commands, events, &[], || alive), wanted);
            drop(subscription.join().unwrap());
        }
    }

    #[test]
    fn a_dead_subscription_ends_the_component() {
        for (alive, wanted) in [(true, Err("the event subscription ended")), (false, Ok(()))] {
            let (commands, sway) = fake(1, r#"{"nodes": []}"#);
            let (events, subscription) = fake(1, r#"{"success": true}"#);
            // Responde à inscrição e desliga, enquanto `run` corre
            let closing = std::thread::spawn(move || drop(subscription.join().unwrap()));
            assert_eq!(run(commands, events, &[], || alive), wanted);
            closing.join().unwrap();
            drop(sway.join().unwrap());
        }
    }

    // Um título em Latin-1 (janela X11) vai cru no JSON do Sway: não é motivo para sair
    #[test]
    fn a_title_that_is_not_utf8_is_read_anyway() {
        let (mut ours, mut sway) = UnixStream::pair().unwrap();
        let answering = std::thread::spawn(move || {
            for reply in [&b"{\"name\": \"caf\xe9\"}"[..], b"not json"] {
                receive(&mut sway).unwrap();
                let mut message = MAGIC.to_vec();
                message.extend((reply.len() as u32).to_ne_bytes());
                message.extend(GET_TREE.to_ne_bytes());
                message.extend(reply);
                sway.write_all(&message).unwrap();
            }
        });
        assert!(tree(&mut ours).unwrap().is_some());
        // O que nem assim se lê fica para a próxima, com a conexão de pé
        assert_eq!(tree(&mut ours), Some(None));
        answering.join().unwrap();
        assert_eq!(tree(&mut ours), None);
    }

    #[test]
    fn messages_are_framed_as_sway_ipc() {
        let (mut ours, mut sway) = UnixStream::pair().unwrap();
        send(&mut ours, GET_TREE, "ab").unwrap();
        assert_eq!(receive(&mut sway).unwrap(), b"ab");
        sway.write_all(b"not-an-ipc-header").unwrap();
        assert!(receive(&mut ours).is_err());
    }
}
