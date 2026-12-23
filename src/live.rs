//! Effets du clavier calculés et envoyés en continu par l'ordinateur.
//!
//! Le clavier n'affiche seul que « Fixe » et « Vague ». Pour les autres, comme
//! Swarm, l'ordinateur envoie chaque image tant que le profil actif les utilise.

use std::future::poll_fn;
use std::pin::pin;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::task::{Poll, Waker};
use std::time::{Duration, Instant};

use crate::catalog::Id;
use crate::effects::{self, Hit};
use crate::hid::{self, Role};
use crate::link::{self, Error, Result, Rgb};
use crate::store::{Preferences, Store};
use crate::vulcan::{Effect, Lighting, THEMES, keys::KEYS};
use crate::{DeviceModel, vulcan};

const FRAME: Duration = Duration::from_millis(33);
/// Une image immobile est quand même renvoyée à ce rythme, par prudence.
const KEEP: Duration = Duration::from_secs(1);
/// Rythme de relecture du profil actif et des préférences. Un changement fait
/// ici ou annoncé par le clavier est relu tout de suite.
const REFRESH: Duration = Duration::from_secs(5);
/// Plus long sommeil d'un fil : c'est aussi le délai pour s'arrêter.
pub const NAP: Duration = Duration::from_millis(250);

/// Ce que fait le service d'animation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Off,
    Running,
    Failed(String),
}

/// Ce que la fenêtre et les services du clavier (animation, sons) se disent.
#[derive(Debug, Default)]
pub struct Control {
    state: Mutex<State>,
    /// Augmente quand un réglage vient de changer.
    changes: AtomicU32,
    /// Profil actif du clavier.
    active: AtomicU8,
    /// Réveille les fils qui dorment dans `rest`.
    gate: Mutex<()>,
    bell: Condvar,
    /// Réveille la fenêtre.
    window: Bell,
    /// Un autre programme reprend le clavier juste après l'arrêt.
    relay: AtomicBool,
    /// Autres modèles qui refusent la lumière qu'on leur prête.
    troubles: Mutex<Vec<(Id, String)>>,
}

/// Sonnette attendue par la fenêtre, qui n'a pas de fil à endormir.
#[derive(Debug, Default)]
struct Bell {
    rung: AtomicBool,
    waker: Mutex<Option<Waker>>,
}

impl Bell {
    fn ring(&self) {
        self.rung.store(true, Ordering::Release);
        if let Some(waker) = lock(&self.waker).take() {
            waker.wake();
        }
    }

    fn poll(&self, cx: &std::task::Context) -> Poll<()> {
        *lock(&self.waker) = Some(cx.waker().clone());
        // Relu après avoir laissé le réveil : aucune sonnerie n'est perdue.
        if self.rung.swap(false, Ordering::AcqRel) {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    }
}

impl Control {
    pub fn state(&self) -> State {
        lock(&self.state).clone()
    }

    fn set(&self, state: State) {
        let before = std::mem::replace(&mut *lock(&self.state), state.clone());
        if before != state {
            self.window.ring();
        }
    }

    /// Annonce qu'un autre programme prend la suite. Le clavier garde alors sa
    /// dernière image, au lieu de montrer un instant son effet d'usine.
    pub fn pass_on(&self) {
        self.relay.store(true, Ordering::Relaxed);
    }

    /// Vrai si un autre programme prend la suite de celui-ci.
    pub fn relayed(&self, stop: &AtomicBool) -> bool {
        stop.load(Ordering::Relaxed) && self.relay.load(Ordering::Relaxed)
    }

    /// Raison pour laquelle cet appareil ne montre rien.
    pub fn trouble(&self, id: Id) -> Option<String> {
        let troubles = lock(&self.troubles);
        let (_, reason) = troubles.iter().find(|(device, _)| *device == id)?;
        Some(reason.clone())
    }

    pub fn set_troubles(&self, troubles: Vec<(Id, String)>) {
        let before = std::mem::replace(&mut *lock(&self.troubles), troubles.clone());
        if before != troubles {
            self.window.ring();
        }
    }

    /// Prévient la fenêtre qu'il y a du nouveau à montrer.
    pub fn tell_window(&self) {
        self.window.ring();
    }

    /// Attend une nouvelle pour la fenêtre, ou la fin de `delay`. Vrai si une
    /// nouvelle est arrivée.
    pub async fn news(&self, delay: impl Future<Output = ()>) -> bool {
        let mut delay = pin!(delay);
        poll_fn(|cx| {
            if self.window.poll(cx).is_ready() {
                Poll::Ready(true)
            } else {
                delay.as_mut().poll(cx).map(|()| false)
            }
        })
        .await
    }

    /// Réveille les fils endormis.
    pub fn wake(&self) {
        drop(lock(&self.gate));
        self.bell.notify_all();
    }

