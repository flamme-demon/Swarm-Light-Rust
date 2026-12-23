//! Réglages de la Turtle Beach Kone II filaire.

use std::collections::BTreeMap;
use std::time::Duration;

use crate::action::{Action, Place};
use crate::link::{self, Block, Error, Port, Result, Rgb, invalid};
use crate::macros::{self, Macro};
use crate::profile::Parts;

pub const STAGES: usize = 5;
pub const ZONES: usize = 3;
pub const DPI_MIN: u32 = 50;
pub const DPI_MAX: u32 = 26_000;
pub const DPI_STEP: u32 = 50;
pub const POLLING_HZ: [u16; 4] = [125, 250, 500, 1000];
pub const SPEED_MIN: u8 = 1;
pub const SPEED_MAX: u8 = 11;
pub const DEBOUNCE_MAX: u8 = 10;

/// L'appareil range la résolution sous la forme `dpi / 50 − 1`.
pub fn dpi_to_raw(dpi: u32) -> Result<u16> {
    if !(DPI_MIN..=DPI_MAX).contains(&dpi) || !dpi.is_multiple_of(DPI_STEP) {
        return invalid(format!(
            "{dpi} DPI : choisissez une valeur de {DPI_MIN} à {DPI_MAX}, par pas de {DPI_STEP}"
        ));
    }
    Ok((dpi / DPI_STEP - 1) as u16)
}

fn raw_to_dpi(raw: u16) -> u32 {
    (u32::from(raw) + 1) * DPI_STEP
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Effect {
    Off,
    Fixed,
    Blinking,
    Breathing,
    Heartbeat,
    Aimo,
    Wave,
}

impl Effect {
    pub const ALL: [Self; 7] = [
        Self::Fixed,
        Self::Wave,
        Self::Breathing,
        Self::Heartbeat,
        Self::Blinking,
        Self::Aimo,
        Self::Off,
    ];

    pub const fn code(self) -> u8 {
        match self {
            Self::Off => 0,
            Self::Fixed => 1,
            Self::Blinking => 2,
            Self::Breathing => 3,
            Self::Heartbeat => 4,
            Self::Aimo => 9,
            Self::Wave => 10,
        }
    }

    pub fn from_code(code: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|effect| effect.code() == code)
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "Éteint",
            Self::Fixed => "Fixe",
            Self::Blinking => "Clignotement",
            Self::Breathing => "Respiration",
            Self::Heartbeat => "Battement",
            Self::Aimo => "AIMO",
            Self::Wave => "Vague",
        }
    }

    pub fn parse(text: &str) -> Result<Self> {
        let wanted = crate::keys::fold(text);
        Self::ALL
            .into_iter()
            .find(|effect| crate::keys::fold(effect.label()) == wanted)
            .map_or_else(|| invalid(format!("effet « {text} » inconnu")), Ok)
    }

    pub const fn uses_zone_colors(self) -> bool {
        matches!(
            self,
            Self::Fixed | Self::Blinking | Self::Breathing | Self::Heartbeat
        )
    }

    pub const fn uses_speed(self) -> bool {
        !matches!(self, Self::Off | Self::Fixed | Self::Aimo)
    }
}

/// Bloc `06` : sensibilité, fréquence et éclairage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings(Block);

const STAGE_MASK: usize = 0x05;
const STAGE_NOW: usize = 0x06;
const DPI_X: usize = 0x07;
const DPI_Y: usize = 0x11;
const ANGLE_SNAPPING: usize = 0x1b;
const POLLING: usize = 0x1d;
const EFFECT: usize = 0x1e;
const SPEED: usize = 0x1f;
const BRIGHTNESS: usize = 0x20;
const SLEEP: usize = 0x21;
const ZONE_COLORS: usize = 0x24;
const STAGE_COLORS: usize = 0x34;

impl Settings {
    pub fn parse(bytes: Vec<u8>) -> Result<Self> {
        let settings = Self(Block::parse(bytes, 0x06, 69, false)?);
        let mask = settings.0.u8(STAGE_MASK);
        if mask == 0 || mask > 0x1f || usize::from(settings.0.u8(STAGE_NOW)) >= STAGES {
            return Err(Error::Protocol("paliers DPI incohérents".into()));
        }
        Ok(settings)
    }

