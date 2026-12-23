//! Réglages du ROCCAT Vulcan Pro pleine taille.

pub mod keys;
pub mod layout;

use std::collections::BTreeMap;
use std::time::Duration;

use crate::action::{Action, Place};
use crate::link::{self, Block, Error, Port, Result, Rgb, invalid};
use crate::macros::{self, Macro};
use crate::profile::Parts;

pub const LED_COUNT: usize = 120;
pub const LEVEL_MAX: u8 = 0x45;
pub const SPEED_MIN: u8 = 1;
pub const SPEED_MAX: u8 = 11;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Effect {
    Fixed,
    Snake,
    Breathing,
    Heartbeat,
    Aimo,
    Wave,
    CycleFixed,
    CycleBreathing,
    CycleHeartbeat,
    TypingFade,
    TypingRipple,
}

impl Effect {
    pub const ALL: [Self; 11] = [
        Self::Fixed,
        Self::Wave,
        Self::Breathing,
        Self::Heartbeat,
        Self::Snake,
        Self::Aimo,
        Self::CycleFixed,
        Self::CycleBreathing,
        Self::CycleHeartbeat,
        Self::TypingFade,
        Self::TypingRipple,
    ];

    pub const fn code(self) -> u8 {
        match self {
            Self::Fixed => 0x01,
            Self::Snake => 0x06,
            Self::Breathing => 0x07,
            Self::Heartbeat => 0x08,
            Self::Aimo => 0x09,
            Self::Wave => 0x0a,
            Self::CycleFixed => 0x0d,
            Self::CycleBreathing => 0x0e,
            Self::CycleHeartbeat => 0x0f,
            Self::TypingFade => 0x11,
            Self::TypingRipple => 0x12,
        }
    }

    pub fn from_code(code: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|effect| effect.code() == code)
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Fixed => "Fixe",
            Self::Snake => "Serpent",
            Self::Breathing => "Respiration",
            Self::Heartbeat => "Battement",
            Self::Aimo => "AIMO",
            Self::Wave => "Vague",
            Self::CycleFixed => "Cycle de couleurs",
            Self::CycleBreathing => "Cycle et respiration",
            Self::CycleHeartbeat => "Cycle et battement",
            Self::TypingFade => "Fondu à la frappe",
            Self::TypingRipple => "Onde à la frappe",
        }
    }

    pub fn parse(text: &str) -> Result<Self> {
        let wanted = crate::keys::fold(text);
        Self::ALL
            .into_iter()
            .find(|effect| crate::keys::fold(effect.label()) == wanted)
            .map_or_else(|| invalid(format!("effet « {text} » inconnu")), Ok)
    }

    /// Couleurs posées touche par touche.
    pub const fn uses_key_colors(self) -> bool {
        matches!(self, Self::Fixed | Self::Breathing | Self::Heartbeat)
    }

    pub const fn follows_typing(self) -> bool {
        matches!(self, Self::TypingFade | Self::TypingRipple)
    }

    /// Le clavier n'affiche seul que « Fixe » et « Vague ».
    pub const fn needs_computer(self) -> bool {
        !matches!(self, Self::Fixed | Self::Wave)
    }

    pub const fn uses_theme(self) -> bool {
        matches!(
            self,
            Self::Wave | Self::Snake | Self::TypingFade | Self::TypingRipple
        )
    }

    pub const fn uses_speed(self) -> bool {
        !matches!(self, Self::Fixed | Self::Aimo)
    }
}

/// Dégradés à trois couleurs proposés par l'application d'origine.
pub const THEMES: [(&str, [Rgb; 3]); 10] = [
    ("Braise", [rgb(0xff0000), rgb(0xff5000), rgb(0xffe68c)]),
    ("Océan", [rgb(0x0000ff), rgb(0x4b4bff), rgb(0x9696ff)]),
    ("Améthyste", [rgb(0x5a13ff), rgb(0x9d14ff), rgb(0xaf0ddb)]),
    ("Fuchsia", [rgb(0xc50bdc), rgb(0xf17fff), rgb(0xd00157)]),
    ("Miel", [rgb(0xf6ff39), rgb(0xf9c200), rgb(0xf56800)]),
    ("Prairie", [rgb(0xc8ff00), rgb(0x64ff05), rgb(0x00ff0a)]),
    ("Menthe", [rgb(0x00ff00), rgb(0x00ff32), rgb(0x00ff64)]),
    ("Pêche", [rgb(0xf54c6c), rgb(0xf67e47), rgb(0xf9c200)]),
    ("Lagon", [rgb(0x0000ff), rgb(0x007f98), rgb(0x00ff32)]),
    ("Rose", [rgb(0xf4006b), rgb(0xf40000), rgb(0xf678a5)]),
];

