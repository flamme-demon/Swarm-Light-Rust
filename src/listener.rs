//! Travail confié à l'ordinateur : ouvrir un programme, partager Easy-Shift[+]
//! entre les appareils, changer de profil quand un jeu démarre.

use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};

use crate::action::Action;
use crate::apps::{self, DefaultApp};
use crate::hid::{self, Heard, Signal};
use crate::link::{self, Error, Result, invalid};
use crate::profile::Profile;
use crate::sound::{Player, Sound};
use crate::store::{Preferences, Store, model_slug};
use crate::{DeviceModel, ambience, autostart, kone, live, vulcan};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    /// Fonction logicielle `0x0bXX` posée sur une touche de l'appareil.
    Run { code: u8, key: u8 },
    /// Easy-Shift[+] tenu ou relâché pour tous les appareils.
    HoldEasyShift { pressed: bool },
    /// Verrou Easy-Shift[+] à inverser sur les autres appareils.
    ToggleEasyShift,
    /// Le profil actif a changé dans l'appareil.
    ProfileChanged,
    /// Application par défaut demandée par une touche multimédia.
    Open(DefaultApp),
    /// « Page d'accueil » : certains appareils l'envoient pour le navigateur.
    HomePage,
}

/// Traduit ce que l'appareil a envoyé.
fn request(model: DeviceModel, heard: Heard) -> Option<Request> {
    match heard {
        Heard::Signal(signal) => understand(model, signal),
        Heard::Media(0x0223) => Some(Request::HomePage),
        Heard::Media(usage) => DefaultApp::from_usage(usage).map(Request::Open),
    }
}

/// Traduit un signal. Les relâchements sans effet donnent `None`.
pub fn understand(model: DeviceModel, signal: Signal) -> Option<Request> {
    let [_, _, kind, a, b, c, d, _] = signal.0;
    match kind {
        0xf1 => {
            let released = match model {
                DeviceModel::VulcanPro => d,
                DeviceModel::KoneIi => c,
            };
            (released != 1).then_some(Request::Run { code: a, key: b })
        }
        0xfb if b == 0 => Some(Request::HoldEasyShift { pressed: a == 0 }),
        0xfb => (a != 0).then_some(Request::ToggleEasyShift),
        0x01 | 0x20 => Some(Request::ProfileChanged),
        _ => None,
    }
}

/// Retrouve le nom de la touche qui a émis `code`, pour lire sa cible.
fn place(profile: &Profile, code: u8, key: u8) -> Option<String> {
    let wanted = u16::from_be_bytes([0x0b, code]);
    match profile {
        Profile::Vulcan(profile) => vulcan::Spot::all()
            .find(|spot| {
                spot.key().is_some_and(|k| k.matrix == key)
                    && profile.action(*spot).code() == wanted
            })
            .map(vulcan::Spot::slug),
        Profile::Kone(profile) => kone::Button::all()
            .find(|button| {
                button.slot() + 1 == usize::from(key) && profile.action(*button).code() == wanted
            })
            .map(kone::Button::slug),
    }
}

/// Commandes équivalentes sur cette machine, de la plus précise à la plus
/// générale.
pub fn commands(code: u8, target: Option<&str>) -> Result<Vec<Vec<String>>> {
    match code {
        0x01 => program(target.ok_or_else(no_target)?),
        0x05..=0x07 => {
            let target = target.ok_or_else(no_target)?;
            if target.starts_with('-') {
                return invalid("la cible ne peut pas commencer par un tiret");
            }
            Ok(vec![opener(target)])
        }
        0x02 => {
            let own = autostart::program().map_err(|error| Error::File(error.to_string()))?;
            Ok(vec![vec![own.to_string_lossy().into_owned()]])
        }
        _ => system_commands(code),
    }
}

/// Ouvre un fichier, un dossier ou une adresse avec le programme prévu.
fn opener(target: &str) -> Vec<String> {
    #[cfg(windows)]
    return crate::windows::open(target);
    #[cfg(unix)]
    vec!["xdg-open".into(), target.into()]
}

#[cfg(windows)]
fn system_commands(code: u8) -> Result<Vec<Vec<String>>> {
    let microphone = code == 0x08;
    crate::windows::commands(code)
        .map(|command| vec![command])
        .ok_or_else(|| {
            Error::Invalid(if microphone {
                "couper le micro n’est pas encore possible sous Windows".into()
            } else {
                format!("fonction 0x0b{code:02x} sans équivalent sous Windows")
            })
        })
}

