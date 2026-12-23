//! Fichiers de l'utilisateur : profils, macros, sauvegardes et préférences.
//!
//! Tout est en JSON, lisible et transportable d'un ordinateur à l'autre.

use std::collections::BTreeMap;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::DeviceModel;
use crate::action::Playback;
use crate::ambience::Ambience;
use crate::catalog::Id;
use crate::link::{Error, Port, Result, Rgb, invalid};
use crate::macros::{Event, Macro};
use crate::profile::{Parts, Profile};
use crate::sound::Sound;
use crate::swarm::Game;
use crate::vulcan::Effect;
use crate::{kone, link};

const FILE_MAX: u64 = 4 * 1024 * 1024;
const VERSION: u32 = 1;
/// Chaque réglage envoyé en laisse une : il en faut assez pour remonter loin.
const BACKUPS_KEPT: usize = 200;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct MacroFile {
    groupe: String,
    nom: String,
    /// `fois`, `tenue` ou `boucle`.
    lecture: String,
    #[serde(default)]
    repetitions: u16,
    evenements: Vec<EventFile>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct EventFile {
    #[serde(default)]
    attente_ms: u32,
    touche: String,
    appui: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ProfileFile {
    format: String,
    version: u32,
    appareil: String,
    nom: String,
    blocs: BTreeMap<String, String>,
    #[serde(default)]
    macros: BTreeMap<String, MacroFile>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct BackupFile {
    format: String,
    version: u32,
    appareil: String,
    /// De 1 à 5.
    profil_actif: u8,
    profils: Vec<ProfileFile>,
    #[serde(default)]
    capteur: Option<SensorFile>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SensorFile {
    decollage: u8,
    anti_rebond_ms: u8,
}

const PROFILE_FORMAT: &str = "peripheriques-linux/profil";
const BACKUP_FORMAT: &str = "peripheriques-linux/sauvegarde";

pub const fn model_slug(model: DeviceModel) -> &'static str {
    match model {
        DeviceModel::VulcanPro => "vulcan-pro",
        DeviceModel::KoneIi => "kone-ii",
    }
}

fn model_from_slug(slug: &str) -> Result<DeviceModel> {
    DeviceModel::ALL
        .into_iter()
        .find(|model| model_slug(*model) == slug)
        .ok_or_else(|| Error::File(format!("appareil « {slug} » inconnu")))
}

impl From<&Macro> for MacroFile {
    fn from(content: &Macro) -> Self {
        let (lecture, repetitions) = match content.playback {
            Playback::Times(count) => ("fois", count),
            Playback::WhileHeld => ("tenue", 0),
            Playback::Toggle => ("boucle", 0),
        };
        Self {
            groupe: content.group.clone(),
            nom: content.name.clone(),
            lecture: lecture.into(),
            repetitions,
            evenements: content
                .events
                .iter()
                .map(|event| EventFile {
                    attente_ms: event.delay_ms,
                    touche: crate::keys::slug(event.usage),
                    appui: event.pressed,
                })
                .collect(),
        }
    }
}

impl MacroFile {
    fn into_macro(self) -> Result<Macro> {
        let playback = match self.lecture.as_str() {
            "fois" => Playback::Times(self.repetitions.max(1)),
            "tenue" => Playback::WhileHeld,
            "boucle" => Playback::Toggle,
            other => return invalid(format!("lecture de macro « {other} » inconnue")),
        };
        let events = self
            .evenements
            .into_iter()
            .map(|event| {
                Ok(Event {
                    delay_ms: event.attente_ms,
                    usage: crate::keys::parse(&event.touche)?,
                    pressed: event.appui,
                })
            })
            .collect::<Result<_>>()?;
        let content = Macro {
            group: self.groupe,
            name: self.nom,
            playback,
            events,
        };
        content.validate()?;
        Ok(content)
    }
}

impl ProfileFile {
    fn new(name: &str, profile: &Profile) -> Self {
        let parts = profile.parts();
        Self {
            format: PROFILE_FORMAT.into(),
            version: VERSION,
            appareil: model_slug(profile.model()).into(),
            nom: name.into(),
            blocs: parts
                .blocks
                .iter()
                .map(|(name, bytes)| (name.clone(), to_hex(bytes)))
                .collect(),
            macros: parts
                .macros
                .iter()
                .map(|(place, content)| (place.clone(), content.into()))
                .collect(),
        }
    }

    fn into_profile(self) -> Result<(String, Profile)> {
        if self.format != PROFILE_FORMAT || self.version != VERSION {
            return Err(Error::File(
                "ce n’est pas un profil de cette application".into(),
            ));
        }
        let mut parts = Parts::default();
        for (name, hex) in &self.blocs {
            parts.blocks.insert(name.clone(), from_hex(hex)?);
        }
        for (place, content) in self.macros {
            parts.macros.insert(place, content.into_macro()?);
        }
        let model = model_from_slug(&self.appareil)?;
        Ok((self.nom, Profile::from_parts(model, parts)?))
    }
}

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn from_hex(text: &str) -> Result<Vec<u8>> {
    let bad = || Error::File("bloc hexadécimal illisible".into());
    if !text.is_ascii() || !text.len().is_multiple_of(2) {
        return Err(bad());
    }
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).map_err(|_| bad()))
        .collect()
}

fn file_error(path: &Path, error: &std::io::Error) -> Error {
    Error::File(format!("{} : {error}", path.display()))
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    let size = fs::metadata(path).map_err(|e| file_error(path, &e))?.len();
    if size > FILE_MAX {
        return Err(Error::File(format!(
            "{} est trop volumineux",
            path.display()
        )));
    }
    let text = fs::read_to_string(path).map_err(|e| file_error(path, &e))?;
    serde_json::from_str(&text)
        .map_err(|error| Error::File(format!("{} : {error}", path.display())))
}

/// Écrit à côté puis renomme : un fichier existant n'est jamais tronqué.
fn write_json(path: &Path, value: &impl Serialize) -> Result<()> {
    let text = serde_json::to_string_pretty(value).map_err(|e| Error::File(e.to_string()))?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| file_error(parent, &e))?;
    }
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{}.tmp", std::process::id()));
    let temporary = path.with_file_name(name);
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    // Sous Windows, le dossier personnel est déjà fermé aux autres comptes.
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let result = options
        .open(&temporary)
        .and_then(|mut file| {
            file.write_all(text.as_bytes())?;
            file.write_all(b"\n")?;
            file.sync_all()
        })
        .and_then(|()| fs::rename(&temporary, path));
    result.map_err(|error| {
        let _ = fs::remove_file(&temporary);
        file_error(path, &error)
    })
}

