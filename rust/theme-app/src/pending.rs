//! O que as seções Componentes, Apps externos, Efeitos do SwayFX e o tamanho do cursor têm de mudança ainda não
//! aplicada: o que está em uso (o config) e o que a pessoa escolheu por cima. Uma escolha igual ao que está em uso
//! não é pendência, então desfazer à mão e uma mudança de fora que chega ao mesmo valor não deixam nada para aplicar.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use swaydesk_theme::themes::Extras;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    Component,
    Effect,
    App,
    Cursor,
}

#[derive(Debug, Default)]
pub struct Pending {
    current: BTreeMap<(Group, String), String>,
    wanted: BTreeMap<(Group, String), String>,
    /// As escolhas que foram gravadas mas não valeram: ficam, mesmo iguais ao que o config diz, até dar certo
    failed: BTreeSet<(Group, String)>,
}

impl Pending {
    /// O que está em uso num grupo. Sai a escolha que ficou igual e a de um controle que sumiu (um app
    /// desinstalado); as outras ficam.
    pub fn sync(&mut self, group: Group, values: &[(&str, String)]) {
        // O que falhou e mudou depois por fora deixa de ser escolha: o Aplicar não repõe o valor velho
        let changed = |key: &str, value: &String| self.current.get(&(group, key.to_string())).is_some_and(|c| c != value);
        let outside: Vec<_> = values.iter().filter(|(key, value)| changed(key, value)).map(|(key, _)| (group, key.to_string())).collect();
        for key in outside {
            if self.failed.remove(&key) {
                self.wanted.remove(&key);
            }
        }
        self.current.retain(|(g, _), _| *g != group);
        for (key, value) in values {
            self.current.insert((group, key.to_string()), value.clone());
        }
        let (current, failed) = (&self.current, &mut self.failed);
        self.wanted.retain(|key, value| {
            key.0 != group || current.get(key).is_some_and(|c| c != value || failed.contains(key))
        });
        failed.retain(|key| self.wanted.contains_key(key));
    }

    /// Uma escolha da pessoa.
    pub fn want(&mut self, group: Group, key: &str, value: &str) {
        let key = (group, key.to_string());
        self.failed.remove(&key);
        if self.current.get(&key).is_some_and(|c| c == value) {
            self.wanted.remove(&key);
        } else {
            self.wanted.insert(key, value.to_string());
        }
    }

    /// O que o controle mostra: a escolha ou, sem ela, o que está em uso.
    pub fn value(&self, group: Group, key: &str) -> Option<&str> {
        let key = (group, key.to_string());
        self.wanted.get(&key).or_else(|| self.current.get(&key)).map(String::as_str)
    }

    /// Quantas mudanças o grupo tem.
    pub fn count(&self, group: Group) -> usize {
        self.wanted.keys().filter(|(g, _)| *g == group).count()
    }

    pub fn is_empty(&self) -> bool {
        self.wanted.is_empty()
    }

    /// O fim de um Aplicar: o que foi mandado deixa de ser escolha (e a marca de uma falha anterior sai), e o que não
    /// valeu (um app que não se pintou, o reload que falhou) volta a ficar marcado, para tentar de novo.
    pub fn settle(&mut self, sent: &Extras, failed: &Extras) {
        for (key, value) in pairs(sent) {
            self.failed.remove(&key);
            if self.wanted.get(&key) == Some(&value) {
                self.wanted.remove(&key);
            }
        }
        for (key, value) in pairs(failed) {
            if self.current.contains_key(&key) {
                self.failed.insert(key.clone());
                self.wanted.insert(key, value);
            }
        }
    }

    /// Reverter: as escolhas saem.
    pub fn clear(&mut self) {
        self.wanted.clear();
        self.failed.clear();
    }

