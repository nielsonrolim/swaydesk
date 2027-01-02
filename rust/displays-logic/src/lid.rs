//! A tampa do notebook sem um perfil salvo: fechada, com um monitor aceso, a tela interna apaga; aberta, volta como estava. A decisão
//! olha só o estado de agora (as saídas, a tampa e a marca), e não o aviso que chegou: quem a executa decide de novo a cada tentativa.
//!
//! A marca diz que foi a tampa que apagou a interna, e guarda o arranjo de antes. Sem ela, uma interna desligada foi a pessoa que desligou,
//! e abrir a tampa não a liga.
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use serde_json::{json, Map, Value};

use crate::config::OutputConfig;
use crate::outputs::{self, Output};
use crate::plan;
use crate::profiles::{any_scale_from_json, config_to_json};

/// O arranjo de antes de a tampa apagar a interna
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mark {
    /// Chave da saída → configuração, só das ligadas
    pub outputs: BTreeMap<String, OutputConfig>,
    /// Apagar a interna derrubou o monitor: com os mesmos, não tentar outra vez
    pub refused: bool,
}

/// O que o perfil do conjunto quer da interna, com a tampa aberta. `None` em [`State::profile`]: sem perfil
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wish {
    On,
    Off,
}

pub struct State<'a> {
    pub outputs: &'a [Output],
    pub lid_closed: bool,
    pub profile: Option<Wish>,
    pub mark: Option<&'a Mark>,
    /// As saídas de que o resgate desistiu, e as que continuaram pretas depois da suspensão
    pub given_up: &'a [String],
    /// A tampa ou o conjunto mudou, ou houve um reload, o login ou a volta da suspensão. Falso: outra mudança com o mesmo conjunto, que
    /// pode ser da pessoa (ligar a interna com a tampa fechada) e não é desfeita
    pub moved: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Nothing,
    /// A interna já está ligada, ou quem decide é o perfil: a marca não vale mais
    Forget,
    /// Gravar a marca e, só depois, desligar estas
    Off { mark: Mark, names: Vec<String> },
    /// O perfil do conjunto cuida da interna, e ela ainda não está como ele quer
    Profile,
    /// Porta → o que mandar: a interna liga, e as outras só mudam de lugar, se preciso
    On(Vec<(String, String)>),
}

/// A saída mostra imagem? Apagada pela inatividade (`power off`) ainda conta: ela volta com a pessoa
fn lit(output: &Output) -> bool {
    output.active && output.current.is_some()
}

/// Algum monitor mostra imagem? Os `given_up` não, mesmo que o Sway os dê como acesos. Sem nenhum, a interna fica ligada com a tampa
/// fechada, e apaga quando um voltar
pub fn monitor_lit(outputs: &[Output], given_up: &[String]) -> bool {
    outputs.iter().any(|o| !outputs::is_internal(&o.name) && lit(o) && !given_up.contains(&o.name))
}

/// As saídas pretas que continuam pretas quando o conjunto muda de `before` para `now`: só o cabo da própria saída lhe dá outra chance. Pela
/// porta e pelo monitor, e não pela chave do perfil, que muda quando um segundo monitor igual entra ou sai
pub fn still_dark(dark: &[String], before: &[Output], now: &[Output]) -> Vec<String> {
    let at = |list: &[Output], name: &str| list.iter().find(|o| o.name == name).map(Output::identity);
    dark.iter().filter(|name| at(now, name).is_some_and(|monitor| at(before, name) == Some(monitor))).cloned().collect()
}

/// As vezes seguidas em que um monitor voltou com a tampa fechada, também com outro nome: um que cai sempre que a interna apaga a faria
/// piscar sem fim
#[derive(Debug, Default)]
pub struct Returns {
    times: usize,
    last: Option<Instant>,
}

impl Returns {
    /// Quantas vezes seguidas a interna apaga por causa disso
    const MAX: usize = 3;
    /// Depois deste tempo sem uma volta, a contagem recomeça: não é mais o mesmo pisca-pisca
    const MEMORY: Duration = Duration::from_secs(60);

