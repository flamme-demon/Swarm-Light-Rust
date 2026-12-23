//! Page du clavier : le dessin, puis ce qui est choisi.

use gpui::{AnyElement, Div, FontWeight, Hsla, canvas, div, prelude::*, px, rgb};
use peripheriques_linux::effects::{self, Hit};
use peripheriques_linux::link::Rgb;
use peripheriques_linux::vulcan::keys::{self, HEIGHT, Key, WIDTH};
use peripheriques_linux::vulcan::layout::Cap;
use peripheriques_linux::vulcan::{self, Effect, SPEED_MAX, SPEED_MIN, Spot, THEMES, Zone};
use peripheriques_linux::{DeviceModel, live};

use super::assign::Place;
use super::colors::Target;
use super::glow::{Picture, SIDE, TOP};
use super::icons::Icon;
use super::lang::{self, english, key_name, name, sentence, tr, usage_name};
use super::theme::{CAP, CAP_HOVER, CAP_INK, FOCUS, SHELL, theme};
use super::ui::*;
use super::{Bureau, Layer, Page, Pick};

/// Effets dans l'ordre de l'écran : les cinq premiers suffisent le plus souvent.
/// `None` éteint le clavier.
const EFFECTS: [Option<Effect>; 12] = [
    Some(Effect::Fixed),
    Some(Effect::Wave),
    Some(Effect::Breathing),
    Some(Effect::TypingRipple),
    None,
    Some(Effect::Heartbeat),
    Some(Effect::Snake),
    Some(Effect::Aimo),
    Some(Effect::CycleFixed),
    Some(Effect::CycleBreathing),
    Some(Effect::CycleHeartbeat),
    Some(Effect::TypingFade),
];
const FIRST_EFFECTS: usize = 5;

pub const fn icon(effect: Option<Effect>) -> Icon {
    match effect {
        None => Icon::Off,
        Some(Effect::Fixed) => Icon::Fixed,
        Some(Effect::Wave) => Icon::Wave,
        Some(Effect::Snake) => Icon::Snake,
        Some(Effect::Heartbeat) => Icon::Heartbeat,
        Some(Effect::Breathing) => Icon::Breathing,
        Some(Effect::Aimo) => Icon::Aimo,
        Some(Effect::CycleFixed) => Icon::Cycle,
        Some(Effect::CycleBreathing) => Icon::CycleBreathing,
        Some(Effect::CycleHeartbeat) => Icon::CycleHeartbeat,
        Some(Effect::TypingFade) => Icon::TypingFade,
        Some(Effect::TypingRipple) => Icon::TypingRipple,
    }
}

/// Effet montré à l'écran : une luminosité nulle vaut « Éteint ».
fn shown_effect(profile: &vulcan::Profile) -> Option<Effect> {
    profile
        .lighting
        .effect()
        .filter(|_| profile.lighting.level() > 0)
}

/// Touche réglable derrière ce qui est choisi, selon la page.
pub fn spot(pick: Pick, page: Page) -> Option<Spot> {
    let id = match (pick, page) {
        (Pick::Knob(turn), Page::Standard) => {
            return Some(Spot {
                zone: Zone::MacroKeys,
                index: 6 + turn,
            });
        }
        (Pick::Key(id), _) => id,
        _ => return None,
    };
    Spot::all().find(|spot| {
        let fits = match page {
            Page::Standard => {
                spot.zone != Zone::EasyShift && (spot.zone != Zone::Function || spot.index < 15)
            }
            Page::Layer(Layer::Fn) => spot.zone == Zone::Function && spot.index >= 15,
            Page::Layer(Layer::Shift) => spot.zone == Zone::EasyShift,
            _ => false,
        };
        fits && spot.key().is_some_and(|key| key.id == id)
    })
}

/// Sens et mode des quatre réglages de la molette.
fn turn_name(turn: usize) -> &'static str {
    match turn {
        0 => tr("+ en mode lumière", "+ in light mode"),
        1 => tr("− en mode lumière", "− in light mode"),
        2 => tr("+ en mode volume", "+ in volume mode"),
        _ => tr("− en mode volume", "− in volume mode"),
    }
}

/// Nom d'une touche réglable, avec la touche qui l'accompagne.
pub fn spot_name(spot: Spot) -> String {
    match (spot.key(), spot.zone) {
        (None, _) => format!(
            "{} {}",
            tr("Molette", "Knob"),
            turn_name(spot.index.saturating_sub(6))
        ),
        (Some(key), Zone::Function) if spot.index >= 15 => format!("Fn + {}", key_name(key)),
        (Some(key), Zone::EasyShift) => format!("Easy-Shift[+] + {}", key_name(key)),
        (Some(key), _) => format!("{} {}", tr("Touche", "Key"), key_name(key)),
    }
}

