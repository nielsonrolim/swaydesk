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
    ("fg", "#dadada"), // o texto dos painéis
    ("fg-strong", "#ffffff"), // os títulos e o texto de um botão ou link com o mouse em cima
    ("fg-field", "#e8e8e8"), // o texto digitado num campo
    ("line", "rgba(255, 255, 255, 0.06)"), // a borda dos cartões, menus e campos
    ("fill", "#dadada"), // as barras cheias e os botões dos sliders e interruptores
    ("on-fill", "#ffffff"), // o texto sobre um preenchimento forte (aviso, perigo, dica): igual nos dois
    ("urgent-text", "#dadada"), // o número da área urgente na barra: no escuro, o cinza de sempre
    ("line-strong", "rgba(255, 255, 255, 0.08)"), // os separadores
    ("wash", "rgba(255, 255, 255, 0.06)"), // um realce leve: separador da dock, bloco do workspace
    ("wash-hover", "rgba(255, 255, 255, 0.12)"), // um botão secundário com o mouse em cima
    ("well", "rgba(0, 0, 0, 0.25)"), // um rebaixo: a tecla no menu de sessão
    ("fill-strong", "#ffffff"), // a barra do brilho no OSD
    ("focus-ring", "rgba(255, 255, 255, 0.5)"), // o contorno do botão focado no menu de sessão
    ("shadow-panel", "rgba(0, 0, 0, 0.5)"), // a sombra dos cartões
    ("undershoot", "rgba(218, 218, 218, 0.14)"), // o aviso de que há mais abaixo, na gaveta
    ("edge", "rgba(255, 255, 255, 0.06)"), // a borda por fora de um painel: num claro, mais forte
    ("edge-bare", "transparent"), // a de um painel que no escuro não tem borda (a dock)
    ("knob", "#dadada"), // o botão dos sliders e dos interruptores
    ("knob-edge", "transparent"), // o contorno dele
    ("knob-off", "#8a8a8f"), // o do interruptor desligado da captura; no escuro é o dim-card (alias)
    ("switch-track", "#38383d"), // o trilho dele; no escuro é o bg-card (alias)
    ("pale-filter", "none"), // o ícone de bandeja quase branco: num claro, escurecido
    ("emoji-filter", "none"), // o emoji do tempo: num claro, escurecido (a nuvem é quase branca)
];

