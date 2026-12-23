//! Accès au matériel : inventaire, ouverture vérifiée et rapports HID.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::ffi::CString;
use std::fs::{File, TryLockError};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::Duration;

use hidapi::{HidApi, HidDevice, HidError};

use crate::catalog::{self, Id, MODELS, Model};
use crate::firmware::{Bus, Mode, Version, Wire};
use crate::lamp::{self, Image, Lamp};
use crate::link::{self, Error, Port, Result, Rgb};
use crate::nodes::{self, Ear, Node, nodes};
use crate::{DeviceModel, DeviceStatus};

/// Rôle d'une interface USB de l'appareil.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// Rapports de réglage.
    Settings,
    /// Signaux destinés à l'ordinateur (fonctions logicielles, changements).
    Events,
    /// Trames de couleur envoyées en direct au clavier.
    Lights,
    /// Mise à jour du microprogramme de la souris.
    Firmware,
    /// Frappes du clavier : le rapport de base, puis celui à touches multiples.
    Typing,
    MoreTyping,
}

impl Role {
    const fn label(self) -> &'static str {
        match self {
            Self::Settings => "l’interface de réglage",
            Self::Events => "l’interface des actions (règle facultative)",
            Self::Lights => "l’interface lumineuse (règle facultative)",
            Self::Firmware => "l’interface de mise à jour",
            Self::Typing | Self::MoreTyping => "la frappe (règle facultative)",
        }
    }
}

pub const fn interface_number(model: DeviceModel, role: Role) -> Option<i32> {
    match (model, role) {
        (DeviceModel::VulcanPro, Role::Settings | Role::Events) => Some(1),
        (DeviceModel::VulcanPro, Role::Lights) => Some(3),
        (DeviceModel::VulcanPro, Role::Typing) => Some(0),
        (DeviceModel::VulcanPro, Role::MoreTyping) => Some(2),
        (DeviceModel::VulcanPro, Role::Firmware)
        | (DeviceModel::KoneIi, Role::Lights | Role::Typing | Role::MoreTyping) => None,
        (DeviceModel::KoneIi, Role::Settings) => Some(3),
        (DeviceModel::KoneIi, Role::Events) => Some(2),
        (DeviceModel::KoneIi, Role::Firmware) => Some(1),
    }
}

impl Role {
    /// Famille de rapports : Windows ouvre chacune à part.
    const fn page(self) -> u16 {
        match self {
            Self::Settings => 0xff01,
            Self::Events => 0xff02,
            Self::Lights | Self::Firmware => 0xff00,
            Self::Typing | Self::MoreTyping => 1,
        }
    }
}

/// Rapports de réglage dont l'application dépend, avec leur longueur.
const fn required_features(model: DeviceModel) -> &'static [(u8, usize)] {
    match model {
        DeviceModel::VulcanPro => &[
            (0x04, 4),
            (0x05, 4),
            (0x06, 134),
            (0x07, 11),
            (0x08, 1044),
            (0x0a, 125),
            (0x0b, 45),
            (0x0c, 85),
            (0x0e, 5),
            (0x10, 16),
            (0x11, 371),
        ],
        DeviceModel::KoneIi => &[
            (0x04, 4),
            (0x05, 4),
            (0x06, 69),
            (0x07, 101),
            (0x08, 1043),
            (0x09, 9),
            (0x0f, 6),
            (0x10, 16),
            (0x11, 17),
        ],
    }
}

/// Longueur du plus long rapport de réglage de ce modèle.
fn longest(model: DeviceModel) -> Option<usize> {
    required_features(model).iter().map(|(_, len)| *len).max()
}

