//! Frappes du clavier sous Windows.
//!
//! Windows garde les collections de frappe pour lui, mais il transmet les
//! touches de chaque clavier à la fenêtre qui les demande. Un seul fil les
//! demande, seulement tant que quelqu'un écoute ; il ne retient que le nôtre et
//! n'écrit rien nulle part.

use std::collections::{BTreeSet, HashMap};
use std::ptr::{null, null_mut};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::{
    GetRawInputData, GetRawInputDeviceInfoW, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER,
    RID_INPUT, RIDEV_INPUTSINK, RIDEV_REMOVE, RIDI_DEVICENAME, RIM_TYPEKEYBOARD,
    RegisterRawInputDevices,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, GetMessageW, HWND_MESSAGE, MSG,
    PostThreadMessageW, RI_KEY_BREAK, RI_KEY_E0, RI_KEY_E1, WM_INPUT, WM_QUIT,
};

use super::{failure, wide, words};
use crate::DeviceModel;
use crate::link::{Error, Result};

/// Ceux qui écoutent, avec leur numéro.
static LISTENERS: Mutex<Vec<(u64, Sender<u8>)>> = Mutex::new(Vec::new());
/// Fil qui reçoit les touches, avec son numéro pour Windows.
type Running = Option<(u32, JoinHandle<()>)>;
/// Dernier numéro donné à une écoute, et le fil en cours.
static THREAD: Mutex<(u64, Running)> = Mutex::new((0, None));

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Écoute des frappes, ouverte seulement si l'utilisateur l'a demandé.
pub struct KeyPort {
    number: u64,
    keys: Receiver<u8>,
}

impl KeyPort {
    pub fn open() -> Result<Self> {
        let mut thread = lock(&THREAD);
        thread.0 += 1;
        let number = thread.0;
        let (sender, keys) = channel();
        lock(&LISTENERS).push((number, sender));
        let port = Self { number, keys };
        if thread.1.is_none() {
            let (ready, started) = channel();
            let handle = std::thread::spawn(move || receive(&ready));
            match started.recv() {
                Ok(Ok(id)) => thread.1 = Some((id, handle)),
                other => {
                    // `port` reprend ce verrou en partant.
                    drop(thread);
                    drop(port);
                    return Err(match other {
                        Ok(Err(error)) => error,
                        _ => Error::File("Windows n’a pas transmis les frappes".into()),
                    });
                }
            }
        }
        Ok(port)
    }

    /// Touches qui viennent d'être enfoncées. Dort au plus `timeout`.
    pub fn pressed(&mut self, timeout: Duration) -> Result<Vec<u8>> {
        let first = self.keys.recv_timeout(timeout).ok();
        Ok(first.into_iter().chain(self.keys.try_iter()).collect())
    }
}

impl Drop for KeyPort {
    fn drop(&mut self) {
        let mut thread = lock(&THREAD);
        let nobody = {
            let mut listeners = lock(&LISTENERS);
            listeners.retain(|(number, _)| *number != self.number);
            listeners.is_empty()
        };
        if nobody && let Some((id, handle)) = thread.1.take() {
            // SAFETY: aucun pointeur ; le fil a sa file de messages.
            unsafe { PostThreadMessageW(id, WM_QUIT, 0, 0) };
            let _ = handle.join();
        }
    }
}

fn register(flags: u32, window: HWND) -> bool {
    let keyboards = RAWINPUTDEVICE {
        usUsagePage: 1,
        usUsage: 6,
        dwFlags: flags,
        hwndTarget: window,
    };
    // SAFETY: une seule structure, dont la taille est donnée.
    unsafe {
        RegisterRawInputDevices(&raw const keyboards, 1, size_of::<RAWINPUTDEVICE>() as u32) != 0
    }
}

