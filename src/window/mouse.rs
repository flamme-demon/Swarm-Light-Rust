//! Page de la souris : le dessin et ses boutons, puis ce qui est choisi.

use gpui::{AnyElement, FontWeight, Role, div, prelude::*, px, rgb};
use peripheriques_linux::kone::{
    self, Button, DPI_MAX, DPI_STEP, Effect, SPEED_MAX, SPEED_MIN, ZONES,
};
use peripheriques_linux::link::Rgb;

use super::assign::Place;
use super::colors::Target;
use super::icons::{Icon, vector};
use super::keyboard::panel_title;
use super::lang::{name, tr};
use super::theme::{SHELL, SHELL_EDGE, theme};
use super::ui::*;
use super::{Bureau, Layer, Page, Pick};

/// L'échelle suit la racine carrée : les petites valeurs restent précises.
fn dpi_fraction(dpi: u32) -> f32 {
    (dpi as f32 / DPI_MAX as f32).sqrt()
}

fn fraction_dpi(fraction: f32) -> u32 {
    let raw = fraction * fraction * DPI_MAX as f32;
    ((raw / DPI_STEP as f32).round() as u32 * DPI_STEP).clamp(DPI_STEP, DPI_MAX)
}

/// Pas des flèches : assez grand pour toujours changer d'au moins un cran.
fn dpi_key_step(dpi: u32) -> f32 {
    (dpi_fraction(dpi + DPI_STEP) - dpi_fraction(dpi)).max(0.01)
}

const EFFECTS: [Effect; 7] = [
    Effect::Fixed,
    Effect::Breathing,
    Effect::Aimo,
    Effect::Off,
    Effect::Wave,
    Effect::Blinking,
    Effect::Heartbeat,
];
const FIRST_EFFECTS: usize = 4;

const fn icon(effect: Effect) -> Icon {
    match effect {
        Effect::Off => Icon::Off,
        Effect::Fixed => Icon::Fixed,
        Effect::Blinking => Icon::Blinking,
        Effect::Breathing => Icon::Breathing,
        Effect::Heartbeat => Icon::Heartbeat,
        Effect::Aimo => Icon::Aimo,
        Effect::Wave => Icon::Wave,
    }
}

/// Boutons à gauche puis à droite du dessin, de haut en bas.
const LEFT: [usize; 6] = [0, 3, 5, 9, 10, 11];
const RIGHT: [usize; 6] = [1, 2, 4, 6, 7, 8];

fn plain_name(index: usize) -> &'static str {
    match index {
        0 => tr("Bouton gauche", "Left button"),
        1 => tr("Bouton droit", "Right button"),
        2 => tr("Appui sur la molette", "Wheel press"),
        3 => tr("Molette à gauche", "Wheel left"),
        4 => tr("Molette à droite", "Wheel right"),
        5 => tr("Molette en haut", "Wheel up"),
        6 => tr("Molette en bas", "Wheel down"),
        7 => tr("Bouton DPI +", "DPI + button"),
        8 => tr("Bouton DPI −", "DPI − button"),
        9 => tr("Pouce avant", "Front thumb"),
        10 => tr("Pouce arrière", "Rear thumb"),
        _ => tr("Pouce bas", "Lower thumb"),
    }
}

pub fn button_name(button: Button) -> String {
    let plain = plain_name(button.index);
    if button.shift {
        format!("{plain} {}", tr("avec Easy-Shift[+]", "with Easy-Shift[+]"))
    } else {
        plain.into()
    }
}

/// Repère du dessin, en unités de la maquette.
const ART: [u16; 4] = [14, 0, 176, 264];
const ART_SCALE: f32 = 400.0 / 264.0;

const BODY: &str =
    "M104 9c-47 0-76 30-78 83l-1 67c1 50 31 89 76 89 49 0 75-38 75-84l-2-75C172 38 151 9 104 9Z";
const PALM: &str = "M42 130c18-3 31 7 59 7s50-9 62-7v29c0 47-23 76-61 76-37 0-63-36-63-78Z";
const SHADE: &str = "M20 250a84 12 0 1 0 168 0a84 12 0 1 0 -168 0Z";

