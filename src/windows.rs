//! Ce que l'application demande à Windows : programmes, sons, démarrage.

pub mod typing;

use std::collections::HashSet;
use std::os::windows::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_FILE_NOT_FOUND, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Globalization::GetUserDefaultLocaleName;
use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_FILENAME, SND_NODEFAULT};
use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows_sys::Win32::System::Threading::{
    CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW, DETACHED_PROCESS,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayout;

use crate::link::{Error, Result, invalid};

/// Texte pour Windows, fini par zéro.
pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Textes d'une liste séparée par des zéros et finie par un texte vide.
pub fn words(buffer: &[u16]) -> Vec<String> {
    buffer
        .split(|unit| *unit == 0)
        .take_while(|word| !word.is_empty())
        .map(String::from_utf16_lossy)
        .collect()
}

/// Dossier personnel de l'application.
pub fn data_folder() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from)?;
    base.is_absolute().then(|| base.join("Peripheriques"))
}

/// Rend la ligne de commande visible : sans cela, un programme à fenêtre n'écrit
/// rien dans la console qui l'a lancé.
pub fn attach_console() {
    // SAFETY: aucun pointeur. L'échec veut dire qu'il n'y a pas de console.
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

/// Langue choisie dans Windows, comme `fr-FR`.
pub fn language() -> Option<String> {
    let mut buffer = [0u16; 85];
    // SAFETY: la longueur est celle du tampon.
    let len = unsafe { GetUserDefaultLocaleName(buffer.as_mut_ptr(), buffer.len() as i32) };
    (len > 0).then(|| words(&buffer).into_iter().next())?
}

/// Disposition du clavier dans Windows, nommée comme sous Linux.
pub fn keyboard_layout() -> Option<&'static str> {
    // SAFETY: zéro désigne le fil en cours.
    let layout = unsafe { GetKeyboardLayout(0) } as usize & 0xffff;
    layout_name(layout as u16)
}

/// Le pays compte pour les langues qui ont plusieurs claviers.
const fn layout_name(language: u16) -> Option<&'static str> {
    Some(match (language & 0x3ff, language >> 10) {
        (0x0c, 2) => "be",
        (0x07 | 0x0c | 0x10, 4) | (0x07 | 0x10, 2) => "ch",
        (0x0c, 1) => "fr",
        (0x09, 2) => "gb",
        (0x09, _) | (0x0c, 3) => "us",
        (0x07, _) => "de",
        (0x0a, _) => "es",
        (0x10, _) => "it",
        (0x06 | 0x0b | 0x14 | 0x1d, _) => "se",
        _ => return None,
    })
}

/// Programme en ligne de commande, sans fenêtre noire qui clignote.
pub fn quiet(program: &str) -> Command {
    let mut command = Command::new(program);
    command.creation_flags(CREATE_NO_WINDOW);
    command
}

/// Programme qui survit à l'application et à la console qui l'a lancée.
pub fn detached(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut command = Command::new(program);
    command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    command
}

