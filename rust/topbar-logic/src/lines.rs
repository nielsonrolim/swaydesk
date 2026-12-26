//! O que sai de um programa de módulo, em pedaços, virado em linhas: só a última de cada pedaço conta, e uma linha sem fim
//! não enche a memória.

/// Uma linha maior que isto é jogada fora inteira
pub const MAX_LINE: usize = 64 * 1024;

pub struct Lines {
    part: Vec<u8>,
    /// No meio de uma linha grande demais
    skipping: bool,
    /// Uma linha vazia conta (num programa contínuo, ela esconde o módulo)
    empty: bool,
}

impl Lines {
    pub fn new(empty: bool) -> Lines {
        Lines { part: Vec::new(), skipping: false, empty }
    }

    fn end(&mut self) -> Option<String> {
        let line = std::mem::take(&mut self.part);
        let whole = !std::mem::take(&mut self.skipping);
        let line = String::from_utf8_lossy(&line).trim_end_matches('\r').to_string();
        (whole && (self.empty || !line.is_empty())).then_some(line)
    }

    /// A última linha que se completou com este pedaço.
    pub fn push(&mut self, bytes: &[u8]) -> Option<String> {
        let mut last = None;
        for piece in bytes.split_inclusive(|byte| *byte == b'\n') {
            let text = piece.strip_suffix(b"\n").unwrap_or(piece);
            if self.skipping || self.part.len() + text.len() > MAX_LINE {
                self.skipping = true;
                self.part = Vec::new();
            } else {
                self.part.extend_from_slice(text);
            }
            if text.len() < piece.len() {
                last = self.end().or(last);
            }
        }
        last
    }

    /// O programa acabou: o que sobrou sem a quebra de linha.
    pub fn finish(mut self) -> Option<String> {
        if self.part.is_empty() { None } else { self.end() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_whole_line_of_each_piece() {
        let mut lines = Lines::new(true);
        assert_eq!(lines.push(b"a\nb\nc").as_deref(), Some("b"));
        assert_eq!(lines.push(b"d"), None);
        assert_eq!(lines.push(b"e\r\n").as_deref(), Some("cde"));
        assert_eq!(lines.push(b"x\n\n").as_deref(), Some(""));
        assert_eq!(lines.push(b"\xff\n").as_deref(), Some("\u{fffd}"));
        assert_eq!(lines.push(b"rest"), None);
        assert_eq!(lines.finish().as_deref(), Some("rest"));
        assert_eq!(Lines::new(true).finish(), None);
        let mut lines = Lines::new(false);
        assert_eq!(lines.push(b"x\n\n").as_deref(), Some("x"));
    }

    #[test]
    fn a_line_without_an_end_is_dropped_and_the_next_one_counts() {
        let mut lines = Lines::new(true);
        for _ in 0..100 {
            assert_eq!(lines.push(&vec![b'x'; 40_000]), None);
            assert!(lines.part.capacity() <= 2 * MAX_LINE);
        }
        assert_eq!(lines.push(b"tail\nok\n").as_deref(), Some("ok"));
        lines.push(&vec![b'x'; MAX_LINE + 1]);
        assert_eq!(lines.finish(), None);
    }
}
