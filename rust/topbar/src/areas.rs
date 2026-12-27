//! Os botões das áreas e o nome do modo, um de cada por janela.
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk4::{gdk, glib, prelude::*};
use swaydesk_topbar_logic::areas::{buttons, go, mode, scroll, At, Button, Wheel};
use swaydesk_workspaces_logic::Workspace;

use crate::bar::Block;
use crate::sway;

/// As cores de hoje: ocupadas claras, as que não existem apagadas, a do foco com o fundo de destaque. O mouse vem antes dos
/// estados: não esconde a do foco nem a urgente. O resto vem da regra
/// comum (`window#topbar button`), e o `window` daqui é para o padding vencer o dela.
pub const CSS: &str = "
window #workspaces button {
  min-width: 20px;
  padding: 0 6px;
  font-weight: bold;
}
#workspaces button.empty:not(.visible) { color: $dim-state; }
#workspaces button:hover { background: $bg-hover; }
#workspaces button.focused { background: @accent; color: @on_accent; }
#workspaces button.urgent { background: #fc4138; color: $urgent-text; }
#mode { padding: 0 8px; background: @accent; color: @on_accent; }
";

/// Quanto um clique ou um passo da rolagem espera o Sway mostrá-lo; até lá, o passo seguinte conta dele.
const ASKED: Duration = Duration::from_secs(1);

pub struct Areas(Rc<Inner>);

struct Inner {
    output: String,
    root: gtk4::Box,
    /// O que está desenhado, na ordem dos filhos do `root`
    drawn: RefCell<Vec<Button>>,
    wheel: RefCell<Wheel>,
    asked: RefCell<Option<(String, Instant)>>,
}

impl Areas {
    pub fn new(output: &str) -> Areas {
        let root = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        root.set_widget_name("workspaces");
        let inner = Rc::new(Inner { output: output.to_string(), root, drawn: RefCell::default(), wheel: RefCell::default(), asked: RefCell::default() });
        inner.follow_the_wheel();
        let areas = Areas(inner);
        areas.update(&[], &[]);
        areas
    }

    /// A cada evento do Sway ou mudança do arquivo de grupos.
    pub fn update(&self, workspaces: &[Workspace], groups: &[(String, usize)]) {
        self.0.draw(buttons(workspaces, groups, &self.0.output));
    }
}

impl Inner {
    fn draw(self: &Rc<Self>, new: Vec<Button>) {
        // Mesmo sem nada a desenhar: dois passos rápidos podem ter ido e voltado
        // E a que abriu em outro monitor, onde a pessoa a prendeu, nunca aparece neste
        let done = |name: &str| new.iter().any(|b| b.name == name && (b.visible || matches!(b.at, At::Elsewhere(_))));
        self.asked.borrow_mut().take_if(|(name, _)| done(name));
        if *self.drawn.borrow() == new {
            return;
        }
        // Os mesmos botões só trocam de classe: um refeito no meio de um clique o perderia
        let same = self.drawn.borrow().iter().map(|b| &b.name).eq(new.iter().map(|b| &b.name));
        if !same {
            while let Some(child) = self.root.first_child() {
                self.root.remove(&child);
            }
            new.iter().for_each(|b| self.root.append(&self.button(b)));
        }
        let mut child = self.root.first_child();
        for b in &new {
            let Some(widget) = child else { break };
            for (class, on) in [("focused", b.focused), ("empty", b.empty), ("urgent", b.urgent), ("visible", b.visible)] {
                if on { widget.add_css_class(class) } else { widget.remove_css_class(class) }
            }
            child = widget.next_sibling();
        }
        self.drawn.replace(new);
    }

    fn button(self: &Rc<Self>, b: &Button) -> gtk4::Button {
        let widget = gtk4::Button::with_label(&b.label);
        widget.set_focusable(false);
        let (weak, name) = (Rc::downgrade(self), b.name.clone());
        widget.connect_clicked(move |_| {
            let Some(inner) = weak.upgrade() else { return };
            // Como a área está agora: o botão pode ter nascido antes dela
            if let Some(b) = inner.drawn.borrow().iter().find(|b| b.name == name) {
                inner.open(b);
            };
        });
        widget
    }

    fn follow_the_wheel(self: &Rc<Self>) {
        let controller = gtk4::EventControllerScroll::new(gtk4::EventControllerScrollFlags::BOTH_AXES);
        let weak = Rc::downgrade(self);
        controller.connect_scroll(move |controller, dx, dy| {
            if let Some(inner) = weak.upgrade() {
                let step = inner.wheel.borrow_mut().push(dx, dy, controller.unit() == gdk::ScrollUnit::Surface);
                if let Some(next) = step {
                    inner.step(next);
                }
            }
            glib::Propagation::Stop
        });
        let weak = Rc::downgrade(self);
        controller.connect_scroll_end(move |_| {
            if let Some(inner) = weak.upgrade() {
                inner.wheel.borrow_mut().end();
            }
        });
        self.root.add_controller(controller);
    }

    fn step(&self, next: bool) {
        let from = self.pending();
        let drawn = self.drawn.borrow();
        let Some(to) = scroll(&drawn, from.as_deref(), next) else { return };
        self.open(to);
    }

    /// A área já pedida que o Sway ainda não mostrou.
    fn pending(&self) -> Option<String> {
        self.asked.borrow().as_ref().filter(|(_, when)| when.elapsed() < ASKED).map(|(name, _)| name.clone())
    }

    fn open(&self, b: &Button) {
        let Some(command) = go(b, &self.output) else { return };
        // A que está em outro monitor não muda a à vista neste, e a que já está à vista não gera evento que limpe o pedido
        let here = !matches!(b.at, At::Elsewhere(_)) && (!b.visible || self.pending().is_some());
        self.asked.replace(here.then(|| (b.name.clone(), Instant::now())));
        sway::command(&command);
    }
}

impl Block for Areas {
    fn widget(&self) -> gtk4::Widget {
        self.0.root.clone().upcast()
    }
}

pub struct Mode {
    root: gtk4::Label,
}

impl Mode {
    pub fn new() -> Mode {
        let root = gtk4::Label::new(None);
        root.set_widget_name("mode");
        root.set_visible(false);
        Mode { root }
    }

    /// "default" esconde.
    pub fn update(&self, name: &str) {
        let text = mode(name);
        self.root.set_text(text.unwrap_or_default());
        self.root.set_visible(text.is_some());
    }
}

impl Block for Mode {
    fn widget(&self) -> gtk4::Widget {
        self.root.clone().upcast()
    }
}
