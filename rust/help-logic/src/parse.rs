//! O parser: os `bindsym`, `bindcode` e `bindgesture` do config, com as seções e as descrições dos
//! comentários `###` e `##`, seguindo os `include` e as variáveis do `set` como o Sway.
//!
//! O config e os comentários são entrada não confiável (o config.d é do usuário, e o /etc/sway/config.d de
//! qualquer pacote): a leitura tem limite de profundidade, de arquivos e de tamanho, e o texto só vai para
//! rótulos sem markup.
//!
//! Quem usa, e o que precisa daqui. Um uso que precisa ter certeza lê também os `doubts` do [`commands_around`]:
//! - a Ajuda (`parse`): os atalhos, com as seções e as descrições; o que não se lê só falta na lista;
//! - o tema (`commands_around`): as cores lidas depois das dele, e se algo não lido pode ter outras, para recarregar o
//!   Sway em vez de pintar por cima;
//! - as áreas de trabalho (`commands`): se a pessoa prende áreas a telas; o que não se lê conta como não;
//! - as Configurações (`commands_around`): a posição do 40-sway-tweaks.conf e do 80-input.conf, os valores que valem, o
//!   arquivo e a linha de cada um, e se algo não lido pode dar as opções do teclado, para não as apagar.
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use crate::glob;

/// Até onde os `include` descem (o config principal é o nível 0).
pub const MAX_DEPTH: usize = 8;
/// Quantos arquivos são lidos no total, contando o principal.
pub const MAX_FILES: usize = 256;
/// O maior arquivo lido; um maior fica de fora.
pub const MAX_BYTES: u64 = 1 << 20;
/// O maior valor de um `set`: cada `set` troca as variáveis na hora, e `set $b $a$a` dobra a cada linha.
pub const MAX_VALUE: usize = 64 << 10;
/// A maior linha depois de trocar as variáveis; uma maior fica de fora.
pub const MAX_LINE: usize = 1 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Sym,
    Code,
    Gesture,
}

/// Uma linha bind*: as teclas e o comando já com as variáveis do `set` trocadas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bind {
    pub kind: Kind,
    /// Como no config: "Mod4+Shift+e", "Mod4+49" ou "swipe:4:left".
    pub keys: String,
    pub command: String,
    /// --locked: vale também com a tela bloqueada.
    pub locked: bool,
    /// --release: dispara ao soltar. Conta na identidade: o Sway guarda os dois separados.
    pub release: bool,
}

/// Uma linha da lista: uma descrição e os binds que ela descreve (Super+1…9 numa só).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub section: Option<String>,
    /// O `mode "nome" { }` em que o bind está; None no modo padrão.
    pub mode: Option<String>,
    pub description: Option<String>,
    pub binds: Vec<Bind>,
}

/// O ambiente dos `include`: a HOME do ~ e as variáveis do $VAR.
#[derive(Clone, Debug, Default)]
pub struct Env {
    pub home: PathBuf,
    pub vars: HashMap<String, String>,
}

impl Env {
    pub fn from_process() -> Self {
        Env { home: swaydesk_common::config::home(), vars: std::env::vars().collect() }
    }

    pub fn var(&self, name: &str) -> Option<String> {
        self.vars.get(name).filter(|v| !v.is_empty()).cloned()
    }
}

/// Os atalhos do texto do config principal. `main` é o caminho dele: a pasta dos `include` relativos, e
/// não é lido de novo se algum `include` chegar a ele.
pub fn parse(text: &str, main: &Path, env: &Env) -> Vec<Entry> {
    let mut parser = read(text, main, env, &[]);
    drop_overridden(&mut parser.entries);
    join_same_description(&mut parser.entries);
    parser.entries
}

/// Uma linha de comando fora de blocos (ou de um bloco `input`, com o critério dele na frente), na ordem em que o Sway a lê: o arquivo (o caminho canônico), o número da linha
/// nele (a partir de 1; o da primeira, quando uma barra invertida junta várias) e a linha com as variáveis do `set`
/// trocadas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    pub file: PathBuf,
    pub number: usize,
    pub line: String,
    /// As palavras como o Sway as recebe, sem as aspas. Vazia numa linha com uma barra invertida, que aqui não se lê.
    pub words: Vec<String>,
}

