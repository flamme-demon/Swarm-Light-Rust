//! Échanges avec les appareils, le bureau et les services.
//!
//! Un seul échange à la fois par appareil. Les réglages partent d'eux-mêmes
//! après un court silence ; un échec arrête l'envoi jusqu'à une nouvelle
//! demande, et rien n'est rejoué après un débranchement.

use std::collections::VecDeque;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use peripheriques_linux::firmware::Bus as _;
use peripheriques_linux::kone::{self, Sensor};
use peripheriques_linux::link::{self, DENIED, Error, Result};
use peripheriques_linux::profile::{self, Profile};
use peripheriques_linux::vulcan::layout::{self, Layout};
use peripheriques_linux::{
    DeviceModel, DeviceStatus, ambience, autostart, desktop, effects, hid, listener, live, system,
};

use super::lang::{self, message, sentence, tr};
use super::ui::Cx;
use super::{Access, Bureau, ORDER, Page, position};

/// Silence attendu avant d'envoyer un réglage.
const QUIET: Duration = Duration::from_millis(220);
/// Rythme de la fenêtre tant que quelque chose bouge ou attend.
const BEAT: Duration = Duration::from_millis(50);
/// Rythme des coups d'œil aux branchements.
const LOOK: Duration = Duration::from_secs(3);
/// Un coup d'œil sur quatre relit les appareils, même s'ils n'ont rien annoncé.
const CHECK: u32 = 4;

#[derive(Default)]
pub struct Slot {
    /// Dernier état lu dans l'appareil.
    pub saved: Option<Profile>,
    /// État affiché, avec les changements pas encore envoyés.
    pub draft: Option<Profile>,
    /// Raison pour laquelle ce profil n'a pas pu être lu.
    pub error: Option<String>,
}

impl Slot {
    pub fn pending(&self) -> bool {
        match (&self.saved, &self.draft) {
            (Some(saved), Some(draft)) => !saved.has_same_settings(draft),
            _ => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Work {
    #[default]
    Idle,
    /// Lecture de fond, sans rien annoncer.
    Quiet,
    /// Relecture de contrôle : l'écran ne change que si l'appareil a changé.
    Checking,
    Sending,
    /// Opération longue, nommée dans l'en-tête.
    Named(&'static str),
}

type Job = Box<dyn FnOnce(&mut Bureau, &mut Cx)>;

#[derive(Default)]
pub struct Device {
    pub slot: u8,
    pub active: Option<u8>,
    /// Profil à activer.
    pub wanted: Option<u8>,
    pub slots: [Slot; 5],
    /// Réglages communs de la souris : lus, puis voulus.
    pub sensor: Option<(Sensor, Sensor)>,
    /// Pays annoncé par le clavier.
    region: Option<u8>,
    pub work: Work,
    queue: VecDeque<Job>,
    /// Raison pour laquelle les réglages n'ont pas pu être lus.
    pub error: Option<String>,
    /// Raison pour laquelle le dernier envoi a échoué.
    pub failed: Option<String>,
    pub plugged: bool,
}

impl Device {
    pub fn pending(&self) -> bool {
        self.slots.iter().any(Slot::pending)
            || self.sensor.is_some_and(|(read, wanted)| read != wanted)
    }

    /// Vrai si une nouvelle opération peut commencer.
    pub fn free(&self) -> bool {
        self.plugged && self.queue.is_empty() && !matches!(self.work, Work::Named(_))
    }
}

impl Bureau {
    // --- Échanges -----------------------------------------------------------

    /// Exécute `job` hors du fil d'affichage.
    fn exchange<T: Send + 'static>(
        &mut self,
        model: DeviceModel,
        work: Work,
        cx: &mut Cx,
        job: impl FnOnce() -> Result<T> + Send + 'static,
        done: impl FnOnce(&mut Self, Result<T>, &mut Cx) + 'static,
    ) {
        self.devices[position(model)].work = work;
        let task = cx.background_executor().spawn(async move { job() });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |view, cx| {
                view.devices[position(model)].work = Work::Idle;
                done(view, result, cx);
                view.pump(cx);
                view.stir(cx);
                if work != Work::Checking {
                    cx.notify();
                }
            });
        })
        .detach();
        if work != Work::Checking {
            cx.notify();
        }
    }

