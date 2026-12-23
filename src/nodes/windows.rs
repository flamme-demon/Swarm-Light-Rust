//! Interfaces HID vues par Windows.
//!
//! Windows découpe chaque interface en collections, une par famille de rapports.
//! Le chemin d'une collection donne déjà l'appareil et l'interface ; son
//! identifiant matériel ajoute la version et la famille. Rien n'est ouvert.

use std::collections::VecDeque;
use std::ffi::CString;
use std::fs::{File, OpenOptions};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use hidapi::HidDevice;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_DRP_HARDWAREID, CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_Get_DevNode_Registry_PropertyW,
    CM_Get_Device_Interface_List_SizeW, CM_Get_Device_Interface_ListW, CM_LOCATE_DEVNODE_NORMAL,
    CM_Locate_DevNodeW, CR_SUCCESS,
};
use windows_sys::Win32::Devices::HumanInterfaceDevice::{
    GUID_DEVINTERFACE_HID, HIDP_CAPS, HIDP_STATUS_SUCCESS, HidD_FreePreparsedData,
    HidD_GetPreparsedData, HidP_GetCaps,
};
use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};

use crate::catalog::{self, Id};
use crate::windows::{wide, words};

/// Une collection d'un appareil de notre liste.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    /// `\\?\HID#VID_…`
    pub path: PathBuf,
    pub id: Id,
    pub interface: i32,
    firmware: Option<u16>,
    page: Option<u16>,
}

impl Node {
    /// Version du microprogramme annoncée sur le port USB.
    pub const fn firmware(&self) -> Option<u16> {
        self.firmware
    }

    /// Vrai si la collection porte cette famille de rapports.
    pub fn serves(&self, page: u16) -> bool {
        self.page == Some(page)
    }

    /// Rapports annoncés par la collection. Windows ne garde pas le texte
    /// d'origine ; la bibliothèque HID le recompose.
    pub fn descriptor(&self) -> Vec<u8> {
        let mut descriptor = vec![0; 4096];
        let read = open(&self.path)
            .ok()
            .and_then(|device| device.get_report_descriptor(&mut descriptor).ok())
            .unwrap_or(0);
        descriptor.truncate(read);
        descriptor
    }
}

/// Collections branchées en ce moment.
pub fn nodes() -> Vec<Node> {
    interfaces().iter().filter_map(|path| node(path)).collect()
}

/// Chemins de toutes les collections HID présentes.
fn interfaces() -> Vec<String> {
    // La liste peut s'allonger entre la mesure et la lecture : on recommence.
    for _ in 0..3 {
        let mut len = 0;
        // SAFETY: `len` reçoit la taille ; aucun filtre n'est donné.
        let sized = unsafe {
            CM_Get_Device_Interface_List_SizeW(
                &raw mut len,
                &GUID_DEVINTERFACE_HID,
                null(),
                CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
            )
        };
        if sized != CR_SUCCESS {
            break;
        }
        let mut buffer = vec![0u16; len as usize];
        // SAFETY: le tampon a exactement la longueur annoncée.
        let read = unsafe {
            CM_Get_Device_Interface_ListW(
                &GUID_DEVINTERFACE_HID,
                null(),
                buffer.as_mut_ptr(),
                len,
                CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
            )
        };
        if read == CR_SUCCESS {
            return words(&buffer);
        }
    }
    Vec::new()
}

fn node(path: &str) -> Option<Node> {
    let (id, interface) = identity(path)?;
    catalog::find(id)?;
    let (firmware, page) = details(&hardware_ids(path));
    Some(Node {
        path: path.into(),
        id,
        interface,
        firmware,
        page,
    })
}

/// Valeur écrite après `mark`, en hexadécimal.
fn after(text: &str, mark: &str) -> Option<u16> {
    let (_, rest) = text.split_once(mark)?;
    let digits = rest.bytes().take_while(u8::is_ascii_hexdigit).count();
    u16::from_str_radix(&rest[..digits.min(4)], 16).ok()
}

/// Appareil et interface d'un chemin comme
/// `\\?\HID#VID_1E7D&PID_30F7&MI_01&Col05#7&…`.
fn identity(path: &str) -> Option<(Id, i32)> {
    let path = path.to_ascii_uppercase();
    let id = Id(after(&path, "HID#VID_")?, after(&path, "&PID_")?);
    // Un appareil à une seule interface ne la numérote pas.
    Some((id, after(&path, "&MI_").map_or(0, i32::from)))
}