fn receive(ready: &Sender<Result<u32>>) {
    let class = wide("STATIC");
    // SAFETY: une fenêtre sans affichage, d'une classe fournie par Windows ;
    // elle appartient à ce fil, qui la détruit.
    let window = unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            null(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            null_mut(),
            null_mut(),
            null(),
        )
    };
    if window.is_null() {
        let _ = ready.send(Err(failure("lecture des frappes")));
        return;
    }
    if register(RIDEV_INPUTSINK, window) {
        // SAFETY: sans argument.
        let _ = ready.send(Ok(unsafe { GetCurrentThreadId() }));
        listen();
        register(RIDEV_REMOVE, null_mut());
    } else {
        let _ = ready.send(Err(failure("lecture des frappes")));
    }
    // SAFETY: créée plus haut par ce fil.
    unsafe { DestroyWindow(window) };
}

fn listen() {
    let mut ours = HashMap::new();
    let mut held = BTreeSet::new();
    // SAFETY: simple agrégat, rempli par `GetMessageW`.
    let mut message: MSG = unsafe { std::mem::zeroed() };
    // Zéro : on nous demande d'arrêter. −1 : la fenêtre n'existe plus.
    while unsafe { GetMessageW(&raw mut message, null_mut(), 0, 0) } > 0 {
        if message.message == WM_INPUT
            && let Some((device, scan, flags)) = read(message.lParam as HRAWINPUT)
            && *ours.entry(device).or_insert_with(|| is_ours(device))
            && let Some(usage) = usage(scan, flags)
        {
            if flags & RI_KEY_BREAK != 0 {
                held.remove(&usage);
            } else if held.insert(usage) {
                // La répétition d'une touche tenue n'est pas une frappe.
                lock(&LISTENERS).retain(|(_, sender)| sender.send(usage).is_ok());
            }
        }
        // SAFETY: le message vient d'être rempli.
        unsafe { DispatchMessageW(&raw const message) };
    }
}

/// Clavier d'origine, code de la touche et sens du mouvement.
fn read(input: HRAWINPUT) -> Option<(isize, u16, u32)> {
    // SAFETY: agrégat d'entiers ; la taille donnée à Windows est la sienne.
    let mut event: RAWINPUT = unsafe { std::mem::zeroed() };
    let mut size = size_of::<RAWINPUT>() as u32;
    let read = unsafe {
        GetRawInputData(
            input,
            RID_INPUT,
            (&raw mut event).cast(),
            &raw mut size,
            size_of::<RAWINPUTHEADER>() as u32,
        )
    };
    if read == u32::MAX || read == 0 || event.header.dwType != RIM_TYPEKEYBOARD {
        return None;
    }
    // SAFETY: le type annoncé est bien un clavier.
    let key = unsafe { event.data.keyboard };
    Some((
        event.header.hDevice as isize,
        key.MakeCode,
        u32::from(key.Flags),
    ))
}

fn is_ours(device: isize) -> bool {
    let mut buffer = [0u16; 512];
    let mut len = buffer.len() as u32;
    // SAFETY: `len` est la longueur du tampon, en caractères.
    let read = unsafe {
        GetRawInputDeviceInfoW(
            device as _,
            RIDI_DEVICENAME,
            buffer.as_mut_ptr().cast(),
            &raw mut len,
        )
    };
    let id = DeviceModel::VulcanPro.id();
    let ours = format!("VID_{:04X}&PID_{:04X}", id.0, id.1);
    read != u32::MAX
        && words(&buffer)
            .first()
            .is_some_and(|name| name.to_ascii_uppercase().contains(&ours))
}

