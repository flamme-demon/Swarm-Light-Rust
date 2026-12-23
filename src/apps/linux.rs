//! Applications d'un bureau Linux, d'après leurs fichiers `.desktop`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use super::{App, DefaultApp};
use crate::keys::fold;

/// Numéro de la même touche pour Qt, donc pour KDE.
const fn qt_key(app: DefaultApp) -> u32 {
    match app {
        DefaultApp::Browser => 0x0100_00bb,
        DefaultApp::Mail => 0x0100_00a0,
        DefaultApp::Files => 0x0100_00d5,
        DefaultApp::Calculator => 0x0100_00cb,
    }
}

/// Ce que l'on ouvre avec elle, et sa catégorie dans les menus.
const fn duty(app: DefaultApp) -> (Option<&'static str>, &'static str) {
    match app {
        DefaultApp::Browser => (Some("x-scheme-handler/https"), "WebBrowser"),
        DefaultApp::Mail => (Some("x-scheme-handler/mailto"), "Email"),
        DefaultApp::Files => (Some("inode/directory"), "FileManager"),
        DefaultApp::Calculator => (None, "Calculator"),
    }
}

/// Le choix fait dans le bureau, sinon la première qui tient ce rôle.
pub fn choose(role: DefaultApp, apps: &[App]) -> Option<&App> {
    let wanted = duty(role).0.map(preferred).unwrap_or_default();
    wanted
        .iter()
        .find_map(|id| apps.iter().find(|app| app.id == *id))
        .or_else(|| {
            // Toujours la même, quel que soit l'ordre de lecture du disque.
            let able = apps.iter().filter(|app| app.roles.contains(&role));
            able.min_by_key(|app| &app.id)
        })
}

/// Vrai si le bureau réagit déjà à cette touche.
pub fn opened_by_desktop(app: DefaultApp) -> bool {
    let desktops = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    if !desktops.split(':').any(|name| name == "KDE") {
        return desktops.split(':').any(|name| REACTIVE.contains(&name));
    }
    let key = qt_key(app).to_string();
    let answer = setting(
        "gdbus",
        &[
            "call",
            "--session",
            "--dest",
            "org.kde.kglobalaccel",
            "--object-path",
            "/kglobalaccel",
            "--method",
            "org.kde.KGlobalAccel.getGlobalShortcutsByKey",
            &key,
        ],
    );
    // `gdbus` n'écrit le type que devant une liste vide.
    answer.is_some_and(|answer| !answer.starts_with("(@a"))
}

/// Bureaux qui ouvrent d'eux-mêmes les applications par défaut.
const REACTIVE: [&str; 8] = [
    "GNOME",
    "Unity",
    "X-Cinnamon",
    "MATE",
    "XFCE",
    "Budgie",
    "Pantheon",
    "COSMIC",
];

/// Applications préférées pour un type, selon les fichiers `mimeapps.list`.
fn preferred(kind: &str) -> Vec<String> {
    let desktops = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let mut names: Vec<String> = desktops
        .split(':')
        .filter(|name| !name.is_empty())
        .map(|name| format!("{}-mimeapps.list", name.to_lowercase()))
        .collect();
    names.push("mimeapps.list".into());
    let home = std::env::var("HOME").unwrap_or_default();
    let mut folders = paths("XDG_CONFIG_HOME", &format!("{home}/.config"));
    folders.extend(paths("XDG_CONFIG_DIRS", "/etc/xdg"));
    folders.extend(data_folders().iter().map(|data| data.join("applications")));
    folders
        .iter()
        .flat_map(|folder| names.iter().map(|name| folder.join(name)))
        .filter_map(|path| std::fs::read_to_string(path).ok())
        .flat_map(|text| defaults_for(&text, kind))
        .collect()
}

fn defaults_for(text: &str, kind: &str) -> Vec<String> {
    let Entry(values) = parse_group(text, "[Default Applications]");
    let list = values.get(kind).map(String::as_str).unwrap_or_default();
    list.split(';')
        .filter(|id| !id.is_empty())
        .map(str::to_string)
        .collect()
}

/// Vrai si une cible désigne une application de la liste.
pub fn is_app(target: &str) -> bool {
    target.ends_with(".desktop") && !target.contains('/')
}

