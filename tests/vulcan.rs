mod common;

use common::Device;
use peripheriques_linux::DeviceModel;
use peripheriques_linux::action::{Action, Playback};
use peripheriques_linux::link::{self, Error, Rgb, sum};
use peripheriques_linux::macros::Macro;
use peripheriques_linux::profile::{self, Profile};
use peripheriques_linux::vulcan::{self, Effect, Spot, Zone, keys};

const MODEL: DeviceModel = DeviceModel::VulcanPro;

fn read(device: &mut Device, slot: u8) -> Profile {
    Profile::read(device, MODEL, slot).unwrap()
}

fn copy_macro(playback: Playback) -> Macro {
    let mut content = Macro::new("Copier");
    content.playback = playback;
    content.tap(0x06, 0);
    content.tap(0x19, 250);
    content
}

#[test]
fn reads_the_five_real_profiles() {
    let mut device = Device::vulcan();
    let effects: Vec<_> = (0..5)
        .map(|slot| vulcan::read(&mut device, slot).unwrap().lighting.effect())
        .collect();
    let wanted = [
        Effect::Snake,
        Effect::Aimo,
        Effect::Aimo,
        Effect::Fixed,
        Effect::Wave,
    ];
    assert_eq!(effects, wanted.map(Some));
    assert!(device.writes.is_empty());
}

#[test]
fn stored_keys_match_the_documented_defaults() {
    let mut device = Device::vulcan();
    let profile = vulcan::read(&mut device, 0).unwrap();
    for spot in Spot::all() {
        assert_eq!(
            profile.action(spot),
            spot.default_action(),
            "{}",
            spot.label()
        );
    }
    for key in &keys::KEYS {
        assert_eq!(profile.game_usage(key), key.usage, "{}", key.label);
    }
}

#[test]
fn key_names_come_back_to_the_same_key() {
    for spot in Spot::all() {
        assert_eq!(Spot::parse(&spot.slug()).unwrap(), spot);
    }
    let leds: std::collections::HashSet<_> = keys::KEYS.iter().map(|key| key.led).collect();
    let matrix: std::collections::HashSet<_> = keys::KEYS.iter().map(|key| key.matrix).collect();
    assert_eq!((leds.len(), matrix.len()), (105, 105));
}

#[test]
fn lighting_changes_only_touch_their_fields() {
    let mut device = Device::vulcan();
    let before = read(&mut device, 3);
    let mut wanted = before.clone();
    let light = &mut wanted.as_vulcan_mut().unwrap().lighting;
    light.set_effect(Effect::Breathing);
    light.set_speed(9).unwrap();
    light.set_percent(100).unwrap();
    light.set_theme(2).unwrap();
    let escape = keys::by_name("Échap").unwrap();
    light.set_color(escape.led, Rgb(1, 2, 3));
    let now = profile::apply(&mut device, 3, Some(&before), &wanted, |_| Ok(())).unwrap();
    assert!(now.has_same_settings(&wanted));

    assert_eq!(device.writes.len(), 1);
    let sent = &device.writes[0];
    assert_eq!(sent[..9], [0x11, 0x73, 0x01, 3, 7, 9, 0x45, 0x82, 0]);
    let old = before.as_vulcan().unwrap().lighting.bytes();
    let changed: Vec<_> = (0..369).filter(|at| sent[*at] != old[*at]).collect();
    // Effet, vitesse, luminosité, dégradé, puis rouge, vert et bleu d'Échap.
    assert_eq!(changed, [4, 5, 6, 7, 11, 23, 35]);
    assert_eq!(
        sum(&sent[..369]),
        u16::from_le_bytes([sent[369], sent[370]])
    );
}

#[test]
fn actions_and_macro_are_written_macro_first() {
    let mut device = Device::vulcan();
    let before = read(&mut device, 0);
    let mut wanted = before.clone();
    let keyboard = wanted.as_vulcan_mut().unwrap();
    let easy_shift_q = Spot::parse("shift:A").unwrap();
    keyboard
        .set_macro(easy_shift_q, copy_macro(Playback::Times(3)))
        .unwrap();
    keyboard
        .set_action(
            Spot::parse("fn:F5").unwrap(),
            Action::parse("muet", true).unwrap(),
        )
        .unwrap();
    keyboard
        .set_game_usage(keys::by_name("Z").unwrap(), 0x52)
        .unwrap();
    let now = profile::apply(&mut device, 0, Some(&before), &wanted, |_| Ok(())).unwrap();

    let order: Vec<u8> = device.writes.iter().map(|report| report[0]).collect();
    assert_eq!(order, [0x08, 0x06, 0x0a, 0x0c]);
    let block = &device.writes[0];
    assert_eq!(block[..6], [0x08, 0x14, 0x04, 0, 26, 1]);
    assert_eq!(block[0x50..0x52], [3, 0]);
    let keyboard = now.as_vulcan().unwrap();
    assert_eq!(keyboard.action(easy_shift_q), Action([0, 1, 2, 7]));
    assert_eq!(
        keyboard.macros[&easy_shift_q],
        copy_macro(Playback::Times(3))
    );
    assert_eq!(keyboard.game_usage(keys::by_name("Z").unwrap()), 0x52);
}

