//! A acessibilidade (o AT-SPI) desligada nos programas com um campo de senha: o bloqueio da tela e o agente de
//! senhas do popup de rede, para que o campo de senha fique fora do AT-SPI. Sem o leitor de tela nessas janelas,
//! por ora.
//! Os programas que eles abrem voltam ao valor de antes (o [`restore_in_command`] e os outros, chamados pelos
//! `clean_*` do [`crate::renderer`]).
use gio::prelude::*;
use std::ffi::OsString;
use std::process::Command;
use std::sync::OnceLock;

const VAR: &str = "GTK_A11Y";

/// O valor que o ambiente trazia antes do [`off_for_secret_fields`], se ele foi chamado neste processo.
static BEFORE: OnceLock<Option<OsString>> = OnceLock::new();

/// Desliga o AT-SPI do GTK 4 neste processo (GTK_A11Y=none), mesmo que o ambiente traga outro valor. Chame
/// antes de criar linhas e do gtk4::init e, num programa que se reexecuta com outro nome, depois do reexec.
pub fn off_for_secret_fields() {
    BEFORE.get_or_init(|| std::env::var_os(VAR));
    std::env::set_var(VAR, "none");
}

/// O valor de antes, se este processo desligou o AT-SPI: `Some(None)` quando a variável não existia.
fn before() -> Option<&'static Option<OsString>> {
    BEFORE.get()
}

/// Se este processo desligou o AT-SPI ([`off_for_secret_fields`]).
pub fn is_off() -> bool {
    before().is_some()
}

/// Um `Command` com o GTK_A11Y de antes.
pub fn restore_in_command(command: &mut Command) -> &mut Command {
    match before() {
        Some(Some(value)) => command.env(VAR, value),
        Some(None) => command.env_remove(VAR),
        None => command,
    }
}

/// O contexto de lançamento de apps do Gio com o GTK_A11Y de antes.
pub fn restore_in_launch_context(context: &impl IsA<gio::AppLaunchContext>) {
    match before() {
        Some(Some(value)) => context.setenv(VAR, value),
        Some(None) => context.unsetenv(VAR),
        None => {}
    }
}

/// O `SubprocessLauncher` do Gio com o GTK_A11Y de antes.
pub fn restore_in_subprocess_launcher(launcher: &gio::SubprocessLauncher) {
    match before() {
        Some(Some(value)) => launcher.setenv(VAR, value, true),
        Some(None) => launcher.unsetenv(VAR),
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Um teste só: mexe no ambiente do processo, e os testes rodam em linhas paralelas
    #[test]
    fn off_here_and_back_to_the_old_value_in_the_programs_opened() {
        let mut command = Command::new("true");
        restore_in_command(&mut command);
        assert!(command.get_envs().next().is_none(), "sem o off, nada muda");
        assert!(!is_off());

        std::env::remove_var(VAR);
        off_for_secret_fields();
        assert_eq!(std::env::var(VAR).as_deref(), Ok("none"));
        assert!(is_off());
        let mut command = Command::new("true");
        crate::renderer::clean_command(&mut command);
        assert!(command.get_envs().any(|(k, v)| k == VAR && v.is_none()), "o filho volta a não ter a variável");

        let launcher = gio::SubprocessLauncher::new(gio::SubprocessFlags::NONE);
        crate::renderer::clean_subprocess_launcher(&launcher);
        assert_eq!(launcher.getenv(VAR), None);

        // Vindo do ambiente com outro valor, o processo desliga do mesmo jeito; o primeiro valor é o que volta
        std::env::set_var(VAR, "atspi");
        off_for_secret_fields();
        assert_eq!(std::env::var(VAR).as_deref(), Ok("none"));
        std::env::remove_var(VAR);
    }
}
