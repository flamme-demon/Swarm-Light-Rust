//! Lumière prêtée par les claviers et souris que l'application ne règle pas.
//!
//! L'ordinateur prend la lumière, envoie ses images, puis la rend. Rien n'est
//! enregistré dans l'appareil : débranché, il retrouve ses propres réglages.
//! Protocoles établis par les projets OpenRGB et Eruption.

mod leds;

use std::time::Duration;

use crate::link::{Rgb, sum};
use crate::vulcan::keys::{self, WIDTH};

/// Longueur d'un paquet de l'interface lumineuse des claviers.
pub const PACKET: usize = 64;

/// Zone lumineuse sans touche.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub name: &'static str,
    /// Place de gauche à droite, de 0 à 1.
    pub x: f32,
}

const fn area(name: &'static str, x: f32) -> Area {
    Area { name, x }
}

/// Ce qu'un modèle éclaire.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Zones {
    /// Diode de la même touche sur le Vulcan Pro, puis diode de ce modèle.
    Keys(&'static [(u8, u8)]),
    /// Zones numérotées dans l'ordre.
    Areas(&'static [Area]),
}

/// Trames d'un clavier de deuxième génération.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Paged {
    /// Taille annoncée de l'image, en-têtes compris.
    total: u16,
    /// Diodes par colonne : autant de rouges, puis de verts, puis de bleus.
    column: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wire {
    /// Vulcan 100, 120 et TKL.
    First,
    Second(Paged),
    Horde,
    /// Début du message de couleurs d'une souris, puis taille d'une zone.
    Mouse {
        head: [u8; 2],
        cell: usize,
    },
}

/// Façon de prêter la lumière d'une famille d'appareils.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lamp {
    pub zones: Zones,
    wire: Wire,
    /// Interface USB qui reçoit les images, si ce n'est pas celle des réglages.
    pub port: Option<i32>,
}

/// Image prête à partir.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Image {
    /// Paquets pour l'interface lumineuse.
    Packets(Vec<[u8; PACKET]>),
    /// Rapport pour l'interface de réglage.
    Report(Vec<u8>),
}

const fn keyboard(leds: &'static [(u8, u8)], wire: Wire) -> Lamp {
    Lamp {
        zones: Zones::Keys(leds),
        wire,
        port: Some(3),
    }
}

const fn second(leds: &'static [(u8, u8)], total: u16, column: usize) -> Lamp {
    keyboard(leds, Wire::Second(Paged { total, column }))
}

const fn mouse(zones: &'static [Area], head: [u8; 2], cell: usize) -> Lamp {
    Lamp {
        zones: Zones::Areas(zones),
        wire: Wire::Mouse { head, cell },
        port: None,
    }
}

pub const VULCAN_FIRST: Lamp = keyboard(leds::FIRST, Wire::First);
pub const VULCAN_TKL: Lamp = keyboard(leds::TKL, Wire::First);
pub const VULCAN_PRO: Lamp = second(leds::SECOND, 384, 12);
pub const VULCAN_TKL_PRO: Lamp = second(leds::TKL, 308, 12);
pub const PYRO: Lamp = second(leds::SECOND, 378, 1);
pub const VULCAN_II: Lamp = second(leds::VULCAN_II, 394, 1);
pub const VULCAN_II_MAX: Lamp = second(leds::VULCAN_II_MAX, 567, 1);
pub const VULCAN_II_MINI: Lamp = second(leds::VULCAN_II_MINI, 345, 1);
/// Toutes les rouges, puis les vertes, puis les bleues : une seule colonne.
pub const VULCAN_II_TKL_PRO: Lamp = Lamp {
    port: Some(4),
    ..second(leds::VULCAN_II_TKL_PRO, 320, 91)
};
pub const MAGMA: Lamp = Lamp {
    zones: Zones::Areas(&[
        area("Zone 1", 0.1),
        area("Zone 2", 0.3),
        area("Zone 3", 0.5),
        area("Zone 4", 0.7),
        area("Zone 5", 0.9),
    ]),
    wire: Wire::Second(Paged {
        total: 64,
        column: 5,
    }),
    port: Some(3),
};
pub const HORDE: Lamp = Lamp {
    zones: Zones::Areas(&[
        area("Zone 1", 0.08),
        area("Zone 2", 0.25),
        area("Zone 3", 0.42),
        area("Zone 4", 0.58),
        area("Zone 5", 0.75),
        area("Zone 6", 0.92),
    ]),
    wire: Wire::Horde,
    port: None,
};

