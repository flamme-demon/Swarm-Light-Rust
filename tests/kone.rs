mod common;

use common::Device;
use peripheriques_linux::DeviceModel;
use peripheriques_linux::action::{Action, Playback};
use peripheriques_linux::kone::{self, Button, Effect, LiftOff, Sensor};
use peripheriques_linux::link::{Rgb, sum};
use peripheriques_linux::macros::Macro;
use peripheriques_linux::profile::{self, Profile};

const MODEL: DeviceModel = DeviceModel::KoneIi;

fn button(name: &str) -> Button {
    Button::parse(name).unwrap()
}

#[test]
fn reads_the_real_settings() {
    let mut device = Device::kone();
    let profile = kone::read(&mut device, 0).unwrap();
    let s = &profile.settings;
    assert_eq!(
        [0, 1, 2, 3, 4].map(|stage| s.dpi(stage)),
        [400, 800, 1200, 1600, 3200]
    );
    assert_eq!(s.stage(), 4);
    assert_eq!(s.polling_hz(), Some(1000));
    assert_eq!(s.effect(), Some(Effect::Aimo));
    assert_eq!(s.sleep_minutes(), 15);
    assert_eq!(s.zone_color(0), Rgb(0x43, 0xa3, 0xec));
    assert_eq!(s.stage_color(4), Rgb(0x9d, 0x14, 0xff));
    for button in Button::all() {
        assert_eq!(
            profile.action(button),
            button.default_action(),
            "{}",
            button.label()
        );
        assert_eq!(Button::parse(&button.slug()).unwrap(), button);
    }
}

#[test]
fn settings_are_written_in_one_block() {
    let mut device = Device::kone();
    let before = Profile::read(&mut device, MODEL, 0).unwrap();
    let mut wanted = before.clone();
    let s = &mut wanted.as_kone_mut().unwrap().settings;
    s.set_dpi(1, 26_000).unwrap();
    s.set_stage_enabled(4, false).unwrap();
    s.set_polling_hz(500).unwrap();
    s.set_angle_snapping(true);
    s.set_effect(Effect::Wave);
    s.set_zone_color(2, Rgb(9, 8, 7)).unwrap();
    // Le palier choisi venait d'être désactivé : le premier actif le remplace.
    assert_eq!(s.stage(), 0);
    profile::apply(&mut device, 0, Some(&before), &wanted, |_| Ok(())).unwrap();
    assert_eq!(device.writes.len(), 1);
    let sent = &device.writes[0];
    assert_eq!(sent[..7], [0x06, 0x45, 0, 6, 6, 0x0f, 0]);
    assert_eq!(sent[9..11], 519u16.to_le_bytes());
    assert_eq!(sent[9..11], sent[0x13..0x15]);
    assert_eq!((sent[0x1b], sent[0x1d], sent[0x1e]), (1, 2, 10));
    assert_eq!(sent[0x2e..0x33], [9, 0xff, 9, 8, 7]);
    assert_eq!(sum(&sent[..67]), u16::from_le_bytes([sent[67], sent[68]]));
}

#[test]
fn values_out_of_range_never_leave() {
    let mut profile = kone::read(&mut Device::kone(), 0).unwrap();
    let s = &mut profile.settings;
    let before = s.clone();
    for dpi in [0, 49, 75, 26_050] {
        assert!(s.set_dpi(0, dpi).is_err(), "{dpi}");
    }
    assert!(s.set_dpi(5, 800).is_err());
    assert!(s.set_polling_hz(2000).is_err());
    assert!(s.set_speed(0).is_err() && s.set_speed(12).is_err());
    assert!(s.set_percent(101).is_err());
    assert_eq!(*s, before);
    for stage in 0..4 {
        s.set_stage_enabled(stage, false).unwrap();
    }
    assert!(s.set_stage_enabled(4, false).is_err());
}

#[test]
fn a_left_click_always_remains() {
    let mut profile = kone::read(&mut Device::kone(), 0).unwrap();
    let click = Action::from_code(0x0101);
    assert!(
        profile
            .set_action(button("gauche"), Action::DISABLED)
            .is_err()
    );
    profile.set_action(button("droit"), click).unwrap();
    profile
        .set_action(button("gauche"), Action::from_code(0x0102))
        .unwrap();
}