/// Vide entre deux touches, en part de touche.
pub const GAP: f32 = 0.09;

pub struct Face {
    pub selected: bool,
    pub dim: bool,
}

/// Couleur d'une diode vue sur la coque : éteinte, elle se confond avec elle.
pub fn glow(color: Rgb, force: f32) -> u32 {
    let level = f32::from(color.0.max(color.1).max(color.2)) / 255.0;
    if level == 0.0 {
        return SHELL;
    }
    let one = |part: u8| (f32::from(part) / level).round().min(255.0) as u8;
    let pure = Rgb(one(color.0), one(color.1), one(color.2));
    Rgb::from_u32(SHELL).mix(pure, level * force).to_u32()
}

impl Bureau {
    pub fn keyboard_page(&self, profile: &vulcan::Profile, cx: &Cx) -> AnyElement {
        let t = theme();
        let layer = match self.page {
            Page::Layer(layer) => Some(layer),
            _ => None,
        };
        let panel = match (layer, self.pick) {
            (Some(Layer::Game), None) => None,
            (Some(_), None) => Some(self.layer_list(profile, cx)),
            (Some(Layer::Game), Some(Pick::Key(id))) => {
                keys::by_id(id).map(|key| self.game_panel(profile, key, cx))
            }
            (_, None) => Some(self.lighting_panel(profile, cx)),
            (_, Some(pick)) => Some(self.key_panel(profile, pick, cx)),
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
                    .pt(px(18.0))
                    .pb(px(36.0))
                    .children(layer.map(|layer| self.layer_banner(layer, cx)))
                    .child(self.drawing(profile, layer, cx)),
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

    /// Ce que fait chaque touche de la couche, sans avoir à les ouvrir une à une.
    fn layer_list(&self, profile: &vulcan::Profile, cx: &Cx) -> AnyElement {
        let t = theme();
        let columns = ((self.width - 56.0).min(1160.0) / 370.0).floor().max(1.0);
        let wide = ((self.width - 56.0).min(1160.0) - 8.0 * (columns - 1.0)) / columns;
        let spots = keys::KEYS
            .iter()
            .filter_map(|key| Some((key, spot(Pick::Key(key.id), self.page)?)));
        wrap()
            .children(spots.map(|(key, spot)| {
                let does = self.action_label(Place::Key(spot), profile.action(spot));
                let label = format!("{} : {does}", spot_name(spot));
                framed(
                    ("couche", usize::from(key.id)),
                    label,
                    false,
                    cx,
                    move |view, _, _| view.select(Some(Pick::Key(key.id))),
                )
                .w(px(wide - 0.5))
                .gap(px(12.0))
                .child(
                    div()
                        .flex_shrink_0()
                        .min_w(px(48.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(key_name(key)),
                )
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_color(rgb(t.panel_muted))
                        .child(does),
                )
            }))
            .into_any_element()
    }

    /// Rappelle ce que sert à choisir le dessin.
    pub fn layer_banner(&self, layer: Layer, cx: &Cx) -> AnyElement {
        let keyboard = self.model == DeviceModel::VulcanPro;
        let text = match (layer, keyboard) {
            (Layer::Game, _) => tr(
                "Cliquez sur une touche pour la couper en mode jeu. En blanc : coupées ou remplacées.",
                "Click a key to turn it off in game mode. In white: turned off or replaced.",
            ),
            (Layer::Fn, _) => tr(
                "Choisissez une touche à utiliser avec Fn.",
                "Choose a key to use with Fn.",
            ),
            (Layer::Shift, true) => tr(
                "Choisissez une touche à utiliser avec Easy-Shift[+].",
                "Choose a key to use with Easy-Shift[+].",
            ),
            (Layer::Shift, false) => tr(
                "Choisissez un bouton à utiliser avec Easy-Shift[+].",
                "Choose a button to use with Easy-Shift[+].",
            ),
        };
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_center()
            .gap(px(14.0))
            .mb(px(18.0))
            .child(text)
            .child(strong(
                true,
                "termine",
                tr("Terminé", "Done"),
                cx,
                |view, _, _| view.go(Page::Advanced),
            ))
            .into_any_element()
    }

    // --- Dessin ---------------------------------------------------------------

    fn face(&self, profile: &vulcan::Profile, key: &Key, layer: Option<Layer>) -> Face {
        let allowed = match layer {
            None => true,
            Some(Layer::Game) => key.remappable,
            Some(_) => spot(Pick::Key(key.id), self.page).is_some(),
        };
        let changed = layer == Some(Layer::Game) && profile.game_usage(key) != key.usage;
        Face {
            selected: changed
                || (layer != Some(Layer::Game) && self.pick == Some(Pick::Key(key.id))),
            dim: !allowed,
        }
    }

    /// Lumières à peindre sous les touches en ce moment.
    pub fn picture(&self) -> Option<Picture> {
        if self.other.is_some() {
            return self.other_picture();
        }
        let profile = self.keyboard()?;
        let layer = match self.page {
            Page::Layer(layer) => Some(layer),
            _ => None,
        };
        let force = f32::from(profile.lighting.percent()) / 100.0;
        let mut lights = Vec::new();
        if layer.is_none() && force > 0.0 {
            let mut full = profile.lighting.clone();
            let _ = full.set_percent(100);
            let scene = live::Scene::new(&self.preferences, self.slot(), full);
            let hits: Vec<Hit> = self
                .hits
                .iter()
                .map(|(led, at)| Hit {
                    led: *led,
                    age: at.elapsed(),
                })
                .collect();
            let time = self.clock.elapsed();
            let frame = effects::painted(&scene.lighting, &scene.theme, time, &hits);
            lights.extend(lang::layout().caps().into_iter().map(|cap| {
                let color = glow(frame[usize::from(cap.key.led)], force);
                ([cap.x, cap.y, cap.w - GAP, cap.h - GAP], color)
            }));
        }
        Some(Picture {
            halo: self.halo(profile, layer),
            lights,
            wide: WIDTH,
        })
    }

    /// Les touches seules : la coque et les lumières sont peintes dessous.
    fn drawing(&self, profile: &vulcan::Profile, layer: Option<Layer>, cx: &Cx) -> AnyElement {
        let plate = (self.width - 56.0).min(1160.0);
        let (side, top) = (plate * SIDE, plate * TOP);
        let unit = (plate - 2.0 * side) / WIDTH;
        let place = self.place.clone();
        div()
            .relative()
            .flex_shrink_0()
            .mx_auto()
            .w(px(plate))
            .px(px(side))
            .py(px(top))
            .child(
                canvas(
                    move |bounds, _, _| place.set(Some(bounds)),
                    |_, (), _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
            .child(
                div()
                    .relative()
                    .w(px(WIDTH * unit))
                    .h(px(HEIGHT * unit))
                    .children(lang::layout().caps().into_iter().map(|cap| {
                        let face = self.face(profile, cap.key, layer);
                        draw_cap(cap, face, unit, layer, cx)
                    }))
                    .child(self.knob(unit, layer, cx)),
            )
            .into_any_element()
    }

    /// Lueur autour du clavier, de la couleur dominante.
    fn halo(&self, profile: &vulcan::Profile, layer: Option<Layer>) -> Hsla {
        let color = match shown_effect(profile).filter(|_| layer.is_none()) {
            None => return gpui::transparent_black(),
            Some(effect) if effect.uses_key_colors() => {
                self.color_of(Target::Keyboard).unwrap_or_default()
            }
            Some(effect) if effect.uses_theme() => self.gradient(profile)[0],
            Some(_) => Rgb::from_u32(0x7a5cff),
        };
        let mut halo: Hsla = rgb(color.to_u32()).into();
        halo.a = 0.24 * f32::from(profile.lighting.percent()) / 100.0;
        halo
    }

    fn knob(&self, unit: f32, layer: Option<Layer>, cx: &Cx) -> AnyElement {
        let on = matches!(self.pick, Some(Pick::Knob(_)));
        let side = unit * 0.91;
        control("molette", gpui::Role::Button, tr("Molette", "Knob").into())
            .absolute()
            .left(px(21.5 * unit))
            .top(px(0.0))
            .size(px(side))
            .rounded_full()
            .p(px(unit * 0.03))
            .bg(rgb(CAP))
            .border_2()
            .border_color(rgb(0x50545c))
            .when(on, |this| this.bg(rgb(0xffffff)).text_color(rgb(CAP)))
            .when(!on, |this| this.text_color(rgb(CAP_INK)))
            .when(layer.is_some(), |this| this.opacity(0.25))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(unit * 0.243))
            .when(layer.is_none(), |this| {
                this.cursor_pointer()
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.select((!on).then_some(Pick::Knob(2)));
                        cx.notify();
                    }))
            })
            .child("Vol")
            .into_any_element()
    }

    // --- Tout le clavier ---------------------------------------------------------

    /// Dégradé montré : le personnel s'il est choisi, sinon celui du clavier.
    fn gradient(&self, profile: &vulcan::Profile) -> [Rgb; 3] {
        self.preferences
            .active_gradient(self.slot())
            .unwrap_or(THEMES[profile.lighting.theme()].1)
    }

    fn lighting_panel(&self, profile: &vulcan::Profile, cx: &Cx) -> AnyElement {
        let current = shown_effect(profile);
        let chips = EFFECTS
            .into_iter()
            .enumerate()
            .filter(|(rank, effect)| {
                *effect == current
                    || self.can_show(*effect) && (self.every_effect || *rank < FIRST_EFFECTS)
            })
            .map(|(rank, effect)| {
                let label = effect.map_or("Éteint", Effect::label);
                pictured(
                    ("effet", rank),
                    icon(effect),
                    name(label),
                    effect == current,
                    cx,
                    move |view, _, _| view.set_effect(effect),
                )
            });
        let effects = div()
            .flex_grow(1.0)
            .flex_shrink(1.0)
            .flex_basis(px(400.0))
            .min_w_0()
            .child(heading(tr("Effet", "Effect")).mb(px(12.0)))
            .child(
                wrap()
                    .children(chips)
                    .when(self.access.lights, |this| this.child(self.more_effects(cx)))
                    .when(!self.unlocked(), |this| {
                        let label = tr("Débloquer les autres effets", "Unlock the other effects");
                        this.child(link("debloquer", label, cx, |view, _, _| {
                            view.unlocking = !view.unlocking;
                            view.scroll.scroll_to_bottom();
                        }))
                    }),
            )
            .children(self.effect_note(profile, cx));
        let lighting = &profile.lighting;
        let gauges = div()
            .flex_grow(1.0)
            .flex_shrink(1.0)
            .flex_basis(px(260.0))
            .min_w_0()
            .child(measured(
                tr("Luminosité", "Brightness"),
                format!("{} %", lighting.percent()),
                slider(
                    "luminosite",
                    tr("Luminosité", "Brightness"),
                    i32::from(lighting.percent()),
                    format!("{} %", lighting.percent()),
                    BRIGHTNESS,
                    cx,
                    |view, percent, _| view.set_brightness(percent as u8),
                ),
            ))
            .when(current.is_some_and(Effect::uses_speed), |this| {
                let speed = lighting.speed();
                this.child(
                    measured(
                        tr("Vitesse", "Speed"),
                        speed.to_string(),
                        slider(
                            "vitesse",
                            tr("Vitesse", "Speed"),
                            i32::from(speed),
                            speed.to_string(),
                            range(i32::from(SPEED_MIN), i32::from(SPEED_MAX), 1),
                            cx,
                            |view, speed, _| view.set_effect_speed(speed as u8),
                        ),
                    )
                    .mt(px(10.0)),
                )
            });
        div()
            .flex()
            .flex_wrap()
            .gap_x(px(48.0))
            .gap_y(px(24.0))
            .child(effects)
            .children(current.map(|effect| self.effect_colors(profile, effect, cx)))
            .child(gauges)
            .into_any_element()
    }

    /// Faux si l'autorisation manque : un effet qui resterait sans suite n'est
    /// pas proposé.
    fn can_show(&self, effect: Option<Effect>) -> bool {
        effect.is_none_or(|effect| {
            (!effect.needs_computer() || self.access.lights)
                && (!effect.follows_typing() || self.access.typing)
        })
    }

    pub fn more_effects(&self, cx: &Cx) -> AnyElement {
        let label = if self.every_effect {
            tr("Moins", "Fewer")
        } else {
            tr("Plus d’effets", "More effects")
        };
        link("plus-effets", label, cx, |view, _, _| {
            view.every_effect = !view.every_effect;
        })
        .into_any_element()
    }

    fn effect_colors(&self, profile: &vulcan::Profile, effect: Effect, cx: &Cx) -> AnyElement {
        let base = div().flex_shrink_0().w(px(268.0));
        if effect.uses_theme() {
            return base
                .child(heading(tr("Dégradé", "Gradient")).mb(px(12.0)))
                .child(self.gradients(profile, cx))
                .into_any_element();
        }
        let base = base.child(heading(tr("Couleur", "Color")).mb(px(12.0)));
        if !effect.uses_key_colors() {
            return base
                .child(note(tr(
                    "Cet effet choisit ses couleurs tout seul.",
                    "This effect picks its own colors.",
                )))
                .into_any_element();
        }
        // Une seule touche recolorée, et aucune pastille ne résume le clavier.
        let shared = self.color_of(Target::Keyboard);
        let uniform = shared.filter(|color| {
            keys::KEYS
                .iter()
                .all(|key| profile.lighting.color(key.led) == *color)
        });
        base.child(self.tints("teinte-clavier", Target::Keyboard, uniform, cx))
            .child(self.free_color("autre-couleur", Target::Keyboard, cx))
            .child(note(tr(
                "Pour une seule touche, cliquez dessus.",
                "For a single key, click it.",
            )))
            .into_any_element()
    }

    fn gradients(&self, profile: &vulcan::Profile, cx: &Cx) -> AnyElement {
        let (own, mine) = self.preferences.own_gradient(self.slot());
        let theme = profile.lighting.theme();
        let list = THEMES.iter().enumerate().map(|(index, (label, colors))| {
            swatch(
                ("degrade", index),
                name(label),
                colors,
                !mine && theme == index,
                cx,
                move |view, _, _| view.set_gradient(index),
            )
        });
        let owned = own.into_iter().enumerate().map(|(index, color)| {
            let label = match index {
                0 => tr("Première couleur", "First color"),
                1 => tr("Deuxième couleur", "Second color"),
                _ => tr("Troisième couleur", "Third color"),
            };
            let target = Target::Gradient(index);
            let button = swatch(
                ("ma-couleur", index),
                label,
                &[color],
                false,
                cx,
                move |view, _, _| view.open_color(target),
            );
            self.color_popover(button, target, cx)
        });
        let label = tr("Mon dégradé", "My gradient");
        div()
            .child(swatches().children(list))
            .when(mine || self.access.lights, |this| {
                this.child(
                    row().mt(px(14.0)).child(
                        framed("mon-degrade", label, mine, cx, |view, _, _| {
                            view.use_own_gradient();
                        })
                        .gap(px(12.0))
                        .child(div().w(px(52.0)).h(px(20.0)).child(painted(&own, 10.0)))
                        .child(label),
                    ),
                )
            })
            .when(mine, |this| {
                this.child(row().mt(px(14.0)).gap(px(12.0)).children(owned))
                    .child(
                        note(tr(
                            "Cliquez sur une couleur pour la changer.",
                            "Click a color to change it.",
                        ))
                        .mt(px(10.0)),
                    )
            })
            .into_any_element()
    }

    /// Ce que l'effet demande à l'ordinateur, et ce qui manque pour qu'il marche.
    fn effect_note(&self, profile: &vulcan::Profile, cx: &Cx) -> Option<AnyElement> {
        let slot = self.slot();
        let lighting = &profile.lighting;
        let spaced = |block: gpui::Div| block.mt(px(16.0)).into_any_element();
        if !live::needed(&self.preferences, slot, lighting) {
            let title = tr(
                "Débloquer les effets animés et les sons",
                "Unlock animated effects and sounds",
            );
            return (self.unlocking && !self.unlocked())
                .then(|| spaced(self.unlock_keyboard(title, cx)));
        }
        let typing = lighting.effect().is_some_and(Effect::follows_typing);
        let base = stack(8.0).mt(px(12.0));
        // Le dessin s'anime même quand le clavier ne reçoit rien : il faut que
        // ça se voie, sinon l'effet semble en panne.
        let title = tr(
            "Votre clavier ne montre pas encore cet effet",
            "Your keyboard is not showing this effect yet",
        );
        let note = if !self.access.lights || typing && !self.access.typing {
            return Some(spaced(self.unlock_keyboard(title, cx)));
        } else if !self.preferences.animation {
            let why = tr(
                "L’ordinateur doit l’animer, et cette animation est coupée.",
                "The computer has to animate it, and that animation is off.",
            );
            let label = tr("Animer", "Animate");
            let enable = strong(true, "activer-effet", label, cx, |view, _, _| {
                view.edit(tr("animation", "animation"), None, |view| {
                    view.preferences.animation = true;
                    Ok(())
                });
            });
            return Some(spaced(callout(title, why).child(row().child(enable))));
        } else if typing && !self.preferences.frappes {
            return Some(spaced(self.follow_block(title, cx)));
        } else if let live::State::Failed(error) = self.lights.state() {
            base.child(note(sentence(&error)))
        } else {
            base.child(note(if self.preferences.arriere_plan {
                tr(
                    "Animé par l’application, même fenêtre fermée.",
                    "Animated by the application, even with the window closed.",
                )
            } else {
                tr(
                    "Animé par l’application tant que cette fenêtre est ouverte.",
                    "Animated by the application while this window is open.",
                )
            }))
        };
        Some(note.into_any_element())
    }

    // --- Une touche -----------------------------------------------------------------

    fn key_panel(&self, profile: &vulcan::Profile, pick: Pick, cx: &Cx) -> AnyElement {
        let spot = spot(pick, self.page);
        let key = match pick {
            Pick::Key(id) => keys::every().find(|key| key.id == id),
            _ => None,
        };
        let title = match (spot, key) {
            (_, None) => tr("Molette", "Knob").to_string(),
            (Some(spot), _) => spot_name(spot),
            (None, Some(key)) => format!("{} {}", tr("Touche", "Key"), key_name(key)),
        };
        let does = || heading(tr("Ce qu’elle fait", "What it does"));
        let turns = |turn: usize| {
            wrap().mb(px(14.0)).children((0..4).map(|item| {
                chip(
                    ("sens", item),
                    turn_name(item),
                    Some(item == turn),
                    cx,
                    move |view, _, _| view.select(Some(Pick::Knob(item))),
                )
            }))
        };
        let actions = div()
            .flex_grow(1.0)
            .flex_shrink(1.0)
            .flex_basis(px(320.0))
            .min_w_0()
            .child(
                match spot
                    .zip(key)
                    .and_then(|(spot, key)| self.replace_note(does(), profile, spot, key, cx))
                {
                    Some(why) => why.mt(px(-9.0)).mb(px(3.0)),
                    None => does().mb(px(12.0)),
                },
            )
            .when_some(
                match pick {
                    Pick::Knob(turn) => Some(turn),
                    _ => None,
                },
                |this, turn| this.child(turns(turn)),
            )
            .child(match spot {
                Some(spot) => self.action_picker(Place::Key(spot), profile.action(spot), cx),
                None => note(tr(
                    "Le clavier ne permet pas de changer cette touche. Celles du haut, le bloc Inser à Page bas, Verr. maj. et la molette sont libres.",
                    "The keyboard does not allow changing this key. The top row, the Insert to Page Down block, Caps Lock and the knob are free.",
                ))
                .into_any_element(),
            });
        let color = key
            .filter(|_| self.page == Page::Standard)
            .map(|key| self.key_color(profile, key, cx));
        div()
            .child(panel_title(
                title,
                // Dans une autre couche, « Terminé » suffit.
                (self.page == Page::Standard)
                    .then(|| tr("Revenir à tout le clavier", "Back to the whole keyboard")),
                cx,
            ))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_x(px(64.0))
                    .gap_y(px(24.0))
                    .children(color)
                    .child(actions),
            )
            .into_any_element()
    }

