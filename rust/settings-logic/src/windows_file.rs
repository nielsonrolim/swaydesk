//! Gravar uma mudança no 40-sway-tweaks.conf, que a Central divide com o Sway Tweaks.
//!
//! Com a trava dos dois apps na mão, o arquivo é lido de novo, só as linhas do ajuste mudam, o Sway confere o texto
//! novo e ele troca de nome com o velho. Qualquer falha deixa o arquivo como estava.
use std::collections::HashMap;
use std::fs::File;
use std::io::{Error as IoError, ErrorKind, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use swaydesk_help_logic::parse::{commands, Command as Line, Env};

use crate::input::{gives_options, options_given, Device, InputConf, Locked, Setting, Unread};
use crate::windows::{edit, Key, Refused, FILE};

/// Quanto se espera pela trava: o outro app pode estar na conferência do Sway, que tem um limite menor.
pub const LOCK_WAIT: Duration = Duration::from_secs(5);
/// Quanto o Sway tem para conferir uma mudança, também quando ela pede duas conferências (`checks`).
pub const CHECK_LIMIT: Duration = Duration::from_secs(3);
const STEP: Duration = Duration::from_millis(20);

/// O arquivo e a trava dele.
#[derive(Clone, Debug)]
pub struct Place {
    pub file: PathBuf,
    /// Um arquivo à parte: o rename troca o próprio .conf.
    pub lock: PathBuf,
    pub wait: Duration,
}

impl Place {
    /// Os da sessão. `runtime` é o XDG_RUNTIME_DIR.
    pub fn of_session(runtime: &Path) -> Place {
        Place { file: swaydesk_common::sway_conf::config_d_file(FILE), lock: runtime.join("sway-tweaks.lock"), wait: LOCK_WAIT }
    }
}

#[derive(Debug)]
pub enum Error {
    Io(IoError),
    /// O outro app não soltou a trava a tempo.
    Busy,
    Refused(Refused),
    /// O Sway não aceitou o texto novo; as palavras são dele.
    Sway(String),
    /// Uma linha do config pode dar as opções do teclado, e não se consegue ler.
    Locked(Locked),
    /// As opções do teclado saíram do arquivo dividido, mas não do 80-input.conf, que ainda vence.
    OldLine(IoError),
}

impl From<IoError> for Error {
    fn from(error: IoError) -> Error {
        Error::Io(error)
    }
}

/// Muda um ajuste (None: tira as linhas dele). `check` recebe o arquivo novo, antes da troca.
pub fn change(place: &Place, key: Key, value: Option<&str>, check: impl Fn(&Path) -> Result<(), String>) -> Result<(), Error> {
    let _lock = lock(&place.lock, place.wait)?;
    change_locked(place, key, value, check)
}

fn change_locked(place: &Place, key: Key, value: Option<&str>, check: impl Fn(&Path) -> Result<(), String>) -> Result<(), Error> {
    let before = match std::fs::read_to_string(&place.file) {
        Ok(text) => Some(text),
        // Um link para um arquivo que não existe também cai aqui, e o canonicalize abaixo o recusa
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(error) => return Err(error.into()),
    };
    let text = edit(before.as_deref(), key, value).map_err(Error::Refused)?;
    let before = before.unwrap_or_default();
    if text == before {
        return Ok(());
    }
    replace(&place.file, &before, &text, check)
}

/// O config como o Sway o lê, para saber em qual dos dois arquivos as opções do teclado valem.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Order {
    pub commands: Vec<Line>,
    /// Onde o arquivo dividido e o 80-input.conf entram nos comandos. None: o config não o lê.
    pub places: [Option<usize>; 2],
    /// Os dois, com o caminho dos comandos (o canônico).
    pub files: [PathBuf; 2],
    /// As variáveis que valem no dividido.
    pub vars: HashMap<String, String>,
}

/// As posições em `Order`.
const SHARED: usize = 0;
const INPUT: usize = 1;

impl Order {
    /// O arquivo em que se grava a `list`: aquele com que o Sway terminaria com ela, lido o config inteiro. Primeiro o que
    /// tem a lista que vale agora; se ela está em outro lugar, ou em nenhum, o dividido, e depois o 80-input.conf. O outro
    /// arquivo fica como está. Err: com nenhum dos dois, e a linha que venceria.
    pub fn home(&self, list: &[String]) -> Result<usize, Option<Unread>> {
        let now = self.commands.iter().rev().find(|c| gives_options(c));
        let first = if now.is_some_and(|c| c.file == self.files[INPUT]) { INPUT } else { SHARED };
        let wins = |at: &usize| self.text(*at, list).is_some_and(|text| self.ends_with(*at, &text, list));
        [first, INPUT - first].into_iter().find(wins).ok_or_else(|| now.map(|c| Unread { file: c.file.clone(), number: c.number }))
    }

