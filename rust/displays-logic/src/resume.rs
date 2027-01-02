//! A volta da suspensão com um monitor na segunda placa de vídeo. O driver proprietário da NVIDIA apaga o estado das telas
//! ao suspender (o `drm_mode_config_reset` do `nv_drm_suspend_resume`) e não o refaz ao acordar: deixa isso a quem desenha
//! a tela. O wlroots não sabe, continua a mandar só quadros, e todos são recusados (o "Page-flip failed" e o "Atomic commit
//! failed: Invalid argument" do sway.log): o monitor fica preto, com o Sway e o kernel dizendo que ele está ligado. Desligar
//! e religar a energia dele obriga o Sway a reconfigurar. Os outros drivers usam o caminho comum do kernel, que refaz o
//! estado: neles, só com o sintoma, a placa dormindo com o monitor dado como ligado.
use std::path::Path;

use crate::outputs::Output;

/// Quantas vezes desligar e religar antes de desistir
pub const TRIES: usize = 3;
/// Entre o desligar e o religar (ms): o tempo que se viu funcionar
const OFF_MS: u64 = 3000;
/// Entre um comando e a conferência (ms)
const CHECK_MS: u64 = 500;
/// Depois de religar, as esperas (ms) antes de cada olhada na placa: a que não mostra nada leva alguns segundos para dormir
const WATCH_MS: [u64; 2] = [3000, 5000];

/// O que a volta precisa do sistema; nos testes, um faz de conta
pub trait Screens {
    /// None: não se sabe (o Sway não respondeu, ou outra sessão está na tela)
    fn outputs(&mut self) -> Option<Vec<Output>>;
    fn run(&mut self, commands: &str);
    /// A placa desta saída está dormindo? Uma placa que mostra um monitor não dorme
    fn asleep(&mut self, name: &str) -> bool;
    fn sleep(&mut self, ms: u64);
    /// Uma linha no log
    fn log(&mut self, text: &str);
}

/// A pasta da placa de uma saída: /sys/class/drm/card0 para o card0-HDMI-A-5
fn card_of(name: &str, drm: &Path) -> Option<std::path::PathBuf> {
    let suffix = format!("-{name}");
    std::fs::read_dir(drm).ok()?.flatten().find_map(|entry| {
        let file = entry.file_name().into_string().ok()?;
        let card = file.strip_suffix(&suffix)?;
        let number = card.strip_prefix("card")?;
        (!number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())).then(|| drm.join(card))
    })
}

/// A placa da saída usa o driver proprietário da NVIDIA?
fn is_nvidia(name: &str, drm: &Path) -> bool {
    let driver = card_of(name, drm).and_then(|card| std::fs::read_link(card.join("device/driver")).ok());
    driver.is_some_and(|d| d.file_name().is_some_and(|n| n == "nvidia"))
}

/// A placa da saída está dormindo (o runtime PM do kernel)? Sem essa informação, não
pub fn card_asleep(name: &str, drm: &Path) -> bool {
    let status = card_of(name, drm).and_then(|card| std::fs::read_to_string(card.join("device/power/runtime_status")).ok());
    status.is_some_and(|s| s.trim() == "suspended")
}

/// As saídas a olhar depois de acordar: da segunda placa (`plan::second_card_outputs`) e que o Sway dá como acesas (uma
/// apagada pela inatividade já é reconfigurada quando a pessoa volta). As da NVIDIA, a religar já; as outras, só com o sintoma.
pub fn to_check(outputs: &[Output], second: &[String], drm: &Path) -> (Vec<String>, Vec<String>) {
    outputs
        .iter()
        .filter(|o| o.active && o.power && second.contains(&o.name) && crate::config::safe_name(&o.name))
        .map(|o| o.name.clone())
        .partition(|name| is_nvidia(name, drm))
}

/// Manda `power on` ou `power off` até o Sway mostrar que pegou. O kernel recusa desligar uma tela que o driver já apagou (o
/// "Backend commit failed"), e o `on` reconfigura mesmo assim. Devolve se pegou; sem resposta do Sway, não se sabe
fn set_power(screens: &mut impl Screens, names: &[String], on: bool, tries: usize) -> bool {
    let word = if on { "on" } else { "off" };
    for _ in 0..tries {
        let command: Vec<String> = names.iter().map(|n| format!("output {n} power {word}")).collect();
        screens.run(&command.join("; "));
        screens.sleep(CHECK_MS);
        let now = screens.outputs();
        if now.is_some_and(|now| !now.iter().any(|o| o.active && o.power != on && names.contains(&o.name))) {
            return true;
        }
    }
    false
}