/// Applications à proposer, par ordre alphabétique, avec leur icône.
pub fn installed(language: &str) -> Vec<App> {
    let (mut apps, icons) = scan(language);
    let found = find_icons(&icons);
    for (app, icon) in apps.iter_mut().zip(&icons) {
        app.icon = found.get(icon).cloned();
    }
    let mut kept = HashSet::new();
    apps.retain(|app| kept.insert((app.name.clone(), app.command.clone())));
    apps.sort_by_cached_key(|app| fold(&app.name));
    apps
}

/// Applications montrées par le bureau, sans leur icône.
pub fn all() -> Vec<App> {
    scan("").0
}

/// Applications montrées par le bureau, et le nom de leur icône.
fn scan(language: &str) -> (Vec<App>, Vec<String>) {
    let desktops = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let desktops: Vec<&str> = desktops.split(':').collect();
    let mut seen = HashSet::new();
    let mut apps = Vec::new();
    let mut icons = Vec::new();
    for folder in data_folders() {
        for (id, path) in desktop_files(&folder.join("applications")) {
            // Le premier dossier l'emporte, même pour cacher une application.
            if !seen.insert(id.clone()) {
                continue;
            }
            let Some(entry) = read(&path) else { continue };
            if entry.shown(&desktops)
                && let Some(app) = entry.app(id, &path, language)
            {
                icons.push(entry.get("Icon").unwrap_or_default().to_string());
                apps.push(app);
            }
        }
    }
    (apps, icons)
}

/// Retrouve une application au moment de l'ouvrir.
pub fn find(target: &str) -> Option<App> {
    let path = Path::new(target);
    if path.is_absolute() {
        return read(path)?.app(target.into(), path, "");
    }
    data_folders().into_iter().find_map(|folder| {
        let files = desktop_files(&folder.join("applications"));
        let (id, path) = files.into_iter().find(|(id, _)| id == target)?;
        read(&path)?.app(id, &path, "")
    })
}

/// Dossiers d'une variable, ou ceux de la norme si elle est vide.
fn paths(name: &str, fallback: &str) -> Vec<PathBuf> {
    let value = std::env::var(name).unwrap_or_default();
    let value = if value.is_empty() { fallback } else { &value };
    std::env::split_paths(value).collect()
}

fn data_folders() -> Vec<PathBuf> {
    let home = std::env::var("HOME").unwrap_or_default();
    let mut folders = paths("XDG_DATA_HOME", &format!("{home}/.local/share"));
    folders.extend(paths("XDG_DATA_DIRS", "/usr/local/share:/usr/share"));
    folders
}

/// Identifiant et chemin de chaque fichier ; un sous-dossier devient un tiret.
fn desktop_files(root: &Path) -> Vec<(String, PathBuf)> {
    fn walk(folder: &Path, prefix: &str, depth: u8, files: &mut Vec<(String, PathBuf)>) {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let (path, name) = (entry.path(), entry.file_name());
            let id = format!("{prefix}{}", name.to_string_lossy());
            if path.is_dir() {
                if depth > 0 {
                    walk(&path, &format!("{id}-"), depth - 1, files);
                }
            } else if id.ends_with(".desktop") {
                files.push((id, path));
            }
        }
    }
    let mut files = Vec::new();
    walk(root, "", 5, &mut files);
    files
}

#[cfg(test)]
pub fn from_text(text: &str) -> Option<App> {
    parse(text).app("essai.desktop".into(), Path::new("/essai.desktop"), "fr")
}

/// Groupe `[Desktop Entry]` d'un fichier.
struct Entry(HashMap<String, String>);

fn read(path: &Path) -> Option<Entry> {
    std::fs::read_to_string(path).ok().map(|text| parse(&text))
}

fn parse(text: &str) -> Entry {
    parse_group(text, "[Desktop Entry]")
}

fn parse_group(text: &str, group: &str) -> Entry {
    let mut values = HashMap::new();
    let mut inside = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line == group;
        } else if inside
            && !line.starts_with('#')
            && let Some((key, value)) = line.split_once('=')
        {
            let value = unescape(value.trim_start());
            values.entry(key.trim_end().to_string()).or_insert(value);
        }
    }
    Entry(values)
}

