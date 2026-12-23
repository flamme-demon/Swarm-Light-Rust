//! Choix de ce que fait une touche ou un bouton.

use gpui::{AnyElement, div, point, prelude::*, px};
use peripheriques_linux::action::{self, Action, CATALOGUE, Group};
use peripheriques_linux::apps::DefaultApp;
use peripheriques_linux::kone::Button;
use peripheriques_linux::link::Result;
use peripheriques_linux::vulcan::{Spot, Zone};
use peripheriques_linux::{keys, vulcan::layout::Layout};

use super::advanced::Drawer;
use super::lang::{action_name, layout, name, playback_name, tr, usage_name};
use super::permission::Permission;
use super::ui::*;
use super::{Bureau, Editor, Page, keyboard, mouse};

/// Touche ou bouton en cours de réglage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Key(Spot),
    Button(Button),
}

impl Place {
    fn kind(self) -> action::Place {
        match self {
            Self::Key(spot) => spot.zone.place(),
            Self::Button(button) => button.place(),
        }
    }

    pub fn default(self) -> Action {
        match self {
            Self::Key(spot) => spot.default_action(),
            Self::Button(button) => button.default_action(),
        }
    }

    fn accepts_macro(self) -> bool {
        match self {
            Self::Key(spot) => spot.can_hold_macro(),
            Self::Button(button) => button.place().accepts_macro(),
        }
    }

    /// Nom du changement, tel que l'en-tête l'annonce.
    fn change_name(self) -> String {
        let title = match self {
            Self::Key(spot) => keyboard::spot_name(spot),
            Self::Button(button) => mouse::button_name(button),
        };
        ["Touche ", "Key ", "Bouton ", "Molette ", "Knob ", "Pouce "]
            .into_iter()
            .find_map(|word| {
                Some(format!(
                    "{}{}",
                    word.to_lowercase(),
                    title.strip_prefix(word)?
                ))
            })
            .unwrap_or(title)
    }

    /// Touche seule : le clavier et la souris n'ont pas le même code.
    pub fn press(self, modifiers: u8, usage: u8) -> Action {
        match self {
            Self::Key(_) if modifiers == 0 => Action::remap(usage),
            _ => Action::hotkey(modifiers, usage),
        }
    }
}

/// Fonctions dont la cible se choisit sur l'ordinateur.
pub const fn needs_target(action: Action) -> bool {
    matches!(action.code(), 0x0b01 | 0x0b05..=0x0b07)
}

