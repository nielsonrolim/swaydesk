//! A página (a janela do app ou o painel da Central): o mapa das telas (arrastar para posicionar, com encaixe nas bordas), os ajustes da tela
//! escolhida e o Aplicar, com a pergunta "Manter ou desfazer" que volta sozinha em 15 s.
use std::cell::{Cell, RefCell};
use std::fs::File;
use std::rc::{Rc, Weak};

use gtk4::prelude::*;
use gtk4::{gdk, gio, glib};
use swaydesk_common::config;
use swaydesk_common::i18n::tr;
use swaydesk_displays_logic::conf;
use swaydesk_displays_logic::config::{commands, safe_name, OutputConfig, Transform, SCALE_MAX, SCALE_MIN};
use swaydesk_displays_logic::geometry::{self, Rect};
use swaydesk_displays_logic::local;
use swaydesk_displays_logic::outputs::{self, Mode, Output};
use swaydesk_displays_logic::pending;
use swaydesk_displays_logic::plan;
use swaydesk_displays_logic::profiles::{self, Profile, Profiles};

use crate::daemon::switches;
use crate::{identify, primary, sway, take_preview_lock, warn};

/// Quanto tempo a prévia espera antes de voltar sozinha
const CONFIRM_SECONDS: u32 = 15;
/// O aviso por cima do mapa: escuro e translúcido, legível no tema claro e no escuro
const CSS: &str = ".displays-info { background-color: rgba(0, 0, 0, 0.75); color: white; border-radius: $r-control; padding: 6px 12px; }";
/// A margem do mapa e a distância de encaixe, em pixels da tela do app
const MAP_MARGIN: f64 = 24.0;
const SNAP_PIXELS: f64 = 12.0;

/// A área de trabalho guardada no Aplicar (lida uma vez: o Desfazer a usa e a esquece)
fn w_home(me: &Weak<Page>) -> Option<(String, String)> {
    me.upgrade().and_then(|w| w.home.borrow_mut().take())
}

fn transform_label(t: Transform) -> String {
    match t {
        Transform::Normal => tr("Normal"),
        Transform::R90 => "90°".into(),
        Transform::R180 => "180°".into(),
        Transform::R270 => "270°".into(),
        Transform::Flipped => tr("Flipped"),
        Transform::Flipped90 => format!("{} 90°", tr("Flipped")),
        Transform::Flipped180 => format!("{} 180°", tr("Flipped")),
        Transform::Flipped270 => format!("{} 270°", tr("Flipped")),
    }
}

/// As resoluções da saída, sem repetir, da maior para a menor
fn resolutions(output: &Output) -> Vec<(i32, i32)> {
    let mut list: Vec<(i32, i32)> = Vec::new();
    for mode in &output.modes {
        if !list.contains(&(mode.width, mode.height)) {
            list.push((mode.width, mode.height));
        }
    }
    list
}

/// As taxas de uma resolução, da maior para a menor
fn rates(output: &Output, size: (i32, i32)) -> Vec<Mode> {
    output.modes.iter().filter(|m| (m.width, m.height) == size).copied().collect()
}

fn hex_rgba(hex: &str, alpha: f32) -> gdk::RGBA {
    let mut color = gdk::RGBA::parse(hex).unwrap_or(gdk::RGBA::new(0.2, 0.5, 0.8, 1.0));
    color.set_alpha(alpha);
    color
}

/// Troca as opções de um DropDown só se mudaram: um modelo novo refaz a lista e a seleção
fn set_choices(dropdown: &gtk4::DropDown, labels: &[String]) {
    let current: Vec<String> = dropdown
        .model()
        .and_downcast::<gtk4::StringList>()
        .map(|list| (0..list.n_items()).filter_map(|i| list.string(i)).map(|s| s.to_string()).collect())
        .unwrap_or_default();
    if current != labels {
        dropdown.set_model(Some(&gtk4::StringList::new(&labels.iter().map(String::as_str).collect::<Vec<_>>())));
    }
}

fn set_selected(dropdown: &gtk4::DropDown, index: usize) {
    if dropdown.selected() != index as u32 {
        dropdown.set_selected(index as u32);
    }
}

/// O mapa em pixels: escala e deslocamento
#[derive(Clone, Copy)]
struct View {
    scale: f64,
    ox: f64,
    oy: f64,
}

impl View {
    fn to_screen(&self, r: &Rect) -> (f64, f64, f64, f64) {
        (self.ox + r.x as f64 * self.scale, self.oy + r.y as f64 * self.scale, r.w as f64 * self.scale, r.h as f64 * self.scale)
    }
}

struct Drag {
    index: usize,
    start: (i32, i32),
    view: View,
}

/// Uma linha da grade com um interruptor e uma explicação ao lado
struct SwitchRow {
    label: gtk4::Label,
    line: gtk4::Box,
    switch: gtk4::Switch,
    note: gtk4::Label,
}

impl SwitchRow {
    fn new(grid: &gtk4::Grid, row: i32, text: &str) -> SwitchRow {
        let label = gtk4::Label::new(Some(text));
        label.set_xalign(0.0);
        let switch = gtk4::Switch::new();
        switch.set_valign(gtk4::Align::Center);
        let note = gtk4::Label::new(None);
        note.set_wrap(true);
        note.set_xalign(0.0);
        note.add_css_class("dim-label");
        switch.update_relation(&[
            gtk4::accessible::Relation::LabelledBy(&[label.upcast_ref()]),
            gtk4::accessible::Relation::DescribedBy(&[note.upcast_ref()]),
        ]);
        let line = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
        line.append(&switch);
        line.append(&note);
        grid.attach(&label, 0, row, 1, 1);
        grid.attach(&line, 1, row, 2, 1);
        SwitchRow { label, line, switch, note }
    }

    fn show(&self, visible: bool, active: bool, sensitive: bool) {
        self.label.set_visible(visible);
        self.line.set_visible(visible);
        if self.switch.is_active() != active {
            self.switch.set_active(active);
        }
        self.switch.set_sensitive(sensitive);
    }
}

pub(crate) struct Page {
    /// O conteúdo inteiro (rola numa tela pequena): o filho da janela do app, ou o painel da Central
    pub(crate) root: gtk4::ScrolledWindow,
    /// A janela do app; nenhuma no painel
    window: Option<gtk4::ApplicationWindow>,
    /// O CSS do aviso, tirado do display quando a página some (a Central continua aberta)
    provider: gtk4::CssProvider,
    me: Weak<Page>,
    area: gtk4::DrawingArea,
    screens: gtk4::DropDown,
    enabled: gtk4::Switch,
    resolution: gtk4::DropDown,
    rate: gtk4::DropDown,
    scale: gtk4::SpinButton,
    scale_info: gtk4::Label,
    rotation: gtk4::DropDown,
    vrr: SwitchRow,
    tearing: SwitchRow,
    /// O monitor principal: vale para as áreas de trabalho por monitor
    primary: SwitchRow,
    /// None esconde a linha
    main: RefCell<Option<primary::Main>>,
    /// O monitor principal escolhido aqui e ainda não gravado (o nome da saída): espera o Aplicar
    choice: RefCell<Option<String>>,
    /// O serviço das áreas mudou o arquivo dele (ligou, desligou, um monitor saiu)
    areas_file: RefCell<Option<gio::FileMonitor>>,
    info: gtk4::Label,
    /// As linhas do 99-local.conf que valem para a tela escolhida (vencem o app)
    local_notice: gtk4::Label,
    apply_button: gtk4::Button,
    reset_button: gtk4::Button,
    outputs: RefCell<Vec<Output>>,
    edits: RefCell<Vec<OutputConfig>>,
    selected: Cell<usize>,
    /// Preenchendo os campos: os sinais deles não são escolhas do usuário
    updating: Cell<bool>,
    drag: RefCell<Option<Drag>>,
    /// As saídas mudaram no meio do arraste: relidas ao soltar
    missed: Cell<bool>,
    view: Cell<Option<View>>,
    /// A trava da prévia, enquanto o "Manter ou desfazer" está aberto
    preview: RefCell<Option<File>>,
    /// A tampa estava fechada na última leitura das saídas? Ela pode mudar com a pergunta aberta, e o serviço não age nesse tempo
    lid_closed: Cell<bool>,
    /// Os [`crate::daemon::catch_up`] que começaram, pelos quais a janela espera ao fechar
    catching_up: RefCell<Vec<std::thread::JoinHandle<()>>>,
    /// Uma mudança na tela interna, ainda por aplicar quando a tampa fechou: volta quando ela abrir
    waiting: RefCell<plan::Waiting>,
    /// O layout de antes do Aplicar, até o Manter ou o fim do desfazer (também no arquivo do pending): a janela
    /// que some com a pergunta aberta desfaz por ele
    pending: RefCell<Option<Vec<(String, OutputConfig)>>>,
    /// A área de trabalho do app e a tela dela antes do Aplicar: o Desfazer a leva de volta
    home: RefCell<Option<(String, String)>>,
    accent: String,
}

