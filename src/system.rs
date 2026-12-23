//! Ce que Linux et Windows font chacun à leur façon, sous un même nom.

use std::path::PathBuf;
use std::process::Command;

/// Programme en ligne de commande dont on lit la réponse.
pub fn quiet(program: &str) -> Command {
    #[cfg(windows)]
    return crate::windows::quiet(program);
    #[cfg(unix)]
    Command::new(program)
}

/// Programme qui survit à l'application et au terminal qui l'a lancée.
pub fn detached(program: impl AsRef<std::ffi::OsStr>) -> Command {
    #[cfg(windows)]
    return crate::windows::detached(program);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt as _;
        let mut command = Command::new(program);
        // SAFETY: `setsid` est sans danger entre `fork` et `exec`.
        unsafe {
            command.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
        command
    }
}

/// Dossier personnel de l'utilisateur.
pub fn home() -> Option<PathBuf> {
    let variable = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(variable)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// Langue de la session, comme `fr_FR` ou `fr-FR`.
pub fn language() -> Option<String> {
    #[cfg(windows)]
    return crate::windows::language();
    #[cfg(unix)]
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|value| !value.is_empty())
}

/// Jour, mois, heure et minute d'un instant, à l'heure de la machine.
pub fn local_time(seconds: i64) -> Option<[i32; 4]> {
    let time = seconds as libc::time_t;
    // SAFETY: `tm` est un simple agrégat d'entiers, rempli par le système.
    let mut parts: libc::tm = unsafe { std::mem::zeroed() };
    #[cfg(unix)]
    let done = !unsafe { libc::localtime_r(&raw const time, &raw mut parts) }.is_null();
    #[cfg(windows)]
    let done = unsafe { libc::localtime_s(&raw mut parts, &raw const time) } == 0;
    done.then_some([parts.tm_mday, parts.tm_mon + 1, parts.tm_hour, parts.tm_min])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_date_is_read_in_local_time() {
        // 15 juin 2026 à midi, temps universel : le même jour partout.
        let [day, month, hour, minute] = local_time(1_781_524_800).unwrap();
        assert!((14..=16).contains(&day) && month == 6);
        assert!((0..24).contains(&hour) && (0..60).contains(&minute));
    }

    #[test]
    fn a_quiet_program_gives_its_answer() {
        let output = if cfg!(windows) {
            quiet("cmd").args(["/c", "echo", "oui"]).output()
        } else {
            quiet("echo").arg("oui").output()
        };
        assert!(String::from_utf8_lossy(&output.unwrap().stdout).starts_with("oui"));
    }
}