/// Noms des programmes en cours d'exécution, en minuscules.
pub fn running_programs() -> HashSet<String> {
    let mut found = HashSet::new();
    // SAFETY: la structure annonce sa taille, et la photo est refermée.
    unsafe {
        let photo = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if photo == INVALID_HANDLE_VALUE {
            return found;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(photo, &raw mut entry);
        while more != 0 {
            found.extend(words(&entry.szExeFile).first().map(|n| n.to_lowercase()));
            more = Process32NextW(photo, &raw mut entry);
        }
        CloseHandle(photo);
    }
    found
}

/// Joue un fichier WAV sans attendre sa fin ; il remplace celui qui jouait.
pub fn play(path: &Path) -> Result<()> {
    let name = wide(&path.to_string_lossy());
    // SAFETY: `name` finit par zéro ; Windows le copie avant de rendre la main.
    let started = unsafe {
        PlaySoundW(
            name.as_ptr(),
            null_mut(),
            SND_FILENAME | SND_ASYNC | SND_NODEFAULT,
        )
    };
    if started != 0 {
        Ok(())
    } else {
        invalid("Windows n’a pas pu jouer le son")
    }
}

// --- Démarrage avec la session -------------------------------------------------

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_NAME: &str = "Peripheriques";

fn registry(code: u32) -> Result<()> {
    match code {
        0 => Ok(()),
        code => Err(Error::File(
            std::io::Error::from_raw_os_error(code as i32).to_string(),
        )),
    }
}

/// Commande lancée à l'ouverture de la session, s'il y en a une.
pub fn startup() -> Option<String> {
    startup_at(RUN)
}

pub fn set_startup(command: Option<&str>) -> Result<()> {
    set_startup_at(RUN, command)
}

fn startup_at(key: &str) -> Option<String> {
    let (key, name) = (wide(key), wide(RUN_NAME));
    let mut buffer = [0u16; 1024];
    let mut size = size_of_val(&buffer) as u32;
    // SAFETY: les noms finissent par zéro et `size` est celle du tampon.
    let code = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            buffer.as_mut_ptr().cast(),
            &raw mut size,
        )
    };
    (code == 0).then(|| words(&buffer).into_iter().next())?
}

fn set_startup_at(key: &str, command: Option<&str>) -> Result<()> {
    let (key, name) = (wide(key), wide(RUN_NAME));
    let Some(command) = command else {
        // SAFETY: les deux noms finissent par zéro.
        let code = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) };
        return registry(if code == ERROR_FILE_NOT_FOUND {
            0
        } else {
            code
        });
    };
    let command = wide(command);
    // SAFETY: la taille, en octets, est celle du texte avec son zéro.
    registry(unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            REG_SZ,
            command.as_ptr().cast(),
            size_of_val(command.as_slice()) as u32,
        )
    })
}

// --- Fonctions des touches -----------------------------------------------------

/// Ouvre un fichier, un dossier ou une adresse avec le programme prévu.
pub fn open(target: &str) -> Vec<String> {
    if target.contains("://") {
        // L'explorateur coupe les adresses qui portent plusieurs paramètres.
        return ["rundll32.exe", "url.dll,FileProtocolHandler", target]
            .map(String::from)
            .into();
    }
    vec!["explorer.exe".into(), target.into()]
}

/// Commande Windows d'une fonction logicielle, dans l'ordre de Swarm.
pub fn commands(code: u8) -> Option<Vec<String>> {
    let line = match code {
        0x09 => "explorer.exe shell:Desktop",
        0x0a => "explorer.exe shell:Profile",
        0x0b => "explorer.exe shell:Fonts",
        0x0c => "explorer.exe shell:Personal",
        0x0d => "explorer.exe shell:Downloads",
        0x0e => "explorer.exe shell:My Music",
        0x0f => "explorer.exe shell:My Pictures",
        0x10 => "explorer.exe shell:NetworkPlacesFolder",
        0x11 => "explorer.exe ms-settings:printers",
        0x12 | 0x28 => "explorer.exe ms-settings:about",
        0x23 => "shutdown.exe /h",
        0x24 => "shutdown.exe /r /t 0",
        0x25 => "rundll32.exe user32.dll,LockWorkStation",
        0x26 => "shutdown.exe /l",
        0x27 | 0x2f => "control.exe",
        0x29 | 0x33 => "taskmgr.exe",
        0x2a => "explorer.exe ms-settings:display",
        0x2b => "explorer.exe ms-settings:lockscreen",
        0x2c => "explorer.exe ms-settings:themes",
        0x2d => "explorer.exe ms-settings:dateandtime",
        0x2e | 0x35 => "explorer.exe ms-settings:network",
        0x30 => "control.exe firewall.cpl",
        0x31 => "regedit.exe",
        0x32 => "mmc.exe eventvwr.msc",
        0x34 => "explorer.exe ms-settings:sound",
        0x36 => "dxdiag.exe",
        0x37 => "cmd.exe",
        _ => return None,
    };
    let (program, argument) = line.split_once(' ').unwrap_or((line, ""));
    let mut command = vec![program.to_string()];
    match program {
        // Un nom de dossier peut contenir une espace.
        "explorer.exe" => command.push(argument.into()),
        _ => command.extend(argument.split_whitespace().map(str::to_string)),
    }
    Some(command)
}

