//! Os arquivos de ícone que um item aponta. Ele é qualquer programa da sessão, e o caminho pode ser um FIFO, o
//! /dev/zero, um arquivo enorme ou uma pasta como "/". Tudo aqui é chamado fora da linha da interface.
use std::fs;
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

/// Pastas abaixo do IconThemePath: tema/tamanho/contexto.
const DEPTH: usize = 3;
/// Entradas olhadas por busca.
const BUDGET: usize = 4000;

/// O conteúdo de um arquivo comum de até `max` bytes.
pub fn read_regular(path: &Path, max: u64) -> Option<Vec<u8>> {
    // O_NONBLOCK: abrir um FIFO sem escritor não espera. O tipo é o do que foi aberto, não o do caminho
    let file = fs::OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY).open(path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() > max {
        return None;
    }
    let mut data = Vec::new();
    file.take(max + 1).read_to_end(&mut data).ok()?;
    (data.len() as u64 <= max).then_some(data)
}

/// Se o cabeçalho diz que a imagem cabe em `max_side` de lado. O carregador do gdk-pixbuf 2.44 aloca a imagem
/// inteira antes de deixar recusar o tamanho (12000x12000 tomou 1 GB), e por isso o cabeçalho é lido antes: PNG, GIF,
/// JPEG, BMP, ICO, WebP, XPM e SVG (vetorial, desenhado no tamanho pedido). Os outros (TIFF, TGA, PNM...) não são
/// desenhados.
pub fn image_fits(data: &[u8], max_side: u32) -> bool {
    let fits = |(w, h): (u32, u32)| (1..=max_side).contains(&w) && (1..=max_side).contains(&h);
    if data.starts_with(b"\0\0\x01\0") {
        return ico_sides(data).is_some_and(|all| !all.is_empty() && all.into_iter().all(fits));
    }
    if data.starts_with(b"/* XPM */") {
        return xpm_side(data).is_some_and(fits);
    }
    if let Some(side) = raster_side(data) {
        return fits(side);
    }
    let text = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data);
    text.iter().find(|b| !b.is_ascii_whitespace()) == Some(&b'<')
}

fn number<const N: usize>(data: &[u8], at: usize) -> Option<[u8; N]> {
    data.get(at..at.checked_add(N)?)?.try_into().ok()
}

/// Largura e altura de um PNG, GIF, BMP, JPEG ou WebP.
fn raster_side(data: &[u8]) -> Option<(u32, u32)> {
    let le16 = |at| number(data, at).map(u16::from_le_bytes).map(u32::from);
    let be16 = |at| number(data, at).map(u16::from_be_bytes).map(u32::from);
    let be32 = |at| number(data, at).map(u32::from_be_bytes);
    let le32 = |at| number(data, at).map(u32::from_le_bytes);
    let le24 = |at| number::<3>(data, at).map(|b| u32::from_le_bytes([b[0], b[1], b[2], 0]));
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        return (data.get(12..16) == Some(b"IHDR")).then_some(()).and_then(|()| be32(16).zip(be32(20)));
    }
    if data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a") {
        return le16(6).zip(le16(8));
    }
    if data.starts_with(b"BM") {
        // O cabeçalho antigo (12 bytes) fica de fora
        let signed = |at| number(data, at).map(i32::from_le_bytes).map(i32::unsigned_abs);
        return le32(14).filter(|&size| size >= 40).and_then(|_| signed(18).zip(signed(22)));
    }
    if data.starts_with(b"\xff\xd8") {
        let mut at = 2;
        loop {
            if *data.get(at)? != 0xff {
                return None;
            }
            let marker = *data.get(at + 1)?;
            match marker {
                0xff => at += 1,
                0x01 | 0xd0..=0xd8 => at += 2,
                // SOF: o tamanho da imagem
                0xc0..=0xcf if !matches!(marker, 0xc4 | 0xc8 | 0xcc) => return be16(at + 7).zip(be16(at + 5)),
                0xd9 | 0xda => return None,
                _ => at += 2 + be16(at + 2)? as usize,
            }
        }
    }
    if data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WEBP") {
        return match data.get(12..16)? {
            b"VP8 " => le16(26).zip(le16(28)).map(|(w, h)| (w & 0x3fff, h & 0x3fff)),
            b"VP8L" => le32(21).map(|bits| ((bits & 0x3fff) + 1, ((bits >> 14) & 0x3fff) + 1)),
            b"VP8X" => le24(24).zip(le24(27)).map(|(w, h)| (w + 1, h + 1)),
            _ => None,
        };
    }
    None
}

/// O tamanho de cada imagem de um ICO, pelo cabeçalho dela (o diretório pode dizer outro).
fn ico_sides(data: &[u8]) -> Option<Vec<(u32, u32)>> {
    let count = u16::from_le_bytes(number(data, 4)?);
    (0..usize::from(count))
        .map(|n| {
            let offset = u32::from_le_bytes(number(data, 6 + 16 * n + 12)?) as usize;
            let image = data.get(offset..)?;
            if image.starts_with(b"\x89PNG") {
                return raster_side(image);
            }
            // Um DIB: a altura conta também a máscara
            let side = |at| number(image, at).map(i32::from_le_bytes).map(i32::unsigned_abs);
            Some((side(4)?, side(8)? / 2))
        })
        .collect()
}