/// Code HID d'une touche, d'après son code de position sous Windows.
fn usage(scan: u16, flags: u32) -> Option<u8> {
    #[rustfmt::skip]
    const PLAIN: [u8; 0x59] = [
        0,    0x29, 0x1e, 0x1f, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x2d, 0x2e, 0x2a, 0x2b,
        0x14, 0x1a, 0x08, 0x15, 0x17, 0x1c, 0x18, 0x0c, 0x12, 0x13, 0x2f, 0x30, 0x28, 0xe0, 0x04, 0x16,
        0x07, 0x09, 0x0a, 0x0b, 0x0d, 0x0e, 0x0f, 0x33, 0x34, 0x35, 0xe1, 0x32, 0x1d, 0x1b, 0x06, 0x19,
        0x05, 0x11, 0x10, 0x36, 0x37, 0x38, 0xe5, 0x55, 0xe2, 0x2c, 0x39, 0x3a, 0x3b, 0x3c, 0x3d, 0x3e,
        0x3f, 0x40, 0x41, 0x42, 0x43, 0x53, 0x47, 0x5f, 0x60, 0x61, 0x56, 0x5c, 0x5d, 0x5e, 0x57, 0x59,
        0x5a, 0x5b, 0x62, 0x63, 0,    0,    0x64, 0x44, 0x45,
    ];
    let found = if flags & RI_KEY_E1 != 0 {
        // Pause est la seule touche de cette famille.
        if scan == 0x1d { 0x48 } else { 0 }
    } else if flags & RI_KEY_E0 != 0 {
        match scan {
            0x1c => 0x58,
            0x1d => 0xe4,
            0x35 => 0x54,
            0x37 => 0x46,
            0x38 => 0xe6,
            0x46 => 0x48,
            0x47 => 0x4a,
            0x48 => 0x52,
            0x49 => 0x4b,
            0x4b => 0x50,
            0x4d => 0x4f,
            0x4f => 0x4d,
            0x50 => 0x51,
            0x51 => 0x4e,
            0x52 => 0x49,
            0x53 => 0x4c,
            0x5b => 0xe3,
            0x5c => 0xe7,
            0x5d => 0x65,
            _ => 0,
        }
    } else {
        PLAIN.get(usize::from(scan)).copied().unwrap_or(0)
    };
    (found != 0).then_some(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vulcan::keys::KEYS;

    #[test]
    fn positions_match_the_keyboard() {
        assert_eq!(usage(0x01, 0), Some(0x29));
        // Q, A, Z américains, puis les deux Entrée.
        assert_eq!(usage(0x10, 0), Some(0x14));
        assert_eq!(usage(0x1e, 0), Some(0x04));
        assert_eq!(usage(0x2c, 0), Some(0x1d));
        assert_eq!(usage(0x1c, 0), Some(0x28));
        assert_eq!(usage(0x1c, RI_KEY_E0), Some(0x58));
        assert_eq!(usage(0x39, 0), Some(0x2c));
        assert_eq!(usage(0x44, 0), Some(0x43));
        assert_eq!(usage(0x53, 0), Some(0x63));
        assert_eq!(usage(0x56, 0), Some(0x64));
        assert_eq!(usage(0x58, 0), Some(0x45));
        assert_eq!(usage(0x1d, RI_KEY_E1), Some(0x48));
        assert_eq!(usage(0xff, 0), None);
    }

    #[test]
    fn every_drawn_key_can_be_heard() {
        let heard: BTreeSet<u8> = (0..0x60)
            .flat_map(|scan| [0, RI_KEY_E0, RI_KEY_E1].map(|flags| usage(scan, flags)))
            .flatten()
            .collect();
        let missing: Vec<_> = KEYS
            .iter()
            // La touche Fn et les touches du constructeur n'ont pas de frappe.
            .filter(|key| (0x04..=0xe7).contains(&key.usage) && !heard.contains(&key.usage))
            .map(|key| key.label)
            .collect();
        assert!(missing.is_empty(), "{missing:?}");
    }

    #[test]
    fn listening_starts_and_stops() {
        for _ in 0..2 {
            let mut first = KeyPort::open().unwrap();
            let second = KeyPort::open().unwrap();
            assert!(first.pressed(Duration::from_millis(5)).unwrap().is_empty());
            drop(first);
            assert!(lock(&THREAD).1.is_some());
            drop(second);
            assert!(lock(&THREAD).1.is_none());
        }
    }
}