#[cfg(unix)]
fn system_commands(code: u8) -> Result<Vec<Vec<String>>> {
    let list = |items: &[&str]| -> Vec<Vec<String>> {
        items
            .iter()
            .map(|line| line.split(' ').map(str::to_string).collect())
            .collect()
    };
    let home = |folder: &str, name: &str| {
        let path = Command::new("xdg-user-dir")
            .arg(folder)
            .output()
            .ok()
            .and_then(|output| String::from_utf8(output.stdout).ok())
            .map(|text| text.trim().to_string())
            .filter(|text| !text.is_empty())
            .unwrap_or_else(|| format!("{}/{name}", std::env::var("HOME").unwrap_or_default()));
        vec![vec!["xdg-open".to_string(), path]]
    };
    Ok(match code {
        0x08 => list(&[
            "wpctl set-mute @DEFAULT_AUDIO_SOURCE@ toggle",
            "pactl set-source-mute @DEFAULT_SOURCE@ toggle",
        ]),
        0x09 => home("DESKTOP", "Bureau"),
        0x0a => home("HOME", ""),
        0x0b => list(&[
            "systemsettings kcm_fontinst",
            "gnome-font-viewer",
            "font-manager",
        ]),
        0x0c => home("DOCUMENTS", "Documents"),
        0x0d => home("DOWNLOAD", "Téléchargements"),
        0x0e => home("MUSIC", "Musique"),
        0x0f => home("PICTURES", "Images"),
        0x10 => list(&["xdg-open remote:/", "xdg-open network:///"]),
        0x11 => list(&[
            "systemsettings kcm_printer_manager",
            "system-config-printer",
            "gnome-control-center printers",
        ]),
        0x12 | 0x28 => list(&["kinfocenter", "gnome-control-center info-overview"]),
        0x23 => list(&["systemctl hibernate"]),
        0x24 => list(&["systemctl reboot"]),
        0x25 => list(&["loginctl lock-session"]),
        0x26 => list(&[
            "qdbus6 org.kde.Shutdown /Shutdown logout",
            "gnome-session-quit --logout --no-prompt",
        ]),
        0x27 | 0x2f => list(&["systemsettings", "gnome-control-center"]),
        0x29 | 0x33 => list(&["plasma-systemmonitor", "gnome-system-monitor"]),
        0x2a => list(&["systemsettings kcm_kscreen", "gnome-control-center display"]),
        0x2b => list(&[
            "systemsettings kcm_screenlocker",
            "gnome-control-center privacy",
        ]),
        0x2c => list(&["systemsettings kcm_lookandfeel", "gnome-tweaks"]),
        0x2d => list(&["systemsettings kcm_clock", "gnome-control-center datetime"]),
        0x2e | 0x35 => list(&[
            "systemsettings kcm_networkmanagement",
            "nm-connection-editor",
            "gnome-control-center network",
        ]),
        0x30 => list(&["systemsettings kcm_firewall", "firewall-config", "gufw"]),
        0x31 => list(&["kconfig-editor", "dconf-editor"]),
        0x32 => list(&["ksystemlog", "gnome-logs"]),
        0x34 => list(&[
            "systemsettings kcm_pulseaudio",
            "pavucontrol",
            "gnome-control-center sound",
        ]),
        0x36 => list(&["kinfocenter kcm_vulkan", "vkcube"]),
        0x37 => list(&["konsole", "gnome-terminal", "xterm"]),
        _ => {
            return invalid(format!(
                "fonction 0x0b{code:02x} sans équivalent sous Linux"
            ));
        }
    })
}

/// Application de la liste, commande, ou fichier et adresse à ouvrir.
fn program(target: &str) -> Result<Vec<Vec<String>>> {
    let path = std::path::Path::new(target);
    if apps::is_app(target) || (cfg!(unix) && path.is_absolute() && target.ends_with(".desktop")) {
        return apps::find(target)
            .map(|app| app.commands())
            .ok_or_else(|| Error::Invalid(format!("{target} n’est plus installée")));
    }
    let address = ["http://", "https://"]
        .iter()
        .any(|start| target.starts_with(start));
    if address || (path.is_absolute() && path.exists() && !runs(path)) {
        return Ok(vec![opener(target)]);
    }
    // Un chemin peut contenir des espaces sans être une commande à découper.
    if path.is_absolute() && runs(path) {
        return Ok(vec![vec![target.into()]]);
    }
    Ok(vec![split_command(target)?])
}

