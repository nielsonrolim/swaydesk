//! A tabela dos módulos (o programa de cada um e o que os cliques fazem).

/// Um módulo. Os comandos são nomes de programa e argumentos, sem shell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spec {
    pub id: &'static str,
    /// O que um botão fixo mostra
    pub text: &'static str,
    /// Vazio: botão fixo (área de transferência, energia)
    pub exec: &'static [&'static str],
    /// Em segundos; None: o programa fica rodando e escreve uma linha a cada mudança
    pub interval: Option<u64>,
    /// O texto do programa não é marcação
    pub escape: bool,
    pub tooltip: bool,
    /// O que mostrar por cada `alt` da linha (o format-icons); vazio: o texto da linha
    pub icons: &'static [(&'static str, &'static str)],
    pub click: &'static [&'static str],
    pub click_middle: &'static [&'static str],
    pub click_right: &'static [&'static str],
    pub scroll_up: &'static [&'static str],
    pub scroll_down: &'static [&'static str],
}

/// Os módulos, os do config da Waybar dos pacotes (um teste compara).
pub const SPECS: &[Spec] = &[
    Spec {
        id: "custom/weather",
        text: "",
        exec: &["waybar-weather-bar"],
        interval: Some(60),
        escape: false,
        tooltip: false,
        icons: &[],
        click: &["waybar-weather"],
        click_middle: &[],
        click_right: &["gnome-weather"],
        scroll_up: &[],
        scroll_down: &[],
    },
    Spec {
        id: "custom/clock",
        text: "",
        exec: &["waybar-clock"],
        interval: None,
        escape: false,
        tooltip: true,
        icons: &[],
        click: &["waybar-calendar"],
        click_middle: &[],
        click_right: &[],
        scroll_up: &[],
        scroll_down: &[],
    },
    Spec {
        id: "custom/rec",
        text: "",
        exec: &["sway-rec", "watch"],
        interval: None,
        escape: false,
        tooltip: true,
        icons: &[],
        click: &["sway-rec", "stop"],
        click_middle: &[],
        click_right: &[],
        scroll_up: &[],
        scroll_down: &[],
    },
    Spec {
        id: "custom/media",
        text: "",
        exec: &["waybar-media"],
        interval: None,
        escape: false,
        tooltip: true,
        icons: &[],
        click: &["waybar-media-popup"],
        click_middle: &["waybar-media", "play-pause"],
        click_right: &["waybar-media", "next"],
        scroll_up: &[],
        scroll_down: &[],
    },
    Spec {
        id: "custom/updates",
        text: "",
        exec: &["waybar-updates"],
        interval: None,
        escape: false,
        tooltip: true,
        icons: &[],
        click: &["sway-updates", "upgrade"],
        click_middle: &[],
        click_right: &[],
        scroll_up: &[],
        scroll_down: &[],
    },
    Spec {
        id: "custom/notification",
        text: "",
        exec: &["waybar-notifications"],
        interval: None,
        escape: true,
        tooltip: false,
        icons: &[("notification", "\u{f0f3}<sup> \u{25cf}</sup>"), ("none", "\u{f0f3}"), ("dnd-notification", "\u{f1f6}<sup> \u{25cf}</sup>"), ("dnd-none", "\u{f1f6}"), ("inhibited-notification", "\u{f0f3}<sup> \u{25cf}</sup>"), ("inhibited-none", "\u{f0f3}"), ("dnd-inhibited-notification", "\u{f1f6}<sup> \u{25cf}</sup>"), ("dnd-inhibited-none", "\u{f1f6}")],
        click: &["waybar-notifications-popup"],
        click_middle: &[],
        click_right: &["waybar-notifications", "toggle-dnd"],
        scroll_up: &[],
        scroll_down: &[],
    },
    Spec {
        id: "custom/clipboard",
        text: "\u{f0ea}",
        exec: &[],
        interval: None,
        escape: false,
        tooltip: false,
        icons: &[],
        click: &["waybar-clipboard-popup"],
        click_middle: &[],
        click_right: &[],
        scroll_up: &[],
        scroll_down: &[],
    },
    Spec {
        id: "custom/language",
        text: "",
        exec: &["waybar-language"],
        interval: None,
        escape: false,
        tooltip: true,
        icons: &[],
        click: &["swaymsg", "input", "type:keyboard", "xkb_switch_layout", "next"],
        click_middle: &[],
        click_right: &[],
        scroll_up: &[],
        scroll_down: &[],
    },
    Spec {
        id: "custom/system",
        text: "",
        exec: &["waybar-system"],
        interval: None,
        escape: false,
        tooltip: true,
        icons: &[],
        click: &["waybar-system-popup"],
        click_middle: &[],
        click_right: &["waybar-system-popup", "--monitor"],
        scroll_up: &[],
        scroll_down: &[],
    },
    Spec {
        id: "custom/brightness",
        text: "",
        exec: &["waybar-brightness"],
        interval: None,
        escape: false,
        tooltip: true,
        icons: &[],
        click: &["waybar-brightness-popup"],
        click_middle: &[],
        click_right: &[],
        scroll_up: &["sway-osd", "brightness", "up"],
        scroll_down: &["sway-osd", "brightness", "down"],
    },
    Spec {
        id: "custom/caffeine",
        text: "",
        exec: &["waybar-caffeine"],
        interval: None,
        escape: false,
        tooltip: true,
        icons: &[],
        click: &["waybar-caffeine-popup"],
        click_middle: &[],
        click_right: &["sway-caffeine", "toggle"],
        scroll_up: &[],
        scroll_down: &[],
    },
    Spec {
        id: "custom/bluetooth",
        text: "",
        exec: &["waybar-bluetooth"],
        interval: None,
        escape: false,
        tooltip: true,
        icons: &[],
        click: &["waybar-bluetooth-popup"],
        click_middle: &["blueman-manager"],
        click_right: &[],
        scroll_up: &[],
        scroll_down: &[],
    },
    Spec {
        id: "custom/network",
        text: "",
        exec: &["waybar-network"],
        interval: None,
        escape: false,
        tooltip: true,
        icons: &[],
        click: &["waybar-network-popup"],
        click_middle: &["nm-connection-editor"],
        click_right: &[],
        scroll_up: &[],
        scroll_down: &[],
    },
    Spec {
        id: "custom/volume",
        text: "",
        exec: &["waybar-volume"],
        interval: None,
        escape: false,
        tooltip: true,
        icons: &[],
        click: &["waybar-audio"],
        click_middle: &["pavucontrol"],
        click_right: &["wpctl", "set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"],
        scroll_up: &["sway-osd", "volume", "up", "1"],
        scroll_down: &["sway-osd", "volume", "down", "1"],
    },
    Spec {
        id: "custom/battery",
        text: "",
        exec: &["waybar-battery", "watch"],
        interval: None,
        escape: false,
        tooltip: true,
        icons: &[],
        click: &["waybar-battery-popup"],
        click_middle: &["waybar-battery", "info"],
        click_right: &["waybar-battery", "profile"],
        scroll_up: &[],
        scroll_down: &[],
    },
    Spec {
        id: "custom/power",
        text: "\u{f011}",
        exec: &[],
        interval: None,
        escape: false,
        tooltip: false,
        icons: &[],
        click: &["session-menu"],
        click_middle: &[],
        click_right: &[],
        scroll_up: &[],
        scroll_down: &[],
    },
];

