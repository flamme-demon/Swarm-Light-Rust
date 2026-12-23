//! Installation d'une image dans un chargeur simulé.
//!
//! Le chargeur ci-dessous déchiffre et contrôle chaque paquet lui-même : une
//! erreur de somme, de clé ou d'adresse y produit le même refus que sur la puce.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::Duration;

use peripheriques_linux::DeviceModel;
use peripheriques_linux::firmware::{Bus, Image, Mode, Version, Wire, crc16, install};
use peripheriques_linux::link::{Error, Result};

// Carte mémoire annoncée par la vraie souris lors de sa mise à jour en 1.15.
const START: usize = 0x2a00;
const RECORD: usize = 0x2800;
const PAGE: usize = 0x200;
const FLASH: usize = 0xea * PAGE;

struct Chip {
    mode: Mode,
    flash: Vec<u8>,
    key: [u8; 4],
    seal: Option<[u8; 4]>,
    status: Vec<u8>,
    data: VecDeque<[u8; 64]>,
    ready: bool,
    chip_mode: u32,
    /// Coupe la liaison après ce nombre de paquets.
    cut_after: Option<usize>,
    /// Abîme un octet écrit à cette adresse.
    bad_cell: Option<usize>,
    packets: usize,
    erased: Vec<(usize, usize)>,
    check: Option<u16>,
}

fn word(bytes: &[u8]) -> u32 {
    u32::from_le_bytes(bytes[..4].try_into().unwrap())
}

impl Chip {
    fn new() -> Self {
        let mut flash = vec![0xff; FLASH];
        flash[START..START + 5000].fill(0x5a);
        // Fiche d’usine, telle que lue sur la vraie souris en 1.09.
        flash[RECORD..RECORD + 9].copy_from_slice(b"\x05\0\0\0V1.11");
        Self {
            mode: Mode::Application,
            flash,
            key: [0; 4],
            seal: None,
            status: Vec::new(),
            data: VecDeque::new(),
            ready: true,
            chip_mode: 1,
            cut_after: None,
            bad_cell: None,
            packets: 0,
            erased: Vec::new(),
            check: None,
        }
    }

    fn reboot(&mut self, mode: Mode) {
        (self.mode, self.key, self.seal) = (mode, [0; 4], None);
        self.status.clear();
    }

    fn decrypt(&mut self, packet: &mut [u8; 64]) {
        for block in packet.chunks_mut(4) {
            for at in 0..4 {
                block[at] ^= self.key[at];
            }
            if let Some(seal) = self.seal {
                let mix = |at: usize, key: [u8; 4]| {
                    crc16(
                        u16::from_le_bytes([seal[at], seal[at + 1]]),
                        &key[at..at + 2],
                    )
                    .to_le_bytes()
                };
                let (low, high) = (mix(0, self.key), mix(2, self.key));
                self.key = [low[0], low[1], high[0], high[1]];
            }
        }
    }

    /// Cherche l'ouverture de session cachée dans un paquet reçu en clair.
    fn greet(&mut self, packet: &[u8; 64]) -> bool {
        let at = |index: usize| word(&packet[4 * index..]);
        let pointer = (at(7) >> 19 & 0xf) as usize;
        let second = (at(pointer) >> 21 & 0xf) as usize;
        let masked = at(second).to_le_bytes();
        let key: [u8; 4] = std::array::from_fn(|i| masked[i] ^ [0x9c, 0x4c, 0xae, 0x00][i]);
        let first: [u8; 4] = std::array::from_fn(|i| key[i] ^ [0x00, 0x00, 0x76, 0x03][i]);
        let found = (0..16).any(|index| packet[4 * index..4 * index + 4] == first);
        if found && key.iter().all(|byte| *byte != 0) && pointer != 7 && second != 7 {
            self.key = key;
            self.seal = Some(at(pointer).to_le_bytes());
            return true;
        }
        false
    }