    pub fn dpi(&self, stage: usize) -> u32 {
        raw_to_dpi(self.0.u16(DPI_X + 2 * stage))
    }

    /// Swarm écrit la même valeur dans les deux tableaux ; ici aussi.
    pub fn set_dpi(&mut self, stage: usize, dpi: u32) -> Result<()> {
        check_stage(stage)?;
        let raw = dpi_to_raw(dpi)?;
        self.0.put_u16(DPI_X + 2 * stage, raw);
        self.0.put_u16(DPI_Y + 2 * stage, raw);
        Ok(())
    }

    pub fn stage_enabled(&self, stage: usize) -> bool {
        self.0.u8(STAGE_MASK) & (1 << stage) != 0
    }

    pub fn set_stage_enabled(&mut self, stage: usize, on: bool) -> Result<()> {
        check_stage(stage)?;
        let mask = self.0.u8(STAGE_MASK);
        let next = if on {
            mask | 1 << stage
        } else {
            mask & !(1 << stage)
        };
        if next == 0 {
            return invalid("gardez au moins un palier actif");
        }
        self.0.put(STAGE_MASK, &[next]);
        self.leave_disabled_stage();
        Ok(())
    }

    /// Passe au premier palier actif si le palier courant ne l'est pas.
    pub fn leave_disabled_stage(&mut self) {
        if !self.stage_enabled(self.stage()) {
            let first = self.0.u8(STAGE_MASK).trailing_zeros();
            self.0.put(STAGE_NOW, &[first as u8]);
        }
    }

    pub fn stage_count(&self) -> usize {
        self.0.u8(STAGE_MASK).count_ones() as usize
    }

    /// Garde les `count` premiers paliers.
    pub fn set_stage_count(&mut self, count: usize) -> Result<()> {
        if !(1..=STAGES).contains(&count) {
            return invalid("la souris a de un à cinq paliers");
        }
        self.0.put(STAGE_MASK, &[(1u8 << count) - 1]);
        self.leave_disabled_stage();
        Ok(())
    }

    pub fn stage(&self) -> usize {
        usize::from(self.0.u8(STAGE_NOW))
    }

    pub fn set_stage(&mut self, stage: usize) -> Result<()> {
        check_stage(stage)?;
        if !self.stage_enabled(stage) {
            return invalid("ce palier est désactivé");
        }
        self.0.put(STAGE_NOW, &[stage as u8]);
        Ok(())
    }

    pub fn stage_color(&self, stage: usize) -> Rgb {
        let bytes = self.0.slice(STAGE_COLORS + 3 * stage, 3);
        Rgb(bytes[0], bytes[1], bytes[2])
    }

    pub fn set_stage_color(&mut self, stage: usize, color: Rgb) -> Result<()> {
        check_stage(stage)?;
        self.0
            .put(STAGE_COLORS + 3 * stage, &[color.0, color.1, color.2]);
        Ok(())
    }

    pub fn angle_snapping(&self) -> bool {
        self.0.u8(ANGLE_SNAPPING) != 0
    }

    pub fn set_angle_snapping(&mut self, on: bool) {
        self.0.put(ANGLE_SNAPPING, &[u8::from(on)]);
    }

    pub fn polling_hz(&self) -> Option<u16> {
        POLLING_HZ.get(usize::from(self.0.u8(POLLING))).copied()
    }

    pub fn set_polling_hz(&mut self, hz: u16) -> Result<()> {
        match POLLING_HZ.iter().position(|value| *value == hz) {
            Some(index) => {
                self.0.put(POLLING, &[index as u8]);
                Ok(())
            }
            None => invalid("la fréquence est de 125, 250, 500 ou 1000 Hz"),
        }
    }

    pub fn effect(&self) -> Option<Effect> {
        Effect::from_code(self.0.u8(EFFECT))
    }