    /// Dort pendant `delay`, ou moins si `stop` ou `sooner` devient vrai.
    pub fn rest(&self, stop: &AtomicBool, delay: Duration, sooner: impl Fn() -> bool) {
        let end = Instant::now() + delay;
        let mut gate = lock(&self.gate);
        while !stop.load(Ordering::Relaxed) && !sooner() {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return;
            }
            // `stop` peut venir d'un signal du système, qui ne réveille personne.
            gate = self
                .bell
                .wait_timeout(gate, left.min(NAP))
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    /// Fait relire les réglages tout de suite.
    pub fn nudge(&self) {
        self.changes.fetch_add(1, Ordering::Release);
        self.wake();
    }

    /// Change à chaque réglage : à comparer avec la valeur d'avant.
    pub fn changes(&self) -> u32 {
        self.changes.load(Ordering::Acquire)
    }

    pub fn active(&self) -> u8 {
        self.active.load(Ordering::Relaxed)
    }

    /// Annonce le nouveau profil actif du clavier.
    pub fn activate(&self, slot: u8) {
        self.active.store(slot, Ordering::Relaxed);
        self.nudge();
    }
}

/// Ce qu'il faut montrer : le profil, son éclairage et le dégradé à employer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scene {
    pub slot: u8,
    pub lighting: Lighting,
    pub theme: [Rgb; 3],
}

impl Scene {
    pub fn new(preferences: &Preferences, slot: u8, lighting: Lighting) -> Self {
        let theme = preferences
            .active_gradient(slot)
            .unwrap_or(THEMES[lighting.theme()].1);
        Self {
            slot,
            lighting,
            theme,
        }
    }
}

pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Frappes récentes : la diode et l'instant, rien d'autre.
#[derive(Default)]
struct Recent(Vec<(u8, Instant)>);

impl Recent {
    /// Oublie les frappes qui ne se voient plus.
    fn forget(&mut self, lasting: Duration) {
        self.0.retain(|(_, at)| at.elapsed() < lasting);
    }

    fn add(&mut self, usages: &[u8]) {
        for key in KEYS.iter().filter(|key| usages.contains(&key.usage)) {
            self.0.push((key.led, Instant::now()));
        }
    }

