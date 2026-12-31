//! O painel Mouse e touchpad, sem GTK: o que o Sway diz dos dispositivos (o GET_INPUTS, a seção libinput de cada
//! um).

use crate::input::{Device, Setting};

/// As chaves que o Sway aplica hoje ao primeiro dispositivo do tipo (pointer ou touchpad) do GET_INPUTS, na
/// ordem do painel; None se não há nenhum dispositivo do tipo.
pub fn live(inputs: &serde_json::Value, device: Device) -> Option<Vec<Setting>> {
    let kind = match device {
        Device::Pointer => "pointer",
        Device::Touchpad => "touchpad",
        Device::Keyboard => return None,
    };
    let input = inputs.as_array()?.iter().find(|i| i.get("type").and_then(|t| t.as_str()) == Some(kind))?;
    let libinput = input.get("libinput");
    let field = |name: &str| libinput.and_then(|l| l.get(name));
    let flag = |name: &str| match field(name).and_then(|v| v.as_str()) {
        Some("enabled") => Some(true),
        Some("disabled") => Some(false),
        _ => None,
    };
    let mut out = Vec::new();
    if let Some(speed) = field("accel_speed").and_then(|v| v.as_f64()).filter(|v| v.abs() <= 1.0) {
        out.push(Setting::Accel((speed * 100.0).round() as i32));
    }
    out.extend(flag("natural_scroll").map(Setting::NaturalScroll));
    out.extend(flag("left_handed").map(Setting::LeftHanded));
    if device == Device::Touchpad {
        out.extend(flag("tap").map(Setting::Tap));
        out.extend(flag("dwt").map(Setting::DisableWhileTyping));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs() -> serde_json::Value {
        serde_json::json!([
            {"identifier": "1:1:AT_Translated_Set_2_keyboard", "type": "keyboard"},
            {"identifier": "1739:52804:SYNA_Touchpad", "type": "touchpad", "libinput": {
                "send_events": "enabled", "tap": "enabled", "accel_speed": 0.25, "natural_scroll": "enabled",
                "left_handed": "disabled", "dwt": "enabled"}},
            {"identifier": "1133:16500:Logitech_Mouse", "type": "pointer", "libinput": {
                "accel_speed": -0.5, "natural_scroll": "disabled", "left_handed": "enabled"}},
            {"identifier": "1133:1:Other_Mouse", "type": "pointer", "libinput": {"accel_speed": 1.0}}
        ])
    }

    #[test]
    fn the_live_settings_come_from_the_first_device_of_the_type() {
        assert_eq!(
            live(&inputs(), Device::Pointer),
            Some(vec![Setting::Accel(-50), Setting::NaturalScroll(false), Setting::LeftHanded(true)])
        );
        assert_eq!(
            live(&inputs(), Device::Touchpad),
            Some(vec![
                Setting::Accel(25),
                Setting::NaturalScroll(true),
                Setting::LeftHanded(false),
                Setting::Tap(true),
                Setting::DisableWhileTyping(true),
            ])
        );
        let no_touchpad = serde_json::json!([{"type": "pointer", "libinput": {}}]);
        assert_eq!(live(&no_touchpad, Device::Touchpad), None);
        assert_eq!(live(&no_touchpad, Device::Pointer), Some(vec![]), "a field that's missing is left out");
        assert_eq!(live(&serde_json::json!({}), Device::Pointer), None);
    }
}
