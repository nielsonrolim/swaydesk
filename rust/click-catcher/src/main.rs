//! swaydesk-click-catcher [--dim] --pid PID: o clique fora do lançador (o rofi do sway-launcher) o fecha, como o Esc.
//!
//! O rofi 1.7 (Debian 13) roda pelo Xwayland, e o clique numa janela Wayland nunca chega ao X; o 2.0 (Ubuntu
//! 26.04) desenha uma camada do tamanho do menu e não vê o clique fora dela. Daí estas camadas: uma por monitor,
//! na camada de cima do layer-shell, transparentes e sem teclado (como as dos popups, swaydesk_ui::catcher_windows).
//! O Sway põe as janelas override-redirect do Xwayland (o rofi 1.7) e a camada overlay (o rofi 2.x) acima da
//! de cima: o clique no rofi continua sendo dele, e o teclado também. O 2.1 (Arch) cobre a tela com a própria
//! camada (overlay, acima desta) e trata ali o clique fora, mas ela não cobre a Waybar: esta cobre.
//!
//! A camada cobre a barra também (o clique na Waybar fecha o lançador). E o Sway só passa o ponteiro a uma
//! superfície nova no próximo movimento: sem mexer o mouse, o primeiro clique iria ao que estava embaixo. Daí,
//! logo depois de mapear, o `seat - cursor move` do Sway, que reavalia a superfície sob o ponteiro (cursor_rebase).
//! Um pixel para o lado e de volta, não zero: o rebase manda o enter e um motion na mesma posição, que o wlroots
//! descarta; o rofi 2.1 ignora a posição do enter e, sem um motion, toma qualquer clique por um clique fora do
//! menu. O segundo passo, na mesma superfície e noutra posição, manda o motion. O ponteiro termina onde estava.
//!
//! Com --dim (o sway-launcher passa), as camadas escurecem o que está atrás do lançador, com a cor do fundo da grade
//! de apps. O rofi não faz isso sem mudar o cartão: numa janela de tela inteira ele não recalcula a altura da lista.
//!
//! Fala direto com o Wayland, sem o GTK: abrir o GTK leva mais tempo que o rofi inteiro, e o fundo escurecido chegava
//! depois do cartão. O sway-launcher o abre logo depois do rofi, e ele chega antes.
//!
//! O processo é seguido por um pidfd: um clique o encerra (SIGTERM, como o pkill do sway-launcher) e o fim dele
//! encerra este. Com o pidfd, um número de processo reaproveitado nunca recebe o sinal.
use std::collections::HashMap;
use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd};
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_output, wl_pointer, wl_registry, wl_seat, wl_shm, wl_shm_pool, wl_surface, wl_touch,
};
use wayland_client::backend::WaylandError;
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum};
use wayland_protocols::wp::cursor_shape::v1::client::{wp_cursor_shape_device_v1, wp_cursor_shape_manager_v1};
use wayland_protocols::wp::viewporter::client::{wp_viewport, wp_viewporter};
use wayland_protocols_wlr::layer_shell::v1::client::{zwlr_layer_shell_v1, zwlr_layer_surface_v1};

/// O namespace das camadas do clique fora: fica sem o blur do SwayFX (desktop::BLUR_LAYERS)
const NAMESPACE: &str = "popup-click-catcher";
/// O preto do --dim, em 255: o rgba(0, 0, 0, 0.45) do fundo da grade de apps (rust/drawer; tests/test_sway_launcher.py confere)
const DIM_ALPHA: u8 = 115;
/// O lado do quadrado: um pixel só, esticado, sai em degradê no renderizador por software do Sway com escala
/// fracionada (ele mistura a borda com o transparente de fora). Mostrado só o miolo, a borda não conta
const SIDE: i32 = 8;
/// Depois do mapa de cada camada, quando reavaliar o ponteiro (veja `rebase`)
const REBASE_MS: [u64; 5] = [120, 400, 800, 1500, 2500];

/// O pidfd do processo, ou None se ele já terminou (ou o kernel não tem pidfd, antes do 5.3).
fn pidfd_open(pid: libc::pid_t) -> Option<OwnedFd> {
    // SAFETY: a syscall só lê os dois inteiros; um fd válido devolvido passa a ser deste processo
    let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) };
    (fd >= 0).then(|| unsafe { OwnedFd::from_raw_fd(fd as i32) })
}

fn pidfd_signal(fd: &OwnedFd, signal: libc::c_int) {
    // SAFETY: o sinal vai ao processo do pidfd, sem info (NULL) e sem flags
    unsafe {
        libc::syscall(libc::SYS_pidfd_send_signal, fd.as_raw_fd(), signal, std::ptr::null::<libc::siginfo_t>(), 0);
    }
}