/// Nom de fichier sûr tiré d'un nom libre.
fn file_stem(name: &str) -> String {
    let stem: String = crate::keys::fold(&name.replace([' ', '/'], "-"))
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
        .take(60)
        .collect();
    if stem.is_empty() {
        "sans-nom".into()
    } else {
        stem
    }
}

/// Élément rangé dans la bibliothèque.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stored<T> {
    pub path: PathBuf,
    pub name: String,
    pub content: T,
}

/// Dossiers de l'application.
#[derive(Debug, Clone)]
pub struct Store {
    data: PathBuf,
    state: PathBuf,
}

impl Store {
    #[cfg(windows)]
    pub fn open() -> Result<Self> {
        crate::windows::data_folder()
            .map(|folder| Self::at(&folder))
            .ok_or_else(|| Error::File("dossier personnel introuvable".into()))
    }

    #[cfg(unix)]
    pub fn open() -> Result<Self> {
        let base = |variable: &str, fallback: &str| {
            std::env::var_os(variable)
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(fallback)))
                .map(|path| path.join("peripheriques-linux"))
                .ok_or_else(|| Error::File("dossier personnel introuvable".into()))
        };
        Ok(Self {
            data: base("XDG_DATA_HOME", ".local/share")?,
            state: base("XDG_STATE_HOME", ".local/state")?,
        })
    }

    pub fn at(root: &Path) -> Self {
        Self {
            data: root.join("data"),
            state: root.join("state"),
        }
    }

    fn list<T>(&self, folder: &str, load: impl Fn(&Path) -> Result<(String, T)>) -> Vec<Stored<T>> {
        let Ok(entries) = fs::read_dir(self.data.join(folder)) else {
            return Vec::new();
        };
        let mut items: Vec<Stored<T>> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
            .filter_map(|path| {
                let (name, content) = load(&path).ok()?;
                Some(Stored {
                    path,
                    name,
                    content,
                })
            })
            .collect();
        items.sort_by_key(|item| crate::keys::fold(&item.name));
        items
    }

    pub fn profiles(&self, model: DeviceModel) -> Vec<Stored<Profile>> {
        let mut items = self.list("profils", load_profile);
        items.retain(|item| item.content.model() == model);
        items
    }

    pub fn save_profile(&self, name: &str, profile: &Profile) -> Result<PathBuf> {
        if name.trim().is_empty() {
            return invalid("donnez un nom au profil");
        }
        let stem = format!("{}-{}", model_slug(profile.model()), file_stem(name));
        let path = self.data.join("profils").join(format!("{stem}.json"));
        save_profile_to(&path, name.trim(), profile)?;
        Ok(path)
    }

    pub fn macros(&self) -> Vec<Stored<Macro>> {
        self.list("macros", |path| {
            let content = load_macro(path)?;
            Ok((content.name.clone(), content))
        })
    }

    /// Ajoute les macros d'un jeu de Swarm. Rend leur nombre.
    pub fn save_game(&self, game: &Game) -> Result<usize> {
        for content in &game.macros {
            self.save_macro(content)?;
        }
        Ok(game.macros.len())
    }

    pub fn save_macro(&self, content: &Macro) -> Result<PathBuf> {
        let stem = file_stem(&format!("{} {}", content.group, content.name));
        let path = self.data.join("macros").join(format!("{stem}.json"));
        save_macro_to(&path, content)?;
        Ok(path)
    }

    /// Supprime un élément de la bibliothèque, et seulement de là.
    pub fn delete(&self, path: &Path) -> Result<()> {
        let inside = ["profils", "macros"]
            .iter()
            .any(|folder| path.parent() == Some(self.data.join(folder).as_path()));
        if !inside {
            return invalid("ce fichier n’appartient pas à la bibliothèque");
        }
        fs::remove_file(path).map_err(|error| file_error(path, &error))
    }

    /// Microprogrammes officiels téléchargés.
    pub fn firmware(&self) -> PathBuf {
        self.data.join("firmware")
    }

    /// Sons fabriqués par l'application.
    pub fn sounds(&self) -> PathBuf {
        self.state.join("sons")
    }

    /// Verrou tenu par la veille active ; `None` si une autre tourne déjà.
    pub fn watch_lock(&self) -> Result<Option<fs::File>> {
        let path = self.state.join("veille.lock");
        fs::create_dir_all(&self.state).map_err(|error| file_error(&self.state, &error))?;
        let file = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .map_err(|error| file_error(&path, &error))?;
        match file.try_lock() {
            Ok(()) => Ok(Some(file)),
            Err(fs::TryLockError::WouldBlock) => Ok(None),
            Err(fs::TryLockError::Error(error)) => Err(file_error(&path, &error)),
        }
    }

    /// Vrai si l'ordinateur tient l'éclairage du clavier, ou l'a gardé en
    /// s'arrêtant.
    pub fn holds_keyboard(&self) -> bool {
        self.holds(KEYBOARD)
    }

    /// Retient que l'ordinateur prend ou rend l'éclairage du clavier.
    pub fn hold_keyboard(&self, held: bool) -> Result<()> {
        self.hold(KEYBOARD, held)
    }

    /// Même chose pour un appareil quelconque.
    pub fn holds(&self, device: &str) -> bool {
        self.state.join(format!("{device}.tenu")).exists()
    }

    /// Vrai si un appareil dont le nom commence ainsi est tenu.
    pub fn holds_any(&self, prefix: &str) -> bool {
        std::fs::read_dir(&self.state).is_ok_and(|mut files| {
            files.any(|file| {
                file.is_ok_and(|file| {
                    let name = file.file_name();
                    name.to_str()
                        .is_some_and(|name| name.starts_with(prefix) && name.ends_with(".tenu"))
                })
            })
        })
    }

    pub fn hold(&self, device: &str, held: bool) -> Result<()> {
        let path = self.state.join(format!("{device}.tenu"));
        let done = if held {
            fs::create_dir_all(&self.state).and_then(|()| fs::write(&path, ""))
        } else {
            fs::remove_file(&path)
        };
        match done {
            Err(error) if held || error.kind() != std::io::ErrorKind::NotFound => {
                Err(file_error(&path, &error))
            }
            _ => Ok(()),
        }
    }

    /// Demande aux veilles déjà lancées de laisser la place à la fenêtre.
    pub fn relieve_watch(&self) -> Result<()> {
        fs::create_dir_all(&self.state).map_err(|error| file_error(&self.state, &error))?;
        let path = self.state.join(RELIEF);
        fs::write(&path, now_millis().to_string()).map_err(|error| file_error(&path, &error))
    }

    /// Vrai si une demande de relève est arrivée après `since`.
    pub fn watch_relieved(&self, since: u128) -> bool {
        fs::read_to_string(self.state.join(RELIEF))
            .ok()
            .and_then(|text| text.trim().parse::<u128>().ok())
            .is_some_and(|asked| asked > since)
    }

    /// Sauvegarde complète prise avant d'effacer l'appareil ou de le mettre à
    /// jour. Le fichier se remet avec [`restore_device`].
    pub fn backup_whole(
        &self,
        port: &mut (impl Port + ?Sized),
        model: DeviceModel,
    ) -> Result<PathBuf> {
        let name = format!("{}-complet-{:013}.json", model_slug(model), now_millis());
        let path = self.state.join("sauvegardes").join(name);
        backup_device(port, model, &path)?;
        Ok(path)
    }

    /// Copie de sécurité prise juste avant une écriture dans l'appareil.
    pub fn backup_slot(&self, slot: u8, profile: &Profile) -> Result<()> {
        let folder = self.state.join("sauvegardes");
        let prefix = format!("{}-profil-{}-", model_slug(profile.model()), slot + 1);
        let path = folder.join(format!("{prefix}{:013}.json", now_millis()));
        save_profile_to(
            &path,
            &format!("Avant modification du profil {}", slot + 1),
            profile,
        )?;
        let mut old: Vec<PathBuf> = fs::read_dir(&folder)
            .map_err(|error| file_error(&folder, &error))?
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with(&prefix) && name.ends_with(".json"))
            })
            .collect();
        old.sort();
        for path in old.iter().rev().skip(BACKUPS_KEPT) {
            let _ = fs::remove_file(path);
        }
        Ok(())
    }

    /// Copies d'un emplacement, la plus récente d'abord, avec leur date en
    /// secondes. Les réglages partent un par un : d'une série de changements
    /// rapprochés, seule la copie prise avant le premier est proposée.
    pub fn versions(&self, model: DeviceModel, slot: u8) -> Vec<(i64, PathBuf)> {
        const PAUSE: i64 = 600;
        let prefix = format!("{}-profil-{}-", model_slug(model), slot + 1);
        let Ok(entries) = fs::read_dir(self.state.join("sauvegardes")) else {
            return Vec::new();
        };
        let mut copies: Vec<(i64, PathBuf)> = entries
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().into_string().ok()?;
                let date = name.strip_prefix(&prefix)?.strip_suffix(".json")?;
                Some((date.parse::<i64>().ok()? / 1000, entry.path()))
            })
            .collect();
        copies.sort();
        let mut last = i64::MIN;
        copies.retain(|(date, _)| {
            let first = date.saturating_sub(last) > PAUSE;
            last = *date;
            first
        });
        copies.reverse();
        copies
    }

    /// Dernière copie de sécurité d'un emplacement.
    pub fn last_backup(&self, model: DeviceModel, slot: u8) -> Option<Profile> {
        let prefix = format!("{}-profil-{}-", model_slug(model), slot + 1);
        let path = fs::read_dir(self.state.join("sauvegardes"))
            .ok()?
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with(&prefix) && name.ends_with(".json"))
            })
            .max()?;
        load_profile(&path).ok().map(|(_, profile)| profile)
    }

    pub fn preferences(&self) -> Result<Preferences> {
        let path = self.data.join("preferences.json");
        if path.exists() {
            read_json(&path)
        } else {
            Ok(Preferences::default())
        }
    }

    pub fn save_preferences(&self, preferences: &Preferences) -> Result<()> {
        write_json(&self.data.join("preferences.json"), preferences)
    }
}