    /// Um monitor voltou: a interna pode apagar de novo?
    pub fn again(&mut self, now: Instant) -> bool {
        if self.last.is_some_and(|last| now.duration_since(last) > Self::MEMORY) {
            self.times = 0;
        }
        self.last = Some(now);
        self.times = (self.times + 1).min(Self::MAX + 1);
        self.times <= Self::MAX
    }

    /// A tampa abriu
    pub fn forget(&mut self) {
        *self = Returns::default();
    }
}

/// Qual é o próximo passo
pub fn step(state: &State) -> Step {
    let now = state.outputs;
    let internal = |o: &&Output| outputs::is_internal(&o.name);
    let dark: Vec<&Output> = now.iter().filter(internal).filter(|o| !o.active).collect();
    if state.lid_closed {
        if !monitor_lit(now, state.given_up) {
            // Nunca sem tela, seja quem for que a desligou
            return if dark.is_empty() || now.iter().filter(internal).any(lit) { Step::Nothing } else { Step::On(back(now, &dark, state.mark)) };
        }
        let names: Vec<String> = now.iter().filter(internal).filter(|o| o.active).map(|o| o.name.clone()).collect();
        if names.is_empty() || !state.moved {
            return Step::Nothing;
        }
        if state.profile.is_some() {
            return Step::Profile;
        }
        // A primeira marca vale enquanto as telas são as mesmas: um reload no meio põe a interna noutro lugar
        let mark = match state.mark.filter(|mark| mark.covers(now)) {
            Some(mark) if mark.refused => return Step::Nothing,
            Some(mark) => mark.clone(),
            None => Mark::of(now),
        };
        return Step::Off { mark, names };
    }
    // Um monitor que o Sway dá como aceso e está preto não conta: a interna acende, mesmo que o arranjo ou a pessoa a tenha desligada. Sem
    // monitor aceso para o Sway, quem cuida é a rede de segurança
    let black = now.iter().any(|o| o.active && !outputs::is_internal(&o.name) && state.given_up.contains(&o.name));
    if black && !dark.is_empty() && !monitor_lit(now, state.given_up) && !now.iter().filter(internal).any(lit) {
        return Step::On(back(now, &dark, state.mark));
    }
    let Some(mark) = state.mark else { return Step::Nothing };
    // Com outra sessão na tela (Ctrl+Alt+F3), o Sway 1.11 tira todas as saídas da lista: a marca espera a interna voltar
    if !now.iter().any(|o| outputs::is_internal(&o.name)) {
        return Step::Nothing;
    }
    let keys = outputs::keys(now);
    let ours = |o: &&&Output| keys.iter().zip(now).any(|(key, other)| other.name == o.name && mark.outputs.contains_key(key));
    if state.profile == Some(Wish::Off) || !dark.iter().any(|o| ours(&o)) {
        return Step::Forget;
    }
    match state.profile {
        Some(_) => Step::Profile,
        None => Step::On(back(now, &dark, Some(mark))),
    }
}

/// Liga as internas `dark` como a marca as tem. Sem ela, só o `enable`: uma saída desligada não diz a escala nem o lugar dela, e o Sway os
/// lembra. Das outras, só o lugar que mudou: um `mode` repetido desfaria um modo posto à mão, e um `disable` num monitor que apagou sozinho
/// o impediria de voltar
fn back(now: &[Output], dark: &[&Output], mark: Option<&Mark>) -> Vec<(String, String)> {
    let edits: Vec<OutputConfig> = now.iter().map(Output::config).collect();
    let list = mark.map_or_else(|| edits.clone(), |mark| plan::restored(now, &edits, &mark.outputs));
    let turned_on = |o: &Output, config: &OutputConfig| {
        // Um modo fora da lista também é o que o Sway lembra
        dark.iter().any(|d| d.name == o.name).then(|| OutputConfig { mode: config.mode.filter(|mode| o.lists(mode)), ..*config }.sway_args())
    };
    let mut args: Vec<(String, String)> = Vec::new();
    for ((o, config), was) in now.iter().zip(&list).zip(&edits).filter(|((_, config), _)| config.enabled) {
        if let Some(on) = turned_on(o, config) {
            args.push((o.name.clone(), on));
        } else if (config.x, config.y) != (was.x, was.y) {
            args.push((o.name.clone(), format!("pos {} {}", config.x, config.y)));
        }
    }
    if !args.iter().any(|(_, on)| on.starts_with("enable")) {
        args = dark.iter().map(|o| (o.name.clone(), "enable".to_string())).collect();
    }
    args
}