/// Une ligne de la liste : ce qu'on lit, puis ce qui se passe.
#[derive(Debug, Clone, PartialEq)]
struct Choice {
    label: String,
    /// Mots de plus pour la recherche.
    hint: &'static str,
    pick: Pick,
    /// L'action en place passe par l'éditeur de cette case.
    current: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pick {
    Set(Action),
    Open(Editor),
    /// Rang dans la liste des applications.
    App(usize),
}

/// Applications montrées parmi les actions trouvées.
const APPS_IN_SEARCH: usize = 6;

const CTRL: u8 = 1;
const PRINT: u8 = 0x46;

/// Les actions les plus utiles, dans l'ordre de l'écran.
fn common(place: Place) -> Vec<Choice> {
    let set = |label: &str, hint, action| Choice {
        label: label.into(),
        hint,
        pick: Pick::Set(action),
        current: false,
    };
    let code = |code: u16| {
        let action = Action::from_code(code);
        let hint = if code == 0x0306 {
            "volume muet mute"
        } else {
            ""
        };
        set(&action_name(action), hint, action)
    };
    let mut list = vec![
        set(tr("Par défaut", "Default"), "", place.default()),
        set(
            tr("Ne rien faire", "Do nothing"),
            "désactiver disable",
            Action::DISABLED,
        ),
        code(0x0307),
        code(0x0308),
        code(0x0306),
        code(0x0304),
        code(0x0303),
        code(0x0302),
        code(0x0b01),
        Choice {
            label: tr("Raccourci clavier…", "Keyboard shortcut…").into(),
            hint: "touche key hotkey",
            pick: Pick::Open(Editor::Shortcut),
            current: false,
        },
    ];
    if place.accepts_macro() {
        list.push(Choice {
            label: tr("Lancer une macro…", "Start a macro…").into(),
            hint: "",
            pick: Pick::Open(Editor::Macro),
            current: false,
        });
    }
    list.push(set(
        tr("Capture d’écran", "Screenshot"),
        "impr print",
        place.press(0, PRINT),
    ));
    if matches!(place, Place::Button(_)) {
        list.push(Choice {
            label: tr("Ralentir tant que je tiens…", "Slow down while held…").into(),
            hint: "dpi visée viser sniper aim",
            pick: Pick::Open(Editor::Aim),
            current: false,
        });
    }
    list
}

/// Raccourcis courants, trouvés par la recherche. La lettre suit la disposition.
fn shortcuts(place: Place, layout: Layout) -> Vec<Choice> {
    [
        (tr("Copier", "Copy"), "c"),
        (tr("Coller", "Paste"), "v"),
        (tr("Couper", "Cut"), "x"),
        (tr("Annuler", "Undo"), "z"),
        (tr("Tout sélectionner", "Select all"), "a"),
        (tr("Enregistrer", "Save"), "s"),
        (tr("Chercher", "Find"), "f"),
    ]
    .into_iter()
    .filter_map(|(label, letter)| {
        Some(Choice {
            label: label.into(),
            hint: "",
            pick: Pick::Set(place.press(CTRL, layout.usage_of(letter)?)),
            current: false,
        })
    })
    .collect()
}

fn accepted(place: Place, group: Group) -> impl Iterator<Item = Choice> {
    CATALOGUE
        .iter()
        .filter(move |entry| entry.group == group && place.kind().accepts(entry))
        .map(|entry| Choice {
            label: name(entry.label).into(),
            hint: "",
            pick: Pick::Set(Action::from_code(entry.code)),
            current: false,
        })
}

/// Actions qui répondent à la recherche, sans doublon.
fn search(place: Place, text: &str) -> Vec<Choice> {
    let wanted = keys::fold(text);
    let mut found: Vec<Choice> = Vec::new();
    let groups = Group::ALL.into_iter().flat_map(|group| {
        let family = keys::fold(name(group.label()));
        let whole = family.contains(&wanted);
        accepted(place, group).map(move |choice| (whole, choice))
    });
    let all = common(place)
        .into_iter()
        .chain(shortcuts(place, layout()))
        .map(|choice| (false, choice))
        .chain(groups);
    for (whole, choice) in all {
        let fits = whole
            || keys::fold(&choice.label).contains(&wanted)
            || keys::fold(choice.hint).contains(&wanted);
        if fits && !found.iter().any(|seen| seen.pick == choice.pick) {
            found.push(choice);
        }
    }
    found
}

impl Bureau {
    /// Touche ou bouton choisi sur le dessin.
    pub fn place(&self) -> Option<Place> {
        self.picked_spot()
            .map(Place::Key)
            .or_else(|| self.picked_button().map(Place::Button))
    }

    pub fn assign(&mut self, place: Place, action: Action) {
        self.edit(place.change_name(), None, |view| match place {
            Place::Key(spot) => view
                .keyboard_mut()
                .map_or(Ok(()), |profile| profile.set_action(spot, action)),
            Place::Button(button) => view
                .mouse_mut()
                .map_or(Ok(()), |profile| profile.set_action(button, action)),
        });
    }

    /// Pose une action et ce qu'elle ouvre.
    pub fn assign_target(&mut self, place: Place, action: Action, target: &str) {
        let (model, slot) = (self.model, self.slot());
        let Some(slug) = self.place_slug() else {
            return;
        };
        self.edit(place.change_name(), None, |view| {
            view.preferences.set_launch(model, slot, &slug, target);
            match place {
                Place::Key(spot) => view
                    .keyboard_mut()
                    .map_or(Ok(()), |profile| profile.set_action(spot, action)),
                Place::Button(button) => view
                    .mouse_mut()
                    .map_or(Ok(()), |profile| profile.set_action(button, action)),
            }
        });
    }