fn hid_error(error: HidError) -> Error {
    let text = match error {
        HidError::HidApiError { message } => message,
        HidError::IoError { error } => return io_error(&error, "l’interface HID"),
        other => other.to_string(),
    };
    let ends = |list: &[&str]| list.iter().any(|suffix| text.ends_with(suffix));
    // Windows traduit ses messages, mais donne toujours le numéro de l'erreur.
    let coded = |list: &[u32]| {
        cfg!(windows)
            && list
                .iter()
                .any(|code| text.contains(&format!("(0x{code:08X})")))
    };
    if ends(&["Permission denied", "Operation not permitted"]) || coded(&[5, 32]) {
        Error::Access(Role::Settings.label().into())
    } else if ends(&[
        "No such device",
        "No such device or address",
        "No such file or directory",
        "Transport endpoint is not connected",
        "Cannot send after transport endpoint shutdown",
    ]) || coded(&[2, 3, 433, 995, 1167])
    {
        Error::Disconnected(text)
    } else {
        Error::Protocol(text)
    }
}

fn io_error(error: &std::io::Error, what: &str) -> Error {
    match error.kind() {
        ErrorKind::PermissionDenied => Error::Access(what.into()),
        ErrorKind::NotFound | ErrorKind::BrokenPipe | ErrorKind::UnexpectedEof => {
            Error::Disconnected(error.to_string())
        }
        _ => Error::Protocol(error.to_string()),
    }
}

/// Énumère les deux modèles réglés en entier, sans ouvrir aucune interface.
pub fn scan() -> Result<[DeviceStatus; 2]> {
    let nodes = nodes();
    Ok(DeviceModel::ALL.map(|model| {
        let ours = || nodes.iter().filter(|node| node.id == model.id());
        DeviceStatus {
            interfaces: ours().count(),
            firmware: ours().next().and_then(Node::firmware),
            ..DeviceStatus::absent(model)
        }
    }))
}

fn find(model: DeviceModel, role: Role) -> Result<PathBuf> {
    let number = interface_number(model, role)
        .ok_or_else(|| Error::Invalid(format!("{model} n’a pas cette interface")))?;
    let mut nodes = nodes();
    nodes.retain(|node| node.id == model.id());
    if nodes.is_empty() {
        return Err(Error::NotFound(model));
    }
    nodes.retain(|node| node.interface == number && node.serves(role.page()));
    match nodes.len() {
        0 => Err(Error::Protocol(format!("interface {number} absente"))),
        1 => Ok(nodes.remove(0).path),
        _ => Err(Error::Invalid(format!(
            "plusieurs {model} sont branchés : n’en gardez qu’un"
        ))),
    }
}

/// Le chemin a pu changer de propriétaire entre l'inventaire et l'ouverture.
fn confirm(model: DeviceModel, role: Role, path: &Path) -> Result<()> {
    if find(model, role)? == path {
        Ok(())
    } else {
        Err(Error::Protocol(
            "l’appareil ouvert n’est pas celui attendu".into(),
        ))
    }
}

/// Vrai si la session a le droit d'ouvrir cette interface. Rien n'est ouvert.
pub fn allowed(model: DeviceModel, role: Role) -> bool {
    find(model, role).is_ok_and(|path| nodes::may_open(&path))
}

fn c_path(path: &Path) -> Result<CString> {
    CString::new(path.as_os_str().as_encoded_bytes())
        .map_err(|error| Error::Protocol(error.to_string()))
}

/// Bibliothèque HID, préparée une seule fois : elle fouille tous les appareils
/// USB à chaque préparation, soit plus de dix millisecondes de calcul.
pub(crate) fn library() -> Result<&'static HidApi> {
    static LIBRARY: OnceLock<HidApi> = OnceLock::new();
    if let Some(api) = LIBRARY.get() {
        return Ok(api);
    }
    let api = HidApi::new().map_err(hid_error)?;
    Ok(LIBRARY.get_or_init(|| api))
}

fn open_device(model: DeviceModel, role: Role, path: &Path) -> Result<HidDevice> {
    let device = library()?
        .open_path(&c_path(path)?)
        .map_err(|error| match hid_error(error) {
            Error::Access(_) => Error::Access(role.label().into()),
            other => other,
        })?;
    confirm(model, role, path)?;
    Ok(device)
}

fn listen(model: DeviceModel, role: Role) -> Result<Ear> {
    let path = find(model, role)?;
    let ear = Ear::open(&path).map_err(|error| io_error(&error, role.label()))?;
    confirm(model, role, &path)?;
    Ok(ear)
}

