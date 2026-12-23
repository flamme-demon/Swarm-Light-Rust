//! Page « Avancé » : une ligne par réglage, un volet quand il en faut plus.

use gpui::{AnyElement, Div, FontWeight, SharedString, Window, div, prelude::*, px, relative, rgb};
use peripheriques_linux::kone::{self, DEBOUNCE_MAX, LiftOff, POLLING_HZ};
use peripheriques_linux::sound::Sound;
use peripheriques_linux::vulcan::layout::Layout;
use peripheriques_linux::{DeviceModel, desktop, live, store, system};

use super::colors::{Target, zone_name};
use super::lang::{self, message, name, tr};
use super::permission::Permission;
use super::theme::theme;
use super::ui::*;
use super::{Bureau, Layer, Page, Popup};

/// Volet ouvert sous une ligne.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Drawer {
    Macros,
    Library,
    Rules,
    Versions,
    Stages,
    Zones,
    Firmware,
    Reset,
}

fn group(title: &'static str) -> Div {
    div()
        .mt(px(32.0))
        .mb(px(4.0))
        .text_size(px(21.0))
        .font_weight(FontWeight::BOLD)
        .child(title)
}

/// Nom et explication à gauche, commandes à droite.
fn line(
    name: impl Into<SharedString>,
    help: impl Into<SharedString>,
    controls: impl IntoIterator<Item = AnyElement>,
) -> Div {
    let help = help.into();
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_x(px(28.0))
        .gap_y(px(10.0))
        .py(px(14.0))
        .border_t_1()
        .border_color(rgb(theme().line))
        .child(
            div()
                .flex_grow(1.0)
                .flex_shrink(1.0)
                .flex_basis(px(280.0))
                .min_w_0()
                .child(div().font_weight(FontWeight::SEMIBOLD).child(name.into()))
                .when(!help.is_empty(), |this| this.child(note(help))),
        )
        .child(wrap().max_w_full().children(controls))
}

fn drawer(content: impl IntoElement) -> Div {
    div()
        .mb(px(16.0))
        .p(px(18.0))
        .rounded(px(16.0))
        .border_1()
        .border_color(rgb(theme().line))
        .child(content)
}

/// Curseur d'une ligne, avec sa valeur à droite.
fn dial(
    id: &'static str,
    label: &'static str,
    value: i32,
    shown: String,
    range: Range,
    cx: &Cx,
    change: impl Fn(&mut Bureau, i32, &mut Cx) + 'static,
) -> AnyElement {
    row()
        .gap(px(14.0))
        .child(
            div()
                .w(px(220.0))
                .child(slider(id, label, value, shown.clone(), range, cx, change)),
        )
        .child(
            div()
                .w(px(74.0))
                .text_right()
                .font_weight(FontWeight::SEMIBOLD)
                .child(shown),
        )
        .into_any_element()
}

/// Jour et heure du bureau, sans l'année.
fn local_date(seconds: i64) -> String {
    let Some([day, month, hour, minute]) = system::local_time(seconds) else {
        return String::new();
    };
    if lang::english() {
        format!("{month}/{day} at {hour}:{minute:02}")
    } else {
        format!("{day:02}/{month:02} à {hour} h {minute:02}")
    }
}

impl Bureau {
    /// Bouton qui ouvre ou ferme un volet.
    fn drawer_button(
        &self,
        id: &'static str,
        label: &'static str,
        target: Drawer,
        cx: &Cx,
    ) -> AnyElement {
        chip(
            id,
            label,
            Some(self.drawer == Some(target)),
            cx,
            move |view, window, _| view.toggle_drawer(target, window),
        )
        .into_any_element()
    }

    /// Le volet ouvert au bas de la fenêtre remonte pour être lu en entier.
    fn toggle_drawer(&mut self, target: Drawer, window: &Window) {
        let open = self.drawer != Some(target);
        self.drawer = open.then_some(target);
        if open && !window.last_input_was_keyboard() {
            let extra = window.mouse_position().y - window.viewport_size().height * 0.4;
            let mut offset = self.scroll.offset();
            offset.y -= extra.max(px(0.0));
            self.scroll.set_offset(offset);
        }
    }

    fn opened(&self, target: Drawer, content: impl FnOnce() -> AnyElement) -> Option<Div> {
        (self.drawer == Some(target)).then(|| drawer(content()))
    }

    pub fn advanced_page(&self, cx: &Cx) -> AnyElement {
        let t = theme();
        let keyboard = self.model == DeviceModel::VulcanPro;
        let title = if keyboard {
            tr("Réglages avancés du clavier", "Advanced keyboard settings")
        } else {
            tr("Réglages avancés de la souris", "Advanced mouse settings")
        };
        let content = if keyboard {
            div()
                .child(self.keys_group(cx))
                .child(self.profiles_group(cx))
                .child(self.typing_group(cx))
                .child(self.device_group(cx))
        } else {
            div()
                .child(self.precision_group(cx))
                .child(self.buttons_group(cx))
                .child(self.profiles_group(cx))
                .child(self.pointer_group(cx))
                .child(self.device_group(cx))
        };
        div()
            .flex_1()
            .bg(rgb(t.panel))
            .text_color(rgb(t.panel_ink))
            .px(px(28.0))
            .pt(px(32.0))
            .pb(px(60.0))
            .child(
                div()
                    .w_full()
                    .max_w(px(860.0))
                    .mx_auto()
                    .child(
                        div()
                            .text_size(px(34.0))
                            .line_height(relative(1.1))
                            .font_weight(FontWeight::BOLD)
                            .child(title),
                    )
                    .child(content),
            )
            .into_any_element()
    }

    /// Ouvre le dessin pour choisir les touches d'une autre couche.
    fn layer_button(
        &self,
        id: &'static str,
        label: &'static str,
        layer: Layer,
        cx: &Cx,
    ) -> AnyElement {
        let ready = self.draft().is_some();
        button_if(ready, id, label, cx, move |view, _, _| {
            view.go(Page::Layer(layer));
        })
        .into_any_element()
    }

