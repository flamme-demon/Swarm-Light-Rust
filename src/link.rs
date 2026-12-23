//! Échanges de réglages communs aux deux appareils.
//!
//! Les deux modèles parlent le même dialecte : une commande `SET_FEATURE`, un
//! accusé dans le rapport `04`, puis un `GET_FEATURE` éventuel. Les blocs se
//! terminent par la somme 16 bits de leurs octets, en petit-boutiste.

use std::fmt;
use std::time::Duration;

use crate::DeviceModel;

pub type Result<T> = std::result::Result<T, Error>;

/// Début du message d'un accès refusé : la fenêtre l'explique à sa façon.
pub const DENIED: &str = "accès refusé à ";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Aucun appareil de ce modèle n'est branché.
    NotFound(DeviceModel),
    /// L'interface existe mais les droits manquent (règle udev absente).
    Access(String),
    /// L'appareil a disparu pendant l'échange.
    Disconnected(String),
    /// Une autre instance tient l'interface de réglage.
    Locked(DeviceModel),
    /// L'appareil a répondu « échec » à la commande.
    Refused,
    /// L'appareil est resté occupé jusqu'au bout de l'attente.
    Timeout,
    /// Réponse inattendue : longueur, identifiant ou somme.
    Protocol(String),
    /// Valeur refusée avant tout envoi.
    Invalid(String),
    /// La relecture ne correspond pas à ce qui a été envoyé.
    Mismatch(String),
    /// Écriture interrompue ; `restored` dit si l'ancien profil a été remis.
    Unapplied { cause: Box<Error>, restored: bool },
    /// Mise à jour interrompue après l'effacement : la souris attend son image.
    Flash(Box<Error>),
    /// Fichier illisible ou impossible à écrire.
    File(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound(model) => write!(f, "{model} n’est pas branché"),
            Self::Access(what) => write!(
                f,
                "{DENIED}{what} : {}",
                if cfg!(windows) {
                    "fermez Swarm puis rebranchez l’appareil"
                } else {
                    "installez les règles de packaging/linux puis rebranchez l’appareil"
                }
            ),
            Self::Disconnected(detail) => write!(f, "appareil débranché ({detail})"),
            Self::Locked(model) => write!(f, "une autre fenêtre ou commande utilise déjà {model}"),
            Self::Refused => f.write_str("l’appareil a refusé la commande"),
            Self::Timeout => f.write_str("l’appareil est resté occupé trop longtemps"),
            Self::Protocol(detail) => write!(f, "réponse inattendue de l’appareil : {detail}"),
            Self::Invalid(detail) => f.write_str(detail),
            Self::Mismatch(detail) => write!(
                f,
                "la relecture ne correspond pas au réglage envoyé : {detail}"
            ),
            Self::Unapplied {
                cause,
                restored: true,
            } => {
                write!(f, "{cause}. Les réglages précédents ont été remis")
            }
            Self::Unapplied {
                cause,
                restored: false,
            } => write!(
                f,
                "{cause}. Les réglages précédents n’ont pas pu être remis, mais une copie en a été gardée"
            ),
            Self::Flash(cause) => write!(
                f,
                "{cause}. L’installation n’est pas finie : débranchez la souris, rebranchez-la, puis relancez l’installation"
            ),
            Self::File(detail) => write!(f, "fichier : {detail}"),
        }
    }
}

impl std::error::Error for Error {}

pub fn invalid<T>(detail: impl Into<String>) -> Result<T> {
    Err(Error::Invalid(detail.into()))
}

/// Accès brut aux rapports de réglage. Le matériel réel et le simulateur des
/// tests l'implémentent tous les deux.
pub trait Port {
    fn set(&mut self, report: &[u8]) -> Result<()>;
    fn get(&mut self, id: u8, len: usize) -> Result<Vec<u8>>;
    fn pause(&mut self, duration: Duration) {
        std::thread::sleep(duration);
    }
}

impl<P: Port + ?Sized> Port for Box<P> {
    fn set(&mut self, report: &[u8]) -> Result<()> {
        (**self).set(report)
    }
    fn get(&mut self, id: u8, len: usize) -> Result<Vec<u8>> {
        (**self).get(id, len)
    }
    fn pause(&mut self, duration: Duration) {
        (**self).pause(duration);
    }
}

const ACK: u8 = 0x04;
const ACK_LEN: usize = 4;
const ACK_ATTEMPTS: usize = 30;
const READ_ACK_DELAY: Duration = Duration::from_millis(10);
const WRITE_ACK_DELAY: Duration = Duration::from_millis(150);

fn wait_ack(port: &mut (impl Port + ?Sized), delay: Duration) -> Result<()> {
    wait_done(port, delay, ACK_ATTEMPTS)
}

/// Interroge l'appareil jusqu'à ce qu'il ne soit plus occupé.
pub fn wait_done(port: &mut (impl Port + ?Sized), delay: Duration, attempts: usize) -> Result<()> {
    for _ in 0..attempts {
        port.pause(delay);
        let ack = port.get(ACK, ACK_LEN)?;
        if ack.len() != ACK_LEN || ack[0] != ACK {
            return Err(Error::Protocol("accusé de réception mal formé".into()));
        }
        match ack[1] {
            1 => return Ok(()),
            2 => return Err(Error::Refused),
            3 => {}
            status => return Err(Error::Protocol(format!("accusé inconnu 0x{status:02x}"))),
        }
    }
    Err(Error::Timeout)
}