/// Fichier où la fenêtre demande la relève.
const RELIEF: &str = "veille.releve";
/// Nom du Vulcan Pro parmi les appareils tenus.
const KEYBOARD: &str = "clavier";

pub fn now_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis())
}

pub fn save_profile_to(path: &Path, name: &str, profile: &Profile) -> Result<()> {
    write_json(path, &ProfileFile::new(name, profile))
}

pub fn load_profile(path: &Path) -> Result<(String, Profile)> {
    read_json::<ProfileFile>(path)?.into_profile()
}

pub fn save_macro_to(path: &Path, content: &Macro) -> Result<()> {
    content.validate()?;
    write_json(path, &MacroFile::from(content))
}

pub fn load_macro(path: &Path) -> Result<Macro> {
    read_json::<MacroFile>(path)?.into_macro()
}

/// Ce que l'ordinateur fait à la place de l'appareil.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Preferences {
    /// Cible de chaque touche « Application, fichier, dossier ou site choisi ».
    pub lancements: Vec<Launch>,
    /// Profils à activer tant qu'un programme tourne.
    pub automatismes: Vec<AutoProfile>,
    /// Animer les effets que le clavier ne sait pas afficher seul.
    pub animation: bool,
    /// Suivre les frappes, pour les effets et les sons. Faux par défaut.
    pub frappes: bool,
    /// Son de frappe de chaque profil du clavier.
    pub sons: Vec<TypingSound>,
    /// Son au changement de profil, à la mise en veille et au réveil.
    pub sons_evenements: bool,
    /// Dégradé personnel de chaque profil du clavier.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub degrades: Vec<OwnGradient>,
    /// Éclairage prêté aux modèles simplement reconnus.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lumieres: Vec<Lent>,
    /// Disposition choisie à la main ; vide, elle est devinée.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub disposition: String,
    /// `clair` ou `sombre` ; vide, la fenêtre suit le bureau.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub theme: String,
    /// `fr` ou `en` ; vide, la fenêtre suit le bureau.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub langue: String,
    /// Continuer sans fenêtre quand un réglage a besoin de l'ordinateur.
    #[serde(skip_serializing_if = "is_true")]
    pub arriere_plan: bool,
    /// La question du démarrage avec la session a eu sa réponse.
    #[serde(skip_serializing_if = "is_false")]
    pub demarrage_demande: bool,
}

