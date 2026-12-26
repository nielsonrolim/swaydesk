//! O bloqueio de tela e as janelas que ficam com o teclado: elas o largam quando a tela bloqueia, e não o tomam com ela
//! bloqueada.
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk4::glib;
use gtk4::prelude::*;
use gtk4_layer_shell::{KeyboardMode, LayerShell};

pub use swaydesk_common::lockers::{locked, locked_anywhere};

/// Com o teclado na janela, de quanto em quanto tempo se pergunta pelo bloqueio
const LOOK: Duration = Duration::from_millis(250);

/// Chama `on_lock` quando a tela bloqueia: na hora, se o foco da janela muda, e em até um quarto de segundo se não muda.
/// Um popover com autohide (o menu da dock, os da grade, o do botão direito de um campo) segura o teclado do seat: o
/// bloqueio nem aparece no foco, e a senha não chega a ele nem depois de o popover fechar. Por isso o sway-lock pede que
/// eles fechem antes de bloquear; isto aqui é a reserva, para um bloqueio que não veio dele. Só pergunta enquanto a janela tem o teclado. Ligue antes dos outros avisos de foco dela.
pub fn watch(window: &gtk4::Window, on_lock: impl Fn() + 'static) {
    let running = Cell::new(false);
    let check = Rc::new(move || {
        // Esconder a janela muda o foco dela de novo
        if running.replace(true) {
            return;
        }
        if locked() {
            on_lock();
        }
        running.set(false);
    });
    let looking: Rc<RefCell<Option<glib::SourceId>>> = Rc::default();
    window.connect_is_active_notify(move |window| {
        if let Some(look) = looking.take() {
            look.remove();
        }
        if window.is_active() {
            let (weak, check, slot) = (window.downgrade(), check.clone(), Rc::downgrade(&looking));
            looking.replace(Some(glib::timeout_add_local(LOOK, move || {
                if weak.upgrade().is_some_and(|window| window.is_active()) {
                    check();
                    return glib::ControlFlow::Continue;
                }
                if let Some(slot) = slot.upgrade() {
                    slot.take();
                }
                glib::ControlFlow::Break
            })));
        }
        check();
    });
}

/// A camada larga o teclado. Com a tela bloqueada, largá-lo à vista o tiraria do bloqueio (o Sway o passa adiante, e a senha
/// não chegaria a lugar nenhum); uma camada que sai não faz isso: ela sai e volta já sem ele.
pub fn let_go(window: &gtk4::Window) {
    let hide = window.is_visible() && locked();
    if hide {
        window.set_visible(false);
    }
    window.set_keyboard_mode(KeyboardMode::None);
    if hide {
        window.set_visible(true);
    }
}
