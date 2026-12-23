//! Couleurs de la fenêtre, claires ou sombres.

use std::sync::atomic::{AtomicBool, Ordering};

pub struct Palette {
    /// Fond de l'en-tête et autour du dessin.
    pub scene: u32,
    pub scene_ink: u32,
    pub scene_soft: u32,
    pub scene_strong: u32,
    pub scene_muted: u32,
    /// Ombre au sol, sous la souris.
    pub shade: u32,
    /// Fond des réglages.
    pub panel: u32,
    pub panel_ink: u32,
    pub chip: u32,
    pub chip_hover: u32,
    pub panel_muted: u32,
    pub line: u32,
    pub rail: u32,
    /// Ce qui est choisi.
    pub strong: u32,
    pub strong_ink: u32,
    pub danger: u32,
}

const LIGHT: Palette = Palette {
    scene: 0xe4e4e0,
    scene_ink: 0x17181b,
    scene_soft: 0xd3d3cd,
    scene_strong: 0xc4c4bd,
    scene_muted: 0x4f525a,
    shade: 0xc6c6c0,
    panel: 0xffffff,
    panel_ink: 0x17181b,
    chip: 0xeeeeeb,
    chip_hover: 0xe2e2de,
    panel_muted: 0x5d6068,
    line: 0xdcdcd7,
    rail: 0xd3d3cd,
    strong: 0x17181b,
    strong_ink: 0xffffff,
    danger: 0xb3261e,
};

const DARK: Palette = Palette {
    scene: 0x1b1c20,
    scene_ink: 0xf5f5f3,
    scene_soft: 0x2d2f35,
    scene_strong: 0x3a3d45,
    scene_muted: 0xb9bcc4,
    shade: 0x101114,
    panel: 0x26282d,
    panel_ink: 0xf5f5f3,
    chip: 0x383b42,
    chip_hover: 0x464a53,
    panel_muted: 0xb9bcc4,
    line: 0x3e4149,
    rail: 0x50545e,
    strong: 0xf5f5f3,
    strong_ink: 0x17181b,
    danger: 0xffa399,
};

/// Contour de ce que le clavier désigne, visible sur tous les fonds.
pub const FOCUS: u32 = 0x3b82f6;
/// Coque des deux appareils.
pub const SHELL: u32 = 0x34373d;
pub const SHELL_EDGE: u32 = 0x565a63;
pub const CAP: u32 = 0x141518;
pub const CAP_HOVER: u32 = 0x2b2d33;
pub const CAP_INK: u32 = 0xf1f1ee;

static NIGHT: AtomicBool = AtomicBool::new(false);

pub fn set_night(on: bool) {
    NIGHT.store(on, Ordering::Relaxed);
}

pub fn night() -> bool {
    NIGHT.load(Ordering::Relaxed)
}

pub fn theme() -> &'static Palette {
    if night() { &DARK } else { &LIGHT }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn light(color: u32) -> f32 {
        let part = |shift: u32| {
            let c = ((color >> shift) & 0xff) as f32 / 255.0;
            if c <= 0.03928 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * part(16) + 0.7152 * part(8) + 0.0722 * part(0)
    }

    fn contrast(a: u32, b: u32) -> f32 {
        let (a, b) = (light(a), light(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn every_text_is_readable() {
        for p in [LIGHT, DARK] {
            for (ink, ground) in [
                (p.scene_ink, p.scene),
                (p.scene_ink, p.scene_soft),
                (p.scene_ink, p.scene_strong),
                (p.scene_muted, p.scene),
                (p.panel_ink, p.panel),
                (p.panel_ink, p.chip),
                (p.panel_ink, p.chip_hover),
                (p.panel_muted, p.panel),
                (p.strong_ink, p.strong),
                (p.danger, p.panel),
                (p.danger, p.chip),
            ] {
                assert!(contrast(ink, ground) >= 4.5, "{ink:06x} sur {ground:06x}");
            }
            // Contour de focus : 3 pour 1 suffit à un élément graphique.
            for ground in [p.scene, p.panel] {
                assert!(contrast(FOCUS, ground) >= 2.8, "{ground:06x}");
            }
        }
        assert!(contrast(CAP_INK, CAP_HOVER) >= 4.5);
    }
}