    /// Dit que le choix remplace la touche, et propose Fn pour la garder.
    fn replace_note(
        &self,
        title: Div,
        profile: &vulcan::Profile,
        place: Spot,
        key: &'static Key,
        cx: &Cx,
    ) -> Option<Div> {
        if self.page != Page::Standard {
            return None;
        }
        let name = key_name(key);
        let replaced = profile.action(place) != Place::Key(place).default();
        let text = match (replaced, english()) {
            (false, false) => format!("Un autre choix remplace {name} dans ce profil."),
            (false, true) => format!("Another choice replaces {name} in this profile."),
            (true, false) => format!("Remplace {name} dans ce profil."),
            (true, true) => format!("Replaces {name} in this profile."),
        };
        let pick = Pick::Key(key.id);
        let with_fn = spot(pick, Page::Layer(Layer::Fn)).map(|other| {
            let label = if english() {
                format!("Keep {name} and set {} instead", spot_name(other))
            } else {
                format!("Garder {name} et régler plutôt {}", spot_name(other))
            };
            link("avec-fn", label, cx, move |view, _, _| {
                view.go(Page::Layer(Layer::Fn));
                view.select(Some(pick));
            })
        });
        Some(
            wrap()
                .items_center()
                .gap_x(px(12.0))
                .gap_y(px(0.0))
                // Même hauteur avec ou sans le lien.
                .min_h(px(44.0))
                .child(title)
                .child(note(text))
                .children(with_fn),
        )
    }