    /// A linha que venceria qualquer escolha, se há uma. A lista de prova não é a de linha nenhuma.
    pub fn beaten_by(&self) -> Option<Unread> {
        self.home(&["panel:choice".into()]).err().flatten()
    }

    /// O arquivo com a lista. None: ela não se grava nele.
    fn text(&self, at: usize, list: &[String]) -> Option<String> {
        let file = &self.files[at];
        // Um link para o /dev/null desliga o arquivo
        if std::fs::metadata(file).is_ok_and(|meta| !meta.is_file()) {
            return None;
        }
        let before = std::fs::read_to_string(file);
        if at == SHARED {
            return edit(before.ok().as_deref(), Key::XkbOptions, Some(&list.join(","))).ok();
        }
        let mut conf = InputConf::parse(&before.unwrap_or_default());
        conf.set(Device::Keyboard, Setting::Options(list.to_vec()));
        Some(conf.render())
    }

    /// Se a última linha do config a dar as opções, com `text` no arquivo, é a dele.
    fn ends_with(&self, at: usize, text: &str, list: &[String]) -> bool {
        let Some(place) = self.places[at] else { return false };
        let file = &self.files[at];
        let new = commands(&(variables(text, &self.vars) + text), file, &Env::default());
        let (before, after) = self.commands.split_at(place.min(self.commands.len()));
        let others = |part: &[Line]| part.iter().filter(|c| c.file != *file).cloned().collect::<Vec<_>>();
        let whole = [others(before), new, others(after)].concat();
        whole.iter().rev().find(|c| gives_options(c)).is_some_and(|c| c.file == *file && options_given(c).as_deref() == Some(list))
    }
}

/// As opções do teclado, como estão agora.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    /// A lista que vale, ou por que ela não pode mudar.
    pub list: Result<Vec<String>, Locked>,
    pub order: Order,
}

/// Muda as opções do teclado. `now` lê a lista com a trava na mão, e `choose` dá a lista inteira nova (None: nenhuma dos
/// apps, e vale o que o config diz antes). A lista muda no arquivo em que ela vale ([`Order::home`]): em outro, a da pessoa se
/// perderia, ou a escolha não valeria. `save` grava o 80-input.conf (`input`).
pub fn change_options(
    place: &Place,
    input: &Path,
    now: impl FnOnce() -> Options,
    choose: impl FnOnce(&[String]) -> Option<Vec<String>>,
    check: impl Fn(&Path) -> Result<(), String>,
    save: impl Fn(&str) -> std::io::Result<()>,
) -> Result<(), Error> {
    let _lock = lock(&place.lock, place.wait)?;
    let Options { list, order } = now();
    let new = choose(list.as_deref().unwrap_or_default());
    // Sem a lista de agora, a nova apagaria as opções da pessoa; tirar a dos apps não precisa dela
    let now = match (&new, list) {
        (Some(_), Err(locked)) | (None, Err(locked @ Locked::NotRead)) => return Err(Error::Locked(locked)),
        (_, list) => list.unwrap_or_default(),
    };
    let mut conf = match std::fs::read_to_string(input) {
        Ok(text) => InputConf::parse(&text),
        Err(error) if error.kind() == ErrorKind::NotFound => InputConf::default(),
        Err(error) => return Err(error.into()),
    };
    let Some(new) = new else {
        change_locked(place, Key::XkbOptions, None, check)?;
        let options = Setting::Options(Vec::new());
        if conf.list(Device::Keyboard).iter().any(|s| s.key() == options.key()) {
            conf.unset(Device::Keyboard, &options);
            save(&conf.render()).map_err(Error::OldLine)?;
        }
        return Ok(());
    };
    if Setting::Options(new.clone()).sway().is_err() {
        return Err(Error::Refused(Refused::Value));
    }
    match order.home(&new) {
        Ok(SHARED) => change_locked(place, Key::XkbOptions, Some(&new.join(",")), check),
        Ok(_) => {
            conf.set(Device::Keyboard, Setting::Options(new));
            Ok(save(&conf.render())?)
        }
        Err(line) => Err(Error::Locked(line.map_or(Locked::NotRead, |line| Locked::Later { line, list: now }))),
    }
}

