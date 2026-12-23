//! Gravures et forme du clavier selon son pays.
//!
//! Une touche garde son numéro, sa diode et ses réglages dans toutes les
//! dispositions : seuls le dessin et les noms changent.

use super::keys::{self, KEYS, Key, US_BACKSLASH};
use crate::link::{self, Port, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Layout {
    #[default]
    French,
    Belgian,
    American,
    British,
    Spanish,
    Italian,
    Nordic,
    German,
    Swiss,
}

/// Touche dessinée : gravure et place, en largeurs de touche.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cap {
    pub key: &'static Key,
    pub label: &'static str,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Premier numéro de chacune des quatre rangées gravées.
const ROWS: [u8; 4] = [22, 46, 68, 87];

/// Numéro, puis gravure française, anglaise et allemande.
const NAMED: [(u8, [&str; 3]); 45] = [
    (1, ["Échap", "Esc", "Esc"]),
    (14, ["Impr", "PrtSc", "Druck"]),
    (15, ["Arrêt", "ScrLk", "Rollen"]),
    (16, ["Pause", "Pause", "Pause"]),
    (36, ["Retour", "Backspace", "Rück"]),
    (37, ["Inser", "Ins", "Einfg"]),
    (38, ["Début", "Home", "Pos1"]),
    (39, ["Pg↑", "PgUp", "Bild↑"]),
    (40, ["Verr", "Num", "Num"]),
    (41, ["/", "/", "/"]),
    (42, ["×", "×", "×"]),
    (43, ["−", "−", "−"]),
    (45, ["Tab", "Tab", "Tab"]),
    (59, ["Suppr", "Del", "Entf"]),
    (60, ["Fin", "End", "Ende"]),
    (61, ["Pg↓", "PgDn", "Bild↓"]),
    (62, ["7", "7", "7"]),
    (63, ["8", "8", "8"]),
    (64, ["9", "9", "9"]),
    (65, ["+", "+", "+"]),
    (67, ["Verr.maj", "Caps", "Caps"]),
    (80, ["Entrée", "Enter", "Enter"]),
    (81, ["4", "4", "4"]),
    (82, ["5", "5", "5"]),
    (83, ["6", "6", "6"]),
    (86, ["Maj", "Shift", "Umsch"]),
    (99, ["Maj", "Shift", "Umsch"]),
    (100, ["↑", "↑", "↑"]),
    (101, ["1", "1", "1"]),
    (102, ["2", "2", "2"]),
    (103, ["3", "3", "3"]),
    (104, ["↵", "↵", "↵"]),
    (106, ["Ctrl", "Ctrl", "Strg"]),
    (107, ["◆", "◆", "◆"]),
    (108, ["Alt", "Alt", "Alt"]),
    (111, ["Espace", "Space", "Leer"]),
    (114, ["AltGr", "AltGr", "AltGr"]),
    (116, ["Fn", "Fn", "Fn"]),
    (117, ["☰", "☰", "☰"]),
    (118, ["Ctrl", "Ctrl", "Strg"]),
    (119, ["←", "←", "←"]),
    (120, ["↓", "↓", "↓"]),
    (121, ["→", "→", "→"]),
    (122, ["0", "0", "0"]),
    (123, [",", ".", ","]),
];

impl Layout {
    pub const ALL: [Self; 9] = [
        Self::French,
        Self::Belgian,
        Self::American,
        Self::British,
        Self::Spanish,
        Self::Italian,
        Self::Nordic,
        Self::German,
        Self::Swiss,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::French => "AZERTY français",
            Self::Belgian => "AZERTY belge",
            Self::American => "QWERTY américain",
            Self::British => "QWERTY britannique",
            Self::Spanish => "QWERTY espagnol",
            Self::Italian => "QWERTY italien",
            Self::Nordic => "QWERTY nordique",
            Self::German => "QWERTZ allemand",
            Self::Swiss => "QWERTZ suisse",
        }
    }

    pub const fn slug(self) -> &'static str {
        match self {
            Self::French => "fr",
            Self::Belgian => "be",
            Self::American => "us",
            Self::British => "gb",
            Self::Spanish => "es",
            Self::Italian => "it",
            Self::Nordic => "nordique",
            Self::German => "de",
            Self::Swiss => "ch",
        }
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|layout| layout.slug() == slug)
    }

    /// Disposition la plus proche de celle du bureau, nommée comme par XKB.
    fn from_system(name: &str) -> Option<Self> {
        Some(match name {
            "fr" => Self::French,
            "be" => Self::Belgian,
            "us" => Self::American,
            "gb" => Self::British,
            "es" | "latam" => Self::Spanish,
            "it" => Self::Italian,
            "se" | "no" | "dk" | "fi" => Self::Nordic,
            "de" | "at" => Self::German,
            "ch" => Self::Swiss,
            _ => return None,
        })
    }

    /// Devine la disposition : le clavier annonce son pays, le bureau sa langue.
    ///
    /// Seul le code français a été lu sur un vrai clavier. Pour les autres,
    /// l'application d'origine ne donne que la forme : 0 et 21 sont américains.
    pub fn detect(region: Option<u8>, system: Option<&str>) -> Self {
        let spoken = system.and_then(Self::from_system);
        match region {
            Some(REGION_FRENCH) => Self::French,
            Some(0 | 21) => Self::American,
            Some(_) => spoken
                .filter(|layout| *layout != Self::American)
                .unwrap_or(Self::British),
            None => spoken.unwrap_or_default(),
        }
    }

    const fn rows(self) -> [&'static str; 4] {
        match self {
            Self::French => [
                "² & é \" ' ( - è _ ç à ) =",
                "A Z E R T Y U I O P ^ $",
                "Q S D F G H J K L M ù *",
                "< W X C V B N , ; : !",
            ],
            Self::Belgian => [
                "² & é \" ' ( § è ! ç à ) -",
                "A Z E R T Y U I O P ^ $",
                "Q S D F G H J K L M ù µ",
                "< W X C V B N , ; : =",
            ],
            Self::American => [
                "` 1 2 3 4 5 6 7 8 9 0 - =",
                "Q W E R T Y U I O P [ ]",
                "A S D F G H J K L ; ' \\",
                "< Z X C V B N M , . /",
            ],
            Self::British => [
                "` 1 2 3 4 5 6 7 8 9 0 - =",
                "Q W E R T Y U I O P [ ]",
                "A S D F G H J K L ; ' #",
                "\\ Z X C V B N M , . /",
            ],
            Self::Spanish => [
                "º 1 2 3 4 5 6 7 8 9 0 ' ¡",
                "Q W E R T Y U I O P ` +",
                "A S D F G H J K L Ñ ´ Ç",
                "< Z X C V B N M , . -",
            ],
            Self::Italian => [
                "\\ 1 2 3 4 5 6 7 8 9 0 ' ì",
                "Q W E R T Y U I O P è +",
                "A S D F G H J K L ò à ù",
                "< Z X C V B N M , . -",
            ],
            Self::Nordic => [
                "§ 1 2 3 4 5 6 7 8 9 0 + ´",
                "Q W E R T Y U I O P Å ¨",
                "A S D F G H J K L Ö Ä '",
                "< Z X C V B N M , . -",
            ],
            Self::German => [
                "^ 1 2 3 4 5 6 7 8 9 0 ß ´",
                "Q W E R T Z U I O P Ü +",
                "A S D F G H J K L Ö Ä #",
                "< Y X C V B N M , . -",
            ],
            Self::Swiss => [
                "§ 1 2 3 4 5 6 7 8 9 0 ' ^",
                "Q W E R T Z U I O P è ¨",
                "A S D F G H J K L é à $",
                "< Y X C V B N M , . -",
            ],
        }
    }

    /// Rangée des chiffres avec Maj, pour reconnaître une frappe.
    const fn shifted(self) -> &'static str {
        match self {
            Self::French => "~1234567890°+",
            Self::Belgian => "³1234567890°_",
            Self::American => "~!@#$%^&*()_+",
            Self::British => "¬!\"£$%^&*()_+",
            Self::Spanish => "ª!\"·$%&/()=?¿",
            Self::Italian => "|!\"£$%&/()=?^",
            Self::Nordic => "½!\"#¤%&/()=?`",
            Self::German => "°!\"§$%&/()=?`",
            Self::Swiss => "°+\"*ç%&/()=?`",
        }
    }

    /// Gravures à une lettre : numéro de la touche et signe.
    fn signs(self) -> impl Iterator<Item = (u8, &'static str)> {
        self.rows().into_iter().zip(ROWS).flat_map(|(row, first)| {
            row.split(' ')
                .enumerate()
                .map(move |(rank, sign)| (first + rank as u8, sign))
        })
    }

    pub fn engraving(self, key: &Key) -> &'static str {
        if key.id == US_BACKSLASH.id {
            return "\\";
        }
        let names = NAMED.iter().find(|(id, _)| *id == key.id);
        let language = match self {
            Self::French | Self::Belgian => 0,
            Self::German | Self::Swiss => 2,
            _ => 1,
        };
        names.map_or_else(
            || {
                let sign = self.signs().find(|(id, _)| *id == key.id);
                sign.map_or(key.label, |(_, sign)| sign)
            },
            |(_, names)| names[language],
        )
    }

    /// Signe gravé sur la touche qui envoie ce code ; rien pour les autres.
    pub fn sign(self, usage: u8) -> Option<&'static str> {
        if self == Self::American && usage == US_BACKSLASH.usage {
            return Some("\\");
        }
        let key = KEYS.iter().find(|key| key.usage == usage)?;
        self.signs()
            .find(|(id, _)| *id == key.id)
            .map(|(_, sign)| sign)
    }

    /// Code de la touche où ce signe est gravé, seul ou avec Maj.
    pub fn usage_of(self, sign: &str) -> Option<u8> {
        let wanted = sign.to_lowercase();
        let shifted = || {
            let rank = self.shifted().chars().position(|c| wanted == c.to_string());
            rank.map(|rank| ROWS[0] + rank as u8)
        };
        let id = self
            .signs()
            .find(|(_, sign)| sign.to_lowercase() == wanted)
            .map(|(id, _)| id)
            .or_else(shifted)?;
        if self == Self::American && id == 79 {
            return Some(US_BACKSLASH.usage);
        }
        keys::by_id(id).map(|key| key.usage)
    }

    /// Dessin complet. La forme américaine déplace trois touches et en cache deux.
    pub fn caps(self) -> Vec<Cap> {
        let american = self == Self::American;
        let mut caps: Vec<Cap> = KEYS
            .iter()
            .filter(|key| !american || !matches!(key.id, 79 | 87))
            .map(|key| Cap {
                key,
                label: self.engraving(key),
                x: key.x,
                y: key.y,
                w: key.w,
                h: key.h,
            })
            .collect();
        if american {
            for cap in &mut caps {
                match cap.key.id {
                    80 => (cap.x, cap.y, cap.w, cap.h) = (12.75, 3.25, 2.25, 1.0),
                    86 => cap.w = 2.25,
                    _ => {}
                }
            }
            let key = &US_BACKSLASH;
            caps.push(Cap {
                key,
                label: "\\",
                x: key.x,
                y: key.y,
                w: key.w,
                h: key.h,
            });
        }
        caps
    }
}

