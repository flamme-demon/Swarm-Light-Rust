//! Éclairage que l'ordinateur prête aux modèles simplement reconnus.
//!
//! L'appareil n'enregistre rien : ses propres réglages reviennent dès que
//! l'application rend la lumière, ou qu'il est débranché.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::catalog::{Id, Model};
use crate::effects::{self, Brush};
use crate::hid::{self, LampPort, Light};
use crate::lamp::Zones;
use crate::link::{Result, Rgb, invalid};
use crate::live::Control;
use crate::store::{Preferences, Store};
use crate::vulcan::keys::{self, HEIGHT};
use crate::vulcan::{Effect, SPEED_MAX, SPEED_MIN, THEMES};

/// Une image immobile est quand même renvoyée à ce rythme, par prudence.
const KEEP: Duration = Duration::from_secs(1);
/// Rythme des coups d'œil aux branchements et aux préférences.
const REFRESH: Duration = Duration::from_secs(5);
/// Le même après un refus, qui peut ne durer qu'un instant.
const RETRY: Duration = Duration::from_secs(1);

/// Ce qu'un appareil doit montrer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ambience {
    pub effect: Effect,
    pub speed: u8,
    /// Luminosité, de 0 à 100.
    pub percent: u8,
    /// Rang dans [`THEMES`].
    pub theme: usize,
    pub color: Rgb,
    /// Zones ou touches d'une autre couleur, voir [`Zones::marks`].
    pub own: BTreeMap<u8, Rgb>,
}

impl Default for Ambience {
    fn default() -> Self {
        Self {
            effect: Effect::Fixed,
            speed: 6,
            percent: 80,
            theme: 0,
            color: Rgb(255, 255, 255),
            own: BTreeMap::new(),
        }
    }
}

/// Effets possibles sur ces zones. Ceux qui suivent les frappes n'y sont pas :
/// il faudrait lire un clavier que personne n'a encore essayé.
pub fn effects_for(zones: &Zones) -> Vec<Effect> {
    let keys = matches!(zones, Zones::Keys(_));
    let fits = |effect: &Effect| !effect.follows_typing() && (keys || *effect != Effect::Snake);
    Effect::ALL.into_iter().filter(fits).collect()
}

impl Ambience {
    pub fn color_of(&self, mark: u8) -> Rgb {
        self.own.get(&mark).copied().unwrap_or(self.color)
    }

    /// Donne une couleur à une zone. La couleur commune n'est pas répétée.
    pub fn set_color(&mut self, mark: u8, color: Rgb) {
        if color == self.color {
            self.own.remove(&mark);
        } else {
            self.own.insert(mark, color);
        }
    }

    /// Une seule couleur partout.
    pub fn fill(&mut self, color: Rgb) {
        self.color = color;
        self.own.clear();
    }

    pub fn animated(&self) -> bool {
        self.percent > 0 && self.effect != Effect::Fixed
    }

    /// Refuse ce que l'appareil ne sait pas montrer.
    pub fn check(&self, zones: &Zones) -> Result<()> {
        if !effects_for(zones).contains(&self.effect) {
            return invalid(format!(
                "cet appareil ne montre pas « {} »",
                self.effect.label()
            ));
        }
        if !(SPEED_MIN..=SPEED_MAX).contains(&self.speed) {
            return invalid("la vitesse va de 1 à 11");
        }
        if self.percent > 100 {
            return invalid("la luminosité va de 0 à 100 %");
        }
        if self.theme >= THEMES.len() {
            return invalid("dégradé inconnu");
        }
        if !self.own.keys().all(|mark| zones.has(*mark)) {
            return invalid("cet appareil n’éclaire pas cette zone");
        }
        Ok(())
    }