/// Os valores de partida num fundo claro, para o que não sai do próprio fundo. Os textos da lista LIGHTENED ainda
/// escurecem até o contraste.
const ON_LIGHT: &[(&str, &str)] = &[
    ("fg", "#303030"),
    ("fg-strong", "#101010"),
    ("fg-field", "#202020"),
    ("line", "rgba(0, 0, 0, 0.10)"),
    ("fill", "#505055"),
    ("line-strong", "rgba(0, 0, 0, 0.12)"),
    ("wash", "rgba(0, 0, 0, 0.05)"),
    ("wash-hover", "rgba(0, 0, 0, 0.08)"),
    ("well", "rgba(0, 0, 0, 0.08)"),
    ("fill-strong", "#202020"),
    ("focus-ring", "rgba(0, 0, 0, 0.45)"),
    ("shadow-panel", "rgba(0, 0, 0, 0.25)"),
    ("undershoot", "rgba(0, 0, 0, 0.10)"),
    ("edge", "rgba(0, 0, 0, 0.24)"),
    ("edge-bare", "rgba(0, 0, 0, 0.24)"),
    ("knob", "#ffffff"),
    ("knob-edge", "rgba(0, 0, 0, 0.30)"),
    ("knob-off", "#ffffff"),
    ("fg-card", "#303030"),
    ("fg-hover", "#101010"),
    ("soft-card", "#55555a"),
    ("faint", "#b4b4b9"),
    ("faint-card", "#b8b8bd"),
    // Escurecidos até 4,5:1, o laranja e o vermelho do escuro ficam quase iguais: o aviso vira âmbar
    ("warn", "#9c6500"),
    ("warn-card", "#9c6500"),
    ("danger", "#c4121c"),
    ("danger-hover", "#c4121c"),
    ("pale-filter", "brightness(0.2)"),
    ("emoji-filter", "brightness(0.65)"),
    ("urgent-text", "#ffffff"),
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

/// O alfa de cada fundo sobre o painel, de branco num fundo escuro e de preto num claro: com o component_opacity, os
/// cartões são um tom translúcido, sempre mais afastado do fundo que o painel. No escuro com 100%, o CARD e o HOVER dão
/// os cinzas de sempre (#38383d e #4c4c50).
pub const PANEL: f64 = 0.0;
pub const CARD: f64 = 0.048;
pub const HOVER: f64 = 0.144;
/// O botão com o mouse em cima (branco a 12%) dentro de uma linha com o mouse em cima
const HOVER_TWICE: f64 = 1.0 - (1.0 - HOVER) * (1.0 - 0.12);
/// O que falta sobre um cartão (que já tem o CARD) para dar o HOVER
const HOVER_ON_CARD: f64 = (HOVER - CARD) / (1.0 - CARD);

/// Num fundo claro os cartões são brancos (decisão do usuário, 25/12), e o painel fica cinza o bastante para eles se
/// destacarem: este contraste com o branco, que um tema de fundo branco não daria.
const CARD_APART: f64 = 1.12;
/// Os cinzas de um fundo claro, de preto sobre o painel: o mouse em cima, o trilho, o botão de ação e ele com o mouse
const LIGHT_HOVER: f64 = 0.08;
const LIGHT_ACTION: f64 = 0.045;
const LIGHT_ACTION_HOVER: f64 = 0.12;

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
    /// Se o fundo é claro: tão longe do preto quanto um fundo escuro é do branco. Um meio-tom fica com o visual escuro.
    pub fn light(self) -> bool {
        (luminance(self.base.map(f64::from)) + 0.05) / 0.05 >= crate::gtk_theme::DARK_ENOUGH
    }

    /// A opacidade com que se calculam os textos sem o component_opacity: num claro, a da barra e da dock (90%), o
    /// pior caso; num escuro, o painel opaco, como sempre.
    fn plain_opacity(self) -> u8 {
        if self.light() { 90 } else { 100 }
    }

    /// O contraste pedido a um texto: num claro, o de texto normal também para os estados e as cores (com 3 para 1 eles
    /// ficavam fracos), e o de estado para o apagado de propósito (com menos, ele sumia no cartão branco).
    fn minimum(self, dark: f64) -> f64 {
        match (self.light(), dark >= STATE) {
            (false, _) => dark,
            (true, true) => TEXT,
            (true, false) => STATE,
        }
    }

    /// A cor do painel: a do tema; num claro, escurecida até os cartões brancos se destacarem dela.
    pub fn surface(self) -> [u8; 3] {
        let mut color = self.base;
        while self.light() && 1.05 / (luminance(color.map(f64::from)) + 0.05) < CARD_APART {
            color = color.map(|v| v.saturating_sub(1));
        }
        color
    }

    fn value(self, name: &str) -> Option<Cow<'static, str>> {
        // Os que são outro token num dos dois: assim acompanham o tema e o component_opacity
        match name {
            "knob-off" if !self.light() => return self.value("dim-card"),
            "switch-track" => return self.value(if self.light() { "bg-trough" } else { "bg-card" }),
            _ => {}
        }
        let (_, mut value) = TOKENS.iter().find(|(token, _)| *token == name)?;
        if self.light() {
            value = ON_LIGHT.iter().find(|(token, _)| *token == name).map_or(value, |(_, on_light)| on_light);
        }
        if self.square && name.starts_with("r-") {
            return Some("0".into());
        }
        if self.light() {
            match name {
                "bg-card" => return Some("#ffffff".into()),
                "bg-hover" | "bg-hover-card" | "bg-trough" => return Some(self.tint(LIGHT_HOVER).into()),
                "bg-action" => return Some(self.tint(LIGHT_ACTION).into()),
                "bg-action-hover" => return Some(self.tint(LIGHT_ACTION_HOVER).into()),
                _ => {}
            }
        }
        let value = self.themed(name, value);
        let lightened = LIGHTENED.iter().find(|(token, ..)| *token == name);
        let Some(opacity) = self.opacity else {
            // O texto com o mouse em cima também fica sobre o botão de ação de uma notificação, o fundo mais claro
            if name == "fg-hover" && self.base != BASE {
                return Some(self.readable(&value, self.plain_opacity(), ACTION_HOVER, TEXT).into());
            }
            return Some(match lightened {
                // Um fundo mais claro que o de sempre: o texto apagado sobe até o contraste
                Some((_, over, minimum)) if self.base != BASE => {
                    self.readable(&value, self.plain_opacity(), *over, self.minimum(*minimum)).into()
                }
                _ => value,
            });
        };
        if let Some((_, over, minimum)) = lightened {
            return Some(self.readable(&value, opacity, *over, self.minimum(*minimum)).into());
        }
        Some(match name {
            _ if TRANSLUCENT.contains(&name) => self.panel(opacity).into(),
            // Fica sobre o painel da grade, com o alfa dele: somado, faria uma faixa
            "bg-grid-status" => "transparent".into(),
            "bg-card" => self.ink(CARD).into(),
            "bg-hover" => self.ink(HOVER).into(),
            "bg-hover-card" => self.ink(HOVER_ON_CARD).into(),
            // Sobre uma linha com o mouse em cima: um tom a menos, para o texto continuar legível
            "bg-action" => self.ink(0.04).into(),
            "bg-action-hover" => "rgba(0, 0, 0, 0.08)".into(),
            "bg-trough" if self.base != BASE => self.ink(CARD).into(),
            "fg-hover" if self.light() => "#000000".into(),
            "fg-hover" => "#ffffff".into(),
            _ => value,
        })
    }

    /// O valor do token sobre o fundo do tema; no BASE, o escrito na tabela.
    fn themed(self, name: &str, value: &'static str) -> Cow<'static, str> {
        // O login roda com outro usuário; o bloqueio fica sobre o papel de parede, com o texto claro
        if self.base == BASE || name == "bg-greeter" || (name == "bg-lock-media" && self.light()) {
            return value.into();
        }
        match name {
            // O trilho é mais escuro que o painel no BASE; num fundo escuro, mais escuro ainda sumiria
            "bg-card" | "bg-trough" => self.tint(CARD).into(),
            "bg-hover" | "bg-hover-card" | "bg-action" => self.tint(HOVER).into(),
            "bg-action-hover" => self.tint(ACTION_HOVER).into(),
            _ => {
                let [r, g, b] = self.surface();
                value.replace("#2e2e33", &self.tint(PANEL)).replace("46, 46, 51", &format!("{r}, {g}, {b}")).into()
            }
        }
    }

    /// A cor que os cartões e o mouse em cima somam ao fundo, um nível por canal: branco num escuro, preto num claro.
    fn ink_level(self) -> f64 {
        if self.light() { 0.0 } else { 255.0 }
    }

    fn ink(self, alpha: f64) -> String {
        let v = self.ink_level() as u8;
        format!("rgba({v}, {v}, {v}, {alpha:.3})")
    }

    /// O fundo com a tinta por cima, com o alfa dado.
    fn tint(self, alpha: f64) -> String {
        let surface = self.surface();
        let [r, g, b]: [u8; 3] =
            std::array::from_fn(|i| (f64::from(surface[i]) * (1.0 - alpha) + self.ink_level() * alpha).round() as u8);
        format!("#{r:02x}{g:02x}{b:02x}")
    }

    /// O fundo dos painéis com a opacidade dada (em %), para um fundo do CSS.
    pub fn panel(self, opacity: u8) -> String {
        let [r, g, b] = self.surface();
        format!("rgba({r}, {g}, {b}, {}.{:02})", opacity / 100, opacity % 100)
    }

    /// A luminância do fundo: o painel com a opacidade dada sobre o pior papel de parede (branco num fundo escuro, preto
    /// num claro) e, sobre ele, a tinta com o alfa `over`.
    fn behind(self, opacity: u8, over: f64) -> f64 {
        let alpha = f64::from(opacity) / 100.0;
        let wallpaper = self.ink_level(); // num escuro, o branco; num claro, o preto
        let mixed = self.surface().map(|v| f64::from(v) * alpha + wallpaper * (1.0 - alpha));
        luminance(std::array::from_fn(|i| mixed[i] * (1.0 - over) + self.ink_level() * over))
    }

    /// A cor, clareada (num fundo claro, escurecida) só até o contraste pedido com o fundo: um cinza anda junto nos três
    /// canais; uma cor se mistura com branco ou preto (a que separa melhor o aviso do perigo). Sem como chegar lá, o
    /// branco ou o preto.
    fn readable(self, color: &str, opacity: u8, over: f64, minimum: f64) -> String {
        let from = channels(color);
        let behind = self.behind(opacity, over);
        let grey = from[0] == from[1];
        let to = self.ink_level();
        for step in 0..=255u8 {
            let step = f64::from(step);
            let [r, g, b] = from.map(|v| {
                if grey {
                    if to > v { (v + step).min(to) } else { (v - step).max(to) }
                } else {
                    (v + (to - v) * step / 255.0).round()
                }
            });
            let text = luminance([r, g, b]) + 0.05;
            let ratio = if self.light() { (behind + 0.05) / text } else { text / (behind + 0.05) };
            if ratio >= minimum {
                return format!("#{:02x}{:02x}{:02x}", r as u8, g as u8, b as u8);
            }
        }
        if self.light() { "#000000".into() } else { "#ffffff".into() }
    }

    /// Uma cor de texto (#rrggbb, o destaque do usuário) sobre um fundo: com o component_opacity, clareada até o
    /// STATE; sem ele, ela mesma.
    pub fn colored_text(self, color: &str, over: f64) -> String {
        match self.opacity {
            Some(opacity) => self.readable(color, opacity, over, self.minimum(STATE)),
            None if self.base != BASE => self.readable(color, self.plain_opacity(), over, self.minimum(STATE)),
            None => color.into(),
        }
    }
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
    fn the_worst_wallpaper_is_white_behind_a_dark_panel_and_black_behind_a_light_one() {
        // 80% do fundo + 20% do papel de parede
        for (base, mixed) in [(BASE, "#58585c"), ([240, 240, 240], "#c0c0c0")] {
            let behind = Look { base, ..Look::default() }.behind(80, PANEL);
            assert!((behind - luminance(channels(mixed))).abs() < 0.002, "{base:?}: {behind}");
        }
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
    fn the_shared_text_and_line_tokens_are_the_dark_literals_of_always() {
        let names = "$fg|$fg-strong|$fg-field|$line|$fill|$on-fill|$line-strong|$wash|$wash-hover|$well|$fill-strong|\
                     $focus-ring|$shadow-panel|$undershoot";
        let dark = "#dadada|#ffffff|#e8e8e8|rgba(255, 255, 255, 0.06)|#dadada|#ffffff|rgba(255, 255, 255, 0.08)|\
                    rgba(255, 255, 255, 0.06)|rgba(255, 255, 255, 0.12)|rgba(0, 0, 0, 0.25)|#ffffff|\
                    rgba(255, 255, 255, 0.5)|rgba(0, 0, 0, 0.5)|rgba(218, 218, 218, 0.14)";
        for look in [Look::default(), over(ADW), at(80), Look { base: ADW, opacity: Some(90), square: true }] {
            assert_eq!(expand_for(names, look), dark, "{look:?}");
        }
    }

    /// Os fundos claros dos temas: o Adwaita, o Mint-Y e o branco
    const LIGHT: &[[u8; 3]] = &[[246, 245, 244], [240, 240, 240], [255, 255, 255]];

    /// O contraste de um texto escuro com o fundo claro (o pior caso: um papel de parede preto)
    fn on_light(color: &str, look: Look, over: f64) -> f64 {
        (look.behind(look.opacity.unwrap_or(90), over) + 0.05) / (luminance(channels(color)) + 0.05)
    }

    #[test]
    fn on_a_light_base_every_text_reaches_its_contrast() {
        let texts: &[(&str, f64, f64)] = &[
            ("fg", PANEL, TEXT), ("fg", CARD, TEXT), ("fg", HOVER, TEXT), ("fg-strong", HOVER, TEXT),
            ("fg-field", CARD, TEXT), ("fg-card", CARD, TEXT), ("fg-hover", HOVER, TEXT), ("dim", PANEL, TEXT),
            ("dim-card", CARD, TEXT), ("dim-hover", HOVER, TEXT), ("dim-state", PANEL, TEXT),
            ("soft-card", CARD, TEXT), ("warn", PANEL, TEXT), ("warn-card", CARD, TEXT),
            ("danger", PANEL, TEXT), ("danger-hover", HOVER_TWICE, TEXT), ("faint", PANEL, STATE),
            ("faint-card", CARD, STATE),
        ];
        for &base in LIGHT {
            for opacity in [None, Some(80), Some(90), Some(100)] {
                let look = Look { opacity, ..over(base) };
                for &(name, on, minimum) in texts {
                    let color = expand_for(&format!("${name}"), look);
                    assert!(on_light(&color, look, on) >= minimum, "{name} {color} {base:?} {opacity:?}");
                }
            }
        }
    }

    #[test]
    fn on_a_light_base_the_states_stay_apart() {
        let distance = |a: &str, b: &str| channels(a).iter().zip(channels(b)).map(|(x, y)| (x - y).powi(2)).sum::<f64>().sqrt();
        for &base in LIGHT {
            for opacity in [None, Some(80), Some(100)] {
                let look = Look { opacity, ..over(base) };
                let value = |name: &str| expand_for(&format!("${name}"), look);
                assert!(distance(&value("warn"), &value("danger")) > 40.0, "{base:?} {opacity:?}");
                for (grey, text, on) in [("dim-state", "fg", PANEL), ("dim-card", "fg-card", CARD)] {
                    let ratio = on_light(&value(text), look, on) / on_light(&value(grey), look, on);
                    assert!(ratio >= 1.45, "{grey} {base:?} {opacity:?}: {ratio:.2}");
                }
                // Apagado de propósito continua mais fraco que o secundário
                assert!(on_light(&value("faint"), look, PANEL) < on_light(&value("dim"), look, PANEL));
            }
        }
    }

    const OPACITIES: &[Option<u8>] = &[None, Some(80), Some(85), Some(90), Some(100)];

    fn against(a: &str, b: f64) -> f64 {
        let a = luminance(channels(a));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn on_a_light_base_the_cards_are_white_and_still_apart_from_the_panel() {
        for &base in LIGHT {
            for &opacity in OPACITIES {
                let look = Look { opacity, ..over(base) };
                assert_eq!(expand_for("$bg-card", look), "#ffffff", "{base:?} {opacity:?}");
                // O pior caso: atrás do painel translúcido, um papel de parede branco
                let alpha = f64::from(opacity.unwrap_or(90)) / 100.0;
                let panel = look.surface().map(|v| f64::from(v) * alpha + 255.0 * (1.0 - alpha));
                let ratio = against("#ffffff", luminance(panel));
                assert!(ratio >= 1.08, "{base:?} {opacity:?}: {ratio:.3}");
            }
        }
    }

    #[test]
    fn on_a_light_base_the_hover_is_a_light_grey_over_the_card_and_the_panel() {
        for &base in LIGHT {
            for &opacity in OPACITIES {
                let look = Look { opacity, ..over(base) };
                let panel = luminance(look.surface().map(f64::from));
                for name in ["bg-hover", "bg-hover-card", "bg-action-hover", "bg-trough"] {
                    let color = expand_for(&format!("${name}"), look);
                    let grey = channels(&color)[0];
                    assert!((200.0..=232.0).contains(&grey), "{name} {color} {base:?}");
                    assert!(against(&color, panel) >= 1.08, "{name} {color} {base:?}");
                    assert!(against(&expand_for("$fg-hover", look), luminance(channels(&color))) >= TEXT, "{name}");
                }
                // O botão de ação fica entre o cartão branco e o mouse em cima
                let action = luminance(channels(&expand_for("$bg-action", look)));
                assert!(action < 0.9 && action > luminance(channels(&expand_for("$bg-action-hover", look))));
            }
        }
    }

    #[test]
    fn on_a_light_base_the_muted_texts_read_on_a_white_card() {
        for &base in LIGHT {
            for &opacity in OPACITIES {
                let look = Look { opacity, ..over(base) };
                for (name, minimum) in [("faint-card", STATE), ("faint", STATE), ("dim-card", TEXT), ("soft-card", TEXT)] {
                    let color = expand_for(&format!("${name}"), look);
                    assert!(against(&color, 1.0) >= minimum, "{name} {color} {base:?} {opacity:?}");
                }
            }
        }
    }

    #[test]
    fn the_edges_and_knobs_change_nothing_on_a_dark_base() {
        for look in [Look::default(), over(ADW), at(80)] {
            assert_eq!(expand_for("$edge|$edge-bare|$knob|$knob-edge", look), "rgba(255, 255, 255, 0.06)|transparent|#dadada|transparent");
            // O botão do interruptor desligado e o trilho dele na captura são os de sempre
            assert_eq!(expand_for("$knob-off|$switch-track", look), expand_for("$dim-card|$bg-card", look));
        }
    }

    #[test]
    fn on_a_light_base_the_panels_have_an_edge_and_the_knobs_are_white() {
        for &base in LIGHT {
            let look = over(base);
            assert_eq!(expand_for("$knob|$knob-off", look), "#ffffff|#ffffff");
            assert_eq!(expand_for("$switch-track", look), expand_for("$bg-trough", look));
            for name in ["edge", "edge-bare", "knob-edge"] {
                // Preto translúcido sobre branco: a borda se vê numa janela clara
                let value = expand_for(&format!("${name}"), look);
                let alpha: f64 = value.trim_end_matches(')').rsplit(' ').next().unwrap().parse().unwrap();
                assert!(value.starts_with("rgba(0, 0, 0,"), "{value}");
                let grey = 255.0 * (1.0 - alpha);
                assert!(1.05 / (luminance([grey; 3]) + 0.05) >= 1.6, "{name} {value}");
            }
        }
    }

    #[test]
    fn on_a_light_base_the_lines_are_dark() {
        assert_eq!(expand_for("$line", over([240, 240, 240])), "rgba(0, 0, 0, 0.10)");
    }

    #[test]
    fn the_accent_as_text_reads_on_a_light_base() {
        for accent in ["#ffffff", "#f9bd30", "#199ca8", "#000000"] {
            for &base in LIGHT {
                for over_it in [PANEL, CARD, HOVER] {
                    let look = over(base);
                    let color = look.colored_text(accent, over_it);
                    assert!(on_light(&color, look, over_it) >= TEXT, "{accent} {color} {base:?}");
                }
            }
        }
    }

    #[test]
    fn the_login_and_the_lock_stay_dark_on_a_light_theme() {
        let names = "$bg-greeter|$bg-lock-media";
        assert_eq!(expand_for(names, over([246, 245, 244])), "rgba(46, 46, 51, 0.88)|rgba(46, 46, 51, 0.85)");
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
