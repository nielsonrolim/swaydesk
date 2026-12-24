//! Os tokens do design system: os cantos e os fundos dos componentes, num lugar só. O CSS os escreve como `$nome`, e
//! o expand os troca pelo valor antes de o GTK ler (o var() do CSS só existe do GTK 4.16 em diante). O
//! tests/test_design_tokens.py confere que nenhum componente os escreve à mão.

use std::borrow::Cow;

/// (nome, valor), com o visual de sempre. Um token por papel, mesmo com valores iguais: quem muda um não muda o outro.
/// O bg-greeter (com o fundo da tela de login) dá o cinza (43,44,49) que o greeter_up do tests/vm procura na tela.
pub const TOKENS: &[(&str, &str)] = &[
    ("r-panel", "12px"), // os painéis: popups, menus, cartões
    ("r-card", "18px"), // os cartões grandes: o do login, o do Identificar
    ("r-box", "10px"), // as caixas dentro de um painel
    ("r-control", "8px"), // os botões e campos
    ("r-item", "6px"), // o que fica dentro de um controle ou é menor que ele
    ("r-chip", "4px"), // as teclas desenhadas
    ("r-bar", "3px"), // as barras de progresso e de rolagem
    ("r-bar-thin", "2px"), // o trilho dos sliders
    ("r-pill", "999px"), // as etiquetas em pílula
    ("r-pill-button", "18px"), // os botões em pílula (mídia)
    ("r-flat", "12px"), // os botões de texto do login
    ("r-switch", "12px"), // o trilho do interruptor grande (captura)
    ("r-switch-small", "10px"), // o dos popups
    ("r-knob", "12px"), // o botão do interruptor grande
    ("r-knob-small", "8px"), // o dos popups
    ("bg-popup", "rgba(46, 46, 51, 0.97)"), // os popups, o OSD, o alternador
    ("bg-modal", "rgba(46, 46, 51, 0.98)"), // o menu de sessão e a captura
    ("bg-dock", "rgba(46, 46, 51, 0.90)"), // a dock
    ("bg-grid", "#2e2e33"), // a grade
    ("bg-grid-status", "#2e2e33"), // a linha de status da grade
    ("bg-menu", "#2e2e33"), // os menus e popovers
    ("bg-keycap", "#2e2e33"), // as teclas desenhadas
    ("bg-trough", "#26262a"), // o trilho das barras, dos sliders e dos interruptores
    ("bg-card", "#38383d"), // os cartões, botões e campos dentro de um painel
    ("bg-hover", "#4c4c50"), // o mouse em cima, direto no painel
    ("bg-hover-card", "#4c4c50"), // o mouse em cima, dentro de um cartão
    ("bg-action", "#4c4c50"), // os botões de ação de uma notificação
    ("bg-action-hover", "#5a5a5f"), // o mouse em cima deles
    ("bg-greeter", "rgba(46, 46, 51, 0.88)"), // o cartão do login
    ("bg-lock-media", "rgba(46, 46, 51, 0.85)"), // a mídia do bloqueio
    ("dim", "#8a8a8f"), // o texto secundário dos painéis
    ("dim-card", "#8a8a8f"), // o secundário dentro de um cartão
    ("dim-hover", "#8a8a8f"), // o secundário com o mouse em cima
    ("dim-state", "#8a8a8f"), // o cinza que diz um estado (mudo, desligado, workspace vazio)
    ("soft-card", "#b0b0b5"), // entre o dim-card e o texto (o fim de semana do calendário)
    ("faint-card", "#5c5c62"), // apagado de propósito, num cartão
    ("faint", "#5a5a5f"), // apagado de propósito, no painel
    ("fg-card", "#dadada"), // o texto dentro de um cartão
    ("fg-hover", "#dadada"), // o texto com o mouse em cima
    ("warn", "#f27835"), // o aviso como texto, no painel
    ("warn-card", "#f27835"), // num cartão
    ("danger", "#fc4138"), // o perigo como texto, no painel
    ("danger-hover", "#fc4138"), // num botão com o mouse em cima, dentro de uma linha com o mouse em cima
    ("window-control", "8px"), // os campos das janelas de app, que não seguem o corners
];

/// Os fundos que o component_opacity muda: todos do mesmo cinza. A tecla desenhada fica dentro de um painel; o login e
/// o bloqueio ficam de fora.
const TRANSLUCENT: &[&str] = &["bg-popup", "bg-modal", "bg-dock", "bg-grid", "bg-menu"];

