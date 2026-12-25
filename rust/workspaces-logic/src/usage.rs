//! Se alguém está usando a tela em que o teclado ficou enquanto a em uso está fora: quem digita ali não pode perder o teclado quando
//! ela volta. Acordar o computador e digitar a senha não contam.
use std::collections::HashSet;
use std::time::Duration;

use serde_json::Value;

use super::{focused, has_keyboard, ids};

/// Tanto tempo sem uso é uma pausa.
pub const PAUSE: Duration = Duration::from_secs(2);
/// Sem essa certeza, o começo do uso pode ser um vídeo que a volta da tela pôs à vista: tem de vir de antes dela.
const SETTLED: Duration = Duration::from_secs(1);
/// A folga para o aviso da pausa chegar.
const MARGIN: Duration = Duration::from_millis(500);

/// `slept`: quanto tempo o computador já passou suspenso. Se mudou, o que se sabia antes não vale.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    /// Quando a escuta começou, desbloqueada, se ainda não houve nenhuma pausa
    since: Option<(Duration, Duration)>,
    /// O `slept` da última pausa, se foi com a sessão desbloqueada: a senha vem depois de uma bloqueada
    paused: Option<Duration>,
    /// Desde quando há uso, depois de uma pausa
    active: Option<Duration>,
    /// O aviso só vem de tecla, toque ou mouse
    sure: bool,
    /// Na última pausa: o que tinha o teclado, e o que havia na árvore
    seen: Option<(i64, HashSet<i64>)>,
    /// Numa pausa, uma janela que se abriu tirou o teclado de outra: (de, para)
    alone: Vec<(i64, i64)>,
}

impl Usage {
    /// A escuta começou, com o aviso que vídeo nenhum cala nem dispara: uma pausa será sempre avisada.
    pub fn started(&mut self, unlocked: bool, now: Duration, slept: Duration) {
        self.sure = true;
        self.since = unlocked.then_some((now, slept));
    }

    pub fn idled(&mut self, tree: &Value, slept: Duration) {
        self.since = None;
        self.paused = has_keyboard(tree).then_some(slept);
        self.active = None;
        self.seen = focused(tree).map(|id| (id, ids(tree)));
    }

    pub fn resumed(&mut self, tree: &Value, now: Duration) {
        self.active = Some(now);
        // A tela se bloqueou durante a pausa: é a senha
        self.paused = self.paused.filter(|_| has_keyboard(tree));
        self.alone.extend(self.opened(tree));
        self.seen = None;
    }

    /// A janela que se abriu desde a pausa e tem o teclado, e a que o tinha. Só uma nova: a tecla que acaba com a pausa já pode ter
    /// levado o teclado a outra, mas não abre uma janela tão depressa.
    fn opened(&self, tree: &Value) -> Option<(i64, i64)> {
        let (before, all) = self.seen.as_ref()?;
        let now = focused(tree)?;
        (!all.contains(&now)).then_some((*before, now))
    }

    /// O teclado foi de `from` para onde está sem ninguém: só janelas que se abriram nas pausas.
    pub fn by_itself(&self, from: i64, tree: &Value) -> bool {
        let steps = self.alone.iter().copied().chain(self.opened(tree));
        let end = steps.fold(from, |at, (before, after)| if at == before { after } else { at });
        end != from && focused(tree) == Some(end)
    }

    pub fn in_use(&self, unlocked: bool, now: Duration, slept: Duration) -> bool {
        let awake = |then: Duration| slept.abs_diff(then) < MARGIN;
        let after_a_pause = self.active.is_some_and(|start| self.sure || now.saturating_sub(start) >= SETTLED) && self.paused.is_some_and(awake);
        // Quem não para nunca não dá pausa nenhuma
        let nonstop = self.since.is_some_and(|(start, then)| awake(then) && now.saturating_sub(start) > PAUSE + MARGIN);
        unlocked && (after_a_pause || nonstop)
    }
}
