//! O host: os itens no ar, as propriedades de cada um e as vistas que os desenham.
use crate::{call, log, log_limited, menu, view, watcher::Watcher, ITEM, WATCHER, WATCHER_PATH};
use gtk4::gio::{self, prelude::*};
use gtk4::glib::{self, Variant};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};
use swaydesk_tray_logic::item::Props;
use swaydesk_tray_logic::registry::{retry_after, Item, MAX_ITEMS, MAX_PER_OWNER};

const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
/// Entre duas leituras de um item: um que manda sinais sem parar não toma o processo.
const PAUSE: Duration = Duration::from_millis(100);
/// Sinais de um item entre duas leituras além dos quais ele deixa de ser ouvido por um tempo: só receber cada um já
/// toma o processo.
const FLOOD: u32 = 20;
const DEAF: Duration = Duration::from_secs(1);

pub(crate) struct Entry {
    pub item: Item,
    /// `None` até o item responder: um item mudo não aparece.
    pub props: RefCell<Option<Props>>,
    busy: Cell<bool>,
    /// Quantas vezes já se perguntou de novo, sem resposta até agora.
    retries: Cell<u32>,
    dirty: Cell<bool>,
    read_at: Cell<Option<Instant>>,
    signals: Cell<u32>,
    subscriptions: RefCell<Vec<gio::SignalSubscriptionId>>,
    /// A última linha do log sobre ele: um ícone animado não enche o log.
    said: RefCell<String>,
}

pub struct Host {
    pub(crate) bus: gio::DBusConnection,
    pub(crate) entries: RefCell<Vec<Rc<Entry>>>,
    views: RefCell<Vec<view::View>>,
    pub(crate) menu: RefCell<Option<menu::Menu>>,
    /// Superfícies de menu escondidas, para o próximo.
    pub(crate) spare: RefCell<Vec<gtk4::Window>>,
    /// Cresce a cada pedido de menu e a cada fechamento: a resposta de um pedido velho é jogada fora.
    pub(crate) menu_asked: Cell<u64>,
    /// O item cujo menu o aperto de agora na barra fechou: o clique no mesmo ícone só fecha.
    pub(crate) closed_by_press: RefCell<Option<Item>>,
    /// O item cujo menu foi pedido e ainda não chegou.
    pub(crate) pending: RefCell<Option<(Item, Instant)>>,
    /// Do clique ao fechamento do menu: outra janela ou workspace o desfaz.
    pub(crate) focus: RefCell<Option<swaydesk_ui::FocusWatch>>,
    _watcher: RefCell<Option<Rc<Watcher>>>,
}

impl Host {
    pub fn new(bus: gio::DBusConnection) -> Rc<Host> {
        let host = Rc::new(Host {
            bus: bus.clone(),
            entries: Default::default(),
            views: Default::default(),
            menu: Default::default(),
            spare: Default::default(),
            menu_asked: Default::default(),
            closed_by_press: Default::default(),
            pending: Default::default(),
            focus: Default::default(),
            _watcher: Default::default(),
        });
        let weak = Rc::downgrade(&host);
        let watcher = Watcher::start(&bus, move || {
            let Some(host) = weak.upgrade() else { return vec![] };
            let items = host.entries.borrow().iter().map(|e| e.item.clone()).collect();
            items
        });
        *host._watcher.borrow_mut() = Some(watcher);

        let weak = Rc::downgrade(&host);
        bus.signal_subscribe(
            Some("org.freedesktop.DBus"),
            Some("org.freedesktop.DBus"),
            Some("NameOwnerChanged"),
            Some("/org/freedesktop/DBus"),
            None,
            gio::DBusSignalFlags::NONE,
            move |_, _, _, _, _, args| {
                let (Some(host), Some((name, _, new))) = (weak.upgrade(), args.get::<(String, String, String)>()) else {
                    return;
                };
                if name == WATCHER && !new.is_empty() {
                    host.join();
                } else if new.is_empty() {
                    host.remove(|e| e.item.service == name);
                }
            },
        );
        let weak = Rc::downgrade(&host);
        bus.signal_subscribe(
            Some(WATCHER),
            Some(WATCHER),
            None,
            Some(WATCHER_PATH),
            None,
            gio::DBusSignalFlags::NONE,
            move |_, _, _, _, signal, args| {
                let Some(host) = weak.upgrade() else { return };
                let Some((id,)) = args.get::<(String,)>() else { return };
                match signal {
                    "StatusNotifierItemRegistered" => host.add(&id),
                    "StatusNotifierItemUnregistered" => {
                        // "nome" e "nome/StatusNotifierItem" são o mesmo item
                        let gone = Item::from_listed(&id);
                        host.remove(|e| Some(&e.item) == gone.as_ref());
                    }
                    _ => {}
                }
            },
        );
        // Outro tema de ícones: o que veio de um arquivo ou de um pixmap de reserva é escolhido de novo
        if let Some(display) = gtk4::gdk::Display::default() {
            let weak = Rc::downgrade(&host);
            gtk4::IconTheme::for_display(&display).connect_changed(move |_| {
                let weak = weak.clone();
                glib::idle_add_local_once(move || {
                    if let Some(host) = weak.upgrade() {
                        host.redraw();
                    }
                });
            });
        }
        // Se o nome já tem dono quando chegamos; se for nosso, o NameOwnerChanged acima chega também
        host.join();
        host
    }