/// Rapports annoncés par un descripteur HID, avec leur longueur en octets.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Reports {
    /// Usages des collections principales : page, puis numéro.
    pub uses: Vec<(u16, u16)>,
    pub inputs: BTreeMap<u8, usize>,
    pub outputs: BTreeMap<u8, usize>,
    pub features: BTreeMap<u8, usize>,
}

impl Reports {
    pub fn parse(descriptor: &[u8]) -> Self {
        let mut found = Self::default();
        let (mut id, mut size, mut count) = (0u8, 0usize, 0usize);
        let (mut page, mut usage, mut depth) = (0u16, 0u16, 0usize);
        let mut at = 0;
        while at < descriptor.len() {
            let prefix = descriptor[at];
            if prefix == 0xfe {
                // Élément long : sa taille suit le préfixe.
                at += 3 + descriptor.get(at + 1).map_or(0, |len| usize::from(*len));
                continue;
            }
            let len = [0, 1, 2, 4][usize::from(prefix & 3)];
            let Some(data) = descriptor.get(at + 1..at + 1 + len) else {
                break;
            };
            let value = data
                .iter()
                .rev()
                .fold(0usize, |value, byte| value << 8 | usize::from(*byte));
            let add = |list: &mut BTreeMap<u8, usize>| {
                let bits = list.entry(id).or_insert(0);
                *bits = bits.saturating_add(size.saturating_mul(count));
            };
            match prefix & 0xfc {
                0x04 => page = value as u16,
                0x08 => usage = value as u16,
                0x84 => id = value as u8,
                0x74 => size = value,
                0x94 => count = value,
                0x80 => add(&mut found.inputs),
                0x90 => add(&mut found.outputs),
                0xb0 => add(&mut found.features),
                0xa0 => {
                    if depth == 0 {
                        found.uses.push((page, usage));
                    }
                    depth += 1;
                }
                0xc0 => depth = depth.saturating_sub(1),
                _ => {}
            }
            at += 1 + len;
        }
        for list in [&mut found.inputs, &mut found.outputs, &mut found.features] {
            for (id, bits) in list {
                // Un numéro, quand il existe, s'ajoute au contenu.
                *bits = *bits / 8 + usize::from(*id != 0);
            }
        }
        found
    }
}

static KEYBOARD: Mutex<()> = Mutex::new(());
static MOUSE: Mutex<()> = Mutex::new(());

/// Tient l'interface pendant tout un échange : une commande de sélection reste
/// valable jusqu'à la suivante, un autre programme ne doit pas s'intercaler.
struct Exclusive {
    _file: File,
    _local: MutexGuard<'static, ()>,
}

impl Exclusive {
    fn acquire(model: DeviceModel, path: &Path) -> Result<Self> {
        let channel = match model {
            DeviceModel::VulcanPro => &KEYBOARD,
            DeviceModel::KoneIi => &MOUSE,
        };
        let local = channel
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let file = nodes::lock_file(path, model.id())
            .map_err(|error| io_error(&error, "l’interface de réglage"))?;
        // Un autre processus ne tient l'interface que le temps d'un échange.
        for attempt in 0.. {
            match file.try_lock() {
                Ok(()) => break,
                Err(TryLockError::WouldBlock) if attempt < 40 => {
                    std::thread::sleep(Duration::from_millis(100));
                }
                Err(TryLockError::WouldBlock) => return Err(Error::Locked(model)),
                Err(TryLockError::Error(error)) => {
                    return Err(io_error(&error, "l’interface de réglage"));
                }
            }
        }
        Ok(Self {
            _file: file,
            _local: local,
        })
    }
}

/// Interface de réglage ouverte, vérifiée et réservée.
pub struct SettingsPort {
    device: RawPort,
    _exclusive: Exclusive,
}