const REGION_FRENCH: u8 = 3;

/// Code de pays annoncé par le clavier, à côté de sa version.
pub fn read_region(port: &mut (impl Port + ?Sized)) -> Result<u8> {
    link::read_plain(port, 0x09, 9).map(|report| report[6])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_layout_names_every_key() {
        for layout in Layout::ALL {
            let counts = layout.rows().map(|row| row.split(' ').count());
            assert_eq!(counts, [13, 12, 12, 11], "{layout:?}");
            assert_eq!(layout.shifted().chars().count(), 13, "{layout:?}");
            let caps = layout.caps();
            let wanted = if layout == Layout::American { 104 } else { 105 };
            assert_eq!(caps.len(), wanted, "{layout:?}");
            assert!(caps.iter().all(|cap| !cap.label.is_empty()));
        }
    }

    #[test]
    fn the_french_drawing_matches_the_key_table() {
        for (id, sign) in Layout::French.signs() {
            assert_eq!(keys::by_id(id).unwrap().label, sign);
        }
    }

    #[test]
    fn no_two_keys_overlap() {
        for layout in Layout::ALL {
            let caps = layout.caps();
            for (rank, a) in caps.iter().enumerate() {
                for b in &caps[rank + 1..] {
                    let apart = a.x + a.w <= b.x + 0.01
                        || b.x + b.w <= a.x + 0.01
                        || a.y + a.h <= b.y + 0.01
                        || b.y + b.h <= a.y + 0.01;
                    assert!(apart, "{layout:?} : {} et {}", a.label, b.label);
                }
            }
        }
    }

    #[test]
    fn signs_and_codes_answer_each_other() {
        assert_eq!(Layout::French.usage_of("a"), Some(0x14));
        assert_eq!(Layout::American.usage_of("a"), Some(0x04));
        assert_eq!(Layout::German.usage_of("z"), Some(0x1c));
        assert_eq!(Layout::French.usage_of("1"), Some(0x1e));
        assert_eq!(Layout::American.usage_of("!"), Some(0x1e));
        assert_eq!(Layout::American.usage_of("\\"), Some(0x31));
        assert_eq!(Layout::American.sign(0x31), Some("\\"));
        assert_eq!(Layout::French.sign(0x04), Some("Q"));
        assert_eq!(Layout::French.sign(0x3a), None);
    }

    #[test]
    fn the_keyboard_and_the_desktop_decide_together() {
        let detect = Layout::detect;
        assert_eq!(detect(Some(3), Some("us")), Layout::French);
        assert_eq!(detect(Some(0), Some("fr")), Layout::American);
        assert_eq!(detect(Some(1), Some("de")), Layout::German);
        assert_eq!(detect(Some(1), Some("us")), Layout::British);
        assert_eq!(detect(None, Some("ch")), Layout::Swiss);
        assert_eq!(detect(None, None), Layout::French);
    }

    #[test]
    fn names_are_kept_in_the_preferences() {
        for layout in Layout::ALL {
            assert_eq!(Layout::from_slug(layout.slug()), Some(layout));
        }
    }
}
