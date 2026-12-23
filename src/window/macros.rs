//! Volet des macros : bibliothèque, enregistrement et retouches.

use gpui::{AnyElement, Role, SharedString, Window, div, prelude::*, px, rgb};
use peripheriques_linux::action::Playback;

use super::Bureau;
use super::lang::{playback_name, tr, usage_name};
use super::theme::theme;
use super::ui::*;

impl Bureau {
    pub fn macros_drawer(&self, cx: &Cx) -> AnyElement {
        stack(16.0)
            .children(self.swarm_games(cx))
            .child(self.macro_list(cx))
            .child(self.macro_editor(cx))
            .into_any_element()
    }

    /// Jeux trouvés dans le fichier de Swarm qui vient d'être ouvert.
    fn swarm_games(&self, cx: &Cx) -> Option<AnyElement> {
        if self.games.is_empty() {
            return None;
        }
        let games = self.games.iter().enumerate().map(|(index, game)| {
            let label = format!("{} ({})", game.name, game.macros.len());
            button(("jeu", index), label, cx, move |view, _, _| {
                view.import_game(index);
            })
        });
        Some(
            div()
                .child(
                    note(tr(
                        "Macros de Swarm : choisissez les jeux à ajouter.",
                        "Swarm macros: choose the games to add.",
                    ))
                    .mb(px(8.0)),
                )
                .child(wrap().children(games).child(strong(
                    true,
                    "jeux-fermer",
                    tr("Terminé", "Done"),
                    cx,
                    |view, _, _| view.games.clear(),
                )))
                .into_any_element(),
        )
    }

    fn macro_list(&self, cx: &Cx) -> AnyElement {
        let draft = &self.macro_draft;
        let items = self.library_macros.iter().enumerate().map(|(index, item)| {
            let content = &item.content;
            let label = if content.group.is_empty() {
                item.name.clone()
            } else {
                format!("{} : {}", content.group, item.name)
            };
            let open = item.name == draft.name && content.group == draft.group;
            chip(
                ("macro", index),
                label,
                Some(open),
                cx,
                move |view, _, _| {
                    if let Some(item) = view.library_macros.get(index) {
                        let content = item.content.clone();
                        view.edit_macro(content);
                    }
                },
            )
        });
        wrap()
            .children(items)
            .child(button(
                "macro-neuve",
                tr("Nouvelle macro", "New macro"),
                cx,
                |view, _, _| view.new_macro(),
            ))
            .into_any_element()
    }

