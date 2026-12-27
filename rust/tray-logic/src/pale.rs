//! Os ícones de um programa que são quase brancos (feitos para uma barra escura): num fundo claro eles sumiriam.

/// Abaixo disto o pixel quase não se vê (a franja do antisserrilhado).
const VISIBLE: u8 = 64;
/// Cinza claro: cada canal de LIGHT para cima, com pouca diferença entre eles.
const LIGHT: u8 = 170;
const GREY: u8 = 40;

/// Se de cada 20 pixels à vista ao menos 19 são brancos ou cinza claro. `data` é RGBA (`alpha`) ou RGB, com `stride`
/// bytes por linha.
pub fn is_pale(data: &[u8], width: i32, height: i32, stride: usize, alpha: bool) -> bool {
    let step = if alpha { 4 } else { 3 };
    let row = usize::try_from(width).unwrap_or(0).saturating_mul(step);
    let (mut seen, mut pale) = (0usize, 0usize);
    for line in data.chunks(stride.max(1)).take(usize::try_from(height).unwrap_or(0)) {
        for pixel in line[..row.min(line.len())].chunks_exact(step) {
            if alpha && pixel[3] < VISIBLE {
                continue;
            }
            let (low, high) = (pixel[0].min(pixel[1]).min(pixel[2]), pixel[0].max(pixel[1]).max(pixel[2]));
            seen += 1;
            pale += usize::from(low >= LIGHT && high - low <= GREY);
        }
    }
    seen > 0 && pale * 20 >= seen * 19
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Uma imagem RGBA de uma linha, um pixel por item.
    fn pale_of(pixels: &[[u8; 4]]) -> bool {
        is_pale(&pixels.concat(), pixels.len() as i32, 1, pixels.len() * 4, true)
    }

    #[test]
    fn a_white_shape_on_nothing_is_pale() {
        assert!(pale_of(&[[255, 255, 255, 255], [0, 0, 0, 0], [220, 223, 228, 180]]));
    }

    #[test]
    fn colors_and_dark_greys_are_not() {
        assert!(!pale_of(&[[255, 255, 255, 255], [220, 40, 40, 255]]));
        assert!(!pale_of(&[[60, 60, 64, 255]]));
        assert!(!pale_of(&[[255, 230, 120, 255]]), "amarelo claro tem cor");
    }

    #[test]
    fn a_nearly_invisible_fringe_does_not_count() {
        assert!(pale_of(&[[250, 250, 250, 255], [0, 0, 0, 20]]));
    }

    #[test]
    fn nothing_visible_is_not_pale() {
        assert!(!pale_of(&[[255, 255, 255, 0]]));
        assert!(!pale_of(&[]));
    }

    #[test]
    fn without_alpha_and_with_padding_at_the_end_of_a_row() {
        // RGB, 1x2, a linha com um byte de enchimento; a última pode vir sem ele
        assert!(is_pale(&[255, 255, 255, 0, 240, 240, 240], 1, 2, 4, false));
        assert!(!is_pale(&[255, 255, 255, 0, 10, 10, 10], 1, 2, 4, false));
    }
}
