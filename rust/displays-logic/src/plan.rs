//! O que o serviço de perfis faz quando o conjunto de monitores muda: acha o perfil do conjunto e diz se é
//! preciso aplicar algo. Com a tampa do notebook fechada e outra tela no perfil, a tela interna fica
//! desligada, mesmo que o perfil a tenha ligada (o conjunto é o mesmo com a tampa aberta ou fechada).
use std::path::Path;

use crate::config::OutputConfig;
use crate::outputs::{self, Mode, Output};
use crate::profiles::Profiles;

#[derive(Debug, PartialEq)]
pub enum Plan {
    /// Sem perfil para o conjunto: fica o que o Sway escolheu
    NoProfile,
    /// O perfil já está em uso
    Already,
    /// O perfil deixaria todas as telas desligadas: não aplica
    Refused,
    /// Porta → configuração
    Apply(Vec<(String, OutputConfig)>),
}

/// O que o perfil pede para cada saída presente, já com a tampa levada em conta. None: sem perfil.
pub fn wanted(outputs: &[Output], profiles: &Profiles, lid_closed: bool) -> Option<Vec<(String, OutputConfig)>> {
    let keys = outputs::keys(outputs);
    let profile = profiles.find(&keys)?;
    let mut list: Vec<(String, OutputConfig)> = Vec::new();
    for (output, key) in outputs.iter().zip(&keys) {
        let mut config = *profile.outputs.get(key)?;
        // Um modo que a saída não tem mais (outro cabo, outro firmware): o Sway escolhe
        if let Some(mode) = config.mode {
            let known = output.modes.iter().any(|m| {
                m.width == mode.width && m.height == mode.height && (m.refresh - mode.refresh).abs() <= 500
            });
            if !known && !output.modes.is_empty() {
                config.mode = None;
            }
        }
        // Sem modo no perfil (ou um que a saída não tem mais): o que ela usa agora, se a conhecemos. Um
        // `enable` sem modo deixa o Sway escolher o preferido, que pode ser um que o backend recusa.
        if config.mode.is_none() {
            config.mode = output.current;
        }
        list.push((output.name.clone(), config));
    }
    let external_on = list.iter().any(|(name, config)| config.enabled && !outputs::is_internal(name));
    if lid_closed && external_on {
        for (name, config) in list.iter_mut() {
            if outputs::is_internal(name) {
                config.enabled = false;
            }
        }
    }
    Some(list)
}

/// O plano para o estado atual
pub fn plan(outputs: &[Output], profiles: &Profiles, lid_closed: bool) -> Plan {
    let Some(list) = wanted(outputs, profiles, lid_closed) else { return Plan::NoProfile };
    if !list.iter().any(|(_, config)| config.enabled) {
        return Plan::Refused;
    }
    let all_match = list.iter().zip(outputs).all(|((_, config), output)| config.matches(&output.config()));
    if all_match {
        Plan::Already
    } else {
        Plan::Apply(list)
    }
}

/// Os modos a tentar, em ordem, para ligar uma saída que não liga sozinha: o maior que cabe em 1920x1080
/// (com a taxa mais perto de 60 Hz) antes dos outros, e os que passam disso por último. O preferido do monitor
/// pode ser um que o backend recusa ao religar (5120x2160 numa VM), e o `enable` sozinho escolhe esse.
pub fn fallback_modes(output: &Output) -> Vec<Mode> {
    let small = |m: &&Mode| m.width <= 1920 && m.height <= 1080;
    let mut fits: Vec<Mode> = output.modes.iter().filter(small).copied().collect();
    fits.sort_by_key(|m| (std::cmp::Reverse(m.width * m.height), (m.refresh - 60_000).abs()));
    let mut modes = fits;
    modes.extend(output.modes.iter().filter(|m| !small(m)).copied());
    modes.dedup();
    modes.truncate(RESCUE_MODES);
    modes
}

/// Quantos modos listados a rede de segurança tenta antes do `--custom`
const RESCUE_MODES: usize = 6;
/// O último recurso, que não depende da lista de modos da saída
pub const RESCUE_CUSTOM: &str = "--custom 1280x800";
/// Os passos que ligam sem modo: o `enable` sozinho, duas vezes (o primeiro às vezes pega depois de uma pausa)
const RESCUE_BARE_STEPS: usize = 2;

/// Alguma saída presente e nenhuma ligada? A rede de segurança só age assim.
pub fn needs_rescue(outputs: &[Output]) -> bool {
    !outputs.is_empty() && !outputs.iter().any(|o| o.active)
}

/// Quantos passos tem a rede de segurança para estas saídas: o enable sozinho, um passo por modo tentado
/// (o da saída com mais modos) e o `--custom`.
pub fn rescue_steps(outputs: &[Output]) -> usize {
    let modes = outputs.iter().filter(|o| crate::config::safe_name(&o.name)).map(|o| fallback_modes(o).len()).max();
    RESCUE_BARE_STEPS + modes.unwrap_or(0) + 1
}

