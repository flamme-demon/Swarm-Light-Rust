//! Interfaces HID vues par Linux.
//!
//! Le noyau décrit chaque interface dans `/sys` : quelques liens à lire suffisent
//! pour trouver un appareil, sans interroger tous les périphériques USB.

use std::ffi::CString;
use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Read as _};
use std::os::fd::AsRawFd as _;
use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::catalog::{self, Id};

const CLASS: &str = "/sys/class/hidraw";

/// Une interface d'un appareil de notre liste.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    /// `/dev/hidraw…`
    pub path: PathBuf,
    pub id: Id,
    pub interface: i32,
    /// Fiche de l'interface dans `/sys`.
    entry: PathBuf,
}

impl Node {
    /// Version du microprogramme annoncée sur le port USB.
    pub fn firmware(&self) -> Option<u16> {
        let text = std::fs::read_to_string(self.entry.join("device/../../bcdDevice")).ok()?;
        u16::from_str_radix(text.trim(), 16).ok()
    }

    /// Vrai si l'interface porte cette famille de rapports. Ici, elle les porte
    /// toutes ; Windows les sépare.
    pub const fn serves(&self, _page: u16) -> bool {
        true
    }

    /// Rapports annoncés par l'interface, que tout programme peut lire.
    pub fn descriptor(&self) -> Vec<u8> {
        std::fs::read(self.entry.join("device/report_descriptor")).unwrap_or_default()
    }
}

/// Interfaces branchées en ce moment. Rien n'est ouvert.
pub fn nodes() -> Vec<Node> {
    nodes_in(Path::new(CLASS))
}

fn nodes_in(class: &Path) -> Vec<Node> {
    std::fs::read_dir(class)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| node(&entry.path()))
        .collect()
}

fn node(entry: &Path) -> Option<Node> {
    // `…/1-3/1-3:1.1/0003:1E7D:30F7.0006/hidraw/hidraw5` dit déjà tout.
    let link = std::fs::read_link(entry).ok()?;
    let device = link.ancestors().nth(2)?;
    let id = usb_identity(device.file_name()?.to_str()?)?;
    catalog::find(id)?;
    let (_, interface) = device.parent()?.file_name()?.to_str()?.rsplit_once('.')?;
    Some(Node {
        path: Path::new("/dev").join(entry.file_name()?),
        id,
        interface: interface.parse().ok()?,
        entry: entry.into(),
    })
}

/// Fabricant et produit d'un nom comme `0003:1E7D:30F7.0006` ; `0003` est l'USB.
fn usb_identity(name: &str) -> Option<Id> {
    let (vendor, rest) = name.strip_prefix("0003:")?.split_once(':')?;
    let (product, _) = rest.split_once('.')?;
    let hex = |text| u16::from_str_radix(text, 16).ok();
    Some(Id(hex(vendor)?, hex(product)?))
}

/// Vrai si la session a le droit d'ouvrir cette interface. Rien n'est ouvert.
pub fn may_open(path: &Path) -> bool {
    let Ok(path) = CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: `path` est une chaîne C valide pendant tout l'appel.
    unsafe { libc::access(path.as_ptr(), libc::R_OK | libc::W_OK) == 0 }
}

/// Linux montre tous les rapports : cette mesure ne sert qu'à Windows.
pub const fn longest_feature(_path: &Path) -> Option<usize> {
    None
}

/// Fichier à verrouiller pour tenir l'interface.
pub fn lock_file(path: &Path, _id: Id) -> std::io::Result<File> {
    File::open(path)
}

/// Interface ouverte pour écouter, sans jamais y écrire.
#[derive(Debug)]
pub struct Ear(File);

impl Ear {
    pub fn open(path: &Path) -> std::io::Result<Self> {
        OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(path)
            .map(Self)
    }

    /// Prochain rapport déjà arrivé, ou rien.
    pub fn read<'a>(&mut self, buffer: &'a mut [u8]) -> std::io::Result<Option<&'a [u8]>> {
        match self.0.read(buffer) {
            Ok(0) => Err(ErrorKind::UnexpectedEof.into()),
            Ok(len) => Ok(Some(&buffer[..len])),
            Err(error) if error.kind() == ErrorKind::WouldBlock => Ok(None),
            Err(error) => Err(error),
        }
    }
}

/// Dort jusqu'à ce qu'une des interfaces ait quelque chose à dire, ou qu'elle
/// soit débranchée. Attend au plus `timeout`.
pub fn wait<'a>(ears: impl IntoIterator<Item = &'a Ear>, timeout: Duration) {
    let mut polled: Vec<libc::pollfd> = ears
        .into_iter()
        .map(|ear| libc::pollfd {
            fd: ear.0.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        })
        .collect();
    let millis = i32::try_from(timeout.as_millis()).unwrap_or(i32::MAX);
    // SAFETY: le tableau est valide et sa longueur exacte ; les descripteurs
    // restent ouverts, `ears` les emprunte pendant l'appel.
    unsafe {
        libc::poll(polled.as_mut_ptr(), polled.len() as libc::nfds_t, millis);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use std::time::Instant;

    #[test]
    fn a_device_is_recognised_by_its_name() {
        assert_eq!(
            usb_identity("0003:1E7D:30F7.0006"),
            Some(Id(0x1e7d, 0x30f7))
        );
        // Bluetooth, et noms inattendus.
        assert_eq!(usb_identity("0005:1E7D:30F7.0006"), None);
        assert_eq!(usb_identity("0003:1E7D"), None);
        assert_eq!(usb_identity(""), None);
    }

    #[test]
    fn interfaces_are_read_from_the_system_tree() {
        let root = std::env::temp_dir().join(format!("peripheriques-sys-{}", std::process::id()));
        let class = root.join("class/hidraw");
        std::fs::create_dir_all(&class).unwrap();
        let add = |name: &str, port: &str, interface: &str, id: &str| {
            let usb = root.join("devices").join(port);
            let face = usb.join(format!("{port}:1.{interface}"));
            let hid = face.join(id);
            let place = hid.join("hidraw").join(name);
            std::fs::create_dir_all(&place).unwrap();
            std::fs::write(usb.join("bcdDevice"), "0121\n").unwrap();
            std::fs::write(hid.join("report_descriptor"), [6, 1, 0xff]).unwrap();
            symlink(&hid, place.join("device")).unwrap();
            symlink(&place, class.join(name)).unwrap();
        };
        add("hidraw4", "1-3", "1", "0003:1E7D:30F7.0006");
        add("hidraw9", "1-9", "0", "0003:046D:C52B.0001");
        let found = nodes_in(&class);
        let firmware = found.first().and_then(Node::firmware);
        let descriptor = found.first().map(Node::descriptor);
        std::fs::remove_dir_all(&root).unwrap();
        let keyboard = Node {
            path: "/dev/hidraw4".into(),
            id: Id(0x1e7d, 0x30f7),
            interface: 1,
            entry: class.join("hidraw4"),
        };
        assert_eq!(found, [keyboard]);
        assert_eq!(firmware, Some(0x0121));
        assert_eq!(descriptor, Some(vec![6, 1, 0xff]));
        assert!(nodes_in(&root).is_empty());
    }

    #[test]
    fn waiting_ends_with_the_delay() {
        let start = Instant::now();
        wait([], Duration::from_millis(30));
        assert!(start.elapsed() >= Duration::from_millis(29));
    }
}