    fn assign_macro(&mut self, place: Place, index: usize) {
        let Some(content) = self
            .library_macros
            .get(index)
            .map(|item| item.content.clone())
        else {
            return;
        };
        self.edit(place.change_name(), None, |view| -> Result<()> {
            match place {
                Place::Key(spot) => view
                    .keyboard_mut()
                    .map_or(Ok(()), |profile| profile.set_macro(spot, content)),
                Place::Button(button) => view
                    .mouse_mut()
                    .map_or(Ok(()), |profile| profile.set_macro(button, content)),
            }
        });
    }

    /// Ce que fait la touche, avec le nom de sa macro ou de son programme.
    pub fn action_label(&self, place: Place, action: Action) -> String {
        if action.is_macro() {
            let content = match place {
                Place::Key(spot) => self.keyboard().and_then(|p| p.macros.get(&spot)),
                Place::Button(button) => self.mouse().and_then(|p| p.macros.get(&button)),
            };
            if let Some(content) = content {
                return format!("Macro « {} »", content.name);
            }
        }
        if needs_target(action) {
            let slug = match place {
                Place::Key(spot) => spot.slug(),
                Place::Button(button) => button.slug(),
            };
            let target = self.preferences.launch(self.model, self.slot(), &slug);
            if let Some(target) = target.filter(|target| !target.trim().is_empty()) {
                return format!("{} {}", tr("Ouvrir", "Open"), self.target_name(target));
            }
        }
        if let Some((app, found, _)) = self.default_app(action) {
            let role = match app {
                DefaultApp::Browser => tr("Navigateur par défaut", "Web browser"),
                DefaultApp::Mail => tr("Messagerie par défaut", "Mail app"),
                DefaultApp::Files => tr("Gestionnaire de fichiers", "File manager"),
                DefaultApp::Calculator => tr("Calculatrice", "Calculator"),
            };
            // Une calculatrice s'appelle souvent « Calculatrice ».
            return if found.is_empty() || found == role {
                role.into()
            } else {
                format!("{role} ({found})")
            };
        }
        action_name(action)
    }