    /// Uma vista dos ícones, para uma janela. Some sozinha quando não tem o que mostrar.
    pub fn view(self: &Rc<Self>) -> gtk4::Widget {
        let (view, widget) = view::View::new(self);
        self.views.borrow_mut().retain(view::View::alive);
        self.views.borrow_mut().push(view);
        self.redraw();
        widget
    }

    /// Fecha o menu aberto, se houver.
    pub fn close_menu(self: &Rc<Self>, why: &str) {
        self.menu_asked.set(self.menu_asked.get() + 1);
        self.pending.take();
        self.focus.take();
        if let Some(menu) = self.menu.borrow_mut().take() {
            menu.close(Rc::downgrade(self));
            log(format_args!("menu closed: {why}"));
        }
    }

    /// Um aperto na janela da barra: fecha o menu e guarda de quem era.
    pub(crate) fn press_on_bar(self: &Rc<Self>) {
        // Um pedido que já passou do prazo não conta: o clique seguinte pede de novo
        let pending = || self.pending.borrow().as_ref().filter(|(_, at)| at.elapsed() <= menu::LATE).map(|p| p.0.clone());
        let open = self.menu.borrow().as_ref().map(|m| m.item.clone()).or_else(pending);
        *self.closed_by_press.borrow_mut() = open;
        self.close_menu("click on the bar");
    }

    /// Registra o host no watcher e pega os itens que ele já tem.
    fn join(self: &Rc<Self>) {
        let Some(me) = self.bus.unique_name() else { return };
        let target = (WATCHER, WATCHER_PATH, WATCHER, "RegisterStatusNotifierHost");
        call(&self.bus, target, Some(&(me.as_str(),).to_variant()), |_| {});
        let weak = Rc::downgrade(self);
        let target = (WATCHER, WATCHER_PATH, PROPERTIES, "Get");
        let args = (WATCHER, "RegisteredStatusNotifierItems").to_variant();
        call(&self.bus, target, Some(&args), move |reply| {
            let (Some(host), Ok(reply)) = (weak.upgrade(), reply) else { return };
            for id in reply.child_value(0).as_variant().and_then(|v| v.get::<Vec<String>>()).unwrap_or_default() {
                host.add(&id);
            }
        });
    }

    fn add(self: &Rc<Self>, id: &str) {
        let Some(item) = Item::from_listed(id) else { return };
        if let Some(entry) = self.entries.borrow().iter().find(|e| e.item == item) {
            // Registrado de novo (o app reiniciou a bandeja dele): relê, com as tentativas todas outra vez
            entry.retries.set(0);
            self.refresh(entry);
            return;
        }
        // Com um watcher alheio o limite por programa é conferido aqui
        // Com um watcher alheio o limite por programa é mantido aqui: sai o mais antigo dele
        let oldest = {
            let entries = self.entries.borrow();
            let theirs: Vec<&Rc<Entry>> = entries.iter().filter(|e| e.item.service == item.service).collect();
            theirs.first().filter(|_| theirs.len() >= MAX_PER_OWNER).map(|e| e.item.clone())
        };
        if let Some(oldest) = oldest {
            self.remove(|e| e.item == oldest);
        }
        if self.entries.borrow().len() >= MAX_ITEMS {
            return;
        }
        let entry = Rc::new(Entry {
            item: item.clone(),
            props: Default::default(),
            busy: Default::default(),
            retries: Default::default(),
            dirty: Default::default(),
            read_at: Default::default(),
            signals: Default::default(),
            subscriptions: Default::default(),
            said: Default::default(),
        });
        self.listen(&entry);
        self.entries.borrow_mut().push(entry.clone());
        log(format_args!("item added: {}", item.id()));
        self.refresh(&entry);
    }

    /// Muitos itens só emitem NewIcon, NewStatus... sem PropertiesChanged: relê a cada sinal.
    fn listen(self: &Rc<Self>, entry: &Rc<Entry>) {
        for interface in [ITEM, PROPERTIES] {
            let (host, weak) = (Rc::downgrade(self), Rc::downgrade(entry));
            let id = self.bus.signal_subscribe(
                Some(&entry.item.service),
                Some(interface),
                None,
                Some(&entry.item.path),
                None,
                gio::DBusSignalFlags::NONE,
                move |_, _, _, _, _, _| {
                    let (Some(host), Some(entry)) = (host.upgrade(), weak.upgrade()) else { return };
                    entry.signals.set(entry.signals.get() + 1);
                    if entry.signals.get() == FLOOD {
                        host.stop_listening(&entry);
                    } else if entry.signals.get() < FLOOD {
                        host.refresh(&entry);
                    }
                },
            );
            entry.subscriptions.borrow_mut().push(id);
        }
    }

