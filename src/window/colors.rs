//! Pastilles de couleur et sélecteur libre.

use gpui::{AnyElement, div, prelude::*, px, rgb};
use peripheriques_linux::kone;
use peripheriques_linux::link::{Result, Rgb};
use peripheriques_linux::vulcan::Effect;
use peripheriques_linux::vulcan::keys;

use super::lang::{key_name, tr};
use super::ui::*;
use super::{Bureau, Popup};

/// Ce que le sélecteur colore.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Keyboard,
    Key(u8),
    /// Une des trois couleurs de « Mon dégradé ».
    Gradient(usize),
    Mouse,
    MouseZone(usize),
    /// Couleur montrée quand la souris passe à cette vitesse.
    Stage(usize),
    /// Un modèle simplement reconnu, en entier ou une seule de ses lumières.
    Other,
    OtherLight(u8),
}

pub const TINTS: [(&str, &str, u32); 10] = [
    ("Blanc", "White", 0xffffff),
    ("Rouge", "Red", 0xff3b30),
    ("Orange", "Orange", 0xff8a00),
    ("Jaune", "Yellow", 0xffd60a),
    ("Vert", "Green", 0x34e36b),
    ("Turquoise", "Turquoise", 0x22d3d8),
    ("Bleu", "Blue", 0x2f7bff),
    ("Violet", "Purple", 0xa04bff),
    ("Rose", "Pink", 0xff4fa3),
    ("Menthe", "Mint", 0x7dffc0),
];

/// Zones lumineuses de la souris, dans l'ordre du bloc de réglages.
pub fn zone_name(zone: usize) -> &'static str {
    match zone {
        0 => tr("Zone 1", "Zone 1"),
        1 => tr("Zone 2", "Zone 2"),
        _ => tr("Zone 3", "Zone 3"),
    }
}

