//! Os efeitos do SwayFX: cantos, blur, sombras, o blur das camadas, o escurecimento e as animações, do [effects] do
//! config.toml. A seção só aparece no SwayFX (desktop::swayfx, o mesmo `sway --version` que decide o 10-effects.conf);
//! no Sway puro ela nem é mostrada. As mudanças esperam o Aplicar da página (pending.rs).
//! As animações pedem o SwayFX 0.6: num 0.5, a linha some; com a versão ilegível, ela fica com o aviso.
use std::cell::Cell;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{gio, glib};
use swaydesk_common::config::{Config, MAX_ANIMATION_DURATION_MS, MAX_CORNER_RADIUS};
use swaydesk_common::i18n::tr;
use swaydesk_theme::{desktop as dc, fill_one};

use crate::pending::{Group, Wait};

/// A primeira versão do SwayFX com o animation_duration_ms
const ANIMATIONS_SINCE: (u32, u32) = (0, 6);

pub struct EffectsSection {
    /// O título, as linhas e a nota, tudo escondido até a detecção achar o SwayFX
    pub root: gtk4::Box,
    corner_radius: gtk4::SpinButton,
    /// Os cantos retos põem o corner_radius padrão em vigor como 0
    corner_note: gtk4::Label,
    blur: gtk4::Switch,
    shadows: gtk4::Switch,
    layer_blur: gtk4::Switch,
    dim_inactive: gtk4::Scale,
    animations_row: gtk4::Box,
    animation_duration_ms: gtk4::SpinButton,
    animations_hint: gtk4::Label,
    wait: Rc<Wait>,
    /// Enchendo os controles (o load): a mudança não é do usuário
    updating: Cell<bool>,
}

/// Uma linha: o rótulo à esquerda, ligado ao controle pelo mnemonic (que também é o nome dele no leitor de tela), e o
/// controle à direita.
pub(crate) fn row(text: &str, control: &impl IsA<gtk4::Widget>) -> gtk4::Box {
    let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
    let label = gtk4::Label::new(Some(text));
    label.set_xalign(0.0);
    label.set_hexpand(true);
    // Um texto longo (o espanhol) quebra, em vez de alargar a metade e juntar tudo numa coluna
    label.set_wrap(true);
    label.set_mnemonic_widget(Some(control));
    row.append(&label);
    row.append(control);
    row
}

pub(crate) fn switch() -> gtk4::Switch {
    let switch = gtk4::Switch::new();
    switch.set_valign(gtk4::Align::Center);
    switch
}

impl EffectsSection {
    pub fn new(wait: Rc<Wait>) -> Rc<EffectsSection> {
        let root = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
        root.set_visible(false);
        let corner_radius = gtk4::SpinButton::with_range(0.0, MAX_CORNER_RADIUS as f64, 1.0);
        let blur = switch();
        let shadows = switch();
        let layer_blur = switch();
        let dim_inactive = gtk4::Scale::with_range(gtk4::Orientation::Horizontal, 0.0, 1.0, 0.05);
        dim_inactive.set_size_request(200, -1);
        dim_inactive.set_digits(2);
        dim_inactive.set_draw_value(true);
        let animation_duration_ms = gtk4::SpinButton::with_range(0.0, MAX_ANIMATION_DURATION_MS as f64, 50.0);
        root.append(&row(&tr("Rounded corners (px)"), &corner_radius));
        let corner_note = gtk4::Label::new(None);
        corner_note.set_xalign(0.0);
        corner_note.set_wrap(true);
        corner_note.set_visible(false);
        corner_note.add_css_class("dim-label");
        root.append(&corner_note);
        root.append(&row(&tr("Blur behind windows"), &blur));
        root.append(&row(&tr("Window shadows"), &shadows));
        root.append(&row(&tr("Blur behind the bar, dock and popups"), &layer_blur));
        root.append(&row(&tr("Dim inactive windows"), &dim_inactive));
        let animations_row = row(&tr("Animations (ms, 0 turns them off)"), &animation_duration_ms);
        root.append(&animations_row);
        let animations_hint = gtk4::Label::new(Some(&tr("Animations need SwayFX 0.6 or newer")));
        animations_hint.set_xalign(0.0);
        animations_hint.add_css_class("dim-label");
        animations_hint.set_visible(false);
        root.append(&animations_hint);
        let this = Rc::new(EffectsSection {
            root,
            corner_radius,
            corner_note,
            blur,
            shadows,
            layer_blur,
            dim_inactive,
            animations_row,
            animation_duration_ms,
            animations_hint,
            wait,
            updating: Cell::new(false),
        });
        this.connect();
        this.detect();
        this
    }