    fn key_color(&self, profile: &vulcan::Profile, key: &'static Key, cx: &Cx) -> AnyElement {
        let target = Target::Key(key.led);
        let color = profile.lighting.color(key.led);
        let shared = self.color_of(Target::Keyboard);
        let alike = shared == Some(color);
        let fixed = !profile
            .lighting
            .effect()
            .is_some_and(Effect::uses_key_colors);
        div()
            .flex_shrink_0()
            .w(px(300.0))
            .child(heading(tr("Couleur", "Color")).mb(px(12.0)))
            .child(self.tints(
                "teinte-touche",
                target,
                (!alike && !fixed).then_some(color),
                cx,
            ))
            .child(
                wrap()
                    .mt(px(14.0))
                    .gap(px(14.0))
                    .child(chip(
                        "comme-les-autres",
                        tr("Comme les autres", "Like the others"),
                        Some(alike || fixed),
                        cx,
                        move |view, _, _| {
                            if let Some(shared) = shared.filter(|_| !fixed) {
                                view.set_color(target, shared, None);
                            }
                        },
                    ))
                    .child(self.free_color("autre-couleur-touche", target, cx)),
            )
            .when(fixed, |this| {
                this.child(
                    note(tr(
                        "Choisir une couleur met le clavier en effet Fixe.",
                        "Choosing a color switches the keyboard to the Static effect.",
                    ))
                    .mt(px(12.0)),
                )
            })
            .into_any_element()
    }