/// "largura altura" da primeira cadeia de um XPM, fora dos comentários (o carregador os pula).
fn xpm_side(data: &[u8]) -> Option<(u32, u32)> {
    let mut rest = data;
    loop {
        let at = (0..rest.len()).find(|&i| rest[i] == b'"' || rest[i..].starts_with(b"/*"))?;
        if rest[at] == b'"' {
            let values = rest[at + 1..].split(|&b| b == b'"').next()?;
            let mut numbers = std::str::from_utf8(values).ok()?.split_ascii_whitespace().map_while(|n| n.parse().ok());
            return numbers.next().zip(numbers.next());
        }
        let comment = &rest[at + 2..];
        rest = &comment[comment.windows(2).position(|w| w == b"*/")? + 2..];
    }
}

/// Quão longe do tamanho pedido está o ícone de uma pasta: o exato, o vetorial, o maior mais perto, o menor.
fn distance(dirs: &[String], size: i32) -> (u8, i32) {
    match dirs.iter().find_map(|d| side(d)) {
        Some(n) if n == size => (0, 0),
        None if dirs.iter().any(|d| d == "scalable" || d == "symbolic") => (1, 0),
        Some(n) if n > size => (2, n - size),
        Some(n) => (3, size - n),
        None => (4, 0),
    }
}

/// Os pixels de uma pasta "16x16", "48" ou "16x16@2".
fn side(dir: &str) -> Option<i32> {
    let (dir, scale) = match dir.split_once('@') {
        Some((dir, scale)) => (dir, scale.trim_end_matches('x').parse().ok()?),
        None => (dir, 1),
    };
    dir.split('x').next()?.parse::<i32>().ok()?.checked_mul(scale)
}

/// A vez do tema de um ícone: o atual e os herdados, o hicolor, o arquivo solto na raiz, depois as pastas que ninguém
/// conhece (dark/, old/). Pastas de tamanho direto na raiz são a própria pasta servindo de tema.
fn rank(dirs: &[String], themes: &[String]) -> usize {
    let Some(first) = dirs.first() else { return themes.len() };
    if side(first).is_some() || matches!(first.as_str(), "scalable" | "symbolic") {
        return 0;
    }
    themes.iter().position(|t| t == first).unwrap_or(themes.len() + 1)
}

/// O tema, os que ele herda (pelo index.theme da pasta do item ou do sistema) e o hicolor.
fn chain(folder: &Path, theme: &str) -> Vec<String> {
    let mut themes: Vec<String> = Vec::new();
    let mut next = vec![theme.to_string()];
    while let Some(name) = next.pop() {
        if name.is_empty() || name.contains('/') || name == "hicolor" || themes.contains(&name) || themes.len() == 8 {
            continue;
        }
        let index = [folder, Path::new("/usr/share/icons")]
            .iter()
            .find_map(|base| read_regular(&base.join(&name).join("index.theme"), 256 * 1024));
        let index = String::from_utf8_lossy(index.as_deref().unwrap_or_default()).into_owned();
        let parents = index.lines().find_map(|l| l.strip_prefix("Inherits=")).unwrap_or_default();
        next.extend(parents.split(',').rev().map(|p| p.trim().to_string()));
        themes.push(name);
    }
    themes.push("hicolor".into());
    themes
}

type Found = ((usize, (u8, i32)), PathBuf);

fn walk(folder: &Path, search: &Search, dirs: &mut Vec<String>, budget: &mut usize, best: &mut Option<Found>) {
    for file in &search.files {
        let path = folder.join(file);
        if path.is_file() {
            let at = (rank(dirs, &search.themes), distance(dirs, search.size));
            if best.as_ref().is_none_or(|(b, p)| (at, &path) < (*b, p)) {
                *best = Some((at, path));
            }
        }
    }
    if dirs.len() == DEPTH {
        return;
    }
    let Ok(entries) = fs::read_dir(folder) else { return };
    for entry in entries.flatten() {
        if *budget == 0 {
            return;
        }
        *budget -= 1;
        // Os temas da cadeia já foram varridos
        let done = dirs.is_empty() && search.themes.iter().any(|t| entry.file_name() == t.as_str());
        if !done && entry.path().is_dir() {
            dirs.push(entry.file_name().to_string_lossy().into_owned());
            walk(&entry.path(), search, dirs, budget, best);
            dirs.pop();
        }
    }
}

struct Search {
    files: [String; 3],
    size: i32,
    themes: Vec<String>,
}

/// O ícone `name` dentro do IconThemePath de um item: solto na pasta ou num desenho de tema.
pub fn find_icon(folder: &str, name: &str, size: i32, theme: &str) -> Option<PathBuf> {
    if !Path::new(folder).is_absolute() || name.is_empty() || name.contains('/') {
        return None;
    }
    // O caminho como o sistema o resolve: um ".." depois de um link não é o que o texto parece
    let folder = fs::canonicalize(folder).ok()?;
    let search = Search { files: ["png", "svg", "xpm"].map(|e| format!("{name}.{e}")), size, themes: chain(&folder, theme) };
    let mut best = None;
    // Um orçamento para a cadeia do tema e outro para o hicolor e a raiz: um tema enorme não os esconde
    let (mut budget, mut reserved) = (BUDGET, BUDGET);
    // A cadeia do tema primeiro, para o orçamento não acabar em temas que não valem
    for theme in &search.themes {
        let inside = folder.join(theme);
        if inside.is_dir() {
            let budget = if theme == "hicolor" { &mut reserved } else { &mut budget };
            walk(&inside, &search, &mut vec![theme.clone()], budget, &mut best);
        }
    }
    walk(&folder, &search, &mut Vec::new(), &mut reserved, &mut best);
    best.map(|(_, path)| path)
}
