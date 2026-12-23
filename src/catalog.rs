//! Claviers et souris que réglaient Swarm et Swarm II.
//!
//! Deux d'entre eux se règlent en entier, voir [`DeviceModel`]. Les autres sont
//! au moins reconnus ; l'application en éclaire certains, sans rien enregistrer
//! dedans. Aucun de ceux-là n'a été essayé par l'auteur.

use std::fmt;

use crate::DeviceModel;
use crate::lamp::{self, Lamp};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Keyboard,
    Mouse,
}

/// Numéros USB du fabricant et du produit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Id(pub u16, pub u16);

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04x}:{:04x}", self.0, self.1)
    }
}

impl Id {
    pub fn parse(text: &str) -> Option<Self> {
        let (vendor, product) = text.trim().split_once(':')?;
        let hex = |part: &str| u16::from_str_radix(part, 16).ok();
        Some(Self(hex(vendor)?, hex(product)?))
    }
}

/// Appareil reconnu à ses numéros USB.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Model {
    pub id: Id,
    pub name: &'static str,
    pub kind: Kind,
    /// Façon de prêter sa lumière, si elle est connue et sans trace.
    pub lamp: Option<Lamp>,
}

impl Model {
    /// Modèle réglé en entier, s'il en fait partie.
    pub fn full(&self) -> Option<DeviceModel> {
        DeviceModel::ALL
            .into_iter()
            .find(|model| model.id() == self.id)
    }
}

/// Première version, en décimal codé, qui lit la taille des images à l'envers.
const SWAPPED_MINOR: u16 = 0x16;

impl Model {
    /// Les Vulcan de Turtle Beach attendent la taille des images dans l'autre
    /// sens à partir de la version 1.16, d'après OpenRGB. Ceux de ROCCAT ne
    /// changent pas : Swarm leur parle toujours pareil.
    pub fn swaps_length(&self, firmware: Option<u16>) -> bool {
        self.id.0 == TURTLE_BEACH
            && firmware.is_some_and(|version| version >= 0x0100 && version & 0xff >= SWAPPED_MINOR)
    }
}

pub fn find(id: Id) -> Option<&'static Model> {
    MODELS.iter().find(|model| model.id == id)
}

const ROCCAT: u16 = 0x1e7d;
const TURTLE_BEACH: u16 = 0x10f5;

const fn model(vendor: u16, product: u16, name: &'static str, kind: Kind) -> Model {
    Model {
        id: Id(vendor, product),
        name,
        kind,
        lamp: None,
    }
}

const fn key(product: u16, name: &'static str) -> Model {
    model(ROCCAT, product, name, Kind::Keyboard)
}

const fn mouse(product: u16, name: &'static str) -> Model {
    model(ROCCAT, product, name, Kind::Mouse)
}

const fn tb_key(product: u16, name: &'static str) -> Model {
    model(TURTLE_BEACH, product, name, Kind::Keyboard)
}

const fn tb_mouse(product: u16, name: &'static str) -> Model {
    model(TURTLE_BEACH, product, name, Kind::Mouse)
}

const fn lit(model: Model, lamp: Lamp) -> Model {
    Model {
        lamp: Some(lamp),
        ..model
    }
}

