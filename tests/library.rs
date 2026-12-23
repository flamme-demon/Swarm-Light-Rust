mod common;

use common::Device;
use peripheriques_linux::action::{Action, CATALOGUE, Playback};
use peripheriques_linux::effects;
use peripheriques_linux::link::Rgb;
use peripheriques_linux::macros::{self, Event, Macro};
use peripheriques_linux::profile::{self, Profile};
use peripheriques_linux::store::{self, Store};
use peripheriques_linux::vulcan::{Effect, Spot, keys};
use peripheriques_linux::{DeviceModel, kone};
use std::path::PathBuf;
use std::time::Duration;

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("peripheriques-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn sample() -> Macro {
    let mut content = Macro::new("Salut l’été");
    content.playback = Playback::Times(2);
    content.events = vec![
        Event {
            delay_ms: 0,
            usage: 0xe1,
            pressed: true,
        },
        Event {
            delay_ms: 127,
            usage: 0x0b,
            pressed: true,
        },
        Event {
            delay_ms: 128,
            usage: 0x0b,
            pressed: false,
        },
        Event {
            delay_ms: 90_013,
            usage: 0xe1,
            pressed: false,
        },
    ];
    content
}

#[test]
fn delays_survive_the_device_format() {
    for shape in [macros::KONE, macros::VULCAN] {
        for delay in [
            0, 2, 20, 127, 128, 147, 999, 1_310_000, 3_270_000, 3_600_000,
        ] {
            let mut content = sample();
            content.events[1].delay_ms = delay;
            let bytes = content.encode(shape, 4, 7).unwrap();
            assert_eq!(bytes.len(), shape.len);
            let back = Macro::decode(&bytes, shape, 2).unwrap().unwrap();
            for (sent, read) in content.events.iter().zip(&back.events) {
                // Le format n'a pas de zéro : un reste nul coûte une milliseconde.
                assert!(
                    read.delay_ms.abs_diff(sent.delay_ms) <= 1,
                    "{delay} : {read:?}"
                );
            }
            assert_eq!((back.name, back.group), (content.name, content.group));
        }
    }
}

#[test]
fn incomplete_macros_are_refused() {
    let mut stuck = sample();
    stuck.events.pop();
    assert!(stuck.validate().is_err());
    let mut twice = sample();
    twice.events.insert(1, twice.events[0]);
    assert!(twice.validate().is_err());
    let mut long = Macro::new("Longue");
    for _ in 0..500 {
        long.tap(0x04, 30);
    }
    assert!(long.validate().is_err());
    assert!(Macro::new("Vide").validate().is_err());
}

#[test]
fn every_function_has_a_unique_name_that_reads_back() {
    let mut names = std::collections::HashSet::new();
    let mut codes = std::collections::HashSet::new();
    for entry in CATALOGUE {
        assert!(
            names.insert(peripheriques_linux::keys::fold(entry.slug)),
            "{}",
            entry.slug
        );
        assert!(codes.insert(entry.code), "{:04x}", entry.code);
        let action = Action::from_code(entry.code);
        for keyboard in [true, false] {
            assert_eq!(Action::parse(&action.slug(), keyboard).unwrap(), action);
        }
    }
    for spot in Spot::all() {
        let action = spot.default_action();
        assert_eq!(
            Action::parse(&action.slug(), true).unwrap(),
            action,
            "{}",
            spot.label()
        );
    }
    for button in kone::Button::all() {
        let action = button.default_action();
        assert_eq!(
            Action::parse(&action.slug(), false).unwrap(),
            action,
            "{}",
            button.label()
        );
    }
}

