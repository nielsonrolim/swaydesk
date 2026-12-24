//! Grava chaves no config.toml do usuário sem perder o resto: os comentários, a ordem e as chaves que não
//! são mexidas ficam como estão (o toml_edit). A Central de Configurações grava por aqui: as chaves soltas
//! ("locale") e as das tabelas ("enabled.dock", "enabled.bar.weather"). Um arquivo que não é TOML válido é do
//! usuário: nada muda nele.

use std::path::Path;

use toml_edit::{DocumentMut, ImDocument, Item, Table, TableLike};

/// Um valor a gravar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Str(String),
    Bool(bool),
    Int(i64),
    /// Uma lista de inteiros (o auto_tiling_workspaces)
    Ints(Vec<i64>),
    /// Um número de 0.0 a 1.0 guardado em centésimos (o effects.dim_inactive do Config), gravado como float
    Hundredths(u32),
}

/// Uma mudança: gravar o valor no caminho ("enabled.dock") ou tirar a chave, para valer o padrão (ou a camada do
/// sistema, no [enabled]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    Set(String, Value),
    Remove(String),
}

/// O texto com as mudanças. Erro (com a mensagem do parser) num texto inválido, ou num caminho que passa por
/// uma chave que não é tabela.
pub fn apply(text: &str, edits: &[Edit]) -> Result<String, String> {
    let mut doc: DocumentMut = text.parse().map_err(|err: toml_edit::TomlError| err.message().to_string())?;
    for edit in edits {
        match edit {
            Edit::Set(path, value) => set(doc.as_table_mut(), path, value)?,
            Edit::Remove(path) => remove(&mut doc, path),
        }
    }
    let out = doc.to_string();
    // O que sai tem de ser lido de volta pelo config
    out.parse::<toml::Table>().map_err(|err| err.message().to_string())?;
    Ok(out)
}

fn split(path: &str) -> Result<(Vec<&str>, &str), String> {
    let mut parts: Vec<&str> = path.split('.').collect();
    let last = parts.pop().filter(|k| !k.is_empty()).ok_or_else(|| format!("invalid key: {path:?}"))?;
    if parts.iter().any(|k| k.is_empty()) {
        return Err(format!("invalid key: {path:?}"));
    }
    Ok((parts, last))
}

fn set(root: &mut Table, path: &str, value: &Value) -> Result<(), String> {
    let (tables, last) = split(path)?;
    let mut table: &mut dyn TableLike = root;
    for name in tables {
        let item = table.entry(name).or_insert_with(|| {
            let mut new = toml_edit::Table::new();
            new.set_implicit(true); // sem chaves próprias, o [enabled] vazio não aparece antes do [enabled.bar]
            Item::Table(new)
        });
        table = item.as_table_like_mut().ok_or_else(|| format!("{name} is not a table in {path}"))?;
    }
    let mut new = match value {
        Value::Str(text) => toml_edit::Value::from(text.as_str()),
        Value::Bool(flag) => toml_edit::Value::from(*flag),
        Value::Int(number) => toml_edit::Value::from(*number),
        Value::Ints(numbers) => toml_edit::Value::Array(numbers.iter().copied().collect()),
        Value::Hundredths(n) => toml_edit::Value::from(f64::from(*n) / 100.0),
    };
    match table.get_mut(last) {
        // A linha que já existe: o valor troca, os comentários e os espaços dela ficam
        Some(Item::Value(old)) => {
            *new.decor_mut() = old.decor().clone();
            *old = new;
        }
        Some(_) => return Err(format!("{path} is a table, not a value")),
        None => {
            table.insert(last, Item::Value(new));
        }
    }
    Ok(())
}

fn remove(doc: &mut DocumentMut, path: &str) {
    let Ok((tables, last)) = split(path) else { return };
    // Os comentários em cima da chave são da pessoa: com eles, saem só as linhas da chave. O `remove` do toml_edit
    // levaria os comentários junto
    if let Some(kept) = cut(&doc.to_string(), &tables, last).and_then(|text| text.parse().ok()) {
        *doc = kept;
        return;
    }
    let mut table: &mut dyn TableLike = doc.as_table_mut();
    for name in tables {
        match table.get_mut(name).and_then(Item::as_table_like_mut) {
            Some(inner) => table = inner,
            None => return,
        }
    }
    table.remove(last);
}