const fn rgb(value: u32) -> Rgb {
    Rgb::from_u32(value)
}

/// Bloc `11` : effet, vitesse, luminosité, dégradé et couleur de chaque touche.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lighting(Block);

const fn led_offset(led: usize) -> usize {
    9 + 36 * (led / 12) + led % 12
}

impl Lighting {
    pub fn parse(bytes: Vec<u8>) -> Result<Self> {
        let block = Block::parse(bytes, 0x11, 371, true)?;
        if block.u8(6) > LEVEL_MAX {
            return Err(Error::Protocol("luminosité hors plage".into()));
        }
        Ok(Self(block))
    }

    pub fn effect(&self) -> Option<Effect> {
        Effect::from_code(self.0.u8(4))
    }

    pub fn set_effect(&mut self, effect: Effect) {
        self.0.put(4, &[effect.code()]);
    }

    pub fn speed(&self) -> u8 {
        self.0.u8(5).clamp(SPEED_MIN, SPEED_MAX)
    }

    pub fn set_speed(&mut self, speed: u8) -> Result<()> {
        if !(SPEED_MIN..=SPEED_MAX).contains(&speed) {
            return invalid("la vitesse va de 1 à 11");
        }
        self.0.put(5, &[speed]);
        Ok(())
    }

    pub fn level(&self) -> u8 {
        self.0.u8(6)
    }

    pub fn percent(&self) -> u8 {
        ((u32::from(self.level()) * 100 + u32::from(LEVEL_MAX) / 2) / u32::from(LEVEL_MAX)) as u8
    }

    pub fn set_percent(&mut self, percent: u8) -> Result<()> {
        if percent > 100 {
            return invalid("la luminosité va de 0 à 100 %");
        }
        let level = (u32::from(percent) * u32::from(LEVEL_MAX) + 50) / 100;
        self.0.put(6, &[level as u8]);
        Ok(())
    }

    pub fn theme(&self) -> usize {
        usize::from(self.0.u8(7) & 0x7f).min(THEMES.len() - 1)
    }

    /// Le bit 7 est toujours à 1 dans les blocs relevés : il est conservé.
    pub fn set_theme(&mut self, theme: usize) -> Result<()> {
        if theme >= THEMES.len() {
            return invalid("dégradé inconnu");
        }
        self.0.put(7, &[self.0.u8(7) & 0x80 | theme as u8]);
        Ok(())
    }

    pub fn color(&self, led: u8) -> Rgb {
        let at = led_offset(usize::from(led));
        Rgb(self.0.u8(at), self.0.u8(at + 12), self.0.u8(at + 24))
    }

    pub fn set_color(&mut self, led: u8, color: Rgb) {
        let at = led_offset(usize::from(led));
        self.0.put(at, &[color.0]);
        self.0.put(at + 12, &[color.1]);
        self.0.put(at + 24, &[color.2]);
    }

    pub fn fill(&mut self, color: Rgb) {
        for key in keys::every() {
            self.set_color(key.led, color);
        }
    }

    pub fn bytes(&self) -> &[u8] {
        self.0.bytes()
    }
}

/// Zones du clavier dont la fonction se règle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Zone {
    /// Rangée F1 à Pause, seule puis avec Fn.
    Function,
    /// M1 à M6 (bloc Inser à Page bas) et la molette.
    MacroKeys,
    /// Vingt touches de gauche, avec Easy-Shift[+].
    EasyShift,
    Caps,
}

