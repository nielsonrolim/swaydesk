//! A saída de uma janela layer-shell com o teclado: se ela some (monitor desligado, cabo tirado), o Sway 1.10 não
//! fecha nem move a superfície, que segue sem ser vista e com o teclado.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk4::prelude::*;
use gtk4::{gdk, glib};

/// Quanto o compositor tem para pôr a janela em outra saída (do Sway 1.11 em diante, ele a fecha ou move, e o
/// gtk4-layer-shell a recria). O 1.10 não a põe de volta nem na mesma saída religada logo: aí fecha
const MOVE_WAIT: Duration = Duration::from_millis(500);
const LOOK_AGAIN: Duration = Duration::from_millis(200);
/// Quantas vezes procurar a saída depois de a janela aparecer
const LOOKS: u32 = 50;

#[derive(Default)]
pub struct OutputWatch {
    current: RefCell<Option<gdk::Monitor>>,
    lost: Cell<bool>,
    /// Cada perda ganha um número: o prazo de uma anterior não age na atual
    generation: Cell<u64>,
    /// O widget com o foco quando a saída sumiu: ficar sem sensibilidade o tira
    focus: RefCell<Option<glib::WeakRef<gtk4::Widget>>>,
}

impl OutputWatch {
    /// A saída sumiu e a janela ainda não entrou em outra
    pub fn lost(&self) -> bool {
        self.lost.get()
    }

    /// O conector da saída da janela, se o GDK souber
    pub fn name(&self) -> Option<String> {
        self.current.borrow().as_ref().and_then(|m| m.connector()).map(|c| c.to_string())
    }

    fn entered(&self, window: &gtk4::Window, monitor: gdk::Monitor) {
        self.current.replace(Some(monitor));
        self.found(window);
    }

    /// Volta a aceitar teclas e cliques, com o foco onde estava
    fn found(&self, window: &gtk4::Window) -> bool {
        if !self.lost.replace(false) {
            return false;
        }
        window.set_sensitive(true);
        if let Some(widget) = self.focus.take().and_then(|w| w.upgrade()) {
            widget.grab_focus();
        }
        true
    }
}

fn present(monitor: &gdk::Monitor) -> bool {
    let Some(display) = gdk::Display::default() else { return false };
    let monitors = display.monitors();
    (0..monitors.n_items()).any(|i| monitors.item(i).and_downcast::<gdk::Monitor>().as_ref() == Some(monitor))
}

/// Se há layer-shell; sem ele as janelas são comuns, sem teclado exclusivo nem saída a perder
pub fn on_layer_shell() -> bool {
    gtk4_layer_shell::is_supported()
}

/// Vigia a saída da janela (chamar antes de ela aparecer). Desde que a saída some até a janela entrar em outra, ela
/// ignora teclas e cliques; se não entrar em [`MOVE_WAIT`], chama `gone`, que a fecha, esconde ou mapeia de novo.
pub fn watch(window: &gtk4::Window, gone: impl Fn() + 'static) -> Rc<OutputWatch> {
    let watch = Rc::new(OutputWatch::default());
    if !on_layer_shell() {
        return watch;
    }
    // Sem realizar a janela aqui: quem chama ainda liga o connect_realize dele
    let w = watch.clone();
    let listen = move |window: &gtk4::Window| {
        let Some(surface) = window.surface() else { return };
        let (w, win) = (w.clone(), window.downgrade());
        surface.connect_enter_monitor(move |_, monitor| {
            if let Some(window) = win.upgrade() {
                w.entered(&window, monitor.clone());
            }
        });
    };
    if window.is_realized() {
        listen(window);
    } else {
        window.connect_realize(listen);
    }
    // O enter pode não vir: na superfície que o Sway 1.12 manda recriar, a entrada chega antes de o GDK ter o monitor,
    // e ele não emite o sinal. Depois, o monitor_at_surface já o mostra
    let w = watch.clone();
    window.connect_map(move |window| {
        let (w, win) = (Rc::downgrade(&w), window.downgrade());
        let mut looks = 0;
        glib::timeout_add_local(LOOK_AGAIN, move || {
            looks += 1;
            let (Some(w), Some(window)) = (w.upgrade(), win.upgrade()) else { return glib::ControlFlow::Break };
            if looks > LOOKS || !window.is_mapped() || w.current.borrow().is_some() {
                return glib::ControlFlow::Break;
            }
            let Some(surface) = window.surface() else { return glib::ControlFlow::Continue };
            let display = gtk4::prelude::WidgetExt::display(&window);
            if let Some(monitor) = display.monitor_at_surface(&surface).filter(present) {
                w.entered(&window, monitor);
            }
            glib::ControlFlow::Continue
        });
    });
    let w = watch.clone();
    window.connect_unmap(move |window| {
        w.current.replace(None);
        // Uma abertura nova não herda a saída perdida
        w.found(window);
    });
    let Some(display) = gdk::Display::default() else { return watch };
    let gone = Rc::new(gone);
    let (w, win) = (Rc::downgrade(&watch), window.downgrade());
    display.monitors().connect_items_changed(move |_, _, removed, _| {
        let (Some(w), Some(window)) = (w.upgrade(), win.upgrade()) else { return };
        // Sem saber em qual está (ela sumiu antes de o GDK a dizer), qualquer saída que some pode ser a dela
        let gone_now = match w.current.borrow().as_ref() {
            Some(monitor) => !present(monitor),
            None => removed > 0 && !w.lost.get(),
        };
        if !gone_now || !window.is_mapped() {
            return;
        }
        w.current.replace(None);
        w.lost.set(true);
        let generation = w.generation.get() + 1;
        w.generation.set(generation);
        w.focus.replace(gtk4::prelude::GtkWindowExt::focus(&window).map(|f| f.downgrade()));
        window.set_sensitive(false);
        let (w, win, gone) = (Rc::downgrade(&w), window.downgrade(), gone.clone());
        glib::timeout_add_local_once(MOVE_WAIT, move || {
            let (Some(w), Some(window)) = (w.upgrade(), win.upgrade()) else { return };
            // um residente usa a janela de novo
            if w.generation.get() == generation && w.found(&window) {
                gone();
            }
        });
    });
    watch
}