#[test]
fn every_playback_survives_a_round_trip() {
    for playback in [
        Playback::Times(1),
        Playback::Times(40),
        Playback::WhileHeld,
        Playback::Toggle,
    ] {
        let mut device = Device::vulcan();
        let mut wanted = read(&mut device, 1);
        let spot = Spot::parse("m:2").unwrap();
        wanted
            .as_vulcan_mut()
            .unwrap()
            .set_macro(spot, copy_macro(playback))
            .unwrap();
        let now = profile::apply(&mut device, 1, None, &wanted, |_| Ok(())).unwrap();
        assert_eq!(now.as_vulcan().unwrap().macros[&spot].playback, playback);
    }
}

#[test]
fn refuses_functions_a_key_cannot_hold() {
    let mut device = Device::vulcan();
    let mut profile = vulcan::read(&mut device, 0).unwrap();
    let f5 = Spot::parse("f:F5").unwrap();
    assert!(profile.set_macro(f5, copy_macro(Playback::Toggle)).is_err());
    assert!(profile.set_action(f5, Action::from_code(0x0202)).is_err());
    let caps = Spot {
        zone: Zone::Caps,
        index: 0,
    };
    assert!(profile.set_action(caps, Action::from_code(0x0304)).is_err());
    profile.set_action(caps, Action::remap(0x39)).unwrap();
    let knob = Spot::parse("molette:1").unwrap();
    assert!(
        profile
            .set_macro(knob, copy_macro(Playback::Toggle))
            .is_err()
    );
    assert!(
        profile
            .set_game_usage(keys::by_name("F1").unwrap(), 4)
            .is_err()
    );
}

#[test]
fn a_profile_changed_elsewhere_is_not_overwritten() {
    let mut device = Device::vulcan();
    let base = read(&mut device, 1);
    let mut wanted = base.clone();
    wanted
        .as_vulcan_mut()
        .unwrap()
        .lighting
        .set_percent(10)
        .unwrap();
    let other = device.blocks[&(3, 0xb0, 0)].clone();
    let mut moved = other;
    moved[3] = 1;
    let moved = link::sealed(moved);
    device.blocks.insert((1, 0xb0, 0), moved);
    let error = profile::apply(&mut device, 1, Some(&base), &wanted, |_| panic!()).unwrap_err();
    assert!(matches!(error, Error::Invalid(_)));
    assert!(device.writes.is_empty());
}

#[test]
fn nothing_is_sent_when_the_backup_fails() {
    let mut device = Device::vulcan();
    let mut wanted = read(&mut device, 0);
    wanted
        .as_vulcan_mut()
        .unwrap()
        .lighting
        .set_percent(10)
        .unwrap();
    let failed = profile::apply(&mut device, 0, None, &wanted, |_| {
        Err(Error::File("disque plein".into()))
    });
    assert_eq!(failed, Err(Error::File("disque plein".into())));
    assert!(device.writes.is_empty());
}

#[test]
fn a_refused_block_brings_the_old_settings_back() {
    let mut device = Device::vulcan();
    let before = read(&mut device, 0);
    let mut wanted = before.clone();
    let keyboard = wanted.as_vulcan_mut().unwrap();
    keyboard
        .set_action(Spot::parse("fn:F5").unwrap(), Action::DISABLED)
        .unwrap();
    keyboard.lighting.set_percent(10).unwrap();
    device.refuse_write = Some(1);
    let error = profile::apply(&mut device, 0, None, &wanted, |_| Ok(())).unwrap_err();
    assert!(error.to_string().contains("ont été remis"), "{error}");
    assert!(read(&mut device, 0).has_same_settings(&before));
}