    pub fn set_effect(&mut self, effect: Effect) {
        self.0.put(EFFECT, &[effect.code()]);
    }

    pub fn speed(&self) -> u8 {
        self.0.u8(SPEED).clamp(SPEED_MIN, SPEED_MAX)
    }

    pub fn set_speed(&mut self, speed: u8) -> Result<()> {
        if !(SPEED_MIN..=SPEED_MAX).contains(&speed) {
            return invalid("la vitesse va de 1 à 11");
        }
        self.0.put(SPEED, &[speed]);
        Ok(())
    }

    pub fn percent(&self) -> u8 {
        ((u32::from(self.0.u8(BRIGHTNESS)) * 100 + 127) / 255) as u8
    }

    pub fn set_percent(&mut self, percent: u8) -> Result<()> {
        if percent > 100 {
            return invalid("la luminosité va de 0 à 100 %");
        }
        self.0
            .put(BRIGHTNESS, &[((u32::from(percent) * 255 + 50) / 100) as u8]);
        Ok(())
    }

    /// Minutes avant extinction des diodes ; 0 = jamais.
    pub fn sleep_minutes(&self) -> u8 {
        self.0.u8(SLEEP)
    }

    pub fn set_sleep_minutes(&mut self, minutes: u8) -> Result<()> {
        if minutes > 60 {
            return invalid("la mise en veille va de 0 à 60 minutes");
        }
        self.0.put(SLEEP, &[minutes]);
        Ok(())
    }

    pub fn zone_color(&self, zone: usize) -> Rgb {
        let bytes = self.0.slice(ZONE_COLORS + 5 * zone + 2, 3);
        Rgb(bytes[0], bytes[1], bytes[2])
    }

    pub fn set_zone_color(&mut self, zone: usize, color: Rgb) -> Result<()> {
        if zone >= ZONES {
            return invalid("la souris a trois zones lumineuses");
        }
        self.0
            .put(ZONE_COLORS + 5 * zone + 2, &[color.0, color.1, color.2]);
        Ok(())
    }
}

fn check_stage(stage: usize) -> Result<()> {
    if stage < STAGES {
        Ok(())
    } else {
        invalid("le palier doit être compris entre 1 et 5")
    }
}

/// Un bouton, seul ou avec Easy-Shift[+] tenu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Button {
    pub index: usize,
    pub shift: bool,
}

pub const BUTTONS: [(&str, &str); 12] = [
    ("gauche", "Clic gauche"),
    ("droit", "Clic droit"),
    ("milieu", "Clic molette"),
    ("molette-gauche", "Molette inclinée à gauche"),
    ("molette-droite", "Molette inclinée à droite"),
    ("molette-haut", "Molette vers le haut"),
    ("molette-bas", "Molette vers le bas"),
    ("dpi-plus", "Bouton DPI +"),
    ("dpi-moins", "Bouton DPI −"),
    ("avant", "Bouton avant du pouce"),
    ("arrière", "Bouton arrière du pouce"),
    ("easy-shift", "Bouton Easy-Shift[+]"),
];

impl Button {
    pub fn all() -> impl Iterator<Item = Self> {
        [false, true]
            .into_iter()
            .flat_map(|shift| (0..12).map(move |index| Self { index, shift }))
    }

    pub const fn slot(self) -> usize {
        self.index + if self.shift { 12 } else { 0 }
    }

    pub fn label(self) -> String {
        let name = BUTTONS[self.index].1;
        if self.shift {
            format!("Easy-Shift[+] + {name}")
        } else {
            name.into()
        }
    }

    pub fn slug(self) -> String {
        let name = BUTTONS[self.index].0;
        if self.shift {
            format!("shift:{name}")
        } else {
            name.into()
        }
    }

    pub fn parse(text: &str) -> Result<Self> {
        let folded = crate::keys::fold(text);
        let (shift, name) = match folded.strip_prefix("shift:") {
            Some(name) => (true, name),
            None => (false, folded.as_str()),
        };
        BUTTONS
            .iter()
            .position(|(slug, _)| crate::keys::fold(slug) == name)
            .map_or_else(
                || invalid(format!("bouton « {text} » inconnu")),
                |index| Ok(Self { index, shift }),
            )
    }

