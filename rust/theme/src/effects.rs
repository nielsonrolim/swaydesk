//! Os efeitos do SwayFX na página de Aparência (o app Tema e a Central): a versão do SwayFX instalado, que decide se
//! a linha das animações aparece.

/// A versão (maior, menor) da primeira linha do `sway --version` do SwayFX ("swayfx version 0.5.3"). None: não é o
/// SwayFX, ou a versão não se lê.
pub fn parse_swayfx_version(line: &str) -> Option<(u32, u32)> {
    let version = line.strip_prefix("swayfx version ")?;
    let mut parts = version.split(['.', '-', ' ']);
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    Some((major, minor))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_swayfx_version_is_read_from_the_first_line() {
        assert_eq!(parse_swayfx_version("swayfx version 0.5.3"), Some((0, 5)));
        assert_eq!(parse_swayfx_version("swayfx version 0.6"), Some((0, 6)));
        assert_eq!(parse_swayfx_version("swayfx version 0.4.1-git-1234 (branch master)"), Some((0, 4)));
        assert_eq!(parse_swayfx_version("swayfx version 1.0.0"), Some((1, 0)));
        assert_eq!(parse_swayfx_version("swayfx version r123.abc"), None);
        assert_eq!(parse_swayfx_version("sway version 1.10"), None);
        assert_eq!(parse_swayfx_version(""), None);
    }

}