const SHORT: [u8; 2] = [0x0d, 0x0b];
pub const ONE_ZONE: Lamp = mouse(&[area("Zone 1", 0.5)], SHORT, 3);
pub const TWO_ZONES: Lamp = mouse(&[area("Zone 1", 0.3), area("Zone 2", 0.7)], SHORT, 3);
pub const KOVA_AIMO: Lamp = mouse(&[area("Zone 1", 0.3), area("Zone 2", 0.7)], [0x0a, 0x08], 3);
pub const KONE_AIMO: Lamp = mouse(
    &[
        area("Molette", 0.5),
        area("Bande gauche 1", 0.25),
        area("Bande gauche 2", 0.28),
        area("Bande gauche 3", 0.31),
        area("Bande gauche 4", 0.34),
        area("Bande droite 1", 0.75),
        area("Bande droite 2", 0.72),
        area("Bande droite 3", 0.69),
        area("Bande droite 4", 0.66),
        area("Bas à gauche", 0.4),
        area("Bas à droite", 0.6),
    ],
    [0x0d, 0x2e],
    4,
);
pub const KONE_XP: Lamp = mouse(
    &[
        area("Bande gauche 1", 0.2),
        area("Bande gauche 2", 0.23),
        area("Bande gauche 3", 0.26),
        area("Bande gauche 4", 0.29),
        area("Bande gauche 5", 0.32),
        area("Bande gauche 6", 0.35),
        area("Bande gauche 7", 0.38),
        area("Bande gauche 8", 0.41),
        area("Bande gauche 9", 0.44),
        area("Bande droite 1", 0.8),
        area("Bande droite 2", 0.77),
        area("Bande droite 3", 0.74),
        area("Bande droite 4", 0.71),
        area("Bande droite 5", 0.68),
        area("Bande droite 6", 0.65),
        area("Bande droite 7", 0.62),
        area("Bande droite 8", 0.59),
        area("Bande droite 9", 0.56),
        area("Molette", 0.5),
        area("Bouton DPI", 0.5),
    ],
    [0x0d, 0x7a],
    6,
);

impl Zones {
    /// Numéro de chaque réglage de couleur : la diode de la touche sur le
    /// Vulcan Pro, ou le rang de la zone.
    pub fn marks(&self) -> Vec<u8> {
        match self {
            Self::Keys(_) => keys::every()
                .map(|key| key.led)
                .filter(|led| self.has(*led))
                .collect(),
            Self::Areas(areas) => (0..areas.len() as u8).collect(),
        }
    }

    /// Vrai si ce modèle éclaire cette zone.
    pub fn has(&self, mark: u8) -> bool {
        match self {
            Self::Keys(leds) => leds.iter().any(|(ours, _)| *ours == mark),
            Self::Areas(areas) => usize::from(mark) < areas.len(),
        }
    }

    /// Place d'une zone sans touche sur la largeur du dessin d'un clavier.
    pub fn across(area: &Area) -> f32 {
        area.x * WIDTH
    }
}

impl Lamp {
    /// Rapports de réglage que l'appareil doit annoncer, avec leur longueur.
    /// Un appareil qui n'annonce pas exactement ceux-là ne reçoit rien.
    pub fn features(&self) -> Vec<(u8, usize)> {
        let mut found: Vec<(u8, usize)> = vec![(0x04, 4)];
        let image = match self.image(&[], false) {
            Image::Report(report) => Some(report),
            Image::Packets(_) => None,
        };
        for report in self.take().iter().chain(&self.give()).chain(&image) {
            let wanted = (report[0], report.len());
            if !found.contains(&wanted) {
                found.push(wanted);
            }
        }
        found
    }