    // --- Touches et boutons -----------------------------------------------------

    fn keys_group(&self, cx: &Cx) -> Div {
        let set = tr("Régler", "Set up");
        div()
            .child(group(tr("Touches", "Keys")))
            .child(line(
                tr("Touches avec Fn", "Keys with Fn"),
                tr(
                    "Ce que font Fn + F1, Fn + F2…",
                    "What Fn + F1, Fn + F2… do.",
                ),
                [self.layer_button("couche-fn", set, Layer::Fn, cx)],
            ))
            .child(line(
                "Easy-Shift[+]",
                tr(
                    "Une seconde action sur vingt touches de gauche.",
                    "A second action on twenty keys on the left.",
                ),
                [self.layer_button("couche-shift", set, Layer::Shift, cx)],
            ))
            .child(line(
                tr("Mode jeu", "Game mode"),
                tr(
                    "Coupe les touches gênantes. S’active avec Fn + Arrêt défil.",
                    "Turns off the keys in the way. Fn + Scroll Lock switches it on.",
                ),
                [self.layer_button(
                    "couche-jeu",
                    tr("Choisir les touches", "Choose the keys"),
                    Layer::Game,
                    cx,
                )],
            ))
            .children(self.macros_line(cx))
            .child(self.reset_line(cx))
    }

    fn buttons_group(&self, cx: &Cx) -> Div {
        let settings = self.mouse().map(|profile| &profile.settings);
        let sleep = settings.map(|settings| {
            let minutes = i32::from(settings.sleep_minutes());
            let shown = if minutes == 0 {
                tr("jamais", "never").to_string()
            } else {
                format!("{minutes} min")
            };
            line(
                tr("Éteindre la lumière après", "Turn the light off after"),
                tr(
                    "Quand la souris ne bouge plus.",
                    "When the mouse stops moving.",
                ),
                [dial(
                    "veille-lumiere",
                    tr("Éteindre la lumière après", "Turn the light off after"),
                    minutes,
                    shown,
                    range(0, 60, 1),
                    cx,
                    |view, minutes, _| {
                        view.tune(
                            tr("extinction de la lumière", "light timer"),
                            Some("veille-lumiere"),
                            |settings| settings.set_sleep_minutes(minutes as u8),
                        );
                    },
                )],
            )
        });
        div()
            .child(group(tr("Boutons et lumière", "Buttons and light")))
            .child(line(
                "Easy-Shift[+]",
                tr(
                    "Une seconde action pour chaque bouton.",
                    "A second action for each button.",
                ),
                [self.layer_button("couche-shift", tr("Régler", "Set up"), Layer::Shift, cx)],
            ))
            .children(self.macros_line(cx))
            .child(self.reset_line(cx))
            .child(line(
                tr("Une couleur par zone", "One color per zone"),
                tr(
                    "La souris a trois zones lumineuses.",
                    "The mouse has three light zones.",
                ),
                [self.drawer_button("zones", tr("Choisir…", "Choose…"), Drawer::Zones, cx)],
            ))
            .children(self.opened(Drawer::Zones, || {
                let zones = (0..kone::ZONES).map(|zone| {
                    (
                        ("zone", zone),
                        zone_name(zone).to_string(),
                        Target::MouseZone(zone),
                    )
                });
                let fixed = !settings.is_some_and(|settings| {
                    settings
                        .effect()
                        .is_some_and(kone::Effect::uses_zone_colors)
                });
                div()
                    .child(self.color_row(zones, cx))
                    .when(fixed, |this| {
                        this.child(
                            note(tr(
                                "Choisir une couleur met la souris en effet Fixe.",
                                "Choosing a color sets the mouse to the Static effect.",
                            ))
                            .mt(px(10.0)),
                        )
                    })
                    .into_any_element()
            }))
            .children(sleep)
    }

    fn macros_line(&self, cx: &Cx) -> Vec<AnyElement> {
        let head = line(
            "Macros",
            tr(
                "Des suites de touches, gardées sur l’ordinateur puis posées sur une touche.",
                "Key sequences, kept on the computer then placed on a key.",
            ),
            [
                self.drawer_button(
                    "macros",
                    tr("Créer et modifier…", "Create and edit…"),
                    Drawer::Macros,
                    cx,
                ),
                button(
                    "macro-importer",
                    tr("Importer…", "Import…"),
                    cx,
                    |view, _, cx| view.import_macro(cx),
                )
                .into_any_element(),
            ],
        );
        let body = self.opened(Drawer::Macros, || self.macros_drawer(cx));
        std::iter::once(head)
            .chain(body)
            .map(IntoElement::into_any_element)
            .collect()
    }

    fn reset_line(&self, cx: &Cx) -> Div {
        let (title, help) = if self.model == DeviceModel::VulcanPro {
            (
                tr("Touches par défaut", "Default keys"),
                tr(
                    "Remet ce que font toutes les touches de ce profil.",
                    "Puts back what every key of this profile does.",
                ),
            )
        } else {
            (
                tr("Boutons par défaut", "Default buttons"),
                tr(
                    "Remet ce que font tous les boutons de ce profil.",
                    "Puts back what every button of this profile does.",
                ),
            )
        };
        line(
            title,
            help,
            [button_if(
                self.draft().is_some(),
                "touches-origine",
                tr("Tout remettre", "Put all back"),
                cx,
                |view, _, _| view.reset_keys(),
            )
            .into_any_element()],
        )
    }

