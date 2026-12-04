//! A paleta de terminal (fundo, texto, cursor, seleção e as 16 cores ANSI) a partir do estilo e da cor de destaque,
//! para os apps externos do Tema (0.2.1). As cores do app Tema (as do Papirus e o destaque padrão) têm paletas
//! prontas, ajustadas à mão, em terminal-palettes.json; as outras saem do gerador.

use std::sync::LazyLock;

/// As paletas prontas, versionadas: o mesmo arquivo do lado em Python (a pasta share do sway-desktop)
pub const PRESETS_JSON: &str = include_str!("../../../home/.local/share/sway-desktop/terminal-palettes.json");
/// A versão do formato do PRESETS_JSON que este código lê
pub const PRESETS_VERSION: u64 = 1;

/// Os nomes das 16 cores, na ordem do color0–color15
pub const ANSI_NAMES: [&str; 16] = [
    "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white", "bright black", "bright red", "bright green",
    "bright yellow", "bright blue", "bright magenta", "bright cyan", "bright white",
];
/// O tom de cada cor (do color1 ao color6: vermelho, verde, amarelo, azul, magenta, ciano), em graus do OKLCH
pub const CANON_HUES: [f64; 6] = [25.0, 145.0, 90.0, 255.0, 330.0, 200.0];
/// Quanto o destaque puxa cada tom, no máximo (graus): MAX_PULL·sen(distância), que é nada com o destaque no tom
/// (já está lá) ou do lado oposto (não há para que lado puxar: o vermelho de um destaque ciano viraria laranja)
pub const MAX_PULL: f64 = 15.0;
/// A luminosidade a mais do amarelo no escuro: com a mesma das outras, ele sai oliva
const DARK_YELLOW_LIFT: f64 = 0.08;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerminalPalette {
    pub background: String,
    pub foreground: String,
    pub cursor: String,
    pub cursor_text: String,
    pub selection_background: String,
    pub selection_foreground: String,
    /// color0–color15
    pub ansi: [String; 16],
}

/// Uma paleta pronta: a cor do app Tema (o nome do Papirus, ou "default"), o hex dela e as duas variantes
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preset {
    pub name: String,
    pub accent: String,
    pub dark: TerminalPalette,
    pub light: TerminalPalette,
}

/// A paleta do destaque no estilo dado: a pronta, se a cor é uma do app Tema; senão, a do gerador.
pub fn for_accent(dark: bool, accent: &str) -> TerminalPalette {
    let accent = accent.to_ascii_lowercase();
    match presets().iter().find(|p| p.accent == accent) {
        Some(preset) if dark => preset.dark.clone(),
        Some(preset) => preset.light.clone(),
        None => generate(dark, &accent),
    }
}

/// As paletas prontas. Um arquivo de outra versão, ou com erro, não tem nenhuma: tudo sai do gerador (o teste
/// confere o arquivo do repositório).
pub fn presets() -> &'static [Preset] {
    static PRESETS: LazyLock<Vec<Preset>> = LazyLock::new(|| parse_presets(PRESETS_JSON).unwrap_or_default());
    &PRESETS
}

fn parse_presets(text: &str) -> Option<Vec<Preset>> {
    let data: serde_json::Value = serde_json::from_str(text).ok()?;
    if data.get("version")?.as_u64()? != PRESETS_VERSION {
        return None;
    }
    let field = |v: &serde_json::Value, key: &str| v.get(key)?.as_str().filter(|s| is_hex(s)).map(str::to_string);
    let palette = |v: &serde_json::Value| -> Option<TerminalPalette> {
        let ansi: Vec<String> =
            v.get("ansi")?.as_array()?.iter().map(|c| c.as_str().filter(|s| is_hex(s)).map(str::to_string)).collect::<Option<_>>()?;
        Some(TerminalPalette {
            background: field(v, "background")?,
            foreground: field(v, "foreground")?,
            cursor: field(v, "cursor")?,
            cursor_text: field(v, "cursor_text")?,
            selection_background: field(v, "selection_background")?,
            selection_foreground: field(v, "selection_foreground")?,
            ansi: ansi.try_into().ok()?,
        })
    };
    data.get("presets")?
        .as_array()?
        .iter()
        .map(|p| {
            Some(Preset {
                name: p.get("name")?.as_str()?.to_string(),
                accent: field(p, "accent")?,
                dark: palette(p.get("dark")?)?,
                light: palette(p.get("light")?)?,
            })
        })
        .collect()
}