pub fn open(model: DeviceModel) -> Result<SettingsPort> {
    let path = find(model, Role::Settings)?;
    let exclusive = Exclusive::acquire(model, &path)?;
    let device = open_device(model, Role::Settings, &path)?;
    let mut descriptor = vec![0u8; 4096];
    let len = device
        .get_report_descriptor(&mut descriptor)
        .map_err(hid_error)?;
    let lengths = Reports::parse(&descriptor[..len]).features;
    // Windows ne montre pas forcément les rapports déclarés sans usage. Il en
    // donne alors le plus long, et vérifie la longueur de chaque lecture.
    let hidden = lengths.is_empty() && nodes::longest_feature(&path) == longest(model);
    for (id, wanted) in required_features(model) {
        if lengths.get(id) != Some(wanted) && !hidden {
            return Err(Error::Protocol(format!(
                "ce microprogramme n’a pas le format connu (rapport 0x{id:02x})"
            )));
        }
    }
    Ok(SettingsPort {
        device: RawPort(device),
        _exclusive: exclusive,
    })
}

impl Port for RawPort {
    fn set(&mut self, report: &[u8]) -> Result<()> {
        self.0.send_feature_report(report).map_err(hid_error)
    }

    fn get(&mut self, id: u8, len: usize) -> Result<Vec<u8>> {
        let mut buffer = vec![0u8; len];
        buffer[0] = id;
        let received = self.0.get_feature_report(&mut buffer).map_err(hid_error)?;
        buffer.truncate(received);
        Ok(buffer)
    }
}

impl Port for SettingsPort {
    fn set(&mut self, report: &[u8]) -> Result<()> {
        self.device.set(report)
    }

    fn get(&mut self, id: u8, len: usize) -> Result<Vec<u8>> {
        self.device.get(id, len)
    }
}

/// Signal d'un appareil : `03 00 type a b c …`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Signal(pub [u8; 8]);

/// Ce que l'interface de signaux apprend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Heard {
    Signal(Signal),
    /// Touche multimédia enfoncée, par son code de la norme HID.
    Media(u16),
}

/// Trie un rapport reçu. Les frappes et les mouvements sont ignorés sur place :
/// rien n'en est conservé ni transmis.
pub fn hear(model: DeviceModel, report: &[u8]) -> Option<Heard> {
    let media = match model {
        DeviceModel::VulcanPro => 0x42,
        DeviceModel::KoneIi => 0x06,
    };
    match report {
        [0x03, ..] if report.len() >= 6 => {
            let mut signal = [0u8; 8];
            let len = report.len().min(8);
            signal[..len].copy_from_slice(&report[..len]);
            Some(Heard::Signal(Signal(signal)))
        }
        [id, low, high, ..] if *id == media => {
            let usage = u16::from_le_bytes([*low, *high]);
            // Zéro : la touche est relâchée.
            (usage != 0).then_some(Heard::Media(usage))
        }
        _ => None,
    }
}

/// Signaux d'un appareil.
pub struct EventPort(Ear, DeviceModel);

pub fn open_events(model: DeviceModel) -> Result<EventPort> {
    listen(model, Role::Events).map(|ear| EventPort(ear, model))
}

impl EventPort {
    /// Prochain signal utile déjà arrivé, ou rien.
    pub fn heard(&mut self) -> Result<Option<Heard>> {
        let mut buffer = [0u8; 64];
        while let Some(report) = self.0.read(&mut buffer).map_err(lost)? {
            if let Some(heard) = hear(self.1, report) {
                return Ok(Some(heard));
            }
        }
        Ok(None)
    }
}

/// Dort jusqu'au prochain signal d'un de ces appareils, au plus `timeout`.
pub fn wait_events<'a>(ports: impl IntoIterator<Item = &'a EventPort>, timeout: Duration) {
    nodes::wait(ports.into_iter().map(|port| &port.0), timeout);
}

/// Une écoute ne s'interrompt que si l'appareil est parti.
fn lost(error: std::io::Error) -> Error {
    Error::Disconnected(error.to_string())
}

/// Interface des trames de couleur du clavier.
pub struct LightPort(HidDevice);

pub fn open_lights() -> Result<LightPort> {
    let path = find(DeviceModel::VulcanPro, Role::Lights)?;
    open_device(DeviceModel::VulcanPro, Role::Lights, &path).map(LightPort)
}

