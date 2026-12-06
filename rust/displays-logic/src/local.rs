//! As linhas `output` que o usuário escreveu no 99-local.conf (`swaydesk_common::sway_conf::USER_FILE`). O Sway
//! o lê por último, então no login elas vencem o 90-displays.conf; o serviço de perfis as aplica de novo depois de
//! cada perfil, para que também vençam no reload e ao plugar um monitor (a decisão do usuário, 04/12: o que está
//! escrito à mão vale mais que o app).
use std::path::PathBuf;

use swaydesk_common::sway_conf;

/// O 99-local.conf do usuário.
pub fn path() -> PathBuf {
    sway_conf::config_d_file(sway_conf::USER_FILE)
}

/// Os subcomandos do `output` que mudam o layout (os que o perfil também aplica). O resto (o papel de parede,
/// o `power` do apagar por inatividade, o `toggle`, que inverteria a cada vez) não é aplicado de novo.
const LAYOUT: [&str; 11] = [
    "mode",
    "resolution",
    "res",
    "position",
    "pos",
    "scale",
    "transform",
    "enable",
    "disable",
    "adaptive_sync",
    "allow_tearing",
];

/// Uma linha `output` de layout do usuário: o número dela (a partir de 1), o critério e o resto da linha.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalLine {
    pub line: usize,
    pub criteria: String,
    pub args: String,
}

/// Cabe num comando do swaymsg sem virar outro? ";" e "," separam comandos, "$" é variável (que o swaymsg não
/// conhece), e as aspas e a barra invertida mudariam o critério.
fn plain(text: &str) -> bool {
    !text.is_empty() && !text.chars().any(|c| c.is_control() || matches!(c, '"' | '\\' | '$' | ';' | ','))
}

/// As linhas de layout do texto, na ordem do arquivo. Uma que não caberia num comando fica de fora.
pub fn layout_lines(text: &str) -> Vec<LocalLine> {
    let mut out = Vec::new();
    for (criteria, lines) in sway_conf::numbered_blocks(text, "output") {
        if !plain(&criteria) {
            continue;
        }
        for (line, args) in lines {
            let first = args.split_whitespace().next().unwrap_or("");
            if LAYOUT.contains(&first) && plain(&args) {
                out.push(LocalLine { line, criteria: criteria.clone(), args });
            }
        }
    }
    out
}

/// Com a tampa fechada, uma linha que liga (`enable`) a tela interna, pela porta, pela identidade (`internal`: as
/// das saídas internas conectadas) ou pelo `*`, fica de fora: o perfil acabou de apagá-la, e ela voltaria a acender
/// embaixo da tampa. Com a tampa aberta, todas valem.
pub fn with_lid(lines: Vec<LocalLine>, lid_closed: bool, internal: &[String]) -> Vec<LocalLine> {
    if !lid_closed {
        return lines;
    }
    lines
        .into_iter()
        .filter(|l| {
            let enables = l.args.split_whitespace().any(|w| w == "enable");
            let screen = l.criteria == "*" || crate::outputs::is_internal(&l.criteria) || internal.contains(&l.criteria);
            !(enables && screen)
        })
        .collect()
}

/// Um só comando do swaymsg com as linhas, na ordem do arquivo (a última vale, como no config). O critério vai
/// entre aspas, menos o `*`. Um `output * allow_tearing` vai a cada saída de `names` pelo nome: no Sway 1.10.1, o
/// `*` guardado depois apaga das configs por nome o que ele mesmo define (`supersede_output_config`), menos o
/// `allow_tearing`, que fica com o valor do 90-displays.conf. As outras chaves do `*` já vencem no Sway. O Sway
/// corrigiu isso na 1.11 (f9945d81, "config/output: Fix missing output config supersedes"); o Debian 13 tem a 1.10.1,
/// e nas versões novas mandar pelo nome dá o mesmo resultado.
pub fn commands(lines: &[LocalLine], names: &[String]) -> String {
    let mut out = Vec::new();
    for l in lines {
        if l.criteria == "*" && l.args.split_whitespace().next() == Some("allow_tearing") {
            out.extend(names.iter().map(|name| format!("output \"{name}\" {}", l.args)));
        } else if l.criteria == "*" {
            out.push(format!("output * {}", l.args));
        } else {
            out.push(format!("output \"{}\" {}", l.criteria, l.args));
        }
    }
    out.join("; ")
}