/// Olha as saídas por alguns segundos: as que o Sway dá como acesas numa placa dormindo. Uma que sumiu (o cabo tirado) ou
/// que alguém apagou enquanto isso não conta. None: o Sway não respondeu, e não se sabe
fn dark(screens: &mut impl Screens, names: &[String]) -> Option<Vec<String>> {
    for _ in 0..TRIES {
        let mut answered = false;
        for pause in WATCH_MS {
            screens.sleep(pause);
            let now = screens.outputs();
            answered = now.is_some();
            let found: Vec<String> = now
                .iter()
                .flatten()
                .filter(|o| o.active && o.power && names.contains(&o.name))
                .filter(|o| screens.asleep(&o.name))
                .map(|o| o.name.clone())
                .collect();
            if !found.is_empty() {
                return Some(found);
            }
        }
        if answered {
            return Some(Vec::new());
        }
    }
    None
}

/// A energia destas, que estavam pretas, acabou de voltar, e isso as reconfigura: quais continuam pretas? Só olha, sem apagar nada outra
/// vez. Uma que não se vê acesa nas duas olhadas (apagou de novo, ou um programa acordou a placa por um instante) continua preta. None: o
/// Sway não respondeu
pub fn recheck(screens: &mut impl Screens, names: &[String]) -> Option<Vec<String>> {
    let mut dark = Vec::new();
    for pause in WATCH_MS {
        let now = (0..TRIES).find_map(|_| {
            screens.sleep(pause);
            screens.outputs()
        })?;
        let mut lit = |name: &String| now.iter().any(|o| o.name == *name && o.active && o.power) && !screens.asleep(name);
        dark.extend(names.iter().filter(|name| !lit(name)).cloned());
    }
    Some(names.iter().filter(|name| dark.contains(name)).cloned().collect())
}

/// As de `dark` a olhar outra vez: a energia voltou entre `before` e `now`
pub fn to_recheck(dark: &[String], before: &[Output], now: &[Output]) -> Vec<String> {
    let power = |list: &[Output], name: &str| list.iter().any(|o| o.name == name && o.active && o.power);
    dark.iter().filter(|name| power(now, name) && !power(before, name)).cloned().collect()
}

/// Desliga e religa `sure`, e as de `maybe` que estiverem apagadas ([`to_check`]); confere, e repete só as que não
/// voltaram. Devolve as que continuaram apagadas; None: o Sway não respondeu, e não se sabe. A última ordem é sempre a de ligar
pub fn recover(screens: &mut impl Screens, sure: Vec<String>, maybe: &[String]) -> Option<Vec<String>> {
    let mut names = if sure.is_empty() { dark(screens, maybe) } else { Some(sure) };
    for n in 1..=TRIES {
        let Some(mut list) = names.take_if(|list| !list.is_empty()) else { break };
        screens.log(&format!("after sleep: turning {} off and on ({n} of {TRIES})", list.join(", ")));
        set_power(screens, &list, false, 2);
        screens.sleep(OFF_MS);
        let lit = set_power(screens, &list, true, 5);
        // Depois da primeira vez, também olha as que só são religadas com o sintoma (com três placas)
        if n == 1 {
            let others: Vec<String> = maybe.iter().filter(|name| !list.contains(name)).cloned().collect();
            list.extend(others);
        }
        names = if lit { dark(screens, &list) } else { Some(list) };
    }
    match &names {
        Some(names) if names.is_empty() => {}
        Some(names) => screens.log(&format!("after sleep: still dark: {}", names.join(", "))),
        None => screens.log("after sleep: Sway did not answer, so the monitor could not be checked"),
    }
    names
}

/// Quantas vezes esperar o Sway responder logo depois de acordar, com 1 s entre elas (cada pergunta já espera 3 s)
const ANSWER_TRIES: usize = 10;