/// Uma linha que não se leu, ou que o Sway lê de outro jeito: quem precisa ter certeza não a ignora.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Doubt {
    /// Quantos comandos vêm antes dela.
    pub at: usize,
    pub file: PathBuf,
    /// 0: o arquivo inteiro.
    pub number: usize,
    pub line: String,
    /// Pode haver qualquer coisa ali: um arquivo que não se leu, por exemplo. Senão, só o que a linha diz.
    pub anything: bool,
}

/// Os comandos do config e dos `include`, seguidos como em `parse`. O que não se leu falta aqui sem aviso, também um
/// `include` que não se segue: quem precisa ter certeza usa o [`commands_around`], com os `doubts`.
pub fn commands(text: &str, main: &Path, env: &Env) -> Vec<Command> {
    read(text, main, env, &[]).commands
}

/// O [`commands`], e a posição entre eles em que cada um dos `files` é lido: o que vem antes perde para ele, e o que vem
/// depois vence. Serve também para um arquivo que ainda não existe, se um `include` o acharia.
pub fn commands_around(text: &str, main: &Path, env: &Env, files: &[&Path]) -> Around {
    let parser = read(text, main, env, files);
    Around { commands: parser.commands, doubts: parser.doubts, places: parser.places, vars: parser.vars_at_place }
}

/// O que o [`commands_around`] acha.
#[derive(Clone, Debug, Default)]
pub struct Around {
    pub commands: Vec<Command>,
    pub doubts: Vec<Doubt>,
    /// Um por arquivo pedido. None: o config não o lê.
    pub places: Vec<Option<usize>>,
    /// As variáveis do `set` (com o `$`) quando o primeiro arquivo é lido, com as aspas que o Sway guarda nos valores.
    pub vars: HashMap<String, String>,
}

fn read<'a>(text: &str, main: &Path, env: &'a Env, wanted: &'a [&'a Path]) -> Parser<'a> {
    let file = main.canonicalize().unwrap_or_else(|_| main.to_path_buf());
    let mut parser = Parser {
        env,
        vars: HashMap::new(),
        raw_vars: HashMap::new(),
        visited: HashSet::from([file.clone()]),
        files: 1,
        entries: Vec::new(),
        file,
        number: 0,
        commands: Vec::new(),
        doubts: Vec::new(),
        wanted,
        places: vec![None; wanted.len()],
        vars_at_place: HashMap::new(),
    };
    let base = main.parent().unwrap_or(Path::new("/")).to_path_buf();
    parser.text(text, &base, 0);
    parser
}

/// O arquivo como texto, se for um arquivo comum de até MAX_BYTES (UTF-8 inválido vira U+FFFD). Um link para o
/// /dev/null, o jeito de desligar um arquivo do config.d, é um texto vazio, como para o Sway.
pub fn read_limited(path: &Path) -> Option<String> {
    if path.canonicalize().is_ok_and(|real| real == Path::new("/dev/null")) {
        return Some(String::new());
    }
    // O stat antes do open: abrir um FIFO (um pipe com nome no config.d) travaria até alguém escrever nele.
    // O O_NONBLOCK cobre a troca do arquivo entre o stat e o open
    if !fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let file = fs::OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK).open(path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() > MAX_BYTES {
        return None;
    }
    let mut bytes = Vec::new();
    // O take segura um arquivo que cresceu depois do metadata
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > MAX_BYTES {
        return None;
    }
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

enum Block {
    Mode(String),
    /// `bindsym --locked { ... }`: cada linha de dentro é "teclas comando".
    Bind(Kind, Vec<String>),
    /// `input <critério> { ... }`: o Sway lê cada linha de dentro como `input <critério> linha`. O começo com as
    /// variáveis trocadas, e como está no arquivo.
    Input(String, String),
    Other,
}

struct Parser<'a> {
    env: &'a Env,
    vars: HashMap<String, String>,
    /// As mesmas, com as aspas dos valores.
    raw_vars: HashMap<String, String>,
    visited: HashSet<PathBuf>,
    files: usize,
    entries: Vec<Entry>,
    /// O arquivo que está sendo lido.
    file: PathBuf,
    /// O número da linha que está sendo lida.
    number: usize,
    commands: Vec<Command>,
    doubts: Vec<Doubt>,
    /// Os arquivos de que se quer a posição, e a posição de cada um.
    wanted: &'a [&'a Path],
    places: Vec<Option<usize>>,
    /// As variáveis quando o primeiro arquivo procurado é lido.
    vars_at_place: HashMap<String, String>,
}

