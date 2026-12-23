//! Profil complet d'un appareil, quel que soit le modèle.

use std::collections::BTreeMap;

use crate::action::Action;
use crate::link::{Error, Port, Result, sealed};
use crate::macros::Macro;
use crate::{DeviceModel, kone, link, vulcan};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Profile {
    Vulcan(Box<vulcan::Profile>),
    Kone(Box<kone::Profile>),
}

/// Contenu brut d'un profil : nom du bloc → octets, touche → macro.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Parts {
    pub blocks: BTreeMap<String, Vec<u8>>,
    pub macros: BTreeMap<String, Macro>,
}

impl Profile {
    pub const fn model(&self) -> DeviceModel {
        match self {
            Self::Vulcan(_) => DeviceModel::VulcanPro,
            Self::Kone(_) => DeviceModel::KoneIi,
        }
    }

    pub fn read(port: &mut (impl Port + ?Sized), model: DeviceModel, slot: u8) -> Result<Self> {
        Ok(match model {
            DeviceModel::VulcanPro => Self::Vulcan(Box::new(vulcan::read(port, slot)?)),
            DeviceModel::KoneIi => Self::Kone(Box::new(kone::read(port, slot)?)),
        })
    }

    fn write(
        port: &mut (impl Port + ?Sized),
        slot: u8,
        current: &Self,
        wanted: &Self,
    ) -> Result<Self> {
        match (current, wanted) {
            (Self::Vulcan(current), Self::Vulcan(wanted)) => {
                vulcan::write(port, slot, current, wanted).map(|now| Self::Vulcan(Box::new(now)))
            }
            (Self::Kone(current), Self::Kone(wanted)) => {
                kone::write(port, slot, current, wanted).map(|now| Self::Kone(Box::new(now)))
            }
            _ => Err(wrong_model()),
        }
    }

    pub fn has_same_settings(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Vulcan(a), Self::Vulcan(b)) => a.has_same_settings(b),
            (Self::Kone(a), Self::Kone(b)) => a.has_same_settings(b),
            _ => false,
        }
    }

    pub fn copy_from(&mut self, other: &Self) -> Result<()> {
        match (self, other) {
            (Self::Vulcan(a), Self::Vulcan(b)) => a.copy_from(b),
            (Self::Kone(a), Self::Kone(b)) => a.copy_from(b),
            _ => return Err(wrong_model()),
        }
        Ok(())
    }

    pub fn parts(&self) -> Parts {
        match self {
            Self::Vulcan(profile) => profile.parts(),
            Self::Kone(profile) => profile.parts(),
        }
    }

    pub fn from_parts(model: DeviceModel, parts: Parts) -> Result<Self> {
        Ok(match model {
            DeviceModel::VulcanPro => Self::Vulcan(Box::new(vulcan::Profile::from_parts(parts)?)),
            DeviceModel::KoneIi => Self::Kone(Box::new(kone::Profile::from_parts(parts)?)),
        })
    }

    pub const fn as_vulcan(&self) -> Option<&vulcan::Profile> {
        match self {
            Self::Vulcan(profile) => Some(profile),
            Self::Kone(_) => None,
        }
    }

    pub const fn as_kone(&self) -> Option<&kone::Profile> {
        match self {
            Self::Kone(profile) => Some(profile),
            Self::Vulcan(_) => None,
        }
    }

    pub const fn as_vulcan_mut(&mut self) -> Option<&mut vulcan::Profile> {
        match self {
            Self::Vulcan(profile) => Some(profile),
            Self::Kone(_) => None,
        }
    }

    pub const fn as_kone_mut(&mut self) -> Option<&mut kone::Profile> {
        match self {
            Self::Kone(profile) => Some(profile),
            Self::Vulcan(_) => None,
        }
    }
}

fn wrong_model() -> Error {
    Error::Invalid("ce profil vient d’un autre appareil".into())
}

/// Écrit `wanted` dans un emplacement.
///
/// L'état présent est relu d'abord. S'il diffère de `base`, le profil a changé
/// ailleurs et rien n'est envoyé. `backup` reçoit l'état présent avant la
/// première écriture. Si l'écriture échoue en route, cet état est remis.
pub fn apply(
    port: &mut (impl Port + ?Sized),
    slot: u8,
    base: Option<&Profile>,
    wanted: &Profile,
    backup: impl FnOnce(&Profile) -> Result<()>,
) -> Result<Profile> {
    link::check_slot(slot)?;
    let before = Profile::read(port, wanted.model(), slot)?;
    if let Some(base) = base
        && !before.has_same_settings(base)
    {
        return Err(Error::Invalid(format!(
            "le profil {} a changé depuis sa lecture : relisez-le avant d’appliquer",
            slot + 1
        )));
    }
    replace(port, slot, &before, wanted, backup)
}

/// Comme [`apply`], pour les réglages envoyés au fil de l'eau.
///
/// Les touches de l'appareil changent aussi le profil : luminosité, palier,
/// effet. Seuls les changements faits entre `base` et `wanted` sont reportés sur
/// l'état présent ; le reste est gardé.
pub fn amend(
    port: &mut (impl Port + ?Sized),
    slot: u8,
    base: &Profile,
    wanted: &Profile,
    backup: impl FnOnce(&Profile) -> Result<()>,
) -> Result<Profile> {
    link::check_slot(slot)?;
    let before = Profile::read(port, wanted.model(), slot)?;
    let wanted = merge(base, wanted, &before)?;
    replace(port, slot, &before, &wanted, backup)
}

