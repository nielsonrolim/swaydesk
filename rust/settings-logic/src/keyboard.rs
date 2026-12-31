//! O painel Teclado, sem GTK: os layouts que se podem escolher (o registro do xkeyboard-config, o
//! rules/evdev.xml) e a tecla que troca de layout (uma opção grp: do xkb_options).

use crate::input::Layout;

/// O registro do xkeyboard-config: o xkeyboard-config-2 das versões novas, senão o de sempre.
pub const REGISTRIES: [&str; 2] =
    ["/usr/share/xkeyboard-config-2/rules/evdev.xml", "/usr/share/X11/xkb/rules/evdev.xml"];

/// Um layout (ou uma variante dele) que se pode escolher.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub layout: Layout,
    /// O nome em inglês do registro ("Portuguese (Brazil, ABNT2)"), traduzido pelo catálogo do xkeyboard-config.
    pub description: String,
}

/// Os layouts e variantes do registro, na ordem do nome; os nomes que o 80-input.conf não aceitaria ficam de fora.
pub fn catalog(xml: &str) -> Vec<Choice> {
    let list = xml.split("</layoutList>").next().unwrap_or("");
    let mut out = Vec::new();
    for block in list.split("<layout>").skip(1) {
        let block = block.split("</layout>").next().unwrap_or("");
        let (item, variants) = block.split_once("<variantList>").unwrap_or((block, ""));
        let (Some(layout), Some(description)) = (tag(item, "name"), tag(item, "description")) else { continue };
        if !crate::input::xkb_name(&layout) {
            continue;
        }
        out.push(Choice { layout: Layout { layout: layout.clone(), variant: String::new() }, description });
        for variant in variants.split("<variant>").skip(1) {
            if let (Some(name), Some(description)) = (tag(variant, "name"), tag(variant, "description")) {
                if crate::input::xkb_name(&name) {
                    out.push(Choice { layout: Layout { layout: layout.clone(), variant: name }, description });
                }
            }
        }
    }
    out.sort_by(|a, b| a.description.cmp(&b.description));
    out
}

/// O texto do primeiro <nome>…</nome>, com as entidades do XML desfeitas.
fn tag(text: &str, name: &str) -> Option<String> {
    let open = format!("<{name}>");
    let start = text.find(&open)? + open.len();
    let end = text[start..].find(&format!("</{name}>"))? + start;
    let value = text[start..end]
        .trim()
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&");
    (!value.is_empty()).then_some(value)
}

/// A tecla que troca de layout, além do atalho do perfil (Super+Espaço).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Switch {
    /// Só o atalho do perfil.
    Shortcut,
    AltShift,
    CtrlShift,
    CapsLock,
    /// Outra opção grp: que o painel não oferece: mostrada, e mantida enquanto ninguém escolher outra.
    Other,
}

pub const SWITCHES: [Switch; 4] = [Switch::Shortcut, Switch::AltShift, Switch::CtrlShift, Switch::CapsLock];

impl Switch {
    /// A opção grp: dela (nenhuma para o atalho do perfil e para Other).
    pub fn option(self) -> Option<&'static str> {
        match self {
            Switch::AltShift => Some("grp:alt_shift_toggle"),
            Switch::CtrlShift => Some("grp:ctrl_shift_toggle"),
            Switch::CapsLock => Some("grp:caps_toggle"),
            Switch::Shortcut | Switch::Other => None,
        }
    }
}

/// A tecla de troca de um xkb_options.
pub fn switch_of(options: &[String]) -> Switch {
    let Some(grp) = options.iter().find(|o| o.starts_with("grp:")) else { return Switch::Shortcut };
    SWITCHES.into_iter().find(|s| s.option() == Some(grp.as_str())).unwrap_or(Switch::Other)
}

/// O xkb_options com a tecla escolhida: as opções que não são grp: ficam como estavam, na ordem. O Caps Lock tem um
/// trabalho só: escolhido para trocar o layout, sai a opção que lhe dava outro.
pub fn with_switch(options: &[String], switch: Switch) -> Vec<String> {
    if switch == Switch::Other {
        return options.to_vec();
    }
    let taken = |o: &str| switch == Switch::CapsLock && (is_caps_lock(o) || o == "compose:caps");
    let mut out: Vec<String> = options.iter().filter(|o| !o.starts_with("grp:") && !taken(o)).cloned().collect();
    out.extend(switch.option().map(str::to_string));
    out
}

/// Uma tecla especial do painel: as opções do xkb que são dela e as que o painel oferece (a primeira, vazia: a tecla
/// faz o de sempre).
pub struct SpecialKey {
    pub choices: &'static [&'static str],
    owns: fn(&str) -> bool,
}