/// Bouton, tracé, puis zone cliquable : x, y, largeur, hauteur.
const PARTS: [(usize, &str, [f32; 4]); 12] = [
    (
        0,
        "M96 19c-35 3-57 28-59 68l-1 31 55-2V80l5-9Z",
        [36.0, 19.0, 52.0, 98.0],
    ),
    (
        1,
        "M113 19c34 3 52 27 54 67l1 32-50-2V80l-5-9Z",
        [121.0, 19.0, 48.0, 98.0],
    ),
    (
        2,
        "M103 42h3a8 8 0 0 1 8 8v22a8 8 0 0 1-8 8h-3a8 8 0 0 1-8-8V50a8 8 0 0 1 8-8Z",
        [96.0, 42.0, 17.0, 38.0],
    ),
    (3, "M90 53v16l-7-8Z", [80.0, 49.0, 13.0, 24.0]),
    (4, "M119 53v16l7-8Z", [116.0, 49.0, 13.0, 24.0]),
    (5, "M97 36h15l-7.5-9Z", [95.0, 23.0, 19.0, 16.0]),
    (6, "M97 85h15l-7.5 8Z", [95.0, 82.0, 19.0, 13.0]),
    (
        7,
        "M100 98h9a4 4 0 0 1 4 4v5a4 4 0 0 1-4 4h-9a4 4 0 0 1-4-4v-5a4 4 0 0 1 4-4Z",
        [95.0, 97.0, 19.0, 15.0],
    ),
    (
        8,
        "M100 115h9a4 4 0 0 1 4 4v5a4 4 0 0 1-4 4h-9a4 4 0 0 1-4-4v-5a4 4 0 0 1 4-4Z",
        [95.0, 114.0, 19.0, 15.0],
    ),
    (9, "M31 96h-9l-4 24h12Z", [15.0, 94.0, 18.0, 27.0]),
    (10, "M30 125H18v25h12Z", [15.0, 123.0, 18.0, 28.0]),
    (11, "M30 155H18l4 25h11Z", [15.0, 153.0, 19.0, 28.0]),
];

/// Traits lumineux : molette, côté gauche, côté droit. Leur place est indicative.
const LIGHTS: [&str; ZONES] = [
    "M100 50h9m-9 6h9m-9 6h9m-9 6h9",
    "M38 129c-7 32 0 64 16 81",
    "M162 130c7 32 0 63-14 80",
];

/// Une couleur de lumière adoucie par la luminosité.
fn dimmed(color: Rgb, percent: u8) -> u32 {
    Rgb::from_u32(SHELL)
        .mix(color, f32::from(percent) / 100.0)
        .to_u32()
}