/// A rede de segurança: com saídas presentes e nenhuma ligada (um disable do config para um conjunto que
/// não existe mais, um perfil de outro tempo), os comandos que ligam todas, no passo `step`: o `enable`
/// sozinho nos dois primeiros, depois um modo explícito por vez (o do `fallback_modes`), e por fim o
/// `--custom`. None: alguma já está ligada, ou o passo passou do fim.
pub fn rescue_step(outputs: &[Output], step: usize) -> Option<String> {
    if !needs_rescue(outputs) || step >= rescue_steps(outputs) {
        return None;
    }
    let names: Vec<String> = outputs
        .iter()
        .filter(|o| crate::config::safe_name(&o.name))
        .map(|o| {
            let modes = fallback_modes(o);
            match step.checked_sub(RESCUE_BARE_STEPS) {
                None => format!("output {} enable", o.name),
                Some(n) => match modes.get(n) {
                    Some(mode) => format!("output {} enable mode {}", o.name, mode.command()),
                    None => format!("output {} enable mode {RESCUE_CUSTOM}", o.name),
                },
            }
        })
        .collect();
    (!names.is_empty()).then(|| names.join("; "))
}

/// A tampa está fechada? Lê /proc/acpi/button/lid/*/state ("state:      closed"). Sem o arquivo
/// (desktop, VM), aberta.
pub fn lid_closed(root: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(root) else { return false };
    entries.flatten().any(|entry| {
        std::fs::read_to_string(entry.path().join("state")).map(|text| text.contains("closed")).unwrap_or(false)
    })
}