    pub fn action_picker(&self, place: Place, current: Action, cx: &Cx) -> AnyElement {
        if let Place::Key(Spot {
            zone: Zone::Caps, ..
        }) = place
        {
            return caps_choice(place, current, cx);
        }
        let text = self.fields[&FieldId::Search].text.trim().to_string();
        let searching = !text.is_empty();
        let mut list = if searching {
            search(place, &text)
        } else {
            common(place)
        };
        if searching {
            let found = self.matching_apps(&text).into_iter().take(APPS_IN_SEARCH);
            list.extend(found.map(|index| Choice {
                label: format!("{} {}", tr("Ouvrir", "Open"), self.apps[index].name),
                hint: "",
                pick: Pick::App(index),
                current: false,
            }));
        }
        // L'action d'abord : « F4 (par défaut) ». « Navigateur par défaut » le
        // dit déjà.
        let origin = place.default();
        for choice in &mut list {
            match choice.pick {
                Pick::Set(action) if action == origin && !searching => {
                    let label = self.action_label(place, origin);
                    choice.label = if self.default_app(action).is_some() {
                        label
                    } else {
                        format!("{label} {}", tr("(par défaut)", "(default)"))
                    };
                }
                Pick::Set(action) if self.default_app(action).is_some() => {
                    choice.label = self.action_label(place, action);
                }
                _ => {}
            }
        }
        // « Ouvrir Firefox » dit plus que « Ouvrir une application… ».
        if let Some(choice) = list
            .iter_mut()
            .find(|choice| choice.pick == Pick::Set(current) && needs_target(current))
        {
            choice.label = self.action_label(place, current);
        }
        // L'action en place se voit toujours, même hors de la liste courte. Un
        // raccourci, une macro ou une visée prend la case de son éditeur.
        let shown = Pick::Set(current);
        if !searching && !list.iter().any(|choice| choice.pick == shown) {
            let label = self.action_label(place, current);
            let family = Pick::Open(if current.is_macro() {
                Editor::Macro
            } else if current.as_easy_aim().is_some() {
                Editor::Aim
            } else {
                Editor::Shortcut
            });
            let known = current.is_macro()
                || current.as_easy_aim().is_some()
                || current.as_hotkey().is_some();
            match list
                .iter_mut()
                .find(|choice| known && choice.pick == family)
            {
                Some(choice) => {
                    let title = choice.label.trim_end_matches('…');
                    choice.label = if current.as_hotkey().is_some() {
                        format!("{title} : {label}")
                    } else {
                        label
                    };
                    choice.current = true;
                }
                None => list.push(Choice {
                    label,
                    hint: "",
                    pick: shown,
                    current: true,
                }),
            }
        }
        let none = list.is_empty();
        let chips = |id: &'static str, list: Vec<Choice>| {
            wrap().children(list.into_iter().enumerate().map(move |(index, choice)| {
                self.choice_chip((id, index), place, current, choice, cx)
            }))
        };
        let every = self.every_action && !searching;
        let groups = every.then(|| {
            stack(12.0)
                .mt(px(16.0))
                .children(Group::ALL.into_iter().filter_map(|group| {
                    let entries: Vec<Choice> = accepted(place, group).collect();
                    let id = group.label();
                    (!entries.is_empty()).then(|| {
                        div()
                            .child(note(name(group.label())).mb(px(6.0)))
                            .child(chips(id, entries))
                    })
                }))
        });
        div()
            .child(
                field(
                    self,
                    FieldId::Search,
                    tr("Chercher une action", "Search for an action"),
                    tr(
                        "Chercher : volume, copier, ouvrir…",
                        "Search: volume, copy, open…",
                    ),
                    true,
                    cx,
                )
                .max_w(px(460.0))
                .mb(px(12.0)),
            )
            .child(chips("action", list).when(!searching, |this| {
                let label = if self.every_action {
                    tr("Moins d’actions", "Fewer actions")
                } else {
                    tr("Toutes les actions", "All actions")
                };
                this.child(link("toutes-actions", label, cx, |view, _, _| {
                    view.every_action = !view.every_action;
                    if view.every_action {
                        // La liste est longue : le dessin lui laisse la place.
                        view.scroll.set_offset(point(px(0.0), px(-360.0)));
                    }
                }))
            }))
            .when(none, |this| {
                this.child(note(tr(
                    "Aucune action ne correspond.",
                    "No action matches.",
                )))
            })
            .children(
                (needs_target(current) && self.editor.is_none())
                    .then(|| self.target_editor(place, current, cx)),
            )
            .children(self.missing_access(place, current, cx))
            .children(self.editor.map(|editor| match editor {
                Editor::Shortcut => self.shortcut_editor(place, current, cx),
                Editor::Macro => self.macro_choice(place, cx),
                Editor::Aim => self.aim_editor(place, cx),
            }))
            .children(groups)
            .into_any_element()
    }