    // --- Mode jeu -----------------------------------------------------------------------

    fn game_panel(&self, profile: &vulcan::Profile, key: &'static Key, cx: &Cx) -> AnyElement {
        let usage = profile.game_usage(key);
        let choice = |id: &'static str, label: &'static str, on: bool, usage: u8| {
            chip(id, label, Some(on), cx, move |view, _, _| {
                view.set_game_key(key, usage);
            })
        };
        div()
            .child(panel_title(
                format!(
                    "{} {} {}",
                    tr("Touche", "Key"),
                    key_name(key),
                    tr("en mode jeu", "in game mode")
                ),
                None,
                cx,
            ))
            .child(
                wrap()
                    .child(choice(
                        "jeu-normale",
                        tr("Normale", "Normal"),
                        usage == key.usage,
                        key.usage,
                    ))
                    .child(choice("jeu-coupee", tr("Coupée", "Off"), usage == 0, 0))
                    .when(usage != 0 && usage != key.usage, |this| {
                        this.child(note(format!(
                            "{} {}",
                            tr("Remplacée par", "Replaced by"),
                            usage_name(usage)
                        )))
                    }),
            )
            .child(
                heading(tr("Ou une autre touche", "Or another key"))
                    .mt(px(18.0))
                    .mb(px(10.0)),
            )
            .child(self.key_grid("touche-jeu", usage, cx, move |view, usage| {
                view.set_game_key(key, usage);
            }))
            .into_any_element()
    }

