//! Réglages du ROCCAT Vulcan Pro et de la Turtle Beach Kone II.
//!
//! Cette bibliothèque ne dépend pas de la fenêtre : la ligne de commande et
//! l'interface graphique s'appuient sur les mêmes fonctions.

pub mod action;
pub mod ambience;
pub mod apps;
pub mod autostart;
pub mod catalog;
pub mod desktop;
pub mod effects;
pub mod firmware;
pub mod hid;
pub mod keys;
pub mod kone;
pub mod lamp;
pub mod link;
pub mod listener;
pub mod live;
pub mod macros;
mod nodes;
pub mod profile;
pub mod sound;
pub mod store;
pub mod swarm;
pub mod system;
pub mod vulcan;
#[cfg(windows)]
pub mod windows;

use std::fmt;

/// Modèles physiques suivis par l'application.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DeviceModel {
    KoneIi,
    VulcanPro,
}

impl DeviceModel {
    /// Ordre d'affichage stable, indépendant de l'ordre renvoyé par HIDAPI.
    pub const ALL: [DeviceModel; 2] = [Self::KoneIi, Self::VulcanPro];

    pub const fn vendor_id(self) -> u16 {
        match self {
            Self::KoneIi => 0x10f5,
            Self::VulcanPro => 0x1e7d,
        }
    }

    pub const fn product_id(self) -> u16 {
        match self {
            Self::KoneIi => 0x5008,
            Self::VulcanPro => 0x30f7,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::KoneIi => "Turtle Beach Kone II",
            Self::VulcanPro => "ROCCAT Vulcan Pro",
        }
    }

    pub const fn id(self) -> catalog::Id {
        catalog::Id(self.vendor_id(), self.product_id())
    }
}

impl fmt::Display for DeviceModel {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.name())
    }
}

/// Présence d'un modèle, d'après l'inventaire USB seul.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceStatus {
    pub model: DeviceModel,
    /// Nombre d'interfaces HID ; zéro si l'appareil est absent.
    pub interfaces: usize,
    /// Version du microprogramme annoncée par l'appareil.
    pub firmware: Option<u16>,
}

impl DeviceStatus {
    pub const fn absent(model: DeviceModel) -> Self {
        Self {
            model,
            interfaces: 0,
            firmware: None,
        }
    }

    pub const fn is_present(&self) -> bool {
        self.interfaces > 0
    }

    pub fn firmware_version(&self) -> Option<firmware::Version> {
        self.firmware.map(firmware::Version)
    }
}