pub const MODELS: &[Model] = &[
    // Claviers ROCCAT.
    key(0x30f7, "ROCCAT Vulcan Pro"),
    lit(key(0x311a, "ROCCAT Vulcan TKL Pro"), lamp::VULCAN_TKL_PRO),
    lit(
        key(0x3167, "ROCCAT Vulcan TKL Pro (Japon)"),
        lamp::VULCAN_TKL_PRO,
    ),
    lit(key(0x307a, "ROCCAT Vulcan 100 AIMO"), lamp::VULCAN_FIRST),
    lit(key(0x3098, "ROCCAT Vulcan 120 AIMO"), lamp::VULCAN_FIRST),
    lit(key(0x2fee, "ROCCAT Vulcan TKL"), lamp::VULCAN_TKL),
    key(0x305c, "ROCCAT Vulcan 80"),
    lit(key(0x2f4e, "ROCCAT Vulcan II"), lamp::VULCAN_II),
    lit(key(0x2ee2, "ROCCAT Vulcan II Max"), lamp::VULCAN_II_MAX),
    lit(key(0x2f09, "ROCCAT Vulcan II Mini"), lamp::VULCAN_II_MINI),
    key(0x6978, "ROCCAT Vulcan II Mini Air"),
    key(0x3aa9, "ROCCAT Vulcan II Mini Air (sans fil)"),
    lit(key(0x314c, "ROCCAT Pyro"), lamp::PYRO),
    lit(key(0x3124, "ROCCAT Magma"), lamp::MAGMA),
    lit(key(0x69a0, "ROCCAT Magma Mini"), lamp::MAGMA),
    lit(key(0x303e, "ROCCAT Horde AIMO"), lamp::HORDE),
    key(0x300c, "ROCCAT Horde"),
    key(0x2fda, "ROCCAT Ryos MK FX"),
    key(0x2f76, "ROCCAT Sova"),
    key(0x2f94, "ROCCAT Sova MK"),
    key(0x2fa8, "ROCCAT Suora"),
    key(0x3246, "ROCCAT Suora FX"),
    key(0x2fc6, "ROCCAT Skeltr"),
    key(0x31e2, "ROCCAT Isku+"),
    key(0x3214, "ROCCAT Isku+ Force FX"),
    // Claviers Turtle Beach.
    lit(tb_key(0x501b, "Turtle Beach Vulcan II"), lamp::VULCAN_II),
    tb_key(0x501c, "Turtle Beach Vulcan II Max"),
    tb_key(0x501d, "Turtle Beach Vulcan II Mini"),
    tb_key(0x501e, "Turtle Beach Vulcan II Mini Air"),
    tb_key(0x5021, "Turtle Beach Vulcan II Mini Air (sans fil)"),
    lit(tb_key(0x5023, "Turtle Beach Vulcan TKL"), lamp::VULCAN_TKL),
    tb_key(0x502a, "Turtle Beach Vulcan II TKL"),
    lit(
        tb_key(0x5001, "Turtle Beach Vulcan II TKL Pro"),
        lamp::VULCAN_II_TKL_PRO,
    ),
    tb_key(0x5009, "Turtle Beach Vulcan II TKL Pro"),
    tb_key(0x5041, "Turtle Beach Vulcan II XP"),
    tb_key(0x5043, "Turtle Beach Vulcan II XP Air"),
    tb_key(0x5046, "Turtle Beach Vulcan II XP Air (sans fil)"),
    tb_key(0x5024, "Turtle Beach Magma"),
    tb_key(0x5025, "Turtle Beach Magma Mini"),
    tb_key(0x5038, "Turtle Beach Command KB7"),
    tb_key(0x5049, "Turtle Beach Command KB7"),
    tb_key(0x503c, "Turtle Beach Command KB5"),
    tb_key(0x503a, "Turtle Beach Command KP7"),
    tb_key(0x504a, "Turtle Beach Command KP7"),
    // Souris ROCCAT.
    lit(mouse(0x2de6, "ROCCAT Burst Core"), lamp::ONE_ZONE),
    lit(mouse(0x2de1, "ROCCAT Burst Pro"), lamp::TWO_ZONES),
    mouse(0x2cab, "ROCCAT Burst Pro Air"),
    mouse(0x2ca6, "ROCCAT Burst Pro Air (sans fil)"),
    lit(mouse(0x2c88, "ROCCAT Kone Pro"), lamp::TWO_ZONES),
    mouse(0x2c92, "ROCCAT Kone Pro Air"),
    mouse(0x2c8e, "ROCCAT Kone Pro Air (sans fil)"),
    lit(mouse(0x2c8b, "ROCCAT Kone XP"), lamp::KONE_XP),
    mouse(0x2cb2, "ROCCAT Kone XP Air"),
    mouse(0x2cb6, "ROCCAT Kone XP Air (sans fil)"),
    mouse(0xafca, "ROCCAT Kone Air"),
    lit(mouse(0x2e27, "ROCCAT Kone AIMO"), lamp::KONE_AIMO),
    lit(mouse(0x2e2c, "ROCCAT Kone AIMO 16K"), lamp::KONE_AIMO),
    mouse(0x2e24, "ROCCAT Kone EMP"),
    lit(mouse(0x2dd2, "ROCCAT Kone Pure Ultra"), lamp::ONE_ZONE),
    lit(mouse(0x2dd7, "ROCCAT Kone Pure Ultra"), lamp::ONE_ZONE),
    mouse(0x2dcd, "ROCCAT Kone Pure Owl-Eye"),
    mouse(0x2dca, "ROCCAT Kone Pure SE"),
    mouse(0x2dcb, "ROCCAT Kone Pure SEL"),
    lit(mouse(0x2d00, "ROCCAT Kain 100 AIMO"), lamp::TWO_ZONES),
    lit(mouse(0x2d5c, "ROCCAT Kain 120 AIMO"), lamp::TWO_ZONES),
    mouse(0x2d5f, "ROCCAT Kain 200 AIMO"),
    mouse(0x2d60, "ROCCAT Kain 200 AIMO (sans fil)"),
    lit(mouse(0x2cf1, "ROCCAT Kova AIMO"), lamp::KOVA_AIMO),
    lit(mouse(0x2cf2, "ROCCAT Kova AIMO"), lamp::KOVA_AIMO),
    lit(mouse(0x2cf3, "ROCCAT Kova AIMO"), lamp::KOVA_AIMO),
    mouse(0x2cee, "ROCCAT Kova"),
    mouse(0x2cef, "ROCCAT Kova"),
    mouse(0x2cf0, "ROCCAT Kova"),
    mouse(0x2e7c, "ROCCAT Nyth"),
    mouse(0x2e7d, "ROCCAT Nyth"),
    mouse(0x2c38, "ROCCAT Kiro"),
    mouse(0x2e4c, "ROCCAT Leadr"),
    mouse(0x2e4e, "ROCCAT Leadr (socle)"),
    mouse(0x2cc8, "ROCCAT Pure SEL"),
    mouse(0x2ccc, "ROCCAT Pure Air"),
    mouse(0x3c6e, "ROCCAT Pure Air (sans fil)"),
    // Souris Turtle Beach.
    tb_mouse(0x5008, "Turtle Beach Kone II"),
    tb_mouse(0x5005, "Turtle Beach Kone II Air"),
    tb_mouse(0x5007, "Turtle Beach Kone II Air (sans fil)"),
    tb_mouse(0x5013, "Turtle Beach Pure SEL"),
    tb_mouse(0x5010, "Turtle Beach Pure Air"),
    tb_mouse(0x5012, "Turtle Beach Pure Air (sans fil)"),
    tb_mouse(0x5015, "Turtle Beach Kone XP Air"),
    tb_mouse(0x5017, "Turtle Beach Kone XP Air (sans fil)"),
    tb_mouse(0x5002, "Turtle Beach Burst II Air"),
    tb_mouse(0x5004, "Turtle Beach Burst II Air (sans fil)"),
    tb_mouse(0x5027, "Turtle Beach Burst II Pro"),
    tb_mouse(0x5029, "Turtle Beach Burst II Pro (sans fil)"),
    tb_mouse(0x502c, "Turtle Beach Command MC7"),
    tb_mouse(0x502e, "Turtle Beach Command MC7"),
    tb_mouse(0x5064, "Turtle Beach Command MC7"),
    tb_mouse(0x5066, "Turtle Beach Command MC7"),
    tb_mouse(0x5030, "Turtle Beach Command MC5"),
    tb_mouse(0x5032, "Turtle Beach Command MC5"),
    tb_mouse(0x5061, "Turtle Beach Command MC5"),
    tb_mouse(0x5063, "Turtle Beach Command MC5"),
    tb_mouse(0x5034, "Turtle Beach Command MC3"),
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_number_is_listed_once() {
        let ids: HashSet<Id> = MODELS.iter().map(|model| model.id).collect();
        assert_eq!(ids.len(), MODELS.len());
    }

    #[test]
    fn the_two_full_devices_are_in_the_list() {
        for full in DeviceModel::ALL {
            let model = find(full.id()).unwrap();
            assert_eq!(model.name, full.name());
            assert_eq!(model.full(), Some(full));
            // Leur lumière passe par leurs propres réglages.
            assert!(model.lamp.is_none());
        }
        assert_eq!(MODELS.iter().filter(|m| m.full().is_some()).count(), 2);
    }

    #[test]
    fn only_recent_turtle_beach_keyboards_swap_the_length() {
        let new = find(Id(TURTLE_BEACH, 0x501b)).unwrap();
        assert!(new.swaps_length(Some(0x0116)));
        assert!(!new.swaps_length(Some(0x0115)));
        assert!(!new.swaps_length(None));
        let old = find(Id(ROCCAT, 0x2f4e)).unwrap();
        assert!(!old.swaps_length(Some(0x0121)));
    }

    #[test]
    fn a_number_reads_back() {
        let id = Id(0x1e7d, 0x0a1b);
        assert_eq!(id.to_string(), "1e7d:0a1b");
        assert_eq!(Id::parse("1E7D:0A1B"), Some(id));
        assert_eq!(Id::parse("1e7d"), None);
    }
}
