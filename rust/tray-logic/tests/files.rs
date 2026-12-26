use std::fs;
use std::path::PathBuf;
use std::time::Instant;
use swaydesk_tray_logic::files::{image_format, find_icon, read_regular};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("tray-files-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn only_a_regular_file_of_a_sane_size_is_read() {
    let dir = scratch("read");
    fs::write(dir.join("ok"), b"abc").unwrap();
    fs::write(dir.join("big"), vec![0; 101]).unwrap();
    assert!(std::process::Command::new("mkfifo").arg(dir.join("fifo")).status().unwrap().success());
    std::os::unix::fs::symlink("/dev/zero", dir.join("link")).unwrap();
    let start = Instant::now();
    assert_eq!(read_regular(&dir.join("ok"), 100), Some(b"abc".to_vec()));
    for no in ["big", "fifo", "link", "nothing"] {
        assert_eq!(read_regular(&dir.join(no), 100), None, "{no}");
    }
    assert_eq!(read_regular(&dir, 100), None);
    assert_eq!(read_regular(std::path::Path::new("/dev/zero"), 100), None);
    assert!(start.elapsed().as_secs() < 2);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_icon_is_found_flat_or_in_a_theme_layout_at_the_best_size() {
    let dir = scratch("find");
    for file in ["flat.png", "hicolor/16x16/apps/app.png", "hicolor/48x48/apps/app.png", "hicolor/scalable/apps/vec.svg"] {
        let path = dir.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"x").unwrap();
    }
    let dir = dir.canonicalize().unwrap();
    let find = |name: &str, size| find_icon(dir.to_str().unwrap(), name, size, "");
    assert_eq!(find("flat", 16), Some(dir.join("flat.png")));
    assert_eq!(find("app", 16), Some(dir.join("hicolor/16x16/apps/app.png")));
    assert_eq!(find("app", 32), Some(dir.join("hicolor/48x48/apps/app.png")));
    assert_eq!(find("app", 64), Some(dir.join("hicolor/48x48/apps/app.png")));
    assert_eq!(find("vec", 16), Some(dir.join("hicolor/scalable/apps/vec.svg")));
    assert_eq!(find("missing", 16), None);
    assert_eq!(find("../flat", 16), None);
    assert_eq!(find_icon("relative", "flat", 16, ""), None);
    // ".." depois de um link: vale o caminho que o sistema resolve
    std::os::unix::fs::symlink(dir.join("hicolor/16x16"), dir.join("link")).unwrap();
    let through = format!("{}/link/../48x48", dir.display());
    assert_eq!(find_icon(&through, "app", 16, ""), Some(dir.join("hicolor/48x48/apps/app.png")));
    fs::remove_dir_all(dir).unwrap();
}

