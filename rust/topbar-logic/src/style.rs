//! O CSS comum da barra: o fundo, o texto e os botões. O de cada bloco vem junto do bloco.
use swaydesk_common::config::Config;
use swaydesk_common::tokens;

/// O fundo sem o component_opacity, o do style.css da Waybar
const OPACITY: u8 = 90;

/// A janela e os botões. A regra dos botões é a mais fraca, para o seletor de cada bloco vencer; O `@define-color` do destaque e as fontes vêm do `theme_css` do swaydesk-ui.
pub fn base(config: &Config) -> String {
    let background = config.look().panel(config.component_opacity.unwrap_or(OPACITY));
    let common = "\
* { font-size: 13px; min-height: 0; }
window#topbar { color: $fg; }
button { border: none; border-radius: 0; box-shadow: none; text-shadow: none; background: transparent; color: $fg; padding: 0; }
";
    format!("{}window#topbar {{ background: {background}; }}\n", tokens::expand_for(common, config.look()))
}

/// Os módulos, como no style.css da Waybar: os ids dela com "-" no lugar de "/". Os tokens são expandidos pela barra.
pub const MODULES: &str = "\
#custom-weather, #custom-clock { padding: 0 5px; font-weight: bold; }
#custom-weather { filter: $emoji-filter; }
#custom-media, #custom-clipboard, #custom-language, #custom-system, #custom-brightness, #custom-caffeine,
#custom-notification, #custom-updates, #custom-bluetooth, #custom-network, #custom-volume, #custom-battery,
#custom-power { min-width: 16px; padding: 0 5px; }
#custom-clipboard, #custom-notification, #custom-brightness, #custom-language { font-size: 14px; }
#custom-power, #custom-volume, #custom-network, #custom-caffeine, #custom-updates { font-size: 14px; }
#custom-bluetooth, #custom-media, #custom-battery { font-size: 16px; }
#custom-system { font-size: 18px; }
#custom-battery.charging, #custom-battery.plugged { font-size: 14px; }
#custom-media, #custom-bluetooth { padding-top: 2px; }
#custom-power { padding-right: 10px; }
#custom-language { font-weight: bold; }
#custom-battery.warning { color: $warn; }
#custom-battery.critical { color: $danger; }
#custom-battery.charging { color: @accent_text; }
#custom-volume.muted, #custom-network.disconnected, #custom-network.connecting { color: $dim-state; }
#custom-network.limited { color: $warn; }
#custom-bluetooth.off, #custom-caffeine.off, #custom-media.paused { color: $dim-state; }
#custom-notification.notification, #custom-notification.dnd-notification, #custom-notification.inhibited-notification,
#custom-notification.dnd-inhibited-notification { padding-bottom: 3px; }
#custom-notification.offline { color: $danger; }
#custom-system.warn { color: $warn; }
#custom-caffeine.on, #custom-updates.available { color: @accent_text; }
#custom-rec.recording { padding: 0 8px; color: $danger; font-weight: bold; }
";

#[cfg(test)]
mod tests {
    use super::*;
    use swaydesk_common::config::parse_config;

    #[test]
    fn the_background_follows_component_opacity() {
        assert!(base(&parse_config("").0).contains("rgba(46, 46, 51, 0.90)"));
        assert!(base(&parse_config("component_opacity = 80").0).contains("rgba(46, 46, 51, 0.80)"));
        assert!(base(&parse_config("component_opacity = 100").0).contains("rgba(46, 46, 51, 1.00)"));
    }

    #[test]
    fn in_the_light_mode_the_bar_is_light() {
        let css = base(&parse_config("gtk_theme = \"Adwaita\"\nlight_components = true").0);
        assert!(css.contains("window#topbar { color: #303030; }"), "{css}");
        assert!(!css.contains("#dadada"), "{css}");
    }

    #[test]
    fn in_the_mixed_mode_the_bar_stays_dark() {
        let css = base(&parse_config("gtk_theme = \"Adwaita\"").0);
        assert!(css.contains("window#topbar { color: #dadada; }"), "{css}");
    }
}
