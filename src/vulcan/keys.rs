//! Table des touches du Vulcan Pro pleine taille, nommées comme en AZERTY.
//!
//! Chaque ligne relie la gravure, l'emplacement dans la matrice du clavier,
//! l'indice de sa diode et sa place sur le dessin (en largeurs de touche).

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Key {
    /// Numéro de position, celui des zones Easy-Shift, Fn et macro.
    pub id: u8,
    pub label: &'static str,
    /// Indice dans les tables de couleurs.
    pub led: u8,
    /// Indice dans la matrice du microprogramme.
    pub matrix: u8,
    /// Code envoyé par défaut en mode jeu.
    pub usage: u8,
    /// Touche que le mode jeu permet de remplacer.
    pub remappable: bool,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[allow(clippy::too_many_arguments)]
const fn k(
    id: u8,
    label: &'static str,
    led: u8,
    matrix: u8,
    usage: u8,
    remappable: bool,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
) -> Key {
    Key {
        id,
        label,
        led,
        matrix,
        usage,
        remappable,
        x,
        y,
        w,
        h,
    }
}

/// Dimensions du dessin, en largeurs de touche.
pub const WIDTH: f32 = 22.5;
pub const HEIGHT: f32 = 6.25;

pub const KEYS: [Key; 105] = [
    k(1, "Échap", 2, 17, 0x29, true, 0.0, 0.0, 1.0, 1.0),
    k(2, "F1", 13, 16, 0x3a, false, 2.0, 0.0, 1.0, 1.0),
    k(3, "F2", 20, 24, 0x3b, false, 3.0, 0.0, 1.0, 1.0),
    k(4, "F3", 25, 33, 0x3c, false, 4.0, 0.0, 1.0, 1.0),
    k(5, "F4", 30, 32, 0x3d, false, 5.0, 0.0, 1.0, 1.0),
    k(6, "F5", 40, 40, 0x3e, false, 6.5, 0.0, 1.0, 1.0),
    k(7, "F6", 47, 48, 0x3f, false, 7.5, 0.0, 1.0, 1.0),
    k(8, "F7", 53, 56, 0x40, false, 8.5, 0.0, 1.0, 1.0),
    k(9, "F8", 59, 57, 0x41, false, 9.5, 0.0, 1.0, 1.0),
    k(10, "F9", 65, 64, 0x42, false, 11.0, 0.0, 1.0, 1.0),
    k(11, "F10", 71, 72, 0x43, false, 12.0, 0.0, 1.0, 1.0),
    k(12, "F11", 77, 80, 0x44, false, 13.0, 0.0, 1.0, 1.0),
    k(13, "F12", 79, 81, 0x45, false, 14.0, 0.0, 1.0, 1.0),
    k(14, "Impr. écran", 83, 88, 0x46, false, 15.25, 0.0, 1.0, 1.0),
    k(
        15,
        "Arrêt défil.",
        87,
        96,
        0x47,
        false,
        16.25,
        0.0,
        1.0,
        1.0,
    ),
    k(16, "Pause", 92, 104, 0x48, false, 17.25, 0.0, 1.0, 1.0),
    k(22, "²", 3, 18, 0x35, true, 0.0, 1.25, 1.0, 1.0),
    k(23, "&", 8, 19, 0x1e, true, 1.0, 1.25, 1.0, 1.0),
    k(24, "é", 14, 25, 0x1f, true, 2.0, 1.25, 1.0, 1.0),
    k(25, "\"", 21, 34, 0x20, true, 3.0, 1.25, 1.0, 1.0),
    k(26, "'", 26, 35, 0x21, true, 4.0, 1.25, 1.0, 1.0),
    k(27, "(", 31, 42, 0x22, true, 5.0, 1.25, 1.0, 1.0),
    k(28, "-", 36, 41, 0x23, true, 6.0, 1.25, 1.0, 1.0),
    k(29, "è", 41, 49, 0x24, true, 7.0, 1.25, 1.0, 1.0),
    k(30, "_", 48, 66, 0x25, true, 8.0, 1.25, 1.0, 1.0),
    k(31, "ç", 54, 65, 0x26, true, 9.0, 1.25, 1.0, 1.0),
    k(32, "à", 60, 74, 0x27, true, 10.0, 1.25, 1.0, 1.0),
    k(33, ")", 66, 75, 0x2d, true, 11.0, 1.25, 1.0, 1.0),
    k(34, "=", 72, 83, 0x2e, true, 12.0, 1.25, 1.0, 1.0),
    k(36, "Retour", 80, 73, 0x2a, true, 13.0, 1.25, 2.0, 1.0),
    k(37, "Inser", 84, 89, 0x49, false, 15.25, 1.25, 1.0, 1.0),
    k(38, "Début", 88, 97, 0x4a, false, 16.25, 1.25, 1.0, 1.0),
    k(39, "Page ↑", 93, 105, 0x4b, false, 17.25, 1.25, 1.0, 1.0),
    k(40, "Verr. num.", 97, 113, 0x53, true, 18.5, 1.25, 1.0, 1.0),
    k(41, "Pavé /", 103, 121, 0x54, true, 19.5, 1.25, 1.0, 1.0),
    k(42, "Pavé ×", 108, 129, 0x55, true, 20.5, 1.25, 1.0, 1.0),
    k(43, "Pavé −", 114, 137, 0x56, true, 21.5, 1.25, 1.0, 1.0),
    k(45, "Tab", 4, 20, 0x2b, true, 0.0, 2.25, 1.5, 1.0),
    k(46, "A", 9, 26, 0x14, true, 1.5, 2.25, 1.0, 1.0),
    k(47, "Z", 15, 27, 0x1a, true, 2.5, 2.25, 1.0, 1.0),
    k(48, "E", 22, 36, 0x08, true, 3.5, 2.25, 1.0, 1.0),
    k(49, "R", 27, 43, 0x15, true, 4.5, 2.25, 1.0, 1.0),
    k(50, "T", 32, 51, 0x17, true, 5.5, 2.25, 1.0, 1.0),
    k(51, "Y", 37, 59, 0x1c, true, 6.5, 2.25, 1.0, 1.0),
    k(52, "U", 42, 60, 0x18, true, 7.5, 2.25, 1.0, 1.0),
    k(53, "I", 49, 67, 0x0c, true, 8.5, 2.25, 1.0, 1.0),
    k(54, "O", 55, 76, 0x12, true, 9.5, 2.25, 1.0, 1.0),
    k(55, "P", 61, 84, 0x13, true, 10.5, 2.25, 1.0, 1.0),
    k(56, "^", 67, 91, 0x2f, true, 11.5, 2.25, 1.0, 1.0),
    k(57, "$", 73, 92, 0x30, true, 12.5, 2.25, 1.0, 1.0),
    k(59, "Suppr", 85, 90, 0x4c, false, 15.25, 2.25, 1.0, 1.0),
    k(60, "Fin", 89, 98, 0x4d, false, 16.25, 2.25, 1.0, 1.0),
    k(61, "Page ↓", 94, 106, 0x4e, false, 17.25, 2.25, 1.0, 1.0),
    k(62, "Pavé 7", 98, 114, 0x5f, true, 18.5, 2.25, 1.0, 1.0),
    k(63, "Pavé 8", 104, 122, 0x60, true, 19.5, 2.25, 1.0, 1.0),
    k(64, "Pavé 9", 109, 130, 0x61, true, 20.5, 2.25, 1.0, 1.0),
    k(65, "Pavé +", 115, 138, 0x57, true, 21.5, 2.25, 1.0, 2.0),
    k(67, "Verr. maj.", 5, 21, 0x39, false, 0.0, 3.25, 1.75, 1.0),
    k(68, "Q", 10, 28, 0x04, true, 1.75, 3.25, 1.0, 1.0),
    k(69, "S", 16, 37, 0x16, true, 2.75, 3.25, 1.0, 1.0),
    k(70, "D", 23, 44, 0x07, true, 3.75, 3.25, 1.0, 1.0),
    k(71, "F", 28, 53, 0x09, true, 4.75, 3.25, 1.0, 1.0),
    k(72, "G", 33, 52, 0x0a, true, 5.75, 3.25, 1.0, 1.0),
    k(73, "H", 38, 61, 0x0b, true, 6.75, 3.25, 1.0, 1.0),
    k(74, "J", 43, 68, 0x0d, true, 7.75, 3.25, 1.0, 1.0),
    k(75, "K", 50, 69, 0x0e, true, 8.75, 3.25, 1.0, 1.0),
    k(76, "L", 56, 77, 0x0f, true, 9.75, 3.25, 1.0, 1.0),
    k(77, "M", 62, 85, 0x33, true, 10.75, 3.25, 1.0, 1.0),
    k(78, "ù", 68, 93, 0x34, true, 11.75, 3.25, 1.0, 1.0),
    k(79, "*", 74, 100, 0x32, true, 12.75, 3.25, 1.0, 1.0),
    k(80, "Entrée", 82, 107, 0x28, true, 13.75, 2.25, 1.25, 2.0),
    k(81, "Pavé 4", 99, 115, 0x5c, true, 18.5, 3.25, 1.0, 1.0),
    k(82, "Pavé 5", 105, 123, 0x5d, true, 19.5, 3.25, 1.0, 1.0),
    k(83, "Pavé 6", 110, 131, 0x5e, true, 20.5, 3.25, 1.0, 1.0),
    k(86, "Maj G", 0, 22, 0xe1, true, 0.0, 4.25, 1.25, 1.0),
    k(87, "<", 6, 29, 0x64, true, 1.25, 4.25, 1.0, 1.0),
    k(88, "W", 11, 38, 0x1d, true, 2.25, 4.25, 1.0, 1.0),
    k(89, "X", 17, 45, 0x1b, true, 3.25, 4.25, 1.0, 1.0),
    k(90, "C", 24, 46, 0x06, true, 4.25, 4.25, 1.0, 1.0),
    k(91, "V", 29, 54, 0x19, true, 5.25, 4.25, 1.0, 1.0),
    k(92, "B", 34, 62, 0x05, true, 6.25, 4.25, 1.0, 1.0),
    k(93, "N", 39, 71, 0x11, true, 7.25, 4.25, 1.0, 1.0),
    k(94, ",", 44, 70, 0x10, true, 8.25, 4.25, 1.0, 1.0),
    k(95, ";", 51, 78, 0x36, true, 9.25, 4.25, 1.0, 1.0),
    k(96, ":", 57, 86, 0x37, true, 10.25, 4.25, 1.0, 1.0),
    k(97, "!", 63, 94, 0x38, true, 11.25, 4.25, 1.0, 1.0),
    k(99, "Maj D", 75, 110, 0xe5, true, 12.25, 4.25, 2.75, 1.0),
    k(100, "↑", 90, 108, 0x52, true, 16.25, 4.25, 1.0, 1.0),
    k(101, "Pavé 1", 100, 116, 0x59, true, 18.5, 4.25, 1.0, 1.0),
    k(102, "Pavé 2", 106, 124, 0x5a, true, 19.5, 4.25, 1.0, 1.0),
    k(103, "Pavé 3", 111, 132, 0x5b, true, 20.5, 4.25, 1.0, 1.0),
    k(
        104,
        "Entrée pavé",
        117,
        140,
        0x58,
        true,
        21.5,
        4.25,
        1.0,
        2.0,
    ),
    k(106, "Ctrl G", 1, 23, 0xe0, true, 0.0, 5.25, 1.25, 1.0),
    k(107, "Super", 7, 31, 0x00, false, 1.25, 5.25, 1.25, 1.0),
    k(108, "Alt", 12, 39, 0xe2, true, 2.5, 5.25, 1.25, 1.0),
    k(111, "Espace", 35, 63, 0x2c, true, 3.75, 5.25, 6.25, 1.0),
    k(114, "Alt Gr", 58, 103, 0xe6, true, 10.0, 5.25, 1.25, 1.0),
    k(116, "Fn", 64, 119, 0xf1, false, 11.25, 5.25, 1.25, 1.0),
    k(117, "Menu", 70, 127, 0x65, true, 12.5, 5.25, 1.25, 1.0),
    k(118, "Ctrl D", 76, 135, 0xe4, true, 13.75, 5.25, 1.25, 1.0),
    k(119, "←", 86, 109, 0x50, true, 15.25, 5.25, 1.0, 1.0),
    k(120, "↓", 91, 117, 0x51, true, 16.25, 5.25, 1.0, 1.0),
    k(121, "→", 95, 125, 0x4f, true, 17.25, 5.25, 1.0, 1.0),
    k(122, "Pavé 0", 101, 133, 0x62, true, 18.5, 5.25, 2.0, 1.0),
    k(123, "Pavé ,", 112, 141, 0x63, true, 20.5, 5.25, 1.0, 1.0),
];

/// Touche « \ » des claviers américains. Elle remplace celles de « * » et de « < ».
/// Sa place dans la matrice n'est pas connue : le mode jeu la laisse telle quelle.
pub const US_BACKSLASH: Key = k(58, "\\", 81, 0, 0x31, false, 13.5, 2.25, 1.5, 1.0);

/// Touches de tous les pays : les diodes absentes ignorent leur couleur.
pub fn every() -> impl Iterator<Item = &'static Key> {
    KEYS.iter().chain([&US_BACKSLASH])
}

pub fn by_id(id: u8) -> Option<&'static Key> {
    KEYS.iter().find(|key| key.id == id)
}

pub fn by_matrix(matrix: u8) -> Option<&'static Key> {
    KEYS.iter().find(|key| key.matrix == matrix)
}

/// Accepte la gravure (« Échap », « F1 ») ou un nom de touche HID.
pub fn by_name(name: &str) -> Option<&'static Key> {
    let exact = name.trim().to_lowercase();
    let folded = crate::keys::fold(name);
    // « à » et « A » sont deux touches : la gravure exacte passe d'abord.
    KEYS.iter()
        .find(|key| key.label.to_lowercase() == exact)
        .or_else(|| {
            let usage = crate::keys::parse(name).ok()?;
            KEYS.iter().find(|key| key.usage == usage)
        })
        .or_else(|| {
            KEYS.iter()
                .find(|key| crate::keys::fold(key.label) == folded)
        })
}