/// O estado de um arquivo: cada `include` começa sem seção e sem descrição pendente.
struct FileState {
    section: Option<String>,
    pending: Option<String>,
    /// A última linha útil foi um bind com descrição: o próximo bind entra na mesma linha da lista.
    open: Option<usize>,
    blocks: Vec<Block>,
}

impl Parser<'_> {
    fn text(&mut self, text: &str, base: &Path, depth: usize) {
        let mut st = FileState { section: None, pending: None, open: None, blocks: Vec::new() };
        let lines = logical_lines(text);
        let mut next = 0;
        while let Some((number, line)) = lines.get(next) {
            next += 1;
            self.number = *number;
            let trimmed = line.trim();
            if trimmed.is_empty() {
                st.pending = None;
                st.open = None;
                continue;
            }
            if let Some(rest) = trimmed.strip_prefix("###") {
                let title = rest.trim_start_matches('#').trim();
                st.section = (!title.is_empty()).then(|| title.to_string());
                st.pending = None;
                st.open = None;
                continue;
            }
            if let Some(rest) = trimmed.strip_prefix("##") {
                let text = rest.trim();
                st.pending = (!text.is_empty()).then(|| text.to_string());
                st.open = None;
                continue;
            }
            if trimmed.starts_with('#') {
                continue; // um comentário comum no meio não corta a descrição
            }
            // A chave sozinha na próxima linha com algo é desta, como no detect_brace do Sway
            let mut whole = trimmed.to_string();
            if !trimmed.ends_with(['{', '}']) {
                let brace = next + lines[next..].iter().take_while(|(_, line)| line.trim().is_empty()).count();
                if lines.get(brace).is_some_and(|(_, line)| line.trim() == "{") {
                    next = brace + 1;
                    whole.push_str(" {");
                }
            }
            let words = split(&whole);
            if words.last().is_some_and(|word| word == "}") {
                // O Sway fecha o bloco e ignora o resto da linha
                if words.len() > 1 {
                    self.doubt(&whole, false);
                }
                st.blocks.pop();
                st.pending = None;
                st.open = None;
                continue;
            }
            let opens = words.last().is_some_and(|word| word == "{") && (words.len() > 1 || !st.blocks.is_empty());
            self.directive(&whole, opens, base, depth, &mut st);
        }
    }

    fn doubt(&mut self, line: &str, anything: bool) {
        self.doubts.push(Doubt { at: self.commands.len(), file: self.file.clone(), number: self.number, line: line.into(), anything });
    }

    /// As palavras da linha, com as variáveis e as aspas dos valores delas.
    fn words(&self, raw: &str) -> Vec<String> {
        substitute(&self.raw_vars, raw).and_then(|line| words(&line)).unwrap_or_default()
    }

    fn command(&mut self, line: String, raw: &str) {
        let words = self.words(raw);
        self.commands.push(Command { file: self.file.clone(), number: self.number, line, words });
    }

    /// `opens`: a linha abre um bloco, com a chave numa palavra só dela.
    fn directive(&mut self, raw: &str, opens: bool, base: &Path, depth: usize, st: &mut FileState) {
        let line = raw;
        if let Some(Block::Bind(kind, flags)) = st.blocks.last() {
            let (kind, flags) = (*kind, flags.clone());
            if opens {
                st.blocks.push(Block::Other);
                return;
            }
            let Some(line) = self.substitute(line) else { return };
            let toks = tokens(&line);
            if let Some((keys, end)) = toks.first() {
                let command = line[*end..].trim();
                self.add_bind(st, kind, &flags, keys, command);
            }
            return;
        }
        if let ([Block::Input(head, raw_head)], false) = (st.blocks.as_slice(), opens) {
            match self.substitute(line) {
                Some(line) => self.command(format!("{head} {line}"), &format!("{raw_head} {raw}")),
                None => self.doubt(raw, true),
            }
            return;
        }
        let first = line.split_whitespace().next().unwrap_or("");
        // O Sway não diferencia maiúsculas no nome do comando
        if first.eq_ignore_ascii_case("set") {
            let toks = tokens(line);
            // O nome entre aspas não é um nome. Dentro de um `mode` o Sway troca antes o nome que já existe, e fora dele
            // nenhum bloco aceita o set
            let named = line[first.len()..].trim_start().starts_with('$');
            let allowed = |name: &str| match st.blocks.last() {
                None => true,
                Some(Block::Mode(_)) => self.substitute(name).is_some_and(|same| same == name),
                Some(_) => false,
            };
            if let Some((name, end)) = toks.get(1).filter(|(name, _)| named && allowed(name)) {
                // Sem um valor, o Sway recusa a linha
                if name.len() > 1 && !line[*end..].trim().is_empty() {
                    if let Some(value) = self.substitute(line[*end..].trim()).filter(|v| v.len() <= MAX_VALUE) {
                        self.vars.insert(name.clone(), unquote(&value));
                    }
                    if let Some(value) = substitute(&self.raw_vars, line[*end..].trim()).filter(|v| v.len() <= MAX_VALUE) {
                        self.raw_vars.insert(name.clone(), value);
                    }
                }
            }
            st.pending = None;
            st.open = None;
            return;
        }
        let Some(line) = self.substitute(line) else {
            self.doubt(raw, true);
            st.pending = None;
            st.open = None;
            return;
        };
        let toks = tokens(&line);
        let Some((first, first_end)) = toks.first() else { return };
        if opens {
            let head: Vec<&String> = toks.iter().map(|(t, _)| t).take_while(|t| t.as_str() != "{").collect();
            let block = match bind_kind(first) {
                Some(kind) => Block::Bind(
                    kind,
                    head.iter().skip(1).filter(|t| t.starts_with("--")).map(|t| t.to_string()).collect(),
                ),
                None if first.eq_ignore_ascii_case("mode") => match head.iter().skip(1).filter(|t| !t.starts_with("--")).last() {
                    Some(name) => Block::Mode(name.to_string()),
                    None => Block::Other,
                },
                None if first.eq_ignore_ascii_case("input") => match st.blocks.is_empty() {
                    true => Block::Input(line.trim_end_matches('{').trim().into(), raw.trim_end_matches('{').trim().into()),
                    false => Block::Other,
                },
                None => Block::Other,
            };
            if !matches!(block, Block::Bind(..)) {
                st.pending = None;
            }
            st.open = None;
            st.blocks.push(block);
            return;
        }
        if first.eq_ignore_ascii_case("include") {
            st.pending = None;
            st.open = None;
            // Só vale fora de blocos
            if !st.blocks.is_empty() {
                self.doubt(&line, false);
                return;
            }
            let words = self.words(raw);
            // Vários caminhos sem aspas: só o Sway 1.12 os aceita
            let plain = words.len() == 2 && words[1].split_whitespace().all(|path| self.is_plain(path));
            if !plain {
                self.doubt(&line, true);
            }
            let paths: Vec<String> = match plain {
                // Vários numa palavra só, que o wordexp separa
                true => words[1].split_whitespace().map(str::to_string).collect(),
                false => vec![line[*first_end..].trim().to_string()],
            };
            let number = self.number;
            let found: Vec<PathBuf> = paths.iter().flat_map(|path| self.expand(path, base)).collect();
            for path in found {
                let whole = depth < MAX_DEPTH && self.include(&path, depth + 1);
                self.number = number;
                if !whole {
                    self.doubt(&line, true);
                }
            }
            return;
        }
        if let Some(kind) = bind_kind(first) {
            let mut flags = Vec::new();
            let mut rest = toks.iter().skip(1);
            for (tok, end) in rest.by_ref() {
                if tok.starts_with("--") {
                    flags.push(tok.clone());
                    continue;
                }
                let command = line[*end..].trim();
                self.add_bind(st, kind, &flags, tok, command);
                return;
            }
            return;
        }
        if let Some(kind) = first.strip_prefix("un").and_then(bind_kind) {
            if let Some((keys, _)) = toks.iter().skip(1).find(|(t, _)| !t.starts_with("--")) {
                let release = toks.iter().any(|(t, _)| t == "--release");
                let mode = current_mode(&st.blocks);
                let id = identity(mode.as_deref(), kind, release, keys);
                for entry in &mut self.entries {
                    let entry_mode = entry.mode.clone();
                    entry.binds.retain(|b| identity(entry_mode.as_deref(), b.kind, b.release, &b.keys) != id);
                }
            }
        }
        if st.blocks.is_empty() {
            self.command(line, raw);
        } else {
            self.doubt(&line, false);
        }
        st.pending = None;
        st.open = None;
    }

    fn add_bind(&mut self, st: &mut FileState, kind: Kind, flags: &[String], keys: &str, command: &str) {
        if command.is_empty() {
            return;
        }
        // O clique com o Super que só avisa o sway-super e volta para o Sway (keys/base.conf) não é um atalho
        if command.starts_with("seat - cursor press ") && command.ends_with("/sway-super used") {
            st.pending = None;
            st.open = None;
            return;
        }
        let bind = Bind {
            kind,
            keys: keys.to_string(),
            command: command.to_string(),
            locked: flags.iter().any(|f| f == "--locked"),
            release: flags.iter().any(|f| f == "--release"),
        };
        if let Some(index) = st.open {
            self.entries[index].binds.push(bind);
            return;
        }
        self.entries.push(Entry {
            section: st.section.clone(),
            mode: current_mode(&st.blocks),
            description: st.pending.clone(),
            binds: vec![bind],
        });
        if st.pending.is_some() {
            st.open = Some(self.entries.len() - 1);
        }
    }

    /// Lê o arquivo; false se passa do limite de arquivos. Um que não se consegue ler fica nas dúvidas, com o nome dele.
    fn include(&mut self, path: &Path, depth: usize) -> bool {
        for (index, wanted) in self.wanted.iter().enumerate() {
            if self.places[index].is_none() && same_place(wanted, path) {
                self.places[index] = Some(self.commands.len());
                if index == 0 {
                    self.vars_at_place = self.raw_vars.clone();
                }
            }
        }
        let Ok(canonical) = path.canonicalize() else { return true };
        if canonical.is_dir() || self.visited.contains(&canonical) {
            return true; // já lido: o Sway também não inclui duas vezes
        }
        if self.files >= MAX_FILES {
            return false;
        }
        self.visited.insert(canonical.clone());
        let Some(text) = read_limited(&canonical) else {
            self.doubts.push(Doubt { at: self.commands.len(), file: canonical, number: 0, line: String::new(), anything: true });
            return true;
        };
        self.files += 1;
        // Os caminhos relativos partem da pasta do arquivo de verdade, e não da do link
        let base = canonical.parent().unwrap_or(Path::new("/")).to_path_buf();
        let outer = std::mem::replace(&mut self.file, canonical);
        self.text(&text, &base, depth);
        self.file = outer;
        true
    }

    /// Se o caminho de um `include` é de uma forma que o [`Parser::expand`] abre como o wordexp: letras, números, os
    /// sinais do glob, o ~ no começo e o `$NOME` e o `${NOME:-reserva}`, também no que as variáveis trazem.
    fn is_plain(&self, path: &str) -> bool {
        let signs = |text: &str| text.chars().all(|c| c.is_alphanumeric() || "/._-*?[]!^:@+,%=".contains(c)) && !text.contains("[[") && !text.contains("[:");
        let rest = path.strip_prefix('~').filter(|rest| rest.is_empty() || rest.starts_with('/')).unwrap_or(path);
        let names = rest.split('$').skip(1).all(|name| name.starts_with(|c: char| c == '{' || c == '_' || c.is_ascii_alphabetic()));
        names && braces_are_known(rest) && signs(&env_substitute(rest, self.env))
    }

    /// O caminho do `include` como o wordexp do Sway: ~, $VAR do ambiente, relativo à pasta do arquivo que
    /// inclui, e o glob, em ordem alfabética.
    fn expand(&self, raw: &str, base: &Path) -> Vec<PathBuf> {
        let raw = unquote(raw);
        let mut text = if raw == "~" {
            self.env.home.to_string_lossy().into_owned()
        } else if let Some(rest) = raw.strip_prefix("~/") {
            format!("{}/{rest}", self.env.home.to_string_lossy())
        } else {
            raw
        };
        text = env_substitute(&text, self.env);
        if text.is_empty() {
            return Vec::new();
        }
        let path = Path::new(&text);
        let path = if path.is_absolute() { path.to_path_buf() } else { base.join(path) };
        let mut found = glob::expand(&path);
        // Um arquivo procurado que ainda não existe entra onde o glob o poria
        for wanted in self.wanted.iter().filter(|w| !w.exists() && would_match(&path, w)) {
            let at = found.iter().position(|p| p.file_name() > wanted.file_name()).unwrap_or(found.len());
            found.insert(at, wanted.to_path_buf());
        }
        found
    }

    fn substitute(&self, line: &str) -> Option<String> {
        substitute(&self.vars, line)
    }
}

