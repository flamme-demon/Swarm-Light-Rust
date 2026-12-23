//! Version du microprogramme, contrôle et installation d'une image officielle.

mod isp;
pub mod official;

pub use isp::{Bus, Mode, Wire, install};

use std::fs;
use std::path::Path;

use crate::DeviceModel;
use crate::link::{Error, Result};

/// Version annoncée par l'appareil, par exemple `0x0109` pour 1.09.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u16);

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:x}.{:02x}", self.0 >> 8, self.0 & 0xff)
    }
}

/// Dernière version connue, relevée chez Turtle Beach le 2026-12-22.
pub const fn latest_known(model: DeviceModel) -> Version {
    match model {
        DeviceModel::KoneIi => Version(0x0115),
        DeviceModel::VulcanPro => Version(0x0121),
    }
}

/// CRC-16 du constructeur : polynôme `0x1021`, départ à zéro.
pub fn crc16(seed: u16, bytes: &[u8]) -> u16 {
    bytes.iter().fold(seed, |crc, byte| {
        (0..8).fold(crc ^ u16::from(*byte) << 8, |crc, _| {
            if crc & 0x8000 != 0 {
                crc << 1 ^ 0x1021
            } else {
                crc << 1
            }
        })
    })
}

struct Known {
    model: DeviceModel,
    version: Version,
    size: usize,
    /// Contrôle publié avec l'image, transmis tel quel au chargeur.
    check: u16,
    sha256: [u8; 32],
}

/// Images officielles dont l'empreinte a été relevée.
const KNOWN: [Known; 2] = [
    Known {
        model: DeviceModel::KoneIi,
        version: Version(0x0115),
        size: 39_364,
        check: 0x9bf3,
        sha256: [
            0x41, 0xe7, 0x79, 0x9c, 0xd8, 0xcc, 0xa1, 0x68, 0x0a, 0x4a, 0x6a, 0x6f, 0x70, 0x12,
            0xde, 0x07, 0x6e, 0xa8, 0x47, 0xc1, 0xcb, 0x70, 0x48, 0x26, 0x9c, 0x70, 0xa8, 0x32,
            0x1d, 0x08, 0x9a, 0xe1,
        ],
    },
    Known {
        model: DeviceModel::VulcanPro,
        version: Version(0x0121),
        size: 39_240,
        check: 0x7060,
        sha256: [
            0xc2, 0x64, 0x12, 0x6f, 0xd2, 0x67, 0xf9, 0x16, 0xf1, 0x51, 0x60, 0x3f, 0xcf, 0x73,
            0x1e, 0xb1, 0x00, 0x12, 0xa3, 0xb1, 0x59, 0x89, 0xb9, 0xb1, 0x5f, 0x24, 0x52, 0xf2,
            0xcb, 0x9f, 0xb7, 0x20,
        ],
    },
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub model: DeviceModel,
    pub version: Version,
    pub check: u16,
    pub bytes: Vec<u8>,
}

/// Lit une image et vérifie, octet pour octet, que c'est une version officielle.
pub fn identify(path: &Path) -> Result<Image> {
    let fail = |error: std::io::Error| Error::File(format!("{} : {error}", path.display()));
    if fs::metadata(path).map_err(fail)?.len() > 1024 * 1024 {
        return Err(Error::File(
            "ce fichier est trop gros pour un microprogramme".into(),
        ));
    }
    identify_bytes(fs::read(path).map_err(fail)?)
}

fn identify_bytes(bytes: Vec<u8>) -> Result<Image> {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(&bytes);
    let known = KNOWN
        .iter()
        .find(|known| known.size == bytes.len() && known.sha256 == digest.as_slice())
        .ok_or_else(|| Error::File("cette image n’est pas une version officielle connue".into()))?;
    Ok(Image {
        model: known.model,
        version: known.version,
        check: known.check,
        bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_reads_like_the_vendor_writes_it() {
        assert_eq!(Version(0x0109).to_string(), "1.09");
        assert_eq!(Version(0x0121).to_string(), "1.21");
        assert!(Version(0x0109) < Version(0x0115));
    }

    #[test]
    fn crc_matches_the_reference_vector() {
        assert_eq!(crc16(0, b"123456789"), 0x31c3);
    }
}