#[allow(clippy::trivially_copy_pass_by_ref)]
const fn is_false(value: &bool) -> bool {
    !*value
}

#[allow(clippy::trivially_copy_pass_by_ref)]
const fn is_true(value: &bool) -> bool {
    *value
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OwnGradient {
    /// De 1 à 5.
    pub profil: u8,
    pub couleurs: [String; 3],
    /// Vrai quand il remplace le dégradé enregistré dans le clavier.
    pub actif: bool,
}

/// Éclairage prêté à un appareil, désigné par ses numéros USB.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lent {
    pub appareil: String,
    pub effet: String,
    pub vitesse: u8,
    /// De 0 à 100.
    pub luminosite: u8,
    /// De 1 à 10.
    pub degrade: usize,
    pub couleur: String,
    /// Zones ou touches d'une autre couleur.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub zones: BTreeMap<u8, String>,
}

impl Lent {
    fn new(id: Id, ambience: &Ambience) -> Self {
        Self {
            appareil: id.to_string(),
            effet: ambience.effect.label().into(),
            vitesse: ambience.speed,
            luminosite: ambience.percent,
            degrade: ambience.theme + 1,
            couleur: ambience.color.to_string(),
            zones: ambience
                .own
                .iter()
                .map(|(zone, color)| (*zone, color.to_string()))
                .collect(),
        }
    }