/// Fichiers `.lnk` du menu Démarrer : chemin court, puis chemin complet.
pub fn shortcuts() -> Vec<(String, PathBuf)> {
    fn walk(root: &Path, folder: &Path, depth: u8, found: &mut Vec<(String, PathBuf)>) {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                if depth > 0 {
                    walk(root, &path, depth - 1, found);
                }
            } else if path
                .extension()
                .is_some_and(|end| end.eq_ignore_ascii_case("lnk"))
                && let Ok(short) = path.strip_prefix(root)
            {
                found.push((short.to_string_lossy().into_owned(), path));
            }
        }
    }
    let mut found = Vec::new();
    for variable in ["APPDATA", "ProgramData"] {
        if let Some(base) = std::env::var_os(variable) {
            let root = PathBuf::from(base).join(r"Microsoft\Windows\Start Menu\Programs");
            walk(&root, &root, 4, &mut found);
        }
    }
    found
}

/// Dernière erreur de Windows, avec ce qui était demandé.
fn failure(what: &str) -> Error {
    Error::File(format!("{what} : {}", std::io::Error::last_os_error()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_survive_the_trip() {
        assert_eq!(words(&wide("é#1")), ["é#1"]);
        let list: Vec<u16> = "un\0deux\0\0reste\0".encode_utf16().collect();
        assert_eq!(words(&list), ["un", "deux"]);
        assert!(words(&[]).is_empty());
    }

    #[test]
    fn this_program_is_seen_running() {
        let own = std::env::current_exe().unwrap();
        let name = own.file_name().unwrap().to_string_lossy().to_lowercase();
        assert!(running_programs().contains(&name));
    }

    #[test]
    fn layouts_follow_the_language_and_the_country() {
        for (language, name) in [
            (0x040c, "fr"),
            (0x080c, "be"),
            (0x100c, "ch"),
            (0x0807, "ch"),
            (0x0407, "de"),
            (0x0409, "us"),
            (0x0809, "gb"),
            (0x0410, "it"),
            (0x0c0a, "es"),
            (0x041d, "se"),
        ] {
            assert_eq!(layout_name(language), Some(name), "{language:04x}");
        }
        assert_eq!(layout_name(0x0411), None);
    }

    #[test]
    fn the_language_is_known() {
        assert!(language().is_some_and(|name| name.len() >= 2));
    }

    #[test]
    fn startup_is_kept_then_removed() {
        // Une clé à part : le vrai démarrage de la session n'est pas touché.
        let key = format!(r"Software\Peripheriques-essai-{}", std::process::id());
        assert_eq!(startup_at(&key), None);
        let command = r#""C:\Dossier é\app.exe" veille"#;
        set_startup_at(&key, Some(command)).unwrap();
        assert_eq!(startup_at(&key).as_deref(), Some(command));
        set_startup_at(&key, None).unwrap();
        assert_eq!(startup_at(&key), None);
        // Retirer deux fois ne se plaint pas.
        set_startup_at(&key, None).unwrap();
        quiet("reg")
            .args(["delete", &format!(r"HKCU\{key}"), "/f"])
            .output()
            .unwrap();
    }

    #[test]
    fn folders_with_a_space_stay_whole() {
        assert_eq!(commands(0x0e).unwrap(), ["explorer.exe", "shell:My Music"]);
        assert_eq!(commands(0x24).unwrap(), ["shutdown.exe", "/r", "/t", "0"]);
        assert_eq!(commands(0xff), None);
    }
}