    fn choice_chip(
        &self,
        id: (&'static str, usize),
        place: Place,
        current: Action,
        choice: Choice,
        cx: &Cx,
    ) -> AnyElement {
        // Une seule case allumée : l'éditeur ouvert, sinon l'action en place.
        let on = match (self.editor, choice.pick) {
            (Some(open), Pick::Open(editor)) => open == editor,
            (Some(_), _) => false,
            (None, Pick::Set(action)) => action == current,
            (None, _) => choice.current,
        };
        let pick = choice.pick;
        chip(
            id,
            choice.label,
            Some(on),
            cx,
            move |view, window, cx| match pick {
                Pick::Set(action) => {
                    view.editor = None;
                    view.set_field(FieldId::Search, String::new());
                    view.assign(place, action);
                    if needs_target(action) {
                        // Une application installée depuis doit y figurer.
                        view.apps_language = "";
                        view.set_field(FieldId::App, String::new());
                        view.scroll.scroll_to_bottom();
                    }
                }
                Pick::Open(editor) => {
                    view.editor = (view.editor != Some(editor)).then_some(editor);
                    view.set_field(FieldId::Search, String::new());
                    view.modifiers = 0;
                    view.by_hand = false;
                    view.capturing = false;
                    if view.editor == Some(Editor::Shortcut) {
                        view.start_capture(window, cx);
                    }
                    view.scroll.scroll_to_bottom();
                }
                Pick::App(index) => {
                    if let Some(id) = view.apps.get(index).map(|app| app.id.clone()) {
                        view.editor = None;
                        view.set_field(FieldId::Search, String::new());
                        view.open_app(place, &id);
                        view.scroll.scroll_to_bottom();
                    }
                }
            },
        )
        .into_any_element()
    }

    /// Certaines actions de la souris passent par l'ordinateur.
    fn missing_access(&self, place: Place, action: Action, cx: &Cx) -> Option<AnyElement> {
        let computer = action.runs_on_computer()
            || matches!(action.code(), 0x0a04 | 0x0a05)
            || self
                .default_app(action)
                .is_some_and(|(_, _, by_desktop)| !by_desktop);
        let refused = self.device().plugged && !self.access.buttons;
        if !(matches!(place, Place::Button(_)) && computer && refused) {
            return None;
        }
        Some(
            callout(
                tr(
                    "Ce bouton ne fait encore rien",
                    "This button does nothing yet",
                ),
                tr(
                    "C’est l’ordinateur qui ouvre les programmes : l’application doit savoir quand vous appuyez. Linux le bloque d’office. Si vous l’autorisez, les autres programmes de votre session pourront aussi lire les touches et raccourcis posés sur la souris.",
                    "Programs are opened by the computer, so the application has to know when you press it. Linux blocks this by default. If you allow it, the other programs in your session can also read the keys and shortcuts placed on the mouse.",
                ),
            )
            .mt(px(16.0))
                .child(row().child(self.allow_button(Permission::Buttons, cx)))
                .into_any_element(),
        )
    }

    /// Grille de toutes les touches connues.
    pub fn key_grid(
        &self,
        id: &'static str,
        selected: u8,
        cx: &Cx,
        set: impl Fn(&mut Self, u8) + Copy + 'static,
    ) -> AnyElement {
        div()
            .id(id)
            .max_h(px(216.0))
            .overflow_y_scroll()
            .child(
                wrap().gap(px(6.0)).p(px(3.0)).children(
                    keys::USAGES
                        .iter()
                        .filter(|(usage, _, _)| !keys::is_modifier(*usage))
                        .map(|(usage, _, _)| {
                            let usage = *usage;
                            chip(
                                (id, usize::from(usage)),
                                usage_name(usage),
                                Some(selected == usage),
                                cx,
                                move |view, _, _| set(view, usage),
                            )
                            .min_h(px(36.0))
                            .min_w(px(40.0))
                            .px(px(10.0))
                            .rounded(px(9.0))
                        }),
                ),
            )
            .into_any_element()
    }

    fn macro_choice(&self, place: Place, cx: &Cx) -> AnyElement {
        let create = link(
            "creer-macro",
            tr("Créer une macro…", "Create a macro…"),
            cx,
            |view, _, _| {
                view.go(Page::Advanced);
                view.new_macro();
                view.drawer = Some(Drawer::Macros);
            },
        );
        let base = div().mt(px(16.0));
        if self.library_macros.is_empty() {
            return base
                .child(note(tr("Aucune macro pour l’instant.", "No macro yet.")))
                .child(row().child(create.px(px(0.0))))
                .into_any_element();
        }
        base.child(note(tr("Quelle macro ?", "Which macro?")).mb(px(8.0)))
            .child(
                wrap()
                    .children(self.library_macros.iter().enumerate().map(|(index, item)| {
                        let label =
                            format!("{}, {}", item.name, playback_name(item.content.playback));
                        button(("poser-macro", index), label, cx, move |view, _, _| {
                            view.assign_macro(place, index);
                        })
                    }))
                    .child(create),
            )
            .into_any_element()
    }

    fn aim_editor(&self, place: Place, cx: &Cx) -> AnyElement {
        let typed = self.fields[&FieldId::AimDpi].text.parse();
        let action = typed.ok().and_then(|dpi| Action::easy_aim(dpi).ok());
        div()
            .mt(px(16.0))
            .child(note(tr(
                "Vitesse du pointeur tant que le bouton est tenu.",
                "Pointer speed while the button is held.",
            )))
            .child(
                row()
                    .mt(px(6.0))
                    .child(
                        field(
                            self,
                            FieldId::AimDpi,
                            tr("Vitesse", "Speed"),
                            "1600",
                            action.is_some(),
                            cx,
                        )
                        .w(px(110.0)),
                    )
                    .child(note("DPI"))
                    .child(button_if(
                        action.is_some(),
                        "poser-dpi",
                        tr("Utiliser", "Use"),
                        cx,
                        move |view, _, _| {
                            if let Some(action) = action {
                                view.assign(place, action);
                            }
                        },
                    )),
            )
            .into_any_element()
    }
}

/// Verr. maj. n'a que deux rôles possibles.
fn caps_choice(place: Place, current: Action, cx: &Cx) -> AnyElement {
    let choices = [
        (
            tr("Easy-Shift[+] (par défaut)", "Easy-Shift[+] (default)"),
            place.default(),
        ),
        (
            tr(
                "Toujours verrouiller les majuscules",
                "Always lock capitals",
            ),
            Action::remap(0x39),
        ),
    ];
    wrap()
        .children(
            choices
                .into_iter()
                .enumerate()
                .map(|(index, (label, action))| {
                    chip(
                        ("verr-maj", index),
                        label,
                        Some(action == current),
                        cx,
                        move |view, _, _| view.assign(place, action),
                    )
                }),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    const BUTTON: Place = Place::Button(Button {
        index: 9,
        shift: false,
    });

    fn key(slug: &str) -> Place {
        Place::Key(Spot::parse(slug).unwrap())
    }

    #[test]
    fn the_usual_words_find_their_action() {
        let labels = |place, text| -> Vec<String> {
            search(place, text).into_iter().map(|c| c.label).collect()
        };
        assert!(labels(BUTTON, "copier").contains(&"Copier".to_string()));
        assert!(labels(BUTTON, "VOLUME").len() >= 3);
        assert!(labels(BUTTON, "multimedia").contains(&"Lecture / pause".to_string()));
        assert!(!labels(BUTTON, "dpi").is_empty());
        assert!(labels(BUTTON, "zzz").is_empty());
        // Une touche de la rangée F n'accepte ni macro ni réglage de vitesse.
        assert!(labels(key("f:F5"), "macro").is_empty());
        assert!(labels(key("m:1"), "macro").len() == 1);
    }

    #[test]
    fn shortcuts_follow_the_layout() {
        let undo = |layout| {
            shortcuts(BUTTON, layout)
                .into_iter()
                .find(|choice| choice.label == "Annuler")
                .map(|choice| choice.pick)
        };
        assert_eq!(
            undo(Layout::French),
            Some(Pick::Set(Action::hotkey(CTRL, 0x1a)))
        );
        assert_eq!(
            undo(Layout::American),
            Some(Pick::Set(Action::hotkey(CTRL, 0x1d)))
        );
    }

    #[test]
    fn every_function_of_the_catalogue_stays_reachable() {
        let mouse: Vec<Choice> = Group::ALL
            .into_iter()
            .flat_map(|group| accepted(BUTTON, group))
            .collect();
        let expected = CATALOGUE
            .iter()
            .filter(|entry| BUTTON.kind().accepts(entry))
            .count();
        assert_eq!(mouse.len(), expected);
        assert!(expected > 90);
    }
}