#[test]
fn an_easy_shift_button_loses_its_second_function() {
    let mut profile = kone::read(&mut Device::kone(), 0).unwrap();
    let second = button("shift:dpi-plus");
    assert_ne!(profile.action(second), Action::DISABLED);
    profile
        .set_action(button("dpi-plus"), Action::from_code(0x0a01))
        .unwrap();
    assert_eq!(profile.action(second), Action::DISABLED);
    assert!(
        profile
            .set_action(second, Action::from_code(0x0a01))
            .is_err()
    );
}

#[test]
fn buttons_shortcut_and_macro_round_trip() {
    let mut device = Device::kone();
    let mut wanted = Profile::read(&mut device, MODEL, 2).unwrap();
    let mouse = wanted.as_kone_mut().unwrap();
    let mut content = Macro::new("Rafale");
    content.playback = Playback::WhileHeld;
    content.tap(0x14, 0);
    content.tap(0x1a, 5_000);
    mouse
        .set_macro(button("shift:arrière"), content.clone())
        .unwrap();
    mouse
        .set_action(button("avant"), Action::parse("ctrl+maj+t", false).unwrap())
        .unwrap();
    mouse
        .set_action(
            button("dpi-moins"),
            Action::parse("visée:400", false).unwrap(),
        )
        .unwrap();
    let now = profile::apply(&mut device, 2, None, &wanted, |_| Ok(())).unwrap();
    assert_eq!(
        device.writes.iter().map(|w| w[0]).collect::<Vec<_>>(),
        [0x08, 0x07]
    );
    assert_eq!(device.writes[0][..5], [0x08, 0x13, 0x04, 2, 22]);
    let mouse = now.as_kone().unwrap();
    assert_eq!(mouse.macros[&button("shift:arrière")], content);
    assert_eq!(mouse.action(button("avant")), Action([0, 0x17, 0x03, 0x06]));
    assert_eq!(
        mouse.action(button("dpi-moins")),
        Action([0, 7, 0x0c, 0x02])
    );
}

#[test]
fn sensor_settings_are_shared_by_all_profiles() {
    let mut device = Device::kone();
    let now = kone::read_sensor(&mut device).unwrap();
    assert_eq!(
        now,
        Sensor {
            lift_off: LiftOff::Low,
            debounce_ms: 10
        }
    );
    let wanted = Sensor {
        lift_off: LiftOff::High,
        debounce_ms: 4,
    };
    assert_eq!(kone::write_sensor(&mut device, wanted), Ok(wanted));
    assert_eq!(device.writes[0], [0x0f, 6, 1, 0, 0, 0]);
    assert_eq!(device.writes[1][..3], [0x11, 0x11, 4]);
    assert!(
        kone::write_sensor(
            &mut device,
            Sensor {
                debounce_ms: 11,
                ..wanted
            }
        )
        .is_err()
    );
}

#[test]
fn calibration_follows_the_original_sequence() {
    let mut device = Device::kone();
    device.busy = 40;
    let sensor = kone::calibrate(&mut device).unwrap();
    assert_eq!(sensor.lift_off, LiftOff::Calibrated);
    assert_eq!(
        device.writes,
        [[0x0f, 6, 2, 0xff, 0, 0], [0x0f, 6, 2, 1, 0, 0]]
    );
}

#[test]
fn a_stored_calibration_is_recalled_or_asked_for() {
    let mut device = Device::kone();
    let wanted = Sensor {
        lift_off: LiftOff::Calibrated,
        debounce_ms: 10,
    };
    assert_eq!(kone::write_sensor(&mut device, wanted), Ok(wanted));
    assert_eq!(device.writes, [[0x0f, 6, 2, 1, 0, 0]]);

    let mut never = Device::kone();
    never.refuse_write = Some(0);
    assert!(kone::write_sensor(&mut never, wanted).is_err());
    assert_eq!(never.writes[1], [0x0f, 6, 0, 0, 0, 0]);
}

#[test]
fn a_failed_calibration_puts_the_height_back() {
    let mut device = Device::kone();
    device.refuse_write = Some(0);
    assert!(kone::calibrate(&mut device).is_err());
    assert_eq!(device.writes[1], [0x0f, 6, 0, 0, 0, 0]);
    let sensor = kone::read_sensor(&mut device).unwrap();
    assert_eq!(sensor.lift_off, LiftOff::Low);
}

#[test]
fn factory_reset_sends_the_documented_command_once() {
    let mut device = Device::kone();
    kone::factory_reset(&mut device).unwrap();
    assert_eq!(device.writes, [[9, 9, 1, 0, 0, 0, 0, 0, 0]]);
}
