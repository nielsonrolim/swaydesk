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

/// O /sys/class/drm, com um cardN-<porta> por saída (os nomes que o Sway usa)
pub const DRM_ROOT: &str = "/sys/class/drm";

/// As saídas que não são da placa principal, a primeira do `WLR_DRM_DEVICES` (`devices`; quem o define é o
/// sway-session). Vazio com uma placa só.
pub fn other_card_outputs(outputs: &[Output], devices: Option<&str>, drm: &Path) -> Vec<String> {
    let Some((main, _)) = devices.and_then(|d| d.split_once(':')) else { return Vec::new() };
    let Some(main) = Path::new(main).file_name().and_then(|n| n.to_str()) else { return Vec::new() };
    outputs.iter().filter(|o| !drm.join(format!("{main}-{}", o.name)).exists()).map(|o| o.name.clone()).collect()
}

/// As de [`other_card_outputs`] de que a rede de segurança pode desistir: nenhuma, se nenhuma saída é da principal
pub fn second_card_outputs(outputs: &[Output], devices: Option<&str>, drm: &Path) -> Vec<String> {
    let others = other_card_outputs(outputs, devices, drm);
    if others.len() == outputs.len() {
        return Vec::new();
    }
    others
}

/// As saídas de que o resgate desistiu (`given`) e que continuam sem mostrar nada. Uma que acendeu sai da lista; uma
/// desplugada fica, porque o Sway também lembra do `disable` dela
pub fn still_given_up(given: &[String], outputs: &[Output]) -> Vec<String> {
    let lit = |name: &String| outputs.iter().any(|o| &o.name == name && o.active && o.power && o.current.is_some());
    given.iter().filter(|name| !lit(name)).cloned().collect()
}

/// A lista depois de um resgate: as que ele deixou desligadas (`off`) e as de antes que estão desplugadas
pub fn given_up_after(before: &[String], outputs: &[Output], off: &[String]) -> Vec<String> {
    let away = before.iter().filter(|name| !outputs.iter().any(|o| &o.name == *name));
    off.iter().chain(away).cloned().collect()
}

/// O `disable`, de novo, das saídas de que o resgate desistiu ([`still_given_up`]). O reload relê o config e esquece o de
/// antes (`reread`): o Sway tenta a segunda placa outra vez, o commit falha, e no próximo `power on` ela passa por ligada sem
/// mostrar nada. Aí o [`needs_rescue`] não veria a tela da principal apagada. None: nada a desligar
pub fn drop_again(outputs: &[Output], given: &[String], reread: bool) -> Option<String> {
    let names: Vec<String> = outputs
        .iter()
        .filter(|o| given.contains(&o.name) && (reread || o.active) && crate::config::safe_name(&o.name))
        .map(|o| format!("output {} disable", o.name))
        .collect();
    (!names.is_empty()).then(|| names.join("; "))
}

/// As saídas da segunda placa que a rede de segurança pode desligar: nenhuma, se só há essas
fn expendable<'a>(outputs: &[Output], second: &'a [String]) -> &'a [String] {
    if outputs.iter().all(|o| second.contains(&o.name)) {
        return &[];
    }
    second
}

/// O resgate fora da troca de conjunto e do reload (a volta da suspensão, um `power on`), com o mesmo conjunto: só com
/// uma segunda placa, que pode ter apagado a tela da principal. Com uma placa só, uma mudança feita à mão não é
/// desfeita. `gave_up`: o último resgate não ligou nada; os comandos dele também geram eventos, e ele se repetiria sem fim.
pub fn rescue_between_sets(outputs: &[Output], second: &[String], gave_up: bool) -> bool {
    !gave_up && needs_rescue(outputs) && !expendable(outputs, second).is_empty()
}

/// Quantas vezes o serviço olha de novo, sem evento, enquanto nenhuma tela está ligada
const LOOKS: usize = 30;

/// Sem nenhuma tela ligada e com duas placas, olhar de novo daqui a pouco? Plugar um monitor numa placa que não recebe a
/// imagem apaga tudo em dois tempos (visto numa VM): a tela da principal sai, o serviço confere, e só depois a outra aparece,
/// desligada, sem evento nenhum do Sway. `looks`: quantas vezes já olhou desde o último evento
pub fn look_again(outputs: &[Output], two_cards: bool, looks: usize) -> bool {
    two_cards && looks < LOOKS && !outputs.iter().any(|o| o.active)
}

/// Quantos passos tem a rede de segurança para estas saídas: o enable sozinho, com uma segunda placa o enable só
/// das telas da principal, um passo por modo tentado (o da saída com mais modos) e o `--custom`.
pub fn rescue_steps(outputs: &[Output], second: &[String]) -> usize {
    let modes = outputs.iter().filter(|o| crate::config::safe_name(&o.name)).map(|o| fallback_modes(o).len()).max();
    let alone = usize::from(!expendable(outputs, second).is_empty());
    RESCUE_BARE_STEPS + alone + modes.unwrap_or(0) + 1
}