    fn handle(&mut self, mut packet: [u8; 64], greeted: &mut bool) -> u8 {
        if self.mode == Mode::Loader && self.seal.is_none() && *greeted {
            *greeted = false;
            return if self.greet(&packet) { b'O' } else { b'F' };
        }
        self.decrypt(&mut packet);
        if packet[0] == 0xff {
            *greeted = self.mode == Mode::Loader && self.seal.is_none();
            // La vraie souris refuse toujours ce paquet : il ne fait que vider l’état.
            return b'F';
        }
        let sent = u16::from_le_bytes([packet[2], packet[3]]);
        let mut bare = packet;
        bare[2..4].fill(0);
        let plain = crc16(0, &bare);
        let key: Vec<u8> = (0..64).collect();
        let keyed = crc16(plain, &key);
        if self.mode == Mode::Application {
            if sent == plain && packet[..2] == [4, 1] {
                self.reboot(Mode::Loader);
            }
            return b'F';
        }
        if sent != keyed || self.seal.is_none() {
            return b'F';
        }
        let (start, end) = (word(&packet[4..]) as usize, word(&packet[8..]) as usize);
        match (packet[0], packet[1]) {
            (0x03, _) => {
                let words = [
                    self.chip_mode << 28 | 0x0100_0000,
                    (PAGE as u32) << 16 | START as u32,
                    ((FLASH / PAGE) as u32) << 16 | 0xf4,
                    RECORD as u32,
                    0x0005_2352,
                ];
                let mut reply = [0; 64];
                for (index, value) in words.iter().enumerate() {
                    reply[4 * index..4 * index + 4].copy_from_slice(&value.to_le_bytes());
                }
                self.data.push_back(reply);
            }
            (0x01, 0x02) => {
                assert_eq!((end + 1 - start) % 64, 0);
                for chunk in self.flash[start..=end].chunks(64) {
                    self.data.push_back(chunk.try_into().unwrap());
                }
            }
            (0x00, 0x08) => {
                self.erased.push((start, end));
                let last = (end / PAGE + 1) * PAGE;
                self.flash[start / PAGE * PAGE..last].fill(0xff);
            }
            (0x01, write @ (0 | 1)) => {
                let bytes = &packet[12..12 + (end + 1 - start)];
                if write == 0 {
                    return if self.flash[start..=end] == *bytes {
                        b'O'
                    } else {
                        b'F'
                    };
                }
                if self.flash[start..=end].iter().any(|byte| *byte != 0xff) {
                    return b'F';
                }
                self.flash[start..=end].copy_from_slice(bytes);
                if let Some(cell) = self.bad_cell.filter(|cell| (start..=end).contains(cell)) {
                    self.flash[cell] ^= 1;
                }
            }
            (0x02, _) => {
                assert_eq!((start, end), (START, 0x7fff - START + 1));
                self.check = Some(u16::from_le_bytes([packet[12], packet[13]]));
            }
            (0x04, 0) => {
                let valid = self.flash[RECORD] != 0xff;
                self.reboot(if valid {
                    Mode::Application
                } else {
                    Mode::Loader
                });
            }
            _ => return b'F',
        }
        b'O'
    }
}

struct Cable {
    chip: Rc<RefCell<Chip>>,
    mode: Mode,
    greeted: bool,
}

impl Cable {
    fn alive(&self) -> Result<()> {
        let chip = self.chip.borrow();
        let cut = chip.cut_after.is_some_and(|limit| chip.packets >= limit);
        if cut || chip.mode != self.mode {
            return Err(Error::Disconnected("simulation".into()));
        }
        Ok(())
    }
}

impl Wire for Cable {
    fn send(&mut self, packet: &[u8; 64]) -> Result<()> {
        self.alive()?;
        let mut chip = self.chip.borrow_mut();
        chip.packets += 1;
        let answer = chip.handle(*packet, &mut self.greeted);
        chip.status.push(answer);
        Ok(())
    }

    fn status(&mut self) -> Result<Option<[u8; 64]>> {
        self.alive()?;
        let mut chip = self.chip.borrow_mut();
        // Une lecture sur deux tombe trop tôt, comme sur la puce.
        chip.ready = !chip.ready;
        if chip.status.is_empty() || !chip.ready {
            return Ok(None);
        }
        let mut report = [0; 64];
        let status = std::mem::take(&mut chip.status);
        report[..status.len()].copy_from_slice(&status);
        Ok(Some(report))
    }

    fn receive(&mut self, _: Duration) -> Result<[u8; 64]> {
        self.alive()?;
        self.chip
            .borrow_mut()
            .data
            .pop_front()
            .ok_or(Error::Timeout)
    }
}