fn unescape(text: &str) -> String {
    let mut clean = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match (c, c == '\\') {
            (_, false) => clean.push(c),
            _ => match chars.next() {
                Some('s') => clean.push(' '),
                Some('n') => clean.push('\n'),
                Some('t') => clean.push('\t'),
                Some('r') => clean.push('\r'),
                Some('\\') | None => clean.push('\\'),
                Some(other) => clean.extend(['\\', other]),
            },
        }
    }
    clean
}

impl Entry {
    fn get(&self, key: &str) -> Option<&str> {
        let value = self.0.get(key)?.as_str();
        (!value.is_empty()).then_some(value)
    }

    fn is(&self, key: &str) -> bool {
        self.get(key) == Some("true")
    }

    fn local(&self, key: &str, language: &str) -> Option<&str> {
        let country = format!("{key}[{language}_{}]", language.to_uppercase());
        self.get(&format!("{key}[{language}]"))
            .or_else(|| self.get(&country))
            .or_else(|| self.get(key))
    }

    /// Vrai si le bureau en place la mettrait dans son menu.
    fn shown(&self, desktops: &[&str]) -> bool {
        let names = |key: &str| {
            let list = self.get(key)?;
            Some(list.split(';').any(|name| desktops.contains(&name)))
        };
        !self.is("NoDisplay")
            && !self.is("Hidden")
            && names("OnlyShowIn").unwrap_or(true)
            && !names("NotShowIn").unwrap_or(false)
            && self.get("TryExec").is_none_or(installed_program)
    }

    fn app(&self, id: String, path: &Path, language: &str) -> Option<App> {
        if self.get("Type").is_some_and(|kind| kind != "Application") || self.is("Hidden") {
            return None;
        }
        let name = self.local("Name", language)?.to_string();
        let command = self.command(&name, path)?;
        let program = command.first()?.rsplit('/').next().unwrap_or_default();
        let words = [
            &name,
            self.get("Name").unwrap_or_default(),
            self.local("GenericName", language).unwrap_or_default(),
            self.local("Keywords", language).unwrap_or_default(),
            program,
        ];
        Some(App {
            words: fold(&words.join(" ")),
            icon: None,
            folder: self.get("Path").map(PathBuf::from),
            terminal: self.is("Terminal"),
            roles: self.roles(),
            id,
            name,
            command,
        })
    }

    fn roles(&self) -> Vec<DefaultApp> {
        let categories = self.get("Categories").unwrap_or_default();
        let declares = |app: &DefaultApp| categories.split(';').any(|name| name == duty(*app).1);
        DefaultApp::ALL.into_iter().filter(declares).collect()
    }

    /// Découpe `Exec` et remplit ses codes ; aucun fichier n'est transmis.
    fn command(&self, name: &str, path: &Path) -> Option<Vec<String>> {
        let mut parts = Vec::new();
        for part in split(self.get("Exec")?)? {
            match part.as_str() {
                "%i" => {
                    if let Some(icon) = self.get("Icon") {
                        parts.extend(["--icon".to_string(), icon.to_string()]);
                    }
                    continue;
                }
                "%f" | "%F" | "%u" | "%U" => continue,
                _ => {}
            }
            let mut clean = String::new();
            let mut chars = part.chars();
            while let Some(c) = chars.next() {
                match (c, if c == '%' { chars.next() } else { None }) {
                    ('%', Some('%')) => clean.push('%'),
                    ('%', Some('c')) => clean.push_str(name),
                    ('%', Some('k')) => clean.push_str(&path.to_string_lossy()),
                    ('%', _) => {}
                    _ => clean.push(c),
                }
            }
            parts.push(clean);
        }
        parts
            .first()
            .is_some_and(|p| !p.is_empty())
            .then_some(parts)
    }
}

/// Seuls les guillemets doubles protègent, et `\` n'agit qu'entre eux.
fn split(line: &str) -> Option<Vec<String>> {
    let mut parts = Vec::new();
    let mut current: Option<String> = None;
    let mut quoted = false;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                quoted = !quoted;
                current.get_or_insert_default();
            }
            '\\' if quoted => current.get_or_insert_default().extend(chars.next()),
            c if c.is_whitespace() && !quoted => parts.extend(current.take()),
            c => current.get_or_insert_default().push(c),
        }
    }
    parts.extend(current);
    (!quoted).then_some(parts)
}

fn installed_program(program: &str) -> bool {
    if program.contains('/') {
        return Path::new(program).exists();
    }
    std::env::var_os("PATH").is_some_and(|path| {
        std::env::split_paths(&path).any(|folder| folder.join(program).exists())
    })
}