/// As variáveis do `set`, a mais longa primeiro, como o Sway: $mod2 não vira o valor de $mod seguido de 2.
/// None se a linha passar de MAX_LINE (muitas variáveis grandes numa linha só).
fn substitute(vars: &HashMap<String, String>, line: &str) -> Option<String> {
    if vars.is_empty() || !line.contains('$') {
        return Some(line.to_string());
    }
    let mut names: Vec<&String> = vars.keys().collect();
    names.sort_by_key(|n| std::cmp::Reverse(n.len()));
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(pos) = rest.find('$') {
        out.push_str(&rest[..pos]);
        let tail = &rest[pos..];
        match names.iter().find(|n| tail.starts_with(n.as_str())) {
            Some(name) => {
                if out.len() + vars[*name].len() > MAX_LINE {
                    return None;
                }
                out.push_str(&vars[*name]);
                rest = &tail[name.len()..];
            }
            None => {
                out.push('$');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    Some(out)
}

/// Se um `include` deste padrão acharia o arquivo, que ainda não existe: a mesma pasta e um nome que casa.
fn would_match(pattern: &Path, file: &Path) -> bool {
    let (Some(name), Some(wanted)) = (pattern.file_name(), file.file_name()) else { return false };
    let (Some(folders), Some(folder)) = (pattern.parent(), file.parent().map(real)) else { return false };
    // A pasta também pode não existir: aí nenhum glob a acha, e vale o nome dela como está
    glob::matches(&name.to_string_lossy(), &wanted.to_string_lossy())
        && (real(folders) == folder || glob::expand(folders).iter().any(|p| real(p) == folder))
}

/// O caminho canônico, também de um que ainda não existe: o da pasta mais próxima que existe, e o resto como está.
pub fn real(path: &Path) -> PathBuf {
    let above = || Some(real(path.parent().filter(|p| !p.as_os_str().is_empty())?).join(path.file_name()?));
    path.canonicalize().ok().or_else(above).unwrap_or_else(|| path.to_path_buf())
}

fn same_place(a: &Path, b: &Path) -> bool {
    a == b || a.canonicalize().is_ok_and(|a| b.canonicalize().is_ok_and(|b| a == b))
}

fn bind_kind(word: &str) -> Option<Kind> {
    match word {
        "bindsym" => Some(Kind::Sym),
        "bindcode" => Some(Kind::Code),
        "bindgesture" => Some(Kind::Gesture),
        _ => None,
    }
}

fn current_mode(blocks: &[Block]) -> Option<String> {
    blocks.iter().rev().find_map(|b| match b {
        Block::Mode(name) => Some(name.clone()),
        _ => None,
    })
}

/// As linhas, com o número da primeira de cada uma: a barra invertida do fim junta a seguinte, como o Sway.
fn logical_lines(text: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut start = None;
    for (index, line) in text.lines().enumerate() {
        let first = *start.get_or_insert(index + 1);
        // Um comentário não continua na linha seguinte (o Sway só olha o # na primeira coluna)
        let comment = first == index + 1 && line.starts_with('#');
        match line.strip_suffix('\\').filter(|_| !comment) {
            Some(head) => current.push_str(head),
            None => {
                current.push_str(line);
                out.push((first, std::mem::take(&mut current)));
                start = None;
            }
        }
    }
    if let Some(first) = start.filter(|_| !current.is_empty()) {
        out.push((first, current));
    }
    out
}

/// As palavras de uma linha como o Sway as separa (split_args), com as aspas: o espaço entre aspas ou colchetes não separa.
fn split(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut word = String::new();
    let (mut string, mut char_, mut brackets, mut escaped) = (false, false, false, false);
    for c in line.chars() {
        match c {
            '"' if !char_ && !escaped => string = !string,
            '\'' if !string && !escaped => char_ = !char_,
            '[' if !string && !char_ && !escaped => brackets = true,
            ']' if !string && !char_ && !escaped => brackets = false,
            ' ' | '\t' | '\n' | '\r' | '\x0b' | '\x0c' if !string && !char_ && !brackets && !escaped => {
                out.extend(Some(std::mem::take(&mut word)).filter(|word| !word.is_empty()));
                continue;
            }
            _ => {}
        }
        escaped = c == '\\' && !escaped;
        word.push(c);
    }
    out.extend(Some(word).filter(|word| !word.is_empty()));
    out
}

/// As palavras de um comando como o Sway as entrega a ele: sem as aspas nas que começam por uma, menos na primeira. None
/// com uma barra invertida, que o Sway troca por outro caractere conforme o comando.
pub fn words(line: &str) -> Option<Vec<String>> {
    if line.contains('\\') {
        return None;
    }
    let mut words = split(line);
    for word in words.iter_mut().skip(1).filter(|word| word.starts_with(['"', '\''])) {
        let mut open = None;
        word.retain(|c| match (c, open) {
            ('"' | '\'', None) => {
                open = Some(c);
                false
            }
            (c, Some(quote)) if c == quote => {
                open = None;
                false
            }
            _ => true,
        });
    }
    Some(words)
}

/// As palavras da linha, sem as aspas, cada uma com o fim dela na linha (o comando é o resto depois das teclas).
fn tokens(line: &str) -> Vec<(String, usize)> {
    let mut out = Vec::new();
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let start = i;
        if bytes[i] == b'"' || bytes[i] == b'\'' {
            let quote = bytes[i];
            i += 1;
            while i < bytes.len() && bytes[i] != quote {
                i += 1;
            }
            let inner = &line[start + 1..i.min(bytes.len())];
            i = (i + 1).min(bytes.len());
            out.push((inner.to_string(), i));
        } else {
            while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            out.push((line[start..i].to_string(), i));
        }
    }
    out
}

fn unquote(text: &str) -> String {
    let t = text.trim();
    for q in ['"', '\''] {
        if t.len() >= 2 && t.starts_with(q) && t.ends_with(q) {
            return t[1..t.len() - 1].to_string();
        }
    }
    t.to_string()
}

/// O nome e o valor de reserva de dentro de um `${NOME}` ou `${NOME:-reserva}`. None numa reserva com aspas, barra
/// invertida ou um ~ fora do começo, que só o wordexp lê direito.
fn brace(inner: &str) -> Option<(&str, &str)> {
    let (name, other) = inner.split_once(":-").unwrap_or((inner, ""));
    let plain = !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    let rest = other.strip_prefix('~').filter(|rest| rest.is_empty() || rest.starts_with('/')).unwrap_or(other);
    (plain && !rest.contains(['~', '"', '\'', '\\', '{'])).then_some((name, other))
}

/// Se todo `${` da linha é de uma forma que o [`env_substitute`] abre.
fn braces_are_known(line: &str) -> bool {
    line.split("${").skip(1).all(|rest| rest.split_once('}').is_some_and(|(inner, _)| brace(inner).is_some()))
}

/// $NOME, ${NOME} e ${NOME:-reserva} do ambiente; sem a variável, a reserva ou vazio, como o wordexp.
fn env_substitute(text: &str, env: &Env) -> String {
    let mut out = String::new();
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if c != '$' {
            out.push(c);
            continue;
        }
        let rest = &text[i + 1..];
        let (name, other, used) = if let Some(inner) = rest.strip_prefix('{') {
            match inner.find('}') {
                Some(end) => {
                    let (name, other) = brace(&inner[..end]).unwrap_or((&inner[..end], ""));
                    (name, other, inner[..end].chars().count() + 2)
                }
                None => {
                    out.push('$');
                    continue;
                }
            }
        } else {
            let len = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(rest.len());
            (&rest[..len], "", len)
        };
        if name.is_empty() {
            out.push('$');
            continue;
        }
        out.push_str(&env.var(name).unwrap_or_else(|| match other.strip_prefix('~') {
            Some(rest) => format!("{}{}", env.home.to_string_lossy(), env_substitute(rest, env)),
            None => env_substitute(other, env),
        }));
        for _ in 0..used {
            chars.next();
        }
    }
    out
}

/// O nome canônico de um modificador do Sway, ou None se não for um.
pub fn modifier(name: &str) -> Option<&'static str> {
    Some(match name.to_ascii_lowercase().as_str() {
        "mod4" | "super" | "logo" => "Super",
        "mod1" | "alt" => "Alt",
        "ctrl" | "control" => "Ctrl",
        "shift" => "Shift",
        "mod5" => "Mod5",
        "mod3" => "Mod3",
        "mod2" => "Mod2",
        "lock" | "caps" => "Caps",
        _ => return None,
    })
}

