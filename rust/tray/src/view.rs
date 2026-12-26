//! Os ícones de uma janela: um botão por item.
use crate::host::{Entry, Host};
use crate::{call, icons, log, menu, ITEM};
use gtk4::gdk;
use gtk4::gio;
use gtk4::glib::{self, Variant};
use std::time::Instant;
use gtk4::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;
use swaydesk_tray_logic::item::{Icon, Props, Status};
use swaydesk_tray_logic::scroll::Steps;

const SIZE: i32 = 16;

struct Button {
    entry: Rc<Entry>,
    widget: gtk4::Box,
    icon: Rc<icons::Icon>,
}

pub(crate) struct View {
    root: glib::WeakRef<gtk4::Box>,
    buttons: RefCell<Vec<Button>>,
}

/// Uma linha para o log: de onde vem o ícone e o estado.
pub(crate) fn describe(props: &Props) -> String {
    let icon = match props.icon(SIZE) {
        Some(Icon::Name(name)) => format!("name={name}"),
        Some(Icon::Pixmap(p)) => {
            let sum = p.rgba.iter().fold(0u32, |a, &b| a.wrapping_mul(31).wrapping_add(b.into()));
            format!("pixmap={}x{}:{sum:08x}", p.width, p.height)
        }
        None => "none".into(),
    };
    format!("icon={icon} status={:?} menu={}", props.status, props.menu.as_deref().unwrap_or("-"))
}

/// O que muda quando o item muda de fato: sem o desenho de cada quadro.
pub(crate) fn kind(props: &Props) -> String {
    let icon = match props.icon(SIZE) {
        // Sem o nome: um animado o troca a cada quadro
        Some(Icon::Name(_)) => "name".into(),
        Some(Icon::Pixmap(p)) => format!("pixmap {}x{}", p.width, p.height),
        None => String::new(),
    };
    format!("{icon} {:?} {:?}", props.status, props.menu)
}

fn draw(icon: &Rc<icons::Icon>, props: &Props, scale: i32) {
    let pixels = SIZE * scale.max(1);
    match props.icon(pixels) {
        Some(Icon::Name(name)) if name.starts_with('/') => icon.file(&name, pixels, props.pixmap(pixels)),
        Some(Icon::Name(name)) if std::path::Path::new(&props.icon_theme_path).is_absolute() => {
            icon.in_folder(&props.icon_theme_path, &name, pixels, props.pixmap(pixels))
        }
        Some(Icon::Name(name)) => icon.named(&name, props.pixmap(pixels)),
        Some(Icon::Pixmap(pixmap)) => icon.pixmap(pixmap),
        None => icon.missing(),
    }
}

impl View {
    pub fn new(host: &Rc<Host>) -> (View, gtk4::Widget) {
        let root = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        root.set_widget_name("tray");
        root.set_visible(false);
        // Um clique em qualquer lugar da janela da barra fecha o menu aberto. O controle vive o que a vista viver: a
        // barra redesenhada troca a vista na mesma janela, e dois controles reabririam o menu no segundo clique
        let weak = Rc::downgrade(host);
        let added: Rc<RefCell<Option<(gtk4::Root, gtk4::GestureClick)>>> = Default::default();
        let keep = added.clone();
        root.connect_realize(move |root| {
            let Some(window) = root.root() else { return };
            let click = gtk4::GestureClick::new();
            click.set_button(0);
            click.set_propagation_phase(gtk4::PropagationPhase::Capture);
            let weak = weak.clone();
            click.connect_pressed(move |_, _, _, _| {
                if let Some(host) = weak.upgrade() {
                    host.press_on_bar();
                }
            });
            window.add_controller(click.clone());
            *keep.borrow_mut() = Some((window, click));
        });
        root.connect_unrealize(move |_| {
            if let Some((window, click)) = added.take() {
                window.remove_controller(&click);
            }
        });
        (View { root: root.downgrade(), buttons: Default::default() }, root.upcast())
    }

    pub fn alive(&self) -> bool {
        self.root.upgrade().is_some()
    }

    pub fn update(&self, host: &Rc<Host>, entries: &[Rc<Entry>], changed: Option<&Rc<Entry>>) {
        let Some(root) = self.root.upgrade() else { return };
        let mut buttons = self.buttons.borrow_mut();
        buttons.retain(|b| {
            let stays = entries.iter().any(|e| Rc::ptr_eq(e, &b.entry));
            if !stays {
                root.remove(&b.widget);
            }
            stays
        });
        let mut any = false;
        for entry in entries {
            let props = entry.props.borrow();
            let Some(props) = props.as_ref() else { continue };
            let mut fresh = false;
            let button = match buttons.iter().position(|b| Rc::ptr_eq(&b.entry, entry)) {
                Some(at) => &buttons[at],
                None => {
                    fresh = true;
                    buttons.push(button(host, entry));
                    let new = &buttons[buttons.len() - 1];
                    root.append(&new.widget);
                    new
                }
            };
            if fresh || changed.is_none_or(|c| Rc::ptr_eq(c, entry)) {
                draw(&button.icon, props, button.widget.scale_factor());
            }
            let tooltip = props.tooltip();
            button.widget.set_tooltip_text(Some(tooltip).filter(|t| !t.is_empty()));
            button.widget.set_visible(props.status != Status::Passive);
            any |= props.status != Status::Passive;
        }
        root.set_visible(any);
    }
}