    /// O número digitado vale sem o Enter nem sair do campo (o Aplicar, sem outra mudança, estaria cinza): o texto
    /// que já é um número da faixa entra na hora, como o hex.
    fn follow_typing(self: &Rc<Self>, spin: &gtk4::SpinButton, key: &'static str) {
        let weak = Rc::downgrade(self);
        let spin_weak = spin.downgrade();
        spin.connect_changed(move |editable| {
            let (Some(me), Some(spin)) = (weak.upgrade(), spin_weak.upgrade()) else { return };
            let (min, max) = spin.range();
            let typed = editable.text().trim().parse::<i32>().ok().filter(|v| (min..=max).contains(&f64::from(*v)));
            if let Some(value) = typed.filter(|_| !me.updating.get()) {
                me.changed(key, &value.to_string());
            }
        });
    }

    fn connect(self: &Rc<Self>) {
        self.follow_typing(&self.corner_radius, "corner_radius");
        self.follow_typing(&self.animation_duration_ms, "animation_duration_ms");
        let changed = |me: &Rc<Self>, key: &'static str, text: String| {
            if !me.updating.get() {
                me.changed(key, &text);
            }
        };
        let weak = Rc::downgrade(self);
        self.corner_radius.connect_value_changed(move |spin| {
            if let Some(me) = weak.upgrade() {
                changed(&me, "corner_radius", spin.value_as_int().to_string());
            }
        });
        for (switch, key) in [(&self.blur, "blur"), (&self.shadows, "shadows"), (&self.layer_blur, "layer_blur")] {
            let weak = Rc::downgrade(self);
            switch.connect_active_notify(move |switch| {
                if let Some(me) = weak.upgrade() {
                    changed(&me, key, switch.is_active().to_string());
                }
            });
        }
        let weak = Rc::downgrade(self);
        self.dim_inactive.connect_value_changed(move |scale| {
            if let Some(me) = weak.upgrade() {
                // Em centésimos, como no config: o passo de 0.05 da Scale não vira 0.15000000000000002
                let hundredths = (scale.value() * 100.0).round() as u32;
                changed(&me, "dim_inactive", format!("{:?}", f64::from(hundredths) / 100.0));
            }
        });
        let weak = Rc::downgrade(self);
        self.animation_duration_ms.connect_value_changed(move |spin| {
            if let Some(me) = weak.upgrade() {
                changed(&me, "animation_duration_ms", spin.value_as_int().to_string());
            }
        });
    }

    /// O `sway --version` fora da thread da interface (até 5 s); a seção aparece só no SwayFX.
    fn detect(self: &Rc<Self>) {
        let me = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            let Ok(found) = gio::spawn_blocking(dc::swayfx).await else { return };
            let Some(me) = me.upgrade() else { return };
            let Some(version) = found else { return };
            // Num SwayFX que se sabe anterior ao 0.6, a diretiva daria erro de config: a linha some. Ilegível, fica com
            // o aviso
            let old = version.is_some_and(|v| v < ANIMATIONS_SINCE);
            me.animations_row.set_visible(!old);
            me.animations_hint.set_visible(version.is_none());
            me.root.set_visible(true);
        });
    }

    /// Os controles com o [effects] do config e, por cima, o que espera o Aplicar.
    pub fn load(&self, config: &Config) {
        let effects = &config.effects;
        let hundredths = format!("{:?}", f64::from(effects.dim_inactive) / 100.0);
        self.wait.pending.borrow_mut().sync(
            Group::Effect,
            &[
                ("corner_radius", effects.corner_radius.to_string()),
                ("blur", effects.blur.to_string()),
                ("shadows", effects.shadows.to_string()),
                ("layer_blur", effects.layer_blur.to_string()),
                ("dim_inactive", hundredths),
                ("animation_duration_ms", effects.animation_duration_ms.to_string()),
            ],
        );
        let value = |key| self.wait.value(Group::Effect, key);
        self.updating.set(true);
        self.corner_radius.set_value(value("corner_radius").parse().unwrap_or_default());
        self.blur.set_active(value("blur") == "true");
        self.shadows.set_active(value("shadows") == "true");
        self.layer_blur.set_active(value("layer_blur") == "true");
        self.dim_inactive.set_value(value("dim_inactive").parse().unwrap_or_default());
        self.animation_duration_ms.set_value(value("animation_duration_ms").parse().unwrap_or_default());
        self.updating.set(false);
        self.update_corner_note(config);
    }

    /// A nota dos cantos retos, com os cantos e o raio que estão escolhidos, aplicados ou não.
    pub fn update_corner_note(&self, config: &Config) {
        let mut chosen = config.clone();
        chosen.corners = self.wait.value(Group::Component, "corners");
        chosen.effects.corner_radius = self.wait.value(Group::Effect, "corner_radius").parse().unwrap_or_default();
        let shadowed = chosen.window_effects().corner_radius != chosen.effects.corner_radius;
        if shadowed {
            self.corner_note.set_text(&fill_one(&tr("With square corners, the default %s counts as 0"), &chosen.effects.corner_radius.to_string()));
        }
        self.corner_note.set_visible(shadowed);
    }

    /// Uma mudança do usuário: fica esperando o Aplicar.
    fn changed(&self, key: &str, text: &str) {
        self.wait.want(Group::Effect, key, text);
    }
}