    pub fn set_game_key(&mut self, key: &'static Key, usage: u8) {
        let label = format!("{} {}", key_name(key), tr("en mode jeu", "in game mode"));
        self.edit(label, None, |view| {
            view.keyboard_mut()
                .map_or(Ok(()), |profile| profile.set_game_usage(key, usage))
        });
    }

    // --- Changements ------------------------------------------------------------------------

    fn set_effect(&mut self, effect: Option<Effect>) {
        self.edit(tr("effet", "effect"), None, |view| {
            let Some(profile) = view.keyboard_mut() else {
                return Ok(());
            };
            let lighting = &mut profile.lighting;
            match effect {
                None => lighting.set_percent(0),
                Some(effect) => {
                    lighting.set_effect(effect);
                    if lighting.level() == 0 {
                        lighting.set_percent(80)?;
                    }
                    // Choisir cet effet, c'est accepter le suivi dont il vit.
                    view.preferences.frappes |= effect.follows_typing();
                    Ok(())
                }
            }
        });
    }

    fn set_brightness(&mut self, percent: u8) {
        self.edit(tr("luminosité", "brightness"), Some("luminosite"), |view| {
            view.keyboard_mut()
                .map_or(Ok(()), |profile| profile.lighting.set_percent(percent))
        });
    }

