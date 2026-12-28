//! As decisões do leiaute, sem GTK: quais cartões de tema aparecem, o que cada um diz e quais cores ficam na primeira
//! linha.

/// Quantos temas aparecem antes do "Ver todos": uma linha.
pub const FIRST_THEMES: usize = 5;

/// A primeira linha de cores; as outras do Papirus ficam no "Mais cores".
pub const MAIN_COLORS: [&str; 13] =
    ["darkcyan", "adwaita", "indigo", "violet", "magenta", "pink", "red", "yaru", "orange", "yellow", "green", "teal", "grey"];

/// A ordem dos cartões, pelos índices: o do tema em uso na frente.
pub fn order(count: usize, in_use: Option<usize>) -> Vec<usize> {
    let mut list: Vec<usize> = (0..count).collect();
    list.sort_by_key(|&i| Some(i) != in_use);
    list
}

/// Os cartões à vista, pelos índices: todos se a pessoa pediu; numa busca, os que ela acha (`matched`); senão os
/// primeiros, com o escolhido no último lugar se ele ficaria de fora.
pub fn shown(matched: &[bool], selected: Option<usize>, all: bool, searching: bool) -> Vec<usize> {
    if searching {
        return matched.iter().enumerate().filter_map(|(i, &found)| found.then_some(i)).collect();
    }
    let count = if all { matched.len() } else { matched.len().min(FIRST_THEMES) };
    let mut list: Vec<usize> = (0..count).collect();
    if let Some(selected) = selected.filter(|&s| s >= count && s < matched.len()) {
        list[count - 1] = selected;
    }
    list
}

/// Se a cor está atrás do "Mais cores", que então abre com ela.
pub fn opens_more(color: &str) -> bool {
    !color.is_empty() && !MAIN_COLORS.contains(&color)
}

/// O destaque que o "Será aplicado" nomeia: o escolhido, se aplicar o troca.
pub fn new_accent<'a>(current: &str, chosen: &'a str, applied: bool) -> Option<&'a str> {
    (!applied && !chosen.eq_ignore_ascii_case(current)).then_some(chosen)
}

/// A cor digitada no campo do hex, já com o "#"; None enquanto ela não está inteira.
pub fn typed_hex(text: &str) -> Option<String> {
    let text = text.trim();
    let digits = text.strip_prefix('#').unwrap_or(text);
    (digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_hexdigit())).then(|| format!("#{}", digits.to_ascii_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_theme_in_use_comes_first() {
        assert_eq!(order(4, Some(2)), [2, 0, 1, 3]);
        assert_eq!(order(3, None), [0, 1, 2]);
    }

    #[test]
    fn only_one_line_of_themes_until_all_are_asked_for() {
        let all = vec![true; 12];
        assert_eq!(shown(&all, Some(0), false, false), [0, 1, 2, 3, 4]);
        assert_eq!(shown(&all, None, false, false), [0, 1, 2, 3, 4]);
        assert_eq!(shown(&all, Some(9), false, false), [0, 1, 2, 3, 9]);
        assert_eq!(shown(&all, Some(9), true, false), (0..12).collect::<Vec<_>>());
        assert_eq!(shown(&all[..3], Some(2), false, false), [0, 1, 2]);
    }

    #[test]
    fn a_search_shows_every_match_and_nothing_else() {
        let matched = [false, true, false, true, true, true, true, true, true];
        assert_eq!(shown(&matched, Some(0), false, true), [1, 3, 4, 5, 6, 7, 8]);
        assert!(shown(&[false, false], Some(0), false, true).is_empty());
    }

    #[test]
    fn the_other_colors_open_when_the_color_is_one_of_them() {
        assert!(!opens_more("red"));
        assert!(opens_more("brown"));
        assert!(opens_more("#123456"));
        // Sem nenhuma (o destaque padrão exato)
        assert!(!opens_more(""));
    }

    #[test]
    fn the_accent_is_named_only_when_applying_changes_it() {
        assert_eq!(new_accent("#199ca8", "#7a3b8f", false), Some("#7a3b8f"));
        assert_eq!(new_accent("#199ca8", "#199CA8", false), None);
        assert_eq!(new_accent("#199ca8", "#7a3b8f", true), None);
    }

    #[test]
    fn a_typed_color_needs_its_six_digits_with_or_without_the_hash() {
        assert_eq!(typed_hex(" #1A2b3C "), Some("#1a2b3c".to_string()));
        assert_eq!(typed_hex("1a2b3c"), Some("#1a2b3c".to_string()));
        for partial in ["", "#", "#1a2b", "#1a2b3", "#1a2b3g", "##1a2b3"] {
            assert_eq!(typed_hex(partial), None, "{partial}");
        }
    }
}
