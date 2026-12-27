//! O ícone de um botão. Um arquivo que o item aponta é lido e decodificado fora da linha da interface, com limite de
//! tamanho: um caminho dele pode ser um FIFO, o /dev/zero ou uma imagem que não cabe na memória.
use crate::log;
use gtk4::gdk;
use gtk4::gdk_pixbuf::PixbufLoader;
use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use std::cell::{Cell, RefCell};
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;
use swaydesk_tray_logic::files::{image_format, find_icon, read_regular};
use swaydesk_tray_logic::item::Pixmap;
use swaydesk_tray_logic::pale::is_pale;

/// Um ícone de bandeja maior que isto é erro ou abuso.
const MAX_BYTES: u64 = 2 * 1024 * 1024;
const MAX_SIDE: i32 = 1024;
const PALE: &str = "pale";

#[derive(Debug, Clone, PartialEq, Eq)]
enum Source {
    /// IconName com um caminho absoluto.
    Path(String),
    /// IconName a procurar no IconThemePath, com o tema de ícones em uso.
    Folder(String, String, String),
    /// Os bytes de um PNG (o icon-data de uma linha do menu).
    Data(Vec<u8>),
}

#[derive(Clone, PartialEq)]
struct Want {
    source: Source,
    pixels: i32,
    /// Se o arquivo não servir.
    pixmap: Option<Pixmap>,
    /// Numa linha do menu, o PNG que veio junto do nome, se o arquivo não servir.
    data: Option<Vec<u8>>,
}

#[derive(Clone, PartialEq)]
struct Stamp {
    path: PathBuf,
    modified: Option<SystemTime>,
    len: u64,
    pixels: i32,
}

struct Picture {
    width: i32,
    height: i32,
    stride: usize,
    alpha: bool,
    data: Vec<u8>,
}

enum Loaded {
    Unchanged,
    Picture(Option<Stamp>, Picture, Option<Private>),
    Nothing,
}

/// A cópia de um SVG simbólico: o GTK só o pinta com a cor do texto lendo de um arquivo, e o do item pode mudar
/// entre a conferência e a leitura.
struct Private(PathBuf);

impl Private {
    fn new(name: &std::ffi::OsStr, data: &[u8]) -> Option<Private> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let base = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?).join("swaydesk-tray");
        let folder = base.join(format!("{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&folder).ok()?;
        let copy = Private(folder.join(name));
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&copy.0).ok()?;
        file.write_all(data).ok()?;
        Some(copy)
    }
}

impl Drop for Private {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
        if let Some(folder) = self.0.parent() {
            let _ = std::fs::remove_dir(folder);
        }
    }
}

/// Decodifica no tamanho da tela (um SVG fica nítido).
fn decode(data: &[u8], pixels: i32) -> Option<Picture> {
    // O carregador do formato conferido: o palpite dele não escolhe outro
    let loader = PixbufLoader::with_type(image_format(data, MAX_SIDE as u32)?).ok()?;
    loader.connect_size_prepared(move |loader, width, height| {
        let vector = loader.format().is_some_and(|f| f.name().as_deref() == Some("svg"));
        // 0x0 faz o carregador desistir antes de alocar a imagem
        if width <= 0 || height <= 0 || (!vector && width.max(height) > MAX_SIDE) {
            loader.set_size(0, 0);
        } else {
            let side = i64::from(width.max(height));
            let fit = |n: i32| (i64::from(n) * i64::from(pixels) / side).max(1) as i32;
            loader.set_size(fit(width), fit(height));
        }
    });
    let written = loader.write(data);
    let closed = loader.close();
    written.and(closed).ok()?;
    let pixbuf = loader.pixbuf()?;
    Some(Picture {
        width: pixbuf.width(),
        height: pixbuf.height(),
        stride: pixbuf.rowstride() as usize,
        alpha: pixbuf.has_alpha(),
        data: pixbuf.read_pixel_bytes().to_vec(),
    })
}

/// Só PNG (o que o dbusmenu manda).
fn png(data: &[u8], pixels: i32) -> Option<Picture> {
    data.starts_with(b"\x89PNG").then(|| decode(data, pixels)).flatten()
}

/// Fora da linha da interface.
fn load(want: &Want, previous: Option<Stamp>) -> Loaded {
    match load_source(want, previous) {
        Loaded::Nothing => want
            .data
            .as_deref()
            .and_then(|data| png(data, want.pixels))
            .map_or(Loaded::Nothing, |picture| Loaded::Picture(None, picture, None)),
        loaded => loaded,
    }
}