fn button(host: &Rc<Host>, entry: &Rc<Entry>) -> Button {
    let widget = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    widget.add_css_class("tray-item");
    let image = gtk4::Image::new();
    image.set_pixel_size(SIZE);
    widget.append(&image);
    // Numa tela de outra escala, outro pixmap. Depois: o aviso pode vir de dentro de um redesenho
    let weak = Rc::downgrade(host);
    image.connect_scale_factor_notify(move |_| {
        let weak = weak.clone();
        glib::idle_add_local_once(move || {
            if let Some(host) = weak.upgrade() {
                host.redraw();
            }
        });
    });

    let click = gtk4::GestureClick::new();
    click.set_button(0);
    let (weak_host, weak_entry) = (Rc::downgrade(host), Rc::downgrade(entry));
    click.connect_released(move |gesture, _, _, _| {
        let (Some(host), Some(entry), Some(widget)) = (weak_host.upgrade(), weak_entry.upgrade(), gesture.widget()) else {
            return;
        };
        clicked(&host, &entry, &widget, gesture.current_button());
    });
    widget.add_controller(click);

    let scroll = gtk4::EventControllerScroll::new(gtk4::EventControllerScrollFlags::BOTH_AXES);
    let (weak_host, weak_entry) = (Rc::downgrade(host), Rc::downgrade(entry));
    let steps: [RefCell<Steps>; 2] = Default::default();
    scroll.connect_scroll(move |controller, dx, dy| {
        if let (Some(host), Some(entry)) = (weak_host.upgrade(), weak_entry.upgrade()) {
            let (delta, axis, steps) = if dy.abs() >= dx.abs() {
                (dy, "vertical", &steps[0])
            } else {
                (dx, "horizontal", &steps[1])
            };
            let step = match controller.unit() {
                gdk::ScrollUnit::Surface => steps.borrow_mut().pixels(delta),
                _ => steps.borrow_mut().wheel(delta),
            };
            if let Some(step) = step {
                item_call(&host, &entry, "Scroll", &(step, axis).to_variant());
            }
        }
        glib::Propagation::Stop
    });
    widget.add_controller(scroll);

    Button { entry: entry.clone(), widget, icon: icons::Icon::new(entry.item.id(), image) }
}

fn item_call(host: &Rc<Host>, entry: &Entry, method: &'static str, args: &Variant) {
    let id = entry.item.id();
    let target = (entry.item.service.as_str(), entry.item.path.as_str(), ITEM, method);
    call(&host.bus, target, Some(args), move |reply| match reply {
        Ok(_) => log(format_args!("{method}: {id}")),
        Err(e) => log(format_args!("{method} failed: {id}: {e}")),
    });
}

fn clicked(host: &Rc<Host>, entry: &Rc<Entry>, widget: &gtk4::Widget, button: u32) {
    if host.closed_by_press.take().as_ref() == Some(&entry.item) && button != gdk::BUTTON_MIDDLE {
        return;
    }
    let Some(props) = entry.props.borrow().clone() else { return };
    let at = (0i32, 0i32).to_variant();
    // O prazo do menu conta do clique, com a espera do Activate
    let since = Instant::now();
    let open = props.menu.clone().map(|path| {
        let (host, entry, widget) = (host.clone(), entry.clone(), widget.clone());
        move |watching| menu::open(&host, &entry.item, &path, &widget, since, watching)
    });
    match (button, open) {
        (gdk::BUTTON_PRIMARY, Some(open)) if props.item_is_menu => open(None),
        (gdk::BUTTON_PRIMARY, open) => {
            // Os AppIndicator não têm Activate: o erro abre o menu
            let id = entry.item.id();
            // O menu de reserva só vale se nada mais foi pedido ou fechado enquanto o app não respondia
            // A vigia do foco começa aqui: uma janela nova durante o Activate também desfaz o pedido
            if open.is_some() {
                *host.focus.borrow_mut() = Some(menu::watch(host));
            }
            let (asked, weak) = (host.menu_asked.get(), Rc::downgrade(host));
            let target = (entry.item.service.as_str(), entry.item.path.as_str(), ITEM, "Activate");
            call(&host.bus, target, Some(&at), move |reply| {
                let same = weak.upgrade().filter(|h| h.menu_asked.get() == asked);
                let watching = same.as_ref().and_then(|h| h.focus.take());
                match reply {
                    Ok(_) => log(format_args!("Activate: {id}")),
                    Err(e) => {
                        log(format_args!("Activate failed: {id}: {e}"));
                        if let Some(open) = open.filter(|_| same.is_some() && e.matches(gio::DBusError::UnknownMethod)) {
                            open(watching);
                        }
                    }
                }
            });
        }
        (gdk::BUTTON_SECONDARY, Some(open)) => open(None),
        (gdk::BUTTON_SECONDARY, None) => item_call(host, entry, "ContextMenu", &at),
        (gdk::BUTTON_MIDDLE, _) => item_call(host, entry, "SecondaryActivate", &at),
        _ => {}
    }
}