/// A rede de segurança: com saídas presentes e nenhuma ligada (um disable do config para um conjunto que
/// não existe mais, um perfil de outro tempo), os comandos que ligam todas, no passo `step`: o `enable`
/// sozinho nos dois primeiros, depois um modo explícito por vez (o do `fallback_modes`), e por fim o
/// `--custom`. None: alguma já está ligada, ou o passo passou do fim.
/// `second`: as saídas da segunda placa (`second_card_outputs`). O Sway liga todas as telas num commit só, e uma placa
/// que não consegue receber a imagem (sem driver 3D, ou com ele quebrado) deixa apagada também a tela da principal:
/// depois dos dois primeiros passos, elas ficam desligadas.
pub fn rescue_step(outputs: &[Output], second: &[String], step: usize) -> Option<String> {
    if !needs_rescue(outputs) || step >= rescue_steps(outputs, second) {
        return None;
    }
    let second = expendable(outputs, second);
    let bare = RESCUE_BARE_STEPS + usize::from(!second.is_empty());
    let names: Vec<String> = outputs
        .iter()
        .filter(|o| crate::config::safe_name(&o.name))
        .map(|o| {
            if step >= RESCUE_BARE_STEPS && second.contains(&o.name) {
                return format!("output {} disable", o.name);
            }
            let modes = fallback_modes(o);
            match step.checked_sub(bare) {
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
        assert_eq!(rescue_step(&list, &[], 0), None);
        for o in list.iter_mut() {
            o.active = false;
        }
        // Os dois primeiros passos: o enable sozinho, como o Sway o guardou
        for step in 0..2 {
            assert_eq!(rescue_step(&list, &[], step).as_deref(), Some("output eDP-2 enable; output HDMI-A-1 enable"));
        }
        // Depois, um modo explícito por saída: o menor que cabe em 1920x1080 primeiro, o maior por último
        assert_eq!(
            rescue_step(&list, &[], 2).as_deref(),
            Some("output eDP-2 enable mode 1920x1080@60.008Hz; output HDMI-A-1 enable mode 1920x1080@60.000Hz")
        );
        assert_eq!(rescue_step(&[], &[], 0), None);
    }

    #[test]
    fn the_rescue_gives_up_the_second_card_after_the_bare_steps() {
        // O commit do Sway é um só para todas as telas: uma placa que não recebe a imagem deixa as duas apagadas
        let mut list = outputs();
        for o in list.iter_mut() {
            o.active = false;
        }
        let second = ["HDMI-A-1".to_string()];
        let steps: Vec<String> =
            (0..rescue_steps(&list, &second)).map(|n| rescue_step(&list, &second, n).unwrap()).collect();
        assert_eq!(steps[..2], ["output eDP-2 enable; output HDMI-A-1 enable"; 2]);
        assert_eq!(steps[2], "output eDP-2 enable; output HDMI-A-1 disable");
        assert_eq!(steps[3], "output eDP-2 enable mode 1920x1080@60.008Hz; output HDMI-A-1 disable");
        assert!(steps[3..].iter().all(|s| s.ends_with("output HDMI-A-1 disable")), "{steps:?}");
        assert_eq!(rescue_step(&list, &second, steps.len()), None);
    }

    #[test]
    fn a_screen_that_is_on_keeps_the_rescue_away() {
        // A tampa fechada, com só o monitor da segunda placa ligado, é um estado normal
        let mut list = outputs();
        list[0].active = false;
        list[1].active = true;
        let second = ["HDMI-A-1".to_string()];
        assert_eq!(rescue_step(&list, &second, 0), None);
        assert_eq!(rescue_step(&list, &second, 2), None);
        assert!(!rescue_between_sets(&list, &second, false));
    }

    #[test]
    fn with_the_same_screens_the_rescue_is_only_for_two_cards_and_never_repeats() {
        let mut list = outputs();
        for o in list.iter_mut() {
            o.active = false;
        }
        let second = ["HDMI-A-1".to_string()];
        assert!(rescue_between_sets(&list, &second, false));
        assert!(!rescue_between_sets(&list, &second, true));
        assert!(!rescue_between_sets(&list, &[], false));
        // Só telas da segunda placa: não há uma principal para salvar
        assert!(!rescue_between_sets(&list[1..], &second, false));
    }

    #[test]
    fn the_rescue_never_turns_off_the_only_screens_there_are() {
        // A tampa fechada, ou um PC com os monitores só na segunda placa
        let mut list = outputs();
        list.remove(0);
        list[0].active = false;
        let second = ["HDMI-A-1".to_string()];
        assert_eq!(rescue_steps(&list, &second), rescue_steps(&list, &[]));
        for step in 0..rescue_steps(&list, &second) {
            assert_eq!(rescue_step(&list, &second, step), rescue_step(&list, &[], step));
        }
    }

    #[test]
    fn the_outputs_of_the_second_card_come_from_the_kernel_names() {
        let drm = std::env::temp_dir().join(format!("displays-drm-{}", std::process::id()));
        for dir in ["card0-HDMI-A-1", "card1-eDP-2"] {
            std::fs::create_dir_all(drm.join(dir)).unwrap();
        }
        let both = Some("/dev/dri/card1:/dev/dri/card0");
        assert_eq!(second_card_outputs(&outputs(), both, &drm), ["HDMI-A-1"]);
        // Uma placa só, sem a variável, ou a principal sem nenhuma das telas: ninguém é da segunda
        for devices in [None, Some(""), Some("/dev/dri/card1"), Some("/dev/dri/card7:/dev/dri/card0")] {
            assert!(second_card_outputs(&outputs(), devices, &drm).is_empty(), "{devices:?}");
        }
        // Um computador de mesa com o único monitor na outra placa: não há de quem desistir, mas ao acordar ele conta
        let only = &outputs()[1..];
        assert!(second_card_outputs(only, both, &drm).is_empty());
        assert_eq!(other_card_outputs(only, both, &drm), ["HDMI-A-1"]);
        assert!(other_card_outputs(only, Some("/dev/dri/card1"), &drm).is_empty());
        std::fs::remove_dir_all(&drm).unwrap();
    }

    #[test]
    fn a_reload_does_not_bring_back_the_outputs_the_rescue_gave_up() {
        let given = ["HDMI-A-1".to_string()];
        let mut list = outputs();
        // Acendeu na nova tentativa do Sway: esquece
        assert!(still_given_up(&given, &list).is_empty());
        // Ligada sem mostrar nada (o fim de um power off e on depois do reload): desliga, e o resgate volta a ver
        list[1].power = false;
        list[1].current = None;
        list[0].active = false;
        assert_eq!(still_given_up(&given, &list), given);
        assert!(!needs_rescue(&list));
        assert_eq!(drop_again(&list, &given, false).as_deref(), Some("output HDMI-A-1 disable"));
        list[1].active = false;
        assert!(needs_rescue(&list));
        // Já desligada: só o reload pede de novo
        assert_eq!(drop_again(&list, &given, false), None);
        assert_eq!(drop_again(&list, &given, true).as_deref(), Some("output HDMI-A-1 disable"));
        // Desplugada: continua na lista, sem comando
        assert_eq!(still_given_up(&given, &list[..1]), given);
        assert_eq!(drop_again(&list[..1], &given, true), None);
        assert_eq!(drop_again(&outputs(), &[], true), None);
    }

    #[test]
    fn a_rescue_remembers_the_given_up_output_that_is_unplugged() {
        let names = |list: &[&str]| list.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        let before = names(&["DP-3", "HDMI-A-1"]);
        // A DP-3 não está plugada: o Sway ainda lembra do disable dela
        assert_eq!(given_up_after(&before, &outputs(), &names(&["HDMI-A-1"])), names(&["HDMI-A-1", "DP-3"]));
        // As presentes que o resgate ligou saem
        assert_eq!(given_up_after(&before, &outputs(), &[]), names(&["DP-3"]));
    }

    #[test]
    fn with_two_cards_and_no_screen_the_service_looks_again_for_a_while() {
        let mut list = outputs();
        assert!(!look_again(&list, true, 0));
        list.iter_mut().for_each(|o| o.active = false);
        // Também sem saída nenhuma: a da principal saiu e a outra ainda não apareceu
        assert!(look_again(&list, true, 0) && look_again(&[], true, LOOKS - 1));
        assert!(!look_again(&list, true, LOOKS));
        assert!(!look_again(&list, false, 0));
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
        let steps: Vec<String> = (0..rescue_steps(&list, &[])).map(|n| rescue_step(&list, &[], n).unwrap()).collect();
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
        let steps: Vec<String> = (0..rescue_steps(&list, &[])).map(|n| rescue_step(&list, &[], n).unwrap()).collect();
        assert_eq!(steps.last().map(String::as_str), Some("output Virtual-2 enable mode --custom 1280x800"));
        assert_eq!(steps.len(), 3);
        assert_eq!(rescue_step(&list, &[], 3), None);
    }

    #[test]
    fn the_rescue_tries_few_modes_and_stops_when_a_screen_is_on() {
        let mut list = virtual_head();
        list[0].modes = (0..40).map(|n| Mode { width: 1000 + n, height: 700, refresh: 60000 }).collect();
        assert_eq!(rescue_steps(&list, &[]), 2 + 6 + 1);
        list[0].active = true;
        assert_eq!(rescue_step(&list, &[], 2), None);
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
