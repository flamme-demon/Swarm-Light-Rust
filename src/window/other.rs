//! Page des claviers et souris simplement reconnus : leur lumière, prêtée par
//! l'ordinateur, et de quoi aider à les ajouter.

use gpui::{AnyElement, ClipboardItem, Div, FontWeight, Hsla, canvas, div, prelude::*, px, rgb};
use peripheriques_linux::ambience::{self, Ambience};
use peripheriques_linux::catalog::{Id, Kind, Model};
use peripheriques_linux::hid::{self, Found, Light};
use peripheriques_linux::lamp::{Area, Lamp, Zones};
use peripheriques_linux::link::Rgb;
use peripheriques_linux::vulcan::keys::{self, HEIGHT, WIDTH};
use peripheriques_linux::vulcan::layout::Cap;
use peripheriques_linux::vulcan::{Effect, SPEED_MAX, SPEED_MIN, THEMES};

use super::colors::Target;
use super::glow::{Picture, SIDE, TOP};
use super::icons::{Icon, glyph};
use super::keyboard::{Face, GAP, draw_cap, glow, icon, panel_title};
use super::lang::{self, english, key_name, message, name, sentence, tr};
use super::permission::Permission;
use super::theme::{CAP, CAP_HOVER, CAP_INK, FOCUS, theme};
use super::ui::*;
use super::{Bureau, Pick};

/// Nom sans la marque, pour l'onglet.
pub fn short_name(model: &Model) -> &'static str {
    ["ROCCAT ", "Turtle Beach "]
        .iter()
        .find_map(|brand| model.name.strip_prefix(brand))
        .unwrap_or(model.name)
}

/// Zone lumineuse sans touche, posée sur le dessin.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Tile {
    mark: u8,
    label: &'static str,
    /// Position et taille, en largeurs de touche.
    place: [f32; 4],
}

/// Zones côte à côte ; les bandes d'une souris restent sur ses côtés.
fn tiles(areas: &'static [Area], kind: Kind) -> (Vec<Tile>, f32, f32) {
    let wide = match kind {
        Kind::Keyboard => WIDTH,
        Kind::Mouse => 9.0,
    };
    let high = if kind == Kind::Mouse && areas.len() > 6 {
        7.0
    } else {
        2.0
    };
    // À gauche, au milieu, à droite.
    let column = |area: &Area| {
        if area.name.starts_with("Bande gauche") {
            0
        } else if area.name.starts_with("Bande droite") {
            2
        } else {
            1
        }
    };
    let sided = areas.iter().any(|area| column(area) != 1);
    let mut found = Vec::new();
    for side in 0..3 {
        let of_side: Vec<(u8, &Area)> = (0u8..)
            .zip(areas)
            .filter(|(_, area)| column(area) == side)
            .collect();
        let count = of_side.len() as f32;
        for (rank, (mark, area)) in (0u8..).zip(of_side) {
            let rank = f32::from(rank);
            let place = if sided {
                let w = wide / 3.0;
                [side as f32 * w, rank * high / count, w, high / count]
            } else {
                [rank * wide / count, 0.0, wide / count, high]
            };
            found.push(Tile {
                mark,
                label: area.name,
                place,
            });
        }
    }
    (found, wide, high)
}

/// Touches que ce clavier éclaire, et largeur du dessin.
fn caps(zones: &Zones) -> (Vec<Cap>, f32) {
    let caps: Vec<Cap> = lang::layout()
        .caps()
        .into_iter()
        .filter(|cap| zones.has(cap.key.led))
        .collect();
    let wide = caps.iter().map(|cap| cap.x + cap.w).fold(0.0, f32::max);
    (caps, wide)
}

/// Nom d'une zone ou d'une touche.
fn mark_name(zones: &Zones, mark: u8) -> String {
    match zones {
        Zones::Keys(_) => {
            let key = keys::every().find(|key| key.led == mark);
            format!(
                "{} {}",
                tr("Touche", "Key"),
                key.map_or_else(String::new, key_name)
            )
        }
        Zones::Areas(areas) => areas
            .get(usize::from(mark))
            .map_or_else(String::new, |area| message(area.name)),
    }
}