/// Lit un rapport sans sélection préalable.
pub fn read_plain(port: &mut (impl Port + ?Sized), id: u8, len: usize) -> Result<Vec<u8>> {
    let report = port.get(id, len)?;
    if report.len() != len || report[0] != id {
        return Err(Error::Protocol(format!(
            "rapport 0x{id:02x} : {} octets reçus au lieu de {len}",
            report.len()
        )));
    }
    Ok(report)
}

/// Désigne un bloc par `04 profil quoi détail`, puis le lit.
pub fn read_selected(
    port: &mut (impl Port + ?Sized),
    select: [u8; 3],
    id: u8,
    len: usize,
) -> Result<Vec<u8>> {
    port.set(&[ACK, select[0], select[1], select[2]])?;
    wait_ack(port, READ_ACK_DELAY)?;
    port.pause(READ_ACK_DELAY);
    read_plain(port, id, len)
}

/// Envoie un bloc et attend que l'appareil l'ait enregistré.
pub fn write(port: &mut (impl Port + ?Sized), report: &[u8]) -> Result<()> {
    port.set(report)?;
    wait_ack(port, WRITE_ACK_DELAY)
}

pub fn sum(bytes: &[u8]) -> u16 {
    bytes
        .iter()
        .fold(0u16, |total, byte| total.wrapping_add(u16::from(*byte)))
}

/// Bloc de réglages conservé tel que lu : les octets dont le rôle n'est pas
/// établi restent intacts, seuls les champs connus sont modifiés.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    bytes: Vec<u8>,
}

impl Block {
    /// Contrôle identifiant, longueur annoncée, longueur reçue et somme.
    pub fn parse(bytes: Vec<u8>, id: u8, len: usize, wide_len: bool) -> Result<Self> {
        let announced = match (bytes.len() >= 3, wide_len) {
            (false, _) => 0,
            (true, true) => usize::from(u16::from_le_bytes([bytes[1], bytes[2]])),
            (true, false) => usize::from(bytes[1]),
        };
        if bytes.len() != len || bytes[0] != id || announced != len {
            return Err(Error::Protocol(format!("bloc 0x{id:02x} mal formé")));
        }
        let block = Self { bytes };
        if block.u16(len - 2) != sum(&block.bytes[..len - 2]) {
            return Err(Error::Protocol(format!("somme du bloc 0x{id:02x} fausse")));
        }
        Ok(block)
    }

    pub fn u8(&self, at: usize) -> u8 {
        self.bytes[at]
    }

    pub fn u16(&self, at: usize) -> u16 {
        u16::from_le_bytes([self.bytes[at], self.bytes[at + 1]])
    }

    pub fn slice(&self, at: usize, len: usize) -> &[u8] {
        &self.bytes[at..at + len]
    }

    pub fn put(&mut self, at: usize, values: &[u8]) {
        self.bytes[at..at + values.len()].copy_from_slice(values);
        self.seal();
    }

    pub fn put_u16(&mut self, at: usize, value: u16) {
        self.put(at, &value.to_le_bytes());
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    fn seal(&mut self) {
        let end = self.bytes.len() - 2;
        let total = sum(&self.bytes[..end]);
        self.bytes[end..].copy_from_slice(&total.to_le_bytes());
    }
}

/// Construit un bloc complet (somme comprise) à partir de son contenu.
pub fn sealed(mut bytes: Vec<u8>) -> Vec<u8> {
    let end = bytes.len() - 2;
    let total = sum(&bytes[..end]);
    bytes[end..].copy_from_slice(&total.to_le_bytes());
    bytes
}

/// Numéro d'emplacement interne, de 0 à 4.
pub fn check_slot(slot: u8) -> Result<()> {
    if slot < 5 {
        Ok(())
    } else {
        invalid("le profil doit être compris entre 1 et 5")
    }
}

/// Emplacement actif dans l'appareil : rapport `05 04 actif nombre`.
pub fn read_active(port: &mut (impl Port + ?Sized)) -> Result<u8> {
    let report = read_plain(port, 0x05, 4)?;
    if report[2] >= 5 {
        return Err(Error::Protocol(format!(
            "profil actif hors plage ({})",
            report[2]
        )));
    }
    Ok(report[2])
}

pub fn write_active(port: &mut (impl Port + ?Sized), slot: u8) -> Result<()> {
    check_slot(slot)?;
    let count = read_plain(port, 0x05, 4)?[3];
    write(port, &[0x05, 0x04, slot, count])?;
    match read_active(port)? {
        now if now == slot => Ok(()),
        now => Err(Error::Mismatch(format!(
            "profil actif {} au lieu de {}",
            now + 1,
            slot + 1
        ))),
    }
}

/// Couleur 24 bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub const fn inverse(self) -> Self {
        Self(!self.0, !self.1, !self.2)
    }

    pub const fn from_u32(value: u32) -> Self {
        Self((value >> 16) as u8, (value >> 8) as u8, value as u8)
    }

    pub const fn to_u32(self) -> u32 {
        (self.0 as u32) << 16 | (self.1 as u32) << 8 | self.2 as u32
    }

    pub fn parse(text: &str) -> Result<Self> {
        let digits = text.trim().trim_start_matches('#');
        match u32::from_str_radix(digits, 16) {
            Ok(value) if digits.len() == 6 => Ok(Self::from_u32(value)),
            _ => invalid(format!("couleur « {text} » : attendu #rrggbb")),
        }
    }

    /// Mélange linéaire ; `t` vaut 0 pour `self` et 1 pour `other`.
    pub fn mix(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let one = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8;
        Self(
            one(self.0, other.0),
            one(self.1, other.1),
            one(self.2, other.2),
        )
    }

    pub fn scale(self, factor: f32) -> Self {
        Self(0, 0, 0).mix(self, factor)
    }
}

impl fmt::Display for Rgb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
    }
}