impl LightPort {
    pub fn send(&self, packets: &[[u8; 64]]) -> Result<()> {
        for packet in packets {
            let mut report = [0u8; 65];
            report[1..].copy_from_slice(packet);
            self.0.write(&report).map_err(hid_error)?;
        }
        Ok(())
    }
}

/// Ce qu'on peut faire de la lumière d'un modèle simplement reconnu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Light {
    /// Aucune façon connue et sans trace de la prêter.
    Unknown,
    /// L'appareil n'annonce pas les rapports attendus : rien ne lui est envoyé.
    Different,
    /// La session n'a pas le droit d'ouvrir ses interfaces.
    Denied,
    Ready,
}

/// Modèle simplement reconnu, branché en ce moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Found {
    pub model: &'static Model,
    pub firmware: Option<u16>,
    pub light: Light,
}

/// Autres modèles branchés, dans l'ordre de la liste. Rien n'est ouvert.
pub fn others() -> Vec<Found> {
    let nodes = nodes();
    let plugged =
        |model: &&Model| model.full().is_none() && nodes.iter().any(|node| node.id == model.id);
    MODELS
        .iter()
        .filter(plugged)
        .map(|model| Found {
            model,
            firmware: nodes
                .iter()
                .find(|node| node.id == model.id)
                .and_then(Node::firmware),
            light: match model.lamp {
                None => Light::Unknown,
                Some(lamp) => match lamp_paths(model.id, &lamp, &nodes) {
                    Err(_) => Light::Different,
                    Ok((settings, lights)) => {
                        if nodes::may_open(&settings)
                            && lights.is_none_or(|path| nodes::may_open(&path))
                        {
                            Light::Ready
                        } else {
                            Light::Denied
                        }
                    }
                },
            },
        })
        .collect()
}

/// Fiche technique d'un appareil branché : ce que chaque interface annonce, tel
/// que le système le montre à tout programme. Ni numéro de série, ni frappe.
pub fn sheet(id: Id) -> Option<String> {
    use std::fmt::Write as _;
    let model = catalog::find(id)?;
    let mut nodes = nodes();
    nodes.retain(|node| node.id == id);
    nodes.sort_by_key(|node| node.interface);
    let firmware = nodes.first()?.firmware().map(Version);
    let mut out = format!("{} ({id})", model.name);
    if let Some(version) = firmware {
        let _ = write!(out, ", version {version}");
    }
    let _ = writeln!(out, "\nPériphériques {}", env!("CARGO_PKG_VERSION"));
    for node in nodes {
        let descriptor = node.descriptor();
        let reports = Reports::parse(&descriptor);
        let _ = write!(out, "\ninterface {}\n  usages", node.interface);
        for (page, usage) in &reports.uses {
            let _ = write!(out, " {page:04x}:{usage:04x}");
        }
        for (name, list) in [
            ("reçus", &reports.inputs),
            ("envoyés", &reports.outputs),
            ("réglages", &reports.features),
        ] {
            if !list.is_empty() {
                let _ = write!(out, "\n  {name}");
                for (id, len) in list {
                    let _ = write!(out, " {id:02x}:{len}");
                }
            }
        }
        let _ = write!(out, "\n  descripteur ");
        for byte in descriptor {
            let _ = write!(out, "{byte:02x}");
        }
        out.push('\n');
    }
    Some(out)
}