/// O texto sem as linhas da chave comentada, do nome ao fim do valor. `None` quando não há comentário em cima
/// dela, ou ela não tem linhas só suas (numa tabela em linha), ou não existe.
fn cut(text: &str, tables: &[&str], last: &str) -> Option<String> {
    let doc = ImDocument::parse(text).ok()?;
    let mut table: &Table = doc.as_table();
    for name in tables {
        table = table.get(name)?.as_table()?;
    }
    let (key, item) = table.get_key_value(last).filter(|(_, item)| item.is_value())?;
    let start = text[..key.span()?.start].rfind('\n').map_or(0, |i| i + 1);
    let above = text[..start].lines().rev().map(str::trim).take_while(|l| l.is_empty() || l.starts_with('#'));
    if !above.into_iter().any(|l| l.starts_with('#')) {
        return None;
    }
    let end = item.span()?.end;
    let end = text[end..].find('\n').map_or(text.len(), |i| end + i + 1);
    Some(format!("{}{}", &text[..start], &text[end..]))
}

/// Lê o arquivo (sem ele, vazio), aplica as mudanças e grava de uma vez (um temporário e o rename), no destino de
/// um link: o link continua. Da leitura ao rename, segura um flock no `.<nome>.lock` da mesma pasta: dois
/// gravadores ao mesmo tempo (a Central e o app Tema) não apagam a chave um do outro. Um link quebrado é erro.
pub fn write(file: &Path, edits: &[Edit]) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    // O destino de um link (o config.toml pode ser um link para outra pasta): o rename no lugar do link o
    // trocaria por um arquivo
    let target = match std::fs::symlink_metadata(file) {
        Ok(meta) if meta.file_type().is_symlink() => std::fs::canonicalize(file).map_err(|err| format!("{}: {err}", file.display()))?,
        _ => file.to_path_buf(),
    };
    let _lock = lock(&target)?;
    let (text, mode) = match std::fs::read_to_string(&target) {
        Ok(text) => (text, std::fs::metadata(&target).map(|m| m.permissions().mode() & 0o7777).unwrap_or(0o644)),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => (String::new(), 0o644),
        Err(err) => return Err(format!("{}: {err}", target.display())),
    };
    let out = apply(&text, edits)?;
    crate::text::atomic_write(&target, out.as_bytes(), mode).map_err(|err| format!("{}: {err}", target.display()))
}

