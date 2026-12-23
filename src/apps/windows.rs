//! Applications de Windows, d'après les raccourcis du menu Démarrer.
//!
//! Une touche retient la place du raccourci dans ce menu. Windows ouvre
//! lui-même les applications par défaut avec les touches multimédias.

use std::collections::HashSet;
use std::path::Path;

use super::{App, DefaultApp};
use crate::keys::fold;
use crate::windows::{open, shortcuts};

/// Vrai si une cible désigne une application de la liste.
pub fn is_app(target: &str) -> bool {
    target.to_ascii_lowercase().ends_with(".lnk") && !Path::new(target).is_absolute()
}

fn app(id: String, path: &Path) -> Option<App> {
    let name = path.file_stem()?.to_string_lossy().into_owned();
    Some(App {
        words: fold(&name),
        icon: None,
        command: open(&path.to_string_lossy()),
        folder: None,
        terminal: false,
        roles: Vec::new(),
        id,
        name,
    })
}

/// Applications à proposer, par ordre alphabétique.
pub fn installed(_language: &str) -> Vec<App> {
    let mut apps = all();
    let mut kept = HashSet::new();
    // Le même raccourci existe souvent pour l'utilisateur et pour tous.
    apps.retain(|app| kept.insert(app.id.to_lowercase()));
    apps.sort_by_cached_key(|app| fold(&app.name));
    apps
}

pub fn all() -> Vec<App> {
    shortcuts()
        .into_iter()
        .filter_map(|(id, path)| app(id, &path))
        .collect()
}

/// Retrouve une application au moment de l'ouvrir.
pub fn find(target: &str) -> Option<App> {
    all()
        .into_iter()
        .find(|app| app.id.eq_ignore_ascii_case(target))
}

pub const fn choose(_role: DefaultApp, _apps: &[App]) -> Option<&App> {
    None
}

pub const fn opened_by_desktop(_app: DefaultApp) -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shortcut_becomes_an_application() {
        let path = Path::new(r"C:\Menu\Jeux\Mon Jeu.lnk");
        let game = app(r"Jeux\Mon Jeu.lnk".into(), path).unwrap();
        assert_eq!(game.name, "Mon Jeu");
        assert_eq!(
            game.commands(),
            [["explorer.exe", r"C:\Menu\Jeux\Mon Jeu.lnk"]]
        );
        assert!(is_app(&game.id));
        assert!(!is_app(r"C:\Menu\Jeux\Mon Jeu.lnk") && !is_app("steam -applaunch 730"));
    }

    #[test]
    fn every_listed_application_can_be_found_again() {
        for app in installed("fr").iter().take(3) {
            assert_eq!(find(&app.id).unwrap().name, app.name);
        }
    }
}