fn load_source(want: &Want, previous: Option<Stamp>) -> Loaded {
    let path = match &want.source {
        Source::Data(data) => {
            return png(data, want.pixels).map_or(Loaded::Nothing, |picture| Loaded::Picture(None, picture, None));
        }
        Source::Path(path) => Some(PathBuf::from(path)),
        Source::Folder(folder, name, theme) => find_icon(folder, name, want.pixels, theme),
    };
    let Some((path, meta)) = path.and_then(|p| std::fs::metadata(&p).ok().map(|m| (p, m))) else { return Loaded::Nothing };
    let stamp = Stamp { modified: meta.modified().ok(), len: meta.len(), pixels: want.pixels, path };
    if previous.as_ref() == Some(&stamp) {
        return Loaded::Unchanged;
    }
    let Some(data) = read_regular(&stamp.path, MAX_BYTES) else { return Loaded::Nothing };
    let Some(picture) = decode(&data, want.pixels) else { return Loaded::Nothing };
    let symbolic = stamp.path.file_name().filter(|n| n.to_string_lossy().ends_with("-symbolic.svg"));
    let copy = symbolic.and_then(|name| Private::new(name, &data));
    Loaded::Picture(Some(stamp), picture, copy)
}

fn memory_texture(image: &gtk4::Image, width: i32, height: i32, format: gdk::MemoryFormat, data: Vec<u8>, stride: usize) {
    // Um desenho quase branco some num fundo claro: a classe deixa o CSS escurecê-lo ali
    if is_pale(&data, width, height, stride, format == gdk::MemoryFormat::R8g8b8a8) {
        image.add_css_class(PALE);
    } else {
        image.remove_css_class(PALE);
    }
    let texture = gdk::MemoryTexture::new(width, height, format, &glib::Bytes::from_owned(data), stride);
    image.set_paintable(Some(&texture));
}

pub(crate) struct Icon {
    id: String,
    /// Numa linha do menu, o que não se desenha fica em branco, sem a figura de "faltando".
    row: bool,
    image: gtk4::Image,
    want: RefCell<Option<Want>>,
    /// O arquivo que a imagem mostra agora.
    shown: RefCell<Option<Stamp>>,
    copy: RefCell<Option<Private>>,
    loading: Cell<bool>,
    again: Cell<bool>,
}

impl Icon {
    pub fn new(id: String, image: gtk4::Image) -> Rc<Icon> {
        Icon::make(id, image, false)
    }

    pub fn row(id: String, image: gtk4::Image) -> Rc<Icon> {
        Icon::make(id, image, true)
    }

    fn make(id: String, image: gtk4::Image, row: bool) -> Rc<Icon> {
        Rc::new(Icon {
            id,
            row,
            image,
            want: Default::default(),
            shown: Default::default(),
            copy: Default::default(),
            loading: Default::default(),
            again: Default::default(),
        })
    }

    fn drawn(&self, what: std::fmt::Arguments) {
        if crate::menu::debug() {
            log(format_args!("{} drawn: {what}", self.id));
        }
    }

    /// O que não vem de um arquivo é desenhado na hora, e o que estava para ser lido é esquecido.
    fn forget_file(&self) {
        self.want.take();
        self.shown.take();
        self.copy.take();
    }

    pub fn pixmap(&self, pixmap: Pixmap) {
        self.forget_file();
        let sum = pixmap.rgba.iter().fold(0u32, |a, &b| a.wrapping_mul(31).wrapping_add(b.into()));
        self.drawn(format_args!("pixmap {}x{}:{sum:08x}", pixmap.width, pixmap.height));
        let (width, height) = (pixmap.width, pixmap.height);
        let stride = width as usize * 4;
        memory_texture(&self.image, width, height, gdk::MemoryFormat::R8g8b8a8, pixmap.rgba, stride);
    }

    pub fn missing(&self) {
        self.forget_file();
        if self.row {
            self.image.remove_css_class(PALE);
            return self.image.clear();
        }
        self.drawn(format_args!("missing"));
        self.image.remove_css_class(PALE);
        self.image.set_icon_name(Some("image-missing"));
    }