/// Interface des réglages, puis celle des images si elle est à part. L'appareil
/// doit annoncer lui-même les rapports que l'application va lui envoyer.
fn lamp_paths(id: Id, lamp: &Lamp, nodes: &[Node]) -> Result<(PathBuf, Option<PathBuf>)> {
    let faces: Vec<(&Node, Reports)> = nodes
        .iter()
        .filter(|node| node.id == id)
        .map(|node| (node, Reports::parse(&node.descriptor())))
        .collect();
    let only = |fits: &dyn Fn(&Node, &Reports) -> bool| -> Result<PathBuf> {
        let mut fitting = faces.iter().filter(|(node, reports)| fits(node, reports));
        match (fitting.next(), fitting.next()) {
            (Some((node, _)), None) => Ok(node.path.clone()),
            (None, _) => Err(Error::Protocol(
                "cet appareil n’annonce pas les rapports attendus".into(),
            )),
            _ => Err(Error::Invalid(
                "deux appareils du même modèle sont branchés : n’en gardez qu’un".into(),
            )),
        }
    };
    let wanted = lamp.features();
    let settings = only(&|_, reports| {
        wanted
            .iter()
            .all(|(id, len)| reports.features.get(id) == Some(len))
    })?;
    let lights = lamp
        .port
        .map(|port| {
            only(&|node, reports| {
                node.interface == port && reports.outputs.get(&0) == Some(&lamp::PACKET)
            })
        })
        .transpose()?;
    Ok((settings, lights))
}

/// Lumière d'un modèle simplement reconnu, tenue par ce seul programme.
pub struct LampPort {
    lamp: Lamp,
    settings: RawPort,
    lights: Option<LightPort>,
    /// Ce microprogramme lit la taille des images à l'envers.
    swapped: bool,
    _held: File,
}

/// Rapports de réglage, sans vérification ni réservation.
struct RawPort(HidDevice);

impl LampPort {
    pub fn open(model: &'static Model) -> Result<Self> {
        let Some(lamp) = model.lamp else {
            return Err(Error::Invalid(format!(
                "{} : sa lumière ne se règle pas encore",
                model.name
            )));
        };
        let nodes = nodes();
        let paths = lamp_paths(model.id, &lamp, &nodes)?;
        let (settings, lights) = &paths;
        let what = "la lumière de cet appareil";
        let held = nodes::lock_file(settings, model.id).map_err(|error| io_error(&error, what))?;
        match held.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => {
                return Err(Error::Invalid(format!(
                    "un autre programme éclaire déjà {}",
                    model.name
                )));
            }
            Err(TryLockError::Error(error)) => return Err(io_error(&error, what)),
        }
        let open = |path: &Path| {
            library()?
                .open_path(&c_path(path)?)
                .map_err(|error| match hid_error(error) {
                    Error::Access(_) => Error::Access(what.into()),
                    other => other,
                })
        };
        let settings = RawPort(open(settings)?);
        let lights = lights.as_deref().map(open).transpose()?.map(LightPort);
        // Les chemins ont pu changer de propriétaire entre-temps.
        if lamp_paths(model.id, &lamp, &self::nodes())? != paths {
            return Err(Error::Protocol(
                "l’appareil ouvert n’est pas celui attendu".into(),
            ));
        }
        let firmware = nodes
            .iter()
            .find(|node| node.id == model.id)
            .and_then(Node::firmware);
        Ok(Self {
            lamp,
            settings,
            lights,
            swapped: model.swaps_length(firmware),
            _held: held,
        })
    }

    pub fn take(&mut self) -> Result<()> {
        self.tell(&self.lamp.take())
    }

    pub fn give(&mut self) -> Result<()> {
        self.tell(&self.lamp.give())
    }

    fn tell(&mut self, reports: &[Vec<u8>]) -> Result<()> {
        reports
            .iter()
            .try_for_each(|report| link::write(&mut self.settings, report))
    }

    pub fn pace(&self) -> Duration {
        self.lamp.pace()
    }

    pub fn show(&mut self, colors: &[(u8, Rgb)]) -> Result<()> {
        match (self.lamp.image(colors, self.swapped), &self.lights) {
            (Image::Packets(packets), Some(lights)) => lights.send(&packets),
            (Image::Report(report), _) => self.settings.set(&report),
            (Image::Packets(_), None) => Err(Error::Protocol("interface lumineuse absente".into())),
        }
    }
}