    /// Couleur de chaque zone à l'instant `time`.
    pub fn colors(&self, zones: &Zones, time: Duration) -> Vec<(u8, Rgb)> {
        let brightness = f32::from(self.percent) / 100.0;
        let brush = Brush::new(self.effect, self.speed, &THEMES[self.theme].1, time);
        let paint = |mark: u8, place: (f32, f32)| {
            let color = brush.color(mark, place, self.color_of(mark));
            (mark, color.scale(brightness))
        };
        match zones {
            Zones::Keys(_) => keys::every()
                .filter(|key| zones.has(key.led))
                .map(|key| paint(key.led, effects::center(key)))
                .collect(),
            Zones::Areas(areas) => (0u8..)
                .zip(*areas)
                .map(|(mark, area)| paint(mark, (Zones::across(area), HEIGHT / 2.0)))
                .collect(),
        }
    }
}

/// Appareil dont l'ordinateur tient la lumière.
struct Lit {
    model: &'static Model,
    zones: Zones,
    port: LampPort,
    ambience: Ambience,
    sent: Option<(Vec<(u8, Rgb)>, Instant)>,
}

impl Lit {
    fn show(&mut self, time: Duration) -> Result<()> {
        let image = self.ambience.colors(&self.zones, time);
        let same = |(last, at): &(Vec<(u8, Rgb)>, Instant)| *last == image && at.elapsed() < KEEP;
        if !self.sent.as_ref().is_some_and(same) {
            self.port.show(&image)?;
            self.sent = Some((image, Instant::now()));
        }
        Ok(())
    }
}

const MARK: &str = "lumiere-";

/// Marque laissée tant que l'ordinateur tient la lumière d'un appareil.
fn mark(id: Id) -> String {
    format!("{MARK}{:04x}-{:04x}", id.0, id.1)
}

/// Rend la lumière à un appareil, et oublie qu'on la tenait.
fn give(store: &Store, id: Id, port: &mut LampPort) -> Result<()> {
    port.give()?;
    store.hold(&mark(id), false)
}

/// Accorde les appareils tenus à ce que demandent les préférences. Faux si l'un
/// d'eux a refusé.
fn follow(store: &Store, control: &Control, lit: &mut Vec<Lit>) -> bool {
    // Une lecture ratée garde ce qui est montré.
    let Ok(preferences) = store.preferences() else {
        return true;
    };
    // Le cas de presque tout le monde : rien à chercher.
    if lit.is_empty() && !needed(&preferences) && !store.holds_any(MARK) {
        control.set_troubles(Vec::new());
        return true;
    }
    let wanted = |model: &Model| {
        let zones = model.lamp?.zones;
        let ambience = preferences.ambience(model.id)?;
        ambience.check(&zones).is_ok().then_some(ambience)
    };
    lit.retain_mut(|one| match wanted(one.model) {
        Some(ambience) => {
            one.ambience = ambience;
            true
        }
        None => {
            // Débranché, il a déjà repris sa lumière.
            let _ = give(store, one.model.id, &mut one.port);
            false
        }
    });
    let mut troubles = Vec::new();
    for found in hid::others() {
        let id = found.model.id;
        if found.light != Light::Ready || lit.iter().any(|one| one.model.id == id) {
            continue;
        }
        let Some(lamp) = found.model.lamp else {
            continue;
        };
        let ambience = wanted(found.model);
        let held = store.holds(&mark(id));
        if ambience.is_none() && !held {
            continue;
        }
        let done = LampPort::open(found.model).and_then(|mut port| {
            let Some(ambience) = ambience else {
                // Un programme arrêté net avait gardé la lumière.
                return give(store, id, &mut port);
            };
            store.hold(&mark(id), true)?;
            port.take()?;
            lit.push(Lit {
                model: found.model,
                zones: lamp.zones,
                port,
                ambience,
                sent: None,
            });
            Ok(())
        });
        if let Err(error) = done {
            troubles.push((id, error.to_string()));
        }
    }
    let fine = troubles.is_empty();
    control.set_troubles(troubles);
    fine
}