const FUNCTION_IDS: [u8; 15] = [2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
const MACRO_IDS: [u8; 6] = [37, 38, 39, 59, 60, 61];
const EASY_SHIFT_IDS: [u8; 20] = [
    23, 24, 25, 26, 27, 46, 47, 48, 49, 50, 68, 69, 70, 71, 72, 88, 89, 90, 91, 92,
];
const KNOB_LABELS: [&str; 4] = [
    "Molette + (mode lumière)",
    "Molette − (mode lumière)",
    "Molette + (mode volume)",
    "Molette − (mode volume)",
];

impl Zone {
    pub const ALL: [Self; 4] = [Self::Function, Self::MacroKeys, Self::EasyShift, Self::Caps];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Function => "Touches F et Fn",
            Self::MacroKeys => "M1 à M6 et molette",
            Self::EasyShift => "Avec Easy-Shift[+]",
            Self::Caps => "Verr. maj.",
        }
    }

    pub const fn slug(self) -> &'static str {
        match self {
            Self::Function => "fn",
            Self::MacroKeys => "m",
            Self::EasyShift => "shift",
            Self::Caps => "verrmaj",
        }
    }

    pub const fn count(self) -> usize {
        match self {
            Self::Function => 30,
            Self::MacroKeys => 10,
            Self::EasyShift => 20,
            Self::Caps => 1,
        }
    }

    pub const fn place(self) -> Place {
        match self {
            Self::Function => Place::KeyFunction,
            Self::MacroKeys => Place::KeyMacroZone,
            Self::EasyShift => Place::KeyEasyShift,
            Self::Caps => Place::CapsLock,
        }
    }

    const fn select(self) -> u8 {
        match self {
            Self::Caps => 0xa2,
            Self::Function => 0xa3,
            Self::MacroKeys => 0xa4,
            Self::EasyShift => 0xa5,
        }
    }

    const fn report(self) -> (u8, usize) {
        match self {
            Self::Caps => (0x07, 11),
            Self::Function => (0x0a, 125),
            Self::MacroKeys => (0x0b, 45),
            Self::EasyShift => (0x0c, 85),
        }
    }
}

/// Une touche réglable : sa zone et son rang dans le bloc de cette zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Spot {
    pub zone: Zone,
    pub index: usize,
}

impl Spot {
    pub fn all() -> impl Iterator<Item = Self> {
        Zone::ALL
            .into_iter()
            .flat_map(|zone| (0..zone.count()).map(move |index| Self { zone, index }))
    }