    /// Um ícone do tema do sistema: pelo nome, segue a troca de tema e a cor do texto.
    pub fn named(&self, name: &str, pixmap: Option<Pixmap>) {
        let known = gtk4::IconTheme::for_display(&self.image.display()).has_icon(name);
        if self.row && !known {
            return self.missing();
        }
        match pixmap.filter(|_| !known) {
            Some(pixmap) => self.pixmap(pixmap),
            None => {
                self.forget_file();
                self.drawn(format_args!("name {name}"));
                self.image.remove_css_class(PALE);
                self.image.set_icon_name(Some(name));
            }
        }
    }

    pub fn file(self: &Rc<Self>, path: &str, pixels: i32, pixmap: Option<Pixmap>) {
        self.ask(Want { source: Source::Path(path.into()), pixels, pixmap, data: None });
    }

    pub fn in_folder(self: &Rc<Self>, folder: &str, name: &str, pixels: i32, pixmap: Option<Pixmap>) {
        let theme = gtk4::IconTheme::for_display(&self.image.display()).theme_name().to_string();
        self.ask(Want { source: Source::Folder(folder.into(), name.into(), theme), pixels, pixmap, data: None });
    }

    pub fn data(self: &Rc<Self>, data: Vec<u8>, pixels: i32) {
        self.ask(Want { source: Source::Data(data), pixels, pixmap: None, data: None });
    }

    /// Um caminho absoluto numa linha do menu, com o PNG que veio para quando ele não se abre.
    pub fn file_or_data(self: &Rc<Self>, path: &str, pixels: i32, data: Option<Vec<u8>>) {
        self.ask(Want { source: Source::Path(path.into()), pixels, pixmap: None, data });
    }

    fn ask(self: &Rc<Self>, want: Want) {
        *self.want.borrow_mut() = Some(want);
        self.read();
    }

    /// Uma leitura de cada vez por botão.
    fn read(self: &Rc<Self>) {
        if self.loading.replace(true) {
            self.again.set(true);
            return;
        }
        let Some(want) = self.want.borrow().clone() else {
            self.loading.set(false);
            return;
        };
        let (asked, previous) = (want.clone(), self.shown.borrow().clone());
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let loaded = gio::spawn_blocking(move || load(&asked, previous)).await.unwrap_or(Loaded::Nothing);
            let Some(icon) = weak.upgrade() else { return };
            icon.loading.set(false);
            let again = icon.again.replace(false);
            // Pediram outra coisa enquanto lia: o que veio já não vale
            if icon.want.borrow().as_ref() == Some(&want) {
                icon.show(want.clone(), loaded);
                // O mesmo pedido de novo (o arquivo pode ter mudado): o pixmap de reserva não o esquece
                if again {
                    *icon.want.borrow_mut() = Some(want);
                }
            }
            if again {
                icon.read();
            }
        });
    }

    fn show(&self, want: Want, loaded: Loaded) {
        match loaded {
            Loaded::Unchanged => {
                if let Some(stamp) = self.shown.borrow().as_ref() {
                    self.drawn(format_args!("file {}", stamp.path.display()));
                }
            }
            Loaded::Picture(stamp, picture, copy) => {
                match &stamp {
                    Some(stamp) => self.drawn(format_args!("file {}", stamp.path.display())),
                    None => self.drawn(format_args!("data")),
                }
                match &copy {
                    // Como gicon, e não como paintable: um -symbolic toma a cor do texto
                    Some(Private(path)) => {
                        self.image.remove_css_class(PALE);
                        self.image.set_from_gicon(&gio::FileIcon::new(&gio::File::for_path(Path::new(path))))
                    }
                    None => {
                        let format = if picture.alpha { gdk::MemoryFormat::R8g8b8a8 } else { gdk::MemoryFormat::R8g8b8 };
                        memory_texture(&self.image, picture.width, picture.height, format, picture.data, picture.stride);
                    }
                }
                *self.shown.borrow_mut() = stamp;
                *self.copy.borrow_mut() = copy;
            }
            // Um caminho que não se abre (um app numa caixa de areia) fica com o pixmap, se veio um
            Loaded::Nothing => match want.source {
                Source::Path(_) => match want.pixmap {
                    Some(pixmap) => self.pixmap(pixmap),
                    None => self.missing(),
                },
                Source::Folder(_, name, _) => self.named(&name, want.pixmap),
                Source::Data(_) => self.missing(),
            },
        }
    }
}