/// Version et famille de rapports d'après les identifiants matériels, comme
/// `HID\VID_1E7D&PID_30F7&REV_0121&MI_01&Col05` et `HID_DEVICE_UP:FF01_U:0001`.
fn details(ids: &[String]) -> (Option<u16>, Option<u16>) {
    let find = |mark| ids.iter().find_map(|id| after(id, mark));
    (find("&REV_"), find("HID_DEVICE_UP:"))
}

fn hardware_ids(path: &str) -> Vec<String> {
    // `\\?\HID#VID…#7&…#{…}` désigne l'appareil `HID\VID…\7&…`.
    let Some((instance, _)) = path
        .strip_prefix(r"\\?\")
        .and_then(|rest| rest.rsplit_once('#'))
    else {
        return Vec::new();
    };
    let instance = wide(&instance.replace('#', "\\"));
    let mut device = 0;
    let mut buffer = [0u16; 1024];
    let mut size = size_of_val(&buffer) as u32;
    // SAFETY: `instance` finit par zéro, et `size` est la taille du tampon en octets.
    let found = unsafe {
        CM_Locate_DevNodeW(&raw mut device, instance.as_ptr(), CM_LOCATE_DEVNODE_NORMAL)
            == CR_SUCCESS
            && CM_Get_DevNode_Registry_PropertyW(
                device,
                CM_DRP_HARDWAREID,
                null_mut(),
                buffer.as_mut_ptr().cast(),
                &raw mut size,
                0,
            ) == CR_SUCCESS
    };
    if found { words(&buffer) } else { Vec::new() }
}

/// Windows n'interdit que les collections de frappe et de pointeur, et
/// l'application n'ouvre jamais celles-là.
pub const fn may_open(_path: &Path) -> bool {
    true
}

/// Fichier à verrouiller pour tenir l'interface : Windows ne sait pas
/// verrouiller la collection elle-même.
pub fn lock_file(_path: &Path, id: Id) -> std::io::Result<File> {
    let folder = crate::windows::data_folder()
        .ok_or(ErrorKind::NotFound)?
        .join("verrous");
    std::fs::create_dir_all(&folder)?;
    let name = format!("{:04x}-{:04x}.verrou", id.0, id.1);
    OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(folder.join(name))
}

fn open(path: &Path) -> std::io::Result<HidDevice> {
    let name = CString::new(path.to_string_lossy().as_bytes())?;
    crate::hid::library()
        .map_err(std::io::Error::other)?
        .open_path(&name)
        .map_err(std::io::Error::other)
}

/// Longueur du plus long rapport de réglage que la collection accepte.
pub fn longest_feature(path: &Path) -> Option<usize> {
    let name = wide(&path.to_string_lossy());
    // SAFETY: `name` finit par zéro ; tout ce qui est ouvert est refermé.
    unsafe {
        // Sans droit demandé : la collection se décrit, sans rien échanger.
        let device = CreateFileW(
            name.as_ptr(),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            null(),
            OPEN_EXISTING,
            0,
            null_mut(),
        );
        if device == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut data = 0;
        let mut found = None;
        if HidD_GetPreparsedData(device, &raw mut data) {
            let mut caps: HIDP_CAPS = std::mem::zeroed();
            if HidP_GetCaps(data, &raw mut caps) == HIDP_STATUS_SUCCESS {
                found = Some(usize::from(caps.FeatureReportByteLength));
            }
            HidD_FreePreparsedData(data);
        }
        CloseHandle(device);
        found
    }
}

type Reports = VecDeque<std::io::Result<Vec<u8>>>;

/// Sonne quand un rapport arrive, pour toutes les écoutes à la fois.
static ARRIVED: (Mutex<()>, Condvar) = (Mutex::new(()), Condvar::new());

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Interface ouverte pour écouter, sans jamais y écrire. Un fil attend les
/// rapports ; il s'arrête avec l'écoute.
#[derive(Debug)]
pub struct Ear {
    reports: Arc<Mutex<Reports>>,
    stop: Arc<AtomicBool>,
}

impl Ear {
    pub fn open(path: &Path) -> std::io::Result<Self> {
        let device = open(path)?;
        let ear = Self {
            reports: Arc::default(),
            stop: Arc::default(),
        };
        let (reports, stop) = (Arc::clone(&ear.reports), Arc::clone(&ear.stop));
        std::thread::spawn(move || {
            let mut buffer = [0; 64];
            while !stop.load(Ordering::Relaxed) {
                let report = match device.read_timeout(&mut buffer, 1000) {
                    Ok(0) => continue,
                    Ok(len) => Ok(buffer[..len].to_vec()),
                    Err(error) => Err(std::io::Error::other(error)),
                };
                let lost = report.is_err();
                {
                    let mut waiting = lock(&reports);
                    // Personne n'écoute plus depuis longtemps : le plus vieux part.
                    if waiting.len() >= 256 {
                        waiting.pop_front();
                    }
                    waiting.push_back(report);
                }
                drop(lock(&ARRIVED.0));
                ARRIVED.1.notify_all();
                if lost {
                    break;
                }
            }
        });
        Ok(ear)
    }

    /// Prochain rapport déjà arrivé, ou rien.
    pub fn read<'a>(&mut self, buffer: &'a mut [u8]) -> std::io::Result<Option<&'a [u8]>> {
        match lock(&self.reports).pop_front() {
            None => Ok(None),
            Some(Err(error)) => Err(error),
            Some(Ok(report)) => {
                let len = report.len().min(buffer.len());
                buffer[..len].copy_from_slice(&report[..len]);
                Ok(Some(&buffer[..len]))
            }
        }
    }
}