pub const CAPS_LOCK: SpecialKey = SpecialKey { choices: &["", "ctrl:nocaps", "caps:escape", "caps:none"], owns: is_caps_lock };

pub const COMPOSE: SpecialKey = SpecialKey {
    choices: &["", "compose:ralt", "compose:rctrl", "compose:rwin", "compose:menu"],
    owns: |o| o.starts_with("compose:"),
};

/// Uma opção que muda o que o Caps Lock faz (fora a troca de layout, que é uma grp:).
fn is_caps_lock(option: &str) -> bool {
    option.starts_with("caps:") || matches!(option, "ctrl:nocaps" | "ctrl:swapcaps")
}

/// Se o Caps Lock é a tecla que troca o layout.
pub fn caps_switches(options: &[String]) -> bool {
    options.iter().any(|o| Some(o.as_str()) == Switch::CapsLock.option())
}

/// A escolha de uma tecla especial num xkb_options: a posição nas `choices`, ou None para uma opção que o painel não
/// oferece (mostrada como personalizada, e mantida enquanto ninguém escolher outra).
pub fn special_of(options: &[String], key: &SpecialKey) -> Option<usize> {
    match options.iter().find(|o| (key.owns)(o)) {
        None => Some(0),
        Some(option) => key.choices.iter().position(|c| c == option),
    }
}

