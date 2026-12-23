//! Appareils simulés, initialisés avec des blocs relevés sur le matériel.
//!
//! Le simulateur applique les règles observées : une sélection avant chaque
//! lecture, un accusé après chaque commande, la somme contrôlée à l'écriture.
#![allow(dead_code)]

use std::collections::{BTreeMap, HashMap};
use std::time::Duration;

use peripheriques_linux::DeviceModel;
use peripheriques_linux::link::{Error, Port, Result, sum};

pub struct Device {
    pub model: DeviceModel,
    /// `(profil, sélection, détail)` → bloc.
    pub blocks: HashMap<(u8, u8, u8), Vec<u8>>,
    pub plain: BTreeMap<u8, Vec<u8>>,
    selected: Option<(u8, u8, u8)>,
    ack: Vec<u8>,
    pub writes: Vec<Vec<u8>>,
    /// Refuse l'écriture de ce rang (à partir de 0).
    pub refuse_write: Option<usize>,
    /// Coupe la liaison à l'écriture de ce rang.
    pub unplug_at: Option<usize>,
    /// Enregistre un octet faux pour ce rapport.
    pub corrupt: Option<u8>,
    lost: bool,
    pub busy: usize,
    pub waited: Duration,
}

fn hex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
        .collect()
}

impl Device {
    fn load(model: DeviceModel, text: &str) -> Self {
        let raw: BTreeMap<String, String> = serde_json::from_str(text).unwrap();
        let mut device = Self {
            model,
            blocks: HashMap::new(),
            plain: BTreeMap::new(),
            selected: None,
            ack: vec![4, 1, 0, 0],
            writes: Vec::new(),
            refuse_write: None,
            unplug_at: None,
            corrupt: None,
            lost: false,
            busy: 0,
            waited: Duration::ZERO,
        };
        for (name, value) in raw {
            let bytes = hex(&value);
            match name.split_once('/') {
                Some((slot, what)) => {
                    let what = u8::from_str_radix(what, 16).unwrap();
                    device
                        .blocks
                        .insert((slot.parse().unwrap(), what, 0), bytes);
                }
                None => {
                    device.plain.insert(bytes[0], bytes);
                }
            }
        }
        device
    }

    pub fn vulcan() -> Self {
        Self::load(
            DeviceModel::VulcanPro,
            include_str!("../fixtures/vulcan-pro.json"),
        )
    }

    pub fn kone() -> Self {
        Self::load(
            DeviceModel::KoneIi,
            include_str!("../fixtures/kone-ii.json"),
        )
    }

    fn store(&mut self, report: &[u8]) -> bool {
        let id = report[0];
        let vulcan = self.model == DeviceModel::VulcanPro;
        if matches!(id, 0x05 | 0x09 | 0x0e | 0x0f | 0x10) || (id == 0x11 && !vulcan) {
            self.plain.insert(id, report.to_vec());
            return true;
        }
        let end = report.len() - 2;
        if sum(&report[..end]) != u16::from_le_bytes([report[end], report[end + 1]]) {
            return false;
        }
        let key = match (vulcan, id) {
            (true, 0x06) if report[3] == 1 => (report[2], 0xa1, 0),
            (true, 0x07) => (report[2], 0xa2, 0),
            (true, 0x0a) => (report[2], 0xa3, 0),
            (true, 0x0b) => (report[2], 0xa4, 0),
            (true, 0x0c) => (report[2], 0xa5, 0),
            (true, 0x11) => (report[3], 0xb0, 0),
            (true, 0x08) => (report[3], report[4], report[5]),
            (false, 0x06 | 0x07) => (report[2], id, 0),
            (false, 0x08) => (report[3], 0x80 | report[4], 0),
            _ => return false,
        };
        let mut bytes = report.to_vec();
        if self.corrupt == Some(id) {
            bytes[9] ^= 0x01;
            let total = sum(&bytes[..end]);
            bytes[end..].copy_from_slice(&total.to_le_bytes());
        }
        self.blocks.insert(key, bytes);
        true
    }
}

impl Port for Device {
    fn set(&mut self, report: &[u8]) -> Result<()> {
        if report[0] == 0x04 {
            self.selected = Some((report[1], report[2], report[3]));
            self.ack = vec![4, 1, 0, 0];
            return Ok(());
        }
        let rank = self.writes.len();
        if self.unplug_at.is_some_and(|at| rank >= at) {
            self.lost = true;
            return Err(Error::Disconnected("simulation".into()));
        }
        self.writes.push(report.to_vec());
        let accepted = self.refuse_write != Some(rank) && self.store(report);
        self.ack = vec![4, if accepted { 1 } else { 2 }, 0, 0];
        Ok(())
    }

    fn get(&mut self, id: u8, _len: usize) -> Result<Vec<u8>> {
        if self.lost {
            return Err(Error::Disconnected("simulation".into()));
        }
        if id == 0x04 {
            if self.busy > 0 {
                self.busy -= 1;
                return Ok(vec![4, 3, 0, 0]);
            }
            return Ok(self.ack.clone());
        }
        if let Some(bytes) = self.plain.get(&id) {
            return Ok(bytes.clone());
        }
        let (slot, what, detail) = self.selected.expect("lecture sans sélection");
        let key = match (self.model, id) {
            (DeviceModel::KoneIi, 0x08) => (slot, 0x80 | what, 0),
            (DeviceModel::KoneIi, _) => (slot, id, 0),
            _ => (slot, what, detail),
        };
        let bytes = self.blocks.get(&key).cloned();
        bytes.ok_or_else(|| Error::Protocol(format!("bloc {key:02x?} absent")))
    }

    fn pause(&mut self, duration: Duration) {
        self.waited += duration;
    }
}