impl Page {
    /// Monta a página; com a janela do app, ela vira o filho dela. Quem monta mostra a janela e chama o focus.
    #[allow(deprecated)]
    pub(crate) fn new(window: Option<&gtk4::ApplicationWindow>) -> Rc<Page> {
        let palette = config::palette(&config::load());
        let provider = gtk4::CssProvider::new();
        // O destaque da config nos widgets (o interruptor, o Aplicar), em qualquer tema
        provider.load_from_string(&swaydesk_common::tokens::expand(&format!("{}{CSS}", config::accent_css(&palette))));
        if let Some(display) = gdk::Display::default() {
            gtk4::style_context_add_provider_for_display(&display, &provider, gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION);
        }
        let accent = palette.accent;

        let area = gtk4::DrawingArea::new();
        area.set_vexpand(true);
        area.set_content_height(260);
        let frame = gtk4::Frame::new(None);
        frame.set_child(Some(&area));

        let screens = gtk4::DropDown::from_strings(&[]);
        screens.set_hexpand(true);
        let enabled = gtk4::Switch::new();
        enabled.set_valign(gtk4::Align::Center);
        let enabled_label = gtk4::Label::new(Some(&tr("On")));
        enabled.update_relation(&[gtk4::accessible::Relation::LabelledBy(&[enabled_label.upcast_ref()])]);
        let top = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
        top.append(&screens);
        top.append(&enabled_label);
        top.append(&enabled);

        let resolution = gtk4::DropDown::from_strings(&[]);
        let rate = gtk4::DropDown::from_strings(&[]);
        let scale = gtk4::SpinButton::with_range(SCALE_MIN, SCALE_MAX, 0.05);
        scale.set_digits(2);
        scale.set_increments(0.05, 0.25);
        let scale_info = gtk4::Label::new(None);
        scale_info.add_css_class("dim-label");
        scale_info.set_xalign(0.0);
        let labels: Vec<String> = Transform::ALL.iter().map(|t| transform_label(*t)).collect();
        let rotation = gtk4::DropDown::from_strings(&labels.iter().map(String::as_str).collect::<Vec<_>>());

        let grid = gtk4::Grid::new();
        grid.set_row_spacing(8);
        grid.set_column_spacing(12);
        let rows: [(String, &gtk4::Widget); 4] = [
            (tr("Resolution"), resolution.upcast_ref()),
            (tr("Refresh rate"), rate.upcast_ref()),
            (tr("Scale"), scale.upcast_ref()),
            (tr("Rotation"), rotation.upcast_ref()),
        ];
        for (row, (text, widget)) in rows.iter().enumerate() {
            let label = gtk4::Label::new(Some(text));
            label.set_xalign(0.0);
            grid.attach(&label, 0, row as i32, 1, 1);
            // O rótulo fica na outra coluna: sem a relação, a caixa da escala não tem nome no leitor de tela
            widget.update_relation(&[gtk4::accessible::Relation::LabelledBy(&[label.upcast_ref()])]);
            widget.set_hexpand(true);
            grid.attach(*widget, 1, row as i32, 1, 1);
        }
        grid.attach(&scale_info, 2, 2, 1, 1);
        // Depois da Rotação, e escondidas quando a tela não as oferece
        let vrr = SwitchRow::new(&grid, rows.len() as i32, &tr("Adaptive sync (VRR)"));
        let tearing = SwitchRow::new(&grid, rows.len() as i32 + 1, &tr("Tearing"));
        tearing.note.set_text(&tr("Less lag in full screen games that ask for it; the picture may tear."));

        let primary = SwitchRow::new(&grid, rows.len() as i32 + 2, &tr("Main monitor"));

        // O aviso fica por cima do mapa, embaixo: aparecer e sumir não empurra os controles (um clique já mirado
        // não cai no lugar errado)
        let info = gtk4::Label::new(None);
        info.set_wrap(true);
        info.set_justify(gtk4::Justification::Center);
        info.set_visible(false);
        info.add_css_class("displays-info");
        info.set_halign(gtk4::Align::Center);
        info.set_valign(gtk4::Align::End);
        info.set_margin_bottom(10);
        info.set_margin_start(16);
        info.set_margin_end(16);
        info.set_can_target(false);
        let map = gtk4::Overlay::new();
        map.set_child(Some(&frame));
        map.add_overlay(&info);

        let identify_button = gtk4::Button::with_label(&tr("Identify"));
        identify_button.set_tooltip_text(Some(&tr("Show the name of each screen on it")));
        let reset_button = gtk4::Button::with_label(&tr("Undo changes"));
        let apply_button = gtk4::Button::with_label(&tr("Apply"));
        apply_button.add_css_class("suggested-action");
        let actions = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        actions.append(&identify_button);
        let spacer = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        spacer.set_hexpand(true);
        actions.append(&spacer);
        actions.append(&reset_button);
        actions.append(&apply_button);

        let content = gtk4::Box::new(gtk4::Orientation::Vertical, 14);
        for side in [gtk4::PositionType::Top, gtk4::PositionType::Bottom, gtk4::PositionType::Left, gtk4::PositionType::Right] {
            match side {
                gtk4::PositionType::Top => content.set_margin_top(16),
                gtk4::PositionType::Bottom => content.set_margin_bottom(16),
                gtk4::PositionType::Left => content.set_margin_start(16),
                _ => content.set_margin_end(16),
            }
        }
        let hint = gtk4::Label::new(Some(&tr("Drag the screens to arrange them. Each set of monitors remembers its own layout.")));
        hint.set_wrap(true);
        hint.set_xalign(0.0);
        hint.add_css_class("dim-label");
        content.append(&hint);
        let local_notice = gtk4::Label::new(None);
        local_notice.set_wrap(true);
        local_notice.set_xalign(0.0);
        local_notice.add_css_class("dim-label");
        local_notice.set_visible(false);
        content.append(&local_notice);
        content.append(&map);
        content.append(&top);
        content.append(&grid);
        content.append(&actions);
        // Numa tela pequena (ou com escala alta) a janela não cabe: o conteúdo rola, sem cortar os botões
        let scroller = gtk4::ScrolledWindow::new();
        scroller.set_hscrollbar_policy(gtk4::PolicyType::Never);
        scroller.set_propagate_natural_height(true);
        scroller.set_child(Some(&content));
        if let Some(window) = window {
            window.set_child(Some(&scroller));
        }

        let me = Rc::new_cyclic(|me| Page {
            root: scroller,
            window: window.cloned(),
            provider,
            me: me.clone(),
            area,
            screens,
            enabled,
            resolution,
            rate,
            scale,
            scale_info,
            rotation,
            vrr,
            tearing,
            primary,
            main: RefCell::new(None),
            choice: RefCell::default(),
            areas_file: RefCell::new(None),
            info,
            local_notice,
            apply_button,
            reset_button: reset_button.clone(),
            outputs: RefCell::new(Vec::new()),
            edits: RefCell::new(Vec::new()),
            selected: Cell::new(0),
            updating: Cell::new(false),
            drag: RefCell::new(None),
            missed: Cell::new(false),
            view: Cell::new(None),
            preview: RefCell::new(None),
            lid_closed: Cell::new(false),
            catching_up: RefCell::default(),
            waiting: RefCell::new(None),
            pending: RefCell::new(None),
            home: RefCell::new(None),
            accent,
        });
        me.connect(&identify_button);
        // A vez só se há o que desfazer: a janela não abre enquanto espera por ela
        if pending::path().is_some_and(|file| file.exists()) {
            let _turn = crate::daemon::take_turn();
            crate::daemon::restore_pending("app start");
        }
        // Fechar a janela (Super+Q, o sinal do main.rs) com a pergunta aberta: desfaz antes de o app sair. No
        // close-request, não no destroy: a janela fica viva enquanto esta struct a segura, e o destroy só viria
        // depois do fim do app. A janela é a de cima da página, a do app ou a da Central (que não tem a própria
        // janela aqui): ela só existe quando a página entra nela, no realize, e o tratador entra uma vez só
        let weak = me.me.clone();
        let hooked = Cell::new(false);
        me.root.connect_realize(move |root| {
            let Some(top) = root.root().and_downcast::<gtk4::Window>() else { return };
            if hooked.replace(true) {
                return;
            }
            let weak = weak.clone();
            top.connect_close_request(move |_| {
                if let Some(w) = weak.upgrade() {
                    w.undo_now();
                    // O app sai logo depois, e levaria com ele a tampa ainda por valer
                    for thread in w.catching_up.take() {
                        let _ = thread.join();
                    }
                }
                glib::Propagation::Proceed
            });
        });
        me.reload();
        me.watch();
        let provider = me.provider.clone();
        me.root.connect_destroy(move |_| {
            if let Some(display) = gdk::Display::default() {
                gtk4::style_context_remove_provider_for_display(&display, &provider);
            }
        });
        me
    }