impl Bureau {
    /// Modèle simplement reconnu dont la page est ouverte.
    pub fn other(&self) -> Option<&Found> {
        let id = self.other?;
        self.others.iter().find(|found| found.model.id == id)
    }

    /// Le même, quand l'application peut l'éclairer.
    fn lit(&self) -> Option<(Id, Lamp)> {
        let found = self.other()?;
        Some((
            found.model.id,
            found.model.lamp.filter(|_| found.light == Light::Ready)?,
        ))
    }

    pub fn ambience(&self) -> Option<Ambience> {
        self.preferences.ambience(self.other?)
    }

    pub fn choose_other(&mut self, id: Id) {
        self.go(super::Page::Standard);
        self.other = Some(id);
    }

    /// Change l'éclairage prêté à l'appareil affiché.
    pub fn amend_ambience(&mut self, change: impl FnOnce(&mut Ambience)) {
        let Some(id) = self.other else { return };
        let mut ambience = self.ambience().unwrap_or_default();
        change(&mut ambience);
        self.preferences.set_ambience(id, Some(&ambience));
    }

    pub fn other_name(&self, mark: u8) -> String {
        self.lit()
            .map_or_else(String::new, |(_, lamp)| mark_name(&lamp.zones, mark))
    }

    pub fn other_page(&self, found: &Found, cx: &Cx) -> AnyElement {
        let Some((id, lamp)) = self.lit() else {
            return self.not_lit(found, cx);
        };
        let ambience = self.ambience();
        let panel = match (self.pick, &ambience) {
            (Some(Pick::Light(mark)), Some(ambience)) => {
                self.light_panel(&lamp.zones, mark, ambience, cx)
            }
            _ => self.ambience_panel(id, found.model, &lamp.zones, ambience.as_ref(), cx),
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
                    .child(self.other_drawing(found.model.kind, &lamp.zones, cx)),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .bg(rgb(theme().panel))
                    .text_color(rgb(theme().panel_ink))
                    .px(px(28.0))
                    .pt(px(24.0))
                    .pb(px(28.0))
                    .child(div().w_full().max_w(px(1160.0)).mx_auto().child(panel)),
            )
            .into_any_element()
    }