/// Vrai si ce fichier est un programme.
fn runs(path: &std::path::Path) -> bool {
    #[cfg(windows)]
    return path.is_file()
        && path.extension().is_some_and(|end| {
            ["exe", "com", "bat", "cmd"]
                .iter()
                .any(|kind| end.eq_ignore_ascii_case(kind))
        });
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        path.metadata()
            .is_ok_and(|data| data.is_file() && data.permissions().mode() & 0o111 != 0)
    }
}

fn no_target() -> Error {
    Error::Invalid("aucune cible n’est choisie pour cette touche".into())
}

/// Découpe une ligne de commande ; les guillemets protègent les espaces.
/// Aucun interpréteur de commandes n'intervient.
fn split_command(line: &str) -> Result<Vec<String>> {
    let mut parts = Vec::new();
    let mut current: Option<String> = None;
    let mut quote = None;
    for c in line.chars() {
        match (quote, c) {
            (Some(open), c) if c == open => quote = None,
            (None, '"' | '\'') => {
                quote = Some(c);
                current.get_or_insert_default();
            }
            (None, c) if c.is_whitespace() => parts.extend(current.take()),
            (_, c) => current.get_or_insert_default().push(c),
        }
    }
    parts.extend(current);
    if quote.is_some() || parts.first().is_none_or(String::is_empty) {
        return invalid("commande mal formée");
    }
    Ok(parts)
}

/// Lance la première commande disponible, détachée de l'application.
pub fn launch(candidates: &[Vec<String>]) -> Result<()> {
    for command in candidates {
        let Some((program, arguments)) = command.split_first() else {
            continue;
        };
        let mut command = Command::new(program);
        command
            .args(arguments)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        // Ctrl+C dans notre terminal ne doit pas fermer ce programme.
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        match command.spawn() {
            Ok(mut child) => {
                std::thread::spawn(move || child.wait());
                return Ok(());
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(Error::File(format!("{program} : {error}"))),
        }
    }
    Err(Error::File(
        "aucun programme installé ne correspond à cette fonction".into(),
    ))
}

#[cfg(windows)]
use crate::windows::running_programs;

/// Noms des programmes en cours d'exécution de l'utilisateur.
#[cfg(unix)]
fn running_programs() -> HashSet<String> {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return HashSet::new();
    };
    entries
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .bytes()
                .all(|b| b.is_ascii_digit())
        })
        .filter_map(|entry| {
            let exe = std::fs::read_link(entry.path().join("exe")).ok()?;
            Some(exe.file_name()?.to_string_lossy().to_lowercase())
        })
        .collect()
}

/// Choisit le profil voulu selon les programmes ouverts, et se souvient de
/// celui à remettre quand le dernier se ferme.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct AutoSwitch {
    previous: Option<u8>,
    applied: Option<u8>,
}

impl AutoSwitch {
    /// Profil à activer maintenant, le cas échéant.
    pub fn step(&mut self, wanted: Option<u8>, active: impl FnOnce() -> Option<u8>) -> Option<u8> {
        match (wanted, self.applied) {
            (Some(slot), Some(applied)) if slot == applied => None,
            (Some(slot), applied) => {
                let now = active()?;
                if applied.is_none() {
                    self.previous = Some(now);
                }
                self.applied = Some(slot);
                (now != slot).then_some(slot)
            }
            (None, Some(applied)) => {
                self.applied = None;
                let previous = self.previous.take()?;
                // Un changement fait à la main pendant la partie est respecté.
                (active()? == applied && previous != applied).then_some(previous)
            }
            (None, None) => None,
        }
    }
}

fn wanted_slot(
    preferences: &Preferences,
    model: DeviceModel,
    running: &HashSet<String>,
) -> Option<u8> {
    preferences
        .automatismes
        .iter()
        .find(|rule| {
            rule.appareil == model_slug(model) && running.contains(&rule.programme.to_lowercase())
        })
        .map(|rule| rule.profil.clamp(1, 5) - 1)
}