    /// O foco começa na lista das telas: o Tab segue para os ajustes da escolhida
    pub(crate) fn focus(&self) {
        self.screens.grab_focus();
    }

    /// O painel apareceu: as telas de agora, se não há prévia nem arrasto (as mudanças por aplicar ficam, se o
    /// conjunto de monitores é o mesmo)
    pub(crate) fn on_shown(&self) {
        if self.preview.borrow().is_none() && self.drag.borrow().is_none() {
            self.on_outputs_changed();
        }
    }

    /// Abrir de novo (a janela já estava aberta): traz a janela e escolhe a tela com o foco, se não houver
    /// mudança por aplicar nem uma prévia na tela
    pub(crate) fn reopen(&self) {
        if self.preview.borrow().is_none() && self.drag.borrow().is_none() && !self.dirty() {
            if let Some(list) = self.read_outputs() {
                let focused = list.iter().position(|o| o.focused);
                if list.iter().map(|o| &o.name).eq(self.outputs.borrow().iter().map(|o| &o.name)) {
                    if let Some(index) = focused {
                        self.select(index);
                    }
                }
            }
        }
        if let Some(window) = &self.window {
            window.present();
        }
    }

    fn with<A>(&self, f: impl Fn(&Rc<Page>, A) + 'static) -> impl Fn(A) + 'static {
        let me = self.me.clone();
        move |a| {
            if let Some(w) = me.upgrade() {
                f(&w, a)
            }
        }
    }

    fn connect(self: &Rc<Self>, identify_button: &gtk4::Button) {
        let me = self.me.clone();
        self.area.set_draw_func(move |area, cr, w, h| {
            if let Some(win) = me.upgrade() {
                win.draw(area, cr, w as f64, h as f64);
            }
        });
        let drag = gtk4::GestureDrag::new();
        let me = self.me.clone();
        drag.connect_drag_begin(move |_, x, y| {
            if let Some(w) = me.upgrade() {
                w.drag_begin(x, y);
            }
        });
        let me = self.me.clone();
        drag.connect_drag_update(move |_, dx, dy| {
            if let Some(w) = me.upgrade() {
                w.drag_update(dx, dy);
            }
        });
        let me = self.me.clone();
        drag.connect_drag_end(move |_, _, _| {
            if let Some(w) = me.upgrade() {
                w.drag_end();
            }
        });
        self.area.add_controller(drag);

        // Os sinais dos campos: só as escolhas do usuário, não o preenchimento. A resposta vem depois do
        // sinal (idle): trocar o modelo de um GtkDropDown dentro do notify::selected dele mesmo, com o
        // popover aberto, prende o GTK num laço (visto na VM ao escolher a resolução)
        fn later(me: &Weak<Page>, f: impl Fn(&Rc<Page>) + 'static) -> impl Fn() + 'static {
            let me = me.clone();
            let f = Rc::new(f);
            move || {
                let Some(w) = me.upgrade() else { return };
                if w.updating.get() {
                    return;
                }
                let (me, f) = (me.clone(), f.clone());
                glib::idle_add_local_once(move || {
                    if let Some(w) = me.upgrade() {
                        f(&w);
                    }
                });
            }
        }
        // O valor é lido de novo na hora (no idle): se a lista mudou nesse meio tempo, vale a escolha atual
        let f = later(&self.me, |w| w.select(w.screens.selected() as usize));
        self.screens.connect_selected_notify(move |_| f());
        let f = later(&self.me, |w| w.set_enabled(w.enabled.is_active()));
        self.enabled.connect_active_notify(move |_| f());
        let f = later(&self.me, |w| w.set_resolution(w.resolution.selected() as usize));
        self.resolution.connect_selected_notify(move |_| f());
        let f = later(&self.me, |w| w.set_rate(w.rate.selected() as usize));
        self.rate.connect_selected_notify(move |_| f());
        let f = later(&self.me, |w| w.set_scale(w.scale.value()));
        self.scale.connect_value_changed(move |_| f());
        let f = later(&self.me, |w| {
            w.set_transform(Transform::ALL.get(w.rotation.selected() as usize).copied().unwrap_or_default())
        });
        self.rotation.connect_selected_notify(move |_| f());
        let f = later(&self.me, |w| w.set_vrr(w.vrr.switch.is_active()));
        self.vrr.switch.connect_active_notify(move |_| f());
        let f = later(&self.me, |w| w.set_tearing(w.tearing.switch.is_active()));
        self.tearing.switch.connect_active_notify(move |_| f());
        let f = later(&self.me, |w| w.set_main(w.primary.switch.is_active()));
        self.primary.switch.connect_active_notify(move |_| f());
        let f = self.with(|w, ()| w.reset());
        self.reset_button.connect_clicked(move |_| f(()));
        let f = self.with(|w, ()| w.apply());
        self.apply_button.connect_clicked(move |_| f(()));
        let f = self.with(|w, ()| identify::show(&w.outputs.borrow()));
        identify_button.connect_clicked(move |_| f(()));
        // Ctrl+Enter aplica, de qualquer campo
        let keys = gtk4::EventControllerKey::new();
        keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let f = self.with(|w, ()| {
            if w.apply_button.is_sensitive() {
                w.apply();
            }
        });
        keys.connect_key_pressed(move |_, key, _, state| {
            if state.contains(gdk::ModifierType::CONTROL_MASK) && matches!(key, gdk::Key::Return | gdk::Key::KP_Enter) {
                f(());
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        match &self.window {
            Some(window) => window.add_controller(keys),
            None => self.root.add_controller(keys),
        }
    }

    // --- Estado ---

    /// As saídas de agora, na ordem em que o app já as tinha se são as mesmas (`outputs::in_the_order_of`)
    fn read_outputs(&self) -> Option<Vec<Output>> {
        let list = sway::get_outputs()?;
        let before = self.outputs.borrow();
        let set = |list: &[Output]| profiles::set_of(&outputs::keys(list));
        Some(if set(&before) == set(&list) { outputs::in_the_order_of(&before, list) } else { list })
    }

    /// Relê as saídas do Sway e descarta as mudanças; false se o Sway não respondeu
    fn reload(&self) -> bool {
        self.lid_closed.set(crate::daemon::lid_closed());
        let Some(list) = self.read_outputs() else {
            self.show_info(&tr("Could not read the screens from Sway. This app works only in a Sway session."));
            self.apply_button.set_sensitive(false);
            return false;
        };
        let name = self.outputs.borrow().get(self.selected.get()).map(|o| o.name.clone());
        *self.edits.borrow_mut() = list.iter().map(Output::config).collect();
        self.waiting.borrow_mut().take();
        // A mesma tela de antes; na primeira leitura, a que tem o foco (onde a pessoa está)
        let selected = name
            .and_then(|n| list.iter().position(|o| o.name == n))
            .or_else(|| list.iter().position(|o| o.focused))
            .unwrap_or(0);
        *self.main.borrow_mut() = primary::current(&list);
        *self.outputs.borrow_mut() = list;
        self.check_choice();
        self.selected.set(selected);
        self.fill_screens();
        self.refresh();
        true
    }

    /// Alguma mudança ainda não aplicada?
    fn dirty(&self) -> bool {
        self.choice.borrow().is_some() || self.layout_dirty()
    }

    fn layout_dirty(&self) -> bool {
        let outputs = self.outputs.borrow();
        self.edits.borrow().iter().zip(outputs.iter()).any(|(edit, output)| !edit.matches(&output.config()))
    }

    fn fill_screens(&self) {
        self.updating.set(true);
        let names: Vec<String> = self
            .outputs
            .borrow()
            .iter()
            .map(|o| {
                let description = o.description();
                if description.is_empty() {
                    o.name.clone()
                } else {
                    format!("{} — {description}", o.name)
                }
            })
            .collect();
        let model = gtk4::StringList::new(&names.iter().map(String::as_str).collect::<Vec<_>>());
        self.screens.set_model(Some(&model));
        self.screens.set_selected(self.selected.get() as u32);
        self.updating.set(false);
    }

    fn select(&self, index: usize) {
        if index < self.outputs.borrow().len() {
            self.selected.set(index);
            self.refresh();
        }
    }

    /// Os campos, o mapa e os botões a partir do estado
    fn refresh(&self) {
        self.updating.set(true);
        let outputs = self.outputs.borrow();
        let edits = self.edits.borrow();
        let index = self.selected.get();
        if let (Some(output), Some(edit)) = (outputs.get(index), edits.get(index)) {
            set_selected(&self.screens, index);
            if self.enabled.is_active() != edit.enabled {
                self.enabled.set_active(edit.enabled);
            }
            let sizes = resolutions(output);
            let labels: Vec<String> = sizes.iter().map(|(w, h)| format!("{w} × {h}")).collect();
            set_choices(&self.resolution, &labels);
            let size = edit.mode.map(|m| (m.width, m.height));
            if let Some(i) = size.and_then(|s| sizes.iter().position(|x| *x == s)) {
                set_selected(&self.resolution, i);
            }
            let rate_modes = size.map(|s| rates(output, s)).unwrap_or_default();
            let labels: Vec<String> = rate_modes.iter().map(Mode::refresh_label).collect();
            set_choices(&self.rate, &labels);
            if let Some(i) = edit.mode.and_then(|m| rate_modes.iter().position(|x| (x.refresh - m.refresh).abs() <= 500)) {
                set_selected(&self.rate, i);
            }
            if (self.scale.value() - edit.scale).abs() > 1e-9 {
                self.scale.set_value(edit.scale);
            }
            let (w, h) = edit.logical_size();
            self.scale_info.set_text(&if w > 0 { fill_one(&tr("Effective size: %s"), &format!("{w} × {h}")) } else { String::new() });
            set_selected(&self.rotation, Transform::ALL.iter().position(|t| *t == edit.transform).unwrap_or(0));
            // A tela apagou (a tampa) com o foco num campo dela: ele vai para o Ligada antes de o campo desligar. Senão o foco se perde, e o GTK
            // deixa o cursor de texto piscando num campo desligado (e avisa)
            let fields: [&gtk4::Widget; 4] = [self.resolution.upcast_ref(), self.rate.upcast_ref(), self.scale.upcast_ref(), self.rotation.upcast_ref()];
            if !edit.enabled && fields.iter().any(|w| w.state_flags().contains(gtk4::StateFlags::FOCUS_WITHIN)) {
                self.enabled.grab_focus();
            }
            let has_modes = !output.modes.is_empty();
            self.resolution.set_sensitive(edit.enabled && has_modes);
            self.rate.set_sensitive(edit.enabled && has_modes);
            self.scale.set_sensitive(edit.enabled);
            self.rotation.set_sensitive(edit.enabled);
            self.vrr.show(output.offers_vrr(), edit.adaptive_sync, edit.enabled);
            let mut note = tr("Smoother in full screen games and video.");
            if output.vrr_supported.is_none() {
                note = format!("{note} {}", tr("Sway cannot tell whether this monitor supports it."));
            }
            self.vrr.note.set_text(&note);
            self.tearing.show(edit.tearing.is_some(), edit.tearing == Some(true), edit.enabled);
            // Sempre há um: desligar o dele não diria qual é o outro
            let main = self.main.borrow();
            let is_main = self.is_main(&output.name);
            let in_use = main.as_ref().is_some_and(|m| m.now == output.name);
            self.primary.show(main.is_some(), is_main, output.active && !is_main);
            self.primary.note.set_text(&if is_main && in_use {
                tr("Your own rules for workspaces 1 to 9 open here.")
            } else if is_main {
                tr("From the next login, your own rules for workspaces 1 to 9 open here.")
            } else {
                tr("Turn on to choose this one, from the next login.")
            });
            self.show_local(output);
        }
        drop(edits);
        drop(outputs);
        let dirty = self.dirty();
        // Durante a prévia a pergunta é modal: os botões não mudam, e o foco volta a eles depois
        self.apply_button.set_sensitive(dirty);
        self.reset_button.set_sensitive(dirty);
        self.updating.set(false);
        self.area.queue_draw();
    }

    /// O aviso das linhas do 99-local.conf que valem para a tela: o serviço as aplica de novo depois do perfil,
    /// no login e no reload, então vencem o que se escolhe aqui. Lido a cada vez: o arquivo é do usuário
    fn show_local(&self, output: &Output) {
        let text = std::fs::read_to_string(local::path()).unwrap_or_default();
        let lines = local::lines_for(&local::layout_lines(&text), &[(output.name.clone(), output.identity())]);
        let numbers: Vec<String> = lines.iter().map(usize::to_string).collect();
        self.local_notice.set_text(&if numbers.is_empty() {
            String::new()
        } else {
            fill_one(&tr("Set in your 99-local.conf, which wins over this app for this screen. Lines: %s"), &numbers.join(", "))
        });
        self.local_notice.set_visible(!numbers.is_empty());
    }

    fn show_info(&self, text: &str) {
        self.info.set_text(text);
        self.info.set_visible(!text.is_empty());
    }

    /// Os retângulos lógicos das telas ligadas: (índice, retângulo)
    fn rects(&self) -> Vec<(usize, Rect)> {
        self.edits
            .borrow()
            .iter()
            .enumerate()
            .filter(|(_, e)| e.enabled)
            .map(|(i, e)| {
                let (w, h) = e.logical_size();
                (i, Rect { x: e.x, y: e.y, w: w.max(1), h: h.max(1) })
            })
            .collect()
    }

    /// Muda a tela escolhida e acerta as vizinhas: quem estava encostada à direita ou embaixo acompanha a
    /// mudança de tamanho; depois, nada sobreposto e o canto em 0,0
    fn change(&self, f: impl FnOnce(&mut OutputConfig)) {
        let index = self.selected.get();
        let before = self.rects().into_iter().find(|(i, _)| *i == index).map(|(_, r)| r);
        {
            let mut edits = self.edits.borrow_mut();
            let Some(edit) = edits.get_mut(index) else { return };
            f(edit);
        }
        let after = self.rects().into_iter().find(|(i, _)| *i == index).map(|(_, r)| r);
        if let (Some(before), Some(after)) = (before, after) {
            let (dw, dh) = (after.w - before.w, after.h - before.h);
            let mut edits = self.edits.borrow_mut();
            for (i, edit) in edits.iter_mut().enumerate() {
                if i == index || !edit.enabled {
                    continue;
                }
                if edit.x >= before.right() {
                    edit.x += dw;
                }
                if edit.y >= before.bottom() {
                    edit.y += dh;
                }
            }
        }
        self.settle(index);
        self.refresh();
    }

    /// Tira a tela `index` de cima das outras e põe o canto em 0,0
    fn settle(&self, index: usize) {
        let rects = self.rects();
        if let Some((_, moving)) = rects.iter().find(|(i, _)| *i == index) {
            let others: Vec<Rect> = rects.iter().filter(|(i, _)| *i != index).map(|(_, r)| *r).collect();
            let placed = geometry::unoverlap(*moving, &others);
            let mut edits = self.edits.borrow_mut();
            edits[index].x = placed.x;
            edits[index].y = placed.y;
        }
        let rects = self.rects();
        let mut plain: Vec<Rect> = rects.iter().map(|(_, r)| *r).collect();
        geometry::normalize(&mut plain);
        let mut edits = self.edits.borrow_mut();
        for ((i, _), r) in rects.iter().zip(plain) {
            edits[*i].x = r.x;
            edits[*i].y = r.y;
        }
    }

    fn set_enabled(&self, on: bool) {
        let index = self.selected.get();
        if !on && self.rects().iter().all(|(i, _)| *i == index) {
            self.show_info(&tr("At least one screen must stay on."));
            self.refresh();
            return;
        }
        self.show_info("");
        let others: Vec<Rect> = self.rects().into_iter().filter(|(i, _)| *i != index).map(|(_, r)| r).collect();
        let preferred = self.outputs.borrow().get(index).and_then(|o| o.modes.first().copied());
        self.change(|edit| {
            edit.enabled = on;
            if on {
                if edit.mode.is_none() {
                    edit.mode = preferred;
                }
                let place = geometry::place_new(edit.logical_size(), &others);
                edit.x = place.x;
                edit.y = place.y;
            }
        });
    }

    fn set_resolution(&self, choice: usize) {
        let mode = {
            let outputs = self.outputs.borrow();
            let Some(output) = outputs.get(self.selected.get()) else { return };
            let Some(size) = resolutions(output).get(choice).copied() else { return };
            // A maior taxa da resolução nova
            rates(output, size).first().copied()
        };
        if let Some(mode) = mode {
            self.change(|edit| edit.mode = Some(mode));
        }
    }

    fn set_rate(&self, choice: usize) {
        let mode = {
            let outputs = self.outputs.borrow();
            let Some(output) = outputs.get(self.selected.get()) else { return };
            let Some(current) = self.edits.borrow().get(self.selected.get()).and_then(|e| e.mode) else { return };
            rates(output, (current.width, current.height)).get(choice).copied()
        };
        if let Some(mode) = mode {
            self.change(|edit| edit.mode = Some(mode));
        }
    }

    fn set_scale(&self, value: f64) {
        // Em milésimos: o passo de 0,05 do campo soma erros de ponto flutuante (1.2500000000000002)
        let value = (value.clamp(SCALE_MIN, SCALE_MAX) * 1000.0).round() / 1000.0;
        self.change(|edit| edit.scale = value);
    }

    fn set_transform(&self, transform: Transform) {
        self.change(|edit| edit.transform = transform);
    }

    fn set_vrr(&self, on: bool) {
        self.change(|edit| edit.adaptive_sync = on);
    }

    fn set_tearing(&self, on: bool) {
        self.change(|edit| edit.tearing = edit.tearing.map(|_| on));
    }

    fn set_main(&self, on: bool) {
        let name = self.outputs.borrow().get(self.selected.get()).map(|o| o.name.clone());
        let Some(name) = name.filter(|n| on && !self.is_main(n)) else { return };
        // De volta ao que já está gravado: não há o que aplicar
        let saved = self.main.borrow().as_ref().is_some_and(|main| main.chosen == name);
        *self.choice.borrow_mut() = Some(name).filter(|_| !saved);
        self.show_info("");
        self.refresh();
    }

    /// O principal que a página mostra: o escolhido aqui, ou o gravado.
    fn is_main(&self, name: &str) -> bool {
        match self.choice.borrow().as_ref() {
            Some(choice) => choice == name,
            None => self.main.borrow().as_ref().is_some_and(|main| main.chosen == name),
        }
    }

    /// Esquece a escolha se o monitor dela saiu, se já é a gravada ou se não há mais o que escolher.
    fn check_choice(&self) {
        let main = self.main.borrow();
        let on = |name: &String| self.outputs.borrow().iter().any(|o| o.active && o.name == *name);
        self.choice.borrow_mut().take_if(|name| !on(name) || main.as_ref().is_none_or(|main| main.chosen == *name));
    }

    /// Grava o principal escolhido. O aviso do que muda, ou o erro; None se não havia escolha ou nada muda no login.
    fn save_main(&self) -> Option<String> {
        let name = self.choice.borrow_mut().take()?;
        match primary::choose(&self.outputs.borrow(), &name) {
            Ok(()) if self.main.borrow().as_ref().is_some_and(|main| main.now == name) => None,
            Ok(()) => Some(tr("The main monitor changes at your next login.")),
            Err(err) => Some(format!("{}: {err}", tr("Could not save the main monitor"))),
        }
    }

    fn reread_main(&self) {
        *self.main.borrow_mut() = primary::current(&self.outputs.borrow());
        self.check_choice();
        self.refresh();
    }

    fn reset(&self) {
        self.waiting.borrow_mut().take();
        self.show_info("");
        let current: Vec<OutputConfig> = self.outputs.borrow().iter().map(Output::config).collect();
        *self.edits.borrow_mut() = current;
        self.choice.borrow_mut().take();
        self.refresh();
    }

    // --- O mapa ---

    fn compute_view(&self, width: f64, height: f64) -> Option<View> {
        let rects = self.rects();
        let min_x = rects.iter().map(|(_, r)| r.x).min()? as f64;
        let min_y = rects.iter().map(|(_, r)| r.y).min()? as f64;
        let max_x = rects.iter().map(|(_, r)| r.right()).max()? as f64;
        let max_y = rects.iter().map(|(_, r)| r.bottom()).max()? as f64;
        let (bw, bh) = ((max_x - min_x).max(1.0), (max_y - min_y).max(1.0));
        let scale = ((width - 2.0 * MAP_MARGIN) / bw).min((height - 2.0 * MAP_MARGIN) / bh).max(0.01);
        Some(View { scale, ox: (width - bw * scale) / 2.0 - min_x * scale, oy: (height - bh * scale) / 2.0 - min_y * scale })
    }

    fn draw(&self, area: &gtk4::DrawingArea, cr: &gtk4::cairo::Context, width: f64, height: f64) {
        // Durante o arrasto, o mapa não muda de escala sob o mouse
        let view = match self.drag.borrow().as_ref() {
            Some(drag) => Some(drag.view),
            None => self.compute_view(width, height),
        };
        self.view.set(view);
        let Some(view) = view else { return };
        let fg = area.color();
        let outputs = self.outputs.borrow();
        for (i, rect) in self.rects() {
            let (x, y, w, h) = view.to_screen(&rect);
            let selected = i == self.selected.get();
            let fill = if selected { hex_rgba(&self.accent, 0.85) } else { gdk::RGBA::new(fg.red(), fg.green(), fg.blue(), 0.12) };
            cr.set_source_rgba(fill.red() as f64, fill.green() as f64, fill.blue() as f64, fill.alpha() as f64);
            cr.rectangle(x + 1.0, y + 1.0, w - 2.0, h - 2.0);
            let _ = cr.fill_preserve();
            cr.set_source_rgba(fg.red() as f64, fg.green() as f64, fg.blue() as f64, 0.5);
            cr.set_line_width(1.0);
            let _ = cr.stroke();
            let Some(output) = outputs.get(i) else { continue };
            let star = if self.is_main(&output.name) { "★ " } else { "" };
            let text = format!("<b>{star}{}</b>\n{}", glib::markup_escape_text(&output.name), glib::markup_escape_text(&output.description()));
            let layout = area.create_pango_layout(None);
            layout.set_markup(&text);
            layout.set_alignment(gtk4::pango::Alignment::Center);
            layout.set_width(((w - 8.0).max(1.0) * gtk4::pango::SCALE as f64) as i32);
            layout.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            let (_, lh) = layout.pixel_size();
            cr.set_source_rgba(fg.red() as f64, fg.green() as f64, fg.blue() as f64, 1.0);
            cr.move_to(x + 4.0, y + (h - lh as f64) / 2.0);
            pangocairo::functions::show_layout(cr, &layout);
        }
    }

    fn hit(&self, x: f64, y: f64) -> Option<usize> {
        let view = self.view.get()?;
        self.rects().into_iter().rev().find_map(|(i, r)| {
            let (rx, ry, rw, rh) = view.to_screen(&r);
            (x >= rx && x <= rx + rw && y >= ry && y <= ry + rh).then_some(i)
        })
    }

    fn drag_begin(&self, x: f64, y: f64) {
        if self.preview.borrow().is_some() {
            return;
        }
        let Some(index) = self.hit(x, y) else { return };
        let Some(view) = self.view.get() else { return };
        self.selected.set(index);
        let start = self.edits.borrow().get(index).map(|e| (e.x, e.y)).unwrap_or_default();
        *self.drag.borrow_mut() = Some(Drag { index, start, view });
        self.refresh();
    }

    fn drag_update(&self, dx: f64, dy: f64) {
        let (index, start, view) = match self.drag.borrow().as_ref() {
            Some(d) => (d.index, d.start, d.view),
            None => return,
        };
        let rects = self.rects();
        let Some((_, rect)) = rects.iter().find(|(i, _)| *i == index) else { return };
        let moved = Rect { x: start.0 + (dx / view.scale).round() as i32, y: start.1 + (dy / view.scale).round() as i32, ..*rect };
        let others: Vec<Rect> = rects.iter().filter(|(i, _)| *i != index).map(|(_, r)| *r).collect();
        let snapped = geometry::snap(moved, &others, (SNAP_PIXELS / view.scale).round() as i32);
        {
            let mut edits = self.edits.borrow_mut();
            edits[index].x = snapped.x;
            edits[index].y = snapped.y;
        }
        self.area.queue_draw();
    }

    fn drag_end(&self) {
        let Some(drag) = self.drag.borrow_mut().take() else { return };
        self.settle(drag.index);
        self.refresh();
        if self.missed.take() {
            self.on_outputs_changed();
        }
    }

    // --- Aplicar, manter ou desfazer ---

    fn named(&self, configs: &[OutputConfig]) -> Vec<(String, OutputConfig)> {
        self.outputs.borrow().iter().map(|o| o.name.clone()).zip(configs.iter().copied()).collect()
    }

    fn apply(self: &Rc<Self>) {
        // Com uma tela ainda segurada (o Ctrl+Enter), as mudanças não estão prontas
        if self.preview.borrow().is_some() || self.drag.borrow().is_some() {
            return;
        }
        // Só o monitor principal: nada muda na tela agora, então não há o que perguntar
        if !self.layout_dirty() {
            let message = self.save_main();
            self.reread_main();
            self.show_info(&message.unwrap_or_default());
            return;
        }
        // A tampa que fechou com o monitor desligado aqui, ainda sem Aplicar, deixou o arranjo sem nenhuma tela
        if !self.edits.borrow().iter().any(|edit| edit.enabled) {
            self.show_info(&tr("At least one screen must stay on."));
            return;
        }
        // O serviço confere a trava pegando e soltando: se for neste instante, uma segunda tentativa basta
        let lock = take_preview_lock().or_else(|| {
            std::thread::sleep(std::time::Duration::from_millis(50));
            take_preview_lock()
        });
        let Some(lock) = lock else {
            self.show_info(&tr("Another Displays window is waiting for a confirmation."));
            return;
        };
        *self.preview.borrow_mut() = Some(lock);
        // Trocar o modo pode levar alguns segundos, e a janela fica parada até a pergunta aparecer
        self.show_info(&tr("Applying…"));
        let previous: Vec<OutputConfig> = self.outputs.borrow().iter().map(Output::config).collect();
        let previous = self.named(&previous);
        self.set_pending(Some(previous.clone()));
        let wanted = self.named(&self.edits.borrow());
        self.refresh();
        let me = self.me.clone();
        glib::MainContext::default().spawn_local(async move {
            let text = commands(&wanted);
            let states = switches(&wanted);
            let asked = wanted.clone();
            let undo_file = pending::path().filter(|file| file.exists());
            let result = gio::spawn_blocking(move || {
                let _turn = crate::daemon::take_turn();
                // A janela fechou enquanto isto esperava a vez, e o undo_now já desfez: aplicar agora ficaria sem volta
                if undo_file.is_some_and(|file| !file.exists()) {
                    return (None, Err("the window closed".to_string()));
                }
                let home = sway::focused_workspace();
                let result = sway::run_checked(&text, &states).map(|()| turn_vrr_back_off(&asked));
                (home, result)
            })
            .await
            .map(|(home, result)| {
                if let Some(w) = me.upgrade() {
                    *w.home.borrow_mut() = home;
                }
                result
            })
            .unwrap_or_else(|_| Err("?".into()));
            let Some(w) = me.upgrade() else { return };
            match result {
                Ok(refused) if refused.is_empty() => w.confirm(previous, None),
                Ok(refused) => w.vrr_was_refused(previous, wanted, &refused),
                Err(err) => {
                    warn(&format!("could not apply: {err}"));
                    w.restore(previous, Some(format!("{}: {err}", tr("Sway did not accept the change"))));
                }
            }
        });
    }

    /// O layout de antes, na memória e no arquivo (None: apaga os dois)
    fn set_pending(&self, previous: Option<Vec<(String, OutputConfig)>>) {
        if let Some(file) = pending::path() {
            match &previous {
                Some(previous) => {
                    if let Err(err) = std::fs::write(&file, pending::to_json(previous)) {
                        warn(&format!("could not write {}: {err}", file.display()));
                    }
                }
                None => {
                    let _ = std::fs::remove_file(&file);
                }
            }
        }
        *self.pending.borrow_mut() = previous;
    }

    /// A janela vai sumir com uma prévia sem resposta: desfaz agora, sem esperar o laço do GTK (o app sai logo
    /// depois), e solta a trava
    fn undo_now(&self) {
        let Some(previous) = self.pending.borrow_mut().take() else { return };
        warn("the window closed before Keep: undoing");
        let turn = crate::daemon::take_turn();
        crate::daemon::undo(&previous, "close");
        if let Some(file) = pending::path() {
            let _ = std::fs::remove_file(file);
        }
        // Só depois do arquivo: um Aplicar à espera da vez olha se ele ainda existe
        drop(turn);
        self.preview.borrow_mut().take();
        if crate::daemon::lid_closed() != self.lid_closed.get() {
            crate::daemon::catch_up();
        }
    }

    /// Volta ao que era e solta a trava
    fn restore(self: &Rc<Self>, previous: Vec<(String, OutputConfig)>, message: Option<String>) {
        let me = self.me.clone();
        let before = previous.clone();
        glib::MainContext::default().spawn_local(async move {
            let home = w_home(&me);
            // Se nem a volta pegou, a rede de segurança do serviço: o serviço ignora os eventos durante a
            // prévia, e nenhum outro evento viria para acioná-la
            let result = gio::spawn_blocking(move || {
                let _turn = crate::daemon::take_turn();
                let result = crate::daemon::switch_back(&previous);
                match (&result, home) {
                    (Err(_), _) => {
                        crate::daemon::rescue_screens("undo");
                    }
                    (Ok(()), Some((name, output))) => sway::return_workspace(&name, &output),
                    _ => {}
                }
                result
            })
            .await.unwrap_or_else(|_| Err("?".into()));
            let Some(w) = me.upgrade() else { return };
            if let Err(err) = &result {
                warn(&format!("could not restore: {err}"));
            }
            w.set_pending(None);
            w.preview.borrow_mut().take();
            w.catch_up_with_the_lid(&before);
            let edits = w.edits.borrow().clone();
            w.reload_keeping(edits);
            w.show_info(&message.unwrap_or_default());
        });
    }

    /// A tampa mudou com a pergunta aberta, e o serviço a deixou passar: o arranjo guardado vale agora. Também se ela abriu e fechou: a
    /// interna que ela acendeu ficou, e o `layout` a que a tela chegou a tem desligada. A que a pessoa ligou está ligada nele
    fn catch_up_with_the_lid(&self, layout: &[(String, OutputConfig)]) {
        let closed = crate::daemon::lid_closed();
        let off = |name: &str| outputs::is_internal(name) && layout.iter().any(|(n, config)| n == name && !config.enabled);
        let left_on = || sway::get_outputs().is_some_and(|now| now.iter().any(|o| o.active && off(&o.name)));
        if closed != self.lid_closed.get() || closed && left_on() {
            self.catching_up.borrow_mut().push(std::thread::spawn(crate::daemon::catch_up));
        }
    }

    /// Relê as saídas e mantém as mudanças ainda não aplicadas (depois de desfazer, o usuário pode corrigir
    /// e tentar de novo), com a interna como a tampa a deixou enquanto a pergunta estava na tela
    fn reload_keeping(&self, edits: Vec<OutputConfig>) {
        let before = self.outputs.borrow().clone();
        let mut waiting = self.waiting.borrow_mut().take();
        if self.reload() && self.outputs.borrow().iter().map(|o| &o.name).eq(before.iter().map(|o| &o.name)) {
            let edits = plan::edits_with_lid(&before, &self.outputs.borrow(), &edits, self.lid_closed.get(), &mut waiting);
            *self.edits.borrow_mut() = edits;
            *self.waiting.borrow_mut() = waiting;
            self.refresh();
        }
    }

    /// Guarda o perfil do conjunto e o arquivo do Sway
    fn keep(self: &Rc<Self>) {
        // Antes de soltar a trava da prévia: com ela solta, a tampa que acabou de abrir apaga a marca
        let mark = crate::lid_mark::load();
        self.set_pending(None);
        self.preview.borrow_mut().take();
        self.home.borrow_mut().take();
        let mut message = tr("Saved. This layout comes back whenever these screens are connected.");
        let outputs = self.outputs.borrow().clone();
        let edits = self.edits.borrow().clone();
        let keys = outputs::keys(&outputs);
        let file = profiles::path();
        let mut store = match Profiles::load(&file) {
            Ok(p) => p,
            Err(err) => {
                // Um arquivo estragado é guardado ao lado antes de ser trocado
                warn(&format!("replacing unreadable profiles: {err}"));
                let _ = std::fs::rename(&file, file.with_extension("json.bad"));
                Profiles::default()
            }
        };
        let edits = plan::kept_with_lid(&outputs, &edits, &store, mark.as_ref(), self.lid_closed.get());
        store.store(Profile { outputs: keys.iter().cloned().zip(edits.iter().copied()).collect() });
        if let Err(err) = store.save(&file) {
            message = format!("{}: {err}", tr("Could not save the layout"));
        }
        let items: Vec<(String, String, OutputConfig)> =
            outputs.iter().zip(keys).zip(edits).map(|((o, k), e)| (o.name.clone(), k, e)).collect();
        // O layout já está guardado, e volta com estas telas: só o arquivo do login ficou como estava
        if let Err(err) = conf::save(&conf::path(), &conf::render(&items)).map_err(|err| err.to_string()) {
            message = format!("{message}\n{}: {err}", tr("The file read at login was not changed"));
        }
        self.catch_up_with_the_lid(&self.named(&self.edits.borrow()));
        self.reload_and_save_main(message);
    }

    /// Grava o monitor principal se, relidas as saídas, o escolhido está ligado; sem resposta do Sway, vale o layout que
    /// a pessoa acabou de aceitar. Só isso conta: com o antigo desligado por este mesmo layout, pode não haver mais o que
    /// escolher, ou o escolhido já ser o padrão, e a escolha vale.
    fn reload_and_save_main(&self, mut message: String) {
        let choice = self.choice.borrow_mut().take();
        let kept = self.named(&self.edits.borrow());
        // A mudança da interna que espera a tampa abrir não faz parte deste layout: continua à espera, se as telas são as mesmas
        let waiting = self.waiting.borrow_mut().take();
        let before = profiles::set_of(&outputs::keys(&self.outputs.borrow()));
        let read = self.reload();
        let inner_lit = self.outputs.borrow().iter().any(|o| o.active && outputs::is_internal(&o.name));
        if self.lid_closed.get() && !inner_lit && profiles::set_of(&outputs::keys(&self.outputs.borrow())) == before {
            *self.waiting.borrow_mut() = waiting;
        } else if waiting.is_some() {
            // A tampa abriu, ou o cabo mudou, com a pergunta na tela: a mudança não entrou no que foi guardado
            warn("the change to the laptop screen was not applied: the lid or the monitors changed during the question");
            message = format!("{message} {}", tr("The change to the laptop screen was not applied."));
        }
        let on = |name: &String| {
            if read {
                self.outputs.borrow().iter().any(|o| o.active && o.name == *name)
            } else {
                kept.iter().any(|(n, edit)| n == name && edit.enabled)
            }
        };
        *self.choice.borrow_mut() = choice.filter(on);
        if let Some(main) = self.save_main() {
            message = format!("{message} {main}");
        }
        if read {
            self.reread_main();
        } else {
            message = format!("{message} {}", self.info.text());
        }
        self.show_info(&message);
    }

    /// O Sway não ligou o VRR pedido: o interruptor volta, com o aviso. Se era a única mudança, não há o que
    /// perguntar
    fn vrr_was_refused(
        self: &Rc<Self>,
        previous: Vec<(String, OutputConfig)>,
        mut wanted: Vec<(String, OutputConfig)>,
        refused: &[String],
    ) {
        let message = fill_one(&tr("Could not turn VRR on for this monitor: %s"), &refused.join(", "));
        warn(&message);
        for ((name, config), edit) in wanted.iter_mut().zip(self.edits.borrow_mut().iter_mut()) {
            if refused.contains(name) {
                config.adaptive_sync = false;
                edit.adaptive_sync = false;
            }
        }
        self.refresh();
        if wanted.iter().zip(&previous).all(|((_, a), (_, b))| a.matches(b)) {
            self.set_pending(None);
            self.preview.borrow_mut().take();
            self.home.borrow_mut().take();
            self.catch_up_with_the_lid(&wanted);
            // Sobrou, no máximo, o monitor principal, que não pergunta nada
            self.reload_and_save_main(message);
            return;
        }
        self.confirm(previous, Some(message));
    }

    /// A pergunta "Manter ou desfazer", que desfaz sozinha em 15 s
    fn confirm(self: &Rc<Self>, previous: Vec<(String, OutputConfig)>, note: Option<String>) {
        self.show_info("");
        // Por cima da janela do app, ou da janela da Central em que o painel está
        let dialog = gtk4::Window::builder().modal(true).resizable(false).build();
        dialog.set_transient_for(self.root.root().and_downcast::<gtk4::Window>().as_ref());
        dialog.set_title(Some(&tr("Keep these display settings?")));
        let question = gtk4::Label::new(Some(&tr("Keep these display settings?")));
        question.add_css_class("title-3");
        let countdown = gtk4::Label::new(None);
        let undo = gtk4::Button::with_label(&tr("Undo"));
        let keep = gtk4::Button::with_label(&tr("Keep"));
        keep.add_css_class("suggested-action");
        let buttons = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        buttons.set_halign(gtk4::Align::End);
        buttons.append(&undo);
        buttons.append(&keep);
        let content = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
        content.set_margin_top(20);
        content.set_margin_bottom(16);
        content.set_margin_start(20);
        content.set_margin_end(20);
        content.append(&question);
        if let Some(note) = note {
            let label = gtk4::Label::new(Some(&note));
            label.set_wrap(true);
            content.append(&label);
        }
        content.append(&countdown);
        content.append(&buttons);
        dialog.set_child(Some(&content));

        // Quem responde primeiro (botão, Esc, fechar ou o tempo) decide; o resto é ignorado
        let answer: Rc<RefCell<Option<Box<dyn FnOnce(bool)>>>> = Rc::new(RefCell::new(None));
        let timer: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
        {
            let me = self.me.clone();
            let dialog = dialog.clone();
            let timer = timer.clone();
            *answer.borrow_mut() = Some(Box::new(move |kept: bool| {
                if let Some(id) = timer.borrow_mut().take() {
                    id.remove();
                }
                dialog.destroy();
                let Some(w) = me.upgrade() else { return };
                if kept {
                    w.keep();
                } else {
                    w.restore(previous, Some(tr("The previous settings are back.")));
                }
            }));
        }
        let decide = {
            let answer = answer.clone();
            move |kept: bool| {
                let f = answer.borrow_mut().take();
                if let Some(f) = f {
                    f(kept);
                }
            }
        };
        let left = Rc::new(Cell::new(CONFIRM_SECONDS));
        let set_text = {
            let countdown = countdown.clone();
            move |n: u32| countdown.set_text(&tr("Going back to the previous settings in %d s").replacen("%d", &n.to_string(), 1))
        };
        set_text(CONFIRM_SECONDS);
        {
            let decide = decide.clone();
            let timer_ref = timer.clone();
            let id = glib::timeout_add_seconds_local(1, move || {
                let n = left.get().saturating_sub(1);
                left.set(n);
                set_text(n);
                if n == 0 {
                    // O timer termina aqui: sai da lista antes de decidir, para não ser removido duas vezes
                    timer_ref.borrow_mut().take();
                    let decide = decide.clone();
                    glib::idle_add_local_once(move || decide(false));
                    return glib::ControlFlow::Break;
                }
                glib::ControlFlow::Continue
            });
            *timer.borrow_mut() = Some(id);
        }
        undo.connect_clicked({
            let decide = decide.clone();
            move |_| decide(false)
        });
        keep.connect_clicked({
            let decide = decide.clone();
            move |_| decide(true)
        });
        let keys = gtk4::EventControllerKey::new();
        keys.connect_key_pressed({
            let decide = decide.clone();
            move |_, key, _, _| {
                if key == gdk::Key::Escape {
                    decide(false);
                    return glib::Propagation::Stop;
                }
                glib::Propagation::Proceed
            }
        });
        dialog.add_controller(keys);
        dialog.connect_close_request({
            let decide = decide.clone();
            move |_| {
                decide(false);
                glib::Propagation::Stop
            }
        });
        dialog.set_default_widget(Some(&keep));
        dialog.present();
        undo.grab_focus();
    }

    // --- Monitores plugados com a janela aberta ---

    fn watch(self: &Rc<Self>) {
        let me = self.me.clone();
        let monitor = gio::File::for_path(primary::state_file()).monitor_file(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE);
        if let Ok(monitor) = monitor {
            monitor.connect_changed(move |_, _, _, _| {
                let Some(w) = me.upgrade() else { return };
                if w.preview.borrow().is_none() && w.drag.borrow().is_none() {
                    w.reread_main();
                }
            });
            *self.areas_file.borrow_mut() = Some(monitor);
        }
        let Ok((mut child, reader)) = sway::subscribe() else { return };
        let me = self.me.clone();
        glib::MainContext::default().spawn_local(async move {
            let mut reader = Some(reader);
            loop {
                let Some(mut lines) = reader.take() else { break };
                let Ok((lines, line)) = gio::spawn_blocking(move || {
                    let line = sway::next_line(&mut lines);
                    (lines, line)
                })
                .await
                else {
                    break;
                };
                let Some(line) = line else { break };
                let Some(w) = me.upgrade() else { break };
                if sway::event(&line).is_some() && w.preview.borrow().is_none() {
                    if w.drag.borrow().is_some() {
                        w.missed.set(true);
                    } else {
                        w.on_outputs_changed();
                    }
                }
                reader = Some(lines);
            }
            let _ = child.kill();
            let _ = child.wait();
        });
    }

    fn on_outputs_changed(&self) {
        let before: Vec<String> = profiles::set_of(&outputs::keys(&self.outputs.borrow()));
        let dirty = self.layout_dirty();
        if dirty || self.waiting.borrow().is_some() {
            let Some(list) = self.read_outputs() else { return };
            let after = profiles::set_of(&outputs::keys(&list));
            if after == before {
                // Mesmo conjunto: as mudanças continuam, comparadas com o estado novo
                self.lid_closed.set(crate::daemon::lid_closed());
                let edits = if dirty { self.edits.borrow().clone() } else { plan::edits_from(&list, &self.edits.borrow()) };
                let edits = plan::edits_with_lid(&self.outputs.borrow(), &list, &edits, self.lid_closed.get(), &mut self.waiting.borrow_mut());
                *self.outputs.borrow_mut() = list;
                *self.edits.borrow_mut() = edits;
                self.reread_main();
                return;
            }
        }
        self.reload();
    }
}

/// Depois do Aplicar: as portas em que o VRR pedido não ficou ligado, já com o pedido desfeito no Sway
fn turn_vrr_back_off(wanted: &[(String, OutputConfig)]) -> Vec<String> {
    if !wanted.iter().any(|(_, config)| config.enabled && config.adaptive_sync) {
        return Vec::new();
    }
    // Até 1,7 s além das conferências do run_checked: um monitor lento não é um monitor sem VRR
    let refused = outputs::vrr_refused_after(wanted, &[200, 500, 1000], sway::get_outputs, |ms| {
        std::thread::sleep(std::time::Duration::from_millis(ms))
    });
    let off: Vec<String> =
        refused.iter().filter(|name| safe_name(name)).map(|name| format!("output {name} adaptive_sync off")).collect();
    if let Err(err) = sway::run(&off.join("; ")) {
        warn(&format!("could not turn VRR back off: {err}"));
    }
    refused
}

/// O `%s` do texto traduzido trocado pelo valor
fn fill_one(template: &str, value: &str) -> String {
    template.replacen("%s", value, 1)
}
