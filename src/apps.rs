//! Applications installées, et celles que les touches multimédias appellent.
//!
//! Une touche retient l'identifiant de l'application, pas sa commande : une
//! mise à jour qui déplace le programme ne casse rien.

use std::path::PathBuf;

use crate::action::Action;

#[cfg(unix)]
#[path = "apps/linux.rs"]
mod platform;
#[cfg(windows)]
#[path = "apps/windows.rs"]
mod platform;

#[cfg(all(test, unix))]
pub use platform::from_text;
pub use platform::{find, installed, is_app};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    /// Par exemple `firefox.desktop`.
    pub id: String,
    pub name: String,
    /// Nom, genre, mots-clés et programme, prêts pour la recherche.
    pub words: String,
    pub icon: Option<PathBuf>,
    command: Vec<String>,
    folder: Option<PathBuf>,
    terminal: bool,
    /// Rôles que l'application déclare savoir tenir.
    roles: Vec<DefaultApp>,
}

/// Application par défaut qu'une touche appelle sans la nommer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DefaultApp {
    Browser,
    Mail,
    Files,
    Calculator,
}

impl DefaultApp {
    pub const ALL: [Self; 4] = [Self::Browser, Self::Mail, Self::Files, Self::Calculator];

    pub fn from_action(action: Action) -> Option<Self> {
        Self::ALL.into_iter().find(|app| app.action() == action)
    }

    /// Fonction du catalogue que l'appareil envoie comme touche multimédia.
    pub const fn action(self) -> Action {
        Action::from_code(match self {
            Self::Browser => 0x0309,
            Self::Mail => 0x0312,
            Self::Files => 0x0310,
            Self::Calculator => 0x0311,
        })
    }

    /// Code de la norme HID pour cette touche.
    pub fn from_usage(usage: u16) -> Option<Self> {
        Self::ALL.into_iter().find(|app| app.usage() == usage)
    }

    const fn usage(self) -> u16 {
        match self {
            Self::Browser => 0x0196,
            Self::Mail => 0x018a,
            Self::Files => 0x0194,
            Self::Calculator => 0x0192,
        }
    }

    /// Le choix fait dans le système, sinon la première qui tient ce rôle.
    pub fn choose(self, apps: &[App]) -> Option<&App> {
        platform::choose(self, apps)
    }

    /// L'application à ouvrir maintenant.
    pub fn find(self) -> Option<App> {
        self.choose(&platform::all()).cloned()
    }

    /// Vrai si le bureau réagit déjà à cette touche : l'ouvrir aussi la
    /// lancerait deux fois.
    pub fn opened_by_desktop(self) -> bool {
        platform::opened_by_desktop(self)
    }
}

impl App {
    /// Commandes à essayer dans l'ordre.
    pub fn commands(&self) -> Vec<Vec<String>> {
        let mut command = self.command.clone();
        if let Some(folder) = self.folder.as_ref().filter(|folder| folder.is_dir()) {
            let start = format!("--chdir={}", folder.display());
            command.splice(0..0, ["env".to_string(), start]);
        }
        if !self.terminal {
            return vec![command];
        }
        [
            &["xdg-terminal-exec"][..],
            &["konsole", "-e"],
            &["gnome-terminal", "--"],
            &["xterm", "-e"],
        ]
        .into_iter()
        .map(|terminal| {
            let terminal = terminal.iter().map(|part| (*part).to_string());
            terminal.chain(command.iter().cloned()).collect()
        })
        .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_applications_match_the_catalogue() {
        for app in DefaultApp::ALL {
            assert!(app.action().entry().is_some(), "{app:?}");
            assert_eq!(DefaultApp::from_action(app.action()), Some(app));
            assert_eq!(DefaultApp::from_usage(app.usage()), Some(app));
        }
        // Volume + ne concerne personne ici.
        assert_eq!(DefaultApp::from_usage(0x00e9), None);
    }
}