    /// L'appareil est reconnu, mais l'application ne peut pas l'éclairer.
    fn not_lit(&self, found: &Found, cx: &Cx) -> AnyElement {
        let mouse = found.model.kind == Kind::Mouse;
        let why = match (found.light, mouse) {
            (Light::Unknown, _) => tr(
                "L’application reconnaît cet appareil, mais ne sait pas encore le régler. Rien ne lui est envoyé : il garde ses réglages.",
                "The application recognizes this device, but cannot change its settings yet. Nothing is sent to it: it keeps its own settings.",
            ),
            (Light::Different, _) => tr(
                "Cet appareil ne répond pas comme prévu pour son modèle. Par prudence, rien ne lui est envoyé.",
                "This device does not answer as expected for its model. To be safe, nothing is sent to it.",
            ),
            (_, true) => tr(
                "L’application peut animer la lumière de cette souris, sans rien enregistrer dedans. Linux bloque cet accès d’office. Une fois donné, les autres programmes de votre session pourront aussi voir ses clics.",
                "The application can animate this mouse’s light without saving anything in it. Linux blocks this access by default. Once granted, the other programs in your session will also be able to see its clicks.",
            ),
            (_, false) => tr(
                "L’application peut animer la lumière de ce clavier, sans rien enregistrer dedans. Linux bloque cet accès d’office. Une fois donné, les autres programmes de votre session pourront peut-être lire ce que vous tapez, mots de passe compris.",
                "The application can animate this keyboard’s light without saving anything in it. Linux blocks this access by default. Once granted, the other programs in your session may be able to read what you type, passwords included.",
            ),
        };
        let icon = if mouse { Icon::Mouse } else { Icon::Keyboard };
        let id = found.model.id;
        let help = found.light != Light::Denied;
        div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(18.0))
            .p(px(28.0))
            .child(glyph(icon, 88.0, theme().scene_muted))
            .child(
                div()
                    .text_size(px(24.0))
                    .font_weight(FontWeight::BOLD)
                    .child(found.model.name),
            )
            .child(
                div()
                    .max_w(px(620.0))
                    .text_center()
                    .text_size(px(19.0))
                    .child(why),
            )
            .when(!help, |this| {
                this.child(self.allow_button(Permission::Others, cx))
            })
            .when(help, |this| {
                this.child(strong(
                    true,
                    "copier-fiche",
                    tr("Copier sa fiche technique", "Copy its data sheet"),
                    cx,
                    move |view, _, cx| view.copy_sheet(id, cx),
                ))
                .child(
                    div()
                        .max_w(px(620.0))
                        .text_center()
                        .text_color(rgb(theme().scene_muted))
                        .child(tr(
                            "Elle aide à ajouter ce modèle. Elle ne contient ni numéro de série, ni frappe.",
                            "It helps to add this model. It contains no serial number and no keystroke.",
                        )),
                )
            })
            .into_any_element()
    }

    fn copy_sheet(&mut self, id: Id, cx: &mut Cx) {
        match hid::sheet(id) {
            Some(sheet) => {
                cx.write_to_clipboard(ClipboardItem::new_string(sheet));
                self.say(tr("Fiche copiée", "Data sheet copied"));
            }
            None => self.warn(tr("l’appareil est débranché", "the device is unplugged")),
        }
    }

    // --- Dessin ---------------------------------------------------------------

    /// Lumières à peindre sous le dessin en ce moment.
    pub fn other_picture(&self) -> Option<Picture> {
        let found = self.other()?;
        let (_, lamp) = self.lit()?;
        let (areas, wide) = match lamp.zones {
            Zones::Keys(_) => {
                let (caps, wide) = caps(&lamp.zones);
                let place = |cap: Cap| (cap.key.led, [cap.x, cap.y, cap.w, cap.h]);
                (caps.into_iter().map(place).collect::<Vec<_>>(), wide)
            }
            Zones::Areas(areas) => {
                let (tiles, wide, _) = tiles(areas, found.model.kind);
                (tiles.into_iter().map(|t| (t.mark, t.place)).collect(), wide)
            }
        };
        let Some(mut ambience) = self.ambience() else {
            return Some(Picture {
                halo: gpui::transparent_black(),
                lights: Vec::new(),
                wide,
            });
        };
        let force = f32::from(ambience.percent) / 100.0;
        ambience.percent = 100;
        let colors = ambience.colors(&lamp.zones, self.clock.elapsed());
        let of = |mark: u8| {
            let found = colors.iter().find(|(at, _)| *at == mark);
            found.map_or(Rgb::default(), |(_, color)| *color)
        };
        let main = match ambience.effect {
            effect if effect.uses_key_colors() => ambience.color,
            effect if effect.uses_theme() => THEMES[ambience.theme].1[0],
            _ => Rgb::from_u32(0x7a5cff),
        };
        let mut halo: Hsla = rgb(main.to_u32()).into();
        halo.a = 0.24 * force;
        Some(Picture {
            halo,
            lights: areas
                .into_iter()
                .map(|(mark, [x, y, w, h])| ([x, y, w - GAP, h - GAP], glow(of(mark), force)))
                .collect(),
            wide,
        })
    }

    fn other_drawing(&self, kind: Kind, zones: &Zones, cx: &Cx) -> AnyElement {
        let free = self.ambience().is_none();
        let chosen = |mark: u8| self.pick == Some(Pick::Light(mark));
        let place = self.place.clone();
        let (wide, high) = match zones {
            Zones::Keys(_) => (caps(zones).1, HEIGHT),
            Zones::Areas(areas) => {
                let (_, wide, high) = tiles(areas, kind);
                (wide, high)
            }
        };
        // Une touche garde la même taille d'un clavier à l'autre.
        let scale = if kind == Kind::Mouse {
            1.0
        } else {
            wide / WIDTH
        };
        let limit = if kind == Kind::Mouse { 520.0 } else { 1160.0 };
        let plate = (self.width - 56.0).min(limit) * scale;
        let (side, top) = (plate * SIDE, plate * TOP);
        let unit = (plate - 2.0 * side) / wide;
        let spots: Vec<AnyElement> = match zones {
            Zones::Keys(_) => caps(zones)
                .0
                .into_iter()
                .map(|cap| {
                    let face = Face {
                        selected: chosen(cap.key.led),
                        dim: free,
                    };
                    draw_cap(cap, face, unit, None, cx)
                })
                .collect(),
            Zones::Areas(areas) => tiles(areas, kind)
                .0
                .into_iter()
                .map(|tile| draw_tile(tile, chosen(tile.mark), free, unit, cx))
                .collect(),
        };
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
                    .w(px(wide * unit))
                    .h(px(high * unit))
                    .children(spots),
            )
            .into_any_element()
    }

    pub fn click_light(&mut self, mark: u8) {
        if self.ambience().is_none() {
            return;
        }
        let pick = Pick::Light(mark);
        let same = self.pick == Some(pick);
        self.select((!same).then_some(pick));
    }

    // --- Réglages ---------------------------------------------------------------

    fn ambience_panel(
        &self,
        id: Id,
        model: &'static Model,
        zones: &Zones,
        ambience: Option<&Ambience>,
        cx: &Cx,
    ) -> AnyElement {
        let own = framed(
            "effet-origine",
            tr("Ne pas toucher", "Leave as is"),
            ambience.is_none(),
            cx,
            move |view, _, _| {
                view.edit(tr("effet", "effect"), None, move |view| {
                    view.preferences.set_ambience(id, None);
                    Ok(())
                });
                view.select(None);
            },
        )
        .child(tr("Ne pas toucher", "Leave as is"));
        let chips = ambience::effects_for(zones)
            .into_iter()
            .enumerate()
            .map(|(rank, effect)| {
                let on = ambience.is_some_and(|ambience| ambience.effect == effect);
                pictured(
                    ("effet-autre", rank),
                    icon(Some(effect)),
                    name(effect.label()),
                    on,
                    cx,
                    move |view, _, _| view.set_other_effect(effect),
                )
            });
        let effects = div()
            .flex_grow(1.0)
            .flex_shrink(1.0)
            .flex_basis(px(400.0))
            .min_w_0()
            .child(heading(tr("Effet", "Effect")).mb(px(12.0)))
            .child(wrap().child(own).children(chips))
            .child(self.other_note(id, model, cx));
        div()
            .flex()
            .flex_wrap()
            .gap_x(px(48.0))
            .gap_y(px(24.0))
            .child(effects)
            .children(ambience.map(|ambience| self.ambience_colors(zones, ambience, cx)))
            .children(ambience.map(|ambience| gauges(ambience, cx)))
            .into_any_element()
    }

    /// Ce que l'application fait à cet appareil, et ce qu'on n'en sait pas.
    fn other_note(&self, id: Id, model: &'static Model, cx: &Cx) -> Div {
        let short = short_name(model);
        let untested = if english() {
            format!(
                "Nobody has tried the {short} with this application yet. Nothing is saved in it: unplugging it brings back its own settings."
            )
        } else {
            format!(
                "Personne n’a encore essayé le modèle {short} avec cette application. Rien n’est enregistré dedans : le débrancher remet ses propres réglages."
            )
        };
        stack(8.0)
            .mt(px(16.0))
            .children(self.lights.trouble(id).map(|reason| {
                div()
                    .text_color(rgb(theme().danger))
                    .child(sentence(&reason))
            }))
            .child(note(untested))
            .child(
                wrap()
                    .gap_x(px(20.0))
                    .child(link(
                        "copier-fiche",
                        tr("Copier sa fiche technique", "Copy its data sheet"),
                        cx,
                        move |view, _, cx| view.copy_sheet(id, cx),
                    ))
                    // Windows n'a pas d'accès à retirer.
                    .children(cfg!(unix).then(|| {
                        link(
                            "retirer-acces",
                            tr("Retirer l’accès", "Remove access"),
                            cx,
                            move |view, _, cx| {
                                view.request(Permission::Others, false, cx);
                            },
                        )
                    })),
            )
    }

    fn ambience_colors(&self, zones: &Zones, ambience: &Ambience, cx: &Cx) -> AnyElement {
        let base = div().flex_shrink_0().w(px(268.0));
        if ambience.effect.uses_theme() {
            let list = THEMES.iter().enumerate().map(|(index, (label, colors))| {
                swatch(
                    ("degrade-autre", index),
                    name(label),
                    colors,
                    ambience.theme == index,
                    cx,
                    move |view, _, _| {
                        view.edit(tr("dégradé", "gradient"), None, |view| {
                            view.amend_ambience(|ambience| ambience.theme = index);
                            Ok(())
                        });
                    },
                )
            });
            return base
                .child(heading(tr("Dégradé", "Gradient")).mb(px(12.0)))
                .child(swatches().children(list))
                .into_any_element();
        }
        let base = base.child(heading(tr("Couleur", "Color")).mb(px(12.0)));
        if !ambience.effect.uses_key_colors() {
            return base
                .child(note(tr(
                    "Cet effet choisit ses couleurs tout seul.",
                    "This effect picks its own colors.",
                )))
                .into_any_element();
        }
        let uniform = ambience.own.is_empty().then_some(ambience.color);
        let one = match zones {
            Zones::Keys(_) => Some(tr(
                "Pour une seule touche, cliquez dessus.",
                "For a single key, click it.",
            )),
            Zones::Areas([_]) => None,
            Zones::Areas(_) => Some(tr(
                "Pour une seule zone, cliquez dessus.",
                "For a single zone, click it.",
            )),
        };
        base.child(self.tints("teinte-autre", Target::Other, uniform, cx))
            .child(self.free_color("couleur-autre", Target::Other, cx))
            .children(one.map(note))
            .into_any_element()
    }

    /// Couleur d'une seule touche ou zone.
    fn light_panel(&self, zones: &Zones, mark: u8, ambience: &Ambience, cx: &Cx) -> AnyElement {
        let target = Target::OtherLight(mark);
        let color = ambience.color_of(mark);
        let fixed = !ambience.effect.uses_key_colors();
        let alike = fixed || color == ambience.color;
        let shared = ambience.color;
        let back = match zones {
            Zones::Keys(_) => tr("Revenir à tout le clavier", "Back to the whole keyboard"),
            Zones::Areas(_) => tr("Revenir à l’ensemble", "Back to the whole device"),
        };
        div()
            .child(panel_title(mark_name(zones, mark), Some(back), cx))
            .child(heading(tr("Couleur", "Color")).mb(px(12.0)))
            .child(self.tints("teinte-zone-autre", target, (!alike).then_some(color), cx))
            .child(
                wrap()
                    .mt(px(14.0))
                    .gap(px(14.0))
                    .child(chip(
                        "comme-les-autres",
                        tr("Comme les autres", "Like the others"),
                        Some(alike),
                        cx,
                        move |view, _, _| {
                            if !fixed {
                                view.set_color(target, shared, None);
                            }
                        },
                    ))
                    .child(self.free_color("couleur-zone-autre", target, cx)),
            )
            .when(fixed, |this| {
                this.child(
                    note(tr(
                        "Choisir une couleur passe à l’effet Fixe.",
                        "Choosing a color switches to the Static effect.",
                    ))
                    .mt(px(12.0)),
                )
            })
            .into_any_element()
    }

    fn set_other_effect(&mut self, effect: Effect) {
        self.edit(tr("effet", "effect"), None, |view| {
            view.amend_ambience(|ambience| {
                ambience.effect = effect;
                if ambience.percent == 0 {
                    ambience.percent = Ambience::default().percent;
                }
            });
            Ok(())
        });
    }

    /// Vrai quand le dessin d'un autre modèle bouge.
    pub fn other_animated(&self) -> bool {
        self.lit().is_some() && self.ambience().is_some_and(|ambience| ambience.animated())
    }
}

