//! O que a página promete e faz com a escolha: o resumo, o motivo, o que vai no Aplicar e os dois botões. Sem GTK,
//! para o teste em tabela; a página só mostra o que sai daqui.

use swaydesk_common::i18n::tr;
use swaydesk_theme::{fill, fill_one};

use crate::choice::{Action, Choice};

/// A escolha é o tema, a cor, o modo e os ícones em uso: `wanted` é o tema do config, `color` a cor em uso. O
/// destaque não entra: um que não é cor do Papirus (o padrão do config) deixaria o Aplicar e o Voltar ativos sem
/// nenhuma mudança escolhida. Com o modo, nem a cor: ela vem do papel de parede.
pub fn theme_applied(choice: &Choice, wanted: &str, color: &str, auto: bool, icons: &str) -> bool {
    let color = if auto { String::new() } else { color.to_string() };
    (Some(wanted.to_string()), color, auto, icons.to_string()) == choice.key() && choice.wanted_light().is_none()
}

/// O que o Aplicar leva do tema. Com mudanças nas seções (`pending`), só o que a pessoa mexeu: num Sway nunca
/// aplicado (ou com o tema do config não instalado), ligar um app de fora não troca o tema.
pub fn action(choice: &Choice, theme_applied: bool, pending: bool) -> Option<Action> {
    choice.action().filter(|_| !theme_applied && (!pending || choice.touched()))
}

/// As partes do "Será aplicado" e, quando a escolha da pessoa não pode ir, o motivo e o que fazer. `theme` são o
/// tema, os ícones e a cor; `sections`, o que as seções esperam. Só entra o que vai.
pub fn summary(choice: &Choice, theme_applied: bool, theme: Vec<String>, sections: Vec<String>) -> (Vec<String>, Option<String>) {
    let goes = choice.action().is_some() && (sections.is_empty() || action(choice, theme_applied, true).is_some());
    let mut parts = if goes { theme } else { Vec::new() };
    parts.extend(sections);
    if parts.is_empty() {
        parts.push(tr("(none)"));
    }
    let reason = (!theme_applied && choice.held()).then(|| match (&choice.family, &choice.other) {
        (Some(family), _) => fill(&tr("Not applied: %(theme)s has no %(style)s version. Choose another style or theme."), &[("theme", &family.name), ("style", &choice.style.label())]),
        (None, Some(name)) => fill_one(&tr("Not applied: %s is not installed. Choose another theme."), name),
        // Sem nenhum tema: a lista já diz o que instalar
        (None, None) => crate::page::empty_text(false),
    });
    (parts, reason)
}