fn is_hex(text: &str) -> bool {
    text.len() == 7 && text.starts_with('#') && text[1..].bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// O contraste do WCAG entre duas cores, de 1 a 21.
pub fn contrast(a: &str, b: &str) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

fn luminance(color: &str) -> f64 {
    let [r, g, b] = swaydesk_common::config::linear_rgb(color);
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// "#rrggbb" -> (L, C, h) do OKLCH (o Oklab do Björn Ottosson): L de 0 a 1, h em graus.
pub fn hex_to_oklch(color: &str) -> (f64, f64, f64) {
    let [r, g, b] = swaydesk_common::config::linear_rgb(color);
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    let lightness = 0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s;
    let a = 1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s;
    let bb = 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s;
    (lightness, a.hypot(bb), bb.atan2(a).to_degrees().rem_euclid(360.0))
}

fn oklch_to_linear(l: f64, c: f64, h: f64) -> [f64; 3] {
    let (a, b) = (c * h.to_radians().cos(), c * h.to_radians().sin());
    let l_ = (l + 0.3963377774 * a + 0.2158037573 * b).powi(3);
    let m_ = (l - 0.1055613458 * a - 0.0638541728 * b).powi(3);
    let s_ = (l - 0.0894841775 * a - 1.2914855480 * b).powi(3);
    [
        4.0767416621 * l_ - 3.3077115913 * m_ + 0.2309699292 * s_,
        -1.2684380046 * l_ + 2.6097574011 * m_ - 0.3413193965 * s_,
        -0.0041960863 * l_ - 0.7034186147 * m_ + 1.7076147010 * s_,
    ]
}

fn in_gamut(rgb: &[f64; 3]) -> bool {
    rgb.iter().all(|v| (-1e-6..=1.0 + 1e-6).contains(v))
}

/// (L, C, h) -> "#rrggbb". Fora do sRGB, o croma desce até caber (o tom e a luminosidade ficam).
pub fn oklch_to_hex(l: f64, c: f64, h: f64) -> String {
    let l = l.clamp(0.0, 1.0);
    let mut rgb = oklch_to_linear(l, c, h);
    if !in_gamut(&rgb) {
        let (mut low, mut high) = (0.0, c);
        for _ in 0..40 {
            let mid = (low + high) / 2.0;
            if in_gamut(&oklch_to_linear(l, mid, h)) { low = mid } else { high = mid }
        }
        rgb = oklch_to_linear(l, low, h);
    }
    let encode = |v: f64| {
        let v = v.clamp(0.0, 1.0);
        let s = if v <= 0.0031308 { 12.92 * v } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
        (s * 255.0).round() as u8
    };
    format!("#{:02x}{:02x}{:02x}", encode(rgb[0]), encode(rgb[1]), encode(rgb[2]))
}

/// A cor mais perto de (l, c, h) com o contraste dado contra o fundo: a luminosidade anda para longe dele (para cima
/// no escuro, para baixo no claro) até chegar lá.
fn readable(l: f64, c: f64, h: f64, background: &str, min: f64, dark: bool) -> String {
    let step = if dark { 0.005 } else { -0.005 };
    let mut l = l;
    for _ in 0..400 {
        let color = oklch_to_hex(l, c, h);
        if contrast(&color, background) >= min || !(0.0..=1.0).contains(&l) {
            return color;
        }
        l += step;
    }
    oklch_to_hex(l, c, h)
}

/// A paleta calculada do estilo e do destaque. O fundo e o texto têm um toque do tom do destaque; as seis cores saem
/// do tom de cada uma (CANON_HUES) puxado para o do destaque, com a mesma luminosidade e croma entre si; o cursor e a
/// seleção são o destaque, clareado (no escuro) ou escurecido (no claro) até 4,5:1 com o fundo, com o texto da cor do
/// fundo. Um destaque cinza não puxa nada.
pub fn generate(dark: bool, accent: &str) -> TerminalPalette {
    let (al, ac, ah) = hex_to_oklch(accent);
    // O peso do destaque: um cinza (croma ~0) não tinge nem puxa
    let weight = (ac / 0.10).min(1.0);
    let scale = 0.85 + 0.3 * (ac / 0.15).min(1.0);
    let tint = |l: f64, c: f64| oklch_to_hex(l, c * weight, ah);
    let pulled = |canon: f64| {
        let diff = (ah - canon + 540.0).rem_euclid(360.0) - 180.0;
        canon + MAX_PULL * diff.to_radians().sin() * weight
    };
    // (fundo, texto, preto, cinza, branco, branco claro), (luminosidade e croma das cores normais e das claras)
    let (bg, fg, black, grey, white, bright_white, normal, bright) = if dark {
        (tint(0.255, 0.012), (0.90, 0.008), (0.20, 0.010), (0.62, 0.010), (0.84, 0.006), (0.96, 0.004), (0.72, 0.135), (0.80, 0.115))
    } else {
        (tint(0.975, 0.006), (0.30, 0.012), (0.32, 0.012), (0.52, 0.010), (0.88, 0.006), (0.95, 0.004), (0.50, 0.150), (0.42, 0.170))
    };
    let text = |(l, c): (f64, f64)| readable(l, c * weight, ah, &bg, 4.5, dark);
    let mut ansi: Vec<String> = Vec::with_capacity(16);
    // O preto no escuro e o branco no claro são fundo: ficam como estão
    ansi.push(if dark { tint(black.0, black.1) } else { text(black) });
    let lift = |canon: f64| if dark && canon == CANON_HUES[2] { DARK_YELLOW_LIFT } else { 0.0 };
    for canon in CANON_HUES {
        ansi.push(readable(normal.0 + lift(canon), normal.1 * scale, pulled(canon), &bg, 4.5, dark));
    }
    ansi.push(if dark { text(white) } else { tint(white.0, white.1) });
    ansi.push(text(grey));
    for canon in CANON_HUES {
        ansi.push(readable(bright.0 + lift(canon), bright.1 * scale, pulled(canon), &bg, 4.5, dark));
    }
    ansi.push(if dark { text(bright_white) } else { tint(bright_white.0, bright_white.1) });
    let selection = readable(al, ac, ah, &bg, 4.5, dark);
    TerminalPalette {
        foreground: text(fg),
        cursor: selection.clone(),
        cursor_text: bg.clone(),
        selection_background: selection,
        selection_foreground: bg.clone(),
        background: bg,
        ansi: ansi.try_into().expect("16 colors"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use swaydesk_common::config::{DEFAULT_ACCENT, PAPIRUS_COLORS};

    /// Os destaques do teste: os prontos, uma volta do círculo em várias luminosidades e saturações (o papel de
    /// parede dá qualquer uma), os cinzas e os extremos
    fn accents() -> Vec<String> {
        let mut out: Vec<String> = PAPIRUS_COLORS.iter().map(|(_, c)| c.to_string()).collect();
        out.push(DEFAULT_ACCENT.into());
        for l in [0.35, 0.5, 0.65, 0.8, 0.92] {
            for c in [0.03, 0.09, 0.16, 0.25] {
                for h in (0..360).step_by(15) {
                    out.push(oklch_to_hex(l, c, h as f64));
                }
            }
        }
        for v in ["#000000", "#ffffff", "#808080", "#3c3c3c", "#d8d8d8", "#ff0000", "#00ff00", "#0000ff", "#ffff00"] {
            out.push(v.into());
        }
        out
    }

    /// O critério acertado com o usuário em 26/11: 4,5:1 para o texto (o fg, as cores 1–6 e 9–14, o cinza
    /// do color8, o "branco" no escuro e o "preto" no claro); o color0 no escuro e o color7/15 no claro são fundo, e
    /// ficam de fora. O cursor e a seleção, 3:1 com o fundo; o texto da seleção, 4,5:1 com ela
    fn check(p: &TerminalPalette, dark: bool) -> Result<(), String> {
        let text: Vec<usize> = if dark { vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15] } else { vec![0, 1, 2, 3, 4, 5, 6, 8, 9, 10, 11, 12, 13, 14] };
        let mut named = vec![("foreground", p.foreground.as_str(), 4.5)];
        for i in &text {
            named.push((ANSI_NAMES[*i], p.ansi[*i].as_str(), 4.5));
        }
        named.push(("cursor", p.cursor.as_str(), 3.0));
        named.push(("selection", p.selection_background.as_str(), 3.0));
        for (name, color, min) in named {
            let ratio = contrast(color, &p.background);
            if ratio < min {
                return Err(format!("{name} {color} on {}: {ratio:.2}", p.background));
            }
        }
        let ratio = contrast(&p.selection_foreground, &p.selection_background);
        if ratio < 4.5 {
            return Err(format!("selection text {} on {}: {ratio:.2}", p.selection_foreground, p.selection_background));
        }
        let ratio = contrast(&p.cursor_text, &p.cursor);
        if ratio < 4.5 {
            return Err(format!("cursor text {} on {}: {ratio:.2}", p.cursor_text, p.cursor));
        }
        Ok(())
    }

    fn hue(color: &str) -> f64 {
        hex_to_oklch(color).2
    }

    fn hue_distance(a: f64, b: f64) -> f64 {
        let d = (a - b).rem_euclid(360.0);
        d.min(360.0 - d)
    }

    #[test]
    fn the_contrast_is_the_wcag_one() {
        assert!((contrast("#000000", "#ffffff") - 21.0).abs() < 1e-9);
        assert!((contrast("#ffffff", "#000000") - 21.0).abs() < 1e-9);
        assert!((contrast("#777777", "#ffffff") - 4.48).abs() < 0.01);
    }

    #[test]
    fn oklch_goes_and_comes_back() {
        for color in ["#199ca8", "#e25252", "#000000", "#ffffff", "#5294e2", "#f9bd30"] {
            let (l, c, h) = hex_to_oklch(color);
            assert_eq!(oklch_to_hex(l, c, h), color);
        }
        // O branco: L 1, sem croma
        let (l, c, _) = hex_to_oklch("#ffffff");
        assert!((l - 1.0).abs() < 1e-3 && c < 1e-3, "{l} {c}");
    }

    #[test]
    fn every_generated_palette_is_readable() {
        for accent in accents() {
            for dark in [true, false] {
                let p = generate(dark, &accent);
                check(&p, dark).unwrap_or_else(|e| panic!("{accent} dark={dark}: {e}"));
            }
        }
    }

    // O vermelho continua erro e o verde sucesso: cada cor fica perto do seu tom, só puxada para o destaque
    #[test]
    fn each_color_keeps_its_role() {
        for accent in accents() {
            for dark in [true, false] {
                let p = generate(dark, &accent);
                for (i, canon) in CANON_HUES.iter().enumerate() {
                    for color in [&p.ansi[i + 1], &p.ansi[i + 9]] {
                        let d = hue_distance(hue(color), *canon);
                        assert!(d <= MAX_PULL + 8.0, "{accent} dark={dark} {}: {color} is {d:.0}° off", ANSI_NAMES[i + 1]);
                    }
                }
            }
        }
    }

    // Um destaque colorido puxa os tons para ele (as cores combinam); um cinza não puxa nada
    #[test]
    fn a_colored_accent_pulls_the_hues_and_a_grey_does_not() {
        // Um azul: o vermelho (29°) anda para o lado do azul (~260°, pelo caminho curto: para baixo)
        let blue = "#5294e2";
        let red = hue(&generate(true, blue).ansi[1]);
        let toward = (hex_to_oklch(blue).2 - CANON_HUES[0]).rem_euclid(360.0) > 180.0;
        let moved = (red - CANON_HUES[0] + 540.0).rem_euclid(360.0) - 180.0;
        assert!(moved.abs() > 3.0, "red didn't move: {red:.1}");
        assert_eq!(moved < 0.0, toward, "red moved away from the accent: {red:.1}");
        // O cinza: cada cor no seu tom
        let p = generate(true, "#808080");
        for (i, canon) in CANON_HUES.iter().enumerate() {
            assert!(hue_distance(hue(&p.ansi[i + 1]), *canon) < 4.0, "{}: {}", ANSI_NAMES[i + 1], p.ansi[i + 1]);
        }
    }

    // Um destaque do lado oposto não puxa: não há para que lado (o vermelho de um destaque ciano virava laranja)
    #[test]
    fn an_opposite_accent_leaves_the_color_alone() {
        for (i, canon) in CANON_HUES.iter().enumerate() {
            let accent = oklch_to_hex(0.65, 0.14, canon + 180.0);
            let p = generate(true, &accent);
            assert!(hue_distance(hue(&p.ansi[i + 1]), *canon) < 3.0, "{accent}: {} is {}", ANSI_NAMES[i + 1], p.ansi[i + 1]);
        }
    }

    // As seis cores não ficam iguais entre si (o pedido: os apps não ficarem monocromáticos)
    #[test]
    fn the_colors_are_not_monochrome() {
        for accent in accents() {
            let p = generate(true, &accent);
            for i in 1..=6 {
                for j in (i + 1)..=6 {
                    let d = hue_distance(hue(&p.ansi[i]), hue(&p.ansi[j]));
                    assert!(d >= 25.0, "{accent}: {} and {} only {d:.0}° apart", ANSI_NAMES[i], ANSI_NAMES[j]);
                }
            }
        }
    }

    #[test]
    fn dark_is_dark_and_light_is_light() {
        for accent in [DEFAULT_ACCENT, "#e25252", "#ffffff", "#000000"] {
            assert!(hex_to_oklch(&generate(true, accent).background).0 < 0.35, "{accent}");
            assert!(hex_to_oklch(&generate(false, accent).background).0 > 0.9, "{accent}");
        }
    }

    // As prontas: uma clara e uma escura para cada cor do app Tema e o destaque padrão, legíveis pelo mesmo teste
    #[test]
    fn every_preset_has_both_readable_palettes() {
        let presets = presets();
        let mut wanted: Vec<&str> = PAPIRUS_COLORS.iter().map(|(_, c)| *c).collect();
        wanted.push(DEFAULT_ACCENT);
        for accent in wanted {
            let preset = presets.iter().find(|p| p.accent == accent).unwrap_or_else(|| panic!("no preset for {accent}"));
            check(&preset.dark, true).unwrap_or_else(|e| panic!("{} dark: {e}", preset.name));
            check(&preset.light, false).unwrap_or_else(|e| panic!("{} light: {e}", preset.name));
        }
        assert_eq!(presets.len(), PAPIRUS_COLORS.len() + 1);
    }

    #[test]
    fn a_preset_accent_uses_its_stored_palette_and_others_the_generator() {
        let preset = presets().iter().find(|p| p.accent == "#e25252").unwrap().clone();
        assert_eq!(for_accent(true, "#E25252"), preset.dark);
        assert_eq!(for_accent(false, "#e25252"), preset.light);
        assert_eq!(for_accent(true, "#123456"), generate(true, "#123456"));
    }

    /// O ponto de partida das prontas: o gerador para cada cor do app Tema, no formato do arquivo. Não roda na suíte:
    /// `PALETTE_DUMP=<arquivo> cargo test -p swaydesk-theme --lib dump_presets -- --ignored`, e o arquivo é ajustado à
    /// mão depois (o every_preset_has_both_readable_palettes confere)
    #[test]
    #[ignore]
    fn dump_presets() {
        let json = |p: &TerminalPalette| {
            serde_json::json!({
                "background": p.background, "foreground": p.foreground, "cursor": p.cursor, "cursor_text": p.cursor_text,
                "selection_background": p.selection_background, "selection_foreground": p.selection_foreground,
                "ansi": p.ansi,
            })
        };
        let mut all: Vec<(&str, &str)> = vec![("default", DEFAULT_ACCENT)];
        all.extend(PAPIRUS_COLORS.iter().copied());
        let presets: Vec<_> = all
            .iter()
            .map(|(name, accent)| serde_json::json!({"name": name, "accent": accent, "dark": json(&generate(true, accent)), "light": json(&generate(false, accent))}))
            .collect();
        let out = serde_json::to_string_pretty(&serde_json::json!({"version": PRESETS_VERSION, "presets": presets})).unwrap();
        std::fs::write(std::env::var("PALETTE_DUMP").unwrap(), out + "\n").unwrap();
    }

    /// O arquivo de referência das duas versões: o generate de cada destaque dele, nos dois estilos. O
    /// tests/test_terminal_palette.py confere o do Python contra o mesmo arquivo. Gerado por
    /// `PALETTE_GOLDEN=<arquivo> cargo test -p swaydesk-theme --lib dump_golden -- --ignored`
    const GOLDEN_JSON: &str = include_str!("../testdata/terminal-palette-golden.json");

    fn palette_json(p: &TerminalPalette) -> serde_json::Value {
        serde_json::json!({
            "background": p.background, "foreground": p.foreground, "cursor": p.cursor, "cursor_text": p.cursor_text,
            "selection_background": p.selection_background, "selection_foreground": p.selection_foreground,
            "ansi": p.ansi,
        })
    }

    #[test]
    fn the_generator_matches_the_golden_file() {
        let data: serde_json::Value = serde_json::from_str(GOLDEN_JSON).unwrap();
        let cases = data["cases"].as_array().unwrap();
        assert!(cases.len() > 50);
        for case in cases {
            let accent = case["accent"].as_str().unwrap();
            assert_eq!(palette_json(&generate(true, accent)), case["dark"], "{accent} dark");
            assert_eq!(palette_json(&generate(false, accent)), case["light"], "{accent} light");
        }
    }

    #[test]
    #[ignore]
    fn dump_golden() {
        let mut accents: Vec<String> = vec![DEFAULT_ACCENT.into()];
        accents.extend(PAPIRUS_COLORS.iter().map(|(_, c)| c.to_string()));
        for l in [0.35, 0.65, 0.92] {
            for c in [0.03, 0.16, 0.25] {
                for h in (0..360).step_by(60) {
                    accents.push(oklch_to_hex(l, c, h as f64));
                }
            }
        }
        for v in ["#000000", "#ffffff", "#808080", "#3c3c3c", "#d8d8d8", "#ff0000", "#00ff00", "#0000ff", "#ffff00"] {
            accents.push(v.into());
        }
        let cases: Vec<_> = accents
            .iter()
            .map(|a| serde_json::json!({"accent": a, "dark": palette_json(&generate(true, a)), "light": palette_json(&generate(false, a))}))
            .collect();
        let out = serde_json::to_string_pretty(&serde_json::json!({"cases": cases})).unwrap();
        std::fs::write(std::env::var("PALETTE_GOLDEN").unwrap(), out + "\n").unwrap();
    }

    // O arquivo tem versão: um formato novo não é lido como o velho
    #[test]
    fn the_presets_file_has_its_version() {
        let data: serde_json::Value = serde_json::from_str(PRESETS_JSON).unwrap();
        assert_eq!(data["version"], 1);
    }
}
