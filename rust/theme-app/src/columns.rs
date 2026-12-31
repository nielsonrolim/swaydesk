//! As seções de baixo em duas metades: um leiaute de colunas iguais, com os pares fixos (o filho 0 ao lado do 1, o 2 do
//! 3...), a divisão no mesmo ponto em todas as linhas e os cartões de uma linha com a mesma altura. Na janela estreita,
//! uma coluna só, para todas juntas. Um FlowBox por linha dava larguras diferentes e um invólucro com realce no mouse.

use gtk4::glib;
use gtk4::prelude::*;
use gtk4::subclass::prelude::*;

const GAP: i32 = 12;
/// A largura a partir da qual são duas colunas
const TWO_FROM: i32 = 700;

/// Se cabem duas: nem uma janela estreita, nem um filho que não caiba na metade.
fn two_columns(width: i32, widest_min: i32) -> bool {
    width >= TWO_FROM.max(2 * widest_min + GAP)
}

/// As linhas: os filhos à vista de cada par, com a posição horizontal e a largura de cada um. Um par com um filho só o
/// deixa na metade dele.
fn rows(width: i32, visible: &[bool], widest_min: i32) -> Vec<Vec<(usize, i32, i32)>> {
    let two = two_columns(width, widest_min);
    let half = (width - GAP) / 2;
    let mut rows = Vec::new();
    for (pair, shown) in visible.chunks(2).enumerate() {
        let cells = shown.iter().enumerate().filter(|(_, shown)| **shown).map(|(side, _)| (pair * 2 + side, side));
        if two {
            let row: Vec<_> = cells.map(|(i, side)| (i, if side == 0 { 0 } else { width - half }, half)).collect();
            if !row.is_empty() {
                rows.push(row);
            }
        } else {
            rows.extend(cells.map(|(i, _)| vec![(i, 0, width)]));
        }
    }
    rows
}

fn children(widget: &gtk4::Widget) -> Vec<gtk4::Widget> {
    std::iter::successors(widget.first_child(), |child| child.next_sibling()).collect()
}

/// Os filhos, as linhas numa largura e a altura de cada linha.
fn plan(widget: &gtk4::Widget, width: i32) -> (Vec<gtk4::Widget>, Vec<(Vec<(usize, i32, i32)>, i32)>) {
    let list = children(widget);
    let visible: Vec<bool> = list.iter().map(|c| c.should_layout()).collect();
    let rows = rows(width, &visible, widest_min(&list))
        .into_iter()
        .map(|row| {
            let height = row.iter().map(|&(i, _, w)| list[i].measure(gtk4::Orientation::Vertical, w).1).max().unwrap_or(0);
            (row, height)
        })
        .collect();
    (list, rows)
}

fn widest_min(list: &[gtk4::Widget]) -> i32 {
    list.iter().filter(|c| c.should_layout()).map(|c| c.measure(gtk4::Orientation::Horizontal, -1).0).max().unwrap_or(0)
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Halves;

    #[glib::object_subclass]
    impl ObjectSubclass for Halves {
        const NAME: &'static str = "SwaydeskThemeHalves";
        type Type = super::Halves;
        type ParentType = gtk4::LayoutManager;
    }

    impl ObjectImpl for Halves {}

    impl LayoutManagerImpl for Halves {
        fn request_mode(&self, _widget: &gtk4::Widget) -> gtk4::SizeRequestMode {
            gtk4::SizeRequestMode::HeightForWidth
        }

        fn measure(&self, widget: &gtk4::Widget, orientation: gtk4::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            let min = widest_min(&children(widget));
            let natural = min.max(TWO_FROM);
            if orientation == gtk4::Orientation::Horizontal {
                return (min, natural, -1, -1);
            }
            let (_, rows) = plan(widget, if for_size < 0 { natural } else { for_size.max(min) });
            let height = rows.iter().map(|(_, h)| h).sum::<i32>() + GAP * (rows.len() as i32 - 1).max(0);
            (height, height, -1, -1)
        }

        fn allocate(&self, widget: &gtk4::Widget, width: i32, _height: i32, _baseline: i32) {
            let (list, rows) = plan(widget, width);
            let mut y = 0;
            for (row, height) in rows {
                for (i, x, w) in row {
                    list[i].size_allocate(&gtk4::Allocation::new(x, y, w, height), -1);
                }
                y += height + GAP;
            }
        }
    }
}

glib::wrapper! {
    pub struct Halves(ObjectSubclass<imp::Halves>) @extends gtk4::LayoutManager;
}

/// O contêiner das seções.
pub fn halves() -> gtk4::Box {
    let container = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    container.set_layout_manager(Some(glib::Object::new::<Halves>()));
    // Os cartões se esticam até a altura da linha; o contêiner, não
    container.set_vexpand(false);
    container
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_halves_are_equal_on_every_row() {
        let rows = rows(1000, &[true, true, true, true, true], 100);
        assert_eq!(rows, vec![vec![(0, 0, 494), (1, 506, 494)], vec![(2, 0, 494), (3, 506, 494)], vec![(4, 0, 494)]]);
    }

    #[test]
    fn a_hidden_section_leaves_the_other_in_its_half() {
        assert_eq!(rows(1000, &[true, false], 100), vec![vec![(0, 0, 494)]]);
        assert_eq!(rows(1000, &[false, false, true, true], 100), vec![vec![(2, 0, 494), (3, 506, 494)]]);
    }

    #[test]
    fn narrow_is_one_column_for_every_row() {
        let narrow = vec![vec![(0, 0, 600)], vec![(1, 0, 600)], vec![(2, 0, 600)]];
        assert_eq!(rows(600, &[true, true, true], 100), narrow);
        // Um filho que não cabe na metade também
        assert_eq!(rows(800, &[true, true], 500).len(), 2);
    }
}