    /// Touche physique, absente pour la molette.
    pub fn key(self) -> Option<&'static keys::Key> {
        keys::by_id(match self.zone {
            Zone::Function => FUNCTION_IDS[self.index % 15],
            Zone::MacroKeys => *MACRO_IDS.get(self.index)?,
            Zone::EasyShift => EASY_SHIFT_IDS[self.index],
            Zone::Caps => 67,
        })
    }

    pub fn label(self) -> String {
        let key = self.key().map_or("", |key| key.label);
        match self.zone {
            Zone::Function if self.index < 15 => key.into(),
            Zone::Function => format!("Fn + {key}"),
            Zone::MacroKeys => match KNOB_LABELS.get(self.index.wrapping_sub(6)) {
                Some(label) => (*label).into(),
                None => format!("M{} · {key}", self.index + 1),
            },
            Zone::EasyShift => format!("Easy-Shift[+] + {key}"),
            Zone::Caps => key.into(),
        }
    }

    pub fn can_hold_macro(self) -> bool {
        self.zone.place().accepts_macro() && self.key().is_some()
    }

    /// Retrouve `fn:F5`, `f:F5`, `m:3`, `molette:1`, `shift:A` ou `verrmaj`.
    pub fn parse(text: &str) -> Result<Self> {
        let unknown = || Error::Invalid(format!("touche « {text} » inconnue"));
        let folded = crate::keys::fold(text);
        if folded == "verrmaj" {
            return Ok(Self {
                zone: Zone::Caps,
                index: 0,
            });
        }
        let (zone, rest) = text.split_once(':').ok_or_else(unknown)?;
        let number = || rest.trim().parse::<usize>().ok().filter(|n| *n >= 1);
        let find = |ids: &[u8]| {
            let id = keys::by_name(rest)?.id;
            ids.iter().position(|candidate| *candidate == id)
        };
        let spot = match crate::keys::fold(zone).as_str() {
            "f" => find(&FUNCTION_IDS).map(|index| (Zone::Function, index)),
            "fn" => find(&FUNCTION_IDS).map(|index| (Zone::Function, index + 15)),
            "m" => number()
                .filter(|n| *n <= 6)
                .map(|n| (Zone::MacroKeys, n - 1)),
            "molette" => number()
                .filter(|n| *n <= 4)
                .map(|n| (Zone::MacroKeys, n + 5)),
            "shift" => find(&EASY_SHIFT_IDS).map(|index| (Zone::EasyShift, index)),
            _ => None,
        };
        spot.map(|(zone, index)| Self { zone, index })
            .ok_or_else(unknown)
    }

    pub fn slug(self) -> String {
        let key = self.key().map_or("", |key| key.label);
        match self.zone {
            Zone::Function if self.index < 15 => format!("f:{key}"),
            Zone::Function => format!("fn:{key}"),
            Zone::MacroKeys if self.index < 6 => format!("m:{}", self.index + 1),
            Zone::MacroKeys => format!("molette:{}", self.index - 5),
            Zone::EasyShift => format!("shift:{key}"),
            Zone::Caps => "verrmaj".into(),
        }
    }

    pub fn default_action(self) -> Action {
        const FN: [u16; 15] = [
            0x0804, 0x0805, 0x0806, 0x0807, 0x0310, 0x0309, 0x0312, 0x0311, 0x0302, 0x0305, 0x0304,
            0x0303, 0x0c46, 0x080b, 0x0c48,
        ];
        const KNOB: [u16; 4] = [0x0809, 0x080a, 0x0307, 0x0308];
        const SHIFT: [u8; 20] = [
            0x1e, 0x1f, 0x20, 0x21, 0x22, 0x14, 0x1a, 0x08, 0x15, 0x17, 0x04, 0x16, 0x07, 0x09,
            0x0a, 0x1d, 0x1b, 0x06, 0x19, 0x05,
        ];
        match self.zone {
            Zone::Function if self.index < 15 => Action::remap(0x3a + self.index as u8),
            Zone::Function => Action::from_code(FN[self.index - 15]),
            Zone::MacroKeys if self.index < 6 => Action::remap(0x49 + self.index as u8),
            Zone::MacroKeys => Action::from_code(KNOB[self.index - 6]),
            Zone::EasyShift => Action::remap(SHIFT[self.index]),
            Zone::Caps => Action::from_code(0x0a0b),
        }
    }
}

/// Tous les réglages d'un emplacement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub lighting: Lighting,
    zones: BTreeMap<Zone, Block>,
    game: Block,
    pub macros: BTreeMap<Spot, Macro>,
}

impl Profile {
    pub fn action(&self, spot: Spot) -> Action {
        let at = 3 + 4 * spot.index;
        let bytes = self.zones[&spot.zone].slice(at, 4);
        Action([bytes[0], bytes[1], bytes[2], bytes[3]])
    }

    pub fn set_action(&mut self, spot: Spot, action: Action) -> Result<()> {
        let place = spot.zone.place();
        if action.is_macro() {
            return invalid("choisissez la macro à poser sur cette touche");
        }
        if let Some(entry) = action.entry()
            && !place.accepts(entry)
        {
            return invalid(format!(
                "{} n’accepte pas « {} »",
                spot.label(),
                entry.label
            ));
        }
        if spot.zone == Zone::Caps
            && ![Action::from_code(0x0a0b), Action::remap(0x39)].contains(&action)
        {
            return invalid("Verr. maj. sert soit d’Easy-Shift[+], soit de verrouillage");
        }
        self.macros.remove(&spot);
        self.put(spot, action);
        Ok(())
    }

    pub fn set_macro(&mut self, spot: Spot, content: Macro) -> Result<()> {
        if !spot.can_hold_macro() {
            return invalid(format!("{} ne peut pas lancer de macro", spot.label()));
        }
        content.validate()?;
        self.put(spot, content.action());
        self.macros.insert(spot, content);
        Ok(())
    }