/// A camada de um monitor.
struct Layer {
    surface: wl_surface::WlSurface,
    layer: zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
    viewport: wp_viewport::WpViewport,
    mapped: bool,
}

impl Layer {
    fn destroy(self) {
        self.viewport.destroy();
        self.layer.destroy();
        self.surface.destroy();
    }
}

#[derive(Default)]
struct State {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    layer_shell: Option<zwlr_layer_shell_v1::ZwlrLayerShellV1>,
    viewporter: Option<wp_viewporter::WpViewporter>,
    cursors: Option<wp_cursor_shape_manager_v1::WpCursorShapeManagerV1>,
    /// Um quadrado da cor do fundo, com o miolo esticado em cada camada
    buffer: Option<wl_buffer::WlBuffer>,
    /// Os monitores pelo nome do global, cada um com a sua camada (se o compositor não a fechou)
    outputs: HashMap<u32, (wl_output::WlOutput, Option<Layer>)>,
    /// Os ponteiros e as telas de toque de cada seat
    pointers: HashMap<u32, wl_pointer::WlPointer>,
    touches: HashMap<u32, wl_touch::WlTouch>,
    /// Quando reavaliar o ponteiro
    rebases: Vec<Instant>,
    clicked: bool,
    debug: bool,
}

impl State {
    /// A camada de um monitor: presa às quatro bordas, por cima da área da barra também, sem teclado.
    fn add_layer(&mut self, name: u32, qh: &QueueHandle<Self>) {
        let (Some(compositor), Some(shell), Some(viewporter)) = (&self.compositor, &self.layer_shell, &self.viewporter) else { return };
        let Some((output, layer)) = self.outputs.get_mut(&name) else { return };
        if layer.is_some() {
            return;
        }
        use zwlr_layer_surface_v1::{Anchor, KeyboardInteractivity};
        let surface = compositor.create_surface(qh, ());
        let viewport = viewporter.get_viewport(&surface, qh, ());
        viewport.set_source(f64::from(SIDE / 2 - 1), f64::from(SIDE / 2 - 1), 2.0, 2.0);
        let role = shell.get_layer_surface(&surface, Some(output), zwlr_layer_shell_v1::Layer::Top, NAMESPACE.into(), qh, name);
        role.set_anchor(Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right);
        role.set_exclusive_zone(-1);
        role.set_keyboard_interactivity(KeyboardInteractivity::None);
        surface.commit();
        *layer = Some(Layer { surface, layer: role, viewport, mapped: false });
    }
}