impl Bureau {
    pub fn mouse_page(&self, profile: &kone::Profile, cx: &Cx) -> AnyElement {
        let t = theme();
        let layer = match self.page {
            Page::Layer(layer) => Some(layer),
            _ => None,
        };
        let panel = match (self.picked_button(), layer) {
            (Some(button), _) => Some(self.button_panel(profile, button, cx)),
            (None, None) => Some(self.settings_panel(profile, cx)),
            (None, Some(_)) => None,
        };
        let labels = |list: [usize; 6]| {
            stack(8.0)
                .flex_grow(1.0)
                .flex_shrink(1.0)
                .flex_basis(px(270.0))
                .max_w(px(370.0))
                .children(list.map(|index| self.button_label(profile, index, layer, cx)))
        };
        let narrow = self.width < 900.0;
        let art = self.mouse_drawing(profile, layer, cx);
        let around = div().flex().justify_center().items_center().gap(px(44.0));
        let scene = if narrow {
            stack(18.0).items_center().child(art).child(
                around
                    .w_full()
                    .gap(px(18.0))
                    .child(labels(LEFT))
                    .child(labels(RIGHT)),
            )
        } else {
            around.child(labels(LEFT)).child(art).child(labels(RIGHT))
        };
        div()
            .flex_1()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .px(px(28.0))
                    .pt(px(10.0))
                    .pb(px(26.0))
                    .children(layer.map(|layer| self.layer_banner(layer, cx)))
                    .child(scene),
            )
            .children(panel.map(|panel| {
                div()
                    .flex_shrink_0()
                    .bg(rgb(t.panel))
                    .text_color(rgb(t.panel_ink))
                    .px(px(28.0))
                    .pt(px(24.0))
                    .pb(px(28.0))
                    .child(div().w_full().max_w(px(1160.0)).mx_auto().child(panel))
            }))
            .into_any_element()
    }

    fn click_button(&mut self, index: usize) {
        let pick = Pick::Button(index);
        self.select((self.pick != Some(pick)).then_some(pick));
    }

    /// Nom du bouton à gauche, ce qu'il fait à droite.
    fn button_label(
        &self,
        profile: &kone::Profile,
        index: usize,
        layer: Option<Layer>,
        cx: &Cx,
    ) -> AnyElement {
        let t = theme();
        let button = Button {
            index,
            shift: layer == Some(Layer::Shift),
        };
        let does = self.action_label(Place::Button(button), profile.action(button));
        let on = self.pick == Some(Pick::Button(index));
        control(
            ("bouton", index),
            Role::RadioButton,
            format!("{} : {does}", button_name(button)).into(),
        )
        .min_h(px(44.0))
        .px(px(14.0))
        .py(px(6.0))
        .rounded(px(12.0))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .cursor_pointer()
        .map(|this| {
            if on {
                this.bg(rgb(t.strong)).text_color(rgb(t.strong_ink))
            } else {
                this.bg(rgb(t.scene_soft))
                    .hover(|style| style.bg(rgb(t.scene_strong)))
            }
        })
        .on_click(cx.listener(move |view, _, _, cx| {
            view.click_button(index);
            cx.notify();
        }))
        .child(
            div()
                .flex_shrink_0()
                .font_weight(FontWeight::SEMIBOLD)
                .child(plain_name(index)),
        )
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_color(rgb(if on { t.strong_ink } else { t.scene_muted }))
                .child(does),
        )
        .into_any_element()
    }

    /// Dessin schématique ; chaque bouton est cliquable.
    fn mouse_drawing(&self, profile: &kone::Profile, layer: Option<Layer>, cx: &Cx) -> AnyElement {
        let draw = |path: &str, stroke: Option<f32>, color: u32| {
            vector(ART, path, stroke, color)
                .absolute()
                .top_0()
                .left_0()
                .size_full()
        };
        let parts = PARTS.into_iter().flat_map(|(index, path, _)| {
            let on = self.pick == Some(Pick::Button(index));
            [
                draw(path, None, if on { 0xffffff } else { 0x42464e }),
                draw(path, Some(1.3), 0x6b707a),
            ]
        });
        let touch = PARTS.into_iter().map(|(index, _, [x, y, w, h])| {
            div()
                .id(("dessin", index))
                .role(Role::Button)
                .aria_label(plain_name(index))
                .absolute()
                .left(px((x - f32::from(ART[0])) * ART_SCALE))
                .top(px(y * ART_SCALE))
                .w(px(w * ART_SCALE))
                .h(px(h * ART_SCALE))
                .cursor_pointer()
                .on_click(cx.listener(move |view, _, _, cx| {
                    view.click_button(index);
                    cx.notify();
                }))
        });
        let settings = &profile.settings;
        let effect = settings.effect().filter(|effect| *effect != Effect::Off);
        let lights = (0..ZONES).filter_map(|zone| {
            let effect = effect.filter(|_| layer.is_none())?;
            let color = if effect.uses_zone_colors() {
                settings.zone_color(zone)
            } else {
                Rgb::from_u32(0x38b6ff)
            };
            Some(draw(
                LIGHTS[zone],
                Some(4.0),
                dimmed(color, settings.percent()),
            ))
        });
        div()
            .flex_shrink_0()
            .relative()
            .w(px(f32::from(ART[2]) * ART_SCALE))
            .h(px(f32::from(ART[3]) * ART_SCALE))
            .child(draw(SHADE, None, theme().shade))
            .child(draw(BODY, None, SHELL))
            .child(draw(BODY, Some(2.0), SHELL_EDGE))
            .child(draw(PALM, None, 0x2b2d33))
            .children(parts)
            .children(lights)
            .children(touch)
            .into_any_element()
    }

    fn button_panel(&self, profile: &kone::Profile, button: Button, cx: &Cx) -> AnyElement {
        div()
            .child(panel_title(
                button_name(button),
                (self.page == Page::Standard)
                    .then(|| tr("Revenir à toute la souris", "Back to the whole mouse")),
                cx,
            ))
            .child(self.action_picker(Place::Button(button), profile.action(button), cx))
            .into_any_element()
    }

    // --- Toute la souris -----------------------------------------------------------

    fn settings_panel(&self, profile: &kone::Profile, cx: &Cx) -> AnyElement {
        div()
            .flex()
            .flex_wrap()
            .gap_x(px(48.0))
            .gap_y(px(24.0))
            .child(self.speed_block(profile, cx))
            .child(self.light_block(profile, cx))
            .child(self.gauge_block(profile, cx))
            .into_any_element()
    }

    fn speed_block(&self, profile: &kone::Profile, cx: &Cx) -> AnyElement {
        let settings = &profile.settings;
        let stage = settings.stage();
        let dpi = settings.dpi(stage);
        let typed = &self.fields[&FieldId::Dpi].text;
        let valid = typed.parse().is_ok_and(|dpi| kone::dpi_to_raw(dpi).is_ok());
        let stages = (0..kone::STAGES)
            .filter(|stage| settings.stage_enabled(*stage))
            .map(|index| {
                chip(
                    ("vitesse-choisie", index),
                    settings.dpi(index).to_string(),
                    Some(index == stage),
                    cx,
                    move |view, _, _| view.set_stage(index),
                )
                .px(px(6.0))
                .flex_1()
                .min_w(px(58.0))
            });
        div()
            .flex_grow(1.0)
            .flex_shrink(1.0)
            .flex_basis(px(300.0))
            .min_w_0()
            .child(
                heading(tr("Vitesse de la souris", "Mouse speed"))
                    .child(
                        row()
                            .my(px(-8.0))
                            .child(
                                field(
                                    self,
                                    FieldId::Dpi,
                                    tr("Vitesse en DPI", "Speed in DPI"),
                                    "",
                                    valid,
                                    cx,
                                )
                                .h(px(38.0))
                                .w(px(86.0))
                                .px(px(10.0))
                                .justify_end(),
                            )
                            .child("DPI"),
                    )
                    .mb(px(12.0)),
            )
            .child(row().gap(px(6.0)).children(stages))
            .child(gauge(
                "dpi",
                tr("Vitesse choisie", "Chosen speed"),
                format!("{dpi} DPI").into(),
                dpi_fraction(dpi),
                dpi_key_step(dpi),
                None,
                cx,
                move |view, fraction, _| view.set_dpi(stage, fraction_dpi(fraction)),
            ))
            .child(note(tr(
                "Les boutons DPI de la souris passent d’une vitesse à l’autre.",
                "The DPI buttons on the mouse switch between speeds.",
            )))
            .into_any_element()
    }

    fn light_block(&self, profile: &kone::Profile, cx: &Cx) -> AnyElement {
        let settings = &profile.settings;
        let current = settings.effect();
        let chips = EFFECTS
            .into_iter()
            .enumerate()
            .filter(|(rank, effect)| {
                self.every_effect || *rank < FIRST_EFFECTS || Some(*effect) == current
            })
            .map(|(rank, effect)| {
                pictured(
                    ("effet-souris", rank),
                    icon(effect),
                    name(effect.label()),
                    Some(effect) == current,
                    cx,
                    move |view, _, _| view.set_mouse_effect(effect),
                )
            });
        let first = settings.zone_color(0);
        let uniform = (0..ZONES)
            .all(|zone| settings.zone_color(zone) == first)
            .then_some(first);
        div()
            .flex_grow(1.0)
            .flex_shrink(1.0)
            .flex_basis(px(390.0))
            .min_w_0()
            .child(heading(tr("Lumière", "Light")).mb(px(12.0)))
            .child(wrap().children(chips).child(self.more_effects(cx)))
            .when(current.is_some_and(Effect::uses_zone_colors), |this| {
                this.child(div().mt(px(16.0)).child(self.tints(
                    "teinte-souris",
                    Target::Mouse,
                    uniform,
                    cx,
                )))
                .child(self.free_color(
                    "autre-couleur-souris",
                    Target::Mouse,
                    cx,
                ))
            })
            .into_any_element()
    }

    fn gauge_block(&self, profile: &kone::Profile, cx: &Cx) -> AnyElement {
        let settings = &profile.settings;
        let percent = settings.percent();
        let speed = settings.speed();
        div()
            .flex_grow(1.0)
            .flex_shrink(1.0)
            .flex_basis(px(260.0))
            .min_w_0()
            .child(measured(
                tr("Luminosité", "Brightness"),
                format!("{percent} %"),
                slider(
                    "luminosite-souris",
                    tr("Luminosité", "Brightness"),
                    i32::from(percent),
                    format!("{percent} %"),
                    BRIGHTNESS,
                    cx,
                    |view, percent, _| {
                        view.tune(
                            tr("luminosité", "brightness"),
                            Some("luminosite-souris"),
                            move |settings| settings.set_percent(percent as u8),
                        );
                    },
                ),
            ))
            .when(settings.effect().is_some_and(Effect::uses_speed), |this| {
                this.child(
                    measured(
                        tr("Vitesse de l’effet", "Effect speed"),
                        speed.to_string(),
                        slider(
                            "vitesse-souris",
                            tr("Vitesse de l’effet", "Effect speed"),
                            i32::from(speed),
                            speed.to_string(),
                            range(i32::from(SPEED_MIN), i32::from(SPEED_MAX), 1),
                            cx,
                            |view, speed, _| {
                                view.tune(
                                    tr("vitesse de l’effet", "effect speed"),
                                    Some("vitesse-souris"),
                                    move |settings| settings.set_speed(speed as u8),
                                );
                            },
                        ),
                    )
                    .mt(px(10.0)),
                )
            })
            .into_any_element()
    }

    // --- Changements -------------------------------------------------------------------

    /// Change un réglage du bloc commun de la souris.
    pub fn tune(
        &mut self,
        name: impl Into<String>,
        gesture: Option<&'static str>,
        change: impl FnOnce(&mut kone::Settings) -> peripheriques_linux::link::Result<()>,
    ) {
        self.edit(name, gesture, |view| {
            view.mouse_mut()
                .map_or(Ok(()), |profile| change(&mut profile.settings))
        });
    }

    fn set_stage(&mut self, stage: usize) {
        self.tune(tr("vitesse de la souris", "mouse speed"), None, |s| {
            s.set_stage(stage)
        });
    }

    pub fn set_dpi(&mut self, stage: usize, dpi: u32) {
        self.tune(
            tr("vitesse de la souris", "mouse speed"),
            Some("dpi"),
            |s| s.set_dpi(stage, dpi),
        );
    }

    fn set_mouse_effect(&mut self, effect: Effect) {
        self.tune(tr("effet", "effect"), None, |settings| {
            settings.set_effect(effect);
            if effect != Effect::Off && settings.percent() == 0 {
                settings.set_percent(80)?;
            }
            Ok(())
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dpi_scale_reaches_both_ends_and_keeps_steps() {
        assert_eq!(fraction_dpi(0.0), DPI_STEP);
        assert_eq!(fraction_dpi(1.0), DPI_MAX);
        for dpi in [50, 400, 800, 1600, 3200, 12_000, 26_000] {
            assert_eq!(fraction_dpi(dpi_fraction(dpi)), dpi);
        }
    }

    #[test]
    fn arrow_keys_always_move_the_sliders() {
        for dpi in (DPI_STEP..=DPI_MAX).step_by(DPI_STEP as usize) {
            let (at, step) = (dpi_fraction(dpi), dpi_key_step(dpi));
            let up = fraction_dpi((at + step).min(1.0));
            let down = fraction_dpi((at - step).max(0.0));
            assert!(up > dpi || dpi == DPI_MAX, "{dpi} monte à {up}");
            assert!(down < dpi || dpi == DPI_STEP, "{dpi} descend à {down}");
        }
        let step = BRIGHTNESS.keys as u32;
        for levels in [u32::from(peripheriques_linux::vulcan::LEVEL_MAX), 255] {
            let level = |percent: u32| (percent * levels + 50) / 100;
            for percent in 0..=100 - step {
                assert!(level(percent) < level(percent + step), "{percent} %");
            }
        }
    }

    #[test]
    fn every_button_has_its_place_on_the_page() {
        let mut shown: Vec<usize> = LEFT.into_iter().chain(RIGHT).collect();
        shown.sort_unstable();
        assert_eq!(shown, (0..12).collect::<Vec<_>>());
        let mut drawn = PARTS.map(|(index, ..)| index);
        drawn.sort_unstable();
        assert_eq!(drawn.to_vec(), (0..12).collect::<Vec<_>>());
        for effect in Effect::ALL {
            assert!(EFFECTS.contains(&effect), "{}", effect.label());
        }
    }
}