// --- Icônes ------------------------------------------------------------------

fn setting(program: &str, arguments: &[&str]) -> Option<String> {
    let output = Command::new(program).args(arguments).output().ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    let text = text.trim().trim_matches('\'').to_string();
    (output.status.success() && !text.is_empty()).then_some(text)
}

/// Thème du bureau, puis ceux dont il hérite.
fn themes(roots: &[PathBuf]) -> Vec<PathBuf> {
    let kde = ["--file", "kdeglobals", "--group", "Icons", "--key", "Theme"];
    let gnome = ["get", "org.gnome.desktop.interface", "icon-theme"];
    let mut waiting: Vec<String> = setting("kreadconfig6", &kde)
        .or_else(|| setting("gsettings", &gnome))
        .into_iter()
        .collect();
    waiting.extend(["hicolor", "breeze", "Adwaita"].map(String::from));
    let mut names: Vec<String> = Vec::new();
    while !waiting.is_empty() {
        let name = waiting.remove(0);
        if names.contains(&name) {
            continue;
        }
        let parents = roots.iter().find_map(|root| {
            let text = std::fs::read_to_string(root.join(&name).join("index.theme")).ok()?;
            let line = text
                .lines()
                .find_map(|line| line.strip_prefix("Inherits="))?;
            Some(
                line.split(',')
                    .map(|part| part.trim().to_string())
                    .collect(),
            )
        });
        waiting.splice(0..0, parents.unwrap_or_else(Vec::new));
        names.push(name);
    }
    names
        .iter()
        .flat_map(|name| roots.iter().map(move |root| root.join(name)))
        .filter(|folder| folder.is_dir())
        .collect()
}

/// Écart entre la taille d'un dossier et celle voulue ; `None` s'il ne sert pas.
fn distance(folder: &str) -> Option<u32> {
    const WANTED: u32 = 64;
    if folder == "scalable" {
        return Some(1);
    }
    if folder.contains('@') {
        return None;
    }
    let digits: String = folder.chars().take_while(char::is_ascii_digit).collect();
    let size: u32 = digits.parse().ok()?;
    // Agrandir une petite icône se voit plus que réduire une grande.
    Some(if size < WANTED {
        (WANTED - size) * 8
    } else {
        2 + size - WANTED
    })
}

/// Dossiers d'icônes d'un thème, du plus adapté au moins adapté. Selon le thème,
/// la taille vient avant ou après le genre.
fn icon_folders(theme: &Path) -> Vec<PathBuf> {
    const KINDS: [&str; 6] = [
        "apps",
        "preferences",
        "categories",
        "devices",
        "places",
        "mimetypes",
    ];
    let names = |folder: &Path| -> Vec<String> {
        std::fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect()
    };
    let mut folders = Vec::new();
    for first in names(theme) {
        if !KINDS.contains(&first.as_str()) && distance(&first).is_none() {
            continue;
        }
        for second in names(&theme.join(&first)) {
            let (kind, size) = match KINDS.iter().position(|kind| *kind == first) {
                Some(kind) => (Some(kind), distance(&second)),
                None => (
                    KINDS.iter().position(|kind| *kind == second),
                    distance(&first),
                ),
            };
            if let (Some(kind), Some(size)) = (kind, size) {
                folders.push(((kind, size), theme.join(&first).join(second)));
            }
        }
    }
    folders.sort();
    folders.into_iter().map(|(_, folder)| folder).collect()
}