/// As linhas (a partir de 1) que valem para uma das saídas: pelo nome da porta, pela identidade ("Fabricante
/// Modelo Serial") ou pelo `*`.
pub fn lines_for(lines: &[LocalLine], names: &[(String, String)]) -> Vec<usize> {
    lines
        .iter()
        .filter(|l| l.criteria == "*" || names.iter().any(|(port, identity)| &l.criteria == port || &l.criteria == identity))
        .map(|l| l.line)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOCAL: &str = "# my screens\n\
                         output DSI-1 scale 1.5\n\
                         output \"Dell Inc. U2720Q 7\" {\n    pos 1920 0\n    bg ~/w.png fill\n}\n\
                         output * bg ~/w.png fill\n\
                         output HDMI-A-1 power off\n\
                         output DP-1 toggle\n\
                         output DP-2 pos $x 0\n\
                         output DP-3 mode 1920x1080; exec foot\n\
                         output * adaptive_sync on\n\
                         input * xkb_layout br\n";

    #[test]
    fn only_the_layout_lines_count() {
        let lines = layout_lines(LOCAL);
        let numbers: Vec<usize> = lines.iter().map(|l| l.line).collect();
        assert_eq!(numbers, vec![2, 4, 12], "no wallpaper, power, toggle, variable or a second command");
        assert_eq!(lines[1], LocalLine { line: 4, criteria: "Dell Inc. U2720Q 7".into(), args: "pos 1920 0".into() });
    }

    #[test]
    fn the_tearing_switch_of_displays_counts_too() {
        // O Telas grava adaptive_sync e allow_tearing por monitor: uma linha à mão de cada um vence o app
        let lines = layout_lines("output DP-1 allow_tearing yes\noutput DP-1 adaptive_sync off\n");
        let args: Vec<&str> = lines.iter().map(|l| l.args.as_str()).collect();
        assert_eq!(args, vec!["allow_tearing yes", "adaptive_sync off"]);
    }

    #[test]
    fn the_commands_keep_the_file_order() {
        assert_eq!(
            commands(&layout_lines(LOCAL), &["DSI-1".to_string()]),
            "output \"DSI-1\" scale 1.5; output \"Dell Inc. U2720Q 7\" pos 1920 0; output * adaptive_sync on"
        );
        assert_eq!(commands(&[], &[]), "");
    }

    #[test]
    fn a_wildcard_tearing_line_goes_to_each_screen_by_name() {
        // O Sway 1.10.1 (antes da 1.11) não deixa um `output * allow_tearing` vencer o allow_tearing do
        // 90-displays.conf: por isso, a cada saída pelo nome. As outras chaves do `*` vencem no próprio Sway e seguem
        // como estão
        let lines = layout_lines("output * allow_tearing yes\noutput * scale 2\noutput DP-1 allow_tearing no\n");
        let names = ["DP-1".to_string(), "HDMI-A-1".to_string()];
        assert_eq!(
            commands(&lines, &names),
            "output \"DP-1\" allow_tearing yes; output \"HDMI-A-1\" allow_tearing yes; output * scale 2; \
             output \"DP-1\" allow_tearing no"
        );
        assert_eq!(commands(&lines[..1], &[]), "", "no screen, nothing to send");
    }

    #[test]
    fn a_closed_lid_keeps_the_internal_screen_off() {
        let lines = layout_lines("output eDP-2 enable scale 2\noutput * enable\noutput HDMI-A-1 enable\noutput eDP-2 scale 2\n\
                                  output \"BOE 0x0BCA Unknown\" enable\n");
        let internal = ["BOE 0x0BCA Unknown".to_string()];
        let kept = |closed| with_lid(lines.clone(), closed, &internal).iter().map(|l| l.line).collect::<Vec<_>>();
        assert_eq!(kept(false), vec![1, 2, 3, 4, 5]);
        assert_eq!(kept(true), vec![3, 4], "no enable of the internal screen (by port or identity) or of every screen");
    }

    #[test]
    fn the_lines_of_a_screen_by_port_identity_or_star() {
        let lines = layout_lines(LOCAL);
        let dell = [("DP-4".to_string(), "Dell Inc. U2720Q 7".to_string())];
        assert_eq!(lines_for(&lines, &dell), vec![4, 12]);
        let laptop = [("DSI-1".to_string(), "BOE 0x0BCA Unknown".to_string())];
        assert_eq!(lines_for(&lines, &laptop), vec![2, 12]);
        assert!(lines_for(&layout_lines("output DSI-1 scale 2\n"), &dell).is_empty());
    }
}