/// Attend d'être la seule veille : deux ouvriraient chaque programme deux fois.
fn wait_turn(
    store: &Store,
    stop: &AtomicBool,
    log: &mut impl FnMut(String),
) -> Option<std::fs::File> {
    let mut since = 0;
    while !stop.load(Ordering::Relaxed) {
        match store.watch_lock() {
            Ok(Some(lock)) => return Some(lock),
            // La veille qu'on vient d'arrêter peut mettre un instant à finir.
            Ok(None) if since == 40 => {
                log("Une autre veille est déjà active ; celle-ci prendra le relais.".into());
            }
            Ok(None) => {}
            Err(error) => {
                log(error.to_string());
                return None;
            }
        }
        since += 1;
        std::thread::sleep(if since < 40 {
            Duration::from_millis(50)
        } else {
            live::NAP
        });
    }
    None
}

/// Vrai si un de ces réglages a besoin de l'ordinateur, fenêtre fermée comprise.
pub fn needed<'a>(
    preferences: &Preferences,
    profiles: impl IntoIterator<Item = (u8, &'a Profile)>,
) -> bool {
    // Demandé au bureau une seule fois, et seulement si une touche s'en sert.
    let ours = std::cell::LazyCell::new(|| {
        DefaultApp::ALL.map(|app| (!app.opened_by_desktop()).then_some(app.action()))
    });
    let needs = |action: Action| {
        action.runs_on_computer()
            || holds_everywhere(action)
            || (DefaultApp::from_action(action).is_some() && ours.contains(&Some(action)))
    };
    preferences.sons_evenements
        || ambience::needed(preferences)
        || !preferences.automatismes.is_empty()
        || (preferences.frappes && !preferences.sons.is_empty())
        || profiles.into_iter().any(|(slot, profile)| {
            let animated = match profile {
                Profile::Vulcan(profile) => live::wanted(preferences, slot, &profile.lighting),
                Profile::Kone(_) => false,
            };
            animated || any_action(profile, needs)
        })
}

/// Tourne jusqu'à ce que `stop` passe à vrai. `log` reçoit une phrase par
/// action ou par problème ; `lights` relie la fenêtre à l'animation du clavier.
pub fn run(store: &Store, stop: &AtomicBool, lights: &live::Control, mut log: impl FnMut(String)) {
    let Some(_turn) = wait_turn(store, stop, &mut log) else {
        return;
    };
    lights.activate(active_slot(DeviceModel::VulcanPro).unwrap_or(0));
    let (sender, lines) = std::sync::mpsc::channel();
    std::thread::scope(|scope| {
        scope.spawn(|| typing_sounds(store, stop, lights, &sender));
        scope.spawn(|| live::serve(store, stop, lights));
        scope.spawn(|| ambience::serve(store, stop, lights));
        // Un programme écoute la mise en veille, seulement si elle doit sonner.
        let mut watcher: Option<Child> = None;
        let mut follow_sleep = |wanted: bool| {
            if !wanted {
                if let Some(child) = watcher.take() {
                    stop_child(child);
                }
            } else if watcher.is_none() {
                watcher = watch_sleep();
                if let Some(output) = watcher.as_mut().and_then(|child| child.stdout.take()) {
                    scope.spawn(|| sleep_sounds(store, output));
                }
            }
        };
        serve(
            store,
            stop,
            lights,
            &mut |line| log(line),
            &lines,
            &mut follow_sleep,
        );
        follow_sleep(false);
    });
}

/// Son de frappe du profil actif, dans son propre fil pour rester immédiat.
fn typing_sounds(store: &Store, stop: &AtomicBool, control: &live::Control, log: &Sender<String>) {
    let mut player = Player::new(store.sounds());
    let mut keys: Option<hid::KeyPort> = None;
    let mut preferences = Preferences::default();
    let mut next_read = Instant::now();
    let mut seen = control.changes();
    let mut told = false;
    while !stop.load(Ordering::Relaxed) {
        let changes = control.changes();
        if changes != seen || Instant::now() >= next_read {
            seen = changes;
            next_read = Instant::now() + REREAD;
            preferences = store.preferences().unwrap_or_default();
            if !preferences.frappes || preferences.sons.is_empty() {
                keys = None;
                told = false;
            } else if keys.is_none() {
                match hid::open_keys() {
                    Ok(port) => keys = Some(port),
                    Err(Error::NotFound(_)) => {}
                    Err(error) if !told => {
                        told = true;
                        let _ = log.send(format!("Sons de frappe : {error}"));
                    }
                    Err(_) => {}
                }
            }
        }
        let Some(port) = &mut keys else {
            control.rest(stop, REREAD, || control.changes() != seen);
            continue;
        };
        let Ok(pressed) = port.pressed(live::NAP) else {
            keys = None;
            continue;
        };
        if !pressed.is_empty() && control.changes() != seen {
            // Un son choisi à l'instant doit s'entendre dès cette frappe.
            seen = control.changes();
            preferences = store.preferences().unwrap_or_default();
        }
        let Some((sound, volume)) = preferences.typing_sound(control.active()) else {
            continue;
        };
        for _ in pressed {
            if let Err(error) = player.play(sound, volume)
                && !told
            {
                told = true;
                let _ = log.send(format!("Sons de frappe : {error}"));
            }
        }
    }
}