/// O visual que a config pede (Config::look); o padrão é o de sempre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    /// O corners = "square": cada canto da tabela vira 0 (os círculos não estão nela)
    pub square: bool,
    /// O component_opacity (80 a 100); None: cada fundo com a opacidade de sempre
    pub opacity: Option<u8>,
    /// O fundo dos componentes: o do tema GTK escuro (gtk_theme::base) ou o BASE
    pub base: [u8; 3],
}

/// O fundo de sempre (o do Mint-Y escuro): o de um tema claro ou sem cor legível.
pub const BASE: [u8; 3] = [46, 46, 51];

impl Default for Look {
    fn default() -> Look {
        Look { square: false, opacity: None, base: BASE }
    }
}

/// O branco sobre o painel, com o alfa de cada fundo: com o component_opacity, os cartões são um tom claro translúcido,
/// sempre mais claro que o painel. Com 100%, o CARD e o HOVER dão os cinzas de sempre (#38383d e #4c4c50).
pub const PANEL: f64 = 0.0;
pub const CARD: f64 = 0.048;
pub const HOVER: f64 = 0.144;
/// O botão com o mouse em cima (branco a 12%) dentro de uma linha com o mouse em cima
const HOVER_TWICE: f64 = 1.0 - (1.0 - HOVER) * (1.0 - 0.12);
/// O que falta sobre um cartão (que já tem o CARD) para dar o HOVER
const HOVER_ON_CARD: f64 = (HOVER - CARD) / (1.0 - CARD);

/// O botão de ação de uma notificação com o mouse em cima, num fundo de outro tema
const ACTION_HOVER: f64 = 0.211;

/// O contraste mínimo (WCAG) do texto normal e do secundário no painel.
pub const TEXT: f64 = 4.5;
/// O dos cinzas de estado, do texto colorido e do secundário nos cartões: clareá-los mais os deixaria iguais entre si.
pub const STATE: f64 = 3.0;

/// Os textos que o component_opacity clareia: (token, fundo, contraste mínimo com um papel de parede branco atrás).
const LIGHTENED: &[(&str, f64, f64)] = &[
    ("dim", PANEL, TEXT),
    ("dim-card", CARD, STATE),
    ("dim-hover", HOVER, STATE),
    ("dim-state", PANEL, STATE),
    ("soft-card", CARD, STATE),
    ("fg-card", CARD, TEXT),
    ("warn", PANEL, STATE),
    ("warn-card", CARD, STATE),
    ("danger", PANEL, STATE),
    ("danger-hover", HOVER_TWICE, STATE),
    // Apagados de propósito: o contraste que têm hoje com o fundo opaco, para não sumirem
    ("faint", PANEL, 1.96),
    ("faint-card", CARD, 1.75),
];

