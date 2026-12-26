//! O `org.kde.StatusNotifierWatcher`: recebe o registro dos itens e dos hosts.
use crate::{call, log, log_limited, WATCHER, WATCHER_PATH};
use gtk4::gio::{self, prelude::*};
use gtk4::glib::Variant;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use swaydesk_tray_logic::registry::{Item, Registry};

const XML: &str = r#"<node><interface name="org.kde.StatusNotifierWatcher">
<method name="RegisterStatusNotifierItem"><arg name="service" type="s" direction="in"/></method>
<method name="RegisterStatusNotifierHost"><arg name="service" type="s" direction="in"/></method>
<property name="RegisteredStatusNotifierItems" type="as" access="read"/>
<property name="IsStatusNotifierHostRegistered" type="b" access="read"/>
<property name="ProtocolVersion" type="i" access="read"/>
<signal name="StatusNotifierItemRegistered"><arg type="s"/></signal>
<signal name="StatusNotifierItemUnregistered"><arg type="s"/></signal>
<signal name="StatusNotifierHostRegistered"/>
</interface></node>"#;

#[derive(Default)]
pub struct Watcher {
    registry: RefCell<Registry>,
    owned: Cell<bool>,
}

impl Watcher {
    /// `known` devolve os itens que o host já tem, para quando o nome passa para nós com os apps no ar.
    pub fn start(bus: &gio::DBusConnection, known: impl Fn() -> Vec<Item> + 'static) -> Rc<Watcher> {
        let watcher = Rc::new(Watcher::default());
        let info = gio::DBusNodeInfo::for_xml(XML).expect("watcher XML").lookup_interface(WATCHER).expect("interface");
        let (calls, properties) = (watcher.clone(), watcher.clone());
        let registered = bus
            .register_object(WATCHER_PATH, &info)
            .method_call(move |bus, sender, _, _, method, args, invocation| {
                let arg = args.child_value(0).str().unwrap_or_default().to_string();
                match method {
                    "RegisterStatusNotifierItem" => calls.register(&bus, &arg, sender.unwrap_or_default()),
                    _ => emit(&bus, "StatusNotifierHostRegistered", None),
                }
                invocation.return_value(None);
            })
            .property(move |_, _, _, _, name| match name {
                "RegisteredStatusNotifierItems" => properties.registry.borrow().ids().to_variant(),
                "IsStatusNotifierHostRegistered" => true.to_variant(),
                _ => 0i32.to_variant(),
            })
            .build();
        if let Err(e) = registered {
            log(format_args!("watcher: {e}"));
        }
        let gone = watcher.clone();
        bus.signal_subscribe(
            Some("org.freedesktop.DBus"),
            Some("org.freedesktop.DBus"),
            Some("NameOwnerChanged"),
            Some("/org/freedesktop/DBus"),
            None,
            gio::DBusSignalFlags::NONE,
            move |bus, _, _, _, _, args| {
                let Some((name, _, new)) = args.get::<(String, String, String)>() else { return };
                if new.is_empty() {
                    let ids = gone.registry.borrow_mut().owner_gone(&name);
                    for id in ids {
                        if gone.owned.get() {
                            emit(bus, "StatusNotifierItemUnregistered", Some(&(id,).to_variant()));
                        }
                    }
                }
            },
        );
        let (acquired, lost) = (watcher.clone(), watcher.clone());
        // Sem DO_NOT_QUEUE: se outro watcher já existe, o nome passa para nós quando ele sair
        gio::bus_own_name_on_connection(
            bus,
            WATCHER,
            gio::BusNameOwnerFlags::NONE,
            move |_, _| {
                acquired.owned.set(true);
                for item in known() {
                    let owner = item.service.clone();
                    acquired.registry.borrow_mut().add(item, &owner);
                }
                log("watcher: own");
            },
            move |_, _| {
                lost.owned.set(false);
                log("watcher: another one owns the name");
            },
        );
        watcher
    }

    fn register(self: &Rc<Self>, bus: &gio::DBusConnection, arg: &str, sender: &str) {
        let Some(item) = Item::from_registration(arg, sender) else {
            log_limited("refused", format_args!("watcher: registration refused: {arg:?}"));
            return;
        };
        if item.service == sender {
            return self.accept(bus, item, sender);
        }
        // Um nome que não é de ninguém não é um item: não ocupa lugar na bandeja
        let (watcher, sender, arg, signals) = (self.clone(), sender.to_string(), arg.to_string(), bus.clone());
        let target = ("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "NameHasOwner");
        call(bus, target, Some(&(item.service.clone(),).to_variant()), move |reply| {
            if reply.ok().and_then(|r| r.child_value(0).get::<bool>()) == Some(true) {
                watcher.accept(&signals, item, &sender);
            } else {
                log_limited("refused", format_args!("watcher: registration refused: {arg:?}"));
            }
        });
    }

    fn accept(&self, bus: &gio::DBusConnection, item: Item, sender: &str) {
        let id = item.id();
        let old = self.registry.borrow_mut().evict_for(&item, sender);
        if let Some(old) = old {
            emit(bus, "StatusNotifierItemUnregistered", Some(&(old.id(),).to_variant()));
        }
        let known = self.registry.borrow().contains(&item);
        // Recusado (a bandeja cheia): ninguém é avisado dele
        if !known && !self.registry.borrow_mut().add(item, sender) {
            log_limited("full", format_args!("watcher: too many items: {id}"));
            return;
        }
        // Emitido também num registro repetido: quem reiniciou o host espera por ele
        emit(bus, "StatusNotifierItemRegistered", Some(&(id,).to_variant()));
    }
}

fn emit(bus: &gio::DBusConnection, signal: &str, args: Option<&Variant>) {
    if let Err(e) = bus.emit_signal(None::<&str>, WATCHER_PATH, WATCHER, signal, args) {
        log(format_args!("watcher: {signal}: {e}"));
    }
}