pub fn to_hsv(color: Rgb) -> (f32, f32, f32) {
    let [r, g, b] = [color.0, color.1, color.2].map(|c| f32::from(c) / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let delta = max - min;
    let hue = if delta == 0.0 {
        0.0
    } else if max == r {
        ((g - b) / delta).rem_euclid(6.0)
    } else if max == g {
        (b - r) / delta + 2.0
    } else {
        (r - g) / delta + 4.0
    };
    (hue / 6.0, if max == 0.0 { 0.0 } else { delta / max }, max)
}

pub fn from_hsv((hue, saturation, value): (f32, f32, f32)) -> Rgb {
    let channel = |shift: f32| {
        let k = (shift + hue * 6.0).rem_euclid(6.0);
        let level = value - value * saturation * k.min(4.0 - k).clamp(0.0, 1.0);
        (level * 255.0).round() as u8
    };
    Rgb(channel(5.0), channel(3.0), channel(1.0))
}

impl Bureau {
    pub fn color_of(&self, target: Target) -> Option<Rgb> {
        Some(match target {
            Target::Keyboard => self.keyboard()?.lighting.color(common_led(self)?),
            Target::Key(led) => self.keyboard()?.lighting.color(led),
            Target::Gradient(at) => self.preferences.own_gradient(self.slot()).0[at],
            Target::Mouse => self.mouse()?.settings.zone_color(0),
            Target::MouseZone(zone) => self.mouse()?.settings.zone_color(zone),
            Target::Stage(stage) => self.mouse()?.settings.stage_color(stage),
            Target::Other => self.ambience()?.color,
            Target::OtherLight(mark) => self.ambience()?.color_of(mark),
        })
    }

    pub fn set_color(&mut self, target: Target, color: Rgb, gesture: Option<&'static str>) {
        let name = match target {
            Target::Keyboard | Target::Mouse | Target::Other => tr("couleur", "color").to_string(),
            Target::OtherLight(mark) => {
                format!("{} {}", tr("couleur,", "color,"), self.other_name(mark))
            }
            Target::Key(led) => {
                let key = keys::every().find(|key| key.led == led);
                let key = key.map_or_else(String::new, key_name);
                format!("{} {key}", tr("couleur de", "color of"))
            }
            Target::Gradient(_) => tr("mon dégradé", "my gradient").into(),
            Target::MouseZone(zone) => {
                format!(
                    "{} {}",
                    tr("couleur,", "color,"),
                    zone_name(zone).to_lowercase()
                )
            }
            Target::Stage(stage) => format!(
                "{} {}",
                tr("couleur de la vitesse", "color of speed"),
                stage + 1
            ),
        };
        self.edit(name, gesture, |view| view.paint(target, color));
    }

    fn paint(&mut self, target: Target, color: Rgb) -> Result<()> {
        let slot = self.slot();
        match target {
            Target::Keyboard => {
                if let Some(profile) = self.keyboard_mut() {
                    profile.lighting.fill(color);
                }
            }
            Target::Key(led) => {
                if let Some(profile) = self.keyboard_mut() {
                    profile.lighting.set_color(led, color);
                    let effect = profile.lighting.effect();
                    if !effect.is_some_and(Effect::uses_key_colors) {
                        profile.lighting.set_effect(Effect::Fixed);
                    }
                }
            }
            Target::Gradient(at) => {
                let (mut colors, _) = self.preferences.own_gradient(slot);
                colors[at] = color;
                self.preferences.set_own_gradient(slot, colors, true);
            }
            Target::Mouse => {
                if let Some(profile) = self.mouse_mut() {
                    (0..kone::ZONES)
                        .try_for_each(|zone| profile.settings.set_zone_color(zone, color))?;
                }
            }
            Target::MouseZone(zone) => {
                if let Some(profile) = self.mouse_mut() {
                    profile.settings.set_zone_color(zone, color)?;
                    let effect = profile.settings.effect();
                    if !effect.is_some_and(kone::Effect::uses_zone_colors) {
                        profile.settings.set_effect(kone::Effect::Fixed);
                    }
                }
            }
            Target::Stage(stage) => {
                if let Some(profile) = self.mouse_mut() {
                    profile.settings.set_stage_color(stage, color)?;
                }
            }
            Target::Other => self.amend_ambience(|ambience| ambience.fill(color)),
            Target::OtherLight(mark) => self.amend_ambience(|ambience| {
                ambience.set_color(mark, color);
                if !ambience.effect.uses_key_colors() {
                    ambience.effect = Effect::Fixed;
                }
            }),
        }
        Ok(())
    }

    /// Dix couleurs prêtes, sans le sélecteur libre.
    pub fn tints(
        &self,
        id: &'static str,
        target: Target,
        current: Option<Rgb>,
        cx: &Cx,
    ) -> AnyElement {
        swatches()
            .children(TINTS.into_iter().enumerate().map(|(index, tint)| {
                let color = Rgb::from_u32(tint.2);
                swatch(
                    (id, index),
                    tr(tint.0, tint.1),
                    &[color],
                    current == Some(color),
                    cx,
                    move |view, _, _| view.set_color(target, color, None),
                )
            }))
            .into_any_element()
    }

    /// Lien « Autre couleur » et son sélecteur.
    pub fn free_color(&self, id: &'static str, target: Target, cx: &Cx) -> AnyElement {
        let button = link(
            id,
            tr("Autre couleur", "Another color"),
            cx,
            move |view, _, _| view.open_color(target),
        )
        .px(px(0.0));
        self.color_popover(button, target, cx)
    }

    pub fn open_color(&mut self, target: Target) {
        let popup = Popup::Color(target);
        self.popup = (self.popup != Some(popup)).then_some(popup);
        if let Some(color) = self.color_of(target) {
            self.hsv = to_hsv(color);
        }
    }

    pub fn color_popover(&self, button: impl IntoElement, target: Target, cx: &Cx) -> AnyElement {
        let open = self.popup == Some(Popup::Color(target));
        let content = open
            .then(|| self.color_of(target))
            .flatten()
            .map(|color| self.color_editor(target, color, cx));
        popover(button, open, content, cx).into_any_element()
    }

    /// Teinte, saturation, intensité et code hexadécimal.
    fn color_editor(&self, target: Target, color: Rgb, cx: &Cx) -> AnyElement {
        // Un gris n'a pas de teinte : la dernière choisie reste affichée.
        let (hue, saturation, value) = if from_hsv(self.hsv) == color {
            self.hsv
        } else {
            to_hsv(color)
        };
        let apply = move |view: &mut Self, hsv: (f32, f32, f32), gesture: &'static str| {
            view.hsv = hsv;
            view.set_color(target, from_hsv(hsv), Some(gesture));
        };
        // Entre deux de ces repères, la couleur varie en ligne droite.
        let shades = |steps: u8, make: &dyn Fn(f32) -> Rgb| -> Vec<Rgb> {
            (0..=steps)
                .map(|step| make(f32::from(step) / f32::from(steps)))
                .collect()
        };
        let line = |label: &'static str, gauge: AnyElement| {
            row()
                .child(div().w(px(84.0)).flex_shrink_0().child(label))
                .child(div().flex_1().child(gauge))
        };
        let typed = &self.fields[&FieldId::Color].text;
        stack(2.0)
            .w(px(330.0))
            .child(line(
                tr("Teinte", "Hue"),
                gauge(
                    "teinte",
                    tr("Teinte", "Hue"),
                    format!("{:.0}°", hue * 360.0).into(),
                    hue,
                    1.0 / 72.0,
                    Some(shades(6, &|x| from_hsv((x, 1.0, 1.0)))),
                    cx,
                    move |view, x, _| {
                        let hsv = (x.min(0.999), saturation.max(0.02), value.max(0.02));
                        apply(view, hsv, "teinte");
                    },
                ),
            ))
            .child(line(
                "Saturation",
                gauge(
                    "saturation",
                    "Saturation",
                    format!("{:.0} %", saturation * 100.0).into(),
                    saturation,
                    0.05,
                    Some(shades(1, &|x| from_hsv((hue, x, value.max(0.3))))),
                    cx,
                    move |view, x, _| apply(view, (hue, x, value), "saturation"),
                ),
            ))
            .child(line(
                tr("Intensité", "Intensity"),
                gauge(
                    "intensite",
                    tr("Intensité", "Intensity"),
                    format!("{:.0} %", value * 100.0).into(),
                    value,
                    0.05,
                    Some(shades(1, &|x| from_hsv((hue, saturation, x)))),
                    cx,
                    move |view, x, _| apply(view, (hue, saturation, x), "intensite"),
                ),
            ))
            .child(
                row()
                    .mt(px(8.0))
                    .gap(px(12.0))
                    .child(
                        div()
                            .size(px(44.0))
                            .rounded_full()
                            .bg(rgb(color.to_u32()))
                            .border_1()
                            .border_color(gpui::rgba(0x88888866)),
                    )
                    .child(
                        field(
                            self,
                            FieldId::Color,
                            tr("Code de la couleur", "Color code"),
                            "#rrggbb",
                            Rgb::parse(typed).is_ok(),
                            cx,
                        )
                        .w(px(130.0)),
                    )
                    .child(div().flex_1())
                    .child(button(
                        "couleur-fermer",
                        tr("Fermer", "Close"),
                        cx,
                        |view, _, _| view.popup = None,
                    )),
            )
            .into_any_element()
    }
}

/// Diode dont la couleur représente tout le clavier : la plus répandue.
fn common_led(view: &Bureau) -> Option<u8> {
    let lighting = &view.keyboard()?.lighting;
    let mut counts: Vec<(Rgb, u8, usize)> = Vec::new();
    for key in &keys::KEYS {
        let color = lighting.color(key.led);
        match counts.iter_mut().find(|(seen, ..)| *seen == color) {
            Some((.., count)) => *count += 1,
            None => counts.push((color, key.led, 1)),
        }
    }
    counts
        .into_iter()
        .max_by_key(|(.., count)| *count)
        .map(|(_, led, _)| led)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_survive_the_sliders() {
        let tints = TINTS.map(|(_, _, code)| code);
        for code in tints.into_iter().chain([0, 0x010203, 0x7f7f7f, 0xfe0001]) {
            let color = Rgb::from_u32(code);
            assert_eq!(from_hsv(to_hsv(color)), color, "{color}");
        }
    }
}