/// Troca o texto `before` do arquivo por `text`, se o Sway não acha nele um erro novo.
fn replace(file: &Path, before: &str, text: &str, check: impl Fn(&Path) -> Result<(), String>) -> Result<(), Error> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
        // Como o 80-input.conf: nada gerado vai parar nos dotfiles da pessoa
        swaydesk_common::sway_conf::refuse_git_link(dir)?;
    }
    // Um link no próprio arquivo é uma escolha da pessoa e continua link: a troca é no arquivo para onde ele aponta
    let real = match std::fs::symlink_metadata(file) {
        Ok(meta) if meta.file_type().is_symlink() => std::fs::canonicalize(file)?,
        _ => file.to_path_buf(),
    };
    // Um link para o /dev/null, que desliga o arquivo: o novo iria para o /dev
    if std::fs::metadata(&real).is_ok_and(|meta| !meta.is_file()) {
        return Err(IoError::other(format!("{} is not a regular file: not replacing it", file.display())).into());
    }
    let name = real.file_name().unwrap_or_default().to_string_lossy();
    // O ponto na frente deixa o arquivo novo fora do `include config.d/*`
    let new = real.with_file_name(format!(".{name}.new"));
    let result = (|| {
        let refused = |text: &str| {
            std::fs::write(&new, text)?;
            Ok::<_, IoError>(check(&new).err())
        };
        // Um erro que o arquivo já tinha (uma linha de outra versão do Sway, ou do SwayFX) não impede a mudança
        if let Some(said) = refused(text)? {
            let old = refused(before)?.unwrap_or_default();
            // Sem a resposta sobre o texto antigo, não dá para saber de quem é o erro
            if said.contains(AT) && !old.is_empty() && !old.contains(AT) {
                return Err(Error::Sway(old));
            }
            if let Some(said) = new_errors(&said, &old) {
                return Err(Error::Sway(said));
            }
        }
        let mut out = File::create(&new)?;
        out.write_all(text.as_bytes())?;
        if let Ok(meta) = std::fs::metadata(&real) {
            // Trocado por outro, um arquivo só de leitura mudaria mesmo assim
            if meta.permissions().readonly() {
                return Err(IoError::from(ErrorKind::PermissionDenied).into());
            }
            out.set_permissions(meta.permissions())?;
        }
        out.sync_all()?;
        Ok(std::fs::rename(&new, &real)?)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&new);
    }
    result
}

const AT: &str = "Error on line ";

/// Os erros de linha de `said` que não estão em `old`, sem olhar o número da linha, que muda. None: nenhum. Uma falha sem
/// linha nenhuma volta inteira.
fn new_errors(said: &str, old: &str) -> Option<String> {
    let what = |line: &str| Some(line.split_once(AT)?.1.split_once(' ')?.1.to_string());
    let old: Vec<String> = old.lines().filter_map(what).collect();
    let lines: Vec<&str> = said.lines().filter(|line| what(line).is_some()).collect();
    if lines.is_empty() {
        return Some(said.into());
    }
    let new: Vec<&str> = lines.into_iter().filter(|line| what(line).is_some_and(|what| !old.contains(&what))).collect();
    (!new.is_empty()).then(|| new.join("\n"))
}

/// A trava dos dois arquivos, para quem grava o 80-input.conf por fora do [`change_options`].
pub fn hold(place: &Place) -> Result<File, Error> {
    lock(&place.lock, place.wait)
}

/// A trava, solta quando o File fecha.
fn lock(path: &Path, wait: Duration) -> Result<File, Error> {
    let file = File::options().create(true).truncate(false).write(true).open(path)?;
    let start = Instant::now();
    loop {
        // SAFETY: o flock recebe um descritor aberto, que vive enquanto o File viver
        if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
            return Ok(file);
        }
        let error = IoError::last_os_error();
        if !matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) {
            return Err(error.into());
        }
        if start.elapsed() >= wait {
            return Err(Error::Busy);
        }
        std::thread::sleep(STEP);
    }
}

/// O `check` de uma mudança: `run` recebe o arquivo e o tempo que resta do CHECK_LIMIT, para a trava nunca ficar presa
/// por mais do que o outro app espera.
pub fn checks(run: impl Fn(&Path, Duration) -> Result<(), String>) -> impl Fn(&Path) -> Result<(), String> {
    let left = std::cell::Cell::new(CHECK_LIMIT);
    move |file| {
        let start = Instant::now();
        let result = run(file, left.get());
        left.set(left.get().saturating_sub(start.elapsed()));
        result
    }
}