pub fn spec(id: &str) -> Option<&'static Spec> {
    SPECS.iter().find(|spec| spec.id == id)
}

/// O movimento em "dentes" da roda. O do touchpad vem em pixels no GTK 4; a Waybar (GTK 3) o recebe dividido por 10.
pub fn in_notches(delta: f64, pixels: bool) -> f64 {
    if pixels {
        delta / 10.0
    } else {
        delta
    }
}

/// Quantos passos de rolagem o movimento completa; o resto fica em `rest` (o smooth-scrolling-threshold 1 da Waybar).
/// Positivo: para baixo.
pub fn scroll_steps(rest: &mut f64, delta: f64) -> i32 {
    if *rest * delta < 0.0 {
        *rest = 0.0;
    }
    *rest += delta;
    // Uma folga: três passos de 0,4 somam 1,2, mas dez de 0,1 somam 0,999...
    let steps = (*rest + 1e-9 * rest.signum()).trunc();
    *rest -= steps;
    steps as i32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout;
    use serde_json::Value;

    #[test]
    fn every_module_of_the_layout_has_a_spec() {
        for id in layout::LEFT.iter().chain(layout::CENTER).chain(layout::RIGHT) {
            let blocks = ["sway/workspaces", "sway/mode", "tray"];
            assert_eq!(spec(id).is_some(), !blocks.contains(id), "{id}");
        }
    }

    /// A tabela é a do config da Waybar dos pacotes: o mesmo programa, os mesmos cliques.
    #[test]
    fn the_specs_match_the_waybar_config() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../home/.config/waybar/config.jsonc");
        let Ok(text) = std::fs::read_to_string(path) else { return }; // um tarball sem o home/
        let text: String = text.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
        let config: Value = serde_json::from_str(&text).unwrap();
        let command = |v: &Value| -> Vec<String> {
            let text = v.as_str().unwrap_or_default();
            text.trim_start_matches("exec ").split_whitespace().map(|w| w.trim_start_matches("~/.local/bin/").to_string()).collect()
        };
        for spec in SPECS {
            let module = &config[spec.id];
            assert!(module.is_object(), "{}", spec.id);
            for (key, mine) in [
                ("exec", spec.exec), ("on-click", spec.click), ("on-click-middle", spec.click_middle),
                ("on-click-right", spec.click_right), ("on-scroll-up", spec.scroll_up), ("on-scroll-down", spec.scroll_down),
            ] {
                assert_eq!(command(&module[key]), mine, "{} {key}", spec.id);
            }
            assert_eq!(module["interval"].as_u64(), spec.interval, "{}", spec.id);
            assert_eq!(module["escape"].as_bool().unwrap_or(false), spec.escape, "{}", spec.id);
            assert_eq!(module["tooltip"].as_bool().unwrap_or(true), spec.tooltip, "{}", spec.id);
            let format = module["format"].as_str().unwrap_or("{}");
            assert_eq!(if spec.exec.is_empty() { format } else { "" }, spec.text, "{}", spec.id);
            let icons = module["format-icons"].as_object();
            assert_eq!(icons.map_or(0, |i| i.len()), spec.icons.len(), "{}", spec.id);
            for (alt, icon) in spec.icons {
                assert_eq!(module["format-icons"][alt].as_str(), Some(*icon), "{} {alt}", spec.id);
            }
        }
    }

    #[test]
    fn a_touchpad_moves_in_pixels_and_a_wheel_in_notches() {
        assert_eq!((in_notches(10.0, true), in_notches(-25.0, true), in_notches(1.0, false)), (1.0, -2.5, 1.0));
    }

    #[test]
    fn scroll_steps_of_a_wheel_and_of_a_touchpad() {
        let mut rest = 0.0;
        assert_eq!((scroll_steps(&mut rest, 1.0), scroll_steps(&mut rest, -1.0)), (1, -1));
        assert_eq!([0.4, 0.4, 0.4].map(|d| scroll_steps(&mut rest, d)), [0, 0, 1]);
        // Voltar descarta o que sobrou no outro sentido
        assert_eq!((scroll_steps(&mut rest, -0.9), scroll_steps(&mut rest, -0.2)), (0, -1));
    }
}
