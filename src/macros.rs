//! Macros : suite d'appuis et de relâchements avec leurs délais.
//!
//! Dans l'appareil, chaque événement tient sur deux octets : le bit 7 indique
//! un relâchement, les sept autres le délai en millisecondes qui le précède.
//! Les longs délais passent par des blocs `00 échelle bas haut`.

use crate::action::{Action, Playback};
use crate::keys;
use crate::link::{self, Error, Result, invalid, sealed, sum};

const EVENTS_MAX: usize = 0x3c0;
const NAME_LEN: usize = 32;
const GROUP_LEN: usize = 40;
const MAX_DELAY_MS: u32 = 3_600_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Event {
    /// Attente avant cet événement, en millisecondes.
    pub delay_ms: u32,
    pub usage: u8,
    pub pressed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Macro {
    pub group: String,
    pub name: String,
    pub playback: Playback,
    pub events: Vec<Event>,
}

/// Différences de mise en page entre les deux appareils.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shape {
    pub len: usize,
    /// Position du groupe ; tout le reste en découle.
    pub start: usize,
    /// Octet ajouté par le clavier après le numéro de touche.
    pub layer: Option<u8>,
}

pub const KONE: Shape = Shape {
    len: 1043,
    start: 5,
    layer: None,
};
pub const VULCAN: Shape = Shape {
    len: 1044,
    start: 6,
    layer: Some(1),
};

impl Macro {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            group: "Mes macros".into(),
            name: name.into(),
            playback: Playback::Times(1),
            events: Vec::new(),
        }
    }

    pub fn validate(&self) -> Result<()> {
        if self.name.trim().is_empty() {
            return invalid("donnez un nom à la macro");
        }
        if self.name.len() >= NAME_LEN || self.group.len() >= GROUP_LEN {
            return invalid("nom de macro ou de groupe trop long");
        }
        if self.events.is_empty() {
            return invalid("la macro est vide");
        }
        let mut held = Vec::new();
        for event in &self.events {
            if event.usage == 0 {
                return invalid("la macro contient une touche nulle");
            }
            if event.delay_ms > MAX_DELAY_MS {
                return invalid("un délai de macro dépasse une heure");
            }
            match (
                event.pressed,
                held.iter().position(|key| *key == event.usage),
            ) {
                (true, None) => held.push(event.usage),
                (true, Some(_)) => {
                    return invalid(format!(
                        "{} est appuyée deux fois",
                        keys::label(event.usage)
                    ));
                }
                (false, Some(at)) => {
                    held.remove(at);
                }
                (false, None) => {
                    return invalid(format!(
                        "{} est relâchée sans avoir été appuyée",
                        keys::label(event.usage)
                    ));
                }
            }
        }
        if let Some(key) = held.first() {
            return invalid(format!("{} reste enfoncée à la fin", keys::label(*key)));
        }
        if matches!(self.playback, Playback::Times(0)) {
            return invalid("la macro doit être jouée au moins une fois");
        }
        if encode_events(&self.events).len() > EVENTS_MAX - 2 {
            return invalid("la macro est trop longue pour la mémoire de l’appareil");
        }
        Ok(())
    }

    /// Valeur à poser sur la touche qui lance cette macro.
    pub fn action(&self) -> Action {
        Action::macro_id(match self.playback {
            Playback::Times(_) | Playback::Toggle => 2,
            Playback::WhileHeld => 1,
        })
    }

    pub fn encode(&self, shape: Shape, slot: u8, key: u8) -> Result<Vec<u8>> {
        self.validate()?;
        let mut bytes = vec![0u8; shape.len];
        bytes[0] = 0x08;
        bytes[1..3].copy_from_slice(&(shape.len as u16).to_le_bytes());
        bytes[3] = slot;
        bytes[4] = key;
        if let Some(layer) = shape.layer {
            bytes[5] = layer;
        }
        let at = shape.start;
        bytes[at..at + self.group.len()].copy_from_slice(self.group.as_bytes());
        let at = at + GROUP_LEN;
        bytes[at..at + self.name.len()].copy_from_slice(self.name.as_bytes());
        let at = at + NAME_LEN;
        // Swarm marque ici une macro à répétition continue.
        let continuous = u16::from(!matches!(self.playback, Playback::Times(_)));
        bytes[at..at + 2].copy_from_slice(&continuous.to_le_bytes());
        let loops = match self.playback {
            Playback::Times(count) => count,
            _ => 0,
        };
        bytes[at + 2..at + 4].copy_from_slice(&loops.to_le_bytes());
        let events = encode_events(&self.events);
        bytes[at + 4..at + 4 + events.len()].copy_from_slice(&events);
        Ok(sealed(bytes))
    }

    /// `None` si l'emplacement ne contient pas de macro.
    pub fn decode(bytes: &[u8], shape: Shape, playback_id: u8) -> Result<Option<Self>> {
        if bytes.len() != shape.len || bytes[0] != 0x08 {
            return Err(Error::Protocol("bloc de macro mal formé".into()));
        }
        let end = shape.len - 2;
        if u16::from_le_bytes([bytes[end], bytes[end + 1]]) != sum(&bytes[..end]) {
            return Err(Error::Protocol("somme du bloc de macro fausse".into()));
        }
        let name_at = shape.start + GROUP_LEN;
        let loop_at = name_at + NAME_LEN + 2;
        let events = decode_events(&bytes[loop_at + 2..loop_at + 2 + EVENTS_MAX]);
        if events.is_empty() {
            return Ok(None);
        }
        let loops = u16::from_le_bytes([bytes[loop_at], bytes[loop_at + 1]]);
        let playback = match (playback_id, loops) {
            (1, _) => Playback::WhileHeld,
            (2, 0) => Playback::Toggle,
            (_, count) => Playback::Times(count.max(1)),
        };
        let name = text(&bytes[name_at..name_at + NAME_LEN]);
        Ok(Some(Self {
            group: text(&bytes[shape.start..name_at]),
            name: if name.is_empty() {
                "Sans nom".into()
            } else {
                name
            },
            playback,
            events,
        }))
    }

    pub fn duration_ms(&self) -> u32 {
        self.events
            .iter()
            .fold(0u32, |total, event| total.saturating_add(event.delay_ms))
    }

    /// Ajoute un appui puis un relâchement, avec une tenue de 20 ms.
    pub fn tap(&mut self, usage: u8, delay_ms: u32) {
        self.events.push(Event {
            delay_ms,
            usage,
            pressed: true,
        });
        self.events.push(Event {
            delay_ms: 20,
            usage,
            pressed: false,
        });
    }
}