impl Drop for Ear {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Dort jusqu'à ce qu'une des interfaces ait quelque chose à dire, ou qu'elle
/// soit débranchée. Attend au plus `timeout`.
pub fn wait<'a>(ears: impl IntoIterator<Item = &'a Ear>, timeout: Duration) {
    let ears: Vec<&Ear> = ears.into_iter().collect();
    let end = Instant::now() + timeout;
    let mut turn = lock(&ARRIVED.0);
    // Le fil sonne après avoir rangé son rapport, et il lui faut ce verrou :
    // rien ne peut arriver entre ce regard et l'attente.
    while ears.iter().all(|ear| lock(&ear.reports).is_empty()) {
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return;
        }
        turn = ARRIVED
            .1
            .wait_timeout(turn, left)
            .unwrap_or_else(PoisonError::into_inner)
            .0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_names_the_device_and_its_interface() {
        let path = r"\\?\hid#vid_1e7d&pid_30f7&mi_01&col05#7&2f1a0b3&0&0004#{4d1e55b2-f16f-11cf-88cb-001111000030}";
        assert_eq!(identity(path), Some((Id(0x1e7d, 0x30f7), 1)));
        let single = r"\\?\HID#VID_1E7D&PID_2E2C#6&1#{4d1e55b2}";
        assert_eq!(identity(single), Some((Id(0x1e7d, 0x2e2c), 0)));
        assert_eq!(identity(r"\\?\HID#{00001812}_VID&021e7d_PID&30f7#8"), None);
        assert_eq!(identity(""), None);
    }

    #[test]
    fn hardware_names_give_the_version_and_the_family() {
        let ids = [
            r"HID\VID_1E7D&PID_30F7&REV_0121&MI_01&Col05",
            r"HID\VID_1E7D&PID_30F7&MI_01&Col05",
            r"HID\VID_1E7D&UP:FF01_U:0001",
            "HID_DEVICE_UP:FF01_U:0001",
            "HID_DEVICE",
        ]
        .map(String::from);
        assert_eq!(details(&ids), (Some(0x0121), Some(0xff01)));
        assert_eq!(details(&[]), (None, None));
    }

    #[test]
    fn listing_devices_never_fails() {
        // Une machine d'essai n'a pas ces appareils, mais la liste doit se lire.
        assert!(nodes().iter().all(|node| catalog::find(node.id).is_some()));
        assert!(hardware_ids(r"\\?\HID#VID_0000&PID_0000#0#{0}").is_empty());
    }

    #[test]
    fn waiting_ends_with_the_delay() {
        let start = Instant::now();
        wait([], Duration::from_millis(30));
        assert!(start.elapsed() >= Duration::from_millis(29));
    }
}
