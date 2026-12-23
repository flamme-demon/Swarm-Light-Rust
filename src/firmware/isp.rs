//! Installation d'une image par le chargeur Holtek de la Kone II.
//!
//! La souris redémarre sous une autre identité USB, le chargeur, qui efface
//! puis réécrit la mémoire. L'ordre des étapes est celui de Swarm II : la fiche
//! de version est effacée en premier et réécrite en dernier, si bien qu'une
//! installation interrompue laisse la souris dans son chargeur.

use std::hash::{BuildHasher, RandomState};
use std::time::{Duration, Instant};

use super::{Image, crc16};
use crate::DeviceModel;
use crate::link::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// La souris fonctionne normalement.
    Application,
    /// La souris attend une image.
    Loader,
}

/// Échange de paquets de 64 octets avec la souris.
pub trait Wire {
    fn send(&mut self, packet: &[u8; 64]) -> Result<()>;
    /// État de la dernière commande, `None` tant qu'il n'est pas prêt.
    fn status(&mut self) -> Result<Option<[u8; 64]>>;
    /// Paquet de données envoyé par la souris.
    fn receive(&mut self, timeout: Duration) -> Result<[u8; 64]>;
}

pub trait Bus {
    type Wire: Wire;
    /// Refuse d'emblée si le chargeur ne pourrait pas être ouvert ensuite.
    fn ready(&self) -> Result<()>;
    /// `None` si la souris n'est pas branchée dans ce mode.
    fn open(&mut self, mode: Mode) -> Result<Option<Self::Wire>>;
    fn pause(&mut self, duration: Duration) {
        std::thread::sleep(duration);
    }
}

const CHUNK: usize = 52;
/// Nombre de paquets envoyés avant de relever les accusés.
const BURST: usize = 60;
/// Constantes attendues par le chargeur pour ouvrir une session.
const GREETING: [[u8; 4]; 2] = [[0x00, 0x00, 0x76, 0x03], [0x9c, 0x4c, 0xae, 0x00]];
/// Fin de la zone annoncée avec le contrôle, fixe dans Swarm II.
const CHECK_END: u32 = 0x7fff;

const fn command_key() -> [u8; 64] {
    let mut key = [0; 64];
    let mut index = 0;
    while index < 64 {
        key[index] = index as u8;
        index += 1;
    }
    key
}

struct Session<W> {
    wire: W,
    key: [u8; 4],
    /// Mot de l'ouverture de session qui fait évoluer la clé.
    seal: Option<[u8; 4]>,
    random: u64,
}

impl<W: Wire> Session<W> {
    fn new(wire: W) -> Self {
        Self {
            wire,
            key: [0; 4],
            seal: None,
            random: RandomState::new().hash_one(Instant::now()) | 1,
        }
    }

    /// Remplissage jamais nul, comme celui de l'original.
    fn noise(&mut self) -> u8 {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 7;
        self.random ^= self.random << 17;
        (self.random >> 32) as u8 % 255 + 1
    }

    fn noisy(&mut self) -> [u8; 64] {
        std::array::from_fn(|_| self.noise())
    }

    fn encrypt(&mut self, packet: &mut [u8; 64]) {
        for block in packet.as_chunks_mut::<4>().0 {
            for (byte, key) in block.iter_mut().zip(self.key) {
                *byte ^= key;
            }
            if let Some([a, b, c, d]) = self.seal {
                let [e, f, g, h] = self.key;
                let low = crc16(u16::from_le_bytes([a, b]), &[e, f]).to_le_bytes();
                let high = crc16(u16::from_le_bytes([c, d]), &[g, h]).to_le_bytes();
                self.key = [low[0], low[1], high[0], high[1]];
            }
        }
    }