/// O flock exclusivo do `.<nome>.lock` ao lado do arquivo, solto quando o File fecha.
fn lock(target: &Path) -> Result<std::fs::File, String> {
    use std::os::unix::fs::OpenOptionsExt;
    use std::os::unix::io::AsRawFd;
    let dir = target.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let path = dir.join(format!(".{name}.lock"));
    let error = |err: std::io::Error| format!("{}: {err}", path.display());
    std::fs::create_dir_all(dir).map_err(error)?;
    let file = std::fs::OpenOptions::new().write(true).create(true).truncate(false).mode(0o600).open(&path).map_err(error)?;
    loop {
        // SAFETY: o fd é do File, aberto até o fim desta função ou do chamador
        if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) } == 0 {
            return Ok(file);
        }
        let err = std::io::Error::last_os_error();
        if err.kind() != std::io::ErrorKind::Interrupted {
            return Err(error(err));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(path: &str, value: Value) -> Edit {
        Edit::Set(path.to_string(), value)
    }

    const SAMPLE: &str = "# Minha config\nlocale = \"pt_BR\"  # o idioma\n\n# Os efeitos\n[effects]\nblur = true\n\n[enabled]\n# a dock\ndock = true  # ligada\n\n[enabled.bar]\nweather = false\n";

    #[test]
    fn a_loose_key_changes_in_place_and_keeps_its_comment() {
        let out = apply(SAMPLE, &[set("locale", Value::Str("es".into()))]).unwrap();
        assert_eq!(out, SAMPLE.replace("\"pt_BR\"", "\"es\""));
    }

    #[test]
    fn a_number_is_written_as_a_toml_integer() {
        let out = apply(SAMPLE, &[set("lock_after", Value::Int(5))]).unwrap();
        let table: toml::Table = out.parse().unwrap();
        assert_eq!(table["lock_after"].as_integer(), Some(5), "{out}");
        assert!(out.contains("lock_after = 5\n"), "{out}");
    }

    #[test]
    fn hundredths_are_written_as_a_toml_float() {
        // O effects.dim_inactive (0.0 a 1.0), guardado em centésimos como no Config
        let out = apply(SAMPLE, &[set("effects.dim_inactive", Value::Hundredths(35)), set("effects.x", Value::Hundredths(0))]).unwrap();
        let table: toml::Table = out.parse().unwrap();
        assert_eq!(table["effects"]["dim_inactive"].as_float(), Some(0.35), "{out}");
        assert_eq!(table["effects"]["x"].as_float(), Some(0.0), "{out}");
        assert!(out.contains("dim_inactive = 0.35\n") && out.contains("x = 0.0\n"), "{out}");
        let (config, warnings) = crate::config::parse_config(&apply(SAMPLE, &[set("effects.dim_inactive", Value::Hundredths(100))]).unwrap());
        assert_eq!((config.effects.dim_inactive, warnings.len()), (100, 0), "{warnings:?}");
    }

    #[test]
    fn a_new_loose_key_goes_before_the_tables() {
        let out = apply(SAMPLE, &[set("holidays", Value::Str("BR".into()))]).unwrap();
        let table: toml::Table = out.parse().unwrap();
        assert_eq!(table["holidays"].as_str(), Some("BR"));
        assert!(table["effects"].get("holidays").is_none(), "{out}");
        assert!(out.starts_with("# Minha config\nlocale = \"pt_BR\"  # o idioma\n"), "{out}");
        assert!(out.contains("# Os efeitos\n[effects]\nblur = true\n"), "{out}");
    }

    #[test]
    fn a_table_key_changes_in_place_and_keeps_both_comments() {
        let out = apply(SAMPLE, &[set("enabled.dock", Value::Bool(false))]).unwrap();
        assert_eq!(out, SAMPLE.replace("dock = true  # ligada", "dock = false  # ligada"));
    }

    #[test]
    fn missing_tables_are_created() {
        let out = apply("locale = \"es\"\n", &[set("enabled.bar.clock", Value::Bool(false)), set("enabled.osd", Value::Bool(false))]).unwrap();
        let table: toml::Table = out.parse().unwrap();
        assert_eq!(table["enabled"]["osd"].as_bool(), Some(false));
        assert_eq!(table["enabled"]["bar"]["clock"].as_bool(), Some(false));
        assert_eq!(table["locale"].as_str(), Some("es"));
    }

    #[test]
    fn a_new_key_in_an_existing_table_stays_in_it() {
        let out = apply(SAMPLE, &[set("enabled.bar.clock", Value::Bool(false))]).unwrap();
        let table: toml::Table = out.parse().unwrap();
        assert_eq!(table["enabled"]["bar"]["clock"].as_bool(), Some(false));
        assert_eq!(table["enabled"]["bar"]["weather"].as_bool(), Some(false));
        assert!(out.contains("# a dock\ndock = true  # ligada\n"), "{out}");
    }

    #[test]
    fn remove_keeps_the_comments_above_the_removed_key() {
        let remove = |text: &str| apply(text, &[Edit::Remove("b".into())]).unwrap();
        // Antes de outra chave, antes de uma tabela e no fim do arquivo
        assert_eq!(remove("a = 1\n# de b\nb = 2\n# de c\nc = 3\n"), "a = 1\n# de b\n# de c\nc = 3\n");
        assert_eq!(remove("# de b\n# b = 9\nb = 2\n\n[t]\nx = 1\n"), "# de b\n# b = 9\n\n[t]\nx = 1\n");
        assert_eq!(remove("a = 1\n# de b\nb = 2\n"), "a = 1\n# de b\n");
        assert_eq!(remove("# de b\nb = 2\n# fim\n"), "# de b\n# fim\n");
    }

    #[test]
    fn remove_keeps_the_comments_where_they_are() {
        let remove = |text: &str, key: &str| apply(text, &[Edit::Remove(key.into())]).unwrap();
        // Só chaves com ponto depois dela
        assert_eq!(remove("# de a\na = 1\nenabled.dock = true\n", "a"), "# de a\nenabled.dock = true\n");
        // [enabled.bar] sem [enabled]
        assert_eq!(remove("# de a\na = 1\n\n[enabled.bar]\nx = true\n", "a"), "# de a\n\n[enabled.bar]\nx = true\n");
        // A última chave de uma tabela, com outra seção depois
        assert_eq!(remove("[enabled]\n# de dock\ndock = true\n\n[effects]\nblur = true\n", "enabled.dock"), "[enabled]\n# de dock\n\n[effects]\nblur = true\n");
        // Uma chave dentro de uma tabela, seguida de outra
        assert_eq!(remove("[t]\n# de b\nb = [\n  1,\n] # fim de b\nc = 3\n", "t.b"), "[t]\n# de b\nc = 3\n");
        assert_eq!(remove("[t]\n# de b\nb = 2", "t.b"), "[t]\n# de b\n");
    }

    #[test]
    fn remove_takes_the_key_out_and_a_missing_key_is_fine() {
        let out = apply(SAMPLE, &[Edit::Remove("enabled.dock".into()), Edit::Remove("enabled.nope".into()), Edit::Remove("nope.x".into())]).unwrap();
        let table: toml::Table = out.parse().unwrap();
        assert!(table["enabled"].get("dock").is_none(), "{out}");
        assert_eq!(table["enabled"]["bar"]["weather"].as_bool(), Some(false));
        assert!(out.contains("[effects]\nblur = true"), "{out}");
    }

    #[test]
    fn an_invalid_file_or_path_is_an_error() {
        assert!(apply("locale = [\n", &[set("locale", Value::Str("es".into()))]).is_err());
        // locale é um texto: não dá para pôr uma chave dentro dele
        assert!(apply(SAMPLE, &[set("locale.x", Value::Bool(true))]).is_err());
        assert!(apply(SAMPLE, &[set("", Value::Bool(true))]).is_err());
    }

    #[test]
    fn two_writers_at_once_keep_both_keys() {
        // A Central e o app Tema (ou dois painéis) gravando juntos: sem a trava, um rename apaga a chave do outro
        let dir = std::env::temp_dir().join(format!("swaydesk-config-race-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("config.toml");
        let writers: Vec<_> = (0..4)
            .map(|n| {
                let file = file.clone();
                std::thread::spawn(move || {
                    for i in 0..40 {
                        write(&file, &[set(&format!("enabled.bar.k{n}_{i}"), Value::Bool(false))]).unwrap();
                    }
                })
            })
            .collect();
        for writer in writers {
            writer.join().unwrap();
        }
        let table: toml::Table = std::fs::read_to_string(&file).unwrap().parse().unwrap();
        assert_eq!(table["enabled"]["bar"].as_table().unwrap().len(), 160);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn write_creates_the_file_and_keeps_a_link() {
        let dir = std::env::temp_dir().join(format!("swaydesk-config-edit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("config.toml");
        write(&file, &[set("enabled.dock", Value::Bool(false))]).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap().parse::<toml::Table>().unwrap()["enabled"]["dock"].as_bool(), Some(false));
        // Pelo link: o destino muda e o link fica
        let link = dir.join("link.toml");
        std::os::unix::fs::symlink(&file, &link).unwrap();
        write(&link, &[set("locale", Value::Str("es".into()))]).unwrap();
        assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("locale = \"es\"") && text.contains("dock = false"), "{text}");
        // Um arquivo inválido fica como estava
        std::fs::write(&file, "dock = [\n").unwrap();
        assert!(write(&file, &[set("locale", Value::Str("es".into()))]).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "dock = [\n");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