#[test]
fn library_keeps_profiles_and_macros() {
    let folder = Folder::new("bibliotheque");
    let store = Store::at(&folder.0);
    let mut device = Device::vulcan();
    let mut profile = Profile::read(&mut device, DeviceModel::VulcanPro, 0).unwrap();
    let keyboard = profile.as_vulcan_mut().unwrap();
    keyboard
        .set_macro(Spot::parse("m:1").unwrap(), sample())
        .unwrap();
    store.save_profile("Jeu / nuit", &profile).unwrap();
    store.save_macro(&sample()).unwrap();

    let saved = store.profiles(DeviceModel::VulcanPro);
    assert_eq!((saved.len(), saved[0].name.as_str()), (1, "Jeu / nuit"));
    assert!(saved[0].content.has_same_settings(&profile));
    assert!(store.profiles(DeviceModel::KoneIi).is_empty());
    assert_eq!(store.macros()[0].content, sample());

    assert!(store.delete(&folder.0.join("ailleurs.json")).is_err());
    store.delete(&saved[0].path).unwrap();
    assert!(store.profiles(DeviceModel::VulcanPro).is_empty());
}

#[test]
fn a_full_backup_restores_a_modified_mouse() {
    let folder = Folder::new("sauvegarde");
    let store = Store::at(&folder.0);
    let path = folder.0.join("souris.json");
    let mut device = Device::kone();
    store::backup_device(&mut device, DeviceModel::KoneIi, &path).unwrap();
    assert!(device.writes.is_empty());
    let original = Profile::read(&mut device, DeviceModel::KoneIi, 1).unwrap();

    let mut changed = original.clone();
    changed
        .as_kone_mut()
        .unwrap()
        .settings
        .set_dpi(0, 5000)
        .unwrap();
    profile::apply(&mut device, 1, None, &changed, |p| store.backup_slot(1, p)).unwrap();
    let last = store.last_backup(DeviceModel::KoneIi, 1).unwrap();
    assert!(last.has_same_settings(&original));

    store::restore_device(&mut device, DeviceModel::KoneIi, &path, &store).unwrap();
    let back = Profile::read(&mut device, DeviceModel::KoneIi, 1).unwrap();
    assert!(back.has_same_settings(&original));
    let refused =
        store::restore_device(&mut Device::vulcan(), DeviceModel::VulcanPro, &path, &store);
    assert!(refused.is_err());
}

#[test]
fn launch_targets_follow_key_and_profile() {
    let folder = Folder::new("cibles");
    let store = Store::at(&folder.0);
    let mut preferences = store.preferences().unwrap();
    preferences.set_launch(DeviceModel::KoneIi, 0, "avant", "steam");
    preferences.set_launch(DeviceModel::KoneIi, 0, "avant", "discord");
    store.save_preferences(&preferences).unwrap();
    let read = store.preferences().unwrap();
    assert_eq!(
        read.launch(DeviceModel::KoneIi, 0, "avant"),
        Some("discord")
    );
    assert_eq!(read.launch(DeviceModel::KoneIi, 1, "avant"), None);
    assert_eq!(read.launch(DeviceModel::VulcanPro, 0, "avant"), None);
}

#[test]
fn a_frame_uses_the_layout_the_keyboard_expects() {
    let mut frame = [Rgb::default(); 120];
    let escape = keys::by_name("Échap").unwrap();
    let f1 = keys::by_name("F1").unwrap();
    frame[usize::from(escape.led)] = Rgb(1, 2, 3);
    frame[usize::from(f1.led)] = Rgb(4, 5, 6);
    let packets = effects::packets(&frame);
    assert_eq!(packets[0][..4], [0xa1, 1, 0x80, 1]);
    assert_eq!(packets[5][..4], [0xa1, 6, 0, 0]);
    let flat: Vec<u8> = packets.concat();
    // Positions relevées dans la table du constructeur, en-têtes compris.
    assert_eq!((flat[6], flat[18], flat[30]), (1, 2, 3));
    assert_eq!((flat[41], flat[53], flat[69]), (4, 5, 6));
}

#[test]
fn a_press_is_visible_exactly_as_long_as_it_is_kept() {
    let mut device = Device::vulcan();
    let mut profile = Profile::read(&mut device, DeviceModel::VulcanPro, 3).unwrap();
    let light = &mut profile.as_vulcan_mut().unwrap().lighting;
    light.set_percent(100).unwrap();
    for effect in Effect::ALL {
        light.set_effect(effect);
        let lasting = effects::lasting(light);
        assert_eq!(lasting.is_zero(), !effect.follows_typing());
        if lasting.is_zero() {
            continue;
        }
        let lit = |age| {
            let hits = [effects::Hit { led: 30, age }];
            let frame = effects::frame(light, Duration::ZERO, &hits);
            frame.iter().any(|color| *color != Rgb::default())
        };
        assert!(lit(Duration::ZERO));
        assert!(!lit(lasting));
    }
}