/// Éclaire les autres modèles tant que `stop` est faux, puis leur rend la
/// lumière, sauf si un autre programme prend la suite.
pub fn serve(store: &Store, stop: &AtomicBool, control: &Control) {
    let start = Instant::now();
    let mut lit: Vec<Lit> = Vec::new();
    while !stop.load(Ordering::Relaxed) {
        let seen = control.changes();
        let fine = follow(store, control, &mut lit);
        let look = Instant::now() + if fine { REFRESH } else { RETRY };
        while !stop.load(Ordering::Relaxed) && control.changes() == seen && Instant::now() < look {
            // Un appareil débranché s'en va ; rebranché, il est repris.
            lit.retain_mut(|one| one.show(start.elapsed()).is_ok());
            let moving = lit.iter().filter(|one| one.ambience.animated());
            if let Some(pace) = moving.map(|one| one.port.pace()).max() {
                std::thread::sleep(pace);
            } else {
                let left = look.saturating_duration_since(Instant::now());
                let nap = if lit.is_empty() { left } else { left.min(KEEP) };
                control.rest(stop, nap, || control.changes() != seen);
            }
        }
    }
    if control.relayed(stop) {
        return;
    }
    for mut one in lit {
        let _ = give(store, one.model.id, &mut one.port);
    }
}

/// Rend leur lumière aux appareils qu'un programme arrêté tenait encore.
pub fn give_back(store: &Store) -> Result<()> {
    let mut result = Ok(());
    if !store.holds_any(MARK) {
        return result;
    }
    for found in hid::others() {
        let id = found.model.id;
        if store.holds(&mark(id)) {
            let done = LampPort::open(found.model).and_then(|mut port| give(store, id, &mut port));
            result = result.and(done);
        }
    }
    result
}

/// Vrai si un appareil attend de l'ordinateur sa lumière.
pub fn needed(preferences: &Preferences) -> bool {
    !preferences.lumieres.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lamp;

    #[test]
    fn a_key_keeps_its_own_color() {
        let mut ambience = Ambience {
            percent: 100,
            ..Ambience::default()
        };
        ambience.fill(Rgb(0, 0, 255));
        ambience.set_color(2, Rgb(255, 0, 0));
        let zones = lamp::VULCAN_TKL_PRO.zones;
        let colors = ambience.colors(&zones, Duration::ZERO);
        assert_eq!(colors.len(), zones.marks().len());
        for (mark, color) in colors {
            let wanted = if mark == 2 {
                Rgb(255, 0, 0)
            } else {
                Rgb(0, 0, 255)
            };
            assert_eq!(color, wanted);
        }
        ambience.set_color(2, Rgb(0, 0, 255));
        assert!(ambience.own.is_empty());
    }

    #[test]
    fn brightness_dims_everything() {
        let ambience = Ambience {
            percent: 0,
            ..Ambience::default()
        };
        let colors = ambience.colors(&lamp::KONE_XP.zones, Duration::ZERO);
        assert_eq!(colors.len(), 20);
        assert!(colors.iter().all(|(_, color)| *color == Rgb::default()));
        assert!(!ambience.animated());
    }

    #[test]
    fn a_wave_crosses_the_zones() {
        let ambience = Ambience {
            effect: Effect::Wave,
            theme: 1,
            ..Ambience::default()
        };
        let zones = lamp::MAGMA.zones;
        let first = ambience.colors(&zones, Duration::ZERO);
        let later = ambience.colors(&zones, Duration::from_millis(700));
        assert_ne!(first, later);
        assert_ne!(first[0].1, first[2].1);
    }

    #[test]
    fn what_a_device_cannot_show_is_refused() {
        let zones = lamp::TWO_ZONES.zones;
        let good = Ambience::default();
        assert!(good.check(&zones).is_ok());
        let snake = Ambience {
            effect: Effect::Snake,
            ..Ambience::default()
        };
        assert!(snake.check(&zones).is_err());
        assert!(snake.check(&lamp::PYRO.zones).is_ok());
        let mut third = Ambience::default();
        third.set_color(2, Rgb(1, 1, 1));
        assert!(third.check(&zones).is_err());
        let typing = Ambience {
            effect: Effect::TypingFade,
            ..Ambience::default()
        };
        assert!(typing.check(&lamp::PYRO.zones).is_err());
    }
}