    /// Pastilles nommées qui ouvrent chacune le sélecteur de couleur.
    fn color_row(
        &self,
        items: impl Iterator<Item = ((&'static str, usize), String, Target)>,
        cx: &Cx,
    ) -> AnyElement {
        wrap()
            .gap(px(24.0))
            .children(items.filter_map(|(id, label, target)| {
                let color = self.color_of(target)?;
                let button = swatch(id, label.clone(), &[color], false, cx, move |view, _, _| {
                    view.open_color(target);
                });
                Some(
                    row()
                        .gap(px(10.0))
                        .child(self.color_popover(button, target, cx))
                        .child(label),
                )
            }))
            .into_any_element()
    }

    // --- Précision de la souris ---------------------------------------------------

    fn precision_group(&self, cx: &Cx) -> Div {
        let base = div().child(group(tr("Précision", "Precision")));
        let Some(profile) = self.mouse() else {
            return base.child(line(self.unread(), "", []));
        };
        let settings = &profile.settings;
        let count = settings.stage_count();
        let counts = (1..=kone::STAGES).map(|item| {
            chip(
                ("nombre", item),
                item.to_string(),
                Some(item == count),
                cx,
                move |view, _, _| {
                    view.tune(
                        tr("nombre de vitesses", "number of speeds"),
                        None,
                        |settings| settings.set_stage_count(item),
                    );
                },
            )
            .into_any_element()
        });
        let rates = POLLING_HZ.into_iter().enumerate().map(|(index, hz)| {
            chip(
                ("frequence", index),
                format!("{hz} Hz"),
                Some(settings.polling_hz() == Some(hz)),
                cx,
                move |view, _, _| {
                    view.tune(tr("réactivité", "responsiveness"), None, |settings| {
                        settings.set_polling_hz(hz)
                    });
                },
            )
            .into_any_element()
        });
        let straight = toggle(
            "redresser",
            tr("Redresser les trajectoires", "Straighten the path"),
            settings.angle_snapping(),
            cx,
            |view, on, _| {
                view.tune(
                    tr("trajectoires droites", "straight path"),
                    None,
                    |settings| {
                        settings.set_angle_snapping(on);
                        Ok(())
                    },
                );
            },
        );
        base.child(line(
            tr("Nombre de vitesses", "Number of speeds"),
            tr(
                "Celles que font défiler les boutons DPI.",
                "Those the DPI buttons go through.",
            ),
            counts,
        ))
        .child(line(
            tr("Couleur de chaque vitesse", "Color of each speed"),
            tr(
                "La souris la montre quand vous en changez.",
                "The mouse shows it when you switch.",
            ),
            [self.drawer_button(
                "couleurs-vitesses",
                tr("Choisir…", "Choose…"),
                Drawer::Stages,
                cx,
            )],
        ))
        .children(self.opened(Drawer::Stages, || {
            let stages = (0..kone::STAGES)
                .filter(|stage| settings.stage_enabled(*stage))
                .map(|stage| {
                    (
                        ("couleur-vitesse", stage),
                        format!("{} DPI", settings.dpi(stage)),
                        Target::Stage(stage),
                    )
                });
            self.color_row(stages, cx)
        }))
        .child(line(
            tr("Réactivité", "Responsiveness"),
            tr(
                "Nombre de mesures par seconde.",
                "Number of readings per second.",
            ),
            rates,
        ))
        .children(self.sensor_lines(cx))
        .child(line(
            tr("Redresser les trajectoires", "Straighten the path"),
            tr(
                "Aide à tracer des lignes droites.",
                "Helps drawing straight lines.",
            ),
            [straight],
        ))
    }

    /// Réglages communs aux cinq profils de la souris.
    fn sensor_lines(&self, cx: &Cx) -> Vec<Div> {
        let Some((_, sensor)) = self.device().sensor else {
            return Vec::new();
        };
        let shared = tr("Pour les cinq profils.", "For all five profiles.");
        let heights = LiftOff::ALL.into_iter().enumerate().map(|(index, item)| {
            chip(
                ("hauteur", index),
                name(item.label()),
                Some(sensor.lift_off == item),
                cx,
                move |view, _, _| {
                    view.edit(tr("hauteur d’arrêt", "lift-off height"), None, |view| {
                        if let Some((_, wanted)) = &mut view.device_mut().sensor {
                            wanted.lift_off = item;
                        }
                        Ok(())
                    });
                },
            )
            .into_any_element()
        });
        let free = self.device().free();
        let calibrating = !free && self.device().plugged;
        vec![
            line(
                tr("Hauteur d’arrêt", "Lift-off height"),
                format!(
                    "{} {shared}",
                    tr(
                        "Quand vous soulevez la souris, elle cesse de suivre.",
                        "The mouse stops tracking when you lift it."
                    )
                ),
                heights,
            ),
            line(
                tr("Calibrer sur mon tapis", "Calibrate on my pad"),
                if calibrating {
                    tr(
                        "Décrivez de grands cercles sur votre tapis, sans soulever la souris. Une minute au plus.",
                        "Move in large circles on your pad, without lifting the mouse. One minute at most.",
                    )
                } else {
                    tr(
                        "Utile si le pointeur décroche sur votre tapis.",
                        "Useful if the pointer skips on your pad.",
                    )
                },
                [button_if(
                    free,
                    "calibrer",
                    tr("Calibrer", "Calibrate"),
                    cx,
                    |view, _, cx| view.calibrate(cx),
                )
                .into_any_element()],
            ),
            line(
                tr("Anti-double-clic", "Double-click guard"),
                format!(
                    "{} {shared}",
                    tr(
                        "Ignore les clics trop rapprochés.",
                        "Ignores clicks that are too close."
                    )
                ),
                [dial(
                    "anti-double",
                    tr("Anti-double-clic", "Double-click guard"),
                    i32::from(sensor.debounce_ms),
                    format!("{} ms", sensor.debounce_ms),
                    range(0, i32::from(DEBOUNCE_MAX), 1),
                    cx,
                    |view, value, _| {
                        view.edit(
                            tr("anti-double-clic", "double-click guard"),
                            Some("anti-double"),
                            |view| {
                                if let Some((_, wanted)) = &mut view.device_mut().sensor {
                                    wanted.debounce_ms = value as u8;
                                }
                                Ok(())
                            },
                        );
                    },
                )],
            ),
        ]
    }

    fn unread(&self) -> &'static str {
        if self.device().plugged {
            tr("Lecture du profil…", "Reading the profile…")
        } else {
            tr(
                "Branchez l’appareil pour voir ces réglages.",
                "Plug in the device to see these settings.",
            )
        }
    }

    // --- Profils ---------------------------------------------------------------------

    fn profiles_group(&self, cx: &Cx) -> Div {
        let device = self.device();
        let ready = self.draft().is_some();
        let free = ready && device.free();
        let copies = (0..5u8).filter(|slot| *slot != device.slot).map(|slot| {
            let loaded = device.slots[usize::from(slot)].draft.is_some();
            button_if(
                ready && loaded,
                ("copier-vers", usize::from(slot)),
                (slot + 1).to_string(),
                cx,
                move |view, _, _| view.copy_to(slot),
            )
            .into_any_element()
        });
        div()
            .child(group(tr("Profils", "Profiles")))
            .child(line(
                tr("Copier ce profil", "Copy this profile"),
                tr("Vers un autre numéro.", "To another number."),
                copies,
            ))
            .child(line(
                tr("Bibliothèque", "Library"),
                tr(
                    "Garder autant de profils que vous voulez sur l’ordinateur.",
                    "Keep as many profiles as you want on the computer.",
                ),
                [self.drawer_button(
                    "bibliotheque",
                    tr("Garder ou charger…", "Keep or load…"),
                    Drawer::Library,
                    cx,
                )],
            ))
            .children(self.opened(Drawer::Library, || self.library_drawer(ready, cx)))
            .child(line(
                tr(
                    "Changer de profil avec un jeu",
                    "Switch profile with a game",
                ),
                tr(
                    "Le profil s’active quand le jeu démarre, puis l’ancien revient.",
                    "The profile starts with the game, then the old one comes back.",
                ),
                [self.drawer_button(
                    "avec-un-jeu",
                    tr("Choisir un jeu…", "Choose a game…"),
                    Drawer::Rules,
                    cx,
                )],
            ))
            .children(self.opened(Drawer::Rules, || self.rules_drawer(cx)))
            .child(line(
                tr("Sauvegarde", "Backup"),
                tr(
                    "Les cinq profils dans un fichier.",
                    "The five profiles in one file.",
                ),
                [
                    button_if(
                        free,
                        "sauvegarder",
                        tr("Sauvegarder…", "Back up…"),
                        cx,
                        |view, _, cx| view.backup(cx),
                    )
                    .into_any_element(),
                    button_if(
                        free,
                        "restaurer",
                        tr("Restaurer…", "Restore…"),
                        cx,
                        |view, _, cx| view.restore(cx),
                    )
                    .into_any_element(),
                ],
            ))
            .child(line(
                tr("Revenir en arrière", "Go back in time"),
                tr(
                    "Une copie est gardée avant chaque série de changements.",
                    "A copy is kept before each series of changes.",
                ),
                [self.drawer_button(
                    "versions",
                    tr("Voir les copies…", "See the copies…"),
                    Drawer::Versions,
                    cx,
                )],
            ))
            .children(self.opened(Drawer::Versions, || self.versions_drawer(ready, cx)))
    }

    fn library_drawer(&self, ready: bool, cx: &Cx) -> AnyElement {
        let items = self.library_profiles.iter().enumerate();
        stack(14.0)
            .children(items.map(|(index, item)| {
                row()
                    .child(div().flex_1().min_w_0().truncate().child(item.name.clone()))
                    .child(button_if(
                        ready,
                        ("charger", index),
                        tr("Charger", "Load"),
                        cx,
                        move |view, _, _| view.load_from_library(index),
                    ))
                    .child(danger(button(
                        ("oublier", index),
                        tr("Supprimer", "Delete"),
                        cx,
                        move |view, _, _| view.delete_profile(index),
                    )))
            }))
            .when(self.library_profiles.is_empty(), |this| {
                this.child(note(tr(
                    "Aucun profil gardé pour l’instant.",
                    "No profile kept yet.",
                )))
            })
            .child(
                wrap()
                    .child(
                        field(
                            self,
                            FieldId::ProfileName,
                            tr("Nom du profil", "Profile name"),
                            tr("Nom de ce profil", "Name of this profile"),
                            true,
                            cx,
                        )
                        .flex_1()
                        .min_w(px(220.0)),
                    )
                    .child(button_if(
                        ready,
                        "garder",
                        tr("Garder celui-ci", "Keep this one"),
                        cx,
                        |view, _, _| view.save_to_library(),
                    )),
            )
            .child(
                wrap()
                    .child(button_if(
                        ready,
                        "importer-profil",
                        tr("Lire un fichier…", "Read a file…"),
                        cx,
                        |view, _, cx| view.import_profile(cx),
                    ))
                    .child(button_if(
                        ready,
                        "exporter-profil",
                        tr("Mettre dans un fichier…", "Save to a file…"),
                        cx,
                        |view, _, cx| view.export_profile(cx),
                    )),
            )
            .into_any_element()
    }

    fn rules_drawer(&self, cx: &Cx) -> AnyElement {
        let model = store::model_slug(self.model);
        let rules = self
            .preferences
            .automatismes
            .iter()
            .enumerate()
            .filter(|(_, rule)| rule.appareil == model)
            .map(|(index, rule)| {
                let label = format!(
                    "{} → {} {}",
                    rule.programme,
                    tr("profil", "profile"),
                    rule.profil
                );
                row()
                    .child(div().flex_1().min_w_0().truncate().child(label))
                    .child(danger(button(
                        ("regle", index),
                        tr("Retirer", "Remove"),
                        cx,
                        move |view, _, _| view.remove_rule(index),
                    )))
            });
        let typed = !self.fields[&FieldId::Program].text.trim().is_empty();
        stack(14.0)
            .children(rules)
            .child(
                wrap()
                    .child(
                        field(
                            self,
                            FieldId::Program,
                            tr("Programme", "Program"),
                            tr(
                                "Nom du programme, par exemple cs2",
                                "Program name, for example cs2",
                            ),
                            true,
                            cx,
                        )
                        .flex_1()
                        .min_w(px(240.0)),
                    )
                    .child(button(
                        "programme-parcourir",
                        tr("Parcourir…", "Browse…"),
                        cx,
                        |view, _, cx| view.browse_program(cx),
                    ))
                    .child(button_if(
                        typed,
                        "regle-ajouter",
                        format!(
                            "{} {}",
                            tr("Associer au profil", "Link to profile"),
                            self.slot() + 1
                        ),
                        cx,
                        |view, _, _| view.add_rule(),
                    )),
            )
            .into_any_element()
    }

    fn versions_drawer(&self, ready: bool, cx: &Cx) -> AnyElement {
        let versions = self
            .store
            .as_ref()
            .map(|store| store.versions(self.model, self.slot()))
            .unwrap_or_default();
        if versions.is_empty() {
            return note(tr(
                "Ce profil n’a pas encore été changé par l’application.",
                "This profile has not been changed by the application yet.",
            ))
            .into_any_element();
        }
        let chips = versions
            .into_iter()
            .take(8)
            .enumerate()
            .map(|(index, (date, path))| {
                let label = local_date(date);
                let name = label.clone();
                button_if(ready, ("version", index), label, cx, move |view, _, _| {
                    view.load_version(name.clone(), &path)
                })
            });
        div()
            .child(
                note(format!(
                    "{} {} {}",
                    tr("Remettre le profil", "Put profile"),
                    self.slot() + 1,
                    tr("comme il était avant le :", "back as it was before:")
                ))
                .mb(px(10.0)),
            )
            .child(wrap().children(chips))
            .into_any_element()
    }

    // --- Frappe et pointeur : réglages de l'ordinateur ------------------------------------

    fn typing_group(&self, cx: &Cx) -> Div {
        let chosen = self.preferences.typing_sound(self.slot());
        let volume = chosen.map_or(60, |(_, volume)| volume);
        let sounds = std::iter::once(None)
            .chain(Sound::TYPING.map(Some))
            .enumerate()
            .map(|(index, sound)| {
                chip(
                    ("son", index),
                    sound.map_or(tr("Aucun", "None"), |sound| name(sound.label())),
                    Some(chosen.map(|(sound, _)| sound) == sound),
                    cx,
                    move |view, _, _| {
                        view.set_typing_sound(sound.map(|sound| (sound, volume)), None);
                        view.try_sound();
                    },
                )
                .into_any_element()
            });
        let follow = tr("Réagir à mes frappes", "React to my typing");
        let silent = (chosen.is_some() && !self.preferences.frappes).then(|| {
            let title = tr(
                "Vous n’entendrez pas ce son en tapant",
                "You will not hear this sound while typing",
            );
            self.follow_block(title, cx).my(px(12.0))
        });
        let events = tr("Sons de profil et de veille", "Profile and sleep sounds");
        let typing = [
            line(
                tr("Son à chaque touche", "Sound on each key"),
                tr(
                    "Joué par l’ordinateur, pour ce profil.",
                    "Played by the computer, for this profile.",
                ),
                sounds,
            ),
            div().children(silent),
            div().children(chosen.map(|(sound, volume)| {
                line(
                    tr("Volume du son", "Sound volume"),
                    "",
                    [
                        button("ecouter", tr("Écouter", "Listen"), cx, |view, _, _| {
                            view.try_sound();
                        })
                        .into_any_element(),
                        dial(
                            "volume",
                            tr("Volume du son", "Sound volume"),
                            i32::from(volume),
                            format!("{volume} %"),
                            range(0, 100, 10),
                            cx,
                            move |view, volume, _| {
                                view.set_typing_sound(Some((sound, volume as u8)), Some("volume"));
                            },
                        ),
                    ],
                )
            })),
            line(
                follow,
                tr(
                    "Pour les sons et les effets à la frappe. Rien n’est enregistré.",
                    "For sounds and typing effects. Nothing is recorded.",
                ),
                [toggle(
                    "suivre",
                    follow,
                    self.preferences.frappes,
                    cx,
                    |view, on, _| {
                        view.edit(tr("suivi des frappes", "typing follow-up"), None, |view| {
                            view.preferences.frappes = on;
                            Ok(())
                        });
                    },
                )],
            ),
        ];
        // Sans l'autorisation, aucun de ces réglages ne marche : une ligne suffit.
        let locked = line(
            tr(
                "Sons de frappe et effets animés",
                "Typing sounds and animated effects",
            ),
            Self::typing_reason(),
            [self.allow_button(Permission::Typing, cx)],
        );
        div()
            .child(group(tr("Frappe", "Typing")))
            .map(|this| {
                if self.unlocked() {
                    this.children(typing)
                } else {
                    this.child(locked)
                }
            })
            .child(line(
                events,
                if cfg!(windows) {
                    tr(
                        "Un son au changement de profil.",
                        "A sound on profile change.",
                    )
                } else {
                    tr(
                        "Un son au changement de profil, à la mise en veille et au réveil.",
                        "A sound on profile change, on sleep and on wake-up.",
                    )
                },
                [toggle(
                    "sons-evenements",
                    events,
                    self.preferences.sons_evenements,
                    cx,
                    |view, on, _| {
                        view.edit(tr("sons de profil", "profile sounds"), None, |view| {
                            view.preferences.sons_evenements = on;
                            Ok(())
                        });
                    },
                )],
            ))
            .children(self.repeat_lines(cx))
    }

    /// Raison pour laquelle les réglages du bureau manquent.
    fn no_desktop(&self) -> Div {
        let reason = self.desktop.missing.clone().map(|text| message(&text));
        line(
            tr(
                "Réglages du bureau indisponibles",
                "Desktop settings unavailable",
            ),
            reason.unwrap_or_else(|| {
                tr(
                    "Ils se règlent ici sous KDE Plasma seulement.",
                    "They can be set here on KDE Plasma only.",
                )
                .into()
            }),
            [],
        )
    }

    fn tune_keyboard(
        &mut self,
        label: &'static str,
        gesture: &'static str,
        change: impl FnOnce(&mut desktop::Keyboard),
    ) {
        self.edit(label, Some(gesture), |view| {
            if let Some((_, wanted)) = &mut view.desktop.keyboard {
                change(wanted);
            }
            Ok(())
        });
    }

    fn repeat_lines(&self, cx: &Cx) -> Vec<Div> {
        let Some((_, now)) = self.desktop.keyboard else {
            return vec![self.no_desktop()];
        };
        let wait = tr("Attente avant répétition", "Delay before repeat");
        let rate = tr("Vitesse de répétition", "Repeat speed");
        let blink = tr("Clignotement du curseur", "Cursor blinking");
        let blinking = match now.blink_ms {
            0 => tr("fixe", "steady").to_string(),
            period => format!("{period} ms"),
        };
        vec![
            line(
                wait,
                tr(
                    "Quand une touche reste enfoncée.",
                    "When a key stays pressed.",
                ),
                [dial(
                    "attente",
                    wait,
                    now.delay_ms as i32,
                    format!("{} ms", now.delay_ms),
                    range(100, 2000, 50),
                    cx,
                    |view, value, _| {
                        view.tune_keyboard(
                            tr("attente avant répétition", "delay before repeat"),
                            "attente",
                            |now| now.delay_ms = value as u32,
                        );
                    },
                )],
            ),
            line(
                rate,
                tr("Pour tous les claviers.", "For every keyboard."),
                [
                    field(
                        self,
                        FieldId::TryTyping,
                        tr("Essai de frappe", "Typing test"),
                        tr("Essayez ici", "Try here"),
                        true,
                        cx,
                    )
                    .w(px(140.0))
                    .into_any_element(),
                    dial(
                        "repetition",
                        rate,
                        now.rate as i32,
                        format!("{} / s", now.rate),
                        range(1, 100, 1),
                        cx,
                        |view, value, _| {
                            view.tune_keyboard(
                                tr("vitesse de répétition", "repeat speed"),
                                "repetition",
                                |now| now.rate = value as u32,
                            );
                        },
                    ),
                ],
            ),
            line(
                blink,
                tr("Dans les zones de texte.", "In text areas."),
                [dial(
                    "curseur",
                    blink,
                    now.blink_ms as i32,
                    blinking,
                    range(0, 2000, 100),
                    cx,
                    |view, value, _| {
                        // Sous 200 ms, le bureau n'accepte que « fixe ».
                        let value = if value == 100 { 200 } else { value };
                        view.tune_keyboard(
                            tr("clignotement du curseur", "cursor blinking"),
                            "curseur",
                            |now| now.blink_ms = value as u32,
                        );
                    },
                )],
            ),
        ]
    }

    fn tune_pointer(
        &mut self,
        label: &'static str,
        gesture: Option<&'static str>,
        change: impl FnOnce(&mut desktop::Pointer),
    ) {
        self.edit(label, gesture, |view| {
            if let Some((_, wanted)) = &mut view.desktop.pointer {
                change(wanted);
            }
            Ok(())
        });
    }

    fn pointer_group(&self, cx: &Cx) -> Div {
        let base = div().child(group(tr("Pointeur", "Pointer")));
        let Some((_, now)) = self.desktop.pointer else {
            return base.child(self.no_desktop());
        };
        let here = tr(
            "Réglage du bureau, pour cette souris.",
            "Desktop setting, for this mouse.",
        );
        let speed = tr("Vitesse du pointeur", "Pointer speed");
        let wheel = tr("Vitesse de la molette", "Wheel speed");
        let double = tr("Délai du double-clic", "Double-click delay");
        let reverse = tr("Inverser le défilement", "Reverse scrolling");
        let boost = tr("Accélération", "Acceleration");
        let left = tr("Souris pour gaucher", "Left-handed mouse");
        base.child(line(
            speed,
            here,
            [dial(
                "pointeur",
                speed,
                now.speed,
                now.speed.to_string(),
                range(-100, 100, 5),
                cx,
                |view, value, _| {
                    view.tune_pointer(
                        tr("vitesse du pointeur", "pointer speed"),
                        Some("pointeur"),
                        |now| now.speed = value,
                    );
                },
            )],
        ))
        .child(line(
            wheel,
            here,
            [dial(
                "vitesse-molette",
                wheel,
                now.scroll as i32,
                format!("{} %", now.scroll),
                range(10, 500, 10),
                cx,
                |view, value, _| {
                    view.tune_pointer(
                        tr("vitesse de la molette", "wheel speed"),
                        Some("vitesse-molette"),
                        |now| now.scroll = value as u32,
                    );
                },
            )],
        ))
        .child(line(
            reverse,
            tr("Comme sur un écran tactile.", "Like on a touch screen."),
            [toggle(
                "inverser",
                reverse,
                now.natural_scroll,
                cx,
                |view, on, _| {
                    view.tune_pointer(tr("sens du défilement", "scroll direction"), None, |now| {
                        now.natural_scroll = on;
                    });
                },
            )],
        ))
        .child(line(
            double,
            tr(
                "Temps laissé entre les deux clics, pour toutes les souris.",
                "Time left between the two clicks, for every mouse.",
            ),
            [dial(
                "double-clic",
                double,
                now.double_click_ms as i32,
                format!("{} ms", now.double_click_ms),
                range(100, 2000, 50),
                cx,
                |view, value, _| {
                    view.tune_pointer(
                        tr("délai du double-clic", "double-click delay"),
                        Some("double-clic"),
                        |now| now.double_click_ms = value as u32,
                    );
                },
            )],
        ))
        .child(line(
            boost,
            tr(
                "Le pointeur va plus loin quand le geste est rapide.",
                "The pointer goes further when the move is fast.",
            ),
            [toggle(
                "acceleration",
                boost,
                now.acceleration,
                cx,
                |view, on, _| {
                    view.tune_pointer(tr("accélération", "acceleration"), None, |now| {
                        now.acceleration = on;
                    });
                },
            )],
        ))
        .child(line(
            left,
            tr("Échange les deux clics.", "Swaps the two clicks."),
            [toggle(
                "gaucher",
                left,
                now.left_handed,
                cx,
                |view, on, _| {
                    view.tune_pointer(
                        tr("souris pour gaucher", "left-handed mouse"),
                        None,
                        |now| {
                            now.left_handed = on;
                        },
                    );
                },
            )],
        ))
    }

    // --- Appareil -----------------------------------------------------------------------------

    fn device_group(&self, cx: &Cx) -> Div {
        let keyboard = self.model == DeviceModel::VulcanPro;
        let free = self.device().free();
        let stay = tr(
            "Continuer fenêtre fermée",
            "Keep going with the window closed",
        );
        let boot = tr(
            "Lancer au démarrage de l’ordinateur",
            "Launch when the computer starts",
        );
        let mut firmware = vec![
            button_if(
                free,
                "verifier",
                tr("Vérifier", "Check"),
                cx,
                |view, _, cx| view.check_firmware(cx),
            )
            .into_any_element(),
        ];
        if !keyboard {
            firmware.push(self.drawer_button(
                "installer",
                tr("Installer…", "Install…"),
                Drawer::Firmware,
                cx,
            ));
        }
        div()
            .child(group(tr("Appareil", "Device")))
            .when(keyboard, |this| this.child(self.layout_line(cx)))
            .child(line(
                stay,
                tr(
                    "Effets animés, sons, jeux et touches « Ouvrir » restent actifs.",
                    "Animated effects, sounds, games and “Open” keys stay active.",
                ),
                [toggle(
                    "arriere-plan",
                    stay,
                    self.preferences.arriere_plan,
                    cx,
                    |view, on, _| {
                        view.edit(
                            tr("travail en arrière-plan", "background work"),
                            None,
                            |view| {
                                view.preferences.arriere_plan = on;
                                Ok(())
                            },
                        );
                    },
                )],
            ))
            .child(line(
                boot,
                tr(
                    "L’application reste en arrière-plan, sans fenêtre.",
                    "The application stays in the background, without a window.",
                ),
                [toggle(
                    "demarrage",
                    boot,
                    self.autostart,
                    cx,
                    |view, on, _| {
                        view.start_with_session(on);
                    },
                )],
            ))
            .children(
                self.listener_log
                    .iter()
                    .map(|text| note(message(text)).pb(px(8.0))),
            )
            .child(line(
                tr("Microprogramme", "Firmware"),
                self.firmware_state(),
                firmware,
            ))
            .children(
                self.opened(Drawer::Firmware, || self.firmware_drawer(cx))
                    .filter(|_| !keyboard),
            )
            .when(!keyboard, |this| {
                this.child(line(
                    tr("Réglages d’usine", "Factory settings"),
                    tr(
                        "Efface les cinq profils, après une copie.",
                        "Erases the five profiles, after a copy.",
                    ),
                    [danger(button_if(
                        free,
                        "usine",
                        tr("Tout remettre à zéro…", "Reset everything…"),
                        cx,
                        |view, window, _| view.toggle_drawer(Drawer::Reset, window),
                    ))
                    .into_any_element()],
                ))
                .children(self.opened(Drawer::Reset, || self.reset_drawer(cx)))
            })
            .children(self.given_access(cx))
    }

    /// Accès déjà donnés à cet appareil, chacun avec de quoi le retirer.
    fn given_access(&self, cx: &Cx) -> Vec<Div> {
        let access = self.access;
        let mut lines = Vec::new();
        // Windows n'a pas d'accès à donner ni à retirer.
        if cfg!(windows) {
            return lines;
        }
        let mut add = |given: bool, permission, title, help| {
            if given {
                let id = ("retirer-acces", permission as usize);
                let label = tr("Retirer l’accès", "Remove access");
                let remove = button(id, label, cx, move |view, _, cx| {
                    view.request(permission, false, cx);
                });
                lines.push(line(title, help, [remove.into_any_element()]));
            }
        };
        if self.model == DeviceModel::VulcanPro {
            add(
                access.lights || access.typing,
                Permission::Typing,
                tr("Accès aux frappes", "Access to typing"),
                tr(
                    "Ouvert à tous les programmes de votre session, pour les effets animés et les sons.",
                    "Open to every program in your session, for animated effects and sounds.",
                ),
            );
        } else {
            add(
                access.buttons,
                Permission::Buttons,
                tr("Accès aux boutons", "Access to buttons"),
                tr(
                    "Ouvert à tous les programmes de votre session, pour les actions « Ouvrir ».",
                    "Open to every program in your session, for the “Open” actions.",
                ),
            );
            add(
                access.update,
                Permission::Update,
                tr("Accès à la mise à jour", "Access to updates"),
                tr(
                    "Inutile une fois le microprogramme installé.",
                    "Not needed once the firmware is installed.",
                ),
            );
        }
        lines
    }

    fn reset_drawer(&self, cx: &Cx) -> AnyElement {
        div()
            .child(note(tr(
                "Les cinq profils de la souris reviendront à leur état d’usine. Une copie complète est gardée avant.",
                "The five mouse profiles will go back to their factory state. A full copy is kept first.",
            )))
            .child(
                // Le refus vient en premier : un double-clic n'efface rien.
                wrap()
                    .mt(px(12.0))
                    .child(button(
                        "usine-non",
                        tr("Garder mes réglages", "Keep my settings"),
                        cx,
                        |view, _, _| view.drawer = None,
                    ))
                    .child(danger(button(
                        "usine-oui",
                        tr("Effacer les cinq profils", "Erase the five profiles"),
                        cx,
                        |view, _, cx| view.factory_reset(cx),
                    ))),
            )
            .into_any_element()
    }

    fn layout_line(&self, cx: &Cx) -> Div {
        let chosen = Layout::from_slug(&self.preferences.disposition);
        let guessed = format!(
            "{} ({})",
            tr("Automatique", "Automatic"),
            name(lang::layout().label())
        );
        let label = chosen.map_or(guessed, |layout| name(layout.label()).into());
        let open = self.popup == Some(Popup::Layouts);
        let list = || {
            let items = std::iter::once(None)
                .chain(Layout::ALL.map(Some))
                .enumerate()
                .map(|(index, layout)| {
                    let label = layout.map_or(tr("Automatique", "Automatic"), |layout| {
                        name(layout.label())
                    });
                    chip(
                        ("disposition", index),
                        label,
                        Some(layout == chosen),
                        cx,
                        move |view, _, _| view.set_layout(layout),
                    )
                    .min_h(px(38.0))
                    .justify_start()
                });
            stack(6.0).w(px(240.0)).children(items).into_any_element()
        };
        let button = button("dispositions", format!("{label}  ▾"), cx, |view, _, _| {
            let popup = Popup::Layouts;
            view.popup = (view.popup != Some(popup)).then_some(popup);
        });
        line(
            tr("Disposition des touches", "Key layout"),
            tr(
                "Devinée d’après le clavier. À changer si le dessin est faux.",
                "Guessed from the keyboard. Change it if the drawing is wrong.",
            ),
            [popover(button, open, open.then(list), cx).into_any_element()],
        )
    }

    fn set_layout(&mut self, layout: Option<Layout>) {
        self.popup = None;
        self.edit(tr("disposition", "layout"), None, |view| {
            view.preferences.disposition = layout.map_or("", Layout::slug).into();
            Ok(())
        });
        self.follow_layout();
    }

    fn firmware_drawer(&self, cx: &Cx) -> AnyElement {
        let t = theme();
        if let Some(flash) = &self.flash {
            let (step, percent) = *live::lock(flash);
            return stack(10.0)
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(format!("{} : {percent} %", name(step))),
                )
                .child(
                    div()
                        .h(px(8.0))
                        .w_full()
                        .rounded_full()
                        .bg(rgb(t.rail))
                        .child(
                            div()
                                .h_full()
                                .rounded_full()
                                .bg(rgb(t.strong))
                                .w(relative(f32::from(percent) / 100.0)),
                        ),
                )
                .child(note(tr(
                    "Ne débranchez pas la souris et laissez cette fenêtre ouverte.",
                    "Do not unplug the mouse and keep this window open.",
                )))
                .into_any_element();
        }
        let choose = button(
            "image",
            tr("Choisir une image…", "Choose an image…"),
            cx,
            |view, _, cx| view.choose_image(cx),
        );
        let Some(image) = &self.image else {
            return stack(12.0)
                .child(note(tr(
                    "« Vérifier » récupère l’image chez Turtle Beach et contrôle son empreinte. Vous pouvez aussi en choisir une déjà téléchargée. Rien ne s’installe sans votre accord.",
                    "“Check” gets the image from Turtle Beach and verifies its fingerprint. You can also choose one you already have. Nothing is installed without your consent.",
                )))
                .child(note(tr(
                    "Si une mise à jour s’est arrêtée en route, laissez la souris seule branchée et relancez l’installation.",
                    "If an update stopped halfway, leave only the mouse plugged in and start the installation again.",
                )))
                .child(row().child(choose))
                .into_any_element();
        };
        let version = image.version;
        stack(12.0)
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format!(
                        "{} {version}",
                        tr("Image officielle, version", "Official image, version")
                    )),
            )
            .child(note(tr(
                "La mémoire de la souris sera effacée puis réécrite. Les cinq profils sont sauvegardés avant. Chaque octet écrit est relu, mais cette application n’a encore jamais fait cette mise à jour sur une vraie souris.",
                "The mouse memory will be erased then written again. The five profiles are backed up first. Every byte written is read back, but this application has never done this update on a real mouse yet.",
            )))
            .child(
                wrap()
                    .child(button(
                        "image-non",
                        tr("Ne rien installer", "Do not install"),
                        cx,
                        |view, _, _| view.image = None,
                    ))
                    .child(danger(button_if(
                        self.access.update,
                        "image-oui",
                        format!(
                            "{} {version}",
                            tr("Installer la version", "Install version")
                        ),
                        cx,
                        |view, _, cx| view.install_image(cx),
                    ))),
            )
            .when(cfg!(windows), |this| {
                this.child(note(tr(
                    "Sous Windows, installez-la avec Swarm II : l’application ne sait le faire que sous Linux.",
                    "On Windows, install it with Swarm II: the application can only do it on Linux.",
                )))
            })
            .when(cfg!(unix) && !self.access.update, |this| {
                this.child(note(tr(
                    "L’application a d’abord besoin d’une autorisation, à retirer ensuite. Sans elle, la souris resterait bloquée en pleine mise à jour.",
                    "The application first needs a permission, to be removed afterwards. Without it, the mouse would stay stuck halfway through the update.",
                )))
                .child(row().child(self.allow_button(Permission::Update, cx)))
            })
            .into_any_element()
    }
}