/// Se o Aplicar e o Voltar ficam ativos. `partial` é uma cor digitada pela metade.
pub fn buttons(choice: &Choice, theme_applied: bool, pending: bool, partial: bool, applying: bool) -> (bool, bool) {
    let theme = !theme_applied && choice.action().is_some();
    let apply = !partial && !applying && (pending || theme);
    // Sem tema a mandar e sem nada mexido, não há para onde voltar
    let revert = !applying && (pending || (!theme_applied && (choice.touched() || theme)));
    (apply, revert)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::choice::Custom;
    use swaydesk_theme::families::{Family, Style, Variant};

    /// Como está o tema em uso.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum InUse {
        Installed,
        /// A família existe, o estilo dele não (o Adwaita-dark sem a pasta)
        NoStyle,
        /// Nem a família nem o tema
        Gone,
    }

    #[derive(Clone, Copy, Debug)]
    enum Saved {
        Swatch,
        Custom,
        Wallpaper,
    }

    #[derive(Clone, Copy, Debug)]
    struct Change {
        color: bool,
        icons: bool,
        component: bool,
    }

    const CUSTOM: &str = "#7a3b8f";

    fn loaded(in_use: InUse, saved: Saved) -> (Choice, &'static str, &'static str, bool) {
        let variant = |theme: &str, style| Variant { theme: theme.into(), style, accent: Some("#199ca8".into()), color: "teal".into() };
        let mut variants = vec![variant("Mint-Y", Style::Light)];
        if in_use == InUse::Installed {
            variants.push(variant("Mint-Y-Dark", Style::Dark));
        }
        let family = Family { name: "Mint-Y".into(), variants };
        let mut choice = Choice::new(vec![family], Vec::new(), &["teal".to_string(), "blue".to_string()]);
        let theme = if in_use == InUse::Gone { "Gone-Dark" } else { "Mint-Y-Dark" };
        let (color, auto) = match saved {
            Saved::Swatch => ("teal", false),
            Saved::Custom => {
                choice.custom = Some(Custom { accent: CUSTOM.into(), folders: "teal".into(), theme: None });
                (CUSTOM, false)
            }
            Saved::Wallpaper => {
                choice.wallpaper = Some(Some("teal"));
                ("teal", true)
            }
        };
        choice.load(theme, color, auto);
        choice.load_icons("Papirus");
        (choice, theme, color, auto)
    }

    #[test]
    fn every_state_of_the_theme_in_use_the_saved_color_and_the_change() {
        let changes = [
            Change { color: false, icons: false, component: false },
            Change { color: true, icons: false, component: false },
            Change { color: false, icons: true, component: false },
            Change { color: false, icons: false, component: true },
            Change { color: true, icons: false, component: true },
            Change { color: false, icons: true, component: true },
        ];
        for in_use in [InUse::Installed, InUse::NoStyle, InUse::Gone] {
            for saved in [Saved::Swatch, Saved::Custom, Saved::Wallpaper] {
                for change in changes {
                    check(in_use, saved, change);
                }
            }
        }
    }

    fn check(in_use: InUse, saved: Saved, change: Change) {
        let row = format!("{in_use:?} {saved:?} {change:?}");
        let (mut choice, theme, color, auto) = loaded(in_use, saved);
        if change.color {
            choice.pick_color("blue");
        }
        if change.icons {
            choice.icons = "Yaru".into();
        }
        let chosen = (choice.color.clone(), choice.icons.clone());
        let applied = theme_applied(&choice, theme, color, auto, "Papirus");
        let sections = if change.component { vec!["Components (1)".to_string()] } else { Vec::new() };
        let pending = change.component;
        let (parts, reason) = summary(&choice, applied, vec!["THEME".to_string()], sections);
        let (apply, revert) = buttons(&choice, applied, pending, false, false);
        let sent = action(&choice, applied, pending);

        let installed = in_use == InUse::Installed;
        let changed = change.color || change.icons;
        // O tema aparece no resumo só se vai (ou se é o em uso, sem nada esperando)
        let mut expected: Vec<&str> = Vec::new();
        if installed && (changed || !change.component) {
            expected.push("THEME");
        }
        if change.component {
            expected.push("Components (1)");
        }
        if expected.is_empty() {
            expected.push("(none)");
        }
        assert_eq!(parts, expected, "resumo: {row}");
        let why = match in_use {
            InUse::Installed => None,
            InUse::NoStyle => Some("Not applied: Mint-Y has no dark version. Choose another style or theme."),
            InUse::Gone => Some("Not applied: Gone-Dark is not installed. Choose another theme."),
        };
        assert_eq!(reason.as_deref(), why.filter(|_| changed), "motivo: {row}");
        assert_eq!(apply, change.component || (installed && changed), "Aplicar: {row}");
        assert_eq!(revert, change.component || changed, "Voltar: {row}");
        assert_eq!(sent.is_some(), installed && changed, "enviado: {row}");
        // O aviso embaixo da página, quando nenhum outro tema é usado no lugar: não diz que usa o que falta
        if !installed {
            let note = swaydesk_theme::themes::missing_text(theme, theme);
            assert_eq!(note, format!("{theme} is not installed"), "aviso: {row}");
        }
        // O que espera continua escolhido depois de acompanhar o config (o fim do Aplicar das seções)
        if !installed && changed {
            assert!(choice.held(), "espera: {row}");
            choice.follow(theme, color, auto);
            choice.follow_icons("Papirus");
            assert_eq!((choice.color.clone(), choice.icons.clone()), chosen, "continua escolhido: {row}");
            // E vai com um estilo que exista
            if in_use == InUse::NoStyle {
                choice.style = Style::Light;
                assert!(action(&choice, false, pending).is_some(), "com o Claro: {row}");
            }
        }
    }
}
