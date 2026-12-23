//! Ce qu'une touche ouvre : une application de la machine, un fichier, un
//! dossier ou un site.

use std::ops::Range;

use gpui::{
    AnyElement, FontWeight, IntoElement, Stateful, div, img, prelude::*, px, rgb, uniform_list,
};
use peripheriques_linux::action::Action;
use peripheriques_linux::apps::{self, App, DefaultApp};
use peripheriques_linux::keys::fold;

use super::Bureau;
use super::assign::Place;
use super::lang::{english, tr};
use super::theme::theme;
use super::ui::*;

pub const OPEN_APP: Action = Action::from_code(0x0b01);
const ROW: f32 = 60.0;

/// Icône de l'application, ou son initiale.
fn picture(app: &App, side: f32) -> AnyElement {
    let t = theme();
    let initial: String = app
        .name
        .chars()
        .take(1)
        .flat_map(char::to_uppercase)
        .collect();
    let letter = move || {
        div()
            .size(px(side))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(8.0))
            .bg(rgb(t.rail))
            .text_color(rgb(t.panel_ink))
            .font_weight(FontWeight::BOLD)
            .child(initial.clone())
            .into_any_element()
    };
    match &app.icon {
        Some(path) => img(path.clone())
            .size(px(side))
            .flex_shrink_0()
            .with_fallback(letter)
            .into_any_element(),
        None => letter(),
    }
}

fn app_tile(index: usize, app: &App, place: Place, chosen: bool, cx: &Cx) -> Stateful<gpui::Div> {
    let id = app.id.clone();
    let t = theme();
    framed(
        ("application", index),
        app.name.clone(),
        chosen,
        cx,
        move |view, _, _| {
            view.open_app(place, &id);
        },
    )
    .h(px(ROW - 8.0))
    .gap(px(12.0))
    .child(picture(app, 32.0))
    .child(
        div()
            .min_w_0()
            .truncate()
            .text_color(rgb(if chosen { t.strong_ink } else { t.panel_ink }))
            .child(app.name.clone()),
    )
}

/// Fin d'un chemin, comme nom à montrer.
fn last_part(path: &str) -> &str {
    let cut = |c| c == '/' || (cfg!(windows) && c == '\\');
    path.rsplit(cut)
        .find(|part| !part.is_empty())
        .unwrap_or(path)
}

impl Bureau {
    /// Lit la liste en arrière-plan : elle demande de parcourir les thèmes d'icônes.
    pub fn load_apps(&mut self, cx: &mut Cx) {
        let language = if english() { "en" } else { "fr" };
        if self.apps_language == language {
            return;
        }
        self.apps_language = language;
        cx.spawn(async move |this, cx| {
            let found = cx
                .background_executor()
                .spawn(async move {
                    let apps = apps::installed(language);
                    let defaults = DefaultApp::ALL.map(|app| {
                        let name = app.choose(&apps).map(|found| found.name.clone());
                        (name.unwrap_or_default(), app.opened_by_desktop())
                    });
                    (apps, defaults)
                })
                .await;
            let _ = this.update(cx, |view, cx| {
                (view.apps, view.default_apps) = found;
                cx.notify();
            });
        })
        .detach();
    }

    /// Nom de l'application par défaut, et vrai si le bureau l'ouvre lui-même.
    pub fn default_app(&self, action: Action) -> Option<(DefaultApp, &str, bool)> {
        let app = DefaultApp::from_action(action)?;
        let rank = DefaultApp::ALL.iter().position(|other| *other == app)?;
        let (name, by_desktop) = &self.default_apps[rank];
        Some((app, name, *by_desktop))
    }

    /// Nom à montrer pour une cible.
    pub fn target_name(&self, target: &str) -> String {
        if apps::is_app(target) {
            let app = self.apps.iter().find(|app| app.id == target);
            return app.map_or_else(
                || {
                    let name = target.trim_end_matches(".desktop").trim_end_matches(".lnk");
                    last_part(name).to_string()
                },
                |app| app.name.clone(),
            );
        }
        last_part(target).to_string()
    }

    /// Applications qui contiennent tous les mots cherchés ; celles dont le nom
    /// commence par le texte viennent d'abord.
    pub fn matching_apps(&self, text: &str) -> Vec<usize> {
        let wanted = fold(text.trim());
        let mut found: Vec<usize> = (0..self.apps.len())
            .filter(|index| {
                let words = &self.apps[*index].words;
                wanted.split_whitespace().all(|word| words.contains(word))
            })
            .collect();
        if !wanted.is_empty() {
            found.sort_by_key(|index| {
                let words = &self.apps[*index].words;
                (
                    !words.starts_with(&wanted),
                    !fold(&self.apps[*index].name).contains(&wanted),
                )
            });
        }
        found
    }

    /// Pose l'action et son application en un seul changement.
    pub fn open_app(&mut self, place: Place, id: &str) {
        self.assign_target(place, OPEN_APP, id);
    }