    fn set_effect_speed(&mut self, speed: u8) {
        self.edit(
            tr("vitesse de l’effet", "effect speed"),
            Some("vitesse"),
            |view| {
                view.keyboard_mut()
                    .map_or(Ok(()), |profile| profile.lighting.set_speed(speed))
            },
        );
    }

    fn set_gradient(&mut self, theme: usize) {
        let slot = self.slot();
        self.edit(tr("dégradé", "gradient"), None, |view| {
            let (own, _) = view.preferences.own_gradient(slot);
            view.preferences.set_own_gradient(slot, own, false);
            view.keyboard_mut()
                .map_or(Ok(()), |profile| profile.lighting.set_theme(theme))
        });
    }

    fn use_own_gradient(&mut self) {
        let slot = self.slot();
        self.edit(tr("dégradé", "gradient"), None, |view| {
            let (own, _) = view.preferences.own_gradient(slot);
            view.preferences.set_own_gradient(slot, own, true);
            Ok(())
        });
    }

    fn click_key(&mut self, key: &'static Key, layer: Option<Layer>) {
        if self.other.is_some() {
            return self.click_light(key.led);
        }
        let pick = Pick::Key(key.id);
        match layer {
            Some(Layer::Game) => {
                if !key.remappable {
                    return;
                }
                let usage = self.keyboard().map(|profile| profile.game_usage(key));
                let next = if usage == Some(key.usage) {
                    0
                } else {
                    key.usage
                };
                self.set_game_key(key, next);
                self.select(Some(pick));
            }
            Some(_) if spot(pick, self.page).is_none() => {}
            _ => {
                self.hits.push((key.led, std::time::Instant::now()));
                let same = self.pick == Some(pick);
                self.select((!same).then_some(pick));
            }
        }
    }
}