fn gauges(ambience: &Ambience, cx: &Cx) -> Div {
    let percent = ambience.percent;
    let speed = ambience.speed;
    div()
        .flex_grow(1.0)
        .flex_shrink(1.0)
        .flex_basis(px(260.0))
        .min_w_0()
        .child(measured(
            tr("Luminosité", "Brightness"),
            format!("{percent} %"),
            slider(
                "luminosite-autre",
                tr("Luminosité", "Brightness"),
                i32::from(percent),
                format!("{percent} %"),
                BRIGHTNESS,
                cx,
                |view, percent, _| {
                    view.edit(tr("luminosité", "brightness"), Some("luminosite"), |view| {
                        view.amend_ambience(|ambience| ambience.percent = percent as u8);
                        Ok(())
                    });
                },
            ),
        ))
        .when(ambience.effect.uses_speed(), |this| {
            this.child(
                measured(
                    tr("Vitesse", "Speed"),
                    speed.to_string(),
                    slider(
                        "vitesse-autre",
                        tr("Vitesse", "Speed"),
                        i32::from(speed),
                        speed.to_string(),
                        range(i32::from(SPEED_MIN), i32::from(SPEED_MAX), 1),
                        cx,
                        |view, speed, _| {
                            let label = tr("vitesse de l’effet", "effect speed");
                            view.edit(label, Some("vitesse"), |view| {
                                view.amend_ambience(|ambience| ambience.speed = speed as u8);
                                Ok(())
                            });
                        },
                    ),
                )
                .mt(px(10.0)),
            )
        })
}