    /// Só as chaves mudadas, para o Aplicar gravar.
    pub fn extras(&self) -> Extras {
        let mut extras = Extras::default();
        for ((group, key), value) in &self.wanted {
            match group {
                Group::Component => extras.components.push((key.clone(), value.clone())),
                Group::Effect => extras.effects.push((key.clone(), value.clone())),
                Group::App => extras.apps.push((key.clone(), value == "true")),
                Group::Cursor => extras.cursor_size = value.parse().ok(),
            }
        }
        extras
    }
}

/// As pendências da página, repartidas com as seções, e o aviso de que uma escolha mudou (a página refaz o resumo e
/// os botões).
#[derive(Default)]
pub struct Wait {
    pub pending: RefCell<Pending>,
    changed: RefCell<Option<Rc<dyn Fn()>>>,
}

impl Wait {
    pub fn on_change(&self, changed: impl Fn() + 'static) {
        *self.changed.borrow_mut() = Some(Rc::new(changed));
    }

    /// Uma escolha da pessoa num controle.
    pub fn want(&self, group: Group, key: &str, value: &str) {
        self.pending.borrow_mut().want(group, key, value);
        let changed = self.changed.borrow().clone();
        if let Some(changed) = changed {
            changed();
        }
    }

    /// O que o controle mostra.
    pub fn value(&self, group: Group, key: &str) -> String {
        self.pending.borrow().value(group, key).unwrap_or_default().to_string()
    }
}

