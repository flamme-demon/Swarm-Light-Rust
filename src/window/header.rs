//! En-tête : appareil, page, profil, état, annulation, thème et langue.

use gpui::{AnyElement, Div, FontWeight, Role, div, prelude::*, px, rgb};
use peripheriques_linux::catalog::{self, Kind};
use peripheriques_linux::{DeviceModel, autostart};

use super::icons::{Icon, glyph};
use super::lang::{english, tr};
use super::other::short_name;
use super::sync::Work;
use super::theme::{night, theme};
use super::ui::*;
use super::{Bureau, ORDER, Page, Step, desktop_is_dark, position};

/// Choix voisins sur un même fond arrondi.
fn group() -> Div {
    div()
        .flex_shrink_0()
        .flex()
        .gap(px(2.0))
        .p(px(4.0))
        .rounded_full()
        .bg(rgb(theme().scene_soft))
}

impl Bureau {
    pub fn header(&self, cx: &Cx) -> AnyElement {
        let t = theme();
        let device = self.device();
        // Un autre modèle prend la place de l'onglet d'un appareil absent.
        let taken = |kind: Kind| self.others.iter().any(|found| found.model.kind == kind);
        let shown = |model: &DeviceModel| {
            let kind = match model {
                DeviceModel::VulcanPro => Kind::Keyboard,
                DeviceModel::KoneIi => Kind::Mouse,
            };
            self.devices[position(*model)].plugged || !taken(kind)
        };
        let devices = ORDER.into_iter().filter(shown).map(|model| {
            let on = self.other.is_none() && self.model == model;
            let (name, icon) = match model {
                DeviceModel::VulcanPro => (tr("Clavier", "Keyboard"), Icon::Keyboard),
                DeviceModel::KoneIi => (tr("Souris", "Mouse"), Icon::Mouse),
            };
            segment(
                ("appareil", position(model)),
                name,
                on,
                cx,
                move |view, _, _| {
                    if !on {
                        view.choose_device(model);
                    }
                },
            )
            .pl(px(14.0))
            .child(glyph(
                icon,
                26.0,
                if on { t.strong_ink } else { t.scene_ink },
            ))
            .child(name)
        });
        let others = self.others.iter().enumerate().map(|(rank, found)| {
            let id = found.model.id;
            let on = self.other == Some(id);
            let icon = match found.model.kind {
                Kind::Keyboard => Icon::Keyboard,
                Kind::Mouse => Icon::Mouse,
            };
            let ink = if on { t.strong_ink } else { t.scene_ink };
            segment(
                ("autre", rank),
                found.model.name,
                on,
                cx,
                move |view, _, _| {
                    if !on {
                        view.choose_other(id);
                    }
                },
            )
            .pl(px(14.0))
            .child(glyph(icon, 26.0, ink))
            .child(short_name(found.model))
        });
        let full = self.other.is_none();
        let pages = [
            (Page::Standard, tr("Standard", "Standard")),
            (Page::Advanced, tr("Avancé", "Advanced")),
        ]
        .into_iter()
        .enumerate()
        .map(|(index, (page, name))| {
            // Le dessin de Fn, Easy-Shift et du mode jeu fait partie d'Avancé.
            let on = (page == Page::Standard) == (self.page == Page::Standard);
            segment(("page", index), name, on, cx, move |view, _, _| {
                view.go(page);
            })
            .child(name)
        });
        let slots = (0..5u8).map(|slot| {
            segment(
                ("profil", usize::from(slot)),
                format!("{} {}", tr("Profil", "Profile"), slot + 1),
                device.slot == slot && device.plugged,
                cx,
                move |view, _, cx| {
                    if view.device().plugged {
                        view.choose_slot(slot);
                        view.pump(cx);
                    }
                },
            )
            .w(px(44.0))
            .px(px(0.0))
            .when(!device.plugged, |this| this.opacity(0.4).cursor_default())
            .child((slot + 1).to_string())
        });
        div()
            .flex_shrink_0()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(px(24.0))
            .gap_y(px(12.0))
            .px(px(28.0))
            .py(px(14.0))
            .child(group().children(devices).children(others))
            .when(full, |this| this.child(group().children(pages)))
            .when(full, |this| {
                this.child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap(px(2.0))
                        .child(
                            div()
                                .mr(px(6.0))
                                .text_color(rgb(t.scene_muted))
                                .child(tr("Profil", "Profile")),
                        )
                        .children(slots),
                )
            })
            .child(self.state(cx))
            .into_any_element()
    }

    /// Partie droite : ce qui vient de se passer, puis les actions générales.
    fn state(&self, cx: &Cx) -> Div {
        let text = self.state_text();
        div()
            .flex_1()
            .min_w(px(340.0))
            .flex()
            .items_center()
            .justify_end()
            .gap(px(12.0))
            .child(
                div()
                    .id("etat")
                    .role(Role::Status)
                    .aria_label(text.clone())
                    .min_w_0()
                    .truncate()
                    .text_size(px(15.0))
                    .text_color(rgb(theme().scene_muted))
                    .child(text),
            )
            .when_some(self.steps.last(), |this, step| {
                let label = format!("{}{}", tr("Annuler : ", "Undo: "), step.name);
                this.child(
                    quiet("annuler", label, true, cx, |view, _, cx| {
                        view.undo();
                        view.pump(cx);
                    })
                    .pl(px(14.0))
                    .pr(px(18.0))
                    .child(glyph(Icon::Undo, 20.0, theme().scene_ink))
                    .child(tr("Annuler", "Undo")),
                )
            })
            .child(self.look_buttons(cx))
    }

    fn look_buttons(&self, cx: &Cx) -> Div {
        let ink = theme().scene_ink;
        let dark = night();
        div()
            .flex_shrink_0()
            .flex()
            .child(
                quiet(
                    "theme",
                    if dark {
                        tr("Passer au thème clair", "Switch to the light theme")
                    } else {
                        tr("Passer au thème sombre", "Switch to the dark theme")
                    },
                    false,
                    cx,
                    move |view, window, _| {
                        // Revenir au thème du bureau, c'est le suivre à nouveau.
                        let choice = match (!dark, !dark == desktop_is_dark(window)) {
                            (_, true) => "",
                            (true, false) => "sombre",
                            (false, false) => "clair",
                        };
                        view.preferences.theme = choice.into();
                    },
                )
                .child(glyph(if dark { Icon::Moon } else { Icon::Sun }, 22.0, ink)),
            )
            .child(
                quiet(
                    "langue",
                    tr("Switch to English", "Passer en français"),
                    false,
                    cx,
                    |view, _, _| {
                        view.preferences.langue = if english() { "fr" } else { "en" }.into();
                        view.info = None;
                        // Leur nom est resté dans l'autre langue.
                        for step in &mut view.steps {
                            step.name = if english() { "réglage" } else { "setting" }.into();
                        }
                    },
                )
                .child(glyph(Icon::Globe, 22.0, ink))
                .child(tr("FR", "EN")),
            )
    }

    fn state_text(&self) -> String {
        let device = self.device();
        if self.statuses.is_none() {
            return tr("Recherche des appareils…", "Looking for devices…").into();
        }
        if self.other.is_some() {
            if let Some(info) = &self.info {
                return info.clone();
            }
            if self.preferences != self.saved_preferences {
                return tr("Envoi…", "Sending…").into();
            }
            return match self.steps.last() {
                Some(step) if step.other == self.other => {
                    format!("{}{}", tr("Enregistré : ", "Saved: "), step.name)
                }
                _ => String::new(),
            };
        }
        if let Work::Named(label) = device.work {
            return label.into();
        }
        if !device.plugged {
            return tr("Débranché", "Unplugged").into();
        }
        if device.failed.is_some() {
            return tr("Pas enregistré", "Not saved").into();
        }
        if device.pending() || self.preferences != self.saved_preferences {
            return tr("Envoi…", "Sending…").into();
        }
        if let Some(info) = &self.info {
            return info.clone();
        }
        match self.steps.last() {
            Some(Step {
                other: Some(id),
                name,
                ..
            }) => match catalog::find(*id) {
                Some(model) => format!("{}{}{name}", short_name(model), tr(" : ", ": ")),
                None => name.clone(),
            },
            Some(step) if step.model == self.model => {
                format!("{}{}", tr("Enregistré : ", "Saved: "), step.name)
            }
            Some(step) => {
                let place = if step.model == DeviceModel::VulcanPro {
                    tr("Sur le clavier : ", "On the keyboard: ")
                } else {
                    tr("Sur la souris : ", "On the mouse: ")
                };
                format!("{place}{}", step.name)
            }
            None => tr("Tout est enregistré", "Everything is saved").into(),
        }
    }

    /// Bandeaux sous l'en-tête : envoi refusé, puis dernier message.
    pub fn bands(&self, cx: &Cx) -> Vec<AnyElement> {
        let t = theme();
        let band = |id: &'static str, error: bool, text: String, why: Option<&'static str>| {
            div()
                .id(id)
                .role(Role::Status)
                .aria_label(text.clone())
                .flex_shrink_0()
                .mx(px(28.0))
                .mb(px(10.0))
                .px(px(18.0))
                .py(px(10.0))
                .rounded(px(14.0))
                .bg(rgb(t.panel))
                .text_color(rgb(if error { t.danger } else { t.panel_ink }))
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(12.0))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(260.0))
                        .font_weight(FontWeight::MEDIUM)
                        .child(text)
                        .children(why.map(|why| note(why).font_weight(FontWeight::NORMAL))),
                )
        };
        let model = self.model;
        let failed = self.device().failed.as_ref().map(|reason| {
            let text = format!(
                "{} {reason}",
                tr("Le changement n’est pas parti.", "The change was not sent.")
            );
            band("echec", true, text, None)
                .child(strong(
                    true,
                    "reessayer",
                    tr("Réessayer", "Try again"),
                    cx,
                    move |view, _, cx| view.retry(model, cx),
                ))
                .child(button(
                    "abandonner",
                    tr(
                        "Revenir à l’état de l’appareil",
                        "Go back to the device state",
                    ),
                    cx,
                    move |view, _, _| view.give_up(model),
                ))
                .into_any_element()
        });
        let message = self.band.as_ref().map(|message| {
            band("message", message.error, message.text.clone(), None)
                .child(button("fermer", tr("Fermer", "Close"), cx, |view, _, _| {
                    view.band = None
                }))
                .into_any_element()
        });
        let first = !self.autostart && !self.preferences.demarrage_demande;
        let question = first.then(|| {
            let title = tr(
                "Lancer cette application au démarrage de l’ordinateur ?",
                "Launch this application when the computer starts?",
            );
            let why = tr(
                "Sans elle, les effets animés, les sons et les touches qui ouvrent une application ne marchent pas. Elle restera en arrière-plan, sans fenêtre.",
                "Without it, animated effects, sounds and keys that open an application do not work. It will stay in the background, without a window.",
            );
            band("demarrage", false, title.into(), Some(why))
                .child(strong(
                    true,
                    "demarrer-oui",
                    tr("Oui", "Yes"),
                    cx,
                    |view, _, _| view.start_with_session(true),
                ))
                .child(button(
                    "demarrer-non",
                    tr("Non", "No"),
                    cx,
                    |view, _, _| view.start_with_session(false),
                ))
                .into_any_element()
        });
        failed.into_iter().chain(message).chain(question).collect()
    }

    /// Démarre avec la session, ou non. La question ne revient pas ensuite.
    pub fn start_with_session(&mut self, on: bool) {
        if let Err(error) = autostart::set(on) {
            self.warn(error);
            return;
        }
        let before = std::mem::replace(&mut self.autostart, on);
        self.preferences.demarrage_demande = true;
        if on {
            // Fermer la fenêtre arrêterait sinon ce qui vient d'être demandé.
            self.preferences.arriere_plan = true;
            self.say(tr(
                "Lancement au démarrage activé",
                "Launch at startup turned on",
            ));
        } else if before {
            self.say(tr(
                "Lancement au démarrage désactivé",
                "Launch at startup turned off",
            ));
        }
    }
}
