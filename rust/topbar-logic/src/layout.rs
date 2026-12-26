//! A ordem dos blocos na barra, a mesma do config da Waybar. Os ids são os dela, os do `BAR_MODULES`.

use swaydesk_common::config::{Config, BAR_MODULES};

pub const LEFT: &[&str] = &["sway/workspaces"];
pub const CENTER: &[&str] = &["custom/weather", "custom/clock"];
pub const RIGHT: &[&str] = &[
    "sway/mode", "custom/rec", "custom/media", "custom/updates", "custom/notification", "tray", "custom/clipboard",
    "custom/language", "custom/system", "custom/brightness", "custom/caffeine", "custom/bluetooth", "custom/network",
    "custom/volume", "custom/battery", "custom/power",
];

/// Os blocos de um lado que aparecem: fora os desligados no [enabled.bar]. As atualizações seguem a regra do config da
/// Waybar (só com o checkupdates, e com o update_notifier ligado).
pub fn shown(side: &[&'static str], config: &Config, checkupdates: bool) -> Vec<&'static str> {
    let off = |id: &str| {
        BAR_MODULES.iter().any(|(key, module)| *module == id && !config.enabled(&format!("bar.{key}")))
            || (id == "custom/updates" && (!checkupdates || !config.enabled("update_notifier")))
    };
    side.iter().copied().filter(|id| !off(id)).collect()
}

/// Os blocos dos três lados: só quando isto muda é que as janelas se refazem.
pub fn blocks(config: &Config, checkupdates: bool) -> [Vec<&'static str>; 3] {
    [LEFT, CENTER, RIGHT].map(|side| shown(side, config, checkupdates))
}

/// Os blocos depois de reler a config; True se mudaram. Uma ilegível não conta, a não ser que ainda não haja blocos.
pub fn refresh(current: &mut Option<[Vec<&'static str>; 3]>, readable: bool, config: &Config, checkupdates: bool) -> bool {
    if !readable && current.is_some() {
        return false;
    }
    let new = blocks(config, checkupdates);
    let changed = current.as_ref() != Some(&new);
    *current = Some(new);
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use swaydesk_common::config::parse_config;

    fn right(config: &str, checkupdates: bool) -> Vec<&'static str> {
        shown(RIGHT, &parse_config(config).0, checkupdates)
    }

    #[test]
    fn drops_the_modules_turned_off_in_enabled_bar() {
        let out = right("[enabled.bar]\nvolume = false\nbattery = false\n", true);
        assert!(!out.contains(&"custom/volume") && !out.contains(&"custom/battery"));
        assert_eq!(out.len(), RIGHT.len() - 2);
        assert_eq!(right("", true), RIGHT);
        assert_eq!(shown(CENTER, &parse_config("[enabled.bar]\nweather = false\n").0, true), ["custom/clock"]);
    }

    #[test]
    fn updates_only_with_checkupdates_and_the_notifier() {
        assert!(!right("", false).contains(&"custom/updates"));
        assert!(!right("[enabled]\nupdate_notifier = false\n", true).contains(&"custom/updates"));
        assert!(right("", true).contains(&"custom/updates"));
    }

    #[test]
    fn only_what_changes_the_blocks_changes_the_layout() {
        let layout = |config: &str| blocks(&parse_config(config).0, true);
        assert_eq!(layout(""), layout("component_opacity = 80\naccent = \"#ff0000\""));
        assert_ne!(layout(""), layout("[enabled.bar]\nclock = false\n"));
        assert_eq!(layout("")[0], LEFT);
    }

    #[test]
    fn a_broken_config_keeps_the_blocks_but_never_leaves_the_bar_empty() {
        let (defaults, without_clock) = (parse_config("").0, parse_config("[enabled.bar]\nclock = false\n").0);
        let mut current = None;
        // Já quebrada na partida: os padrões, como os outros componentes
        assert!(refresh(&mut current, false, &defaults, true));
        assert_eq!(current, Some(blocks(&defaults, true)));
        assert!(refresh(&mut current, true, &without_clock, true));
        // Pela metade no meio de uma gravação: fica o que havia
        assert!(!refresh(&mut current, false, &defaults, true));
        assert_eq!(current, Some(blocks(&without_clock, true)));
        assert!(!refresh(&mut current, true, &without_clock, true));
    }

    #[test]
    fn what_has_no_key_stays() {
        let out = right("[enabled.bar]\nmedia = false\n", false);
        assert!(out.contains(&"sway/mode") && out.contains(&"tray"));
    }
}