    /// Opération demandée d'un clic : elle attend son tour, après les réglages
    /// en route.
    pub fn run<T: Send + 'static>(
        &mut self,
        label: &'static str,
        cx: &mut Cx,
        job: impl FnOnce() -> Result<T> + Send + 'static,
        done: impl FnOnce(&mut Self, T, &mut Cx) + 'static,
    ) {
        let model = self.model;
        self.band = None;
        self.devices[position(model)]
            .queue
            .push_back(Box::new(move |view, cx| {
                view.exchange(model, Work::Named(label), cx, job, |view, result, cx| {
                    view.flash = None;
                    match result {
                        Ok(value) => done(view, value, cx),
                        Err(error) => view.warn(error),
                    }
                });
            }));
        self.pump(cx);
    }

    /// Lance le prochain échange utile de chaque appareil.
    pub fn pump(&mut self, cx: &mut Cx) {
        let quiet = self.closing || self.touched.elapsed() >= QUIET;
        if quiet {
            self.save_preferences();
            self.send_desktop(cx);
        }
        for model in ORDER {
            let device = &self.devices[position(model)];
            if device.work != Work::Idle || !device.plugged {
                continue;
            }
            let urgent = device.wanted.is_some() || !device.queue.is_empty();
            if device.failed.is_none() && device.pending() {
                if quiet || urgent {
                    self.send(model, cx);
                }
                continue;
            }
            if let Some(slot) = device.wanted {
                self.activate(model, slot, cx);
            } else if let Some(job) = self.devices[position(model)].queue.pop_front() {
                job(self, cx);
            } else if quiet && !self.closing {
                self.read_missing(model, cx);
            }
        }
        if self.closing && !self.unsent() {
            self.leave();
            cx.quit();
        }
    }

    fn send(&mut self, model: DeviceModel, cx: &mut Cx) {
        let device = &self.devices[position(model)];
        if let Some((read, wanted)) = device.sensor.filter(|(read, wanted)| read != wanted) {
            debug_assert_ne!(read, wanted);
            return self.exchange(
                model,
                Work::Sending,
                cx,
                move || kone::write_sensor(&mut hid::open(model)?, wanted),
                move |view, result, _| match result {
                    Ok(now) => {
                        if let Some((read, next)) = &mut view.devices[position(model)].sensor {
                            *read = now;
                            if *next == wanted {
                                *next = now;
                            }
                        }
                    }
                    Err(error) => view.failed(model, &error),
                },
            );
        }
        let Some(slot) = device.slots.iter().position(Slot::pending) else {
            return;
        };
        let entry = &device.slots[slot];
        let (Some(base), Some(wanted)) = (entry.saved.clone(), entry.draft.clone()) else {
            return;
        };
        let Some(store) = self.store.clone() else {
            let error = Error::File(message("dossier personnel introuvable"));
            return self.failed(model, &error);
        };
        let sent = wanted.clone();
        self.exchange(
            model,
            Work::Sending,
            cx,
            move || {
                let mut port = hid::open(model)?;
                let slot = slot as u8;
                profile::amend(&mut port, slot, &base, &wanted, |before| {
                    store.backup_slot(slot, before)
                })
            },
            move |view, result, _| match result {
                Ok(now) => {
                    let entry = &mut view.devices[position(model)].slots[slot];
                    settle(entry, &sent, now);
                    view.lights.nudge();
                }
                Err(error) => view.failed(model, &error),
            },
        );
    }

    fn activate(&mut self, model: DeviceModel, slot: u8, cx: &mut Cx) {
        self.exchange(
            model,
            Work::Quiet,
            cx,
            move || link::write_active(&mut hid::open(model)?, slot),
            move |view, result, _| {
                let device = &mut view.devices[position(model)];
                // Un autre profil a pu être demandé pendant l'échange.
                if device.wanted == Some(slot) {
                    device.wanted = None;
                }
                match result {
                    Ok(()) => {
                        device.active = Some(slot);
                        if model == DeviceModel::VulcanPro {
                            view.lights.activate(slot);
                        }
                    }
                    Err(Error::Disconnected(_)) => view.lose(model),
                    Err(error) => {
                        device.wanted = None;
                        device.slot = device.active.unwrap_or(device.slot);
                        view.warn(error);
                    }
                }
            },
        );
    }

    /// Lit d'avance les profils pas encore vus, un par un.
    fn read_missing(&mut self, model: DeviceModel, cx: &mut Cx) {
        let device = &self.devices[position(model)];
        if device.active.is_none() {
            return;
        }
        let missing = |slot: &usize| {
            let entry = &device.slots[*slot];
            entry.saved.is_none() && entry.error.is_none()
        };
        // Le profil affiché passe avant les autres.
        let Some(slot) = std::iter::once(usize::from(device.slot))
            .chain(0..5)
            .find(missing)
        else {
            return;
        };
        self.exchange(
            model,
            Work::Quiet,
            cx,
            move || Profile::read(&mut hid::open(model)?, model, slot as u8),
            move |view, result, _| {
                let device = &mut view.devices[position(model)];
                match result {
                    Ok(profile) => refresh(&mut device.slots[slot], profile),
                    Err(Error::Disconnected(_)) => view.lose(model),
                    Err(error) => device.slots[slot].error = Some(sentence(&error.to_string())),
                }
            },
        );
    }

    /// Un envoi n'a pas abouti : le brouillon reste, rien ne repart tout seul.
    fn failed(&mut self, model: DeviceModel, error: &Error) {
        if matches!(error, Error::Disconnected(_) | Error::NotFound(_)) {
            return self.lose(model);
        }
        self.closing = false;
        self.devices[position(model)].failed = Some(sentence(&error.to_string()));
    }

    pub fn retry(&mut self, model: DeviceModel, cx: &mut Cx) {
        self.devices[position(model)].failed = None;
        self.pump(cx);
    }

    /// Revient à ce que l'appareil contient.
    pub fn give_up(&mut self, model: DeviceModel) {
        let device = &mut self.devices[position(model)];
        device.failed = None;
        for slot in &mut device.slots {
            slot.draft.clone_from(&slot.saved);
        }
        if let Some((read, wanted)) = &mut device.sensor {
            *wanted = *read;
        }
        self.steps.retain(|step| step.model != model);
    }

    /// Oublie tout ce qu'on savait d'un appareil débranché.
    fn lose(&mut self, model: DeviceModel) {
        let device = &mut self.devices[position(model)];
        let lost = device.pending();
        *device = Device {
            slot: device.slot,
            work: device.work,
            ..Device::default()
        };
        let last = self
            .steps
            .iter()
            .rev()
            .find(|step| step.model == model)
            .map(|step| step.name.clone());
        self.steps.retain(|step| step.model != model);
        if self.model == model {
            self.select(None);
            if matches!(self.page, Page::Layer(_)) {
                self.page = Page::Advanced;
            }
        }
        if let Some(name) = last.filter(|_| lost) {
            self.warn(format!(
                "{} {name}",
                tr(
                    "Débranché avant la fin de l’envoi. Changement perdu :",
                    "Unplugged before everything was sent. Lost change:"
                )
            ));
        }
    }

    // --- Suivi --------------------------------------------------------------

    /// Repère branchements et changements faits sur l'appareil lui-même.
    pub fn watch(&mut self, cx: &mut Cx) {
        let lights = Arc::clone(&self.lights);
        cx.spawn(async move |this, cx| {
            let mut pass = 0u32;
            let mut news = true;
            loop {
                let (scanned, access, others) = cx
                    .background_executor()
                    .spawn(async {
                        let scanned = hid::scan();
                        let access = scanned.as_ref().map(Access::check).unwrap_or_default();
                        (scanned, access, hid::others())
                    })
                    .await;
                let alive = this.update(cx, |view, cx| {
                    let lines = Arc::clone(&view.listener_lines);
                    view.listener_log.append(&mut live::lock(&lines));
                    let extra = view.listener_log.len().saturating_sub(3);
                    view.listener_log.drain(..extra);
                    let changed = view.others != others
                        || view.access != access
                        || !scanned
                            .as_ref()
                            .is_ok_and(|now| view.statuses == Some(*now));
                    view.access = access;
                    view.others = others;
                    match scanned {
                        Ok(statuses) => {
                            view.inventory(statuses, news || pass.is_multiple_of(CHECK), cx);
                        }
                        Err(error) => view.warn(error),
                    }
                    if changed || news {
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    return;
                }
                pass = pass.wrapping_add(1);
                news = lights.news(cx.background_executor().timer(LOOK)).await;
            }
        })
        .detach();
    }

    /// Bat la mesure tant que quelque chose bouge ou attend de partir. Le reste
    /// du temps, la fenêtre dort.
    pub fn stir(&mut self, cx: &mut Cx) {
        if std::mem::replace(&mut self.stirring, true) {
            return;
        }
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(BEAT).await;
                if !this.update(cx, Self::beat).unwrap_or(false) {
                    return;
                }
            }
        })
        .detach();
    }

    /// Vrai s'il faudra recommencer.
    fn beat(&mut self, cx: &mut Cx) -> bool {
        // La dernière frappe s'efface encore une fois à l'écran.
        let typed = !self.hits.is_empty();
        let lasting = self.keyboard().map_or(Duration::ZERO, |profile| {
            effects::lasting(&profile.lighting)
        });
        self.hits.retain(|(_, at)| at.elapsed() < lasting);
        self.pump(cx);
        let moving = self.active_window && self.animated(typed);
        if self.flash.is_some() {
            cx.notify();
        } else if moving {
            self.glow.update(cx, |_, cx| cx.notify());
        }
        let missing = self.devices.iter().any(|device| {
            let unread = |slot: &Slot| slot.saved.is_none() && slot.error.is_none();
            device.plugged && device.active.is_some() && device.slots.iter().any(unread)
        });
        self.stirring = moving
            || missing
            || self.closing
            || self.flash.is_some()
            || !self.hits.is_empty()
            || self.touched.elapsed() < QUIET
            || self.unsent();
        self.stirring
    }

    /// `check` : relire aussi les appareils déjà connus.
    fn inventory(&mut self, statuses: [DeviceStatus; 2], check: bool, cx: &mut Cx) {
        let first = self.statuses.replace(statuses).is_none();
        for status in statuses {
            let model = status.model;
            let was = self.devices[position(model)].plugged;
            match (was, status.is_present()) {
                (false, true) => self.connect(model, cx),
                (true, false) => self.lose(model),
                (true, true) => {
                    let device = &self.devices[position(model)];
                    if device.active.is_none() && device.error.is_none() {
                        self.connect(model, cx);
                    } else if check || !self.speaks(model) {
                        self.refresh(model, cx);
                    }
                }
                (false, false) => {}
            }
        }
        // Une souris seule n'a pas à être cherchée derrière l'onglet du clavier.
        let present = |model| self.devices[position(model)].plugged;
        let (keyboard, mouse) = (
            present(DeviceModel::VulcanPro),
            present(DeviceModel::KoneIi),
        );
        if first && !keyboard && mouse {
            self.choose_device(DeviceModel::KoneIi);
        }
        // Même chose pour un modèle simplement reconnu, branché seul.
        let other = self.others.first().map(|found| found.model.id);
        if let Some(id) = other.filter(|_| first && !keyboard && !mouse) {
            self.choose_other(id);
        }
        if self.other.is_some() && self.other().is_none() {
            self.choose_device(self.model);
        }
    }

    /// Vrai si l'appareil annonce lui-même ses changements de profil.
    fn speaks(&self, model: DeviceModel) -> bool {
        match model {
            DeviceModel::VulcanPro => self.access.settings,
            DeviceModel::KoneIi => self.access.buttons,
        }
    }

    pub fn connect(&mut self, model: DeviceModel, cx: &mut Cx) {
        let device = &mut self.devices[position(model)];
        device.plugged = true;
        device.error = None;
        if device.work != Work::Idle {
            return;
        }
        self.exchange(
            model,
            Work::Quiet,
            cx,
            move || {
                let mut port = hid::open(model)?;
                let active = link::read_active(&mut port)?;
                let profile = Profile::read(&mut port, model, active)?;
                let (sensor, region) = match model {
                    DeviceModel::KoneIi => (Some(kone::read_sensor(&mut port)?), None),
                    DeviceModel::VulcanPro => (None, layout::read_region(&mut port).ok()),
                };
                Ok((active, profile, sensor, region))
            },
            move |view, result, _| {
                let device = &mut view.devices[position(model)];
                match result {
                    Ok((active, profile, sensor, region)) => {
                        device.active = Some(active);
                        device.slot = active;
                        device.sensor = sensor.map(|sensor| (sensor, sensor));
                        device.region = region;
                        refresh(&mut device.slots[usize::from(active)], profile);
                        view.follow_layout();
                    }
                    Err(Error::Disconnected(_) | Error::NotFound(_)) => view.lose(model),
                    Err(error) => device.error = Some(sentence(&error.to_string())),
                }
            },
        );
    }

    /// Relit le profil actif. Fenêtre au second plan, seul son numéro est lu.
    fn refresh(&mut self, model: DeviceModel, cx: &mut Cx) {
        let device = &self.devices[position(model)];
        let calm = device.work == Work::Idle && device.queue.is_empty() && device.wanted.is_none();
        let Some(known) = device.active.filter(|_| calm && !device.pending()) else {
            return;
        };
        let whole = self.active_window && self.model == model && self.drag.is_none();
        self.exchange(
            model,
            Work::Checking,
            cx,
            move || {
                let mut port = hid::open(model)?;
                let active = link::read_active(&mut port)?;
                let profile = (whole || active != known)
                    .then(|| Profile::read(&mut port, model, active))
                    .transpose()?;
                Ok((active, profile))
            },
            move |view, result, cx| {
                let device = &mut view.devices[position(model)];
                match result {
                    Ok((active, profile)) => {
                        let slot = &mut device.slots[usize::from(active)];
                        let fresh = profile.filter(|now| slot.saved.as_ref() != Some(now));
                        let changed = fresh.is_some();
                        if let Some(profile) = fresh {
                            refresh(slot, profile);
                        }
                        let moved = device.active.replace(active) != Some(active);
                        if moved
                            && device.wanted.is_none()
                            && !device.slots[usize::from(device.slot)].pending()
                        {
                            device.slot = active;
                            if view.model == model {
                                view.select(None);
                            }
                        }
                        if changed || moved {
                            cx.notify();
                        }
                    }
                    Err(Error::Disconnected(_)) => {
                        view.lose(model);
                        cx.notify();
                    }
                    // Une autre commande occupe l'appareil : prochain passage.
                    Err(_) => {}
                }
            },
        );
    }

    pub fn refresh_all(&mut self, cx: &mut Cx) {
        for model in ORDER {
            if self.devices[position(model)].plugged {
                self.refresh(model, cx);
            }
        }
    }

    /// Après une remise à zéro ou une restauration : tout est à relire.
    pub fn read_again(&mut self, model: DeviceModel, cx: &mut Cx) {
        self.devices[position(model)].slots = Default::default();
        self.steps.retain(|step| step.model != model);
        self.connect(model, cx);
    }

    // --- Bureau KDE -----------------------------------------------------------

    pub fn load_desktop(&mut self, cx: &mut Cx) {
        let task = cx.background_executor().spawn(async {
            (
                desktop::read_keyboard(),
                desktop::read_pointer(),
                desktop::keyboard_language(),
            )
        });
        cx.spawn(async move |this, cx| {
            let (keyboard, pointer, layout) = task.await;
            let _ = this.update(cx, |view, cx| {
                let missing = keyboard.as_ref().err().map(|e| sentence(&e.to_string()));
                view.desktop.missing = missing;
                view.desktop.keyboard = keyboard.ok().map(|found| (found, found));
                view.desktop.pointer = pointer.ok().map(|found| (found, found));
                view.desktop.layout = layout;
                view.follow_layout();
                cx.notify();
            });
        })
        .detach();
    }

    fn send_desktop(&mut self, cx: &mut Cx) {
        fn change<T: PartialEq + Copy>(pair: Option<(T, T)>) -> Option<T> {
            pair.and_then(|(read, wanted)| (read != wanted).then_some(wanted))
        }
        let keyboard = change(self.desktop.keyboard);
        let pointer = change(self.desktop.pointer);
        if self.desktop.writing || (keyboard.is_none() && pointer.is_none()) {
            return;
        }
        self.desktop.writing = true;
        let task = cx.background_executor().spawn(async move {
            let keyboard = keyboard.map(|wanted| (wanted, desktop::write_keyboard(wanted)));
            let pointer = pointer.map(|wanted| (wanted, desktop::write_pointer(wanted)));
            (keyboard, pointer)
        });
        cx.spawn(async move |this, cx| {
            let (keyboard, pointer) = task.await;
            let _ = this.update(cx, |view, cx| {
                view.desktop.writing = false;
                let errors = [
                    keyboard.and_then(|sent| agree(&mut view.desktop.keyboard, sent)),
                    pointer.and_then(|sent| agree(&mut view.desktop.pointer, sent)),
                ];
                for error in errors.into_iter().flatten() {
                    view.warn(error);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Disposition choisie à la main, sinon devinée.
    pub fn follow_layout(&self) {
        let chosen = Layout::from_slug(&self.preferences.disposition);
        lang::set_layout(chosen.unwrap_or_else(|| {
            Layout::detect(
                self.devices[position(DeviceModel::VulcanPro)].region,
                self.desktop.layout.as_deref(),
            )
        }));
    }

    // --- Services ---------------------------------------------------------------

    fn save_preferences(&mut self) {
        if self.preferences == self.saved_preferences {
            return;
        }
        let Some(store) = &self.store else { return };
        match store.save_preferences(&self.preferences) {
            Ok(()) => {
                self.saved_preferences = self.preferences.clone();
                self.lights.nudge();
            }
            Err(error) => {
                self.preferences = self.saved_preferences.clone();
                self.warn(error);
            }
        }
    }

    /// Programmes, sons et animation, tant que la fenêtre est ouverte.
    pub fn start_services(&mut self) {
        let Some(store) = self.store.clone() else {
            return;
        };
        if let Err(error) = autostart::repair() {
            self.warn(error);
        }
        self.autostart = autostart::enabled();
        if let Err(error) = store.relieve_watch() {
            self.warn(error);
        }
        let stop = Arc::new(AtomicBool::new(false));
        self.listener_stop = Arc::clone(&stop);
        let lines = Arc::clone(&self.listener_lines);
        let lights = Arc::clone(&self.lights);
        self.listener = Some(std::thread::spawn(move || {
            listener::run(&store, &stop, &lights, |line| {
                // Une autorisation manquante s'explique là où elle sert.
                if !line.contains(DENIED) {
                    live::lock(&lines).push(line);
                    lights.tell_window();
                }
            });
        }));
    }

    /// Vrai tant qu'un changement doit encore partir.
    fn unsent(&self) -> bool {
        let desktop = &self.desktop;
        desktop.writing
            || desktop
                .keyboard
                .is_some_and(|(read, wanted)| read != wanted)
            || desktop.pointer.is_some_and(|(read, wanted)| read != wanted)
            || self.preferences != self.saved_preferences
            || self.devices.iter().any(|device| {
                device.plugged
                    && device.failed.is_none()
                    && (device.pending()
                        || device.wanted.is_some()
                        || !device.queue.is_empty()
                        || matches!(device.work, Work::Sending | Work::Named(_)))
            })
    }

    pub fn may_close(&mut self, cx: &mut Cx) -> bool {
        // Fermer pendant l'écriture laisserait la souris sans programme.
        if self.flash.is_some() {
            self.warn(tr(
                "la mise à jour de la souris n’est pas finie",
                "the mouse update is not finished",
            ));
            return false;
        }
        if self.closing || !self.unsent() {
            self.leave();
            return true;
        }
        self.closing = true;
        self.pump(cx);
        false
    }

    /// Rend le clavier, puis laisse une veille continuer si elle est utile.
    pub fn leave(&mut self) {
        if std::mem::replace(&mut self.left, true) {
            return;
        }
        let profiles = self
            .devices
            .iter()
            .flat_map(|device| (0u8..).zip(&device.slots))
            .filter_map(|(slot, entry)| Some((slot, entry.saved.as_ref()?)));
        let relay = self.saved_preferences.arriere_plan
            && listener::needed(&self.saved_preferences, profiles);
        if relay {
            self.lights.pass_on();
        }
        self.listener_stop.store(true, Ordering::Relaxed);
        self.lights.wake();
        // Il rend l'éclairage au clavier et relâche Easy-Shift[+] en partant.
        for _ in 0..200 {
            if self.listener.as_ref().is_none_or(JoinHandle::is_finished) {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        if relay {
            match start_watch() {
                Ok(()) => return,
                Err(error) => eprintln!("la veille n’a pas pu démarrer : {error}"),
            }
        }
        // Personne ne prend la suite.
        if let Some(store) = &self.store {
            let given = live::give_back(store).and(ambience::give_back(store));
            if let Err(error) = given {
                eprintln!("un appareil n’a pas repris son éclairage : {error}");
            }
        }
    }
}

impl Access {
    /// `statuses` : un appareil débranché n'a rien à refuser.
    fn check(statuses: &[DeviceStatus; 2]) -> Self {
        let keyboard = |role| hid::allowed(DeviceModel::VulcanPro, role);
        Self {
            settings: statuses
                .iter()
                .filter(|status| status.is_present())
                .all(|status| hid::allowed(status.model, hid::Role::Settings)),
            lights: keyboard(hid::Role::Lights),
            typing: keyboard(hid::Role::Typing) && keyboard(hid::Role::MoreTyping),
            buttons: hid::allowed(DeviceModel::KoneIi, hid::Role::Events),
            update: hid::FirmwareBus.ready().is_ok(),
        }
    }
}

/// Range un état relu sans perdre ce qui vient d'être changé à l'écran.
fn refresh(entry: &mut Slot, now: Profile) {
    match entry.saved.clone() {
        Some(base) => settle(entry, &base, now),
        None => {
            entry.draft = Some(now.clone());
            entry.saved = Some(now);
        }
    }
}

fn settle(entry: &mut Slot, base: &Profile, now: Profile) {
    entry.draft = match entry.draft.take() {
        Some(draft) if draft != *base => Some(profile::merge(base, &draft, &now).unwrap_or(draft)),
        _ => Some(now.clone()),
    };
    entry.saved = Some(now);
}

/// Retient ce que le bureau a accepté ; en cas d'échec, revient à l'état lu.
fn agree<T: PartialEq + Copy>(
    pair: &mut Option<(T, T)>,
    (sent, result): (T, Result<T>),
) -> Option<Error> {
    let (read, wanted) = pair.as_mut()?;
    match result {
        Ok(now) => {
            *read = now;
            if *wanted == sent {
                *wanted = now;
            }
            None
        }
        Err(error) => {
            *wanted = *read;
            Some(error)
        }
    }
}

/// Lance `veille` dans sa propre session : elle survit au terminal.
fn start_watch() -> std::io::Result<()> {
    system::detached(autostart::program()?)
        .arg("veille")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(drop)
}