#[test]
fn effects_stay_within_the_chosen_brightness() {
    let mut device = Device::vulcan();
    let mut profile = Profile::read(&mut device, DeviceModel::VulcanPro, 3).unwrap();
    let light = &mut profile.as_vulcan_mut().unwrap().lighting;
    let hits = [effects::Hit {
        led: 35,
        age: Duration::from_millis(80),
    }];
    for effect in Effect::ALL {
        light.set_effect(effect);
        light.set_percent(100).unwrap();
        let bright = (0..40)
            .flat_map(|n| effects::frame(light, Duration::from_millis(n * 90), &hits))
            .any(|color| color != Rgb::default());
        assert!(bright, "{}", effect.label());
        light.set_percent(0).unwrap();
        let dark = effects::frame(light, Duration::from_millis(500), &hits);
        assert!(
            dark.iter().all(|color| *color == Rgb::default()),
            "{}",
            effect.label()
        );
    }
}

#[test]
fn the_store_remembers_who_holds_the_keyboard() {
    let folder = Folder::new("clavier-tenu");
    let store = Store::at(&folder.0);
    assert!(!store.holds_keyboard());
    store.hold_keyboard(false).unwrap();
    store.hold_keyboard(true).unwrap();
    store.hold_keyboard(true).unwrap();
    // Un autre programme le voit aussi.
    assert!(Store::at(&folder.0).holds_keyboard());
    store.hold_keyboard(false).unwrap();
    assert!(!store.holds_keyboard());
}