    fn poll(&mut self, limit: Duration) -> Result<[u8; 64]> {
        let start = Instant::now();
        loop {
            if let Some(status) = self.wire.status()? {
                return Ok(status);
            }
            if start.elapsed() > limit {
                return Err(Error::Timeout);
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Attend `count` accusés ; un seul « F » suffit à refuser l'ensemble.
    fn acknowledged(&mut self, count: usize, limit: Duration) -> Result<()> {
        let mut seen = 0;
        while seen < count {
            let status = self.poll(limit)?;
            if status.contains(&b'F') {
                return Err(Error::Refused);
            }
            let fresh = status.iter().filter(|byte| **byte == b'O').count();
            if fresh == 0 {
                return Err(Error::Protocol("accusé illisible".into()));
            }
            seen += fresh;
        }
        Ok(())
    }

    /// Paquet neutre envoyé avant chaque commande. Son état, bon ou mauvais,
    /// vide seulement celui de la commande précédente.
    fn sync(&mut self) -> Result<()> {
        self.wire.status()?;
        let mut packet = self.noisy();
        packet[0] = 0xff;
        self.encrypt(&mut packet);
        self.wire.send(&packet)?;
        self.poll(Duration::from_secs(30)).map(|_| ())
    }

    fn command(&mut self, mut packet: [u8; 64], keyed: bool) -> Result<()> {
        packet[2..4].fill(0);
        let mut crc = crc16(0, &packet);
        if keyed {
            crc = crc16(crc, &command_key());
        }
        packet[2..4].copy_from_slice(&crc.to_le_bytes());
        self.encrypt(&mut packet);
        self.wire.send(&packet)
    }

    fn ranged(&mut self, code: [u8; 2], start: u32, end: u32) -> [u8; 64] {
        let mut packet = self.noisy();
        packet[..2].copy_from_slice(&code);
        packet[4..8].copy_from_slice(&start.to_le_bytes());
        packet[8..12].copy_from_slice(&end.to_le_bytes());
        packet
    }

    /// Ouvre une session chiffrée. La clé voyage masquée par les constantes,
    /// à des places que le paquet lui-même désigne.
    fn authenticate(&mut self) -> Result<()> {
        self.key = [0; 4];
        self.seal = None;
        self.sync()?;
        let key: [u8; 4] = std::array::from_fn(|_| self.noise());
        let noise = self.noisy();
        let mut words: [u32; 16] = std::array::from_fn(|at| {
            u32::from_le_bytes([
                noise[4 * at],
                noise[4 * at + 1],
                noise[4 * at + 2],
                noise[4 * at + 3],
            ])
        });
        if words[7] >> 19 & 0xf == 7 {
            words[7] += 1 << 19;
        }
        let pointer = (words[7] >> 19 & 0xf) as usize;
        let mut second = (words[pointer] >> 21 & 0xf) as usize;
        while second == pointer || second == 7 {
            words[pointer] = words[pointer].wrapping_add(1 << 21);
            second = (words[pointer] >> 21 & 0xf) as usize;
        }
        let first = loop {
            let place = usize::from(self.noise() & 0xf);
            if ![7, pointer, second].contains(&place) {
                break place;
            }
        };
        for (place, greeting) in [(first, GREETING[0]), (second, GREETING[1])] {
            words[place] = u32::from_le_bytes(std::array::from_fn(|at| greeting[at] ^ key[at]));
        }
        let mut packet = [0; 64];
        for (block, word) in packet.as_chunks_mut::<4>().0.iter_mut().zip(words) {
            *block = word.to_le_bytes();
        }
        self.wire.send(&packet)?;
        // Swarm II accepte ici les deux réponses : la première lecture chiffrée
        // dira si la session est vraiment ouverte.
        self.poll(Duration::from_secs(30))?;
        self.key = key;
        self.seal = Some(words[pointer].to_le_bytes());
        Ok(())
    }

    /// Les cinq mots décrivant la puce et sa mémoire.
    fn information(&mut self) -> Result<[u32; 5]> {
        self.sync()?;
        let mut packet = self.noisy();
        packet[0] = 0x03;
        self.command(packet, true)?;
        let reply = self.wire.receive(Duration::from_secs(5))?;
        self.acknowledged(1, Duration::from_secs(3))?;
        Ok(std::array::from_fn(|at| {
            u32::from_le_bytes([
                reply[4 * at],
                reply[4 * at + 1],
                reply[4 * at + 2],
                reply[4 * at + 3],
            ])
        }))
    }

    fn read(&mut self, start: u32, len: usize) -> Result<Vec<u8>> {
        let whole = len.next_multiple_of(64);
        self.sync()?;
        let packet = self.ranged([0x01, 0x02], start, start + whole as u32 - 1);
        self.command(packet, true)?;
        let mut bytes = Vec::with_capacity(whole);
        while bytes.len() < whole {
            bytes.extend(self.wire.receive(Duration::from_secs(5))?);
        }
        self.acknowledged(1, Duration::from_secs(3))?;
        bytes.truncate(len);
        Ok(bytes)
    }

    /// Efface les pages qui couvrent la zone, bornes comprises.
    fn erase(&mut self, start: u32, end: u32) -> Result<()> {
        self.sync()?;
        let packet = self.ranged([0x00, 0x08], start, end);
        self.command(packet, true)?;
        self.acknowledged(1, Duration::from_secs(60))
    }

    /// Écrit `bytes`, ou les compare à la mémoire.
    fn transfer(
        &mut self,
        write: bool,
        start: u32,
        bytes: &[u8],
        mut progress: impl FnMut(usize),
    ) -> Result<()> {
        self.sync()?;
        for (burst, chunks) in bytes.chunks(CHUNK * BURST).enumerate() {
            let offset = burst * CHUNK * BURST;
            for (index, chunk) in chunks.chunks(CHUNK).enumerate() {
                let at = start + (offset + index * CHUNK) as u32;
                let end = at + chunk.len() as u32 - 1;
                let mut packet = self.ranged([0x01, u8::from(write)], at, end);
                packet[12..12 + chunk.len()].copy_from_slice(chunk);
                self.command(packet, true)?;
            }
            self.acknowledged(chunks.len().div_ceil(CHUNK), Duration::from_secs(6))?;
            progress(offset + chunks.len());
        }
        Ok(())
    }

    /// Transmet le contrôle publié avec l'image. Swarm II n'en lit pas le
    /// résultat : la comparaison octet par octet a déjà eu lieu.
    fn submit_check(&mut self, start: u32, check: u16) -> Result<()> {
        self.sync()?;
        let mut packet = [0; 64];
        packet[0] = 0x02;
        packet[1] = self.noise();
        packet[4..8].copy_from_slice(&start.to_le_bytes());
        packet[8..12].copy_from_slice(&(CHECK_END.wrapping_sub(start) + 1).to_le_bytes());
        packet[12..14].copy_from_slice(&check.to_le_bytes());
        self.command(packet, true)?;
        match self.poll(Duration::from_secs(3)) {
            Ok(_) | Err(Error::Timeout) => Ok(()),
            Err(error) => Err(error),
        }
    }

    /// Redémarre la souris ; elle peut disparaître avant d'avoir répondu.
    fn restart(&mut self, mode: Mode, keyed: bool) -> Result<()> {
        self.sync()?;
        let mut packet = self.noisy();
        packet[..2].copy_from_slice(&[0x04, u8::from(mode == Mode::Loader)]);
        match self.command(packet, keyed) {
            Ok(()) | Err(Error::Disconnected(_)) => Ok(()),
            Err(error) => Err(error),
        }
    }
}

/// Emplacements lus dans le chargeur, vérifiés avant tout effacement.
struct Layout {
    start: u32,
    record: u32,
    record_end: u32,
}

fn survey<W: Wire>(session: &mut Session<W>, size: usize) -> Result<Layout> {
    let strange = |what: &str| Error::Protocol(format!("{what} : rien n’a été effacé"));
    let info = session.information()?;
    if info[0] >> 28 == 0 {
        return Err(strange("la souris n’est pas dans son chargeur"));
    }
    let flash = (info[2] >> 16) * (info[1] >> 16);
    let start = info[1] & 0xffff;
    let record = info[3];
    if record >= start || start - record > flash {
        return Err(strange("la mémoire décrite n’est pas celle attendue"));
    }
    if size as u32 > flash - (start - record) {
        return Err(strange("l’image ne tient pas dans la mémoire"));
    }
    let length = session.read(record, 4)?;
    let length = u32::from_le_bytes([length[0], length[1], length[2], length[3]]).min(0x80);
    let record_end = record + length + 3;
    if record_end >= start {
        return Err(strange("la fiche de version touche le programme"));
    }
    Ok(Layout {
        start,
        record,
        record_end,
    })
}

/// Fiche de version : longueur, puis « V1.15 » complété par des zéros.
fn record(image: &Image) -> [u8; 12] {
    let mut bytes = [0; 12];
    bytes[0] = 8;
    let text = format!("V{}", image.version);
    let len = text.len().min(8);
    bytes[4..4 + len].copy_from_slice(&text.as_bytes()[..len]);
    bytes
}

fn write_image<W: Wire>(
    session: &mut Session<W>,
    image: &Image,
    layout: &Layout,
    progress: &mut impl FnMut(&'static str, u8),
) -> Result<()> {
    let size = image.bytes.len();
    session.erase(layout.record, layout.record_end)?;
    session.erase(layout.start, layout.start + size as u32 - 1)?;
    session.transfer(true, layout.start, &image.bytes, |done| {
        progress("Écriture", 10 + (done * 50 / size) as u8);
    })?;
    session.transfer(false, layout.start, &image.bytes, |done| {
        progress("Vérification", 60 + (done * 32 / size) as u8);
    })?;
    session.submit_check(layout.start, image.check)?;
    let record = record(image);
    session.transfer(true, layout.record, &record, |_| {})?;
    session.transfer(false, layout.record, &record, |_| {})
}

fn wait<B: Bus>(bus: &mut B, mode: Mode, seconds: u32) -> Result<B::Wire> {
    for _ in 0..seconds * 5 {
        bus.pause(Duration::from_millis(200));
        // Les droits arrivent un peu après l'appareil : on réessaie.
        match bus.open(mode) {
            Ok(Some(wire)) => return Ok(wire),
            Ok(None) | Err(Error::Disconnected(_) | Error::Access(_)) => {}
            Err(error) => return Err(error),
        }
    }
    bus.open(mode)?.ok_or(Error::Timeout)
}

/// Installe une image reconnue par [`super::identify`].
///
/// Reprend aussi une installation interrompue, quand la souris est restée dans
/// son chargeur. `progress` reçoit l'étape et un pourcentage.
pub fn install<B: Bus>(
    bus: &mut B,
    image: &Image,
    mut progress: impl FnMut(&'static str, u8),
) -> Result<()> {
    if image.model != DeviceModel::KoneIi || image.bytes.is_empty() {
        return Err(Error::Invalid(
            "cette image n’est pas pour la Kone II".into(),
        ));
    }
    progress("Passage en mode mise à jour", 0);
    let wire = match bus.open(Mode::Loader)? {
        Some(wire) => wire,
        None => {
            bus.ready()?;
            let app = bus
                .open(Mode::Application)?
                .ok_or(Error::NotFound(DeviceModel::KoneIi))?;
            Session::new(app).restart(Mode::Loader, false)?;
            wait(bus, Mode::Loader, 60)?
        }
    };
    bus.pause(Duration::from_millis(500));
    progress("Contrôle de la mémoire", 5);
    let mut session = Session::new(wire);
    let layout = session
        .authenticate()
        .and_then(|()| survey(&mut session, image.bytes.len()));
    let layout = match layout {
        Ok(layout) => layout,
        Err(error) => {
            // Rien n'est effacé : la souris peut repartir telle quelle.
            let _ = session.restart(Mode::Application, true);
            return Err(error);
        }
    };
    write_image(&mut session, image, &layout, &mut progress)
        .map_err(|error| Error::Flash(Box::new(error)))?;
    progress("Redémarrage de la souris", 95);
    session.restart(Mode::Application, true)?;
    drop(session);
    wait(bus, Mode::Application, 120)?;
    progress("Terminé", 100);
    Ok(())
}