    /// Prend la lumière.
    pub fn take(&self) -> Vec<Vec<u8>> {
        match self.wire {
            Wire::First => vec![
                vec![0x15, 0x00, 0x01],
                vec![0x13, 0x08, 0x01, 0, 0, 0, 0, 0],
            ],
            Wire::Second(_) => vec![vec![0x0e, 0x05, 0x01, 0, 0]],
            Wire::Horde => vec![vec![0x13, 0x08, 0x01, 0, 0, 0, 0, 0]],
            Wire::Mouse { .. } => vec![vec![0x0e, 0x06, 0x01, 0x01, 0, 0xff]],
        }
    }

    /// Rend la lumière à l'appareil, qui reprend son propre éclairage.
    pub fn give(&self) -> Vec<Vec<u8>> {
        match self.wire {
            Wire::First => vec![
                vec![0x13, 0x08, 0x00, 0, 0, 0, 0, 0],
                vec![0x15, 0x00, 0x00],
            ],
            Wire::Second(_) => vec![vec![0x0e, 0x05, 0x00, 0, 0]],
            Wire::Horde => vec![vec![0x13, 0x08, 0x00, 0, 0, 0, 0, 0]],
            Wire::Mouse { .. } => vec![vec![0x0e, 0x06, 0x00, 0x00, 0, 0xff]],
        }
    }

    /// Temps entre deux images. Un rapport de réglage est plus lent qu'un paquet.
    pub fn pace(&self) -> Duration {
        Duration::from_millis(if self.port.is_some() { 33 } else { 50 })
    }

    /// Image à partir de la couleur de chaque réglage, voir [`Zones::marks`].
    /// `swapped` : ce microprogramme lit la taille à l'envers.
    pub fn image(&self, colors: &[(u8, Rgb)], swapped: bool) -> Image {
        let of = |mark: u8| {
            colors
                .iter()
                .find(|(ours, _)| *ours == mark)
                .map_or(Rgb::default(), |(_, color)| *color)
        };
        let lights: Vec<(usize, Rgb)> = match self.zones {
            Zones::Keys(leds) => leds
                .iter()
                .map(|(mark, led)| (usize::from(*led), of(*mark)))
                .collect(),
            Zones::Areas(areas) => (0..areas.len()).map(|at| (at, of(at as u8))).collect(),
        };
        match self.wire {
            Wire::First => first(&lights),
            Wire::Second(paged) => paged.packets(&lights, swapped),
            Wire::Horde => {
                let mut report = vec![0x18, 0x18, 0xff, 0xff];
                report.extend(lights.iter().flat_map(|(_, c)| [c.0, c.1, c.2]));
                let total = sum(&report).to_le_bytes();
                report.extend(total);
                Image::Report(report)
            }
            Wire::Mouse { head, cell } => {
                // Ce qui suit les trois couleurs d'une zone reste à fond.
                let mut report = vec![0; usize::from(head[1])];
                report[..2].copy_from_slice(&head);
                for (at, color) in lights {
                    let place = &mut report[2 + cell * at..][..cell];
                    place.fill(0xff);
                    place[..3].copy_from_slice(&[color.0, color.1, color.2]);
                }
                Image::Report(report)
            }
        }
    }
}

/// Place d'une diode dans des colonnes de rouges, de verts puis de bleus.
fn spread(data: &mut [u8], column: usize, lights: &[(usize, Rgb)]) {
    for (led, color) in lights {
        let at = 3 * column * (led / column) + led % column;
        data[at] = color.0;
        data[at + column] = color.1;
        data[at + 2 * column] = color.2;
    }
}