#[test]
fn only_one_watch_runs_at_a_time() {
    let root = std::env::temp_dir().join(format!("periph-veille-{}", std::process::id()));
    let store = Store::at(&root);
    let first = store.watch_lock().unwrap();
    assert!(first.is_some());
    assert!(store.watch_lock().unwrap().is_none());
    drop(first);
    assert!(store.watch_lock().unwrap().is_some());
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_write_rehearsal_leaves_the_profile_as_it_was() {
    for (mut device, model) in [
        (Device::vulcan(), DeviceModel::VulcanPro),
        (Device::kone(), DeviceModel::KoneIi),
    ] {
        let before: Vec<_> = (0..5)
            .map(|slot| Profile::read(&mut device, model, slot).unwrap())
            .collect();
        device.writes.clear();
        let mut steps = 0;
        profile::rehearse(&mut device, model, 4, |_| steps += 1).unwrap();
        assert_eq!(steps, 3);
        assert!(device.writes.len() >= 5, "{model} : l'essai doit écrire");
        assert!(device.writes.iter().any(|sent| sent[0] == 0x08), "macro");
        for (slot, before) in (0..5).zip(&before) {
            let now = Profile::read(&mut device, model, slot).unwrap();
            assert!(
                now.has_same_settings(before),
                "{model}, profil {}",
                slot + 1
            );
        }
    }
}

#[test]
fn a_failed_rehearsal_is_reported() {
    let mut device = Device::kone();
    device.corrupt = Some(0x06);
    assert!(profile::rehearse(&mut device, DeviceModel::KoneIi, 4, |_| {}).is_err());
}

#[test]
fn only_the_effects_the_keyboard_lacks_are_animated() {
    use peripheriques_linux::live;
    use peripheriques_linux::store::Preferences;
    use peripheriques_linux::vulcan::{self, Lighting};

    let mut lighting = vulcan::read_lighting(&mut Device::vulcan(), 0).unwrap();
    lighting.set_percent(50).unwrap();
    let mut preferences = Preferences::default();
    let animated = |preferences: &Preferences, lighting: &mut Lighting| -> Vec<Effect> {
        Effect::ALL
            .into_iter()
            .filter(|effect| {
                lighting.set_effect(*effect);
                live::wanted(preferences, 0, lighting)
            })
            .collect()
    };
    let without_typing = animated(&preferences, &mut lighting);
    assert_eq!(without_typing.len(), 7);
    assert!(!without_typing.contains(&Effect::Fixed));
    assert!(!without_typing.contains(&Effect::Wave));
    assert!(!without_typing.contains(&Effect::TypingRipple));

    preferences.frappes = true;
    assert_eq!(animated(&preferences, &mut lighting).len(), 9);

    // Un dégradé personnel n'existe pas dans le clavier : la vague aussi s'anime.
    preferences.set_own_gradient(0, [Rgb(1, 2, 3); 3], true);
    let with_gradient = animated(&preferences, &mut lighting);
    assert!(with_gradient.contains(&Effect::Wave));
    assert!(!with_gradient.contains(&Effect::Fixed));

    lighting.set_percent(0).unwrap();
    assert!(animated(&preferences, &mut lighting).is_empty());
    lighting.set_percent(50).unwrap();
    preferences.animation = false;
    assert!(animated(&preferences, &mut lighting).is_empty());
}

#[test]
fn a_window_asks_older_watches_to_leave() {
    let folder = Folder::new("releve");
    let store = Store::at(&folder.0);
    let before = store::now_millis() - 1;
    assert!(!store.watch_relieved(before));
    store.relieve_watch().unwrap();
    assert!(store.watch_relieved(before));
    // Une veille lancée après la demande reste en place.
    assert!(!store.watch_relieved(store::now_millis() + 1));
}

#[test]
fn new_preferences_stay_out_of_the_file_until_used() {
    let folder = Folder::new("preferences");
    let store = Store::at(&folder.0);
    let mut preferences = store.preferences().unwrap();
    store.save_preferences(&preferences).unwrap();
    let path = folder.0.join("data/preferences.json");
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.contains("degrades") && !text.contains("theme"));
    assert!(!text.contains("demarrage"));

    let colors = [Rgb(1, 2, 3), Rgb(4, 5, 6), Rgb(7, 8, 9)];
    preferences.set_own_gradient(2, colors, true);
    preferences.arriere_plan = false;
    preferences.demarrage_demande = true;
    store.save_preferences(&preferences).unwrap();
    let read = store.preferences().unwrap();
    assert_eq!(read, preferences);
    assert_eq!(read.active_gradient(2), Some(colors));
    assert_eq!(read.active_gradient(1), None);
}

#[test]
fn the_watch_only_stays_when_something_needs_it() {
    use peripheriques_linux::listener;
    use peripheriques_linux::store::Preferences;

    let mut device = Device::kone();
    let mut mouse = Profile::read(&mut device, DeviceModel::KoneIi, 0).unwrap();
    let preferences = Preferences::default();
    assert!(!listener::needed(&preferences, [(0, &mouse)]));
    mouse
        .as_kone_mut()
        .unwrap()
        .set_action(
            kone::Button::parse("avant").unwrap(),
            Action::from_code(0x0b01),
        )
        .unwrap();
    assert!(listener::needed(&preferences, [(0, &mouse)]));
}

#[test]
fn a_burst_of_changes_offers_a_single_version() {
    let folder = Folder::new("versions");
    let store = Store::at(&folder.0);
    let mouse = Profile::read(&mut Device::kone(), DeviceModel::KoneIi, 0).unwrap();
    store.backup_slot(0, &mouse).unwrap();
    let states = folder.0.join("state/sauvegardes");
    let now = std::fs::read_dir(&states).unwrap().next().unwrap().unwrap();
    for seconds in [1_000_000u64, 1_000_005, 1_000_300, 1_002_000, 1_002_010] {
        let name = format!("kone-ii-profil-1-{:013}.json", seconds * 1000);
        std::fs::copy(now.path(), states.join(name)).unwrap();
    }
    let dates: Vec<i64> = store
        .versions(DeviceModel::KoneIi, 0)
        .into_iter()
        .map(|(date, _)| date)
        .collect();
    assert_eq!(dates[1..], [1_002_000, 1_000_000]);
    assert!(store.versions(DeviceModel::KoneIi, 1).is_empty());
}