impl Mark {
    /// A marca de agora: as telas ligadas
    pub fn of(outputs: &[Output]) -> Mark {
        let on = outputs::keys(outputs).into_iter().zip(outputs).filter(|(_, o)| o.active);
        Mark { outputs: on.map(|(key, o)| (key, o.config())).collect(), refused: false }
    }

    /// Todas as telas ligadas de agora estão nela?
    fn covers(&self, outputs: &[Output]) -> bool {
        outputs::keys(outputs).iter().zip(outputs).all(|(key, o)| !o.active || self.outputs.contains_key(key))
    }

    pub fn to_json(&self, session: &str) -> String {
        let outputs: Map<String, Value> = self.outputs.iter().map(|(key, config)| (key.clone(), config_to_json(config))).collect();
        json!({ "session": session, "refused": self.refused, "outputs": outputs }).to_string()
    }

    /// None: de outra sessão, ou estragada
    pub fn from_json(text: &str, session: &str) -> Option<Mark> {
        let value: Value = serde_json::from_str(text).ok()?;
        if value.get("session")?.as_str()? != session {
            return None;
        }
        let outputs = value.get("outputs")?.as_object()?;
        let outputs = outputs.iter().map(|(key, config)| Some((key.clone(), any_scale_from_json(config)?))).collect::<Option<_>>()?;
        Some(Mark { outputs, refused: value.get("refused")?.as_bool()? })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outputs::{parse, Mode};

    /// (porta, ligada, x, largura); o modelo é a porta sem o número
    fn screens(list: &[(&str, bool, i32, i32)]) -> Vec<Output> {
        let one = |&(name, on, x, w): &(&str, bool, i32, i32)| {
            let mode = json!({"width": w, "height": 1000, "refresh": 60000});
            let mut screen = json!({"name": name, "make": "M", "model": name, "serial": "1", "active": on, "power": on, "modes": [mode]});
            if on {
                screen["rect"] = json!({"x": x, "y": 0});
                screen["scale"] = json!(1.0);
                screen["current_mode"] = mode;
            }
            screen
        };
        parse(&Value::Array(list.iter().map(one).collect()))
    }

    fn state<'a>(outputs: &'a [Output], lid_closed: bool, mark: Option<&'a Mark>) -> State<'a> {
        State { outputs, lid_closed, profile: None, mark, given_up: &[], moved: true }
    }

    /// O que o passo manda
    fn on(step: Step) -> Vec<(String, String)> {
        let Step::On(list) = step else { panic!("devia ligar: {step:?}") };
        list
    }

    /// Os argumentos de uma tela do `screens` que liga em `x`
    fn enable(width: i32, x: i32) -> String {
        format!("enable mode {width}x1000@60.000Hz pos {x} 0 scale 1 transform normal adaptive_sync off")
    }

    fn sent(list: &[(&str, String)]) -> Vec<(String, String)> {
        list.iter().map(|(name, args)| (name.to_string(), args.clone())).collect()
    }

    const BOTH: [(&str, bool, i32, i32); 2] = [("eDP-1", true, 0, 1000), ("DP-1", true, 1000, 2000)];
    const SHUT: [(&str, bool, i32, i32); 2] = [("DP-1", true, 1000, 2000), ("eDP-1", false, 0, 1000)];

    #[test]
    fn closing_turns_the_internal_off_and_opening_brings_it_back_in_place() {
        let both = screens(&BOTH);
        let Step::Off { mark, names } = step(&state(&both, true, None)) else { panic!("devia desligar") };
        assert_eq!(names, ["eDP-1"]);
        assert_eq!(mark, Mark::of(&both));
        let shut = screens(&SHUT);
        assert_eq!(step(&state(&shut, true, Some(&mark))), Step::Nothing);
        // O monitor não mudou de lugar: nada para ele, nem o modo de novo
        assert_eq!(on(step(&state(&shut, false, Some(&mark)))), sent(&[("eDP-1", enable(1000, 0))]));
        // Sem o aviso de mudança também: abrir a tampa com a pergunta do app na tela
        assert!(matches!(step(&State { moved: false, ..state(&shut, false, Some(&mark)) }), Step::On(_)));
        assert_eq!(step(&state(&both, false, Some(&mark))), Step::Forget);
        assert_eq!(step(&state(&both, false, None)), Step::Nothing);
    }

    #[test]
    fn a_screen_the_person_turned_off_stays_off() {
        let shut = screens(&SHUT);
        assert_eq!(step(&state(&shut, true, None)), Step::Nothing);
        assert_eq!(step(&state(&shut, false, None)), Step::Nothing);
    }

    #[test]
    fn a_screen_the_person_turned_on_under_the_lid_stays_on() {
        let both = screens(&BOTH);
        let mark = Mark::of(&both);
        assert_eq!(step(&State { moved: false, ..state(&both, true, Some(&mark)) }), Step::Nothing);
        assert!(matches!(step(&state(&both, true, Some(&mark))), Step::Off { .. }));
    }

    #[test]
    fn it_never_leaves_the_computer_without_a_screen() {
        let mark = Mark::of(&screens(&BOTH));
        // Sem monitor, a interna não apaga
        assert_eq!(step(&state(&screens(&[("eDP-1", true, 0, 1000)]), true, None)), Step::Nothing);
        // O cabo saiu, ou o monitor apagou com o mesmo conjunto; até uma interna que a pessoa desligou, e com ou sem perfil
        for list in [screens(&[("eDP-1", false, 0, 1000)]), screens(&[("eDP-1", false, 0, 1000), ("DP-1", false, 0, 2000)])] {
            for mark in [Some(&mark), None] {
                for profile in [None, Some(Wish::On), Some(Wish::Off)] {
                    let now = State { moved: false, profile, ..state(&list, true, mark) };
                    let Step::On(list) = step(&now) else { panic!("devia ligar") };
                    // Só ela: o monitor que apagou não leva um `disable`
                    assert_eq!(list.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["eDP-1"]);
                }
            }
        }
        // Um monitor ligado sem imagem, ou de que o resgate desistiu, não conta
        let mut blank = screens(&BOTH);
        blank[1].current = None;
        assert_eq!(step(&state(&blank, true, None)), Step::Nothing);
        let given = ["DP-1".to_string()];
        assert_eq!(step(&State { given_up: &given, ..state(&screens(&BOTH), true, None) }), Step::Nothing);
        assert!(matches!(step(&State { given_up: &given, ..state(&screens(&SHUT), true, Some(&mark)) }), Step::On(_)));
    }

    #[test]
    fn screens_dark_from_inactivity_change_nothing() {
        let mut shut = screens(&SHUT);
        shut[0].power = false;
        let mark = Mark::of(&screens(&BOTH));
        assert_eq!(step(&State { moved: false, ..state(&shut, true, Some(&mark)) }), Step::Nothing);
    }

    #[test]
    fn a_monitor_that_fails_is_not_tried_again_but_another_is() {
        let both = screens(&BOTH);
        let failed = Mark { refused: true, ..Mark::of(&both) };
        assert_eq!(step(&state(&both, true, Some(&failed))), Step::Nothing);
        let other = screens(&[("eDP-1", true, 0, 1000), ("DP-2", true, 1000, 2000)]);
        let Step::Off { mark, .. } = step(&state(&other, true, Some(&failed))) else { panic!("devia desligar") };
        assert!(!mark.refused);
    }

    #[test]
    fn the_first_mark_stands_until_the_screens_are_others() {
        let mark = Mark::of(&screens(&BOTH));
        // O reload esqueceu o disable, e o Sway pôs a interna à direita
        let moved = screens(&[("DP-1", true, 1000, 2000), ("eDP-1", true, 3000, 1000)]);
        let Step::Off { mark: again, .. } = step(&state(&moved, true, Some(&mark))) else { panic!("devia desligar") };
        assert_eq!(again, mark);
        // Outro monitor: vale o arranjo de agora
        let other = screens(&[("DP-2", true, 0, 2000), ("eDP-1", true, 2000, 1000)]);
        let Step::Off { mark: new, .. } = step(&state(&other, true, Some(&mark))) else { panic!("devia desligar") };
        assert_eq!(new, Mark::of(&other));
    }

    #[test]
    fn it_comes_back_beside_whatever_is_there_now() {
        let mark = Mark::of(&screens(&BOTH));
        // Outro monitor, no canto onde ela estava: nem por cima, nem com um vão
        let list = screens(&[("DP-9", true, 0, 1500), ("eDP-1", false, 0, 1000)]);
        let now = on(step(&state(&list, false, Some(&mark))));
        let left = sent(&[("DP-9", "pos 1000 0".to_string()), ("eDP-1", enable(1000, 0))]);
        assert!(now == left || now == sent(&[("eDP-1", enable(1000, 1500))]), "{now:?}");
    }

    #[test]
    fn what_sway_remembers_is_not_sent() {
        // Sem marca, a pessoa a tinha desligado: o Sway a dá sem escala nem lugar, e os dela não podem mudar
        let list = screens(&[("DP-1", false, 0, 2000), ("eDP-1", false, 0, 1000)]);
        assert_eq!(on(step(&state(&list, true, None))), sent(&[("eDP-1", "enable".to_string())]));
        // Uma marca que não a conhece também
        let mark = Mark::of(&screens(&[("DP-1", true, 0, 2000)]));
        assert_eq!(on(step(&state(&list, true, Some(&mark)))), sent(&[("eDP-1", "enable".to_string())]));
        // Um modo que não está na lista da tela, posto à mão
        let mut mark = Mark::of(&screens(&BOTH));
        mark.outputs.values_mut().for_each(|config| config.mode = Some(Mode { width: 1234, height: 777, refresh: 60000 }));
        let now = on(step(&state(&screens(&SHUT), false, Some(&mark))));
        assert!(now.iter().all(|(_, args)| !args.contains("mode")), "{now:?}");
    }

    #[test]
    fn a_saved_layout_decides_and_its_mark_survives_the_layout() {
        let (both, shut) = (screens(&BOTH), screens(&SHUT));
        let mark = Mark::of(&both);
        // Com perfil, quem apaga e religa é o perfil
        assert_eq!(step(&State { profile: Some(Wish::On), ..state(&both, true, None) }), Step::Profile);
        assert_eq!(step(&State { profile: Some(Wish::On), ..state(&shut, true, None) }), Step::Nothing);
        assert_eq!(step(&State { profile: Some(Wish::On), ..state(&shut, false, Some(&mark)) }), Step::Profile);
        assert_eq!(step(&State { profile: Some(Wish::Off), ..state(&shut, false, Some(&mark)) }), Step::Forget);
        // O monitor foi trocado por um sem perfil, ou o displays.json sumiu, com a tampa fechada
        assert!(matches!(step(&state(&shut, false, Some(&mark))), Step::On(_)));
    }

    #[test]
    fn the_mark_belongs_to_one_session() {
        let mark = Mark { refused: true, ..Mark::of(&screens(&BOTH)) };
        let text = mark.to_json("sock 12");
        assert_eq!(Mark::from_json(&text, "sock 12"), Some(mark));
        assert_eq!(Mark::from_json(&text, "sock 13"), None);
        assert_eq!(Mark::from_json("{", "sock 12"), None);
        // Uma escala que o app não oferece, posta no config do Sway: a marca é o que estava, e sem ela a interna não voltaria
        let mut odd = Mark::of(&screens(&BOTH));
        odd.outputs.values_mut().for_each(|config| config.scale = 5.0);
        assert_eq!(Mark::from_json(&odd.to_json("sock 12"), "sock 12"), Some(odd));
    }

    #[test]
    fn without_a_lit_monitor() {
        assert!(!monitor_lit(&screens(&[("eDP-1", true, 0, 1000)]), &[]));
        assert!(!monitor_lit(&screens(&[("eDP-1", true, 0, 1000), ("DP-1", false, 0, 1000)]), &[]));
        let both = screens(&[("eDP-1", true, 0, 1000), ("DP-1", true, 1000, 1000)]);
        assert!(monitor_lit(&both, &[]));
        // O Sway a dá como acesa, mas ela continuou preta ao acordar
        assert!(!monitor_lit(&both, &["DP-1".to_string()]));
    }

    #[test]
    fn a_monitor_that_keeps_falling_stops_turning_the_internal_off() {
        let (start, second) = (Instant::now(), Duration::from_secs(1));
        let mut returns = Returns::default();
        let tries: Vec<bool> = (0..6).map(|n| returns.again(start + second * 2 * n)).collect();
        assert_eq!(tries, [true, true, true, false, false, false]);
        // Um minuto depois da última volta, ou com a tampa aberta no meio, começa de novo
        assert!(!returns.again(start + second * 70));
        assert!(returns.again(start + second * 131));
        while returns.again(start + second * 132) {}
        returns.forget();
        assert!(returns.again(start + second * 133));
    }

    #[test]
    fn a_dark_monitor_lights_the_laptop_screen_with_the_lid_open_too() {
        let now = screens(&[("eDP-1", false, 0, 0), ("HDMI-A-1", true, 0, 1920)]);
        let dark = ["HDMI-A-1".to_string()];
        let only_monitor = State { profile: Some(Wish::Off), given_up: &dark, moved: false, ..state(&now, false, None) };
        assert_eq!(step(&only_monitor), Step::On(vec![("eDP-1".into(), "enable".into())]));
        // Sem arranjo, desligada à mão: também
        assert!(matches!(step(&State { profile: None, ..only_monitor }), Step::On(_)));
        // Com o arranjo das duas: nunca o arranjo inteiro, que uma linha do 99-local.conf desfaria sem fim
        assert!(matches!(step(&State { profile: Some(Wish::On), ..only_monitor }), Step::On(_)));
        // O monitor mostra imagem, ou foi a pessoa que desligou tudo: nada muda
        assert_eq!(step(&State { given_up: &[], ..only_monitor }), Step::Nothing);
        let all_off = screens(&[("eDP-1", false, 0, 0), ("HDMI-A-1", false, 0, 0)]);
        assert_eq!(step(&State { outputs: &all_off, ..only_monitor }), Step::Nothing);
    }

    #[test]
    fn the_mark_waits_while_the_laptop_screen_is_not_listed() {
        // Noutra sessão (Ctrl+Alt+F3), o Sway 1.11 tira todas as telas da lista
        let mark = Mark::of(&screens(&[("eDP-1", true, 0, 1920), ("HDMI-A-1", true, 1920, 1920)]));
        assert_eq!(step(&state(&[], false, Some(&mark))), Step::Nothing);
        let monitor = screens(&[("HDMI-A-1", true, 0, 1920)]);
        assert_eq!(step(&state(&monitor, false, Some(&mark))), Step::Nothing);
    }

    #[test]
    fn only_the_cable_that_moved_gives_a_dark_monitor_another_chance() {
        let all = screens(&[("eDP-1", true, 0, 1920), ("HDMI-A-1", true, 0, 1920), ("DP-2", true, 0, 1920)]);
        let (a, b) = (["HDMI-A-1".to_string()], ["DP-2".to_string()]);
        // O cabo do outro saiu, ou entrou: o preto continua preto
        assert_eq!(still_dark(&a, &all, &all[..2]), a);
        assert_eq!(still_dark(&a, &all[..2], &all), a);
        // O dele saiu, voltou, ou há outro monitor na mesma porta
        assert_eq!(still_dark(&b, &all, &all[..2]), [""; 0]);
        assert_eq!(still_dark(&b, &all[..2], &all), [""; 0]);
        let mut other = all.clone();
        other[2].serial = "2".into();
        assert_eq!(still_dark(&b, &all, &other), [""; 0]);
    }
}