    fn put(&mut self, spot: Spot, action: Action) {
        if let Some(block) = self.zones.get_mut(&spot.zone) {
            block.put(3 + 4 * spot.index, &action.0);
        }
    }

    /// Code envoyé par la touche quand le mode jeu est actif ; 0 = muette.
    pub fn game_usage(&self, key: &keys::Key) -> u8 {
        usize::from(key.matrix)
            .checked_sub(12)
            .map_or(key.usage, |at| self.game.u8(at))
    }

    pub fn set_game_usage(&mut self, key: &keys::Key, usage: u8) -> Result<()> {
        if !key.remappable {
            return invalid(format!("{} ne se règle pas en mode jeu", key.label));
        }
        self.game.put(usize::from(key.matrix) - 12, &[usage]);
        Ok(())
    }

    pub fn reset_keys(&mut self) {
        for spot in Spot::all() {
            self.macros.remove(&spot);
            self.put(spot, spot.default_action());
        }
        for key in keys::KEYS.iter().filter(|key| key.remappable) {
            self.game.put(usize::from(key.matrix) - 12, &[key.usage]);
        }
    }

    pub fn parts(&self) -> Parts {
        let mut blocks = BTreeMap::from([
            ("eclairage".to_string(), self.lighting.bytes().to_vec()),
            ("mode-jeu".to_string(), self.game.bytes().to_vec()),
        ]);
        for (zone, block) in &self.zones {
            blocks.insert(format!("zone-{}", zone.slug()), block.bytes().to_vec());
        }
        let macros = self
            .macros
            .iter()
            .map(|(spot, content)| (spot.slug(), content.clone()))
            .collect();
        Parts { blocks, macros }
    }

    pub fn from_parts(mut parts: Parts) -> Result<Self> {
        let mut take = |name: &str| {
            parts
                .blocks
                .remove(name)
                .ok_or_else(|| Error::File(format!("bloc « {name} » absent")))
        };
        let lighting = Lighting::parse(take("eclairage")?)?;
        let game = game_block(take("mode-jeu")?)?;
        let mut zones = BTreeMap::new();
        for zone in Zone::ALL {
            let (id, len) = zone.report();
            let bytes = take(&format!("zone-{}", zone.slug()))?;
            zones.insert(zone, Block::parse(bytes, id, len, false)?);
        }
        let mut macros = BTreeMap::new();
        for (name, content) in parts.macros {
            macros.insert(Spot::parse(&name)?, content);
        }
        Ok(Self {
            lighting,
            zones,
            game,
            macros,
        })
    }

    pub fn has_same_settings(&self, other: &Self) -> bool {
        self.lighting.0.slice(4, 365) == other.lighting.0.slice(4, 365)
            && self.game.slice(4, 128) == other.game.slice(4, 128)
            && Zone::ALL.into_iter().all(|zone| {
                let len = 4 * zone.count();
                self.zones[&zone].slice(3, len) == other.zones[&zone].slice(3, len)
            })
            && self.macros == other.macros
    }

    /// Reprend le contenu d'un autre profil sans toucher aux octets d'en-tête.
    pub fn copy_from(&mut self, other: &Self) {
        self.lighting.0.put(4, other.lighting.0.slice(4, 365));
        self.game.put(4, other.game.slice(4, 128));
        for zone in Zone::ALL {
            if let Some(block) = self.zones.get_mut(&zone) {
                block.put(3, other.zones[&zone].slice(3, 4 * zone.count()));
            }
        }
        self.macros = other.macros.clone();
    }
}

fn game_block(bytes: Vec<u8>) -> Result<Block> {
    Block::parse(bytes, 0x06, 134, false)
}

pub fn read_lighting(port: &mut (impl Port + ?Sized), slot: u8) -> Result<Lighting> {
    link::check_slot(slot)?;
    let lighting = Lighting::parse(link::read_selected(port, [slot, 0xb0, 0], 0x11, 371)?)?;
    expect_slot(lighting.0.u8(3), slot)?;
    Ok(lighting)
}