pub const LID_ROOT: &str = "/proc/acpi/button/lid";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Transform;
    use crate::outputs::parse;
    use crate::profiles::Profile;

    fn outputs() -> Vec<Output> {
        parse(&serde_json::json!([
            {"name": "eDP-2", "make": "BOE", "model": "X", "serial": "1", "active": true,
             "rect": {"x": 0, "y": 0}, "scale": 1.25, "transform": "normal",
             "current_mode": {"width": 1920, "height": 1080, "refresh": 60008},
             "modes": [{"width": 1920, "height": 1080, "refresh": 60008}]},
            {"name": "HDMI-A-1", "make": "Dell", "model": "U", "serial": "2", "active": true,
             "rect": {"x": 1536, "y": 0}, "scale": 1.0, "transform": "normal",
             "current_mode": {"width": 2560, "height": 1440, "refresh": 143912},
             "modes": [{"width": 2560, "height": 1440, "refresh": 143912}, {"width": 1920, "height": 1080, "refresh": 60000}]}
        ]))
    }

    fn config(enabled: bool, mode: (i32, i32, i32), x: i32, scale: f64) -> OutputConfig {
        OutputConfig {
            enabled,
            mode: Some(Mode { width: mode.0, height: mode.1, refresh: mode.2 }),
            x,
            y: 0,
            scale,
            transform: Transform::Normal,
            adaptive_sync: false,
            tearing: None,
        }
    }

    fn profiles(edp: OutputConfig, hdmi: OutputConfig) -> Profiles {
        let mut p = Profiles::default();
        p.store(Profile { outputs: [("BOE X 1".to_string(), edp), ("Dell U 2".to_string(), hdmi)].into_iter().collect() });
        p
    }

    #[test]
    fn no_profile_and_already() {
        assert_eq!(plan(&outputs(), &Profiles::default(), false), Plan::NoProfile);
        // O Sway devolve 143912 para o "143.912Hz" pedido, e 1.25 pode vir 1.2500001: já bate, sem laço
        let same = profiles(config(true, (1920, 1080, 60008), 0, 1.2500001), config(true, (2560, 1440, 143900), 1536, 1.0));
        assert_eq!(plan(&outputs(), &same, false), Plan::Already);
    }

    #[test]
    fn applies_the_difference() {
        let moved = profiles(config(true, (1920, 1080, 60008), 2560, 1.25), config(true, (2560, 1440, 143912), 0, 1.0));
        let Plan::Apply(list) = plan(&outputs(), &moved, false) else { panic!("devia aplicar") };
        assert_eq!(list[0].0, "eDP-2");
        assert_eq!(list[0].1.x, 2560);
        assert_eq!(list[1].1.x, 0);
    }

    #[test]
    fn lid_closed_keeps_the_internal_screen_off() {
        let both_on = profiles(config(true, (1920, 1080, 60008), 0, 1.25), config(true, (2560, 1440, 143912), 1536, 1.0));
        let Plan::Apply(list) = plan(&outputs(), &both_on, true) else { panic!("devia desligar a interna") };
        assert!(!list[0].1.enabled);
        assert!(list[1].1.enabled);
        // A interna sozinha no perfil: a tampa não a desliga (seria tela nenhuma)
        let only_internal = profiles(config(true, (1920, 1080, 60008), 0, 1.25), config(false, (2560, 1440, 143912), 0, 1.0));
        let plan_closed = plan(&outputs(), &only_internal, true);
        let Plan::Apply(list) = plan_closed else { panic!("devia desligar a externa") };
        assert!(list[0].1.enabled);
    }

    #[test]
    fn refuses_all_off_and_drops_unknown_modes() {
        let off = profiles(config(false, (1920, 1080, 60008), 0, 1.0), config(false, (2560, 1440, 143912), 0, 1.0));
        assert_eq!(plan(&outputs(), &off, false), Plan::Refused);
        let odd = profiles(config(true, (1920, 1080, 60008), 0, 1.25), config(true, (3840, 2160, 60000), 1536, 1.0));
        let list = wanted(&outputs(), &odd, false).unwrap();
        assert_eq!(list[1].1.mode, Some(Mode { width: 2560, height: 1440, refresh: 143912 }));
    }

    #[test]
    fn rescues_when_every_screen_is_off() {
        let mut list = outputs();
        assert_eq!(rescue_step(&list, 0), None);
        for o in list.iter_mut() {
            o.active = false;
        }
        // Os dois primeiros passos: o enable sozinho, como o Sway o guardou
        for step in 0..2 {
            assert_eq!(rescue_step(&list, step).as_deref(), Some("output eDP-2 enable; output HDMI-A-1 enable"));
        }
        // Depois, um modo explícito por saída: o menor que cabe em 1920x1080 primeiro, o maior por último
        assert_eq!(
            rescue_step(&list, 2).as_deref(),
            Some("output eDP-2 enable mode 1920x1080@60.008Hz; output HDMI-A-1 enable mode 1920x1080@60.000Hz")
        );
        assert_eq!(rescue_step(&[], 0), None);
    }

    fn virtual_head() -> Vec<Output> {
        // A saída da VM: o modo preferido (e maior) é o 5120x2160, que o backend recusa ao religar
        parse(&serde_json::json!([
            {"name": "Virtual-2", "make": "Red Hat, Inc.", "model": "QEMU Monitor", "serial": "Unknown", "active": false,
             "rect": {"x": 0, "y": 0}, "scale": 1.0, "transform": "normal",
             "modes": [{"width": 5120, "height": 2160, "refresh": 59999}, {"width": 1280, "height": 800, "refresh": 59999},
                       {"width": 1920, "height": 1080, "refresh": 60000}]}
        ]))
    }

    #[test]
    fn the_rescue_leaves_the_refused_first_mode_for_last() {
        let list = virtual_head();
        let steps: Vec<String> = (0..rescue_steps(&list)).map(|n| rescue_step(&list, n).unwrap()).collect();
        assert_eq!(
            steps,
            [
                "output Virtual-2 enable",
                "output Virtual-2 enable",
                // O maior modo que cabe em 1920x1080 vem antes do enorme que o backend recusa
                "output Virtual-2 enable mode 1920x1080@60.000Hz",
                "output Virtual-2 enable mode 1280x800@59.999Hz",
                "output Virtual-2 enable mode 5120x2160@59.999Hz",
                "output Virtual-2 enable mode --custom 1280x800",
            ]
        );
    }

    #[test]
    fn the_last_rescue_step_is_the_custom_mode_even_without_listed_modes() {
        let mut list = virtual_head();
        list[0].modes.clear();
        let steps: Vec<String> = (0..rescue_steps(&list)).map(|n| rescue_step(&list, n).unwrap()).collect();
        assert_eq!(steps.last().map(String::as_str), Some("output Virtual-2 enable mode --custom 1280x800"));
        assert_eq!(steps.len(), 3);
        assert_eq!(rescue_step(&list, 3), None);
    }

    #[test]
    fn the_rescue_tries_few_modes_and_stops_when_a_screen_is_on() {
        let mut list = virtual_head();
        list[0].modes = (0..40).map(|n| Mode { width: 1000 + n, height: 700, refresh: 60000 }).collect();
        assert_eq!(rescue_steps(&list), 2 + 6 + 1);
        list[0].active = true;
        assert_eq!(rescue_step(&list, 2), None);
    }

    #[test]
    fn an_output_without_a_profile_mode_gets_its_current_one() {
        let odd = profiles(config(true, (1920, 1080, 60008), 0, 1.25), config(true, (3840, 2160, 60000), 1536, 1.0));
        let list = wanted(&outputs(), &odd, false).unwrap();
        let current = Mode { width: 2560, height: 1440, refresh: 143912 };
        assert_eq!(list[1].1.mode, Some(current));
        assert!(list[1].1.sway_args().starts_with("enable mode 2560x1440@143.912Hz pos 1536 0"));
        // Sem modo conhecido (a saída está desligada), fica sem modo: o Sway escolhe
        let mut off = outputs();
        off[1].active = false;
        off[1].current = None;
        assert_eq!(wanted(&off, &odd, false).unwrap()[1].1.mode, None);
    }

    #[test]
    fn reads_the_lid() {
        let dir = std::env::temp_dir().join(format!("swaydesk-displays-lid-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!lid_closed(&dir));
        std::fs::create_dir_all(dir.join("LID0")).unwrap();
        std::fs::write(dir.join("LID0/state"), "state:      open\n").unwrap();
        assert!(!lid_closed(&dir));
        std::fs::write(dir.join("LID0/state"), "state:      closed\n").unwrap();
        assert!(lid_closed(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
