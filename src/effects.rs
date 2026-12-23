//! Effets calculés par l'ordinateur, et aperçu animé du clavier.
//!
//! Le clavier accepte des trames de couleur complètes. L'application d'origine
//! s'en sert pour tous les effets sauf « Fixe » et « Vague ». Les mêmes calculs
//! animent le dessin dans la fenêtre.

use std::time::Duration;

use crate::link::Rgb;
use crate::vulcan::keys::{self, HEIGHT, KEYS, Key, WIDTH};
use crate::vulcan::{Effect, LED_COUNT, Lighting, THEMES};

pub type Frame = [Rgb; LED_COUNT];

/// Frappe récente, pour les effets « à la frappe ».
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    pub led: u8,
    pub age: Duration,
}

fn hue(position: f32) -> Rgb {
    let sector = position.rem_euclid(1.0) * 6.0;
    let rise = (sector.fract() * 255.0) as u8;
    let fall = 255 - rise;
    match sector as u8 {
        0 => Rgb(255, rise, 0),
        1 => Rgb(fall, 255, 0),
        2 => Rgb(0, 255, rise),
        3 => Rgb(0, fall, 255),
        4 => Rgb(rise, 0, 255),
        _ => Rgb(255, 0, fall),
    }
}

/// Dégradé à trois couleurs parcouru en aller-retour.
fn gradient(colors: &[Rgb; 3], position: f32) -> Rgb {
    let t = position.rem_euclid(1.0) * 2.0;
    let t = if t > 1.0 { 2.0 - t } else { t } * 2.0;
    if t < 1.0 {
        colors[0].mix(colors[1], t)
    } else {
        colors[1].mix(colors[2], t - 1.0)
    }
}

fn breath(phase: f32) -> f32 {
    0.5 - 0.5 * (phase * std::f32::consts::TAU).cos()
}

/// Deux battements rapprochés, puis une pause.
fn heartbeat(phase: f32) -> f32 {
    let bump = |center: f32| (1.0 - ((phase.rem_euclid(1.0) - center) / 0.09).powi(2)).max(0.0);
    bump(0.12).max(0.75 * bump(0.34))
}

/// Milieu d'une touche sur le dessin.
pub fn center(key: &Key) -> (f32, f32) {
    (key.x + key.w / 2.0, key.y + key.h / 2.0)
}

fn snake_order() -> Vec<&'static Key> {
    let mut order: Vec<&Key> = keys::every().collect();
    order.sort_by(|a, b| {
        let row = |key: &Key| key.y as i32;
        row(a).cmp(&row(b)).then_with(|| {
            let ordering = a.x.total_cmp(&b.x);
            if row(a) % 2 == 0 {
                ordering
            } else {
                ordering.reverse()
            }
        })
    });
    order
}

/// Temps pendant lequel une frappe reste visible. Nul si l'effet n'en dépend pas.
pub fn lasting(lighting: &Lighting) -> Duration {
    let age = match lighting.effect() {
        Some(Effect::TypingFade) => 1.0,
        Some(Effect::TypingRipple) => RIPPLE,
        _ => return Duration::ZERO,
    };
    Duration::from_secs_f32(age / typing_pace(lighting))
}

const RIPPLE: f32 = 1.5;

/// Vitesse des effets à la frappe.
fn typing_pace(lighting: &Lighting) -> f32 {
    0.4 + 0.2 * f32::from(lighting.speed())
}

/// Couleur de chaque diode à l'instant `time`.
pub fn frame(lighting: &Lighting, time: Duration, hits: &[Hit]) -> Frame {
    painted(lighting, &THEMES[lighting.theme()].1, time, hits)
}

/// Même image, avec un dégradé que le clavier ne connaît pas.
pub fn painted(lighting: &Lighting, theme: &[Rgb; 3], time: Duration, hits: &[Hit]) -> Frame {
    let mut frame = [Rgb::default(); LED_COUNT];
    let brightness = f32::from(lighting.percent()) / 100.0;
    let effect = lighting.effect().unwrap_or(Effect::Fixed);
    let brush = Brush::new(effect, lighting.speed(), theme, time);
    for key in keys::every() {
        let color = match effect {
            Effect::TypingFade | Effect::TypingRipple => {
                typed(effect, typing_pace(lighting), theme, key, hits)
            }
            _ => brush.color(key.led, center(key), lighting.color(key.led)),
        };
        frame[usize::from(key.led)] = color.scale(brightness);
    }
    frame
}