    fn macro_editor(&self, cx: &Cx) -> AnyElement {
        let draft = &self.macro_draft;
        let playbacks = [
            (
                Playback::Times(self.macro_count()),
                tr("Un nombre de fois", "A number of times"),
            ),
            (
                Playback::WhileHeld,
                tr("Tant que la touche est tenue", "While the key is held"),
            ),
            (
                Playback::Toggle,
                tr(
                    "En boucle jusqu’au prochain appui",
                    "Looping until the next press",
                ),
            ),
        ];
        let playbacks = playbacks
            .into_iter()
            .enumerate()
            .map(|(index, (playback, label))| {
                let same =
                    std::mem::discriminant(&playback) == std::mem::discriminant(&draft.playback);
                chip(
                    ("lecture", index),
                    label,
                    Some(same),
                    cx,
                    move |view, _, _| view.macro_draft.playback = playback,
                )
            });
        let named = |label: &'static str, id| {
            div()
                .flex_1()
                .min_w(px(180.0))
                .child(note(label).mb(px(4.0)))
                .child(field(self, id, label, "", true, cx))
        };
        stack(14.0)
            .child(
                row()
                    .gap(px(14.0))
                    .child(named(tr("Nom", "Name"), FieldId::MacroName))
                    .child(named(tr("Groupe", "Group"), FieldId::MacroGroup)),
            )
            .child(wrap().children(playbacks).when(
                matches!(draft.playback, Playback::Times(_)),
                |this| {
                    this.child(
                        field(
                            self,
                            FieldId::MacroCount,
                            tr("Nombre de fois", "Number of times"),
                            "1",
                            true,
                            cx,
                        )
                        .w(px(76.0)),
                    )
                },
            ))
            .child(self.record_line(cx))
            .child(self.macro_steps(cx))
            .children(self.step_line(cx))
            .child(note(tr(
                "Ou ajoutez une touche à la fin :",
                "Or add a key at the end:",
            )))
            .child(self.key_grid("macro-touche", 0, cx, |view, usage| {
                let wait = if view.macro_draft.events.is_empty() {
                    0
                } else {
                    50
                };
                view.macro_draft.tap(usage, wait);
            }))
            .child(self.macro_buttons(cx))
            .into_any_element()
    }

    fn record_line(&self, cx: &Cx) -> AnyElement {
        let recording = self.recording.is_some();
        let label = if recording {
            tr("Arrêter", "Stop")
        } else {
            tr("Enregistrer mes frappes", "Record my typing")
        };
        let toggle = |view: &mut Self, window: &mut Window, cx: &mut Cx| {
            view.toggle_recording(window, cx);
        };
        let id = "enregistrer-frappe";
        wrap()
            .gap(px(14.0))
            .child(if recording {
                danger(button(id, label, cx, toggle))
            } else {
                strong(true, id, label, cx, toggle)
            })
            .child(note(if recording {
                tr(
                    "Tapez dans cette fenêtre. Rien n’est lu ailleurs.",
                    "Type in this window. Nothing is read elsewhere.",
                )
            } else {
                tr(
                    "Seules les frappes faites dans cette fenêtre comptent.",
                    "Only what you type in this window counts.",
                )
            }))
            .into_any_element()
    }

    fn macro_steps(&self, cx: &Cx) -> AnyElement {
        let t = theme();
        let steps = self.macro_draft.events.iter().enumerate();
        wrap()
            .gap(px(6.0))
            .children(steps.map(|(index, event)| {
                let on = self.macro_step == Some(index);
                let key = format!(
                    "{} {}",
                    if event.pressed { "↓" } else { "↑" },
                    usage_name(event.usage)
                );
                control(
                    ("pas", index),
                    Role::Button,
                    SharedString::from(format!("{key}, {} ms", event.delay_ms)),
                )
                .h(px(36.0))
                .px(px(10.0))
                .rounded(px(9.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .cursor_pointer()
                .bg(rgb(if on { t.strong } else { t.chip }))
                .text_color(rgb(if on { t.strong_ink } else { t.panel_ink }))
                .on_click(cx.listener(move |view, _, _, cx| {
                    view.macro_step = (view.macro_step != Some(index)).then_some(index);
                    view.fill_macro_fields();
                    cx.notify();
                }))
                .child(
                    div()
                        .text_size(px(14.0))
                        .text_color(rgb(if on { t.strong_ink } else { t.panel_muted }))
                        .child(format!("{} ms", event.delay_ms)),
                )
                .child(key)
            }))
            .into_any_element()
    }

    /// Retouche de l'étape choisie.
    fn step_line(&self, cx: &Cx) -> Option<AnyElement> {
        let index = self
            .macro_step
            .filter(|index| *index < self.macro_draft.events.len())?;
        Some(
            wrap()
                .child(note(tr(
                    "Attente avant cette étape",
                    "Wait before this step",
                )))
                .child(
                    field(
                        self,
                        FieldId::MacroDelay,
                        tr("Attente en millisecondes", "Wait in milliseconds"),
                        "0",
                        true,
                        cx,
                    )
                    .w(px(96.0)),
                )
                .child(note("ms"))
                .child(danger(button(
                    "pas-supprimer",
                    tr("Retirer la touche", "Remove the key"),
                    cx,
                    move |view, _, _| view.remove_macro_key(index),
                )))
                .into_any_element(),
        )
    }

    fn macro_buttons(&self, cx: &Cx) -> AnyElement {
        let draft = &self.macro_draft;
        let problem = self.macro_problem();
        let ready = problem.is_none();
        let summary = problem.unwrap_or_else(|| {
            format!(
                "{} {}, {} ms, {}",
                draft.events.len(),
                tr("étapes", "steps"),
                draft.duration_ms(),
                playback_name(draft.playback)
            )
        });
        wrap()
            .child(note(summary).flex_1().min_w(px(200.0)))
            .when(self.saved_macro().is_some(), |this| {
                this.child(danger(button(
                    "macro-supprimer",
                    tr("Supprimer", "Delete"),
                    cx,
                    |view, _, _| view.delete_macro(),
                )))
            })
            .child(button_if(
                ready,
                "macro-exporter",
                tr("Exporter…", "Export…"),
                cx,
                |view, _, cx| view.export_macro(cx),
            ))
            .child(strong(
                ready,
                "macro-garder",
                tr("Garder la macro", "Keep the macro"),
                cx,
                |view, _, _| view.save_macro(),
            ))
            .into_any_element()
    }
}