/// O que o Sway compara para saber se dois binds são o mesmo: o modo, o tipo, o --release e as teclas,
/// com os modificadores em qualquer ordem e sem diferença de maiúsculas.
fn identity(mode: Option<&str>, kind: Kind, release: bool, keys: &str) -> (Option<String>, Kind, bool, String) {
    let normal = if kind == Kind::Gesture {
        keys.to_ascii_lowercase()
    } else {
        let mut mods = Vec::new();
        let mut rest = Vec::new();
        for part in keys.split('+') {
            match modifier(part) {
                Some(m) => mods.push(m.to_string()),
                None => rest.push(part.to_ascii_lowercase()),
            }
        }
        mods.sort();
        mods.dedup();
        mods.extend(rest);
        mods.join("+")
    };
    (mode.map(str::to_string), kind, release, normal)
}

/// A mesma descrição na mesma seção e no mesmo modo é uma linha só, com as teclas de todas, na posição da primeira:
/// o Super+F1 do keys/base.conf e o Super+/ do perfil, cada um sob o seu ##, como dois bindsym sob um ## só.
fn join_same_description(entries: &mut Vec<Entry>) {
    let mut first: HashMap<(Option<String>, Option<String>, String), usize> = HashMap::new();
    let mut joined: Vec<Entry> = Vec::with_capacity(entries.len());
    for entry in entries.drain(..) {
        let Some(description) = entry.description.clone() else {
            joined.push(entry);
            continue;
        };
        let key = (entry.section.clone(), entry.mode.clone(), description);
        match first.get(&key) {
            Some(&index) => joined[index].binds.extend(entry.binds),
            None => {
                first.insert(key, joined.len());
                joined.push(entry);
            }
        }
    }
    *entries = joined;
}

/// Um bind repetido mais adiante (o --no-warn do 99-local.conf) troca o de antes, como no Sway: o de
/// antes sai da lista, e uma linha que fica sem bind nenhum some.
fn drop_overridden(entries: &mut Vec<Entry>) {
    let mut seen = HashSet::new();
    for entry in entries.iter_mut().rev() {
        let mode = entry.mode.clone();
        let mut kept: Vec<Bind> = Vec::new();
        for bind in entry.binds.drain(..).rev() {
            if seen.insert(identity(mode.as_deref(), bind.kind, bind.release, &bind.keys)) {
                kept.push(bind);
            }
        }
        kept.reverse();
        entry.binds = kept;
    }
    entries.retain(|e| !e.binds.is_empty());
}