    fn unsubscribe(&self, entry: &Entry) {
        for id in entry.subscriptions.borrow_mut().drain(..) {
            self.bus.signal_unsubscribe(id);
        }
    }

    /// Um item que inunda: fica sem ser ouvido por um tempo, e depois é lido de novo.
    fn stop_listening(self: &Rc<Self>, entry: &Rc<Entry>) {
        self.unsubscribe(entry);
        log(format_args!("item floods signals: {}", entry.item.id()));
        let (host, weak) = (Rc::downgrade(self), Rc::downgrade(entry));
        glib::timeout_add_local_once(DEAF, move || {
            let (Some(host), Some(entry)) = (host.upgrade(), weak.upgrade()) else { return };
            if host.entries.borrow().iter().any(|e| Rc::ptr_eq(e, &entry)) {
                entry.signals.set(0);
                host.listen(&entry);
                host.refresh(&entry);
            }
        });
    }

    fn remove(self: &Rc<Self>, gone: impl Fn(&Entry) -> bool) {
        let removed: Vec<Rc<Entry>> = {
            let mut entries = self.entries.borrow_mut();
            let removed = entries.iter().filter(|e| gone(e)).cloned().collect();
            entries.retain(|e| !gone(e));
            removed
        };
        if removed.is_empty() {
            return;
        }
        for entry in removed {
            self.unsubscribe(&entry);
            log(format_args!("item removed: {}", entry.item.id()));
            if self.menu.borrow().as_ref().is_some_and(|m| m.item == entry.item) {
                self.close_menu("item gone");
            }
        }
        self.redraw();
    }

    /// Um GetAll de cada vez por item, com uma pausa entre eles: uma rajada de sinais vira no máximo mais uma leitura.
    fn refresh(self: &Rc<Self>, entry: &Rc<Entry>) {
        if entry.busy.replace(true) {
            entry.dirty.set(true);
            return;
        }
        let wait = entry.read_at.get().map_or(Duration::ZERO, |at| PAUSE.saturating_sub(at.elapsed()));
        if wait.is_zero() {
            return self.read(entry);
        }
        let (host, weak) = (Rc::downgrade(self), Rc::downgrade(entry));
        glib::timeout_add_local_once(wait, move || {
            if let (Some(host), Some(entry)) = (host.upgrade(), weak.upgrade()) {
                host.read(&entry);
            }
        });
    }

    fn read(self: &Rc<Self>, entry: &Rc<Entry>) {
        entry.read_at.set(Some(Instant::now()));
        // Os sinais que chegaram durante a pausa estão nesta leitura
        entry.dirty.set(false);
        if entry.signals.get() < FLOOD {
            entry.signals.set(0);
        }
        let (host, weak) = (Rc::downgrade(self), Rc::downgrade(entry));
        let target = (entry.item.service.as_str(), entry.item.path.as_str(), PROPERTIES, "GetAll");
        call(&self.bus, target, Some(&(ITEM,).to_variant()), move |reply: Result<Variant, glib::Error>| {
            let (Some(host), Some(entry)) = (host.upgrade(), weak.upgrade()) else { return };
            entry.busy.set(false);
            if !host.entries.borrow().iter().any(|e| Rc::ptr_eq(e, &entry)) {
                return;
            }
            match reply {
                Ok(reply) => {
                    let props = Props::parse(&reply.child_value(0));
                    // Sem a soma do pixmap: um ícone animado não vira uma linha por quadro
                    let line = view::describe(&props);
                    let key = view::kind(&props);
                    if *entry.said.borrow() != key {
                        log(format_args!("item loaded: {} {line}", entry.item.id()));
                        *entry.said.borrow_mut() = key;
                    }
                    *entry.props.borrow_mut() = Some(props);
                    host.draw(Some(&entry));
                }
                Err(e) => {
                    log_limited("mute", format_args!("item does not answer: {}: {e}", entry.item.id()));
                    let wait = retry_after(entry.retries.get()).filter(|_| entry.props.borrow().is_none());
                    if let Some(seconds) = wait {
                        entry.retries.set(entry.retries.get() + 1);
                        let (host, weak) = (Rc::downgrade(&host), Rc::downgrade(&entry));
                        glib::timeout_add_seconds_local_once(seconds, move || {
                            let (Some(host), Some(entry)) = (host.upgrade(), weak.upgrade()) else { return };
                            // Já respondeu por um sinal, ou saiu: nada a fazer
                            let there = host.entries.borrow().iter().any(|e| Rc::ptr_eq(e, &entry));
                            if there && entry.props.borrow().is_none() {
                                host.refresh(&entry);
                            }
                        });
                    }
                }
            }
            if entry.dirty.replace(false) {
                host.refresh(&entry);
            }
        });
    }

    pub(crate) fn redraw(self: &Rc<Self>) {
        self.draw(None);
    }

    /// Só o ícone de `changed` é refeito (os arquivos dos outros não são relidos a cada quadro de um animado).
    fn draw(self: &Rc<Self>, changed: Option<&Rc<Entry>>) {
        let entries = self.entries.borrow().clone();
        for view in self.views.borrow().iter() {
            view.update(self, &entries, changed);
        }
    }
}