/// A volta da suspensão, do começo ao fim. `others`: as saídas que não são da placa principal (`plan::other_card_outputs`). `before`: as
/// que já estavam pretas; uma delas apagada pela inatividade não é conferida, e continua preta. Devolve as que continuaram apagadas; None: o
/// Sway não respondeu, e não se sabe
pub fn after_sleep(screens: &mut impl Screens, others: impl Fn(&[Output]) -> Vec<String>, before: &[String], drm: &Path) -> Option<Vec<String>> {
    let mut list = None;
    for _ in 0..ANSWER_TRIES {
        list = screens.outputs();
        if list.is_some() {
            break;
        }
        screens.sleep(1000);
    }
    let Some(list) = list else {
        screens.log("after sleep: Sway did not answer, so the monitor could not be checked");
        return None;
    };
    let unknown = |name: &&String| list.iter().any(|o| o.name == **name && o.active && !o.power);
    let unknown: Vec<String> = before.iter().filter(unknown).cloned().collect();
    let (sure, maybe) = to_check(&list, &others(&list), drm);
    if sure.is_empty() && maybe.is_empty() {
        return Some(unknown);
    }
    screens.log(&format!("after sleep: checking the other graphics card's: {}", [&sure[..], &maybe[..]].concat().join(", ")));
    let dark = recover(screens, sure, &maybe);
    if dark.as_ref().is_some_and(Vec::is_empty) {
        screens.log("after sleep: done");
    }
    dark.map(|names| [names, unknown].concat())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outputs::parse;

    fn outputs(external_power: bool) -> Vec<Output> {
        parse(&serde_json::json!([
            {"name": "eDP-1", "active": true, "power": true, "current_mode": {"width": 2560, "height": 1600, "refresh": 165000}},
            {"name": "HDMI-A-5", "active": true, "power": external_power,
             "current_mode": {"width": 2560, "height": 1080, "refresh": 60000}}
        ]))
    }

    /// Um Sway com o monitor preto: acende depois de `cycles` voltas completas; recusa os primeiros `lost` comandos
    struct Fake {
        list: Vec<Output>,
        cycles: usize,
        lost: usize,
        unplug_at: usize,
        /// O kernel recusa desligar uma tela que o driver já apagou: o Sway continua a dizer que ela está ligada
        refuses_off: bool,
        /// Quantas perguntas o Sway deixa sem resposta
        mute: usize,
        /// A pessoa apaga a tela depois deste comando
        user_off_at: usize,
        asked_after_lit: bool,
        logs: Vec<String>,
        ran: Vec<String>,
    }

    impl Fake {
        fn new(cycles: usize) -> Self {
            Fake { list: outputs(true), cycles, lost: 0, unplug_at: usize::MAX, refuses_off: false, mute: 0, user_off_at: usize::MAX, asked_after_lit: false, logs: Vec::new(), ran: Vec::new() }
        }
        fn count(&self, word: &str) -> usize {
            self.ran.iter().filter(|c| c.ends_with(word)).count()
        }
    }

    impl Screens for Fake {
        fn outputs(&mut self) -> Option<Vec<Output>> {
            if self.mute > 0 {
                self.mute -= 1;
                return None;
            }
            if self.ran.len() >= self.user_off_at && self.asked_after_lit {
                self.list[1].power = false;
            }
            self.asked_after_lit = self.ran.len() >= self.user_off_at;
            Some(self.list.clone())
        }
        fn run(&mut self, commands: &str) {
            self.ran.push(commands.to_string());
            if self.ran.len() >= self.unplug_at {
                self.list.truncate(1);
                return;
            }
            if self.lost > 0 {
                self.lost -= 1;
                return;
            }
            let on = commands.ends_with("power on");
            if !on && self.refuses_off {
                return;
            }
            if on {
                self.cycles = self.cycles.saturating_sub(1);
            }
            self.list[1].power = on;
        }
        fn asleep(&mut self, _: &str) -> bool {
            self.cycles > 0
        }
        fn sleep(&mut self, _: u64) {}
        fn log(&mut self, text: &str) {
            self.logs.push(text.to_string());
        }
    }

    /// Tudo conferido e aceso?
    fn lit(sway: &mut Fake, sure: Vec<String>, maybe: &[String]) -> bool {
        recover(sway, sure, maybe).is_some_and(|dark| dark.is_empty())
    }

    #[test]
    fn a_monitor_that_stays_dark_is_reported() {
        assert_eq!(after_sleep(&mut Fake::new(99), |_| external(), &[], &nvidia_drm("lost")), Some(external()));
        assert_eq!(after_sleep(&mut Fake::new(1), |_| external(), &[], &nvidia_drm("back")), Some(Vec::new()));
        let mut mute = Fake::new(1);
        mute.mute = usize::MAX;
        assert_eq!(after_sleep(&mut mute, |_| external(), &[], &nvidia_drm("silent")), None);
    }

    #[test]
    fn a_dark_monitor_is_looked_at_again_when_its_power_returns() {
        let (on, off) = (outputs(true), outputs(false));
        assert_eq!(to_recheck(&external(), &off, &on), external());
        assert_eq!(to_recheck(&external(), &on, &on), [""; 0]);
        assert_eq!(to_recheck(&external(), &on, &off), [""; 0]);
        assert_eq!(to_recheck(&[], &off, &on), [""; 0]);
    }

    #[test]
    fn looking_again_clears_only_a_monitor_seen_lit() {
        assert_eq!(recheck(&mut Fake::new(0), &external()), Some(Vec::new()));
        assert_eq!(recheck(&mut Fake::new(1), &external()), Some(external()));
        // Apagou de novo, ou outra sessão tomou a tela, no meio da olhada: não se sabe, e continua preto
        let mut sway = Fake::new(0);
        sway.list = outputs(false);
        assert_eq!(recheck(&mut sway, &external()), Some(external()));
        sway.list.clear();
        assert_eq!(recheck(&mut sway, &external()), Some(external()));
        assert!(sway.ran.is_empty());
        // Um Sway lento a responder é perguntado de novo
        let mut slow = Fake::new(0);
        slow.mute = TRIES - 1;
        assert_eq!(recheck(&mut slow, &external()), Some(Vec::new()));
        slow.mute = usize::MAX;
        assert_eq!(recheck(&mut slow, &external()), None);
    }

    /// Apagado pela inatividade, não há como conferir: um que já estava preto continua na lista
    #[test]
    fn a_dark_monitor_that_is_powered_off_is_still_dark() {
        let mut sway = Fake::new(99);
        sway.list = outputs(false);
        assert_eq!(after_sleep(&mut sway, |_| external(), &external(), &nvidia_drm("idle")), Some(external()));
        assert_eq!(after_sleep(&mut sway, |_| external(), &[], &nvidia_drm("idle2")), Some(Vec::new()));
        // Tirado, ou conferido e aceso: sai dela
        sway.list.pop();
        assert_eq!(after_sleep(&mut sway, |_| external(), &external(), &nvidia_drm("gone")), Some(Vec::new()));
        assert_eq!(after_sleep(&mut Fake::new(1), |_| external(), &external(), &nvidia_drm("fine")), Some(Vec::new()));
    }

    fn external() -> Vec<String> {
        vec!["HDMI-A-5".to_string()]
    }

    #[test]
    fn one_cycle_brings_the_monitor_back_and_the_main_screen_is_never_touched() {
        let mut sway = Fake::new(1);
        assert!(lit(&mut sway, external(), &[]));
        assert_eq!(sway.ran, ["output HDMI-A-5 power off", "output HDMI-A-5 power on"]);
    }

    #[test]
    fn a_refused_command_is_sent_again() {
        let mut sway = Fake::new(1);
        sway.lost = 1;
        assert!(lit(&mut sway, external(), &[]));
        assert_eq!((sway.count("off"), sway.count("on")), (2, 1));
    }

    #[test]
    fn it_is_turned_on_again_even_if_turning_it_off_is_refused() {
        let mut sway = Fake::new(1);
        sway.refuses_off = true;
        assert!(lit(&mut sway, external(), &[]));
        assert_eq!((sway.count("off"), sway.count("on")), (2, 1));
    }

    #[test]
    fn with_another_driver_only_a_dark_monitor_is_touched() {
        let mut healthy = Fake::new(0);
        assert!(lit(&mut healthy, Vec::new(), &external()));
        assert!(healthy.ran.is_empty());
        let mut sick = Fake::new(1);
        assert!(lit(&mut sick, Vec::new(), &external()));
        assert_eq!(sick.ran, ["output HDMI-A-5 power off", "output HDMI-A-5 power on"]);
        // As mesmas tentativas da NVIDIA
        let mut lost = Fake::new(99);
        assert!(!lit(&mut lost, Vec::new(), &external()));
        assert_eq!(lost.count("off"), TRIES);
    }

    #[test]
    fn a_monitor_that_stays_dark_is_cycled_a_few_times_and_ends_turned_on() {
        let mut sway = Fake::new(2);
        assert!(lit(&mut sway, external(), &[]));
        assert_eq!(sway.count("off"), 2);
        let mut sway = Fake::new(99);
        assert!(!lit(&mut sway, external(), &[]));
        assert_eq!(sway.count("off"), TRIES);
        assert!(sway.ran.last().unwrap().ends_with("power on") && sway.list[1].power);
    }

    fn logged(sway: &Fake, text: &str) -> bool {
        sway.logs.iter().any(|l| l.contains(text))
    }

    #[test]
    fn a_sway_that_is_slow_to_answer_is_asked_again() {
        let mut sway = Fake::new(1);
        sway.mute = 4;
        after_sleep(&mut sway, |_| external(), &[], &nvidia_drm("slow"));
        assert_eq!((sway.count("off"), sway.count("on")), (1, 1));
        assert!(logged(&sway, "done"));
    }

    #[test]
    fn a_sway_that_never_answers_is_not_called_done() {
        let mut sway = Fake::new(1);
        sway.mute = usize::MAX;
        after_sleep(&mut sway, |_| external(), &[], &nvidia_drm("mute"));
        assert!(logged(&sway, "did not answer") && !logged(&sway, "done"));
        // Também se ele para de responder no meio: a última ordem continua a ser a de ligar
        let mut sway = Fake::new(1);
        sway.mute = usize::MAX;
        assert!(!lit(&mut sway, external(), &[]));
        assert!(sway.ran.last().unwrap().ends_with("power on") && !logged(&sway, "done"));
    }

    #[test]
    fn a_screen_someone_turns_off_meanwhile_stays_off() {
        let mut sway = Fake::new(1);
        sway.user_off_at = 2;
        assert!(lit(&mut sway, external(), &[]));
        assert_eq!((sway.count("off"), sway.count("on"), sway.list[1].power), (1, 1, false));
    }

    #[test]
    fn a_monitor_unplugged_meanwhile_is_forgotten() {
        let mut sway = Fake::new(99);
        sway.unplug_at = 2;
        assert!(lit(&mut sway, external(), &[]));
        assert_eq!(sway.ran.len(), 2);
    }

    fn card(drm: &Path, n: &str, driver: &str, status: &str, out: &str) {
        std::fs::create_dir_all(drm.join(format!("{n}-{out}"))).unwrap();
        std::fs::create_dir_all(drm.join(n).join("device/power")).unwrap();
        std::fs::write(drm.join(n).join("device/power/runtime_status"), format!("{status}\n")).unwrap();
        let link = drm.join(n).join("device/driver");
        let _ = std::fs::remove_file(&link);
        std::os::unix::fs::symlink(format!("../../bus/pci/drivers/{driver}"), link).unwrap();
    }

    /// A Intel com a tela interna e a NVIDIA, dormindo, com o monitor
    fn nvidia_drm(name: &str) -> std::path::PathBuf {
        let drm = std::env::temp_dir().join(format!("displays-resume-{name}-{}", std::process::id()));
        card(&drm, "card1", "i915", "active", "eDP-1");
        card(&drm, "card0", "nvidia", "suspended", "HDMI-A-5");
        drm
    }

    #[test]
    fn only_lit_outputs_of_the_second_card() {
        let drm = nvidia_drm("lit");
        let none = (Vec::new(), Vec::new());
        assert_eq!(to_check(&outputs(true), &external(), &drm), (external(), Vec::new()));
        assert!(card_asleep("HDMI-A-5", &drm) && !card_asleep("eDP-1", &drm) && !card_asleep("DP-9", &drm));
        // Apagado pela inatividade, ou uma placa só: nada a fazer
        assert_eq!(to_check(&outputs(false), &external(), &drm), none);
        assert_eq!(to_check(&outputs(true), &[], &drm), none);
        for driver in ["nouveau", "amdgpu"] {
            card(&drm, "card0", driver, "active", "HDMI-A-5");
            assert_eq!(to_check(&outputs(true), &external(), &drm), (Vec::new(), external()), "{driver}");
        }
        std::fs::remove_dir_all(&drm).unwrap();
    }
}