/// Début et taille d'un réglage : la fonction d'une touche tient sur quatre
/// octets inséparables, le reste se compare octet par octet.
fn grain(block: &str) -> (usize, usize) {
    if block == "boutons" || block.starts_with("zone-") {
        (3, 4)
    } else {
        (0, 1)
    }
}

/// Reporte sur `now` les seuls changements faits entre `base` et `wanted`.
pub fn merge(base: &Profile, wanted: &Profile, now: &Profile) -> Result<Profile> {
    let model = now.model();
    if base.model() != model || wanted.model() != model {
        return Err(wrong_model());
    }
    let (base, wanted, mut parts) = (base.parts(), wanted.parts(), now.parts());
    for (name, bytes) in &mut parts.blocks {
        let (Some(from), Some(to)) = (base.blocks.get(name), wanted.blocks.get(name)) else {
            continue;
        };
        let (start, size) = grain(name);
        // La somme finale est recalculée après coup.
        let end = bytes.len() - 2;
        for at in (start..end).step_by(size) {
            let field = at..end.min(at + size);
            if from[field.clone()] != to[field.clone()] {
                bytes[field.clone()].copy_from_slice(&to[field]);
            }
        }
        *bytes = sealed(std::mem::take(bytes));
    }
    for place in base.macros.keys().chain(wanted.macros.keys()) {
        let content = wanted.macros.get(place);
        if base.macros.get(place) == content {
            continue;
        }
        match content {
            Some(content) => parts.macros.insert(place.clone(), content.clone()),
            None => parts.macros.remove(place),
        };
    }
    let mut merged = Profile::from_parts(model, parts)?;
    if let Profile::Kone(profile) = &mut merged {
        profile.settings.leave_disabled_stage();
    }
    Ok(merged)
}

/// Sauvegarde `before`, écrit `wanted`, relit. En cas d'échec, remet `before`.
fn replace(
    port: &mut (impl Port + ?Sized),
    slot: u8,
    before: &Profile,
    wanted: &Profile,
    backup: impl FnOnce(&Profile) -> Result<()>,
) -> Result<Profile> {
    if before.has_same_settings(wanted) {
        return Ok(before.clone());
    }
    backup(before)?;
    let error = match Profile::write(port, slot, before, wanted) {
        Ok(now) => return Ok(now),
        Err(error) => error,
    };
    if matches!(error, Error::Invalid(_)) {
        return Err(error);
    }
    let undone = Profile::read(port, wanted.model(), slot)
        .and_then(|now| Profile::write(port, slot, &now, before));
    Err(Error::Unapplied {
        cause: Box::new(error),
        restored: undone.is_ok(),
    })
}

/// Change une couleur, une touche, une macro et, sur la souris, un palier DPI.
/// Aucun clic principal n'est concerné.
fn trial(original: &Profile) -> Result<Profile> {
    let mut content = Macro::new("Essai");
    content.tap(0x04, 20);
    let mut wanted = original.clone();
    match &mut wanted {
        Profile::Vulcan(profile) => {
            let light = &mut profile.lighting;
            let led = vulcan::keys::KEYS[0].led;
            light.set_color(led, light.color(led).inverse());
            let key = vulcan::Spot::parse("f:F12")?;
            let swapped = if profile.action(key).slug() == "muet" {
                "volume-plus"
            } else {
                "muet"
            };
            profile.set_action(key, Action::parse(swapped, true)?)?;
            profile.set_macro(vulcan::Spot::parse("m:6")?, content)?;
        }
        Profile::Kone(profile) => {
            let settings = &mut profile.settings;
            let dpi = settings.dpi(0);
            settings.set_dpi(0, if dpi == 450 { 500 } else { 450 })?;
            settings.set_zone_color(0, settings.zone_color(0).inverse())?;
            let button = kone::Button::parse("dpi-moins")?;
            let swapped = if profile.action(button).slug() == "muet" {
                "volume-plus"
            } else {
                "muet"
            };
            profile.set_action(button, Action::parse(swapped, false)?)?;
            profile.set_macro(kone::Button::parse("shift:arrière")?, content)?;
        }
    }
    Ok(wanted)
}

/// Essai d'écriture réversible : modifie un emplacement par le même chemin que
/// la fenêtre, relit, puis remet l'original et vérifie qu'il est revenu.
pub fn rehearse(
    port: &mut (impl Port + ?Sized),
    model: DeviceModel,
    slot: u8,
    mut step: impl FnMut(&str),
) -> Result<()> {
    let original = Profile::read(port, model, slot)?;
    let wanted = trial(&original)?;
    step("Écriture des réglages d’essai");
    let written = amend(port, slot, &original, &wanted, |_| Ok(()))?;
    step("Réglages d’essai relus à l’identique");
    apply(port, slot, Some(&written), &original, |_| Ok(()))?;
    step("Réglages d’origine remis et relus");
    Ok(())
}