    pub const fn place(self) -> Place {
        if self.shift {
            Place::MouseEasyShift
        } else {
            Place::MouseButton
        }
    }

    pub const fn default_action(self) -> Action {
        const DEFAULTS: [Action; 24] = [
            Action::from_code(0x0101),
            Action::from_code(0x0102),
            Action::from_code(0x0103),
            Action::from_code(0x0107),
            Action::from_code(0x0108),
            Action::from_code(0x0109),
            Action::from_code(0x010a),
            Action::from_code(0x0202),
            Action::from_code(0x0203),
            Action::from_code(0x0105),
            Action::from_code(0x0106),
            Action::from_code(0x0a01),
            Action::from_code(0x0101),
            Action::from_code(0x0102),
            Action::from_code(0x0304),
            Action::from_code(0x0302),
            Action::from_code(0x0303),
            Action::from_code(0x0307),
            Action::from_code(0x0308),
            Action::from_code(0x0802),
            Action::from_code(0x0803),
            Action::hotkey(0, 0x4b),
            Action::hotkey(0, 0x4e),
            Action::DISABLED,
        ];
        DEFAULTS[self.slot()]
    }
}

/// Tous les réglages d'un emplacement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub settings: Settings,
    buttons: Block,
    pub macros: BTreeMap<Button, Macro>,
}

const fn is_shift_key(action: Action) -> bool {
    matches!(action.code(), 0x0a01 | 0x0a04 | 0x0a05)
}

impl Profile {
    pub fn action(&self, button: Button) -> Action {
        let bytes = self.buttons.slice(3 + 4 * button.slot(), 4);
        Action([bytes[0], bytes[1], bytes[2], bytes[3]])
    }

    pub fn set_action(&mut self, button: Button, action: Action) -> Result<()> {
        if action.is_macro() {
            return invalid("choisissez la macro à poser sur ce bouton");
        }
        if let Some(entry) = action.entry()
            && !button.place().accepts(entry)
        {
            return invalid(format!(
                "{} n’accepte pas « {} »",
                button.label(),
                entry.label
            ));
        }
        if button.shift && is_shift_key(action) {
            return invalid("Easy-Shift[+] se pose sur un bouton simple");
        }
        self.change(button, action, None)
    }

    pub fn set_macro(&mut self, button: Button, content: Macro) -> Result<()> {
        content.validate()?;
        self.change(button, content.action(), Some(content))
    }

    fn change(&mut self, button: Button, action: Action, content: Option<Macro>) -> Result<()> {
        let mut next = self.clone();
        next.put(button, action);
        next.macros.remove(&button);
        if let Some(content) = content {
            next.macros.insert(button, content);
        }
        if !button.shift && is_shift_key(action) {
            // Un bouton qui tient Easy-Shift n'a pas de seconde fonction.
            let twin = Button {
                shift: true,
                ..button
            };
            next.put(twin, Action::DISABLED);
            next.macros.remove(&twin);
        }
        let click = Action::from_code(0x0101);
        if !Button::all().any(|b| !b.shift && next.action(b) == click) {
            return invalid("gardez un bouton pour le clic gauche");
        }
        *self = next;
        Ok(())
    }

    fn put(&mut self, button: Button, action: Action) {
        self.buttons.put(3 + 4 * button.slot(), &action.0);
    }

    pub fn reset_buttons(&mut self) {
        self.macros.clear();
        for button in Button::all() {
            self.put(button, button.default_action());
        }
    }

    pub fn parts(&self) -> Parts {
        Parts {
            blocks: BTreeMap::from([
                ("reglages".to_string(), self.settings.0.bytes().to_vec()),
                ("boutons".to_string(), self.buttons.bytes().to_vec()),
            ]),
            macros: self
                .macros
                .iter()
                .map(|(button, content)| (button.slug(), content.clone()))
                .collect(),
        }
    }