/// Première génération : un en-tête, puis l'image coulée dans sept paquets.
fn first(lights: &[(usize, Rgb)]) -> Image {
    let mut data = [0; 7 * PACKET];
    data[..4].copy_from_slice(&[0xa1, 0x01, 0x01, 0xb4]);
    spread(&mut data[4..], 12, lights);
    Image::Packets(split(&data))
}

fn split(data: &[u8]) -> Vec<[u8; PACKET]> {
    data.as_chunks().0.to_vec()
}

impl Paged {
    /// Deuxième génération : chaque paquet porte son numéro.
    fn packets(self, lights: &[(usize, Rgb)], swapped: bool) -> Image {
        let count = usize::from(self.total).div_ceil(PACKET);
        let head = if self.total > 255 { 4 } else { 3 };
        let mut data = vec![0; count * (PACKET - head)];
        spread(&mut data, self.column, lights);
        let packets = (1u8..).zip(data.chunks(PACKET - head));
        Image::Packets(
            packets
                .map(|(number, part)| {
                    let mut packet = [0; PACKET];
                    packet[0] = 0xa1;
                    packet[1] = number;
                    if number == 1 {
                        let size = match (head, swapped) {
                            (3, _) => [self.total as u8, 0],
                            (_, true) => self.total.to_be_bytes(),
                            (_, false) => self.total.to_le_bytes(),
                        };
                        packet[2..head].copy_from_slice(&size[..head - 2]);
                    }
                    packet[head..].copy_from_slice(part);
                    packet
                })
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects;
    use crate::vulcan::LED_COUNT;

    const RED: Rgb = Rgb(255, 0, 0);
    const MIXED: Rgb = Rgb(1, 2, 3);

    fn packets(image: Image) -> Vec<[u8; PACKET]> {
        match image {
            Image::Packets(packets) => packets,
            Image::Report(_) => panic!("paquets attendus"),
        }
    }

    fn report(image: Image) -> Vec<u8> {
        match image {
            Image::Report(report) => report,
            Image::Packets(_) => panic!("rapport attendu"),
        }
    }

    /// Le Vulcan Pro est le seul modèle vérifié sur le matériel : la recette
    /// commune doit redonner les mêmes octets.
    #[test]
    fn the_verified_keyboard_gets_the_same_bytes() {
        let color = |led: usize| Rgb(led as u8, 200 - led as u8, 7);
        let mut frame = [Rgb::default(); LED_COUNT];
        let mut colors = Vec::new();
        for key in keys::every() {
            frame[usize::from(key.led)] = color(usize::from(key.led));
            colors.push((key.led, color(usize::from(key.led))));
        }
        let ours = packets(VULCAN_PRO.image(&colors, false));
        assert_eq!(ours, effects::packets(&frame));
        assert_eq!(VULCAN_PRO.take(), [[0x0e, 5, 1, 0, 0]]);
        assert_eq!(VULCAN_PRO.give(), [[0x0e, 5, 0, 0, 0]]);
        assert_eq!(VULCAN_PRO.zones.marks().len(), keys::every().count());
    }

    #[test]
    fn every_second_generation_announces_its_size() {
        for (lamp, head, count) in [
            (VULCAN_TKL_PRO, [0xa1, 1, 0x34, 0x01], 5),
            (PYRO, [0xa1, 1, 0x7a, 0x01], 6),
            (VULCAN_II, [0xa1, 1, 0x8a, 0x01], 7),
            (VULCAN_II_MAX, [0xa1, 1, 0x37, 0x02], 9),
            (VULCAN_II_MINI, [0xa1, 1, 0x59, 0x01], 6),
            (VULCAN_II_TKL_PRO, [0xa1, 1, 0x40, 0x01], 5),
        ] {
            let found = packets(lamp.image(&[], false));
            assert_eq!(found[0][..4], head);
            assert_eq!(found.len(), count);
            assert_eq!(found[1][..4], [0xa1, 2, 0, 0]);
        }
        let swapped = packets(VULCAN_II.image(&[], true));
        assert_eq!(swapped[0][..4], [0xa1, 1, 0x01, 0x8a]);
    }

    /// Échap vaut la diode 2 du Vulcan Pro.
    #[test]
    fn a_key_lands_where_each_model_expects_it() {
        let pyro = packets(PYRO.image(&[(2, MIXED)], false));
        assert_eq!(pyro[0][4 + 6..][..3], [1, 2, 3]);
        let planar = packets(VULCAN_II_TKL_PRO.image(&[(2, MIXED)], false));
        assert_eq!(planar[0][4], 1);
        assert_eq!(planar[1][4 + 91 - 60], 2);
        assert_eq!(planar[3][4 + 182 - 180], 3);
        let old = packets(VULCAN_FIRST.image(&[(2, MIXED)], false));
        assert_eq!(old[0][..5], [0xa1, 1, 1, 0xb4, 1]);
        assert_eq!((old[0][16], old[0][28]), (2, 3));
        assert_eq!(old.len(), 7);
    }

    #[test]
    fn a_magma_shows_five_zones() {
        let colors: Vec<_> = (0..5).map(|zone| (zone, MIXED)).collect();
        let found = packets(MAGMA.image(&colors, false));
        assert_eq!(found.len(), 1);
        let mut wanted = vec![0xa1, 1, 0x40];
        wanted.extend([1; 5]);
        wanted.extend([2; 5]);
        wanted.extend([3; 5]);
        assert_eq!(found[0][..18], wanted);
    }

    #[test]
    fn a_horde_message_ends_with_its_sum() {
        let found = report(HORDE.image(&[(0, RED)], false));
        assert_eq!(found.len(), 0x18);
        assert_eq!(found[..7], [0x18, 0x18, 0xff, 0xff, 255, 0, 0]);
        // 18 + 18 + ff + ff + ff
        assert_eq!(found[22..], [0x2d, 0x03]);
    }

    #[test]
    fn mice_get_one_report_per_image() {
        let two = report(TWO_ZONES.image(&[(1, MIXED)], false));
        assert_eq!(two, [0x0d, 0x0b, 0, 0, 0, 1, 2, 3, 0, 0, 0]);
        let kova = report(KOVA_AIMO.image(&[(0, MIXED)], false));
        assert_eq!(kova, [0x0a, 0x08, 1, 2, 3, 0, 0, 0]);
        let aimo = report(KONE_AIMO.image(&[(10, MIXED)], false));
        assert_eq!(aimo.len(), 0x2e);
        assert_eq!(aimo[42..], [1, 2, 3, 0xff]);
        let xp = report(KONE_XP.image(&[(19, MIXED)], false));
        assert_eq!(xp.len(), 0x7a);
        assert_eq!(xp[116..], [1, 2, 3, 0xff, 0xff, 0xff]);
        assert_eq!(TWO_ZONES.take(), [[0x0e, 6, 1, 1, 0, 0xff]]);
        assert_eq!(TWO_ZONES.give(), [[0x0e, 6, 0, 0, 0, 0xff]]);
        assert_eq!(TWO_ZONES.features(), [(4, 4), (0x0e, 6), (0x0d, 11)]);
    }

    #[test]
    fn only_lighting_reports_are_ever_sent() {
        let known = [0x04, 0x0a, 0x0d, 0x0e, 0x13, 0x15, 0x18];
        for lamp in [
            VULCAN_FIRST,
            VULCAN_TKL,
            VULCAN_PRO,
            VULCAN_TKL_PRO,
            PYRO,
            VULCAN_II,
            VULCAN_II_MAX,
            VULCAN_II_MINI,
            VULCAN_II_TKL_PRO,
            MAGMA,
            HORDE,
            ONE_ZONE,
            TWO_ZONES,
            KOVA_AIMO,
            KONE_AIMO,
            KONE_XP,
        ] {
            let features = lamp.features();
            assert!(features.iter().all(|(id, _)| known.contains(id)));
            assert!(!lamp.zones.marks().is_empty());
        }
    }
}