impl Look {
    fn value(self, name: &str) -> Option<Cow<'static, str>> {
        let (_, value) = TOKENS.iter().find(|(token, _)| *token == name)?;
        if self.square && name.starts_with("r-") {
            return Some("0".into());
        }
        let value = self.themed(name, value);
        let lightened = LIGHTENED.iter().find(|(token, ..)| *token == name);
        let Some(opacity) = self.opacity else {
            // O texto com o mouse em cima também fica sobre o botão de ação de uma notificação, o fundo mais claro
            if name == "fg-hover" && self.base != BASE {
                return Some(self.readable(&value, 100, ACTION_HOVER, TEXT).into());
            }
            return Some(match lightened {
                // Um fundo mais claro que o de sempre: o texto apagado sobe até o contraste
                Some((_, over, minimum)) if self.base != BASE => self.readable(&value, 100, *over, *minimum).into(),
                _ => value,
            });
        };
        if let Some((_, over, minimum)) = lightened {
            return Some(self.readable(&value, opacity, *over, *minimum).into());
        }
        Some(match name {
            _ if TRANSLUCENT.contains(&name) => self.panel(opacity).into(),
            // Fica sobre o painel da grade, com o alfa dele: somado, faria uma faixa
            "bg-grid-status" => "transparent".into(),
            "bg-card" => white(CARD).into(),
            "bg-hover" => white(HOVER).into(),
            "bg-hover-card" => white(HOVER_ON_CARD).into(),
            // Sobre uma linha com o mouse em cima: um tom a menos, para o texto branco continuar legível
            "bg-action" => white(0.04).into(),
            "bg-action-hover" => "rgba(0, 0, 0, 0.08)".into(),
            "bg-trough" if self.base != BASE => white(CARD).into(),
            "fg-hover" => "#ffffff".into(),
            _ => value,
        })
    }

    /// O valor do token sobre o fundo do tema; no BASE, o escrito na tabela.
    fn themed(self, name: &str, value: &'static str) -> Cow<'static, str> {
        // O login roda com outro usuário
        if self.base == BASE || name == "bg-greeter" {
            return value.into();
        }
        match name {
            // O trilho é mais escuro que o painel no BASE; num fundo escuro, mais escuro ainda sumiria
            "bg-card" | "bg-trough" => self.tint(CARD).into(),
            "bg-hover" | "bg-hover-card" | "bg-action" => self.tint(HOVER).into(),
            "bg-action-hover" => self.tint(ACTION_HOVER).into(),
            _ => {
                let [r, g, b] = self.base;
                value.replace("#2e2e33", &self.tint(PANEL)).replace("46, 46, 51", &format!("{r}, {g}, {b}")).into()
            }
        }
    }

    /// A cor que os cartões e o mouse em cima somam ao fundo: branco, num fundo escuro (o único por ora).
    const INK: [f64; 3] = [255.0, 255.0, 255.0];

    /// O fundo com o INK por cima, com o alfa dado.
    fn tint(self, alpha: f64) -> String {
        let [r, g, b]: [u8; 3] =
            std::array::from_fn(|i| (f64::from(self.base[i]) * (1.0 - alpha) + Self::INK[i] * alpha).round() as u8);
        format!("#{r:02x}{g:02x}{b:02x}")
    }

    /// O fundo dos painéis com a opacidade dada (em %), para um fundo do CSS.
    pub fn panel(self, opacity: u8) -> String {
        let [r, g, b] = self.base;
        format!("rgba({r}, {g}, {b}, {}.{:02})", opacity / 100, opacity % 100)
    }

    /// A luminância do fundo: o painel com a opacidade dada sobre um papel de parede branco (o pior caso) e, sobre
    /// ele, o INK com o alfa `over`.
    fn behind(self, opacity: u8, over: f64) -> f64 {
        let alpha = f64::from(opacity) / 100.0;
        let on_white = self.base.map(|v| f64::from(v) * alpha + 255.0 * (1.0 - alpha));
        luminance(std::array::from_fn(|i| on_white[i] * (1.0 - over) + Self::INK[i] * over))
    }

    /// A cor, clareada só até o contraste pedido com o fundo: um cinza anda junto nos três canais; uma cor se mistura
    /// com branco (a que separa melhor o aviso do perigo). Sem como chegar lá, o branco.
    fn readable(self, color: &str, opacity: u8, over: f64, minimum: f64) -> String {
        let from = channels(color);
        let behind = self.behind(opacity, over);
        let grey = from[0] == from[1];
        for step in 0..=255u8 {
            let step = f64::from(step);
            let [r, g, b] =
                from.map(|v| if grey { (v + step).min(255.0) } else { (v + (255.0 - v) * step / 255.0).round() });
            if (luminance([r, g, b]) + 0.05) / (behind + 0.05) >= minimum {
                return format!("#{:02x}{:02x}{:02x}", r as u8, g as u8, b as u8);
            }
        }
        "#ffffff".into()
    }

    /// Uma cor de texto (#rrggbb, o destaque do usuário) sobre um fundo: com o component_opacity, clareada até o
    /// STATE; sem ele, ela mesma.
    pub fn colored_text(self, color: &str, over: f64) -> String {
        match self.opacity {
            Some(opacity) => self.readable(color, opacity, over, STATE),
            None if self.base != BASE => self.readable(color, 100, over, STATE),
            None => color.into(),
        }
    }
}

fn white(alpha: f64) -> String {
    format!("rgba(255, 255, 255, {alpha:.3})")
}

fn channels(color: &str) -> [f64; 3] {
    crate::config::channels(color).map(f64::from)
}