    pub fn from_parts(mut parts: Parts) -> Result<Self> {
        let mut take = |name: &str| {
            parts
                .blocks
                .remove(name)
                .ok_or_else(|| Error::File(format!("bloc « {name} » absent")))
        };
        let settings = Settings::parse(take("reglages")?)?;
        let buttons = Block::parse(take("boutons")?, 0x07, 101, false)?;
        let mut macros = BTreeMap::new();
        for (name, content) in parts.macros {
            macros.insert(Button::parse(&name)?, content);
        }
        Ok(Self {
            settings,
            buttons,
            macros,
        })
    }

    pub fn has_same_settings(&self, other: &Self) -> bool {
        self.settings.0.slice(5, 62) == other.settings.0.slice(5, 62)
            && self.buttons.slice(3, 96) == other.buttons.slice(3, 96)
            && self.macros == other.macros
    }

    pub fn copy_from(&mut self, other: &Self) {
        self.settings.0.put(5, other.settings.0.slice(5, 62));
        self.buttons.put(3, other.buttons.slice(3, 96));
        self.macros = other.macros.clone();
    }
}

pub fn read(port: &mut (impl Port + ?Sized), slot: u8) -> Result<Profile> {
    link::check_slot(slot)?;
    let mut block = |id, len| link::read_selected(port, [slot, 0, 0], id, len);
    let settings = Settings::parse(block(0x06, 69)?)?;
    let buttons = Block::parse(block(0x07, 101)?, 0x07, 101, false)?;
    for received in [settings.0.u8(2), buttons.u8(2)] {
        if received != slot {
            return Err(Error::Protocol(format!(
                "profil {} reçu au lieu du {}",
                received.wrapping_add(1),
                slot + 1
            )));
        }
    }
    let mut profile = Profile {
        settings,
        buttons,
        macros: BTreeMap::new(),
    };
    for button in Button::all() {
        let action = profile.action(button);
        if action.is_macro() {
            let key = button.slot() as u8;
            if let Some(content) = macros::read(port, macros::KONE, slot, key, action.0[2])? {
                profile.macros.insert(button, content);
            }
        }
    }
    Ok(profile)
}

pub fn write(
    port: &mut (impl Port + ?Sized),
    slot: u8,
    current: &Profile,
    wanted: &Profile,
) -> Result<Profile> {
    link::check_slot(slot)?;
    let mut target = current.clone();
    target.copy_from(wanted);
    for button in Button::all() {
        match (target.action(button).is_macro(), target.macros.get(&button)) {
            (true, None) => {
                return invalid(format!("la macro de {} est absente", button.label()));
            }
            (false, Some(_)) => {
                return invalid(format!("macro sans bouton sur {}", button.label()));
            }
            (true, Some(content)) => content.validate()?,
            (false, None) => {}
        }
    }

    if target.settings != current.settings {
        link::write(port, target.settings.0.bytes())?;
        port.pause(Duration::from_millis(50));
    }
    for (button, content) in &target.macros {
        if current.macros.get(button) != Some(content) {
            link::write(
                port,
                &content.encode(macros::KONE, slot, button.slot() as u8)?,
            )?;
            port.pause(Duration::from_millis(100));
        }
    }
    if target.buttons != current.buttons {
        link::write(port, target.buttons.bytes())?;
    }

    let now = read(port, slot)?;
    if now.has_same_settings(&target) {
        Ok(now)
    } else {
        Err(Error::Mismatch(format!("profil {}", slot + 1)))
    }
}

/// Hauteur à laquelle le capteur cesse de suivre. Commun à tous les profils.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LiftOff {
    Low,
    High,
    /// Valeur issue du calibrage sur la surface de l'utilisateur.
    Calibrated,
}

impl LiftOff {
    pub const ALL: [Self; 3] = [Self::Low, Self::High, Self::Calibrated];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Low => "1 mm",
            Self::High => "2 mm",
            Self::Calibrated => "Calibrée",
        }
    }
}

/// Réglages communs aux cinq profils.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sensor {
    pub lift_off: LiftOff,
    pub debounce_ms: u8,
}

