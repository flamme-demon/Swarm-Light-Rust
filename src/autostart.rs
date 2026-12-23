//! Démarrage avec la session. Linux : un fichier du dossier personnel, que tous
//! les bureaux courants lisent. Windows : la liste de démarrage du compte. Aucun
//! droit d'administrateur dans les deux cas.

use std::path::PathBuf;

/// Programme en cours. Linux ajoute « (deleted) » à son chemin quand une mise à
/// jour vient de le remplacer.
pub fn program() -> std::io::Result<PathBuf> {
    let path = std::env::current_exe()?;
    let text = path.to_string_lossy();
    Ok(text
        .strip_suffix(" (deleted)")
        .map_or(path.clone(), PathBuf::from))
}

#[cfg(unix)]
pub use linux::{enabled, repair, set};

#[cfg(windows)]
pub use registry::{enabled, repair, set};

#[cfg(windows)]
mod registry {
    use std::path::Path;

    use super::program;
    use crate::link::{Error, Result};
    use crate::windows::{set_startup, startup};

    fn command(program: &Path) -> String {
        format!("\"{}\" veille", program.display())
    }

    /// Programme nommé par une commande de démarrage.
    fn target(command: &str) -> Option<&Path> {
        let (path, _) = command.strip_prefix('"')?.split_once('"')?;
        Some(Path::new(path))
    }

    /// Vrai si la session lance l'application sans fenêtre.
    pub fn enabled() -> bool {
        startup().is_some()
    }

    /// Active ou retire le démarrage avec la session.
    pub fn set(on: bool) -> Result<()> {
        let program = program().map_err(|error| Error::File(error.to_string()))?;
        set_startup(on.then(|| command(&program)).as_deref())
    }

    /// Suit le programme s'il a changé de place.
    pub fn repair() -> Result<()> {
        let gone = startup()
            .and_then(|command| Some(!target(&command)?.exists()))
            .unwrap_or(false);
        if gone { set(true) } else { Ok(()) }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_program_is_found_back_in_its_command() {
            let program = Path::new(r"C:\Dossier é\app.exe");
            let line = command(program);
            assert_eq!(line, r#""C:\Dossier é\app.exe" veille"#);
            assert_eq!(target(&line), Some(program));
            assert_eq!(target("app.exe veille"), None);
        }
    }
}

#[cfg(unix)]
mod linux {
    use std::path::{Path, PathBuf};

    use super::program;
    use crate::link::{Error, Result};

    const NAME: &str = "peripheriques-linux.desktop";

    /// Dossier lu par la session à son ouverture.
    fn folder() -> Result<PathBuf> {
        let variable = |name| std::env::var_os(name).filter(|value| !value.is_empty());
        variable("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| Some(PathBuf::from(variable("HOME")?).join(".config")))
            .map(|config| config.join("autostart"))
            .ok_or_else(|| Error::File("dossier personnel introuvable".into()))
    }

    /// Vrai si la session lance l'application sans fenêtre.
    pub fn enabled() -> bool {
        folder().is_ok_and(|folder| enabled_in(&folder))
    }

    /// Active ou retire le démarrage avec la session.
    pub fn set(on: bool) -> Result<()> {
        let program = program().map_err(|error| Error::File(error.to_string()))?;
        set_in(&folder()?, &program, on)
    }

    /// Suit le programme s'il a changé de place.
    pub fn repair() -> Result<()> {
        let folder = folder()?;
        let gone = target(&folder).is_some_and(|program| !program.exists());
        if gone && enabled_in(&folder) {
            return set(true);
        }
        Ok(())
    }

    fn value(folder: &Path, key: &str) -> Option<String> {
        let text = std::fs::read_to_string(folder.join(NAME)).ok()?;
        let line = text.lines().find_map(|line| line.strip_prefix(key))?;
        Some(line.strip_prefix('=')?.to_string())
    }

    fn target(folder: &Path) -> Option<PathBuf> {
        value(folder, "TryExec").map(|path| PathBuf::from(path.replace("\\\\", "\\")))
    }

    /// Les bureaux coupent une entrée sans l'effacer, chacun avec sa ligne.
    fn enabled_in(folder: &Path) -> bool {
        folder.join(NAME).is_file()
            && value(folder, "Hidden").as_deref() != Some("true")
            && value(folder, "X-GNOME-Autostart-enabled").as_deref() != Some("false")
    }

    fn set_in(folder: &Path, program: &Path, on: bool) -> Result<()> {
        let failed = |error: std::io::Error| Error::File(error.to_string());
        let path = folder.join(NAME);
        if on {
            std::fs::create_dir_all(folder).map_err(failed)?;
            return std::fs::write(path, entry(program)).map_err(failed);
        }
        match std::fs::remove_file(path) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(failed(error)),
            _ => Ok(()),
        }
    }

    fn entry(program: &Path) -> String {
        let path = program.to_string_lossy();
        // Deux protections de suite : celle de la commande, puis celle du fichier.
        let mut quoted = String::new();
        for c in path.chars() {
            match c {
                '"' | '`' | '$' | '\\' => quoted.extend(['\\', c]),
                '%' => quoted.push_str("%%"),
                c => quoted.push(c),
            }
        }
        let quoted = quoted.replace('\\', "\\\\");
        let plain = path.replace('\\', "\\\\");
        format!(
            "[Desktop Entry]\n\
         Type=Application\n\
         Name=Périphériques\n\
         Comment=Touches, effets et sons du clavier et de la souris\n\
         Exec=\"{quoted}\" veille\n\
         TryExec={plain}\n\
         Icon=input-keyboard\n\
         Terminal=false\n\
         X-GNOME-Autostart-enabled=true\n"
        )
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn place(name: &str) -> PathBuf {
            let name = format!("peripheriques-demarrage-{name}-{}", std::process::id());
            std::env::temp_dir().join(name)
        }

        #[test]
        fn it_can_be_turned_on_and_off() {
            let folder = place("choix");
            assert!(!enabled_in(&folder));
            set_in(&folder, Path::new("/opt/p/app"), true).unwrap();
            assert!(enabled_in(&folder));
            assert_eq!(target(&folder), Some("/opt/p/app".into()));
            set_in(&folder, Path::new("/opt/p/app"), false).unwrap();
            assert!(!enabled_in(&folder));
            // Retirer deux fois ne se plaint pas.
            set_in(&folder, Path::new("/opt/p/app"), false).unwrap();
            std::fs::remove_dir(&folder).unwrap();
        }

        #[test]
        fn a_desktop_may_turn_it_off_its_own_way() {
            let folder = place("bureau");
            let program = Path::new("/opt/app");
            set_in(&folder, program, true).unwrap();
            for line in ["Hidden=true", "X-GNOME-Autostart-enabled=false"] {
                let text = entry(program).replace("X-GNOME-Autostart-enabled=true", line);
                std::fs::write(folder.join(NAME), text).unwrap();
                assert!(!enabled_in(&folder), "{line}");
            }
            std::fs::remove_dir_all(&folder).unwrap();
        }

        #[test]
        fn odd_folder_names_survive() {
            let program = "/home/a b/50% \"$x\"\\y/app";
            let text = entry(Path::new(program));
            let app = crate::apps::from_text(&text).unwrap();
            assert_eq!(app.commands(), [[program, "veille"]]);
            assert!(text.contains("\nTryExec=/home/a b/50% \"$x\"\\\\y/app\n"));
        }
    }
}