fn luminance(color: [f64; 3]) -> f64 {
    let [r, g, b] = color.map(|v| {
        let v = v / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// O expand_for com o visual de sempre: a tela de login e o CSS sem cantos.
pub fn expand(css: &str) -> String {
    expand_for(css, Look::default())
}

/// O CSS com cada `$nome` da tabela trocado pelo valor. Um `$` de outra coisa fica como está.
pub fn expand_for(css: &str, look: Look) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(at) = rest.find('$') {
        out.push_str(&rest[..at]);
        let name = &rest[at + 1..];
        let end = name.find(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')).unwrap_or(name.len());
        match look.value(&name[..end]) {
            Some(value) => out.push_str(&value),
            None => out.push_str(&rest[at..at + 1 + end]),
        }
        rest = &name[end..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_marker_becomes_its_value() {
        assert_eq!(expand("a { border-radius: $r-panel; }"), "a { border-radius: 12px; }");
    }

    #[test]
    fn a_name_that_starts_like_another_is_not_cut() {
        assert_eq!(expand("$r-bar $r-bar-thin;"), "3px 2px;");
    }

    #[test]
    fn square_zeroes_every_corner_and_nothing_else() {
        let square = Look { square: true, ..Look::default() };
        for (name, value) in TOKENS {
            let expected = if name.starts_with("r-") { "0" } else { value };
            assert_eq!(expand_for(&format!("${name};"), square), format!("{expected};"));
            assert_eq!(expand_for(&format!("${name};"), Look::default()), format!("{value};"));
        }
        assert_eq!(expand_for("a { border-radius: 48px; }", square), "a { border-radius: 48px; }");
    }

    const PANELS: &[&str] = &["bg-popup", "bg-modal", "bg-dock", "bg-grid", "bg-menu"];

    fn at(opacity: u8) -> Look {
        Look { opacity: Some(opacity), ..Look::default() }
    }

    fn contrast(color: &str, opacity: u8, over: f64) -> f64 {
        (luminance(channels(color)) + 0.05) / (Look::default().behind(opacity, over) + 0.05)
    }

    #[test]
    fn opacity_never_touches_the_corners_the_login_or_the_lock() {
        for (name, value) in TOKENS {
            if name.starts_with("r-") || ["bg-keycap", "bg-greeter", "bg-lock-media", "window-control"].contains(name) {
                assert_eq!(expand_for(&format!("${name};"), at(85)), format!("{value};"));
            }
            if PANELS.contains(name) {
                assert_eq!(expand_for(&format!("${name};"), at(85)), "rgba(46, 46, 51, 0.85);");
            }
        }
        // Fica sobre o painel da grade: o alfa somado faria uma faixa mais escura
        assert_eq!(expand_for("$bg-grid-status", at(85)), "transparent");
        assert_eq!(expand_for("$bg-dock;", at(100)), "rgba(46, 46, 51, 1.00);");
    }

    #[test]
    fn the_cards_are_lighter_than_the_panel_and_at_100_the_greys_of_always() {
        assert_eq!(expand_for("$bg-card $bg-hover", at(80)), "rgba(255, 255, 255, 0.048) rgba(255, 255, 255, 0.144)");
        assert_eq!(expand("$bg-card $bg-hover $bg-hover-card"), "#38383d #4c4c50 #4c4c50");
        for (over, color) in [(CARD, "#38383d"), (HOVER, "#4c4c50")] {
            // 100%: o mesmo cinza, a menos de um nível por canal
            assert!((Look::default().behind(100, over) - luminance(channels(color))).abs() < 0.002, "{color}");
        }
        // O do mouse em cima, posto sobre o cartão, dá o mesmo que direto no painel
        assert!((1.0 - (1.0 - CARD) * (1.0 - HOVER_ON_CARD) - HOVER).abs() < 1e-9);
    }

    #[test]
    fn every_lightened_text_reaches_its_contrast_over_white() {
        // O pior caso: um papel de parede branco
        for opacity in 80..=100u8 {
            for (name, over, minimum) in LIGHTENED {
                let color = expand_for(&format!("${name}"), at(opacity));
                assert!(contrast(&color, opacity, *over) >= *minimum, "{name} {color} at {opacity}%");
            }
            // O texto normal no painel e o branco com o mouse em cima não precisam de token
            assert!(contrast("#dadada", opacity, PANEL) >= TEXT, "{opacity}%");
            assert!(contrast(&expand_for("$fg-hover", at(opacity)), opacity, HOVER) >= TEXT, "{opacity}%");
        }
        let names = "$dim $dim-card $soft-card $warn $danger $fg-card $faint";
        assert_eq!(expand(names), "#8a8a8f #8a8a8f #b0b0b5 #f27835 #fc4138 #dadada #5a5a5f");
    }

    #[test]
    fn a_color_already_readable_is_kept() {
        let names = "$warn $danger $dim-card $dim-state $faint";
        assert_eq!(expand_for(names, at(100)), "#f27835 #fc4138 #8a8a8f #8a8a8f #5a5a5f");
        assert_eq!(expand_for("$warn", at(90)), "#f27835");
    }

    #[test]
    fn the_states_stay_apart() {
        let distance = |a: &str, b: &str| channels(a).iter().zip(channels(b)).map(|(x, y)| (x - y).powi(2)).sum::<f64>().sqrt();
        for opacity in 80..=100u8 {
            let value = |name: &str| expand_for(&format!("${name}"), at(opacity));
            // Aviso e perigo; o cinza de estado e o texto normal; o secundário e o texto de um cartão
            assert!(distance(&value("warn"), &value("danger")) > 40.0, "{opacity}%");
            for (grey, text, over) in [("dim-state", "#dadada".to_string(), PANEL), ("dim-card", value("fg-card"), CARD)] {
                let ratio = contrast(&text, opacity, over) / contrast(&value(grey), opacity, over);
                assert!(ratio >= 1.45, "{grey} at {opacity}%: {ratio:.2}");
            }
            // O soft-card nunca fica mais escuro que o dim-card
            assert!(luminance(channels(&value("soft-card"))) >= luminance(channels(&value("dim-card"))));
        }
    }

    #[test]
    fn the_accent_as_text_reaches_3_to_1_whatever_it_is() {
        let accents = crate::config::PAPIRUS_COLORS.iter().map(|(_, color)| *color);
        for accent in accents.chain([crate::config::DEFAULT_ACCENT, "#000000", "#ffffff", "#0000ff"]) {
            assert_eq!(Look::default().colored_text(accent, CARD), accent);
            for opacity in 80..=100u8 {
                for over in [PANEL, CARD, HOVER] {
                    let color = at(opacity).colored_text(accent, over);
                    assert!(contrast(&color, opacity, over) >= STATE, "{accent} {color} at {opacity}%");
                }
            }
        }
    }

    #[test]
    fn text_without_a_known_marker_is_untouched() {
        for text in ["a { color: @accent; }", "$", "$nope;", "5$", "$R-PANEL", "", "é $ç"] {
            assert_eq!(expand(text), text);
        }
    }


    fn over(base: [u8; 3]) -> Look {
        Look { base, ..Look::default() }
    }

    const ADW: [u8; 3] = [34, 34, 38];

    #[test]
    fn the_backgrounds_come_from_the_base() {
        let css = "$bg-grid $bg-menu $bg-grid-status $bg-keycap $bg-dock $bg-lock-media";
        let adw = "#222226 #222226 #222226 #222226 rgba(34, 34, 38, 0.90) rgba(34, 34, 38, 0.85)";
        assert_eq!(expand_for(css, over(ADW)), adw);
        // O login roda com outro usuário: fica como está
        assert_eq!(expand_for("$bg-greeter", over(ADW)), "rgba(46, 46, 51, 0.88)");
        assert_eq!(expand_for("$bg-dock", Look { opacity: Some(85), ..over(ADW) }), "rgba(34, 34, 38, 0.85)");
    }

    #[test]
    fn the_cards_the_hover_and_the_trough_follow_the_base() {
        assert_eq!(expand_for("$bg-card $bg-hover $bg-action-hover", over(ADW)), "#2d2d30 #424245 #515154");
        // No fundo de sempre, os cinzas escritos; o trilho é mais escuro que o painel
        assert_eq!(expand("$bg-card $bg-action-hover $bg-trough"), "#38383d #5a5a5f #26262a");
        // Num fundo mais escuro, um trilho ainda mais escuro sumiria: fica mais claro, como um cartão
        assert_eq!(expand_for("$bg-trough", over(ADW)), "#2d2d30");
    }

    #[test]
    fn on_a_lighter_base_the_texts_keep_their_contrast() {
        let base = [0x38, 0x3c, 0x4a];
        for (token, on, minimum) in [("dim", PANEL, TEXT), ("dim-card", CARD, STATE), ("warn", PANEL, STATE)] {
            let color = expand_for(&format!("${token}"), over(base));
            let ratio = (luminance(channels(&color)) + 0.05) / (over(base).behind(100, on) + 0.05);
            assert!(ratio >= minimum, "{token} {color}: {ratio}");
        }
        // No fundo de sempre, e num mais escuro, os de sempre
        for base in [BASE, ADW] {
            assert_eq!(expand_for("$dim $warn $danger", over(base)), "#8a8a8f #f27835 #fc4138", "{base:?}");
        }
    }

    #[test]
    fn on_a_themed_background_the_hover_text_reads_on_the_action_button() {
        // Arc-Dark: o #dadada sobre o botão de ação com o mouse em cima dava 4,15:1
        let look = Look { base: [56, 60, 74], ..Default::default() };
        let text = channels(&expand_for("$fg-hover", look));
        assert!((luminance(text) + 0.05) / (look.behind(100, 0.211) + 0.05) >= TEXT);
        assert_eq!(expand_for("$fg-hover", Look::default()), "#dadada");
    }
}