pub fn read_sensor(port: &mut (impl Port + ?Sized)) -> Result<Sensor> {
    let lift = link::read_plain(port, 0x0f, 6)?;
    let lift_off = *LiftOff::ALL
        .get(usize::from(lift[2]))
        .ok_or_else(|| Error::Protocol("distance de décollage inconnue".into()))?;
    let debounce = read_debounce(port)?;
    Ok(Sensor {
        lift_off,
        debounce_ms: debounce.u8(2),
    })
}

fn read_debounce(port: &mut (impl Port + ?Sized)) -> Result<Block> {
    Block::parse(link::read_plain(port, 0x11, 17)?, 0x11, 17, false)
}

/// Le calibrage reste dans la souris : l'octet qui suit la hauteur le rappelle.
fn set_lift(port: &mut (impl Port + ?Sized), height: LiftOff) -> Result<()> {
    let recall = u8::from(height == LiftOff::Calibrated);
    link::write(port, &[0x0f, 0x06, height as u8, recall, 0, 0])
}

pub fn write_sensor(port: &mut (impl Port + ?Sized), wanted: Sensor) -> Result<Sensor> {
    if wanted.debounce_ms > DEBOUNCE_MAX {
        return invalid("l’anti-rebond va de 0 à 10 ms");
    }
    let now = read_sensor(port)?;
    if now.lift_off != wanted.lift_off {
        if let Err(error) = set_lift(port, wanted.lift_off) {
            // Jamais calibrée, la souris reste occupée jusqu'à une autre hauteur.
            set_lift(port, now.lift_off)?;
            return match error {
                Error::Timeout | Error::Refused if wanted.lift_off == LiftOff::Calibrated => {
                    invalid("calibrez d’abord la souris sur votre tapis")
                }
                other => Err(other),
            };
        }
        port.pause(Duration::from_millis(50));
    }
    if now.debounce_ms != wanted.debounce_ms {
        let mut block = read_debounce(port)?;
        block.put(2, &[wanted.debounce_ms]);
        link::write(port, block.bytes())?;
    }
    let after = read_sensor(port)?;
    if after == wanted {
        Ok(after)
    } else {
        Err(Error::Mismatch("capteur".into()))
    }
}

/// Durée laissée à l'utilisateur pour décrire ses cercles.
const CALIBRATION_SECONDS: usize = 60;

/// Mesure la surface pendant que l'utilisateur déplace la souris en cercles.
///
/// La souris reste occupée tant qu'elle mesure. Sans résultat, la hauteur de
/// décollage d'avant est remise.
pub fn calibrate(port: &mut (impl Port + ?Sized)) -> Result<Sensor> {
    let before = read_sensor(port)?.lift_off;
    port.set(&[0x0f, 0x06, LiftOff::Calibrated as u8, 0xff, 0, 0])?;
    let measured = link::wait_done(port, Duration::from_secs(1), CALIBRATION_SECONDS)
        .and_then(|()| set_lift(port, LiftOff::Calibrated));
    match measured {
        Ok(()) => read_sensor(port),
        Err(error) => {
            set_lift(port, before).or_else(|_| set_lift(port, LiftOff::Low))?;
            Err(match error {
                Error::Timeout | Error::Refused => Error::Invalid(
                    "le calibrage n’a pas abouti : recommencez en décrivant de grands cercles, sans soulever la souris".into(),
                ),
                other => other,
            })
        }
    }
}

/// Efface les cinq profils et rétablit les réglages de sortie d'usine.
pub fn factory_reset(port: &mut (impl Port + ?Sized)) -> Result<()> {
    link::write(port, &[0x09, 0x09, 0x01, 0, 0, 0, 0, 0, 0])
}

pub fn set_easy_shift(port: &mut (impl Port + ?Sized), pressed: bool, locked: bool) -> Result<()> {
    let mut report = [0u8; 16];
    report[..4].copy_from_slice(&[0x10, 0x10, u8::from(pressed), u8::from(locked)]);
    link::write(port, &report)
}