/// As mudanças, pela chave daqui.
fn pairs(extras: &Extras) -> Vec<((Group, String), String)> {
    let of = |group, list: &[(String, String)]| list.iter().map(move |(k, v)| ((group, k.clone()), v.clone())).collect::<Vec<_>>();
    let mut all = of(Group::Component, &extras.components);
    all.extend(of(Group::Effect, &extras.effects));
    all.extend(extras.apps.iter().map(|(app, on)| ((Group::App, app.clone()), on.to_string())));
    all.extend(extras.cursor_size.map(|size| ((Group::Cursor, "cursor_size".to_string()), size.to_string())));
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loaded() -> Pending {
        let mut pending = Pending::default();
        pending.sync(Group::Component, &[("corners", "round".into()), ("component_opacity", "".into())]);
        pending.sync(Group::App, &[("kitty", "false".into()), ("btop", "true".into())]);
        pending.sync(Group::Cursor, &[("cursor_size", "24".into())]);
        pending
    }

    #[test]
    fn a_choice_waits_and_undoing_it_by_hand_leaves_nothing() {
        let mut pending = loaded();
        assert!(pending.is_empty());
        pending.want(Group::Component, "corners", "square");
        assert_eq!((pending.value(Group::Component, "corners"), pending.count(Group::Component)), (Some("square"), 1));
        pending.want(Group::Component, "corners", "round");
        assert!(pending.is_empty());
        assert_eq!(pending.value(Group::Component, "corners"), Some("round"));
    }

    #[test]
    fn an_outside_change_keeps_what_the_person_chose_and_follows_the_rest() {
        let mut pending = loaded();
        pending.want(Group::Component, "component_opacity", "90");
        pending.want(Group::App, "kitty", "true");
        // Por fora: os cantos mudam (acompanha) e o kitty liga (a pendência vira o que está em uso)
        pending.sync(Group::Component, &[("corners", "square".into()), ("component_opacity", "".into())]);
        pending.sync(Group::App, &[("kitty", "true".into()), ("btop", "true".into())]);
        assert_eq!(pending.value(Group::Component, "corners"), Some("square"));
        assert_eq!(pending.value(Group::Component, "component_opacity"), Some("90"));
        assert_eq!((pending.count(Group::Component), pending.count(Group::App)), (1, 0));
    }

    #[test]
    fn the_choice_of_an_app_that_was_removed_is_dropped() {
        let mut pending = loaded();
        pending.want(Group::App, "kitty", "true");
        pending.sync(Group::App, &[("btop", "true".into())]);
        assert!(pending.is_empty());
        assert_eq!(pending.value(Group::App, "kitty"), None);
    }

    /// O Aplicar grava `sent` (o config passa a dizer isso) e `failed` não vale.
    fn apply(pending: &mut Pending, sent: &Extras, failed: &Extras) {
        let saved: Vec<(&str, String)> = sent.apps.iter().map(|(app, on)| (app.as_str(), on.to_string())).collect();
        pending.sync(Group::App, &saved);
        pending.settle(sent, failed);
        pending.sync(Group::App, &saved);
    }

    fn kitty_on() -> (Pending, Extras) {
        let mut pending = loaded();
        pending.want(Group::App, "kitty", "true");
        let sent = pending.extras();
        (pending, sent)
    }

    #[test]
    fn an_apply_that_works_leaves_nothing_pending() {
        let (mut pending, sent) = kitty_on();
        apply(&mut pending, &sent, &Extras::default());
        assert!(pending.is_empty());
    }

    #[test]
    fn a_part_that_fails_stays_pending() {
        let (mut pending, sent) = kitty_on();
        apply(&mut pending, &sent, &sent);
        assert_eq!(pending.extras(), sent);
    }

    #[test]
    fn a_retry_that_works_clears_the_part() {
        let (mut pending, sent) = kitty_on();
        apply(&mut pending, &sent, &sent);
        apply(&mut pending, &sent, &Extras::default());
        assert!(pending.is_empty());
    }

    #[test]
    fn a_retry_that_fails_again_stays_pending() {
        let (mut pending, sent) = kitty_on();
        apply(&mut pending, &sent, &sent);
        apply(&mut pending, &sent, &sent);
        assert_eq!(pending.extras(), sent);
    }

    #[test]
    fn an_outside_change_of_the_key_being_applied_is_not_undone() {
        let mut pending = loaded();
        pending.want(Group::Component, "component_opacity", "90");
        let sent = pending.extras();
        // Outro valor chega enquanto o Aplicar roda: o fim dele não deixa o mandado pendente
        pending.sync(Group::Component, &[("corners", "round".into()), ("component_opacity", "70".into())]);
        pending.settle(&sent, &Extras::default());
        assert!(pending.is_empty());
    }

    #[test]
    fn an_outside_change_or_the_person_drops_the_failed_part() {
        let (mut pending, sent) = kitty_on();
        apply(&mut pending, &sent, &sent);
        // Desligado por fora (terminal): o valor velho não volta
        pending.sync(Group::App, &[("kitty", "false".into())]);
        assert!(pending.is_empty());
        // Desligar é uma escolha nova; ligar de volta não deixa nada
        apply(&mut pending, &sent, &sent);
        pending.want(Group::App, "kitty", "false");
        assert_eq!(pending.count(Group::App), 1);
        pending.want(Group::App, "kitty", "true");
        assert!(pending.is_empty());
        apply(&mut pending, &sent, &sent);
        pending.clear();
        pending.sync(Group::App, &[("kitty", "true".into())]);
        assert!(pending.is_empty());
    }

    #[test]
    fn only_the_changed_keys_are_applied_and_revert_drops_them() {
        let mut pending = loaded();
        pending.sync(Group::Effect, &[("blur", "true".into()), ("shadows", "true".into())]);
        pending.want(Group::Component, "component_opacity", "85");
        pending.want(Group::Effect, "blur", "false");
        pending.want(Group::App, "btop", "false");
        pending.want(Group::Cursor, "cursor_size", "32");
        let extras = pending.extras();
        assert_eq!(extras.components, [("component_opacity".to_string(), "85".to_string())]);
        assert_eq!(extras.effects, [("blur".to_string(), "false".to_string())]);
        assert_eq!(extras.apps, [("btop".to_string(), false)]);
        assert_eq!(extras.cursor_size, Some(32));
        pending.clear();
        assert!(pending.is_empty() && pending.extras() == Extras::default());
    }
}