    fn ambience(&self) -> Result<Ambience> {
        Ok(Ambience {
            effect: Effect::parse(&self.effet)?,
            speed: self.vitesse,
            percent: self.luminosite,
            theme: self.degrade.wrapping_sub(1),
            color: Rgb::parse(&self.couleur)?,
            own: self
                .zones
                .iter()
                .map(|(zone, color)| Ok((*zone, Rgb::parse(color)?)))
                .collect::<Result<_>>()?,
        })
    }
}

/// Couleurs proposées tant que l'utilisateur n'a pas choisi les siennes.
const FIRST_GRADIENT: [Rgb; 3] = [
    Rgb::from_u32(0xff3b30),
    Rgb::from_u32(0xa04bff),
    Rgb::from_u32(0x2f7bff),
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TypingSound {
    /// De 1 à 5.
    pub profil: u8,
    pub son: String,
    /// De 0 à 100.
    pub volume: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Launch {
    pub appareil: String,
    /// De 1 à 5.
    pub profil: u8,
    /// Touche ou bouton, sous la forme utilisée en ligne de commande.
    pub touche: String,
    pub cible: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AutoProfile {
    pub programme: String,
    pub appareil: String,
    /// De 1 à 5.
    pub profil: u8,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            lancements: Vec::new(),
            automatismes: Vec::new(),
            animation: true,
            frappes: false,
            sons: Vec::new(),
            sons_evenements: false,
            degrades: Vec::new(),
            lumieres: Vec::new(),
            disposition: String::new(),
            theme: String::new(),
            langue: String::new(),
            arriere_plan: true,
            demarrage_demande: false,
        }
    }
}

impl Preferences {
    /// Son et volume choisis pour un profil du clavier.
    pub fn typing_sound(&self, slot: u8) -> Option<(Sound, u8)> {
        let found = self.sons.iter().find(|sound| sound.profil == slot + 1)?;
        Some((Sound::typing(&found.son).ok()?, found.volume.min(100)))
    }

    pub fn set_typing_sound(&mut self, slot: u8, sound: Option<(Sound, u8)>) {
        self.sons.retain(|sound| sound.profil != slot + 1);
        if let Some((sound, volume)) = sound {
            self.sons.push(TypingSound {
                profil: slot + 1,
                son: sound.slug().into(),
                volume: volume.min(100),
            });
        }
    }

    /// Dégradé personnel d'un profil du clavier, et s'il est utilisé.
    pub fn own_gradient(&self, slot: u8) -> ([Rgb; 3], bool) {
        self.degrades
            .iter()
            .find(|own| own.profil == slot + 1)
            .and_then(|own| {
                let [a, b, c] = [0, 1, 2].map(|at| Rgb::parse(&own.couleurs[at]).ok());
                Some(([a?, b?, c?], own.actif))
            })
            .unwrap_or((FIRST_GRADIENT, false))
    }

    /// Le même, seulement s'il est utilisé.
    pub fn active_gradient(&self, slot: u8) -> Option<[Rgb; 3]> {
        let (colors, active) = self.own_gradient(slot);
        active.then_some(colors)
    }

    pub fn set_own_gradient(&mut self, slot: u8, colors: [Rgb; 3], active: bool) {
        self.degrades.retain(|own| own.profil != slot + 1);
        if active || colors != FIRST_GRADIENT {
            self.degrades.push(OwnGradient {
                profil: slot + 1,
                couleurs: colors.map(|color| color.to_string()),
                actif: active,
            });
        }
    }

    /// Éclairage prêté à cet appareil ; sans lui, il garde le sien.
    pub fn ambience(&self, id: Id) -> Option<Ambience> {
        let name = id.to_string();
        self.lumieres
            .iter()
            .find(|lent| lent.appareil == name)
            .and_then(|lent| lent.ambience().ok())
    }

    pub fn set_ambience(&mut self, id: Id, ambience: Option<&Ambience>) {
        let name = id.to_string();
        self.lumieres.retain(|lent| lent.appareil != name);
        self.lumieres
            .extend(ambience.map(|ambience| Lent::new(id, ambience)));
    }

    pub fn launch(&self, model: DeviceModel, slot: u8, place: &str) -> Option<&str> {
        self.lancements
            .iter()
            .find(|launch| {
                launch.appareil == model_slug(model)
                    && launch.profil == slot + 1
                    && launch.touche == place
            })
            .map(|launch| launch.cible.as_str())
    }

    pub fn set_launch(&mut self, model: DeviceModel, slot: u8, place: &str, target: &str) {
        self.lancements.retain(|launch| {
            launch.appareil != model_slug(model)
                || launch.profil != slot + 1
                || launch.touche != place
        });
        if !target.trim().is_empty() {
            self.lancements.push(Launch {
                appareil: model_slug(model).into(),
                profil: slot + 1,
                touche: place.into(),
                cible: target.trim().into(),
            });
        }
    }
}

/// Lit les cinq profils et les réglages communs, puis les enregistre.
pub fn backup_device(
    port: &mut (impl Port + ?Sized),
    model: DeviceModel,
    path: &Path,
) -> Result<()> {
    let profils = (0..5)
        .map(|slot| {
            let profile = Profile::read(port, model, slot)?;
            Ok(ProfileFile::new(&format!("Profil {}", slot + 1), &profile))
        })
        .collect::<Result<_>>()?;
    let capteur = match model {
        DeviceModel::KoneIi => {
            let sensor = kone::read_sensor(port)?;
            Some(SensorFile {
                decollage: sensor.lift_off as u8,
                anti_rebond_ms: sensor.debounce_ms,
            })
        }
        DeviceModel::VulcanPro => None,
    };
    let file = BackupFile {
        format: BACKUP_FORMAT.into(),
        version: VERSION,
        appareil: model_slug(model).into(),
        profil_actif: link::read_active(port)? + 1,
        profils,
        capteur,
    };
    write_json(path, &file)
}

/// Remet une sauvegarde complète. Le fichier est contrôlé en entier d'abord.
pub fn restore_device(
    port: &mut (impl Port + ?Sized),
    model: DeviceModel,
    path: &Path,
    store: &Store,
) -> Result<()> {
    let file: BackupFile = read_json(path)?;
    if file.format != BACKUP_FORMAT || file.version != VERSION {
        return Err(Error::File(
            "ce n’est pas une sauvegarde de cette application".into(),
        ));
    }
    if model_from_slug(&file.appareil)? != model {
        return Err(Error::File(format!(
            "cette sauvegarde n’est pas celle de {model}"
        )));
    }
    if file.profils.len() != 5 || !(1..=5).contains(&file.profil_actif) {
        return Err(Error::File("sauvegarde incomplète".into()));
    }
    let profiles = file
        .profils
        .into_iter()
        .map(|profile| profile.into_profile().map(|(_, profile)| profile))
        .collect::<Result<Vec<_>>>()?;
    if profiles.iter().any(|profile| profile.model() != model) {
        return Err(Error::File("sauvegarde incohérente".into()));
    }
    let sensor = match file.capteur {
        Some(sensor) => Some(kone::Sensor {
            lift_off: *kone::LiftOff::ALL
                .get(usize::from(sensor.decollage))
                .ok_or_else(|| Error::File("distance de décollage inconnue".into()))?,
            debounce_ms: sensor.anti_rebond_ms,
        }),
        None => None,
    };
    for (slot, profile) in (0u8..).zip(&profiles) {
        crate::profile::apply(port, slot, None, profile, |before| {
            store.backup_slot(slot, before)
        })?;
    }
    if let (DeviceModel::KoneIi, Some(sensor)) = (model, sensor) {
        kone::write_sensor(port, sensor)?;
    }
    if link::read_active(port)? != file.profil_actif - 1 {
        link::write_active(port, file.profil_actif - 1)?;
    }
    Ok(())
}