    fn current_target(&self) -> Option<&str> {
        self.preferences
            .launch(self.model, self.slot(), &self.place_slug()?)
            .filter(|target| !target.trim().is_empty())
    }

    pub fn target_editor(&self, place: Place, action: Action, cx: &Cx) -> AnyElement {
        if action != OPEN_APP {
            return self.path_editor(action, cx);
        }
        let target = self.current_target();
        let typed = target.is_some_and(|target| !apps::is_app(target));
        let other = typed || self.other_program;
        let label = if other {
            tr("Choisir dans la liste", "Choose from the list")
        } else {
            tr("Autre programme ou commande…", "Other program or command…")
        };
        let base = div().mt(px(16.0));
        if other {
            return base
                .child(self.path_editor(action, cx))
                .child(
                    row().child(link("liste-applications", label, cx, move |view, _, _| {
                        view.other_program = false;
                        if typed {
                            view.set_target("");
                        }
                        view.scroll.scroll_to_bottom();
                    })),
                )
                .into_any_element();
        }
        base.child(
            row()
                .gap(px(16.0))
                .child(
                    field(
                        self,
                        FieldId::App,
                        tr("Chercher une application", "Search for an application"),
                        tr("Chercher une application…", "Search for an application…"),
                        true,
                        cx,
                    )
                    .flex_1()
                    .max_w(px(460.0)),
                )
                .child(link("autre-programme", label, cx, |view, _, _| {
                    view.other_program = true;
                    view.scroll.scroll_to_bottom();
                })),
        )
        .child(self.app_list(place, cx))
        .into_any_element()
    }

    fn app_list(&self, place: Place, cx: &Cx) -> AnyElement {
        if self.apps.is_empty() {
            return note(tr(
                "Recherche des applications…",
                "Looking for applications…",
            ))
            .mt(px(14.0))
            .into_any_element();
        }
        let found = self.matching_apps(&self.fields[&FieldId::App].text);
        let columns = ((self.width - 88.0) / 270.0).floor().clamp(1.0, 4.0) as usize;
        let rows = found.len().div_ceil(columns);
        // Hauteur fixe : la page ne bouge pas pendant la recherche. Une demi-ligne
        // dépasse, pour montrer qu'il y en a d'autres.
        let frame = div()
            .relative()
            .mt(px(14.0))
            .h(px((self.apps.len().div_ceil(columns) as f32).min(5.5) * ROW));
        if found.is_empty() {
            return frame
                .child(note(tr(
                    "Aucune application ne correspond.",
                    "No application matches.",
                )))
                .into_any_element();
        }
        let list = uniform_list(
            "applications",
            rows,
            cx.processor(move |view, range: Range<usize>, _, cx| {
                let target = view.current_target().map(str::to_string);
                range
                    .map(|line| {
                        let from = line * columns;
                        let cells = (from..from + columns).map(|cell| {
                            let slot = div().flex_1().min_w_0();
                            match found.get(cell) {
                                Some(index) => {
                                    let app = &view.apps[*index];
                                    let chosen = target.as_deref() == Some(app.id.as_str());
                                    slot.child(app_tile(*index, app, place, chosen, cx))
                                }
                                None => slot,
                            }
                        });
                        div()
                            .w_full()
                            .h(px(ROW))
                            .flex()
                            .gap(px(8.0))
                            .children(cells)
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.app_scroll)
        .size_full();
        let bar = self.app_scroll.0.borrow().base_handle.clone();
        frame
            .pr(px(14.0))
            .child(list)
            .child(scroll_mark(bar))
            .into_any_element()
    }

    /// Champ libre, avec le sélecteur du bureau quand il sert.
    fn path_editor(&self, action: Action, cx: &Cx) -> AnyElement {
        let (label, example, browse) = match action.code() {
            0x0b05 => (
                tr("Fichier à ouvrir", "File to open"),
                if cfg!(windows) {
                    r"C:\…"
                } else {
                    "/home/…"
                },
                Some(false),
            ),
            0x0b06 => (
                tr("Dossier à ouvrir", "Folder to open"),
                if cfg!(windows) {
                    r"C:\…"
                } else {
                    "/home/…"
                },
                Some(true),
            ),
            0x0b07 => (
                tr("Adresse du site", "Website address"),
                tr("https://…", "https://…"),
                None,
            ),
            _ => (
                tr("Programme et ses options", "Program and its options"),
                tr("steam -applaunch 730", "steam -applaunch 730"),
                Some(false),
            ),
        };
        div()
            .mt(px(16.0))
            .child(note(label))
            .child(
                row()
                    .mt(px(6.0))
                    .child(
                        field(self, FieldId::Target, label, example, true, cx)
                            .flex_1()
                            .max_w(px(460.0)),
                    )
                    .children(browse.map(|folder| {
                        let browse = tr("Parcourir…", "Browse…");
                        button("cible-parcourir", browse, cx, move |view, _, cx| {
                            view.browse_target(folder, cx);
                        })
                    })),
            )
            .into_any_element()
    }
}