struct Desk {
    chip: Rc<RefCell<Chip>>,
    ruled: bool,
}

impl Bus for Desk {
    type Wire = Cable;

    fn ready(&self) -> Result<()> {
        if self.ruled {
            Ok(())
        } else {
            Err(Error::Invalid("règle".into()))
        }
    }

    fn open(&mut self, mode: Mode) -> Result<Option<Cable>> {
        let chip = Rc::clone(&self.chip);
        let present = chip.borrow().mode == mode;
        Ok(present.then_some(Cable {
            chip,
            mode,
            greeted: false,
        }))
    }

    fn pause(&mut self, _: Duration) {}
}

fn desk() -> Desk {
    Desk {
        chip: Rc::new(RefCell::new(Chip::new())),
        ruled: true,
    }
}

fn image() -> Image {
    Image {
        model: DeviceModel::KoneIi,
        version: Version(0x0115),
        check: 0x9bf3,
        bytes: (0..39_364u32).map(|at| ((at * 31) >> 3) as u8).collect(),
    }
}

#[test]
fn a_full_installation_ends_in_the_new_version() {
    // La clé et les places sont tirées au sort : plusieurs passages en couvrent plus.
    for _ in 0..20 {
        let mut desk = desk();
        let mut steps = Vec::new();
        install(&mut desk, &image(), |_, percent| steps.push(percent)).unwrap();
        let chip = desk.chip.borrow();
        assert_eq!(chip.mode, Mode::Application);
        assert_eq!(chip.flash[START..START + 39_364], image().bytes);
        assert_eq!(&chip.flash[RECORD..RECORD + 12], b"\x08\0\0\0V1.15\0\0\0");
        assert_eq!(chip.check, Some(0x9bf3));
        // Mêmes zones que Swarm II sur la vraie souris, la fiche en premier.
        assert_eq!(chip.erased, [(0x2800, 0x2808), (0x2a00, 0xc3c3)]);
        assert!(steps.is_sorted() && steps.last() == Some(&100));
    }
}

#[test]
fn an_interrupted_installation_can_be_resumed() {
    for cut in [30, 200, 900, 1500] {
        let mut desk = desk();
        desk.chip.borrow_mut().cut_after = Some(cut);
        let error = install(&mut desk, &image(), |_, _| {}).unwrap_err();
        assert!(matches!(error, Error::Flash(_)), "{cut} : {error}");
        {
            // Rebranchée, la souris reste dans son chargeur : la fiche manque.
            let mut chip = desk.chip.borrow_mut();
            assert_eq!(chip.flash[RECORD], 0xff);
            chip.cut_after = None;
            chip.reboot(Mode::Loader);
        }
        install(&mut desk, &image(), |_, _| {}).unwrap();
        assert_eq!(desk.chip.borrow().mode, Mode::Application);
    }
}

#[test]
fn a_bad_memory_cell_never_gets_a_version() {
    let mut desk = desk();
    desk.chip.borrow_mut().bad_cell = Some(START + 20_000);
    let error = install(&mut desk, &image(), |_, _| {}).unwrap_err();
    assert_eq!(error, Error::Flash(Box::new(Error::Refused)));
    assert_eq!(desk.chip.borrow().flash[RECORD], 0xff);
}

#[test]
fn nothing_is_erased_when_a_check_fails() {
    let before = Chip::new().flash;
    let mut too_big = image();
    too_big.bytes = vec![0; FLASH];
    let wrong_chip = desk();
    wrong_chip.chip.borrow_mut().chip_mode = 0;
    for (mut desk, image) in [(desk(), too_big), (wrong_chip, image())] {
        assert!(install(&mut desk, &image, |_, _| {}).is_err());
        let chip = desk.chip.borrow();
        assert!(chip.erased.is_empty() && chip.flash == before);
        assert_eq!(chip.mode, Mode::Application, "la souris doit repartir");
    }
}

#[test]
fn the_mouse_is_left_alone_without_access_to_its_loader() {
    let mut desk = desk();
    desk.ruled = false;
    assert!(install(&mut desk, &image(), |_, _| {}).is_err());
    assert_eq!(desk.chip.borrow().packets, 0);
}
