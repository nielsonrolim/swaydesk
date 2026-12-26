//! As janelas da barra, uma por tela.
use std::collections::HashMap;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{gdk, glib, CenterBox, Orientation};
use gtk4_layer_shell::{Edge, Layer, LayerShell};
use swaydesk_topbar_logic::state::State;
use swaydesk_tray::Host;

use crate::areas::{Areas, Mode};
use crate::runner::Runner;

pub const NAMESPACE: &str = "swaydesk-bar";
const HEIGHT: i32 = 26;

/// Os módulos rodando, pelo id.
pub type Runners = HashMap<&'static str, Rc<Runner>>;

/// O que cada bloco entrega à janela. Sem o que mostrar, o widget se esconde sozinho (set_visible).
pub trait Block {
    fn widget(&self) -> gtk4::Widget;
}

/// A barra de uma tela. A janela (e o espaço que ela reserva) dura o que a tela durar; quando a config muda os blocos, só
/// o conteúdo se refaz: uma janela nova ao lado da velha empurraria as janelas da pessoa por um instante.
pub struct Window {
    window: gtk4::Window,
    /// O nome da tela no Sway (o connector do GDK)
    output: String,
    areas: Option<Areas>,
    mode: Option<Mode>,
}

impl Window {
    /// Nasce escondida e sem tela: quem cria chama o `put_on`, o `fill` e o `set_shown`.
    pub fn new() -> Window {
        let window = gtk4::Window::new();
        window.set_widget_name("topbar");
        window.init_layer_shell();
        window.set_namespace(NAMESPACE);
        window.set_layer(Layer::Top);
        for edge in [Edge::Top, Edge::Left, Edge::Right] {
            window.set_anchor(edge, true);
        }
        window.auto_exclusive_zone_enable();
        window.set_default_size(0, HEIGHT);
        // A tela que sai fecha a superfície dela: sem isto, a janela seria destruída, e ela serve à próxima tela
        window.connect_close_request(|_| glib::Propagation::Stop);
        Window { window, output: String::new(), areas: None, mode: None }
    }

    /// A tela da janela, ainda escondida e vazia.
    pub fn put_on(&mut self, monitor: &gdk::Monitor, output: &str) {
        self.window.set_monitor(monitor);
        self.output = output.to_string();
    }

    /// A tela saiu: a janela fica guardada, vazia. Destruída, deixaria os buffers dela para trás no GTK 4.18, a cada queda
    /// do monitor.
    pub fn retire(&mut self) {
        self.window.set_visible(false);
        self.window.set_child(gtk4::Widget::NONE);
        (self.areas, self.mode) = (None, None);
    }

    /// Os blocos da barra, de novo.
    pub fn fill(&mut self, blocks: &[Vec<&'static str>; 3], runners: &Runners, tray: Option<&Rc<Host>>) {
        (self.areas, self.mode) = (None, None);
        let [left, center, right] = blocks.each_ref().map(|ids| {
            let side = gtk4::Box::new(Orientation::Horizontal, 0);
            for &id in ids {
                match id {
                    "sway/workspaces" => side.append(&self.areas.insert(Areas::new(&self.output)).widget()),
                    "sway/mode" => side.append(&self.mode.insert(Mode::new()).widget()),
                    "tray" => {
                        if let Some(host) = tray {
                            side.append(&host.view());
                        }
                    }
                    _ => {
                        if let Some(runner) = runners.get(id) {
                            side.append(&runner.view());
                        }
                    }
                }
            }
            side
        });
        let content = CenterBox::new();
        content.set_height_request(HEIGHT);
        content.set_start_widget(Some(&left));
        content.set_center_widget(Some(&center));
        content.set_end_widget(Some(&right));
        self.window.set_child(Some(&content));
    }

    /// Escondida, a janela sai da tela e devolve o espaço que reservava.
    pub fn set_shown(&self, shown: bool) {
        self.window.set_visible(shown);
    }

    pub fn update(&self, state: &State, groups: &[(String, usize)]) {
        if let Some(areas) = &self.areas {
            areas.update(&state.workspaces, groups);
        }
        if let Some(mode) = &self.mode {
            mode.update(state.mode.as_deref().unwrap_or("default"));
        }
    }
}
