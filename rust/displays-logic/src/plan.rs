//! O que o serviço de perfis faz quando o conjunto de monitores muda: acha o perfil do conjunto e diz se é
//! preciso aplicar algo. Com a tampa do notebook fechada e outra tela no perfil, a tela interna fica
//! desligada, mesmo que o perfil a tenha ligada (o conjunto é o mesmo com a tampa aberta ou fechada).
use std::collections::BTreeMap;
use std::path::Path;

use crate::config::OutputConfig;
use crate::geometry::{self, Rect};
use crate::lid::{Mark, Wish};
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

/// O que o perfil pede para cada saída presente, já com a tampa levada em conta. None: sem perfil. `unlit`: as que não mostram nada, mesmo
/// que o Sway as dê como acesas; elas não bastam para apagar a interna, com a tampa fechada ou aberta.
pub fn wanted(outputs: &[Output], profiles: &Profiles, lid_closed: bool, unlit: &[String]) -> Option<Vec<(String, OutputConfig)>> {
    let keys = outputs::keys(outputs);
    let profile = profiles.find(&keys)?;
    let mut list: Vec<(String, OutputConfig)> = Vec::new();
    for (output, key) in outputs.iter().zip(&keys) {
        let mut config = *profile.outputs.get(key)?;
        // Um modo que a saída não tem mais (outro cabo, outro firmware): o Sway escolhe
        if let Some(mode) = config.mode {
            if !output.lists(&mode) && !output.modes.is_empty() {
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
    let on = |list: &[(String, OutputConfig)], internal: bool| {
        list.iter().any(|(name, config)| config.enabled && outputs::is_internal(name) == internal && !unlit.contains(name))
    };
    if lid_closed && on(&list, false) {
        for (name, config) in list.iter_mut() {
            if outputs::is_internal(name) {
                config.enabled = false;
            }
        }
    } else if list.iter().any(|(_, config)| config.enabled) && !on(&list, false) && !on(&list, true) {
        // O perfil só acenderia telas pretas: a interna que já está acesa fica
        for ((_, config), output) in list.iter_mut().zip(outputs) {
            if outputs::is_internal(&output.name) && output.active {
                *config = output.config();
            }
        }
    }
    Some(list)
}

/// O que o Manter grava. Com a tampa fechada, a interna que o serviço desligou aparece desligada no app; gravada assim, abrir a tampa
/// não a traria de volta. Ela fica como o perfil do conjunto a tinha, no mesmo lado do monitor: o app o pôs no canto, onde ela estava.
/// Uma que a pessoa desligou no app, ou que o perfil já tinha desligada, fica desligada. Sem perfil, vale a marca da tampa.
pub fn kept_with_lid(outputs: &[Output], edits: &[OutputConfig], profiles: &Profiles, mark: Option<&Mark>, lid_closed: bool) -> Vec<OutputConfig> {
    let before = profiles.find(&outputs::keys(outputs)).map(|profile| &profile.outputs).or(mark.map(|mark| &mark.outputs));
    match before.filter(|_| lid_closed) {
        Some(before) => restored(outputs, edits, before),
        None => edits.to_vec(),
    }
}

/// O arranjo a que o Desfazer volta (`previous`), se a tampa abriu com a pergunta na tela: a interna que ela tinha apagado fica acesa, no
/// lugar dela. Voltar a apagá-la brigaria com o serviço, que a acende
pub fn undone_with_lid(outputs: &[Output], previous: &[(String, OutputConfig)], profiles: &Profiles, mark: &Mark) -> Vec<(String, OutputConfig)> {
    let find = |o: &Output| previous.iter().find(|(name, _)| *name == o.name).map(|(_, config)| *config);
    // As telas como estavam em `previous`; uma que ele não conhece fica como está
    let then: Vec<Output> = outputs.iter().map(|o| Output { active: find(o).map_or(o.active, |c| c.enabled), ..o.clone() }).collect();
    let edits: Vec<OutputConfig> = outputs.iter().map(|o| find(o).unwrap_or_else(|| o.config())).collect();
    let kept = kept_with_lid(&then, &edits, profiles, Some(mark), true);
    outputs.iter().map(|o| o.name.clone()).zip(kept).collect()
}

/// O arranjo a que o Desfazer volta (`previous`), sem apagar a única tela acesa: `lit` diz se algum monitor mostra imagem agora. Sem nenhum,
/// a interna que está acesa fica como está
pub fn undone_with_a_screen(outputs: &[Output], previous: &[(String, OutputConfig)], lit: bool) -> Vec<(String, OutputConfig)> {
    let only = |name: &str| outputs.iter().find(|o| !lit && o.name == name && o.active && outputs::is_internal(name));
    let keep = |(name, config): &(String, OutputConfig)| match only(name) {
        Some(o) if !config.enabled => (name.clone(), o.config()),
        _ => (name.clone(), *config),
    };
    previous.iter().map(keep).collect()
}

/// Chave da saída → configuração
pub type Waiting = Option<BTreeMap<String, OutputConfig>>;

/// As mudanças ainda não aplicadas no app (`edits`), com a interna que a tampa ligou ou desligou entre as telas de `before` e as de `now` (as
/// mesmas, na mesma ordem): sem isto, o Aplicar a poria de volta como estava antes. Vale a tela que mudou, e não o aviso da tampa, que chega
/// antes dela. `waiting`: uma mudança na própria interna, com o arranjo dela, à espera de a tampa abrir
pub fn edits_with_lid(before: &[Output], now: &[Output], edits: &[OutputConfig], lid_closed: bool, waiting: &mut Waiting) -> Vec<OutputConfig> {
    let was_on = |name: &str| before.iter().any(|o| o.name == name && o.active);
    let internal = |o: &&Output| outputs::is_internal(&o.name);
    if !lid_closed && now.iter().filter(internal).any(|o| o.active && !was_on(&o.name)) {
        return restored(before, edits, &waiting.take().unwrap_or_else(|| Mark::of(now).outputs));
    }
    let off = |o: &Output| lid_closed && outputs::is_internal(&o.name) && !o.active && was_on(&o.name);
    if now.iter().any(off) {
        // Sem mudança nesta vez, uma antiga também não volta
        let changed = before.iter().zip(now).zip(edits).any(|((was, o), edit)| off(o) && !edit.matches(&was.config()));
        *waiting = changed.then(|| outputs::keys(now).into_iter().zip(edits.iter().copied()).collect());
    }
    now.iter().zip(edits).map(|(o, edit)| OutputConfig { enabled: edit.enabled && !off(o), ..*edit }).collect()
}

/// Sem mudança por aplicar além da que espera a tampa: os monitores como o Sway os tem agora, que podem ter mudado fora do app
pub fn edits_from(now: &[Output], edits: &[OutputConfig]) -> Vec<OutputConfig> {
    now.iter().zip(edits).map(|(o, edit)| if outputs::is_internal(&o.name) { *edit } else { o.config() }).collect()
}

/// O perfil do conjunto quer alguma interna ligada? None: sem perfil
pub fn wish(outputs: &[Output], profiles: &Profiles) -> Option<Wish> {
    let list = wanted(outputs, profiles, false, &[])?;
    Some(if list.iter().any(|(name, config)| config.enabled && outputs::is_internal(name)) { Wish::On } else { Wish::Off })
}

/// A marca de quando é o perfil que apaga a interna: ela tem de voltar mesmo que o perfil deixe de valer (outro monitor, o arquivo apagado)
pub fn profile_mark(outputs: &[Output], profiles: &Profiles, lid_closed: bool) -> Option<Mark> {
    let ours = outputs.iter().any(|o| o.active && outputs::is_internal(&o.name));
    if !lid_closed || !ours || wish(outputs, profiles) != Some(Wish::On) {
        return None;
    }
    let profile = profiles.find(&outputs::keys(outputs))?;
    let on = profile.outputs.iter().filter(|(_, config)| config.enabled);
    Some(Mark { outputs: on.map(|(key, config)| (key.clone(), *config)).collect(), refused: false })
}

/// O arranjo de `now`, com a interna que está desligada de volta como `before` (chave → configuração) a tinha, ao lado das telas de agora
pub fn restored(outputs: &[Output], now: &[OutputConfig], before: &BTreeMap<String, OutputConfig>) -> Vec<OutputConfig> {
    let mut kept = now.to_vec();
    let keys = outputs::keys(outputs);
    // Um perfil pode não ter o modo: vale o que a saída usa agora
    let config_before = |i: usize| {
        let config = *before.get(&keys[i])?;
        config.enabled.then_some(OutputConfig { mode: config.mode.or(now[i].mode), ..config })
    };
    // As outras telas estão exatamente como em `before`? Então a interna volta ao lugar exato, e nada mais se mexe
    let same = |i: usize| match config_before(i) {
        Some(was) => kept_same(&was, &now[i]),
        None => !now[i].enabled,
    };
    let unchanged = before.iter().all(|(key, config)| !config.enabled || keys.contains(key))
        && (0..outputs.len()).all(|i| outputs::is_internal(&outputs[i].name) || same(i));
    let mut restored = false;
    for (i, output) in outputs.iter().enumerate() {
        if !outputs::is_internal(&output.name) || output.active || kept[i].enabled {
            continue;
        }
        let Some(mut inner) = config_before(i) else { continue };
        if unchanged {
            kept[i] = inner;
            continue;
        }
        // As telas ao lado, antes. A referência é uma em que ela encostava e que segue ligada; sem ela, qualquer uma que segue ligada
        let old_place = rect(&inner);
        let old: Vec<(usize, Rect)> = (0..outputs.len()).filter(|&n| n != i).filter_map(|n| Some((n, rect(&config_before(n)?)))).collect();
        // Entre telas que ela não conhecia, também sem um vão
        let attached = old.is_empty() || old.iter().any(|(_, was)| was.touches(&old_place));
        let still: Vec<&(usize, Rect)> = old.iter().filter(|(n, _)| kept[*n].enabled).collect();
        let anchor = still.iter().find(|(_, was)| was.touches(&old_place)).or(still.first());
        let others: Vec<Rect> = kept.iter().filter(|config| config.enabled).map(rect).collect();
        // No mesmo lado da vizinha, se nada mais está ali; senão, no lugar livre mais perto
        let beside = anchor.and_then(|(n, was)| Some(geometry::beside(old_place, geometry::side_of(&old_place, was)?, was, &rect(&kept[*n]))));
        let mut place = beside.unwrap_or_else(|| match anchor {
            Some((n, was)) => {
                let now = rect(&kept[*n]);
                let moved = |at: i32, was: (i32, i32), now: (i32, i32)| at + now.0 - was.0 + if at >= was.0 + was.1 { now.1 - was.1 } else { 0 };
                Rect { x: moved(old_place.x, (was.x, was.w), (now.x, now.w)), y: moved(old_place.y, (was.y, was.h), (now.y, now.h)), ..old_place }
            }
            None => old_place,
        });
        if beside.is_none() || others.iter().any(|o| o.overlaps(&place)) {
            place = geometry::unoverlap(place, &others);
            if attached {
                place = geometry::attach(place, &others);
            }
        }
        (inner.x, inner.y) = (place.x, place.y);
        kept[i] = inner;
        restored = true;
    }
    if restored {
        let on: Vec<usize> = (0..kept.len()).filter(|&n| kept[n].enabled).collect();
        let mut rects: Vec<Rect> = on.iter().map(|&n| rect(&kept[n])).collect();
        geometry::normalize(&mut rects);
        for (n, place) in on.into_iter().zip(rects) {
            (kept[n].x, kept[n].y) = (place.x, place.y);
        }
    }
    kept
}

/// A mesma tela, no mesmo lugar e do mesmo tamanho?
fn kept_same(was: &OutputConfig, now: &OutputConfig) -> bool {
    now.enabled && rect(was) == rect(now)
}

/// O lugar de uma tela ligada, em pixels lógicos
fn rect(config: &OutputConfig) -> Rect {
    let (w, h) = config.logical_size();
    Rect { x: config.x, y: config.y, w: w.max(1), h: h.max(1) }
}

/// O plano para o estado atual
pub fn plan(outputs: &[Output], profiles: &Profiles, lid_closed: bool, unlit: &[String]) -> Plan {
    wanted(outputs, profiles, lid_closed, unlit).map_or(Plan::NoProfile, |list| decide(outputs, list))
}

/// O plano com a tampa fechada, quando ela não pode apagar nada: o perfil vale para os monitores, e a interna continua ligada ou desligada
/// como está
pub fn plan_beside(outputs: &[Output], profiles: &Profiles) -> Plan {
    let Some(mut list) = wanted(outputs, profiles, false, &[]) else { return Plan::NoProfile };
    let others: Vec<Rect> = list.iter().filter(|(name, config)| config.enabled && !outputs::is_internal(name)).map(|(_, config)| rect(config)).collect();
    for ((_, config), output) in list.iter_mut().zip(outputs).filter(|((name, _), _)| outputs::is_internal(name)) {
        if output.active && !config.enabled {
            // O perfil a tem desligada, sem um lugar para ela
            *config = output.config();
            let place = geometry::place_new(config.logical_size(), &others);
            (config.x, config.y) = (place.x, place.y);
        }
        config.enabled = output.active;
    }
    decide(outputs, list)
}

fn decide(outputs: &[Output], list: Vec<(String, OutputConfig)>) -> Plan {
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
        assert_eq!(plan(&outputs(), &Profiles::default(), false, &[]), Plan::NoProfile);
        // O Sway devolve 143912 para o "143.912Hz" pedido, e 1.25 pode vir 1.2500001: já bate, sem laço
        let same = profiles(config(true, (1920, 1080, 60008), 0, 1.2500001), config(true, (2560, 1440, 143900), 1536, 1.0));
        assert_eq!(plan(&outputs(), &same, false, &[]), Plan::Already);
    }

    #[test]
    fn applies_the_difference() {
        let moved = profiles(config(true, (1920, 1080, 60008), 2560, 1.25), config(true, (2560, 1440, 143912), 0, 1.0));
        let Plan::Apply(list) = plan(&outputs(), &moved, false, &[]) else { panic!("devia aplicar") };
        assert_eq!(list[0].0, "eDP-2");
        assert_eq!(list[0].1.x, 2560);
        assert_eq!(list[1].1.x, 0);
    }

    #[test]
    fn lid_closed_keeps_the_internal_screen_off() {
        let both_on = profiles(config(true, (1920, 1080, 60008), 0, 1.25), config(true, (2560, 1440, 143912), 1536, 1.0));
        let Plan::Apply(list) = plan(&outputs(), &both_on, true, &[]) else { panic!("devia desligar a interna") };
        assert!(!list[0].1.enabled);
        assert!(list[1].1.enabled);
        // A interna sozinha no perfil: a tampa não a desliga (seria tela nenhuma)
        let only_internal = profiles(config(true, (1920, 1080, 60008), 0, 1.25), config(false, (2560, 1440, 143912), 0, 1.0));
        let plan_closed = plan(&outputs(), &only_internal, true, &[]);
        let Plan::Apply(list) = plan_closed else { panic!("devia desligar a externa") };
        assert!(list[0].1.enabled);
    }

    /// As telas com a tampa fechada, e o que o app tem na mão: a interna desligada e o monitor no canto, que é onde ele o põe
    fn closed(hdmi: OutputConfig) -> (Vec<Output>, Vec<OutputConfig>) {
        let mut list = outputs();
        list[0].active = false;
        let edits = vec![list[0].config(), hdmi];
        (list, edits)
    }

    #[test]
    fn keep_with_the_lid_closed_saves_the_internal_screen_as_it_was() {
        let inner = config(true, (1920, 1080, 60008), 0, 1.25); // 1536x864
        let left = profiles(inner, config(true, (2560, 1440, 143912), 1536, 1.0));
        let (list, edits) = closed(config(true, (2560, 1440, 143912), 0, 2.0));
        let kept = kept_with_lid(&list, &edits, &left, None, true);
        // Ela volta ligada, com a escala dela, à esquerda do monitor, e nunca por cima dele
        assert_eq!((kept[0].enabled, kept[0].scale, kept[0].x), (true, 1.25, 0));
        assert_eq!((kept[1].x, kept[1].scale), (1536, 2.0));
        // À direita: acompanha a borda do monitor, que encolheu de 2560 para 1280
        let right = profiles(config(true, (1920, 1080, 60008), 2560, 1.25), config(true, (2560, 1440, 143912), 0, 1.0));
        let kept = kept_with_lid(&list, &edits, &right, None, true);
        assert_eq!((kept[0].enabled, kept[0].x, kept[1].x), (true, 1280, 0));
        // Embaixo
        let mut under = config(true, (1920, 1080, 60008), 300, 1.25);
        under.y = 1440;
        let kept = kept_with_lid(&list, &edits, &profiles(under, config(true, (2560, 1440, 143912), 0, 1.0)), None, true);
        assert_eq!((kept[0].x, kept[0].y, kept[1].y), (300, 720, 0));
    }

    #[test]
    fn the_internal_screen_keeps_its_side_when_the_monitor_changes_size() {
        let place = |inner: (i32, i32), was: (i32, i32, f64), now: f64| {
            let mut at = config(true, (1920, 1080, 60008), inner.0, 1.25); // 1536x864
            at.y = inner.1;
            let mut monitor = config(true, (3840, 2160, 60000), was.0, was.2);
            monitor.y = was.1;
            let (list, edits) = closed(OutputConfig { scale: now, x: 0, y: 0, ..monitor });
            let kept = kept_with_lid(&list, &edits, &profiles(at, monitor), None, true);
            ((kept[0].x, kept[0].y), (kept[1].x, kept[1].y))
        };
        // À direita, alinhada por baixo: o monitor cai de 3840x2160 para 1920x1080, e cresce de volta
        assert_eq!(place((3840, 1296), (0, 0, 1.0), 2.0), ((1920, 216), (0, 0)));
        assert_eq!(place((1920, 216), (0, 0, 2.0), 1.0), ((3840, 1296), (0, 0)));
        // À esquerda e embaixo, alinhada pela direita
        assert_eq!(place((0, 1296), (1536, 0, 1.0), 2.0), ((0, 216), (1536, 0)));
        assert_eq!(place((2304, 2160), (0, 0, 1.0), 2.0), ((384, 1080), (0, 0)));
        // No meio do lado: fica onde estava, se cabe
        assert_eq!(place((3840, 100), (0, 0, 1.0), 2.0), ((1920, 100), (0, 0)));
        // Para fora do monitor, como a pessoa a pôs: o mesmo tanto, nunca mais
        assert_eq!(place((3840, 1796), (0, 0, 1.0), 2.0), ((1920, 716), (0, 0)));
        // Só no canto: continua no canto
        assert_eq!(place((3840, 2160), (0, 0, 1.0), 2.0), ((1920, 1080), (0, 0)));
    }

    #[test]
    fn the_only_lit_screen_is_never_turned_off_by_the_layout() {
        let (inner, outer) = (config(true, (1920, 1080, 60008), 0, 1.25), config(true, (2560, 1440, 143912), 1536, 1.0));
        let dark = ["HDMI-A-1".to_string()];
        // O monitor preto ao acordar, com o Sway a dizê-lo aceso, e a tampa fechada
        assert_eq!(plan(&outputs(), &profiles(inner, outer), true, &dark), Plan::Already);
        // Também com a interna desligada no arranjo: ela está acesa só por isso
        let off = profiles(OutputConfig { enabled: false, ..inner }, outer);
        assert_eq!(plan(&outputs(), &off, true, &dark), Plan::Already);
        // E com a tampa aberta: quem a abre porque o monitor está preto não pode ficar sem nenhuma
        assert_eq!(plan(&outputs(), &off, false, &dark), Plan::Already);
        // O monitor mostra imagem: vale o arranjo
        assert!(matches!(plan(&outputs(), &off, false, &[]), Plan::Apply(_)));
        assert!(matches!(plan(&outputs(), &profiles(inner, outer), true, &[]), Plan::Apply(_)));
    }

    #[test]
    fn undo_keeps_the_only_lit_screen() {
        let now = outputs();
        let mut previous: Vec<(String, OutputConfig)> = now.iter().map(|o| (o.name.clone(), o.config())).collect();
        previous[0].1.enabled = false;
        assert_eq!(undone_with_a_screen(&now, &previous, true), previous);
        assert_eq!(undone_with_a_screen(&now, &previous, false)[0].1, now[0].config());
        // Já apagada, não é ela que o Desfazer apaga
        let mut shut = now.clone();
        shut[0].active = false;
        assert_eq!(undone_with_a_screen(&shut, &previous, false), previous);
    }

    #[test]
    fn nothing_moves_when_nothing_changed_under_the_lid() {
        let place = |inner: (i32, i32), was: (i32, i32, f64)| {
            let mut at = config(true, (1920, 1080, 60008), inner.0, 1.25);
            at.y = inner.1;
            let mut monitor = config(true, (2560, 1440, 143912), was.0, was.2);
            monitor.y = was.1;
            let (list, edits) = closed(monitor);
            let kept = kept_with_lid(&list, &edits, &profiles(at, monitor), None, true);
            (kept[0].x, kept[0].y, kept[1].x, kept[1].y) == (inner.0, inner.1, was.0, was.1)
        };
        // Um lugar negativo, uma escala quebrada (o Sway corta 1706,67 para 1706), as duas no mesmo lugar e um vão
        assert!(place((-1536, 0), (0, 0, 1.0)));
        assert!(place((1706, 0), (0, 0, 1.5)));
        assert!(place((0, 0), (0, 0, 1.0)));
        assert!(place((5000, 300), (0, 0, 1.0)));
    }

    #[test]
    fn a_change_on_the_internal_screen_waits_for_the_lid() {
        let lit = outputs();
        let mut shut = outputs();
        shut[0].active = false;
        let mut waiting = None;
        let mut edits: Vec<OutputConfig> = lit.iter().map(Output::config).collect();
        (edits[0].scale, edits[0].x, edits[1].x) = (2.0, 2560, 0);
        let hidden = edits_with_lid(&lit, &shut, &edits, true, &mut waiting);
        assert!(!hidden[0].enabled && waiting.is_some());
        assert_eq!(edits_with_lid(&shut, &lit, &hidden, false, &mut waiting), edits);
        assert_eq!(waiting, None);
        // A que a pessoa desligou no app, ainda sem Aplicar, também
        edits[0].enabled = false;
        let hidden = edits_with_lid(&lit, &shut, &edits, true, &mut waiting);
        assert!(!edits_with_lid(&shut, &lit, &hidden, false, &mut waiting)[0].enabled);
        // Uma mudança antiga não volta quando a tampa fecha de novo sem nada por aplicar
        waiting = Some(BTreeMap::new());
        let clean: Vec<OutputConfig> = lit.iter().map(Output::config).collect();
        edits_with_lid(&lit, &shut, &clean, true, &mut waiting);
        assert_eq!(waiting, None);
        // O monitor mudou fora do app: vale o que o Sway tem, e a interna continua como no app
        let mut moved = shut.clone();
        moved[1].scale = 2.0;
        let edits = edits_from(&moved, &hidden);
        assert_eq!((edits[0], edits[1].scale), (hidden[0], 2.0));
    }

    #[test]
    fn a_lid_that_cannot_turn_off_still_lays_the_monitors_out() {
        let (inner, outer) = (config(true, (1920, 1080, 60008), 0, 1.25), config(true, (2560, 1440, 143912), 1536, 2.0));
        let Plan::Apply(list) = plan_beside(&outputs(), &profiles(inner, outer)) else { panic!("devia aplicar") };
        assert_eq!((list[0].1.enabled, list[1].1.scale), (true, 2.0));
        // A que já estava apagada continua assim
        let mut shut = outputs();
        shut[0].active = false;
        let Plan::Apply(list) = plan_beside(&shut, &profiles(inner, outer)) else { panic!("devia aplicar") };
        assert_eq!((list[0].1.enabled, list[1].1.scale), (false, 2.0));
        // Desligada no arranjo e acesa agora: fica, e nunca por cima do monitor
        let off = profiles(OutputConfig { enabled: false, ..inner }, OutputConfig { x: 0, ..outer });
        let Plan::Apply(list) = plan_beside(&outputs(), &off) else { panic!("devia aplicar") };
        assert_eq!((list[0].1.enabled, list[0].1.x, list[1].1.x), (true, 1280, 0));
        assert_eq!(plan_beside(&outputs(), &Profiles::default()), Plan::NoProfile);
    }

    #[test]
    fn changes_not_applied_yet_follow_the_lid() {
        let lit = outputs();
        let mut shut = outputs();
        shut[0].active = false;
        let edits = |list: &[Output], scale: f64| vec![list[0].config(), OutputConfig { scale, ..list[1].config() }];
        // A tampa abriu: a interna fica ligada, no lugar dela, e a mudança do monitor também
        let after = edits_with_lid(&shut, &lit, &edits(&shut, 2.0), false, &mut None);
        assert_eq!((after[0].enabled, after[0].x, after[1].x, after[1].scale), (true, 0, 1536, 2.0));
        // Fechou
        let after = edits_with_lid(&lit, &shut, &edits(&lit, 2.0), true, &mut None);
        assert_eq!((after[0].enabled, after[1].scale), (false, 2.0));
        // Nada mudou: a pessoa a desligou no app, e fica assim
        let mut mine = edits(&lit, 1.0);
        mine[0].enabled = false;
        assert_eq!(edits_with_lid(&lit, &lit, &mine, false, &mut None), mine);
    }

    #[test]
    fn without_a_layout_the_mark_says_how_the_internal_screen_was() {
        let (list, edits) = closed(config(true, (2560, 1440, 143912), 1536, 1.0));
        let mark = Mark::of(&outputs());
        let kept = kept_with_lid(&list, &edits, &Profiles::default(), Some(&mark), true);
        assert_eq!((kept[0].enabled, kept[0].x, kept[1].x), (true, 0, 1536));
        assert_eq!(kept_with_lid(&list, &edits, &Profiles::default(), None, true), edits);
    }

    #[test]
    fn undo_after_the_lid_opened_keeps_the_internal_screen_on() {
        // À direita do monitor; na prévia, ele estava com metade do tamanho, e ela acendeu ao lado dele assim
        let mark = Mark {
            outputs: [("BOE X 1", config(true, (1920, 1080, 60008), 2560, 1.25)), ("Dell U 2", config(true, (2560, 1440, 143912), 0, 1.0))]
                .map(|(key, c)| (key.to_string(), c))
                .into(),
            refused: false,
        };
        let mut now = outputs();
        (now[0].x, now[1].x, now[1].scale) = (1280, 0, 2.0);
        let previous =
            [("HDMI-A-1", config(true, (2560, 1440, 143912), 0, 1.0)), ("eDP-2", config(false, (1920, 1080, 60008), 0, 1.0))].map(|(n, c)| (n.to_string(), c));
        let undone = undone_with_lid(&now, &previous, &Profiles::default(), &mark);
        assert_eq!((undone[0].0.as_str(), undone[0].1.enabled, undone[0].1.x), ("eDP-2", true, 2560));
        assert_eq!((undone[1].1.x, undone[1].1.scale), (0, 1.0));
    }

    #[test]
    fn the_profile_leaves_a_mark_only_when_the_lid_turns_the_screen_off() {
        let (inner, outer) = (config(true, (1920, 1080, 60008), 0, 1.25), config(true, (2560, 1440, 143912), 1536, 1.0));
        let both = profiles(inner, outer);
        assert_eq!(wish(&outputs(), &both), Some(Wish::On));
        assert_eq!(wish(&outputs(), &Profiles::default()), None);
        assert_eq!(profile_mark(&outputs(), &both, true).unwrap().outputs.len(), 2);
        assert_eq!(profile_mark(&outputs(), &both, false), None);
        let off = profiles(OutputConfig { enabled: false, ..inner }, outer);
        assert_eq!((wish(&outputs(), &off), profile_mark(&outputs(), &off, true)), (Some(Wish::Off), None));
        // Já desligada, pela pessoa ou por uma marca de antes
        let mut dark = outputs();
        dark[0].active = false;
        assert_eq!(profile_mark(&dark, &both, true), None);
    }

    #[test]
    fn keep_with_two_monitors_leaves_no_gap_beside_the_internal_screen() {
        let screen = |name: &str, on: bool, w: i32| {
            serde_json::json!({"name": name, "make": name, "model": "M", "serial": "1", "active": on, "rect": {"x": 0, "y": 0},
                "current_mode": {"width": w, "height": 1080, "refresh": 60000}, "modes": [{"width": w, "height": 1080, "refresh": 60000}]})
        };
        let list = parse(&serde_json::json!([screen("DP-1", true, 1920), screen("DP-2", true, 2560), screen("eDP-1", false, 1920)]));
        let (a, b) = (config(true, (1920, 1080, 60000), 0, 1.0), config(true, (2560, 1080, 60000), 1920, 1.0));
        let inner = config(true, (1920, 1080, 60000), 4480, 1.0);
        let mut p = Profiles::default();
        p.store(Profile { outputs: outputs::keys(&list).into_iter().zip([a, b, inner]).collect() });
        let off = config(false, (1920, 1080, 60000), 0, 1.0);
        // O vizinho dela, e não o primeiro da lista, é a referência: ele encolheu para 1280
        let kept = kept_with_lid(&list, &[a, OutputConfig { scale: 2.0, ..b }, off], &p, None, true);
        assert_eq!((kept[1].x, kept[2].x), (1920, 3200));
        // O vizinho desligado no app: ela encosta no que sobrou
        let kept = kept_with_lid(&list, &[a, OutputConfig { enabled: false, ..b }, off], &p, None, true);
        assert_eq!((kept[0].x, kept[2].x, kept[2].enabled), (0, 1920, true));
    }

    #[test]
    fn keep_saves_what_is_on_the_screen_in_every_other_case() {
        let both = profiles(config(true, (1920, 1080, 60008), 0, 1.25), config(true, (2560, 1440, 143912), 1536, 1.0));
        let (list, edits) = closed(config(true, (2560, 1440, 143912), 0, 1.0));
        // Com a tampa aberta, foi a pessoa que desligou a interna; e, sem perfil ou com ela desligada nele, também não foi a tampa
        assert_eq!(kept_with_lid(&list, &edits, &both, None, false), edits);
        assert_eq!(kept_with_lid(&list, &edits, &Profiles::default(), None, true), edits);
        let off = profiles(config(false, (1920, 1080, 60008), 0, 1.25), config(true, (2560, 1440, 143912), 0, 1.0));
        assert_eq!(kept_with_lid(&list, &edits, &off, None, true), edits);
        // Desligada agora, no app, com a tampa fechada
        let mut lit = list.clone();
        lit[0].active = true;
        assert_eq!(kept_with_lid(&lit, &edits, &both, None, true), edits);
    }

    #[test]
    fn refuses_all_off_and_drops_unknown_modes() {
        let off = profiles(config(false, (1920, 1080, 60008), 0, 1.0), config(false, (2560, 1440, 143912), 0, 1.0));
        assert_eq!(plan(&outputs(), &off, false, &[]), Plan::Refused);
        let odd = profiles(config(true, (1920, 1080, 60008), 0, 1.25), config(true, (3840, 2160, 60000), 1536, 1.0));
        let list = wanted(&outputs(), &odd, false, &[]).unwrap();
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
        let list = wanted(&outputs(), &odd, false, &[]).unwrap();
        let current = Mode { width: 2560, height: 1440, refresh: 143912 };
        assert_eq!(list[1].1.mode, Some(current));
        assert!(list[1].1.sway_args().starts_with("enable mode 2560x1440@143.912Hz pos 1536 0"));
        // Sem modo conhecido (a saída está desligada), fica sem modo: o Sway escolhe
        let mut off = outputs();
        off[1].active = false;
        off[1].current = None;
        assert_eq!(wanted(&off, &odd, false, &[]).unwrap()[1].1.mode, None);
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