fn draw_tile(tile: Tile, selected: bool, dim: bool, unit: f32, cx: &Cx) -> AnyElement {
    let [x, y, w, h] = tile.place;
    let label = message(tile.label);
    let (bg, ink) = if selected {
        (0xffffff, 0x17181b)
    } else {
        (CAP, CAP_INK)
    };
    let edge = (unit * 0.08).min(h * unit * 0.12);
    div()
        .id(("zone", usize::from(tile.mark)))
        .role(gpui::Role::Button)
        .aria_label(label.clone())
        .tab_index(0)
        .absolute()
        .left(px(x * unit))
        .top(px(y * unit))
        .w(px((w - GAP) * unit))
        .h(px((h - GAP) * unit))
        .rounded(px(unit * 0.124))
        .p(px(edge))
        .focus_visible(|style| style.border_2().border_color(rgb(FOCUS)))
        .when(!dim, |this| this.cursor_pointer())
        .on_click(cx.listener(move |view, _, _, cx| {
            view.click_light(tile.mark);
            cx.notify();
        }))
        .child(
            div()
                .size_full()
                .rounded(px(unit * 0.0945))
                .bg(rgb(bg))
                .text_color(rgb(ink))
                .when(!selected && !dim, |this| {
                    this.hover(|style| style.bg(rgb(CAP_HOVER)))
                })
                .when(dim, |this| this.opacity(0.25))
                .flex()
                .items_center()
                .justify_center()
                .overflow_hidden()
                .whitespace_nowrap()
                .font_weight(FontWeight::MEDIUM)
                .text_size(px(14.0))
                .child(label),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use peripheriques_linux::catalog::MODELS;

    #[test]
    fn every_light_has_its_place_on_the_drawing() {
        for model in MODELS {
            let Some(lamp) = model.lamp else { continue };
            let (places, wide, high): (Vec<(u8, [f32; 4])>, f32, f32) = match lamp.zones {
                Zones::Keys(_) => {
                    let (caps, wide) = caps(&lamp.zones);
                    let place = |cap: Cap| (cap.key.led, [cap.x, cap.y, cap.w, cap.h]);
                    (caps.into_iter().map(place).collect(), wide, HEIGHT)
                }
                Zones::Areas(areas) => {
                    let (tiles, wide, high) = tiles(areas, model.kind);
                    assert_eq!(tiles.len(), areas.len());
                    let place = |tile: Tile| (tile.mark, tile.place);
                    (tiles.into_iter().map(place).collect(), wide, high)
                }
            };
            assert!(!places.is_empty(), "{}", model.name);
            for (rank, (mark, [x, y, w, h])) in places.iter().enumerate() {
                assert!(lamp.zones.has(*mark));
                assert!(
                    x + w <= wide + 0.01 && y + h <= high + 0.01,
                    "{}",
                    model.name
                );
                assert!(places[..rank].iter().all(|(other, _)| other != mark));
            }
        }
    }

    #[test]
    fn a_tab_drops_the_brand() {
        let names: Vec<&str> = MODELS.iter().map(short_name).collect();
        assert!(names.contains(&"Kone Pro"));
        assert!(names.iter().all(|name| !name.starts_with("ROCCAT")));
    }

    #[test]
    fn zones_have_english_names() {
        for model in MODELS {
            if let Some(Lamp {
                zones: Zones::Areas(areas),
                ..
            }) = model.lamp
            {
                for area in areas {
                    assert!(
                        lang::translated(area.name),
                        "sans traduction : {}",
                        area.name
                    );
                }
            }
        }
    }
}