/// Touches tenues d'après un rapport. Le rapport de base commence par les
/// modificateurs, un bit chacun ; l'autre est une simple liste de codes.
pub fn held_keys(report: &[u8], base: bool) -> BTreeSet<u8> {
    let (modifiers, keys) = if base {
        (report.first().copied().unwrap_or(0), report.get(2..))
    } else {
        (0, Some(report))
    };
    let modifiers = (0..8)
        .filter(|bit| modifiers >> bit & 1 == 1)
        .map(|bit| 0xe0 + bit);
    // Les codes 1 à 3 signalent un trop-plein, pas une touche.
    let keys = keys.unwrap_or(&[]).iter().copied().filter(|code| *code > 3);
    modifiers.chain(keys).collect()
}

#[cfg(windows)]
pub use crate::windows::typing::KeyPort;

#[cfg(windows)]
pub fn open_keys() -> Result<KeyPort> {
    find(DeviceModel::VulcanPro, Role::Typing)?;
    KeyPort::open()
}

/// Écoute des frappes, ouverte seulement si l'utilisateur l'a demandé.
#[cfg(unix)]
pub struct KeyPort([(Ear, BTreeSet<u8>); 2]);

#[cfg(unix)]
pub fn open_keys() -> Result<KeyPort> {
    let open = |role| listen(DeviceModel::VulcanPro, role).map(|ear| (ear, BTreeSet::new()));
    Ok(KeyPort([open(Role::Typing)?, open(Role::MoreTyping)?]))
}

#[cfg(unix)]
impl KeyPort {
    /// Touches qui viennent d'être enfoncées. Dort au plus `timeout`.
    pub fn pressed(&mut self, timeout: Duration) -> Result<Vec<u8>> {
        if !timeout.is_zero() {
            nodes::wait(self.0.iter().map(|(ear, _)| ear), timeout);
        }
        let mut pressed = Vec::new();
        for (index, (ear, held)) in self.0.iter_mut().enumerate() {
            let mut buffer = [0u8; 64];
            while let Some(report) = ear.read(&mut buffer).map_err(lost)? {
                let now = held_keys(report, index == 0);
                pressed.extend(now.difference(held));
                *held = now;
            }
        }
        Ok(pressed)
    }
}

/// Identité USB de la Kone II dans son chargeur Holtek.
const LOADER: (u16, u16) = (0x04d9, 0xa2bd);
/// Règle facultative donnant accès au chargeur et à l'interface de mise à jour.
#[cfg(unix)]
const UPDATE_RULE: &str = "69-peripheriques-mise-a-jour.rules";

pub struct FirmwareWire(HidDevice);

/// Accès réel à la souris pendant une mise à jour.
pub struct FirmwareBus;

impl Bus for FirmwareBus {
    type Wire = FirmwareWire;

    #[cfg(windows)]
    fn ready(&self) -> Result<()> {
        Err(Error::Invalid(
            "sous Windows, installez le microprogramme avec Swarm II".into(),
        ))
    }

    #[cfg(unix)]
    fn ready(&self) -> Result<()> {
        // SAFETY: appel sans argument ni effet de bord.
        let root = unsafe { libc::geteuid() } == 0;
        let ruled = [
            "/etc/udev/rules.d",
            "/run/udev/rules.d",
            "/usr/lib/udev/rules.d",
        ]
        .iter()
        .any(|folder| Path::new(folder).join(UPDATE_RULE).exists());
        if root || ruled {
            Ok(())
        } else {
            Err(Error::Invalid(format!(
                "installez d’abord la règle packaging/linux/{UPDATE_RULE} : sans elle, la souris resterait bloquée en mode de mise à jour"
            )))
        }
    }

    fn open(&mut self, mode: Mode) -> Result<Option<FirmwareWire>> {
        if mode == Mode::Application {
            return match find(DeviceModel::KoneIi, Role::Firmware) {
                Ok(path) => open_device(DeviceModel::KoneIi, Role::Firmware, &path)
                    .map(|device| Some(FirmwareWire(device))),
                Err(Error::NotFound(_)) => Ok(None),
                Err(error) => Err(error),
            };
        }
        let api = HidApi::new().map_err(hid_error)?;
        let paths: HashSet<_> = api
            .device_list()
            .filter(|info| (info.vendor_id(), info.product_id()) == LOADER)
            .filter(|info| info.usage_page() == 0xff00)
            .map(|info| info.path().to_owned())
            .collect();
        match (paths.len(), paths.into_iter().next()) {
            (0, _) | (_, None) => Ok(None),
            (1, Some(path)) => {
                let device = api
                    .open_path(&path)
                    .map_err(|error| match hid_error(error) {
                        Error::Access(_) => Error::Access(Role::Firmware.label().into()),
                        other => other,
                    })?;
                Ok(Some(FirmwareWire(device)))
            }
            _ => Err(Error::Invalid(
                "plusieurs souris attendent une mise à jour".into(),
            )),
        }
    }
}