/// Confere um config com `sway -C`, fora da sessão: sem as variáveis dela, com o backend headless, e com um
/// XDG_RUNTIME_DIR próprio dentro de `runtime` (o Sway deixa nele o socket que cria, e a pasta sai no fim). `vars` são
/// as variáveis que o config define antes de ler este arquivo: sem elas, um `bindsym $mod+x` da pessoa seria um erro.
pub fn sway_check(sway: &Path, runtime: &Path, limit: Duration, config: &Path, vars: &HashMap<String, String>) -> Result<(), String> {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    let own = runtime.join(format!(".swaydesk-settings-check-{}-{count}", std::process::id()));
    let result = match std::fs::read_to_string(config).map(|text| (variables(&text, vars), text)) {
        Ok((set, text)) if !set.is_empty() => {
            // Na mesma pasta, por causa dos `include` relativos, e com o ponto que o deixa fora do config.d/*
            let whole = PathBuf::from(format!("{}.check", config.display()));
            let result = std::fs::write(&whole, set.clone() + &text)
                .map_err(|error| error.to_string())
                .and_then(|()| run_check(sway, &own, limit, &whole));
            let _ = std::fs::remove_file(&whole);
            let name = (whole.display().to_string(), config.display().to_string());
            result.map_err(|said| said.lines().map(|l| shifted(&l.replace(&name.0, &name.1), set.lines().count())).collect::<Vec<_>>().join("\n"))
        }
        _ => run_check(sway, &own, limit, config),
    };
    let _ = std::fs::remove_dir_all(&own);
    result
}

/// As linhas `set` das variáveis que o texto usa. Os valores trazem as aspas deles.
fn variables(text: &str, vars: &HashMap<String, String>) -> String {
    // Um valor que termina em `{` abriria um bloco, e sem valor nenhum o Sway não define a variável
    let used = vars.iter().filter(|(name, value)| text.contains(name.as_str()) && !value.is_empty() && !value.ends_with('{'));
    let mut lines: Vec<String> =
        used.map(|(name, value)| format!("set {name} {value}\n")).collect();
    lines.sort();
    lines.concat()
}

/// A linha do log com o número que ela tem no arquivo da pessoa, sem as `added` da frente.
fn shifted(line: &str, added: usize) -> String {
    let number = |rest: &str| rest.split(' ').next()?.parse::<usize>().ok()?.checked_sub(added);
    match line.split_once(AT).and_then(|(head, rest)| Some((head, number(rest)?, rest.split_once(' ')?.1))) {
        Some((head, number, tail)) => format!("{head}{AT}{number} {tail}"),
        None => line.to_string(),
    }
}

fn run_check(sway: &Path, own: &Path, limit: Duration, config: &Path) -> Result<(), String> {
    let text = |error: IoError| format!("sway: {error}");
    let _ = std::fs::remove_dir_all(own);
    std::fs::DirBuilder::new().mode(0o700).create(own).map_err(text)?;
    // Num arquivo, e não num pipe, que cheio travaria o Sway
    let errors = own.join("errors");
    let mut child = Command::new(sway)
        .env("XDG_RUNTIME_DIR", own)
        .env("WLR_BACKENDS", "headless")
        .env("WLR_RENDERER", "pixman")
        .env("WLR_LIBINPUT_NO_DEVICES", "1")
        .env_remove("SWAYSOCK")
        .env_remove("I3SOCK")
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("DISPLAY")
        .args(["-C", "-c"])
        .arg(config)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(File::create(&errors).map_err(text)?)
        .spawn()
        .map_err(text)?;
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if start.elapsed() < limit => std::thread::sleep(STEP),
            other => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(other.err().map_or_else(|| "sway: the check took too long".into(), text));
            }
        }
    };
    if status.success() {
        return Ok(());
    }
    let said = std::fs::read(&errors).unwrap_or_default();
    Err(String::from_utf8_lossy(&said).trim().lines().map(message).collect::<Vec<_>>().join("\n"))
}

/// Uma linha do log do Sway (`00:00:00.004 [ERROR] [sway/config.c:830] texto`) sem a hora, o nível e o lugar no código.
fn message(line: &str) -> &str {
    let rest = line.split_once(" [").filter(|(time, _)| time.chars().all(|c| c.is_ascii_digit() || matches!(c, ':' | '.')));
    let text = rest.and_then(|(_, rest)| rest.split_once("] [")).and_then(|(_, rest)| rest.split_once("] "));
    text.map_or(line, |(_, text)| text)
}