impl Dispatch<wl_registry::WlRegistry, ()> for State {
    fn event(state: &mut Self, registry: &wl_registry::WlRegistry, event: wl_registry::Event, _: &(), _: &Connection,
             qh: &QueueHandle<Self>) {
        match event {
            wl_registry::Event::Global { name, interface, version } => match interface.as_str() {
                "wl_compositor" => state.compositor = Some(registry.bind(name, version.min(4), qh, ())),
                "wl_shm" => state.shm = Some(registry.bind(name, 1, qh, ())),
                "wp_viewporter" => state.viewporter = Some(registry.bind(name, 1, qh, ())),
                "zwlr_layer_shell_v1" => state.layer_shell = Some(registry.bind(name, version.min(4), qh, ())),
                "wp_cursor_shape_manager_v1" => state.cursors = Some(registry.bind(name, 1, qh, ())),
                "wl_seat" => {
                    let _: wl_seat::WlSeat = registry.bind(name, version.min(5), qh, name);
                }
                "wl_output" => {
                    let output = registry.bind(name, version.min(4), qh, ());
                    state.outputs.insert(name, (output, None));
                    if state.buffer.is_some() {
                        state.add_layer(name, qh); // um monitor ligado com o lançador aberto
                    }
                }
                _ => {}
            },
            wl_registry::Event::GlobalRemove { name } => {
                if let Some((output, layer)) = state.outputs.remove(&name) {
                    if let Some(layer) = layer {
                        layer.destroy();
                    }
                    if output.version() >= 3 {
                        output.release();
                    }
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<zwlr_layer_surface_v1::ZwlrLayerSurfaceV1, u32> for State {
    fn event(state: &mut Self, role: &zwlr_layer_surface_v1::ZwlrLayerSurfaceV1, event: zwlr_layer_surface_v1::Event,
             name: &u32, _: &Connection, _: &QueueHandle<Self>) {
        let Some((_, slot)) = state.outputs.get_mut(name) else { return };
        match event {
            zwlr_layer_surface_v1::Event::Configure { serial, width, height } => {
                role.ack_configure(serial);
                let Some(layer) = slot else { return };
                if width == 0 || height == 0 {
                    return;
                }
                // O tamanho é o lógico: a escala do monitor não importa a uma cor só
                layer.viewport.set_destination(width as i32, height as i32);
                layer.surface.attach(state.buffer.as_ref(), 0, 0);
                layer.surface.damage(0, 0, i32::MAX, i32::MAX);
                layer.surface.commit();
                if !layer.mapped {
                    layer.mapped = true;
                    let now = Instant::now();
                    state.rebases.extend(REBASE_MS.map(|ms| now + Duration::from_millis(ms)));
                    if state.debug {
                        eprintln!("catcher: mapped {width}x{height}");
                    }
                }
            }
            // O monitor sumiu: volta com ele
            zwlr_layer_surface_v1::Event::Closed => {
                if let Some(layer) = slot.take() {
                    layer.destroy();
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_seat::WlSeat, u32> for State {
    fn event(state: &mut Self, seat: &wl_seat::WlSeat, event: wl_seat::Event, name: &u32, _: &Connection, qh: &QueueHandle<Self>) {
        let wl_seat::Event::Capabilities { capabilities: WEnum::Value(has) } = event else { return };
        if has.contains(wl_seat::Capability::Pointer) {
            state.pointers.entry(*name).or_insert_with(|| seat.get_pointer(qh, ()));
        } else if let Some(pointer) = state.pointers.remove(name).filter(|p| p.version() >= 3) {
            pointer.release();
        }
        if has.contains(wl_seat::Capability::Touch) {
            state.touches.entry(*name).or_insert_with(|| seat.get_touch(qh, ()));
        } else if let Some(touch) = state.touches.remove(name).filter(|t| t.version() >= 3) {
            touch.release();
        }
    }
}

impl Dispatch<wl_pointer::WlPointer, ()> for State {
    fn event(state: &mut Self, pointer: &wl_pointer::WlPointer, event: wl_pointer::Event, _: &(), _: &Connection,
             qh: &QueueHandle<Self>) {
        match event {
            // Sem isto, ficaria o cursor do que está embaixo (o de texto, sobre um editor)
            wl_pointer::Event::Enter { serial, .. } => {
                if let Some(cursors) = &state.cursors {
                    let device = cursors.get_pointer(pointer, qh, ());
                    device.set_shape(serial, wp_cursor_shape_device_v1::Shape::Default);
                    device.destroy();
                }
            }
            // Só o aperto: o botão que abriu o lançador, solto aqui, não o fecha
            wl_pointer::Event::Button { state: WEnum::Value(wl_pointer::ButtonState::Pressed), .. } => state.clicked = true,
            _ => {}
        }
    }
}

impl Dispatch<wl_touch::WlTouch, ()> for State {
    fn event(state: &mut Self, _: &wl_touch::WlTouch, event: wl_touch::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let wl_touch::Event::Down { .. } = event {
            state.clicked = true;
        }
    }
}

macro_rules! ignore_events {
    ($($t:ty),*) => {$(
        impl Dispatch<$t, ()> for State {
            fn event(_: &mut Self, _: &$t, _: <$t as Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
        }
    )*};
}
ignore_events!(wl_compositor::WlCompositor, wl_shm::WlShm, wl_shm_pool::WlShmPool, wl_buffer::WlBuffer, wl_surface::WlSurface,
               wl_output::WlOutput, zwlr_layer_shell_v1::ZwlrLayerShellV1, wp_viewporter::WpViewporter, wp_viewport::WpViewport,
               wp_cursor_shape_manager_v1::WpCursorShapeManagerV1, wp_cursor_shape_device_v1::WpCursorShapeDeviceV1);

/// Um quadrado ARGB8888 preto, com o alfa dado, num memfd.
fn square(alpha: u8) -> std::io::Result<OwnedFd> {
    // SAFETY: memfd_create com um nome C válido; o fd devolvido passa a ser nosso
    let fd = unsafe { libc::memfd_create(c"swaydesk-click-catcher".as_ptr(), libc::MFD_CLOEXEC) };
    if fd < 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: fd válido, aberto acima, e de mais ninguém
    let fd = unsafe { OwnedFd::from_raw_fd(fd) };
    std::io::Write::write_all(&mut std::fs::File::from(fd.try_clone()?), &(u32::from(alpha) << 24).to_ne_bytes().repeat((SIDE * SIDE) as usize))?;
    Ok(fd)
}

/// O ponteiro passa às camadas novas sem esperar um movimento: um instante depois do mapa de CADA uma (a da outra tela
/// pode vir depois da primeira), quando o Sway já as pôs na tela, e de novo algumas vezes, porque o rofi 2.1 mapeia a
/// própria camada (a tela inteira) depois destas; reavaliar quando ela já está lá passa o ponteiro parado sobre o menu a
/// ela. Reavaliar de novo não mexe o ponteiro.
fn rebase() {
    let child = Command::new("swaymsg")
        .arg("seat - cursor move 1 0; seat - cursor move -1 0")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    if let Ok(mut child) = child {
        std::thread::spawn(move || child.wait());
    }
}

fn usage() -> ExitCode {
    eprintln!("usage: swaydesk-click-catcher [--dim] --pid PID");
    ExitCode::from(2)
}

/// O --help (swaydesk_common::early_args!)
const USAGE: &str = concat!(
    "usage: swaydesk-click-catcher [--dim] --pid PID\n",
    "    A click outside the launcher closes it, as Esc does; exits when PID exits.\n",
    "    --dim  darken the screen behind the launcher, as behind the app grid",
);

fn fail(message: &str) -> ExitCode {
    eprintln!("swaydesk-click-catcher: {message}");
    ExitCode::FAILURE
}

fn main() -> ExitCode {
    swaydesk_common::early_args!(USAGE);
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let dim = args.first().is_some_and(|a| a == "--dim");
    if dim {
        args.remove(0);
    }
    let pid = match args.as_slice() {
        [flag, pid] if flag == "--pid" => match pid.parse::<libc::pid_t>() {
            Ok(pid) if pid > 0 => pid,
            _ => return usage(),
        },
        _ => return usage(),
    };
    let Some(pidfd) = pidfd_open(pid) else { return ExitCode::SUCCESS }; // já terminou: nada a pegar
    match run(&pidfd, if dim { DIM_ALPHA } else { 0 }) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => fail(&message),
    }
}

/// Mostra as camadas até o processo do pidfd terminar. O fim deste as tira da tela.
fn run(pidfd: &OwnedFd, alpha: u8) -> Result<(), String> {
    let conn = Connection::connect_to_env().map_err(|err| format!("no Wayland display: {err}"))?;
    let mut queue = conn.new_event_queue();
    let qh = queue.handle();
    conn.display().get_registry(&qh, ());
    let mut state = State { debug: std::env::var_os("SWAYDESK_UI_DEBUG").is_some(), ..State::default() };
    queue.roundtrip(&mut state).map_err(|err| format!("Wayland: {err}"))?;
    let (Some(shm), true, true, true) =
        (state.shm.clone(), state.compositor.is_some(), state.layer_shell.is_some(), state.viewporter.is_some())
    else {
        return Err("the compositor lacks wl_shm, wp_viewporter or zwlr_layer_shell_v1".into());
    };
    let fd = square(alpha).map_err(|err| format!("no shared memory for the surface: {err}"))?;
    let pool = shm.create_pool(fd.as_fd(), SIDE * SIDE * 4, &qh, ());
    state.buffer = Some(pool.create_buffer(0, SIDE, SIDE, SIDE * 4, wl_shm::Format::Argb8888, &qh, ()));
    let names: Vec<u32> = state.outputs.keys().copied().collect();
    for name in names {
        state.add_layer(name, &qh);
    }
    loop {
        queue.dispatch_pending(&mut state).map_err(|err| format!("Wayland: {err}"))?;
        if std::mem::take(&mut state.clicked) {
            pidfd_signal(pidfd, libc::SIGTERM); // o fim dele, abaixo, encerra este
        }
        let now = Instant::now();
        let before = state.rebases.len();
        state.rebases.retain(|at| *at > now);
        if state.rebases.len() < before {
            rebase();
        }
        conn.flush().map_err(|err| format!("Wayland: {err}"))?;
        let Some(reading) = conn.prepare_read() else { continue };
        let wait = state.rebases.iter().min().map_or(-1, |at| at.saturating_duration_since(now).as_millis() as libc::c_int + 1);
        let poll = |fd: i32| libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
        let mut fds = [poll(reading.connection_fd().as_raw_fd()), poll(pidfd.as_raw_fd())];
        // SAFETY: dois pollfd válidos, com os descritores abertos durante a chamada
        unsafe { libc::poll(fds.as_mut_ptr(), 2, wait) };
        if fds[1].revents != 0 {
            return Ok(());
        }
        if fds[0].revents != 0 {
            match reading.read() {
                Err(WaylandError::Io(err)) if err.kind() == std::io::ErrorKind::WouldBlock => {}
                result => {
                    result.map_err(|err| format!("Wayland: {err}"))?;
                }
            }
        }
    }
}
