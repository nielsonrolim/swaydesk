//! O popup de áudio avisa quando uma placa está num perfil só de saída e oferece um com entrada: o
//! microfone existe, mas não aparece como entrada. Lido do `pw-dump`.
use serde_json::Value;

/// Uma placa com o microfone desligado pelo perfil.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MicOff {
    /// O nome da placa no `pactl` (`device.name`)
    pub card: String,
    /// O nome na tela (`device.description`)
    pub desc: String,
    /// O perfil que mantém a saída atual e liga a entrada
    pub profile: String,
}

/// As placas num perfil `output:...` sem entrada que oferecem o mesmo perfil com `+input:...`; entre eles,
/// o disponível de maior prioridade (o mesmo critério do WirePlumber).
pub fn mics_off(dump: &[Value]) -> Vec<MicOff> {
    dump.iter().filter_map(mic_off).collect()
}

fn mic_off(object: &Value) -> Option<MicOff> {
    if object["type"] != "PipeWire:Interface:Device" {
        return None;
    }
    let info = &object["info"];
    let active = info["params"]["Profile"][0]["name"].as_str()?;
    if !active.starts_with("output:") || active.contains("+input:") {
        return None;
    }
    let duplex = format!("{active}+input:");
    let profile = info["params"]["EnumProfile"]
        .as_array()?
        .iter()
        .filter(|p| p["available"] != "no" && p["name"].as_str().is_some_and(|n| n.starts_with(&duplex)))
        .max_by_key(|p| p["priority"].as_i64())?;
    let card = info["props"]["device.name"].as_str()?;
    Some(MicOff {
        card: card.into(),
        desc: info["props"]["device.description"].as_str().unwrap_or(card).into(),
        profile: profile["name"].as_str()?.into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn card(active: &str, profiles: &[(&str, i64, &str)]) -> Value {
        let list: Vec<Value> = profiles
            .iter()
            .enumerate()
            .map(|(i, (name, priority, available))| json!({"index": i, "name": name, "priority": priority, "available": available}))
            .collect();
        json!({"id": 40, "type": "PipeWire:Interface:Device",
               "info": {"props": {"media.class": "Audio/Device", "device.name": "alsa_card.pci", "device.description": "Built-in Audio"},
                        "params": {"EnumProfile": list, "Profile": [{"name": active}]}}})
    }

    fn picked(active: &str, profiles: &[(&str, i64, &str)]) -> Vec<String> {
        mics_off(&[card(active, profiles)]).into_iter().map(|m| m.profile).collect()
    }

    const OUT: &str = "output:analog-stereo";
    const DUPLEX: &str = "output:analog-stereo+input:analog-stereo";

    #[test]
    fn an_output_only_card_that_has_a_duplex_profile_is_reported() {
        let found = mics_off(&[card(OUT, &[(OUT, 6500, "yes"), (DUPLEX, 6565, "yes")])]);
        assert_eq!(found, [MicOff { card: "alsa_card.pci".into(), desc: "Built-in Audio".into(), profile: DUPLEX.into() }]);
    }

    #[test]
    fn the_duplex_profile_keeps_the_current_output_and_has_the_highest_priority() {
        let profiles = [
            ("output:hdmi-stereo+input:analog-stereo", 9000, "yes"),
            ("output:analog-stereo+input:mono-fallback", 6501, "unknown"),
            (DUPLEX, 6565, "yes"),
            ("output:analog-stereo+input:multichannel", 9999, "no"),
        ];
        assert_eq!(picked(OUT, &profiles), [DUPLEX]);
    }

    #[test]
    fn no_warning_without_a_usable_profile_with_the_same_output() {
        // HDMI sem microfone; o microfone só com outra saída; o duplex indisponível (nada no conector)
        assert!(picked("output:hdmi-stereo", &[("output:hdmi-stereo-extra1", 5700, "yes")]).is_empty());
        assert!(picked("output:hdmi-stereo", &[(DUPLEX, 6565, "yes")]).is_empty());
        assert!(picked(OUT, &[(DUPLEX, 6565, "no")]).is_empty());
    }

    #[test]
    fn other_active_profiles_are_left_alone() {
        let profiles = [(DUPLEX, 6565, "yes"), ("input:analog-stereo", 65, "yes")];
        for active in [DUPLEX, "input:analog-stereo", "off", "pro-audio", "a2dp-sink"] {
            assert!(picked(active, &profiles).is_empty(), "{active}");
        }
    }
}