/// O xkb_options com a escolha `at` da tecla: as outras opções ficam, na ordem. Um trabalho para o Caps Lock (também o
/// de sempre) tira dele a troca de layout.
pub fn with_special(options: &[String], key: &SpecialKey, at: usize) -> Vec<String> {
    let Some(choice) = key.choices.get(at) else { return options.to_vec() };
    let caps = (key.owns)("caps:none");
    let taken = |o: &str| (key.owns)(o) || (caps && Some(o) == Switch::CapsLock.option());
    let mut out: Vec<String> = options.iter().filter(|o| !taken(o)).cloned().collect();
    out.extend(Some(choice).filter(|c| !c.is_empty()).map(|c| c.to_string()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts(list: &[&str]) -> Vec<String> {
        list.iter().map(|o| o.to_string()).collect()
    }

    const XML: &str = r#"<xkbConfigRegistry><layoutList>
    <layout><configItem><name>us</name><description>English (US)</description></configItem>
      <variantList>
        <variant><configItem><name>intl</name><description>English (US, intl., with dead keys)</description></configItem></variant>
        <variant><configItem><name>bad name</name><description>Broken</description></configItem></variant>
      </variantList></layout>
    <layout><configItem><name>br</name><!-- Keyboard indicator --><shortDescription>pt</shortDescription>
      <description>Portuguese (Brazil)</description></configItem><variantList/></layout>
    <layout><configItem><name>custom</name><description>A &amp; B</description></configItem></layout>
    </layoutList><optionList><group><configItem><name>grp</name><description>Switching</description></configItem>
      <option><configItem><name>grp:caps_toggle</name><description>Caps Lock</description></configItem></option>
    </group></optionList></xkbConfigRegistry>"#;

    fn choice(layout: &str, variant: &str, description: &str) -> Choice {
        Choice {
            layout: Layout { layout: layout.into(), variant: variant.into() },
            description: description.into(),
        }
    }

    #[test]
    fn the_catalog_lists_layouts_and_variants_by_name() {
        assert_eq!(
            catalog(XML),
            vec![
                choice("custom", "", "A & B"),
                choice("us", "", "English (US)"),
                choice("us", "intl", "English (US, intl., with dead keys)"),
                choice("br", "", "Portuguese (Brazil)"),
            ]
        );
        assert!(catalog("").is_empty());
    }

    #[test]
    fn the_switch_key_is_the_grp_option() {
        assert_eq!(switch_of(&opts(&[])), Switch::Shortcut);
        assert_eq!(switch_of(&opts(&["compose:ralt", "grp:alt_shift_toggle"])), Switch::AltShift);
        assert_eq!(switch_of(&opts(&["grp:ctrl_shift_toggle"])), Switch::CtrlShift);
        assert_eq!(switch_of(&opts(&["grp:caps_toggle"])), Switch::CapsLock);
        assert_eq!(switch_of(&opts(&["grp:win_space_toggle"])), Switch::Other);
        assert_eq!(switch_of(&opts(&["grp_led:scroll"])), Switch::Shortcut, "grp_led: is not a switch");
    }

    #[test]
    fn choosing_a_switch_keeps_the_other_options() {
        let current = opts(&["compose:ralt", "grp:win_space_toggle", "lv3:ralt_switch"]);
        assert_eq!(with_switch(&current, Switch::CapsLock), opts(&["compose:ralt", "lv3:ralt_switch", "grp:caps_toggle"]));
        assert_eq!(with_switch(&current, Switch::Shortcut), opts(&["compose:ralt", "lv3:ralt_switch"]));
        assert_eq!(with_switch(&current, Switch::Other), current, "Other keeps what is there");
        for switch in SWITCHES {
            assert_eq!(switch_of(&with_switch(&current, switch)), switch);
        }
    }

    #[test]
    fn the_caps_lock_and_compose_keys_are_read_from_the_options() {
        assert_eq!(special_of(&opts(&[]), &CAPS_LOCK), Some(0));
        assert_eq!(special_of(&opts(&["ctrl:nocaps"]), &CAPS_LOCK), Some(1));
        assert_eq!(special_of(&opts(&["compose:ralt", "caps:escape"]), &CAPS_LOCK), Some(2));
        assert_eq!(special_of(&opts(&["caps:none"]), &CAPS_LOCK), Some(3));
        assert_eq!(special_of(&opts(&["caps:escape_shifted_capslock"]), &CAPS_LOCK), None, "not one the panel offers");
        assert_eq!(special_of(&opts(&["ctrl:swapcaps"]), &CAPS_LOCK), None);
        assert_eq!(special_of(&opts(&["grp:alt_shift_toggle"]), &COMPOSE), Some(0));
        assert_eq!(special_of(&opts(&["compose:menu"]), &COMPOSE), Some(4));
        assert_eq!(special_of(&opts(&["compose:caps"]), &COMPOSE), None);
    }

    #[test]
    fn choosing_a_special_key_keeps_the_other_options() {
        let current = opts(&["grp:alt_shift_toggle", "caps:escape", "lv3:ralt_switch"]);
        assert_eq!(with_special(&current, &CAPS_LOCK, 1), opts(&["grp:alt_shift_toggle", "lv3:ralt_switch", "ctrl:nocaps"]));
        assert_eq!(with_special(&current, &CAPS_LOCK, 0), opts(&["grp:alt_shift_toggle", "lv3:ralt_switch"]));
        assert_eq!(with_special(&current, &COMPOSE, 1), opts(&["grp:alt_shift_toggle", "caps:escape", "lv3:ralt_switch", "compose:ralt"]));
        assert_eq!(with_special(&current, &COMPOSE, 9), current, "not a choice: nothing changes");
        // Duas da mesma tecla, escritas à mão: a escolha fica no lugar das duas
        assert_eq!(with_special(&opts(&["caps:none", "ctrl:swapcaps"]), &CAPS_LOCK, 2), opts(&["caps:escape"]));
        for key in [&CAPS_LOCK, &COMPOSE] {
            for at in 0..key.choices.len() {
                assert_eq!(special_of(&with_special(&current, key, at), key), Some(at));
            }
        }
    }

    #[test]
    fn the_caps_lock_key_has_one_job_at_a_time() {
        // Escolher um trabalho para o Caps Lock tira a troca de layout dele
        let toggles = opts(&["compose:ralt", "grp:caps_toggle"]);
        assert_eq!(with_special(&toggles, &CAPS_LOCK, 2), opts(&["compose:ralt", "caps:escape"]));
        assert_eq!(switch_of(&with_special(&toggles, &CAPS_LOCK, 2)), Switch::Shortcut);
        // Voltar ao Caps Lock comum também: é o que a lista diz que a tecla é
        assert_eq!(with_special(&toggles, &CAPS_LOCK, 0), opts(&["compose:ralt"]));
        // A Compose não disputa a tecla
        assert_eq!(with_special(&toggles, &COMPOSE, 0), opts(&["grp:caps_toggle"]));
        // E a troca de layout no Caps Lock tira o outro trabalho dele
        for other in ["caps:escape", "caps:none", "ctrl:nocaps", "ctrl:swapcaps", "compose:caps"] {
            assert_eq!(with_switch(&opts(&[other, "lv3:ralt_switch"]), Switch::CapsLock), opts(&["lv3:ralt_switch", "grp:caps_toggle"]), "{other}");
        }
        assert_eq!(with_switch(&opts(&["caps:escape"]), Switch::AltShift), opts(&["caps:escape", "grp:alt_shift_toggle"]));
    }

    #[test]
    fn a_caps_lock_that_switches_layouts_is_shown_as_that() {
        assert!(caps_switches(&opts(&["grp:caps_toggle"])));
        assert!(!caps_switches(&opts(&["grp:alt_shift_toggle", "caps:escape"])));
    }
}