fn put(dir: &std::path::Path, file: &str, text: &str) {
    let path = dir.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

#[test]
fn the_current_theme_and_its_parents_come_before_hicolor_and_any_other() {
    let dir = scratch("themes");
    for file in ["Aaa/16x16/apps/app.png", "hicolor/16x16/apps/app.png", "Chosen/48x48/apps/app.png",
                 "Aaa/16x16/apps/p.png", "Parent/48x48/apps/p.png", "hicolor/16x16/apps/p.png",
                 "Aaa/16x16/apps/h.png", "hicolor/48x48/apps/h.png", "Aaa/16x16/apps/only.png"] {
        put(&dir, file, "x");
    }
    put(&dir, "Chosen/index.theme", "[Icon Theme]\nName=Chosen\nInherits=Parent,hicolor\n");
    let dir = dir.canonicalize().unwrap();
    let find = |name| find_icon(dir.to_str().unwrap(), name, 16, "Chosen");
    assert_eq!(find("app"), Some(dir.join("Chosen/48x48/apps/app.png")));
    assert_eq!(find("p"), Some(dir.join("Parent/48x48/apps/p.png")));
    assert_eq!(find("h"), Some(dir.join("hicolor/48x48/apps/h.png")));
    assert_eq!(find("only"), Some(dir.join("Aaa/16x16/apps/only.png")));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_double_scale_folder_holds_the_bigger_icon() {
    let dir = scratch("scale");
    put(&dir, "hicolor/16x16/apps/app.png", "x");
    put(&dir, "hicolor/16x16@2/apps/app.png", "x");
    put(&dir, "old.xpm", "x");
    let dir = dir.canonicalize().unwrap();
    let find = |name, size| find_icon(dir.to_str().unwrap(), name, size, "");
    assert_eq!(find("app", 32), Some(dir.join("hicolor/16x16@2/apps/app.png")));
    assert_eq!(find("app", 16), Some(dir.join("hicolor/16x16/apps/app.png")));
    // O XPM não é desenhado, então nem é procurado
    assert_eq!(find("old", 16), None);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_loose_file_is_the_last_resort() {
    let dir = scratch("loose");
    for file in ["app.png", "hicolor/16x16/apps/app.png", "other.png", "Aaa/16x16/apps/other.png"] {
        put(&dir, file, "x");
    }
    let dir = dir.canonicalize().unwrap();
    let find = |name| find_icon(dir.to_str().unwrap(), name, 16, "Chosen");
    assert_eq!(find("app"), Some(dir.join("hicolor/16x16/apps/app.png")));
    // e vale mais que uma pasta que ninguém conhece (dark/, old/)
    assert_eq!(find("other"), Some(dir.join("other.png")));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_huge_theme_does_not_hide_hicolor() {
    let dir = scratch("budget");
    for n in 0..4100 {
        put(&dir, &format!("Chosen/f{n}"), "");
    }
    put(&dir, "hicolor/16x16/apps/app.png", "x");
    let dir = dir.canonicalize().unwrap();
    assert_eq!(find_icon(dir.to_str().unwrap(), "app", 16, "Chosen"), Some(dir.join("hicolor/16x16/apps/app.png")));
    fs::remove_dir_all(dir).unwrap();
}

fn image_fits(data: &[u8], max_side: u32) -> bool {
    image_format(data, max_side).is_some()
}

#[test]
fn only_an_image_whose_header_fits_is_decoded() {
    let png = |w: u32, h: u32| {
        [&b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR"[..], &w.to_be_bytes(), &h.to_be_bytes(), &[8, 6, 0, 0, 0]].concat()
    };
    assert!(image_fits(&png(22, 22), 1024));
    assert!(image_fits(&png(1024, 1), 1024));
    assert!(!image_fits(&png(12000, 12000), 1024));
    assert!(!image_fits(&png(1025, 8), 1024));
    assert!(!image_fits(&png(0, 8), 1024));
    assert!(!image_fits(&png(22, 22)[..16], 1024));
    assert!(image_fits(b"<?xml version=\"1.0\"?><svg/>", 1024));
    assert!(image_fits(b"\xef\xbb\xbf\n  <svg/>", 1024));
    // Um formato que não se mede pelo cabeçalho (TIFF)
    assert!(!image_fits(b"II*\0\x08\0\0\0", 1024));
}

#[test]
fn an_xpm_is_not_drawn() {
    assert!(!image_fits(b"/* XPM */\nstatic char *a[] = {\n\"16 16 2 1\",\n", 1024));
    assert!(!image_fits(b"/* XPM */\n\"1 1\" {\n\"12000 12000 2 1\"", 1024));
}

#[test]
fn a_jpeg_cannot_hide_its_size_behind_a_stuffed_byte() {
    // FF 00 com um "tamanho" que pula o SOF de 12000x12000 e cai num falso de 16x16
    let sof = |side: u16| [&[0xff, 0xc0, 0, 11, 8][..], &side.to_be_bytes(), &side.to_be_bytes(), &[1; 4]].concat();
    let big = sof(12000);
    let data = [&[0xff, 0xd8, 0xff, 0x00][..], &(big.len() as u16 + 2).to_be_bytes(), &big, &sof(16)].concat();
    assert!(!image_fits(&data, 1024));
}

#[test]
fn the_other_common_formats_are_drawn_when_they_fit() {
    let gif = |w: u16, h: u16| [&b"GIF89a"[..], &w.to_le_bytes(), &h.to_le_bytes(), &[0; 3]].concat();
    let bmp = |w: i32, h: i32| {
        [&b"BM"[..], &[0; 12], &40u32.to_le_bytes(), &w.to_le_bytes(), &h.to_le_bytes(), &[0; 28]].concat()
    };
    let jpeg = |w: u16, h: u16| {
        [&[0xff, 0xd8, 0xff, 0xe0, 0, 4, 0, 0, 0xff, 0xc0, 0, 11, 8][..], &h.to_be_bytes(), &w.to_be_bytes(), &[1; 4]].concat()
    };
    let webp = |w: u32, h: u32| {
        [&b"RIFF\0\0\0\0WEBPVP8X"[..], &[10, 0, 0, 0, 0, 0, 0, 0], &(w - 1).to_le_bytes()[..3], &(h - 1).to_le_bytes()[..3]].concat()
    };
    let png = |w: u32, h: u32| {
        [&b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR"[..], &w.to_be_bytes(), &h.to_be_bytes(), &[8, 6, 0, 0, 0]].concat()
    };
    // O diretório do ICO diz 16x16; o que vale é o tamanho da imagem que ele aponta
    let ico = |inner: Vec<u8>| {
        let entry = [&[16, 16, 0, 0, 1, 0, 32, 0][..], &(inner.len() as u32).to_le_bytes(), &22u32.to_le_bytes()].concat();
        [&[0, 0, 1, 0, 1, 0][..], &entry, &inner].concat()
    };
    for (name, small, big) in [
        ("gif", gif(16, 16), gif(12000, 12000)),
        ("bmp", bmp(16, -16), bmp(12000, 12000)),
        ("jpeg", jpeg(16, 16), jpeg(12000, 12000)),
        ("webp", webp(16, 16), webp(12000, 12000)),
        ("ico", ico(png(16, 16)), ico(png(12000, 12000))),
    ] {
        assert!(image_fits(&small, 1024), "{name} pequeno");
        assert!(!image_fits(&big, 1024), "{name} grande");
        assert!(!image_fits(&small[..8], 1024), "{name} cortado");
    }
}