/// Effet à un instant donné, sauf ceux qui suivent les frappes.
pub struct Brush<'a> {
    effect: Effect,
    theme: &'a [Rgb; 3],
    time: f32,
    turns: f32,
    snake: Vec<&'static Key>,
}

impl<'a> Brush<'a> {
    pub fn new(effect: Effect, speed: u8, theme: &'a [Rgb; 3], time: Duration) -> Self {
        Self {
            effect,
            theme,
            time: time.as_secs_f32(),
            turns: time.as_secs_f32() * (0.05 + 0.05 * f32::from(speed)),
            snake: if effect == Effect::Snake {
                snake_order()
            } else {
                Vec::new()
            },
        }
    }

    /// Couleur d'un point du dessin. `own` est la couleur choisie pour lui, et
    /// `led` la diode de sa touche sur le Vulcan Pro.
    pub fn color(&self, led: u8, (x, y): (f32, f32), own: Rgb) -> Rgb {
        let turns = self.turns;
        match self.effect {
            Effect::Breathing => own.scale(breath(turns)),
            Effect::Heartbeat => own.scale(heartbeat(turns)),
            Effect::CycleFixed => hue(turns / 4.0),
            Effect::CycleBreathing => hue(turns.floor() / 7.0).scale(breath(turns)),
            Effect::CycleHeartbeat => hue(turns.floor() / 7.0).scale(heartbeat(turns)),
            Effect::Wave => gradient(self.theme, x / WIDTH - turns),
            Effect::Aimo => {
                let drift = self.time * 0.04;
                let ripple = 0.08 * (y / HEIGHT * 4.0 + drift * 9.0).sin();
                hue(x / WIDTH * 0.6 + ripple - drift)
            }
            Effect::Snake => {
                let place = self.snake.iter().position(|k| k.led == led).unwrap_or(0) as f32;
                let count = self.snake.len() as f32;
                let head = (turns * count / 3.0).rem_euclid(count);
                let behind = (head - place).rem_euclid(count);
                if behind < 14.0 {
                    gradient(self.theme, behind / 28.0).scale(1.0 - behind / 14.0)
                } else {
                    Rgb::default()
                }
            }
            Effect::Fixed | Effect::TypingFade | Effect::TypingRipple => own,
        }
    }
}

/// Couleur laissée sur une touche par les frappes récentes.
fn typed(effect: Effect, pace: f32, theme: &[Rgb; 3], key: &Key, hits: &[Hit]) -> Rgb {
    let (x, y) = center(key);
    hits.iter()
        .filter_map(|hit| {
            let source = KEYS.iter().find(|k| k.led == hit.led)?;
            let (hx, hy) = center(source);
            let age = hit.age.as_secs_f32() * pace;
            let distance = (x - hx).hypot(y - hy);
            let strength = if effect == Effect::TypingFade {
                if source.led == key.led {
                    1.0 - age
                } else {
                    0.0
                }
            } else {
                (1.0 - (distance - age * 8.0).abs()).max(0.0) * (1.0 - age / RIPPLE)
            };
            (strength > 0.0).then(|| (strength, gradient(theme, age / 3.0)))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map_or(Rgb::default(), |(strength, color)| color.scale(strength))
}

/// Découpe une image en six paquets USB. Le contenu suit la même disposition
/// que les couleurs enregistrées : douze rouges, douze verts, douze bleus.
pub fn packets(frame: &Frame) -> [[u8; 64]; 6] {
    let mut data = [0u8; 360];
    for (led, color) in frame.iter().enumerate() {
        let at = 36 * (led / 12) + led % 12;
        data[at] = color.0;
        data[at + 12] = color.1;
        data[at + 24] = color.2;
    }
    std::array::from_fn(|index| {
        let mut packet = [0u8; 64];
        packet[0] = 0xa1;
        packet[1] = index as u8 + 1;
        if index == 0 {
            // Longueur totale de l'image, 384 octets, en petit-boutiste.
            packet[2..4].copy_from_slice(&384u16.to_le_bytes());
        }
        packet[4..].copy_from_slice(&data[60 * index..60 * (index + 1)]);
        packet
    })
}