/// Rythme de relecture des réglages changés par un autre programme.
const REREAD: Duration = Duration::from_secs(2);

const EVENT_VOLUME: u8 = 60;

fn event_sound(store: &Store, sound: Sound) {
    if store
        .preferences()
        .is_ok_and(|wanted| wanted.sons_evenements)
    {
        let _ = Player::new(store.sounds()).play(sound, EVENT_VOLUME);
    }
}

/// systemd annonce la mise en veille et le réveil sur le bus du système.
fn watch_sleep() -> Option<Child> {
    if cfg!(windows) {
        return None;
    }
    Command::new("gdbus")
        .args(["monitor", "--system", "--dest", "org.freedesktop.login1"])
        .args(["--object-path", "/org/freedesktop/login1"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()
}

fn stop_child(mut child: Child) {
    let _ = child.kill();
    let _ = child.wait();
}

/// Vrai à la mise en veille, faux au réveil.
fn sleep_signal(line: &str) -> Option<bool> {
    let (_, value) = line.split_once("PrepareForSleep (")?;
    Some(value.starts_with("true"))
}

fn sleep_sounds(store: &Store, output: ChildStdout) {
    for line in BufReader::new(output)
        .lines()
        .map_while(std::io::Result::ok)
    {
        match sleep_signal(&line) {
            Some(true) => event_sound(store, Sound::Sleep),
            Some(false) => event_sound(store, Sound::Wake),
            None => {}
        }
    }
}

fn serve(
    store: &Store,
    stop: &AtomicBool,
    control: &live::Control,
    mut log: &mut dyn FnMut(String),
    lines: &Receiver<String>,
    follow_sleep: &mut dyn FnMut(bool),
) {
    let mut ports: Vec<(DeviceModel, Option<hid::EventPort>)> =
        DeviceModel::ALL.map(|model| (model, None)).into();
    let mut switches = [AutoSwitch::default(), AutoSwitch::default()];
    let mut next_open = Instant::now();
    let mut next_scan = Instant::now();
    let mut reported = HashSet::new();
    let mut sharing = Sharing::default();
    while !stop.load(Ordering::Relaxed) {
        lines.try_iter().for_each(&mut *log);
        if Instant::now() >= next_open {
            next_open = Instant::now() + Duration::from_secs(5);
            for (model, port) in ports.iter_mut().filter(|(_, port)| port.is_none()) {
                match hid::open_events(*model) {
                    Ok(opened) => *port = Some(opened),
                    Err(Error::NotFound(_)) => {}
                    Err(error) => {
                        if reported.insert(*model) {
                            log(format!("{model} : {error}"));
                        }
                    }
                }
            }
        }
        if Instant::now() >= next_scan {
            next_scan = Instant::now() + REREAD;
            let preferences = store.preferences();
            follow_sleep(
                preferences
                    .as_ref()
                    .is_ok_and(|wanted| wanted.sons_evenements),
            );
            match preferences {
                Ok(preferences) if !preferences.automatismes.is_empty() => {
                    let running = running_programs();
                    for (model, switch) in DeviceModel::ALL.into_iter().zip(&mut switches) {
                        let wanted = wanted_slot(&preferences, model, &running);
                        if let Some(slot) = switch.step(wanted, || active_slot(model).ok()) {
                            match hid::open(model)
                                .and_then(|mut p| link::write_active(&mut p, slot))
                            {
                                Ok(()) => {
                                    if model == DeviceModel::VulcanPro {
                                        control.activate(slot);
                                    }
                                    log(format!("{model} : profil {} activé", slot + 1));
                                }
                                Err(error) => log(format!("{model} : {error}")),
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        let open = || ports.iter().filter_map(|(_, port)| port.as_ref());
        if open().next().is_some() {
            hid::wait_events(open(), live::NAP);
        } else {
            control.rest(stop, live::NAP, || false);
        }
        for (model, port) in &mut ports {
            let Some(opened) = port else { continue };
            match opened.heard() {
                Ok(Some(heard)) => {
                    let Some(request) = request(*model, heard) else {
                        // Ni touche ni Easy-Shift[+] : un réglage a dû changer.
                        if let Heard::Signal(Signal([_, _, kind, ..])) = heard
                            && !matches!(kind, 0xf1 | 0xfb)
                        {
                            control.nudge();
                            control.tell_window();
                        }
                        continue;
                    };
                    if !sharing.allows(*model, request, control.changes()) {
                        continue;
                    }
                    if request == Request::ProfileChanged {
                        event_sound(store, Sound::Profile);
                        if *model == DeviceModel::VulcanPro
                            && let Ok(slot) = active_slot(*model)
                        {
                            control.activate(slot);
                        }
                        control.tell_window();
                    }
                    if let Err(error) = perform(*model, request, store, &mut log) {
                        log(format!("{model} : {error}"));
                    }
                }
                Ok(None) => {}
                Err(_) => {
                    *port = None;
                    sharing.release(*model);
                    control.tell_window();
                }
            }
        }
    }
    for model in DeviceModel::ALL {
        sharing.release(model);
    }
}

/// Easy-Shift[+] tenu d'un appareil à l'autre. Tant qu'il l'est, la molette de
/// la souris règle le volume : il ne doit ni partir sans qu'une touche le
/// demande, ni rester tenu quand cette touche ne peut plus le relâcher.
#[derive(Default)]
struct Sharing {
    /// Appareil dont une touche tient Easy-Shift[+] sur l'autre.
    holder: Option<DeviceModel>,
    /// Par appareil : réglages et profil lus, et présence d'une telle touche.
    known: HashMap<DeviceModel, (u32, u8, bool)>,
}

impl Sharing {
    fn allows(&mut self, model: DeviceModel, request: Request, changes: u32) -> bool {
        match request {
            Request::HoldEasyShift { pressed: true } => {
                let shared = self.shares(model, changes).unwrap_or(false);
                if shared {
                    self.holder = Some(model);
                }
                shared
            }
            Request::HoldEasyShift { pressed: false } => {
                let held = self.holder == Some(model);
                self.holder = self.holder.filter(|_| !held);
                held
            }
            Request::ToggleEasyShift => self.shares(model, changes).unwrap_or(false),
            _ => true,
        }
    }

    fn shares(&mut self, model: DeviceModel, changes: u32) -> Result<bool> {
        let mut port = hid::open(model)?;
        let slot = link::read_active(&mut port)?;
        if let Some((seen, known, shared)) = self.known.get(&model)
            && (*seen, *known) == (changes, slot)
        {
            return Ok(*shared);
        }
        let shared = any_action(&Profile::read(&mut port, model, slot)?, holds_everywhere);
        self.known.insert(model, (changes, slot, shared));
        Ok(shared)
    }

    /// Relâche ce que l'appareil tenait encore.
    fn release(&mut self, model: DeviceModel) {
        if self.holder == Some(model) {
            self.holder = None;
            let _ = share_easy_shift(model, false, Some(false));
        }
    }
}

/// Seules fonctions qui tiennent Easy-Shift[+] sur tous les appareils.
const fn holds_everywhere(action: Action) -> bool {
    matches!(action.code(), 0x0a04 | 0x0a05)
}

/// Tient ou verrouille Easy-Shift[+] sur les autres appareils que `model`.
/// Sans valeur, le verrou s'inverse.
fn share_easy_shift(model: DeviceModel, pressed: bool, locked: Option<bool>) -> Result<()> {
    for other in DeviceModel::ALL.into_iter().filter(|other| *other != model) {
        let mut port = match hid::open(other) {
            Ok(port) => port,
            Err(Error::NotFound(_)) => continue,
            Err(error) => return Err(error),
        };
        let was_locked = link::read_plain(&mut port, 0x10, 16)?[3] != 0;
        let locked = locked.unwrap_or(!was_locked);
        match other {
            DeviceModel::VulcanPro => vulcan::set_easy_shift(&mut port, pressed, locked)?,
            DeviceModel::KoneIi => kone::set_easy_shift(&mut port, pressed, locked)?,
        }
    }
    Ok(())
}

/// Ouvre l'application par défaut, sauf si le bureau le fait déjà.
fn open_default(app: DefaultApp) -> Result<()> {
    if app.opened_by_desktop() {
        return Ok(());
    }
    let found = app
        .find()
        .ok_or_else(|| Error::Invalid(format!("« {} » : aucune application", app.action())))?;
    launch(&found.commands())
}

/// Vrai si une touche du profil porte une telle action.
fn any_action(profile: &Profile, wanted: impl Fn(Action) -> bool) -> bool {
    match profile {
        Profile::Vulcan(profile) => vulcan::Spot::all().any(|spot| wanted(profile.action(spot))),
        Profile::Kone(profile) => kone::Button::all().any(|button| wanted(profile.action(button))),
    }
}

fn active_slot(model: DeviceModel) -> Result<u8> {
    link::read_active(&mut hid::open(model)?)
}

fn perform(
    model: DeviceModel,
    request: Request,
    store: &Store,
    log: &mut impl FnMut(String),
) -> Result<()> {
    match request {
        Request::Run { code, key } => {
            let needs_target = matches!(code, 0x01 | 0x05..=0x07);
            let target = if needs_target {
                let mut port = hid::open(model)?;
                let slot = link::read_active(&mut port)?;
                let profile = Profile::read(&mut port, model, slot)?;
                place(&profile, code, key).and_then(|place| {
                    let preferences = store.preferences().ok()?;
                    preferences.launch(model, slot, &place).map(str::to_string)
                })
            } else {
                None
            };
            launch(&commands(code, target.as_deref())?)?;
            log(format!(
                "{model} : {}",
                Action::from_code(0x0b00 | u16::from(code))
            ));
            Ok(())
        }
        Request::HoldEasyShift { pressed } => share_easy_shift(model, pressed, Some(false)),
        Request::ToggleEasyShift => share_easy_shift(model, false, None),
        Request::Open(app) => open_default(app),
        Request::HomePage => {
            let mut port = hid::open(model)?;
            let slot = link::read_active(&mut port)?;
            let profile = Profile::read(&mut port, model, slot)?;
            let placed = |code: u16| any_action(&profile, |action| action.code() == code);
            // Une vraie touche « Page d'accueil » reste au navigateur ouvert.
            if placed(DefaultApp::Browser.action().code()) && !placed(0x0313) {
                open_default(DefaultApp::Browser)?;
            }
            Ok(())
        }
        Request::ProfileChanged => {
            log(format!(
                "{model} : profil {} actif",
                active_slot(model)? + 1
            ));
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sleep_and_wake_are_told_apart() {
        let line = "/org/freedesktop/login1: org.freedesktop.login1.Manager.PrepareForSleep";
        assert_eq!(sleep_signal(&format!("{line} (true,)")), Some(true));
        assert_eq!(sleep_signal(&format!("{line} (false,)")), Some(false));
        assert_eq!(
            sleep_signal("org.freedesktop.login1.Manager.SessionNew ('3',)"),
            None
        );
    }

    #[test]
    fn software_functions_fire_on_press_only() {
        let press = Signal([3, 0, 0xf1, 0x11, 8, 0, 0, 0]);
        let release = Signal([3, 0, 0xf1, 0x11, 8, 1, 0, 0]);
        assert_eq!(
            understand(DeviceModel::KoneIi, press),
            Some(Request::Run { code: 0x11, key: 8 })
        );
        assert_eq!(understand(DeviceModel::KoneIi, release), None);
        let keyboard_release = Signal([3, 0, 0xf1, 0x11, 23, 0, 1, 0]);
        assert_eq!(understand(DeviceModel::VulcanPro, keyboard_release), None);
    }

    #[test]
    fn easy_shift_lock_toggles_on_release() {
        assert_eq!(
            understand(DeviceModel::KoneIi, Signal([3, 0, 0xfb, 0, 1, 0, 0, 0])),
            None
        );
        assert_eq!(
            understand(DeviceModel::KoneIi, Signal([3, 0, 0xfb, 1, 1, 0, 0, 0])),
            Some(Request::ToggleEasyShift)
        );
        assert_eq!(
            understand(DeviceModel::VulcanPro, Signal([3, 0, 0xfb, 0, 0, 0, 0, 0])),
            Some(Request::HoldEasyShift { pressed: true })
        );
    }

    #[test]
    fn only_a_shared_key_may_hold_the_other_device() {
        assert!(!holds_everywhere(Action::from_code(0x0a01)));
        assert!(!holds_everywhere(Action::from_code(0x0a0b)));
        assert!(holds_everywhere(Action::from_code(0x0a04)));
        // Un relâchement que nous n'avons pas demandé ne part pas.
        let release = Request::HoldEasyShift { pressed: false };
        let mut sharing = Sharing::default();
        assert!(!sharing.allows(DeviceModel::VulcanPro, release, 0));
        sharing.holder = Some(DeviceModel::VulcanPro);
        assert!(!sharing.allows(DeviceModel::KoneIi, release, 0));
        assert!(sharing.allows(DeviceModel::VulcanPro, release, 0));
        assert_eq!(sharing.holder, None);
    }

    #[test]
    fn media_keys_ask_for_the_default_application() {
        let vulcan = |report: &[u8]| {
            hid::hear(DeviceModel::VulcanPro, report)
                .and_then(|heard| request(DeviceModel::VulcanPro, heard))
        };
        let browser = Some(Request::Open(DefaultApp::Browser));
        assert_eq!(vulcan(&[0x42, 0x96, 0x01]), browser);
        assert_eq!(vulcan(&[0x42, 0, 0]), None);
        assert_eq!(vulcan(&[0x42, 0xe9, 0]), None);
        assert_eq!(vulcan(&[0x42, 0x23, 0x02]), Some(Request::HomePage));
        // Le même numéro de rapport porte autre chose sur la souris.
        assert_eq!(hid::hear(DeviceModel::KoneIi, &[0x42, 0x96, 0x01]), None);
        let mouse = hid::hear(DeviceModel::KoneIi, &[0x06, 0x96, 0x01]);
        assert_eq!(mouse, Some(Heard::Media(0x0196)));
    }

    #[cfg(windows)]
    #[test]
    fn a_target_opens_as_what_it_is() {
        let one = |target: &str| program(target).unwrap().remove(0);
        let site = "https://example.org/a?b=1&c=2";
        assert_eq!(one(site).last().unwrap(), site);
        assert_eq!(one(r"C:\Windows"), ["explorer.exe", r"C:\Windows"]);
        let editor = r"C:\Windows\System32\notepad.exe";
        assert_eq!(one(editor), [editor]);
        assert_eq!(one("steam -applaunch 730"), ["steam", "-applaunch", "730"]);
        assert!(program("application-absente-ici.lnk").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn a_target_opens_as_what_it_is() {
        let one = |target: &str| program(target).unwrap().remove(0);
        assert_eq!(
            one("https://example.org/a b"),
            ["xdg-open", "https://example.org/a b"]
        );
        assert_eq!(one("/usr"), ["xdg-open", "/usr"]);
        assert_eq!(one("/bin/sh"), ["/bin/sh"]);
        assert_eq!(one("steam -applaunch 730"), ["steam", "-applaunch", "730"]);
        assert!(program("application-absente-ici.desktop").is_err());
    }

    #[test]
    fn quotes_protect_spaces_and_no_shell_is_involved() {
        assert_eq!(
            split_command("steam -applaunch 730 \"deux mots\" $HOME;ls").unwrap(),
            ["steam", "-applaunch", "730", "deux mots", "$HOME;ls"]
        );
        assert!(split_command("  ").is_err());
        assert!(split_command("a \"b").is_err());
    }

    #[test]
    fn automatic_profile_comes_and_goes_with_the_program() {
        let mut switch = AutoSwitch::default();
        assert_eq!(switch.step(None, || Some(0)), None);
        assert_eq!(switch.step(Some(2), || Some(0)), Some(2));
        assert_eq!(switch.step(Some(2), || Some(2)), None);
        assert_eq!(switch.step(None, || Some(2)), Some(0));
        assert_eq!(switch.step(Some(2), || Some(0)), Some(2));
        // Profil changé à la main pendant la partie : on n'y touche plus.
        assert_eq!(switch.step(None, || Some(4)), None);
        assert_eq!(switch, AutoSwitch::default());
    }
}
