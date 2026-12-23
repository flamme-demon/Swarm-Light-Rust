//! Fenêtre de réglage.
//!
//! Chaque changement part tout seul vers l'appareil, un court instant après le
//! dernier geste. L'écriture passe par `profile::amend`, qui relit, sauvegarde,
//! écrit puis vérifie. « Annuler » défait les changements un par un.

mod advanced;
mod assign;
mod colors;
mod english;
mod fields;
mod files;
mod glow;
mod header;
mod icons;
mod keyboard;
mod lang;
mod launch;
mod macros;
mod mouse;
mod other;
mod permission;
mod shortcut;
mod sync;
mod theme;
mod ui;

use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Bounds, Entity, FocusHandle, KeyBinding, KeyDownEvent, KeyUpEvent, Modifiers,
    ModifiersChangedEvent, MouseButton, MouseMoveEvent, Render, Role, ScrollHandle,
    TitlebarOptions, UniformListScrollHandle, Window, WindowAppearance, WindowBounds,
    WindowOptions, actions, div, point, prelude::*, px, relative, rgb, size,
};
use gpui_platform::application;
use peripheriques_linux::catalog::Id;
use peripheriques_linux::kone::{self, Button, Sensor};
use peripheriques_linux::link::Result;
use peripheriques_linux::macros::Macro;
use peripheriques_linux::profile::{self, Profile};
use peripheriques_linux::store::{Preferences, Store, Stored};
use peripheriques_linux::vulcan::keys::KEYS;
use peripheriques_linux::vulcan::{Effect, Spot};
use peripheriques_linux::{
    DeviceModel, DeviceStatus, apps, desktop, firmware, hid, keys, live, sound, swarm, vulcan,
};

use advanced::Drawer;
use colors::Target;
use files::Recording;
use glow::{Glow, Stage};
use lang::{sentence, tr};
use sync::Device;
use theme::theme;
use ui::*;

actions!(bureau, [NextField, PreviousField]);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Standard,
    Advanced,
    /// Le dessin sert à choisir ce que font les touches avec une autre.
    Layer(Layer),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layer {
    Fn,
    Shift,
    Game,
}

/// Ce qui est choisi sur le dessin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    Key(u8),
    /// Une des quatre directions de la molette du clavier.
    Knob(usize),
    Button(usize),
    /// Une lumière d'un modèle simplement reconnu.
    Light(u8),
}

/// Volet flottant ouvert.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Popup {
    Color(Target),
    Layouts,
}

/// Éditeur ouvert sous la liste des actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Editor {
    Shortcut,
    Macro,
    Aim,
}

/// Message sous l'en-tête, jusqu'à ce qu'on le ferme.
struct Band {
    error: bool,
    text: String,
}

/// Interfaces facultatives du clavier ouvertes à cette session.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Access {
    settings: bool,
    lights: bool,
    typing: bool,
    buttons: bool,
    update: bool,
}

#[derive(Default)]
struct Desktop {
    keyboard: Option<(desktop::Keyboard, desktop::Keyboard)>,
    pointer: Option<(desktop::Pointer, desktop::Pointer)>,
    /// Raison pour laquelle ces réglages manquent.
    missing: Option<String>,
    /// Première disposition choisie dans le bureau.
    layout: Option<String>,
    writing: bool,
}

/// Tout ce qu'un changement peut toucher.
#[derive(Debug, Clone, PartialEq)]
struct Snapshot {
    profile: Option<Profile>,
    sensor: Option<Sensor>,
    preferences: Preferences,
    keyboard: Option<desktop::Keyboard>,
    pointer: Option<desktop::Pointer>,
}

/// Changement que « Annuler » peut défaire.
struct Step {
    name: String,
    model: DeviceModel,
    /// Modèle simplement reconnu alors affiché.
    other: Option<Id>,
    /// Profil modifié.
    slot: u8,
    /// Profil alors affiché ; il diffère lors d'une copie.
    shown: u8,
    before: Snapshot,
    after: Snapshot,
}

const STEPS_KEPT: usize = 50;
/// Au-delà de ce silence, un même geste compte pour un nouveau changement.
const GESTURE: Duration = Duration::from_millis(800);

