//! Codes de touches USB HID, nommés d'après leur gravure AZERTY.

use crate::link::{Result, invalid};
use crate::vulcan::layout::Layout;

/// `(code HID, libellé affiché, nom accepté en ligne de commande)`.
pub const USAGES: &[(u8, &str, &str)] = &[
    (0x14, "A", "a"),
    (0x05, "B", "b"),
    (0x06, "C", "c"),
    (0x07, "D", "d"),
    (0x08, "E", "e"),
    (0x09, "F", "f"),
    (0x0a, "G", "g"),
    (0x0b, "H", "h"),
    (0x0c, "I", "i"),
    (0x0d, "J", "j"),
    (0x0e, "K", "k"),
    (0x0f, "L", "l"),
    (0x33, "M", "m"),
    (0x11, "N", "n"),
    (0x12, "O", "o"),
    (0x13, "P", "p"),
    (0x04, "Q", "q"),
    (0x15, "R", "r"),
    (0x16, "S", "s"),
    (0x17, "T", "t"),
    (0x18, "U", "u"),
    (0x19, "V", "v"),
    (0x1d, "W", "w"),
    (0x1b, "X", "x"),
    (0x1c, "Y", "y"),
    (0x1a, "Z", "z"),
    (0x1e, "& 1", "1"),
    (0x1f, "é 2", "2"),
    (0x20, "\" 3", "3"),
    (0x21, "' 4", "4"),
    (0x22, "( 5", "5"),
    (0x23, "- 6", "6"),
    (0x24, "è 7", "7"),
    (0x25, "_ 8", "8"),
    (0x26, "ç 9", "9"),
    (0x27, "à 0", "0"),
    (0x35, "²", "²"),
    (0x2d, ") °", ")"),
    (0x2e, "= +", "="),
    (0x2f, "^", "^"),
    (0x30, "$", "$"),
    (0x34, "ù", "ù"),
    (0x32, "*", "*"),
    (0x64, "<", "<"),
    (0x10, ",", ","),
    (0x36, ";", ";"),
    (0x37, ":", ":"),
    (0x38, "!", "!"),
    (0x28, "Entrée", "entrée"),
    (0x29, "Échap", "échap"),
    (0x2a, "Retour arrière", "retour"),
    (0x2b, "Tab", "tab"),
    (0x2c, "Espace", "espace"),
    (0x39, "Verr. maj.", "verrmaj"),
    (0x3a, "F1", "f1"),
    (0x3b, "F2", "f2"),
    (0x3c, "F3", "f3"),
    (0x3d, "F4", "f4"),
    (0x3e, "F5", "f5"),
    (0x3f, "F6", "f6"),
    (0x40, "F7", "f7"),
    (0x41, "F8", "f8"),
    (0x42, "F9", "f9"),
    (0x43, "F10", "f10"),
    (0x44, "F11", "f11"),
    (0x45, "F12", "f12"),
    (0x68, "F13", "f13"),
    (0x69, "F14", "f14"),
    (0x6a, "F15", "f15"),
    (0x6b, "F16", "f16"),
    (0x6c, "F17", "f17"),
    (0x6d, "F18", "f18"),
    (0x6e, "F19", "f19"),
    (0x6f, "F20", "f20"),
    (0x70, "F21", "f21"),
    (0x71, "F22", "f22"),
    (0x72, "F23", "f23"),
    (0x73, "F24", "f24"),
    (0x46, "Impr. écran", "impr"),
    (0x47, "Arrêt défil.", "arrêtdéfil"),
    (0x48, "Pause", "pause"),
    (0x49, "Inser", "inser"),
    (0x4a, "Début", "début"),
    (0x4b, "Page haut", "pagehaut"),
    (0x4c, "Suppr", "suppr"),
    (0x4d, "Fin", "fin"),
    (0x4e, "Page bas", "pagebas"),
    (0x4f, "→", "droite"),
    (0x50, "←", "gauche"),
    (0x51, "↓", "bas"),
    (0x52, "↑", "haut"),
    (0x53, "Verr. num.", "verrnum"),
    (0x54, "Pavé /", "pavé/"),
    (0x55, "Pavé ×", "pavé*"),
    (0x56, "Pavé −", "pavé-"),
    (0x57, "Pavé +", "pavé+"),
    (0x58, "Pavé Entrée", "pavéentrée"),
    (0x59, "Pavé 1", "pavé1"),
    (0x5a, "Pavé 2", "pavé2"),
    (0x5b, "Pavé 3", "pavé3"),
    (0x5c, "Pavé 4", "pavé4"),
    (0x5d, "Pavé 5", "pavé5"),
    (0x5e, "Pavé 6", "pavé6"),
    (0x5f, "Pavé 7", "pavé7"),
    (0x60, "Pavé 8", "pavé8"),
    (0x61, "Pavé 9", "pavé9"),
    (0x62, "Pavé 0", "pavé0"),
    (0x63, "Pavé ,", "pavé,"),
    (0x65, "Menu", "menu"),
    (0xe0, "Ctrl", "ctrl"),
    (0xe1, "Maj", "maj"),
    (0xe2, "Alt", "alt"),
    (0xe3, "Super", "super"),
    (0xe4, "Ctrl droite", "ctrldroite"),
    (0xe5, "Maj droite", "majdroite"),
    (0xe6, "Alt Gr", "altgr"),
    (0xe7, "Super droite", "superdroite"),
];

pub fn label(usage: u8) -> String {
    USAGES
        .iter()
        .find(|(code, _, _)| *code == usage)
        .map_or_else(
            || format!("touche 0x{usage:02x}"),
            |(_, label, _)| (*label).to_string(),
        )
}

