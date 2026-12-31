//! O conteúdo de uma página no meio dela, com a largura natural dele em qualquer altura. Só com o halign, e a página mais
//! alta que a janela, o GTK procura uma largura que caiba na altura, e alarga a página até um aviso comprido caber numa
//! linha: os controles mudam de lugar quando ele aparece.
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::subclass::prelude::*;
use gtk4::Orientation::{Horizontal, Vertical};

glib::wrapper! {
    pub struct Centered(ObjectSubclass<imp::Centered>) @extends gtk4::LayoutManager;
}

/// Uma caixa com o `content` no meio.
pub(crate) fn centered(content: &gtk4::Box) -> gtk4::Box {
    content.set_halign(gtk4::Align::Fill);
    let page = gtk4::Box::new(Vertical, 0);
    page.set_layout_manager(Some(glib::Object::new::<Centered>()));
    page.append(content);
    page
}

/// A largura do conteúdo numa página de `width`, sem olhar a altura.
fn used(content: &gtk4::Widget, width: i32) -> i32 {
    let (min, natural, ..) = content.measure(Horizontal, -1);
    if width < 0 { natural } else { width.clamp(min, natural) }
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Centered;

    #[glib::object_subclass]
    impl ObjectSubclass for Centered {
        const NAME: &'static str = "SwaydeskSettingsCentered";
        type Type = super::Centered;
        type ParentType = gtk4::LayoutManager;
    }

    impl ObjectImpl for Centered {}

    impl LayoutManagerImpl for Centered {
        fn request_mode(&self, _: &gtk4::Widget) -> gtk4::SizeRequestMode {
            gtk4::SizeRequestMode::HeightForWidth
        }

        fn measure(&self, page: &gtk4::Widget, orientation: gtk4::Orientation, size: i32) -> (i32, i32, i32, i32) {
            let Some(content) = page.first_child() else { return (0, 0, -1, -1) };
            let across = if orientation == Horizontal { -1 } else { used(&content, size) };
            let (min, natural, ..) = content.measure(orientation, across);
            (min, natural, -1, -1)
        }

        fn allocate(&self, page: &gtk4::Widget, width: i32, height: i32, _: i32) {
            let Some(content) = page.first_child() else { return };
            let used = used(&content, width);
            let left = ((width - used) / 2).max(0);
            content.size_allocate(&gtk4::Allocation::new(left, 0, used, height), -1);
        }
    }
}