    fn hits(&self) -> Vec<Hit> {
        let hit = |&(led, at): &(u8, Instant)| Hit {
            led,
            age: at.elapsed(),
        };
        self.0.iter().map(hit).collect()
    }
}

/// Anime le clavier tant que `scene` donne un éclairage et que `stop` est faux,
/// puis lui rend la main, sauf si `relay` dit qu'un autre programme continue.
/// L'appelant s'assure que le suivi des frappes est accepté.
pub fn run(
    stop: &AtomicBool,
    relay: &AtomicBool,
    scene: impl Fn() -> Option<Scene>,
    started: impl FnOnce(),
) -> Result<()> {
    let lights = hid::open_lights()?;
    let start = Instant::now();
    let mut started = Some(started);
    let mut shown = None;
    let mut sent: Option<(effects::Frame, Instant)> = None;
    let mut keys = None;
    let mut recent = Recent::default();
    // L'image envoyée ne bougera plus avant la prochaine frappe.
    let mut still = false;
    let mut frame = || -> Result<bool> {
        let Some(scene) = scene() else {
            return Ok(false);
        };
        let typing = scene.lighting.effect().is_some_and(Effect::follows_typing);
        if !typing {
            keys = None;
        } else if keys.is_none() {
            keys = Some(hid::open_keys()?);
        }
        if let Some(port) = &mut keys {
            recent.forget(effects::lasting(&scene.lighting));
            let nap = still && shown.as_ref() == Some(&scene);
            recent.add(&port.pressed(if nap { NAP } else { Duration::ZERO })?);
        }
        if shown.as_ref() != Some(&scene) {
            // Un changement de profil peut rendre la main au clavier.
            vulcan::set_direct_mode(&mut hid::open(DeviceModel::VulcanPro)?, true)?;
            shown = Some(scene.clone());
            sent = None;
        }
        let image = effects::painted(
            &scene.lighting,
            &scene.theme,
            start.elapsed(),
            &recent.hits(),
        );
        let same = |(last, at): &(effects::Frame, Instant)| *last == image && at.elapsed() < KEEP;
        if !sent.as_ref().is_some_and(same) {
            lights.send(&effects::packets(&image))?;
            sent = Some((image, Instant::now()));
        }
        if let Some(started) = started.take() {
            started();
        }
        still = typing && recent.0.is_empty();
        if !still {
            std::thread::sleep(FRAME);
        }
        Ok(true)
    };
    let mut result = Ok(());
    while !stop.load(Ordering::Relaxed) {
        match frame() {
            Ok(true) => {}
            Ok(false) => break,
            Err(error) => {
                result = Err(error);
                break;
            }
        }
    }
    let relayed = stop.load(Ordering::Relaxed) && relay.load(Ordering::Relaxed);
    if shown.is_none() || relayed {
        return result;
    }
    result.and(release())
}

fn release() -> Result<()> {
    let mut port = hid::open(DeviceModel::VulcanPro)?;
    vulcan::set_direct_mode(&mut port, false)
}

/// Rend l'éclairage au clavier si un programme arrêté l'a gardé.
pub fn give_back(store: &Store) -> Result<()> {
    if store.holds_keyboard() {
        release()?;
        store.hold_keyboard(false)?;
    }
    Ok(())
}

/// Vrai si l'ordinateur doit et peut animer cet éclairage.
pub fn wanted(preferences: &Preferences, slot: u8, lighting: &Lighting) -> bool {
    preferences.animation
        && needed(preferences, slot, lighting)
        && (preferences.frappes || !lighting.effect().is_some_and(Effect::follows_typing))
}

/// Vrai si le clavier ne sait pas montrer cet éclairage seul.
pub fn needed(preferences: &Preferences, slot: u8, lighting: &Lighting) -> bool {
    lighting.level() > 0
        && lighting.effect().is_some_and(|effect| {
            effect.needs_computer()
                || (effect.uses_theme() && preferences.active_gradient(slot).is_some())
        })
}

/// Éclairage du profil actif, si l'ordinateur doit l'animer.
fn current(store: &Store) -> Result<Option<Scene>> {
    let preferences = store.preferences()?;
    if !preferences.animation || !hid::allowed(DeviceModel::VulcanPro, Role::Lights) {
        return Ok(None);
    }
    let mut port = match hid::open(DeviceModel::VulcanPro) {
        Err(Error::NotFound(_)) => return Ok(None),
        port => port?,
    };
    let slot = link::read_active(&mut port)?;
    let lighting = vulcan::read_lighting(&mut port, slot)?;
    Ok(wanted(&preferences, slot, &lighting).then(|| Scene::new(&preferences, slot, lighting)))
}

/// Suit le profil actif et anime le clavier quand il en a besoin.
pub fn serve(store: &Store, stop: &AtomicBool, control: &Control) {
    let scene: Mutex<Option<Scene>> = Mutex::new(None);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let mut first = true;
            while !stop.load(Ordering::Relaxed) {
                let changes = control.changes();
                // Un échec passager garde la dernière image demandée.
                if let Ok(found) = current(store) {
                    // Le programme d'avant comptait sur une suite qui n'a plus lieu.
                    if std::mem::take(&mut first) && found.is_none() {
                        let _ = give_back(store);
                    }
                    *lock(&scene) = found;
                    control.wake();
                }
                control.rest(stop, REFRESH, || control.changes() != changes);
            }
        });
        while !stop.load(Ordering::Relaxed) {
            if lock(&scene).is_none() {
                control.set(State::Off);
                control.rest(stop, REFRESH, || lock(&scene).is_some());
                continue;
            }
            let _ = store.hold_keyboard(true);
            let result = run(
                stop,
                &control.relay,
                || lock(&scene).clone(),
                || control.set(State::Running),
            );
            let relayed = control.relayed(stop);
            if result.is_ok() && !relayed {
                let _ = store.hold_keyboard(false);
            }
            match result {
                Ok(()) => control.set(State::Off),
                Err(error) => {
                    control.set(State::Failed(error.to_string()));
                    control.rest(stop, REFRESH, || false);
                }
            }
        }
    });
    control.set(State::Off);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_becomes_the_matching_light() {
        let mut recent = Recent::default();
        recent.add(&[0x29, 0xff]);
        let hits = recent.hits();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].led, KEYS[0].led);
        recent.forget(Duration::from_secs(1));
        assert_eq!(recent.hits().len(), 1);
        recent.forget(Duration::ZERO);
        assert!(recent.hits().is_empty());
    }

    #[test]
    fn a_change_wakes_a_sleeping_thread() {
        let control = Control::default();
        let stop = AtomicBool::new(false);
        let start = Instant::now();
        std::thread::scope(|scope| {
            scope.spawn(|| control.rest(&stop, Duration::from_secs(20), || control.changes() == 1));
            scope.spawn(|| control.rest(&stop, Duration::from_secs(20), || false));
            std::thread::sleep(Duration::from_millis(20));
            control.nudge();
            // Comme un signal du système : personne n'est réveillé exprès.
            stop.store(true, Ordering::Relaxed);
        });
        assert!(start.elapsed() < Duration::from_secs(5));
        control.rest(&AtomicBool::new(false), Duration::from_millis(5), || false);
    }

    #[test]
    fn news_reach_the_window_even_before_it_waits() {
        let control = Control::default();
        let mut cx = std::task::Context::from_waker(Waker::noop());
        let mut poll = || pin!(control.news(std::future::pending())).poll(&mut cx);
        assert_eq!(poll(), Poll::Pending);
        control.set(State::Running);
        assert_eq!(poll(), Poll::Ready(true));
        // Le même état n'est pas une nouvelle.
        control.set(State::Running);
        assert_eq!(poll(), Poll::Pending);
        let ended = pin!(control.news(std::future::ready(()))).poll(&mut cx);
        assert_eq!(ended, Poll::Ready(false));
    }
}