fn find_icons(names: &[String]) -> HashMap<String, PathBuf> {
    let data = data_folders();
    let roots: Vec<PathBuf> = data.iter().map(|folder| folder.join("icons")).collect();
    let mut folders: Vec<PathBuf> = themes(&roots)
        .iter()
        .flat_map(|theme| icon_folders(theme))
        .collect();
    // Quelques programmes posent leur icône hors de tout thème.
    folders.extend(roots);
    folders.extend(data.iter().map(|folder| folder.join("pixmaps")));
    let mut found = HashMap::new();
    for name in names {
        if name.is_empty() || found.contains_key(name) {
            continue;
        }
        let path = Path::new(name);
        let icon = if path.is_absolute() {
            path.is_file().then(|| path.to_path_buf())
        } else {
            let stem = [".png", ".svg", ".xpm"]
                .iter()
                .find_map(|end| name.strip_suffix(end))
                .unwrap_or(name);
            folders.iter().find_map(|folder| {
                ["svg", "png"]
                    .map(|end| folder.join(format!("{stem}.{end}")))
                    .into_iter()
                    .find(|path| path.is_file())
            })
        };
        if let Some(icon) = icon {
            found.insert(name.clone(), icon);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(text: &str) -> Option<App> {
        parse(text).app("essai.desktop".into(), Path::new("/x/essai.desktop"), "fr")
    }

    #[test]
    fn names_follow_the_language_and_codes_are_filled() {
        let steam = app("[Desktop Entry]\nType=Application\nName=Files\nName[fr]=Fichiers\nKeywords[fr]=dossier;explorer;\nExec=/usr/bin/files %U -console --title %c 100%%\n[Desktop Action New]\nName=Autre\nExec=faux\n").unwrap();
        assert_eq!(steam.name, "Fichiers");
        assert!(steam.words.contains("dossier") && steam.words.contains("files"));
        assert_eq!(
            steam.commands(),
            [["/usr/bin/files", "-console", "--title", "Fichiers", "100%"]]
        );
    }

    #[test]
    fn quotes_and_double_escapes_follow_the_standard() {
        let shell = app(r#"[Desktop Entry]
Name=scrcpy
Exec=/bin/sh -c "\\$SHELL -i -c scrcpy"
"#)
        .unwrap();
        assert_eq!(shell.commands(), [["/bin/sh", "-c", "$SHELL -i -c scrcpy"]]);
        assert!(app("[Desktop Entry]\nName=x\nExec=a \"b\n").is_none());
        assert!(app("[Desktop Entry]\nName=x\n").is_none());
    }

    #[test]
    fn a_terminal_program_opens_in_a_terminal() {
        let htop = app("[Desktop Entry]\nName=htop\nExec=htop\nTerminal=true\n").unwrap();
        assert!(
            htop.commands()
                .contains(&vec!["konsole".into(), "-e".into(), "htop".into()])
        );
    }

    #[test]
    fn hidden_and_foreign_applications_are_left_out() {
        let shown = |line: &str| parse(&format!("[Desktop Entry]\n{line}\n")).shown(&["KDE"]);
        assert!(shown("Name=x"));
        assert!(shown("OnlyShowIn=GNOME;KDE;"));
        for line in [
            "NoDisplay=true",
            "Hidden=true",
            "OnlyShowIn=GNOME;",
            "NotShowIn=KDE;",
            "TryExec=programme-absent-ici",
        ] {
            assert!(!shown(line), "{line}");
        }
    }

    #[test]
    fn large_icons_are_preferred_to_small_ones() {
        let order = ["scalable", "64x64", "128x128", "48", "16x16"].map(distance);
        assert!(order.is_sorted(), "{order:?}");
        assert_eq!(distance("symbolic"), None);
        assert_eq!(distance("32x32@2x"), None);
    }

    #[test]
    fn the_desktop_choice_comes_before_the_category() {
        let list = "[Added Associations]\nx/y=faux.desktop;\n[Default Applications]\nx/y=un.desktop;deux.desktop;\n";
        assert_eq!(defaults_for(list, "x/y"), ["un.desktop", "deux.desktop"]);
        assert!(defaults_for(list, "x/z").is_empty());
        let mail = app("[Desktop Entry]\nName=T\nExec=t\nCategories=Network;Email;\n").unwrap();
        assert_eq!(mail.roles, [DefaultApp::Mail]);
        // Sans choix, l'ordre de lecture ne change pas la réponse.
        let calculator = |id: &str| App {
            id: id.into(),
            roles: vec![DefaultApp::Calculator],
            ..mail.clone()
        };
        let mut two = [calculator("b.desktop"), calculator("a.desktop")];
        for _ in 0..2 {
            let found = choose(DefaultApp::Calculator, &two).unwrap();
            assert_eq!(found.id, "a.desktop");
            two.reverse();
        }
        assert_eq!(
            choose(DefaultApp::Calculator, std::slice::from_ref(&mail)),
            None
        );
    }

    #[test]
    fn a_plain_program_is_not_an_application() {
        assert!(is_app("org.kde.dolphin.desktop"));
        assert!(!is_app("steam -applaunch 730") && !is_app("/x/a.desktop"));
    }
}