/// Nom court, accepté en retour par [`parse`].
pub fn slug(usage: u8) -> String {
    USAGES
        .iter()
        .find(|(code, _, _)| *code == usage)
        .map_or_else(
            || format!("0x{usage:02x}"),
            |(_, _, slug)| (*slug).to_string(),
        )
}

/// Minuscules, sans espaces ni accents, pour comparer des noms saisis.
pub fn fold(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_whitespace() && *c != '\u{a0}')
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'à' | 'â' => 'a',
            'é' | 'è' | 'ê' => 'e',
            'ç' => 'c',
            'ù' | 'û' => 'u',
            'î' => 'i',
            'ô' => 'o',
            '’' => '\'',
            other => other,
        })
        .collect()
}

pub fn parse(text: &str) -> Result<u8> {
    let trimmed = text.trim();
    if let Some(code) = trimmed.strip_prefix("0x")
        && let Ok(code) = u8::from_str_radix(code, 16)
    {
        return Ok(code);
    }
    // Les gravures accentuées de la rangée des chiffres se distinguent des lettres.
    let exact = match trimmed.to_lowercase().as_str() {
        "&" => Some(0x1e),
        "é" => Some(0x1f),
        "\"" => Some(0x20),
        "'" => Some(0x21),
        "(" => Some(0x22),
        "-" => Some(0x23),
        "è" => Some(0x24),
        "_" => Some(0x25),
        "ç" => Some(0x26),
        "à" => Some(0x27),
        "ù" => Some(0x34),
        "win" | "meta" => Some(0xe3),
        "shift" => Some(0xe1),
        "esc" => Some(0x29),
        "enter" => Some(0x28),
        "space" => Some(0x2c),
        "backspace" => Some(0x2a),
        _ => None,
    };
    if let Some(code) = exact {
        return Ok(code);
    }
    let wanted = fold(trimmed);
    USAGES
        .iter()
        .find(|(_, label, slug)| fold(slug) == wanted || fold(label) == wanted)
        .map_or_else(
            || invalid(format!("touche « {text} » inconnue")),
            |(code, _, _)| Ok(*code),
        )
}

pub const fn is_modifier(usage: u8) -> bool {
    usage >= 0xe0 && usage <= 0xe7
}

/// Libellés des bits du masque de modificateurs, bit 0 en premier.
pub const MODIFIERS: [&str; 8] = [
    "Ctrl",
    "Maj",
    "Alt",
    "Super",
    "Ctrl droite",
    "Maj droite",
    "Alt Gr",
    "Super droite",
];

/// Traduit le nom de touche fourni par GPUI. Les caractères suivent les gravures
/// du clavier ; les modificateurs seuls arrivent par un autre chemin.
pub fn from_window_key(key: &str, layout: Layout) -> Option<u8> {
    Some(match key {
        "enter" => 0x28,
        "escape" => 0x29,
        "backspace" => 0x2a,
        "tab" => 0x2b,
        "space" | " " => 0x2c,
        "delete" => 0x4c,
        "insert" => 0x49,
        "home" => 0x4a,
        "end" => 0x4d,
        "pageup" => 0x4b,
        "pagedown" => 0x4e,
        "up" => 0x52,
        "down" => 0x51,
        "left" => 0x50,
        "right" => 0x4f,
        "menu" => 0x65,
        other => return layout.usage_of(other).or_else(|| parse(other).ok()),
    })
}

/// Touche finale d'un raccourci saisi au clavier. `typed` est le caractère
/// obtenu, `shift` l'état réel de Maj : « 1 » vient de la rangée du haut ou du
/// pavé selon la disposition.
pub fn from_chord(key: &str, typed: Option<&str>, shift: bool, layout: Layout) -> Option<u8> {
    let pad = match key {
        "divide" => Some(0x54),
        "multiply" => Some(0x55),
        "subtract" => Some(0x56),
        "add" => Some(0x57),
        "decimal" | "separator" => Some(0x63),
        _ => None,
    };
    if pad.is_some() {
        return pad;
    }
    let usage = from_window_key(key, layout)
        .or_else(|| typed.and_then(|text| from_window_key(text, layout)))
        .filter(|usage| *usage != 0 && !is_modifier(*usage))?;
    match key.as_bytes() {
        [digit @ b'0'..=b'9'] if !shift && layout.sign(usage) != Some(key) => {
            Some(if *digit == b'0' {
                0x62
            } else {
                0x59 + digit - b'1'
            })
        }
        _ => Some(usage),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typed_chord_finds_its_key() {
        let french = |key, typed, shift| from_chord(key, typed, shift, Layout::French);
        assert_eq!(french("s", None, true), Some(0x16));
        // AZERTY : la lettre A est à la place du Q américain.
        assert_eq!(french("a", None, false), Some(0x14));
        assert_eq!(french("f5", None, false), Some(0x3e));
        assert_eq!(french("tab", None, false), Some(0x2b));
        assert_eq!(french("eacute", Some("é"), false), Some(0x1f));
        // « 1 » : rangée du haut avec Maj, pavé sans elle.
        assert_eq!(french("1", Some("1"), true), Some(0x1e));
        assert_eq!(french("1", Some("1"), false), Some(0x59));
        assert_eq!(french("0", Some("0"), false), Some(0x62));
        assert_eq!(french("add", Some("+"), false), Some(0x57));
        let american = from_chord("1", Some("1"), false, Layout::American);
        assert_eq!(american, Some(0x1e));
        assert_eq!(french("xf86audioplay", None, false), None);
    }
}