pub struct Bureau {
    root: FocusHandle,
    page: Page,
    model: DeviceModel,
    statuses: Option<[DeviceStatus; 2]>,
    devices: [Device; 2],
    /// Modèles simplement reconnus, branchés en ce moment.
    others: Vec<hid::Found>,
    /// Celui dont la page est ouverte, à la place de `model`.
    other: Option<Id>,
    /// Court message de l'en-tête.
    info: Option<String>,
    band: Option<Band>,
    store: Option<Store>,
    preferences: Preferences,
    saved_preferences: Preferences,
    desktop: Desktop,
    // Changements.
    steps: Vec<Step>,
    gesture: Option<(&'static str, Instant)>,
    touched: Instant,
    closing: bool,
    left: bool,
    // Ce qui est choisi à l'écran.
    pick: Option<Pick>,
    popup: Option<Popup>,
    editor: Option<Editor>,
    every_action: bool,
    every_effect: bool,
    /// L'explication de l'autorisation du clavier est ouverte.
    unlocking: bool,
    /// Le système attend un mot de passe.
    asking: bool,
    /// La prochaine combinaison tapée devient le raccourci.
    capturing: bool,
    /// La dernière touche tapée n'a pas été reconnue.
    unknown_key: bool,
    /// Le raccourci se compose dans la liste des touches.
    by_hand: bool,
    /// Champ libre à la place de la liste des applications.
    other_program: bool,
    apps: Vec<apps::App>,
    /// Nom de chaque application par défaut, et vrai si le bureau l'ouvre.
    default_apps: [(String, bool); 4],
    /// Langue de la liste ; vide pour la relire.
    apps_language: &'static str,
    app_scroll: UniformListScrollHandle,
    drawer: Option<Drawer>,
    focused_field: Option<FieldId>,
    fields: HashMap<FieldId, Field>,
    drag: Option<Drag>,
    hsv: (f32, f32, f32),
    modifiers: u8,
    hits: Vec<(u8, Instant)>,
    clock: Instant,
    /// La fenêtre bat la mesure, voir `stir`.
    stirring: bool,
    glow: Entity<Glow>,
    /// Où se trouve la coque du clavier, si elle est affichée.
    place: glow::Place,
    width: f32,
    scroll: ScrollHandle,
    active_window: bool,
    // Bibliothèque et macros.
    library_profiles: Vec<Stored<Profile>>,
    library_macros: Vec<Stored<Macro>>,
    macro_draft: Macro,
    macro_step: Option<usize>,
    /// Vitesse à laquelle revient le nombre en cours de saisie.
    typed_stage: Option<usize>,
    recording: Option<Recording>,
    /// Jeux trouvés dans un fichier de Swarm, en attente d'un choix.
    games: Vec<swarm::Game>,
    // Services.
    /// La session lance l'application sans fenêtre.
    autostart: bool,
    listener_stop: Arc<AtomicBool>,
    listener: Option<JoinHandle<()>>,
    listener_lines: Arc<Mutex<Vec<String>>>,
    listener_log: Vec<String>,
    lights: Arc<live::Control>,
    access: Access,
    player: Option<sound::Player>,
    // Microprogrammes.
    firmware_note: [Option<String>; 2],
    /// Image choisie, en attente de confirmation.
    image: Option<firmware::Image>,
    /// Étape et pourcentage de la mise à jour en cours.
    flash: Option<Arc<Mutex<(&'static str, u8)>>>,
}

const fn position(model: DeviceModel) -> usize {
    match model {
        DeviceModel::VulcanPro => 0,
        DeviceModel::KoneIi => 1,
    }
}

const TAB: u8 = 0x2b;
const ORDER: [DeviceModel; 2] = [DeviceModel::VulcanPro, DeviceModel::KoneIi];

impl Bureau {
    fn new(window: &mut Window, cx: &mut Cx) -> Self {
        let fields = FieldId::ALL
            .map(|id| {
                let field = Field {
                    focus: cx.focus_handle(),
                    text: String::new(),
                };
                (id, field)
            })
            .into();
        let (store, problem) = match Store::open() {
            Ok(store) => (Some(store), None),
            Err(error) => (None, Some(error)),
        };
        let root = cx.focus_handle();
        window.focus(&root, cx);
        let desk = cx.weak_entity();
        let glow = cx.new(|_| Glow::new(desk));
        let mut view = Self {
            root,
            page: Page::Standard,
            model: DeviceModel::VulcanPro,
            statuses: None,
            devices: Default::default(),
            others: Vec::new(),
            other: None,
            info: None,
            band: None,
            store,
            preferences: Preferences::default(),
            saved_preferences: Preferences::default(),
            desktop: Desktop::default(),
            steps: Vec::new(),
            gesture: None,
            touched: Instant::now(),
            closing: false,
            left: false,
            pick: None,
            popup: None,
            editor: None,
            every_action: false,
            every_effect: false,
            unlocking: false,
            asking: false,
            capturing: false,
            unknown_key: false,
            by_hand: false,
            other_program: false,
            apps: Vec::new(),
            default_apps: Default::default(),
            apps_language: "",
            app_scroll: UniformListScrollHandle::new(),
            drawer: None,
            focused_field: None,
            fields,
            drag: None,
            hsv: (0.0, 0.0, 0.0),
            modifiers: 0,
            hits: Vec::new(),
            clock: Instant::now(),
            stirring: false,
            glow,
            place: glow::Place::default(),
            width: 1280.0,
            scroll: ScrollHandle::new(),
            active_window: true,
            library_profiles: Vec::new(),
            library_macros: Vec::new(),
            macro_draft: Macro::new(""),
            macro_step: None,
            typed_stage: None,
            recording: None,
            games: Vec::new(),
            autostart: false,
            listener_stop: Arc::new(AtomicBool::new(true)),
            listener: None,
            listener_lines: Arc::default(),
            listener_log: Vec::new(),
            lights: Arc::default(),
            access: Access::default(),
            player: None,
            firmware_note: [None, None],
            image: None,
            flash: None,
        };
        view.set_field(FieldId::AimDpi, "1600".into());
        if let Some(error) = problem {
            view.warn(error);
        }
        if let Some(store) = &view.store {
            match store.preferences() {
                Ok(preferences) => {
                    view.saved_preferences = preferences.clone();
                    view.preferences = preferences;
                }
                Err(error) => view.warn(error),
            }
        }
        view.set_look(window);
        view.new_macro();
        view.reload_library();
        view.start_services();
        view.watch(cx);
        view.load_desktop(cx);
        cx.observe_window_appearance(window, |_, _, cx| cx.notify())
            .detach();
        cx.observe_window_activation(window, |view, window, cx| {
            view.active_window = window.is_window_active();
            if view.active_window {
                view.refresh_all(cx);
                // L'aperçu animé s'arrête au second plan.
                view.stir(cx);
            }
        })
        .detach();
        let this = cx.weak_entity();
        window.on_window_should_close(cx, move |_, cx| {
            this.update(cx, |view, cx| {
                cx.notify();
                view.may_close(cx)
            })
            .unwrap_or(true)
        });
        view
    }

    // --- État -----------------------------------------------------------

    fn device(&self) -> &Device {
        &self.devices[position(self.model)]
    }

    fn device_mut(&mut self) -> &mut Device {
        &mut self.devices[position(self.model)]
    }

    fn slot(&self) -> u8 {
        self.device().slot
    }

    fn status(&self, model: DeviceModel) -> Option<&DeviceStatus> {
        self.statuses
            .as_ref()?
            .iter()
            .find(|status| status.model == model && status.is_present())
    }

    fn draft(&self) -> Option<&Profile> {
        let device = self.device();
        device.slots[usize::from(device.slot)].draft.as_ref()
    }

    fn draft_mut(&mut self) -> Option<&mut Profile> {
        let device = self.device_mut();
        device.slots[usize::from(device.slot)].draft.as_mut()
    }

    fn keyboard(&self) -> Option<&vulcan::Profile> {
        self.draft().and_then(Profile::as_vulcan)
    }

    fn keyboard_mut(&mut self) -> Option<&mut vulcan::Profile> {
        self.draft_mut().and_then(Profile::as_vulcan_mut)
    }

    fn mouse(&self) -> Option<&kone::Profile> {
        self.draft().and_then(Profile::as_kone)
    }

    fn mouse_mut(&mut self) -> Option<&mut kone::Profile> {
        self.draft_mut().and_then(Profile::as_kone_mut)
    }

    /// Court message, effacé par le prochain changement.
    fn say(&mut self, text: impl Into<String>) {
        self.info = Some(text.into());
    }

    /// Message qui reste affiché sous l'en-tête.
    fn tell(&mut self, text: impl Into<String>) {
        self.band = Some(Band {
            error: false,
            text: text.into(),
        });
    }

    fn warn(&mut self, error: impl std::fmt::Display) {
        self.band = Some(Band {
            error: true,
            text: sentence(&error.to_string()),
        });
    }

    fn report(&mut self, result: Result<()>, success: impl Into<String>) {
        match result {
            Ok(()) => self.say(success),
            Err(error) => self.warn(error),
        }
    }

    // --- Changements ------------------------------------------------------

    fn snapshot(&self, model: DeviceModel, slot: u8) -> Snapshot {
        let device = &self.devices[position(model)];
        Snapshot {
            profile: device.slots[usize::from(slot)].draft.clone(),
            sensor: device.sensor.map(|(_, wanted)| wanted),
            preferences: self.preferences.clone(),
            keyboard: self.desktop.keyboard.map(|(_, wanted)| wanted),
            pointer: self.desktop.pointer.map(|(_, wanted)| wanted),
        }
    }

    /// Fait un changement sur le profil affiché, le note pour « Annuler » et le
    /// laisse partir. Un même `gesture` prolongé ne compte qu'une fois.
    fn edit(
        &mut self,
        name: impl Into<String>,
        gesture: Option<&'static str>,
        change: impl FnOnce(&mut Self) -> Result<()>,
    ) {
        self.edit_slot(self.slot(), name, gesture, change);
    }

    fn edit_slot(
        &mut self,
        slot: u8,
        name: impl Into<String>,
        gesture: Option<&'static str>,
        change: impl FnOnce(&mut Self) -> Result<()>,
    ) {
        let model = self.model;
        let before = self.snapshot(model, slot);
        if let Err(error) = change(self) {
            return self.warn(error);
        }
        let after = self.snapshot(model, slot);
        if before == after {
            return;
        }
        self.band = None;
        self.info = None;
        self.touched = Instant::now();
        self.devices[position(model)].failed = None;
        let follows = self.gesture.is_some_and(|(last, at)| {
            Some(last) == gesture && (self.drag.is_some() || at.elapsed() < GESTURE)
        });
        self.gesture = gesture.map(|gesture| (gesture, Instant::now()));
        match self.steps.last_mut() {
            Some(last)
                if follows
                    && last.model == model
                    && last.other == self.other
                    && last.slot == slot =>
            {
                last.after = after;
            }
            _ => {
                self.steps.push(Step {
                    name: name.into(),
                    model,
                    other: self.other,
                    slot,
                    shown: self.slot(),
                    before,
                    after,
                });
                let extra = self.steps.len().saturating_sub(STEPS_KEPT);
                self.steps.drain(..extra);
            }
        }
    }

    pub fn end_gesture(&mut self) {
        self.gesture = None;
    }

    fn undo(&mut self) {
        let Some(step) = self.steps.pop() else { return };
        self.end_gesture();
        if self.model != step.model || self.other != step.other {
            self.choose_device(step.model);
            self.other = step
                .other
                .filter(|id| self.others.iter().any(|found| found.model.id == *id));
        }
        self.choose_slot(step.shown);
        let device = &mut self.devices[position(step.model)];
        let draft = &mut device.slots[usize::from(step.slot)].draft;
        if let (Some(before), Some(after), Some(now)) =
            (&step.before.profile, &step.after.profile, &*draft)
        {
            // Ce que l'appareil a changé tout seul depuis reste en place.
            *draft = Some(profile::merge(after, before, now).unwrap_or_else(|_| before.clone()));
        }
        if let (Some((_, wanted)), Some(before)) = (&mut device.sensor, step.before.sensor)
            && step.after.sensor != Some(before)
        {
            *wanted = before;
        }
        device.failed = None;
        let (before, after) = (step.before, step.after);
        if before.preferences != after.preferences {
            self.preferences = Preferences {
                theme: self.preferences.theme.clone(),
                langue: self.preferences.langue.clone(),
                demarrage_demande: self.preferences.demarrage_demande,
                ..before.preferences
            };
        }
        if let (Some((_, wanted)), Some(old)) = (&mut self.desktop.keyboard, before.keyboard)
            && after.keyboard != Some(old)
        {
            *wanted = old;
        }
        if let (Some((_, wanted)), Some(old)) = (&mut self.desktop.pointer, before.pointer)
            && after.pointer != Some(old)
        {
            *wanted = old;
        }
        self.band = None;
        self.touched = Instant::now();
        self.follow_layout();
        self.say(format!("{}{}", tr("Annulé : ", "Undone: "), step.name));
    }

    // --- Navigation -------------------------------------------------------

    fn choose_device(&mut self, model: DeviceModel) {
        let page = match self.page {
            Page::Standard => Page::Standard,
            Page::Advanced | Page::Layer(_) => Page::Advanced,
        };
        self.model = model;
        self.other = None;
        self.go(page);
        self.reload_library();
    }

    fn go(&mut self, page: Page) {
        self.page = page;
        self.info = None;
        self.drawer = None;
        self.recording = None;
        self.select(None);
        self.scroll.set_offset(point(px(0.0), px(0.0)));
    }

    fn select(&mut self, pick: Option<Pick>) {
        self.pick = pick;
        self.popup = None;
        self.editor = None;
        self.every_action = false;
        self.capturing = false;
        self.by_hand = false;
        self.other_program = false;
        self.set_field(FieldId::Search, String::new());
        self.set_field(FieldId::App, String::new());
    }

    /// Montre un profil et le rend actif sur l'appareil.
    fn choose_slot(&mut self, slot: u8) {
        let device = self.device_mut();
        if device.slot == slot {
            return;
        }
        device.slot = slot;
        device.wanted = (device.active != Some(slot)).then_some(slot);
        self.info = None;
        self.select(None);
        self.end_gesture();
    }

    /// Touche réglable qui correspond à ce qui est choisi.
    fn picked_spot(&self) -> Option<Spot> {
        match (self.model, self.pick?) {
            (DeviceModel::VulcanPro, pick) => keyboard::spot(pick, self.page),
            _ => None,
        }
    }

    fn picked_button(&self) -> Option<Button> {
        match self.pick? {
            Pick::Button(index) => Some(Button {
                index,
                shift: self.page == Page::Layer(Layer::Shift),
            }),
            _ => None,
        }
    }

    /// Nom du réglage choisi dans les fichiers de préférences.
    fn place_slug(&self) -> Option<String> {
        self.picked_spot()
            .map(Spot::slug)
            .or_else(|| self.picked_button().map(Button::slug))
    }

    // --- Affichage ----------------------------------------------------------

    /// Thème et langue : choisis ici, ou ceux du bureau.
    fn set_look(&self, window: &Window) {
        theme::set_night(match self.preferences.theme.as_str() {
            "clair" => false,
            "sombre" => true,
            _ => desktop_is_dark(window),
        });
        lang::set_english(match self.preferences.langue.as_str() {
            "fr" => false,
            "en" => true,
            _ => lang::desktop_is_english(),
        });
    }

    /// Vrai quand le dessin du clavier bouge. Les effets à la frappe sont
    /// immobiles tant que personne ne tape.
    fn animated(&self, typed: bool) -> bool {
        if self.other.is_some() {
            return self.other_animated();
        }
        self.page == Page::Standard
            && self.keyboard().is_some_and(|profile| {
                let effect = profile.lighting.effect();
                profile.lighting.level() > 0
                    && effect.is_some_and(|e| e != Effect::Fixed && (typed || !e.follows_typing()))
            })
    }

    fn body(&self, cx: &Cx) -> AnyElement {
        if let Some(found) = self.other() {
            return self.other_page(found, cx);
        }
        match (self.page, self.draft()) {
            (Page::Advanced, _) => self.advanced_page(cx),
            (_, Some(Profile::Vulcan(profile))) => self.keyboard_page(profile, cx),
            (_, Some(Profile::Kone(profile))) => self.mouse_page(profile, cx),
            (_, None) => self.unavailable(cx),
        }
    }

    fn unavailable(&self, cx: &Cx) -> AnyElement {
        let device = self.device();
        let keyboard = self.model == DeviceModel::VulcanPro;
        let unread = &device.slots[usize::from(device.slot)].error;
        let error = device.error.as_ref().or(unread.as_ref());
        let denied = device.plugged && !self.access.settings;
        let text = match (error, device.plugged, &self.statuses) {
            (_, _, None) => tr("Recherche des appareils…", "Looking for devices…").to_string(),
            _ if denied => tr(
                "L’application a besoin d’une autorisation pour régler vos appareils, à donner une fois dans un terminal.",
                "The application needs a permission to change your devices, granted once in a terminal.",
            )
            .into(),
            (Some(error), ..) => error.clone(),
            (_, false, _) if keyboard => tr(
                "Branchez le clavier pour le régler.",
                "Plug in the keyboard to change its settings.",
            )
            .into(),
            (_, false, _) => tr(
                "Branchez la souris pour la régler.",
                "Plug in the mouse to change its settings.",
            )
            .into(),
            _ => tr("Lecture du profil…", "Reading the profile…").into(),
        };
        let icon = if keyboard {
            icons::Icon::Keyboard
        } else {
            icons::Icon::Mouse
        };
        div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(18.0))
            .p(px(28.0))
            .child(icons::glyph(icon, 88.0, theme().scene_muted))
            .child(
                div()
                    .max_w(px(620.0))
                    .text_center()
                    .text_size(px(19.0))
                    .child(text),
            )
            .when(denied, |this| {
                this.child(self.allow_button(permission::Permission::Settings, cx))
            })
            .when(error.is_some() && !denied, |this| {
                this.child(strong(
                    true,
                    "relire",
                    tr("Réessayer", "Try again"),
                    cx,
                    |view, _, cx| {
                        let slot = usize::from(view.slot());
                        view.device_mut().slots[slot].error = None;
                        if view.device().active.is_none() {
                            view.connect(view.model, cx);
                        }
                    },
                ))
            })
            .into_any_element()
    }
}

fn desktop_is_dark(window: &Window) -> bool {
    matches!(
        window.appearance(),
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    )
}

impl Render for Bureau {
    fn render(&mut self, window: &mut Window, cx: &mut Cx) -> impl IntoElement {
        self.width = f32::from(window.viewport_size().width);
        self.set_look(window);
        self.load_apps(cx);
        self.stir(cx);
        self.place.set(None);
        self.refresh_fields(window);
        let t = theme();
        div()
            .id("racine")
            .role(Role::Application)
            .aria_label(tr("Périphériques", "Devices"))
            .track_focus(&self.root)
            .on_action(cx.listener(|view, _: &NextField, window, cx| {
                if !view.takes_tab(false, cx) {
                    window.focus_next(cx);
                }
            }))
            .on_action(cx.listener(|view, _: &PreviousField, window, cx| {
                if !view.takes_tab(true, cx) {
                    window.focus_prev(cx);
                }
            }))
            .on_mouse_move(cx.listener(|view, event: &MouseMoveEvent, _, cx| {
                if let Some(drag) = view.drag.clone() {
                    if event.pressed_button.is_some() {
                        drag.moved(view, event.position.x, cx);
                    } else {
                        view.drag = None;
                        view.end_gesture();
                    }
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|view, _, _, _| {
                    if view.drag.take().is_some() {
                        view.end_gesture();
                    }
                }),
            )
            .on_modifiers_changed(cx.listener(|view, event: &ModifiersChangedEvent, _, cx| {
                if view.recording.is_some() {
                    view.record_modifiers(event.modifiers);
                    cx.notify();
                } else if view.awaits_shortcut() {
                    view.capture_modifiers(event.modifiers);
                    cx.notify();
                }
            }))
            .capture_key_down(cx.listener(Self::key_down))
            .on_key_up(cx.listener(|view, event: &KeyUpEvent, _, cx| {
                if view.recording.is_some()
                    && let Some(usage) = keys::from_window_key(&event.keystroke.key, lang::layout())
                {
                    view.record(usage, false);
                    cx.notify();
                }
            }))
            .size_full()
            .flex()
            .flex_col()
            .font_family(SANS)
            .text_size(px(16.0))
            .line_height(relative(1.4))
            .text_color(rgb(t.scene_ink))
            .child(self.header(cx))
            .children(self.bands(cx))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .id("page")
                            .size_full()
                            .track_scroll(&self.scroll)
                            .overflow_y_scroll()
                            .child(
                                div()
                                    .min_h_full()
                                    .w_full()
                                    .flex()
                                    .flex_col()
                                    .child(self.body(cx)),
                            ),
                    )
                    .child(scroll_mark(self.scroll.clone())),
            )
    }
}

impl Bureau {
    /// Tab passe au champ suivant, sauf quand on enregistre des touches.
    fn takes_tab(&mut self, shift: bool, cx: &mut Cx) -> bool {
        if self.recording.is_some() {
            self.record(TAB, true);
        } else if self.awaits_shortcut() {
            let modifiers = Modifiers {
                shift,
                ..Modifiers::default()
            };
            self.capture_key("tab", None, modifiers);
        } else {
            return false;
        }
        cx.notify();
        true
    }

    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Cx) {
        let usage = || {
            keys::from_window_key(&event.keystroke.key, lang::layout()).filter(|_| !event.is_held)
        };
        if self.recording.is_some() {
            if let Some(usage) = usage() {
                self.record(usage, true);
            }
            cx.stop_propagation();
            cx.notify();
        } else if self.awaits_shortcut() {
            let key = &event.keystroke;
            if !event.is_held {
                self.capture_key(&key.key, key.key_char.as_deref(), key.modifiers);
            }
            cx.stop_propagation();
            cx.notify();
        } else if event.keystroke.key == "escape" && (self.popup.is_some() || self.pick.is_some()) {
            if self.popup.take().is_none() {
                self.select(None);
            }
            cx.stop_propagation();
            cx.notify();
        } else if self.page == Page::Standard
            && self.other.is_none()
            && self.focused_field.is_none()
            && !event.is_held
        {
            // Une frappe dans cette fenêtre anime aussi le dessin.
            let follows = self
                .keyboard()
                .and_then(|profile| profile.lighting.effect());
            if follows.is_some_and(Effect::follows_typing) {
                let usage = usage();
                let key = KEYS.iter().find(|key| Some(key.usage) == usage);
                self.hits.extend(key.map(|key| (key.led, Instant::now())));
                self.stir(cx);
            }
        }
    }
}

impl Drop for Bureau {
    fn drop(&mut self) {
        self.leave();
    }
}

pub fn open() {
    application()
        .with_quit_mode(gpui::QuitMode::LastWindowClosed)
        .run(|cx: &mut App| {
            cx.bind_keys([
                KeyBinding::new("tab", NextField, None),
                KeyBinding::new("shift-tab", PreviousField, None),
            ]);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1280.0), px(880.0)),
                    cx,
                ))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Périphériques".into()),
                    ..Default::default()
                }),
                app_id: Some("peripheriques-linux".into()),
                window_min_size: Some(size(px(720.0), px(520.0))),
                ..Default::default()
            };
            cx.spawn(async move |cx| {
                let opened = cx
                    .open_window(options, |window, cx| {
                        let desk = cx.new(|cx| Bureau::new(window, cx));
                        cx.new(|cx| Stage::new(desk, cx))
                    })
                    .await;
                match opened {
                    Ok(_) => cx.update(|cx| cx.activate(true)),
                    Err(error) => {
                        eprintln!("la fenêtre n’a pas pu s’ouvrir : {error:#}");
                        cx.update(|cx| cx.quit());
                    }
                }
            })
            .detach();
        });
}
