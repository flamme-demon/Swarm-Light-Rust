//! Raccourci clavier : on appuie dessus, il s'affiche.

use gpui::{AnyElement, Div, FontWeight, IntoElement, Modifiers, Window, div, prelude::*, px, rgb};
use peripheriques_linux::action::Action;
use peripheriques_linux::keys;

use super::assign::Place;
use super::lang::{layout, name, tr, usage_name};
use super::theme::theme;
use super::ui::*;
use super::{Bureau, Editor};

/// Modificateurs tenus, dans l'ordre des bits du clavier.
fn held(modifiers: Modifiers) -> u8 {
    [
        modifiers.control,
        modifiers.shift,
        modifiers.alt,
        modifiers.platform,
    ]
    .into_iter()
    .enumerate()
    .fold(0, |bits, (bit, on)| bits | u8::from(on) << bit)
}

/// Une touche dessinée.
fn cap(text: &str) -> Div {
    let t = theme();
    div()
        .flex_shrink_0()
        .h(px(46.0))
        .min_w(px(46.0))
        .px(px(14.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(10.0))
        .bg(rgb(t.chip))
        .border_1()
        .border_b_4()
        .border_color(rgb(t.rail))
        .font_weight(FontWeight::SEMIBOLD)
        .child(text.to_string())
}

/// Les touches d'un raccourci, reliées par des « + ».
fn caps(modifiers: u8, usage: u8, more: bool) -> Div {
    let mut parts: Vec<String> = keys::MODIFIERS
        .into_iter()
        .enumerate()
        .filter(|(bit, _)| modifiers & (1 << bit) != 0)
        .map(|(_, label)| name(label).to_string())
        .collect();
    if usage != 0 {
        parts.push(usage_name(usage));
    } else if more {
        parts.push("…".into());
    }
    row().children(parts.iter().enumerate().flat_map(|(index, part)| {
        let plus = (index > 0).then(|| div().child("+").into_any_element());
        plus.into_iter().chain([cap(part).into_any_element()])
    }))
}

impl Bureau {
    /// Vrai quand la prochaine combinaison doit devenir le raccourci.
    pub fn awaits_shortcut(&self) -> bool {
        self.capturing && self.editor == Some(Editor::Shortcut) && self.focused_field.is_none()
    }

    pub fn start_capture(&mut self, window: &mut Window, cx: &mut Cx) {
        self.capturing = true;
        self.modifiers = 0;
        self.unknown_key = false;
        window.focus(&self.root, cx);
    }

    pub fn capture_modifiers(&mut self, modifiers: Modifiers) {
        self.modifiers = held(modifiers);
    }

    /// Reçoit la touche finale. Échap seule abandonne.
    pub fn capture_key(&mut self, key: &str, typed: Option<&str>, modifiers: Modifiers) {
        let bits = held(modifiers);
        if key == "escape" && bits == 0 {
            self.capturing = false;
            self.editor = None;
            return;
        }
        let Some(place) = self.place() else { return };
        let usage = keys::from_chord(key, typed, modifiers.shift, layout());
        self.unknown_key = usage.is_none();
        if let Some(usage) = usage {
            self.capturing = false;
            self.modifiers = 0;
            self.assign(place, place.press(bits, usage));
        }
    }

    pub fn shortcut_editor(&self, place: Place, current: Action, cx: &Cx) -> AnyElement {
        let set = current
            .as_hotkey()
            .filter(|_| current != place.default())
            .filter(|(modifiers, usage)| *modifiers != 0 || *usage != 0);
        let t = theme();
        let muted = |text: &'static str| div().text_color(rgb(t.panel_muted)).child(text);
        let shown = match (self.capturing, set) {
            (true, _) if self.modifiers != 0 => caps(self.modifiers, 0, true),
            (true, _) => muted(tr(
                "Appuyez sur votre raccourci, par exemple Ctrl + Maj + S",
                "Press your shortcut, for example Ctrl + Shift + S",
            )),
            (false, Some((modifiers, usage))) => caps(modifiers, usage, false),
            (false, None) => muted(tr("Aucun raccourci", "No shortcut")),
        };
        let help = if self.unknown_key {
            tr(
                "Cette touche n’est pas reconnue. Choisissez-la dans la liste.",
                "This key is not recognized. Choose it from the list.",
            )
        } else {
            tr(
                "Ceux que le bureau garde pour lui, comme Alt + Tab ou Alt + F4, se choisissent dans la liste.",
                "Those the desktop keeps for itself, such as Alt + Tab or Alt + F4, are chosen from the list.",
            )
        };
        let label = if self.by_hand {
            tr("Fermer la liste", "Close the list")
        } else {
            tr("Choisir dans une liste", "Choose from a list")
        };
        div()
            .mt(px(16.0))
            .child(
                row()
                    .gap(px(16.0))
                    .child(
                        row()
                            .min_h(px(74.0))
                            .min_w(px(460.0))
                            .px(px(16.0))
                            .rounded(px(14.0))
                            .border_2()
                            .border_color(rgb(if self.capturing { t.strong } else { t.line }))
                            .child(shown),
                    )
                    .when(!self.capturing, |this| {
                        let again = if set.is_some() {
                            tr("Changer", "Change")
                        } else {
                            tr("Taper le raccourci", "Press the shortcut")
                        };
                        this.child(button("ressaisir", again, cx, |view, window, cx| {
                            view.start_capture(window, cx);
                        }))
                    }),
            )
            .child(note(help).mt(px(10.0)))
            .child(row().child(link("a-la-main", label, cx, |view, _, _| {
                view.by_hand = !view.by_hand;
                view.capturing = false;
                view.unknown_key = false;
                view.modifiers = 0;
                view.scroll.scroll_to_bottom();
            })))
            .when(self.by_hand, |this| {
                this.child(self.shortcut_list(place, current, cx))
            })
            .into_any_element()
    }

    /// Pour les combinaisons que le bureau garde pour lui, et les touches absentes.
    fn shortcut_list(&self, place: Place, current: Action, cx: &Cx) -> Div {
        let (modifiers, usage) = match current.as_hotkey() {
            Some(pair) if self.modifiers == 0 => pair,
            _ => (self.modifiers, 0),
        };
        div()
            .child(
                wrap()
                    .my(px(10.0))
                    .children(keys::MODIFIERS.into_iter().enumerate().map(|(bit, label)| {
                        let on = modifiers & (1 << bit) != 0;
                        chip(
                            ("modificateur", bit),
                            name(label),
                            Some(on),
                            cx,
                            move |view, _, _| {
                                let next = modifiers ^ (1 << bit);
                                if usage == 0 {
                                    view.modifiers = next;
                                } else {
                                    view.modifiers = 0;
                                    view.assign(place, place.press(next, usage));
                                }
                            },
                        )
                    })),
            )
            .child(self.key_grid("raccourci", usage, cx, move |view, usage| {
                view.modifiers = 0;
                view.assign(place, place.press(modifiers, usage));
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn held_keys_use_the_left_side() {
        let keys = Modifiers {
            control: true,
            shift: true,
            ..Modifiers::default()
        };
        assert_eq!(held(keys), 0b0011);
        assert_eq!(held(Modifiers::default()), 0);
    }
}