impl Wire for FirmwareWire {
    fn send(&mut self, packet: &[u8; 64]) -> Result<()> {
        let mut report = [0; 65];
        report[1..].copy_from_slice(packet);
        match self.0.write(&report).map_err(hid_error)? {
            65 => Ok(()),
            sent => Err(Error::Protocol(format!("{sent} octets envoyés sur 65"))),
        }
    }

    fn status(&mut self) -> Result<Option<[u8; 64]>> {
        let mut report = [0; 65];
        match self.0.get_input_report(&mut report).map_err(hid_error) {
            Ok(0) => Ok(None),
            Ok(_) => Ok(report.last_chunk().copied()),
            Err(error @ (Error::Disconnected(_) | Error::Access(_))) => Err(error),
            // La souris refuse la lecture tant que la commande n'est pas finie.
            Err(_) => Ok(None),
        }
    }

    fn receive(&mut self, timeout: Duration) -> Result<[u8; 64]> {
        let mut packet = [0; 64];
        let wait = i32::try_from(timeout.as_millis()).unwrap_or(i32::MAX);
        match self.0.read_timeout(&mut packet, wait).map_err(hid_error)? {
            64 => Ok(packet),
            0 => Err(Error::Timeout),
            len => Err(Error::Protocol(format!(
                "paquet de {len} octets au lieu de 64"
            ))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_feature_lengths_from_a_descriptor() {
        // Page constructeur, deux rapports de réglage de 3 et 1042 octets.
        let descriptor = [
            0x06, 0x01, 0xff, 0x09, 0x01, 0xa1, 0x01, 0x75, 0x08, 0x85, 0x04, 0x95, 0x03, 0xb1,
            0x02, 0x85, 0x08, 0x96, 0x12, 0x04, 0xb1, 0x02, 0xc0,
        ];
        let found = Reports::parse(&descriptor);
        assert_eq!(found.features, [(0x04, 4), (0x08, 1043)].into());
        assert_eq!(found.uses, [(0xff01, 1)]);
        assert!(found.inputs.is_empty() && found.outputs.is_empty());
    }

    #[test]
    fn reads_unnumbered_packets_from_a_descriptor() {
        // 64 octets dans chaque sens, comme l'interface lumineuse des claviers.
        let descriptor = [
            0x06, 0x00, 0xff, 0x09, 0x01, 0xa1, 0x01, 0x75, 0x08, 0x95, 0x40, 0x09, 0x01, 0x81,
            0x02, 0x09, 0x02, 0x91, 0x02, 0xc0,
        ];
        let found = Reports::parse(&descriptor);
        assert_eq!(found.uses, [(0xff00, 1)]);
        assert_eq!(found.inputs, [(0, 64)].into());
        assert_eq!(found.outputs, [(0, 64)].into());
    }

    #[test]
    fn truncated_descriptor_does_not_panic() {
        assert_eq!(Reports::parse(&[0x96, 0x12]), Reports::default());
        assert_eq!(Reports::parse(&[0xfe]), Reports::default());
    }

    #[test]
    fn typing_reports_give_the_held_keys() {
        // Maj gauche et A, puis un trop-plein.
        assert_eq!(
            held_keys(&[0x02, 0, 0x14, 0, 0, 0, 0, 0], true),
            [0x14, 0xe1].into()
        );
        assert!(held_keys(&[0, 0, 1, 1, 1, 1, 1, 1], true).is_empty());
        assert_eq!(held_keys(&[0x14, 0, 0x2c], false), [0x14, 0x2c].into());
    }
}