#[test]
fn a_wrong_readback_is_reported() {
    let mut device = Device::vulcan();
    let mut wanted = read(&mut device, 0);
    wanted
        .as_vulcan_mut()
        .unwrap()
        .lighting
        .set_percent(10)
        .unwrap();
    device.corrupt = Some(0x11);
    let error = profile::apply(&mut device, 0, None, &wanted, |_| Ok(())).unwrap_err();
    assert!(
        matches!(
            error,
            Error::Unapplied {
                restored: false,
                ..
            }
        ),
        "{error}"
    );
}

#[test]
fn unplugging_mid_write_does_not_claim_a_restore() {
    let mut device = Device::vulcan();
    let mut wanted = read(&mut device, 0);
    wanted
        .as_vulcan_mut()
        .unwrap()
        .lighting
        .set_percent(10)
        .unwrap();
    device.unplug_at = Some(0);
    let error = profile::apply(&mut device, 0, None, &wanted, |_| Ok(())).unwrap_err();
    assert!(error.to_string().contains("pas pu être remis"), "{error}");
}

#[test]
fn a_busy_device_is_waited_for_then_given_up() {
    let mut device = Device::vulcan();
    device.busy = 5;
    assert!(vulcan::read_lighting(&mut device, 0).is_ok());
    device.busy = usize::MAX;
    assert_eq!(vulcan::read_lighting(&mut device, 0), Err(Error::Timeout));
}

#[test]
fn active_profile_is_switched_and_checked() {
    let mut device = Device::vulcan();
    assert_eq!(link::read_active(&mut device), Ok(3));
    link::write_active(&mut device, 1).unwrap();
    assert_eq!(device.writes, [[0x05, 0x04, 1, 5]]);
    assert_eq!(link::read_active(&mut device), Ok(1));
    assert!(link::write_active(&mut device, 5).is_err());
}

#[test]
fn damaged_blocks_are_refused() {
    let good = Device::vulcan().blocks[&(0, 0xb0, 0)].clone();
    let mut bad_sum = good.clone();
    bad_sum[20] ^= 1;
    assert!(vulcan::Lighting::parse(bad_sum).is_err());
    assert!(vulcan::Lighting::parse(good[..370].to_vec()).is_err());
    assert!(vulcan::Lighting::parse(Vec::new()).is_err());
    assert!(vulcan::Lighting::parse(good).is_ok());
}

#[test]
fn a_change_keeps_what_the_keyboard_did_meanwhile() {
    let mut device = Device::vulcan();
    let base = read(&mut device, 3);
    let mut wanted = base.clone();
    let keyboard = wanted.as_vulcan_mut().unwrap();
    keyboard.lighting.set_effect(Effect::Breathing);
    keyboard
        .set_action(Spot::parse("fn:F5").unwrap(), Action::DISABLED)
        .unwrap();
    keyboard
        .set_macro(Spot::parse("m:1").unwrap(), copy_macro(Playback::Toggle))
        .unwrap();

    // Pendant ce temps, Fn et la molette baissent la luminosité.
    let mut dimmed = base.clone();
    dimmed
        .as_vulcan_mut()
        .unwrap()
        .lighting
        .set_percent(20)
        .unwrap();
    profile::apply(&mut device, 3, None, &dimmed, |_| Ok(())).unwrap();

    let now = profile::amend(&mut device, 3, &base, &wanted, |before| {
        assert!(before.has_same_settings(&dimmed));
        Ok(())
    })
    .unwrap();
    let keyboard = now.as_vulcan().unwrap();
    assert_eq!(keyboard.lighting.effect(), Some(Effect::Breathing));
    assert_eq!(keyboard.lighting.percent(), 20);
    assert_eq!(keyboard.macros.len(), 1);
    assert_eq!(
        keyboard.action(Spot::parse("fn:F5").unwrap()),
        Action::DISABLED
    );

    // Annuler rend l'état d'avant, sans toucher à la luminosité.
    let undone = profile::amend(&mut device, 3, &wanted, &base, |_| Ok(())).unwrap();
    assert!(undone.has_same_settings(&dimmed));
}

/// Octets relevés sur un clavier français, version 1.21.
#[test]
fn the_keyboard_tells_its_country() {
    let mut device = Device::vulcan();
    device
        .plain
        .insert(0x09, vec![0x09, 0x09, 0x79, 0x65, 0x66, 0, 3, 1, 0]);
    let region = vulcan::layout::read_region(&mut device).unwrap();
    assert_eq!(region, 3);
}