/// Titre de ce qui est choisi, et retour à l'ensemble.
pub fn panel_title(title: String, back: Option<&'static str>, cx: &Cx) -> AnyElement {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .mb(px(16.0))
        .child(
            div()
                .text_size(px(24.0))
                .font_weight(FontWeight::BOLD)
                .child(title),
        )
        .children(back.map(|back| button("revenir", back, cx, |view, _, _| view.select(None))))
        .into_any_element()
}

/// La couleur de la diode déborde tout autour de la touche, surtout en bas.
pub fn draw_cap(cap: Cap, face: Face, unit: f32, layer: Option<Layer>, cx: &Cx) -> AnyElement {
    let key = cap.key;
    let (bg, ink) = if face.selected {
        (0xffffff, 0x17181b)
    } else {
        (CAP, CAP_INK)
    };
    let edge = unit * 0.0293;
    div()
        .id(("touche", usize::from(key.id)))
        .role(gpui::Role::Button)
        .aria_label(format!("{} {}", tr("Touche", "Key"), key_name(key)))
        .tab_index(0)
        .absolute()
        .left(px(cap.x * unit))
        .top(px(cap.y * unit))
        .w(px((cap.w - GAP) * unit))
        .h(px((cap.h - GAP) * unit))
        .rounded(px(unit * 0.124))
        .pt(px(edge))
        .px(px(edge))
        .pb(px(unit * 0.0675))
        .focus_visible(|style| style.border_2().border_color(rgb(FOCUS)))
        .when(!face.dim, |this| this.cursor_pointer())
        .on_click(cx.listener(move |view, _, _, cx| {
            view.click_key(key, layer);
            cx.notify();
        }))
        .child(
            div()
                .size_full()
                .rounded(px(unit * 0.0945))
                .bg(rgb(bg))
                .text_color(rgb(ink))
                .when(!face.selected && !face.dim, |this| {
                    this.hover(|style| style.bg(rgb(CAP_HOVER)))
                })
                .when(face.dim, |this| this.opacity(0.25))
                .flex()
                .items_center()
                .justify_center()
                .overflow_hidden()
                .whitespace_nowrap()
                .font_weight(FontWeight::MEDIUM)
                .text_size(px(unit * 0.25))
                .line_height(px(unit * 0.34))
                .child(cap.label),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_setting_of_the_keyboard_can_be_reached() {
        let pages = [
            Page::Standard,
            Page::Layer(Layer::Fn),
            Page::Layer(Layer::Shift),
        ];
        let picks: Vec<Pick> = keys::KEYS
            .iter()
            .map(|key| Pick::Key(key.id))
            .chain((0..4).map(Pick::Knob))
            .collect();
        for wanted in Spot::all() {
            let found = pages
                .into_iter()
                .flat_map(|page| picks.iter().map(move |pick| spot(*pick, page)))
                .any(|spot| spot == Some(wanted));
            assert!(found, "{}", wanted.label());
        }
    }

    #[test]
    fn every_effect_is_offered() {
        for effect in Effect::ALL {
            assert!(EFFECTS.contains(&Some(effect)), "{}", effect.label());
        }
    }

    #[test]
    fn an_unlit_key_melts_into_the_shell() {
        assert_eq!(glow(Rgb(0, 0, 0), 1.0), SHELL);
        assert_eq!(glow(Rgb(255, 0, 0), 0.0), SHELL);
        assert_eq!(glow(Rgb(255, 0, 0), 1.0), 0xff0000);
    }
}