fn expect_slot(received: u8, wanted: u8) -> Result<()> {
    if received == wanted {
        Ok(())
    } else {
        Err(Error::Protocol(format!(
            "profil {} reçu au lieu du {}",
            received.wrapping_add(1),
            wanted + 1
        )))
    }
}

pub fn read(port: &mut (impl Port + ?Sized), slot: u8) -> Result<Profile> {
    let lighting = read_lighting(port, slot)?;
    let game = game_block(link::read_selected(port, [slot, 0xa1, 0], 0x06, 134)?)?;
    expect_slot(game.u8(2), slot)?;
    let mut zones = BTreeMap::new();
    for zone in Zone::ALL {
        let (id, len) = zone.report();
        let bytes = link::read_selected(port, [slot, zone.select(), 0], id, len)?;
        let block = Block::parse(bytes, id, len, false)?;
        expect_slot(block.u8(2), slot)?;
        zones.insert(zone, block);
    }
    let mut profile = Profile {
        lighting,
        zones,
        game,
        macros: BTreeMap::new(),
    };
    for spot in Spot::all().filter(|spot| spot.can_hold_macro()) {
        let action = profile.action(spot);
        if let (true, Some(key)) = (action.is_macro(), spot.key()) {
            let found = macros::read(port, macros::VULCAN, slot, key.matrix, action.0[2])?;
            if let Some(content) = found {
                profile.macros.insert(spot, content);
            }
        }
    }
    Ok(profile)
}

/// Écrit ce qui change entre `current` (lu à l'instant) et `wanted`, relit tout
/// et compare.
pub fn write(
    port: &mut (impl Port + ?Sized),
    slot: u8,
    current: &Profile,
    wanted: &Profile,
) -> Result<Profile> {
    link::check_slot(slot)?;
    let mut target = current.clone();
    target.copy_from(wanted);
    for (spot, content) in &target.macros {
        if !target.action(*spot).is_macro() {
            return invalid(format!("macro sans touche sur {}", spot.label()));
        }
        content.validate()?;
    }
    for spot in Spot::all().filter(|spot| target.action(*spot).is_macro()) {
        if !target.macros.contains_key(&spot) {
            return invalid(format!("la macro de {} est absente", spot.label()));
        }
    }

    // Les macros partent d'abord : une touche ne pointe jamais vers du vide.
    for (spot, content) in &target.macros {
        if current.macros.get(spot) != Some(content)
            && let Some(key) = spot.key()
        {
            link::write(port, &content.encode(macros::VULCAN, slot, key.matrix)?)?;
            port.pause(Duration::from_millis(100));
        }
    }
    if target.game != current.game {
        link::write(port, target.game.bytes())?;
    }
    for zone in [Zone::Caps, Zone::Function, Zone::EasyShift] {
        write_zone(port, zone, current, &target)?;
    }
    if target.lighting != current.lighting {
        link::write(port, target.lighting.bytes())?;
    }
    write_zone(port, Zone::MacroKeys, current, &target)?;

    let now = read(port, slot)?;
    if now.has_same_settings(&target) {
        Ok(now)
    } else {
        Err(Error::Mismatch(format!("profil {}", slot + 1)))
    }
}

fn write_zone(
    port: &mut (impl Port + ?Sized),
    zone: Zone,
    current: &Profile,
    target: &Profile,
) -> Result<()> {
    if target.zones[&zone] == current.zones[&zone] {
        return Ok(());
    }
    link::write(port, target.zones[&zone].bytes())
}

/// Active ou rend la main sur les effets calculés par l'ordinateur.
pub fn set_direct_mode(port: &mut (impl Port + ?Sized), on: bool) -> Result<()> {
    link::write(port, &[0x0e, 0x05, u8::from(on), 0, 0])
}

/// Verrou Easy-Shift[+] partagé entre appareils.
pub fn set_easy_shift(port: &mut (impl Port + ?Sized), pressed: bool, locked: bool) -> Result<()> {
    let mut report = [0u8; 16];
    report[..4].copy_from_slice(&[0x10, 0x10, u8::from(pressed), u8::from(locked)]);
    link::write(port, &report)
}