fn text(bytes: &[u8]) -> String {
    let end = bytes
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).trim().to_string()
}

fn encode_events(events: &[Event]) -> Vec<u8> {
    let mut out = Vec::new();
    for event in events {
        let mut rest = event.delay_ms;
        while rest > 0x7f {
            let (scale, unit) = match rest {
                0..=0x13_ffec => (1u8, 20),
                0x13_ffed..=0x31_ffce => (2, 50),
                _ => (3, 100),
            };
            let count = (rest / unit).min(0xffff);
            let [lo, hi] = (count as u16).to_le_bytes();
            out.extend([0, scale, lo, hi]);
            rest -= count * unit;
        }
        let release = if event.pressed { 0 } else { 0x80 };
        out.extend([release | rest.max(1) as u8, event.usage]);
    }
    out
}

fn decode_events(bytes: &[u8]) -> Vec<Event> {
    let mut events = Vec::new();
    let mut waiting = 0u32;
    let mut at = 0;
    while at + 1 < bytes.len() {
        let (flag, key) = (bytes[at], bytes[at + 1]);
        if flag == 0 {
            let unit = match key {
                1 => 20,
                2 => 50,
                3 => 100,
                _ => break,
            };
            if at + 3 >= bytes.len() {
                break;
            }
            let count = u16::from_le_bytes([bytes[at + 2], bytes[at + 3]]);
            waiting = waiting.saturating_add(u32::from(count) * unit);
            at += 4;
            continue;
        }
        if key == 0 {
            break;
        }
        // Un délai de 1 ms est le minimum technique : il signifie « aucun ».
        let short = match u32::from(flag & 0x7f) {
            1 => 0,
            delay => delay,
        };
        events.push(Event {
            delay_ms: waiting.saturating_add(short),
            usage: key,
            pressed: flag & 0x80 == 0,
        });
        waiting = 0;
        at += 2;
    }
    events
}

/// Lit une macro : `04 profil touche couche`, puis le bloc `08`.
pub fn read(
    port: &mut (impl link::Port + ?Sized),
    shape: Shape,
    slot: u8,
    key: u8,
    playback_id: u8,
) -> Result<Option<Macro>> {
    let select = [slot, key, shape.layer.unwrap_or(0)];
    let bytes = link::read_selected(port, select, 0x08, shape.len)?;
    Macro::decode(&bytes, shape, playback_id)
}
