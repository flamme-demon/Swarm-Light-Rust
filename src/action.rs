//! Fonctions que l'on peut poser sur une touche ou un bouton.
//!
//! Les deux appareils partagent le même codage sur quatre octets :
//! `[donnée, donnée, fonction, famille]`.

use std::fmt;

use crate::keys;
use crate::link::{Result, invalid};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Action(pub [u8; 4]);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Group {
    Mouse,
    Dpi,
    Media,
    Internet,
    Navigation,
    Power,
    Profile,
    Light,
    Wheel,
    EasyShift,
    Computer,
    Settings,
}

impl Group {
    pub const ALL: [Self; 12] = [
        Self::Mouse,
        Self::Dpi,
        Self::Wheel,
        Self::EasyShift,
        Self::Profile,
        Self::Light,
        Self::Media,
        Self::Internet,
        Self::Navigation,
        Self::Computer,
        Self::Settings,
        Self::Power,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Mouse => "Souris",
            Self::Dpi => "Sensibilité",
            Self::Media => "Multimédia",
            Self::Internet => "Internet",
            Self::Navigation => "Touches utiles",
            Self::Power => "Alimentation",
            Self::Profile => "Profils",
            Self::Light => "Éclairage",
            Self::Wheel => "Molette Easy-Wheel",
            Self::EasyShift => "Easy-Shift[+]",
            Self::Computer => "Ouvrir sur l’ordinateur",
            Self::Settings => "Réglages du système",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    pub code: u16,
    pub slug: &'static str,
    pub label: &'static str,
    pub group: Group,
}

const fn e(code: u16, group: Group, slug: &'static str, label: &'static str) -> Entry {
    Entry {
        code,
        slug,
        label,
        group,
    }
}

/// Fonctions à code fixe. Raccourcis, touches, DPI précis et macros portent une
/// donnée et se construisent avec les fonctions dédiées de [`Action`].
pub const CATALOGUE: &[Entry] = &[
    e(0x0101, Group::Mouse, "clic-gauche", "Clic gauche"),
    e(0x0102, Group::Mouse, "clic-droit", "Clic droit"),
    e(0x0103, Group::Mouse, "clic-milieu", "Clic molette"),
    e(0x0104, Group::Mouse, "double-clic", "Double-clic"),
    e(0x0105, Group::Mouse, "page-suivante", "Page suivante"),
    e(0x0106, Group::Mouse, "page-précédente", "Page précédente"),
    e(
        0x0107,
        Group::Mouse,
        "molette-gauche",
        "Molette vers la gauche",
    ),
    e(
        0x0108,
        Group::Mouse,
        "molette-droite",
        "Molette vers la droite",
    ),
    e(0x0109, Group::Mouse, "molette-haut", "Molette vers le haut"),
    e(0x010a, Group::Mouse, "molette-bas", "Molette vers le bas"),
    e(
        0x0201,
        Group::Dpi,
        "dpi-cycle",
        "Vitesse suivante en boucle",
    ),
    e(0x0202, Group::Dpi, "dpi-plus", "Vitesse supérieure"),
    e(0x0203, Group::Dpi, "dpi-moins", "Vitesse inférieure"),
    e(0x0207, Group::Dpi, "visée-1", "Vitesse 1 tant que tenu"),
    e(0x0208, Group::Dpi, "visée-2", "Vitesse 2 tant que tenu"),
    e(0x0209, Group::Dpi, "visée-3", "Vitesse 3 tant que tenu"),
    e(0x020a, Group::Dpi, "visée-4", "Vitesse 4 tant que tenu"),
    e(0x020b, Group::Dpi, "visée-5", "Vitesse 5 tant que tenu"),
    e(0x020d, Group::Dpi, "visée-200", "200 DPI tant que tenu"),
    e(
        0x0903,
        Group::Wheel,
        "molette-dpi",
        "La molette règle le DPI",
    ),
    e(
        0x0904,
        Group::Wheel,
        "molette-volume",
        "La molette règle le volume",
    ),
    e(
        0x0905,
        Group::Wheel,
        "molette-fenêtres",
        "La molette change de fenêtre",
    ),
    e(
        0x0906,
        Group::Wheel,
        "molette-bureau",
        "La molette change de bureau",
    ),
    e(
        0x0a01,
        Group::EasyShift,
        "easy-shift",
        "Easy-Shift[+] tant que tenu",
    ),
    e(
        0x0a03,
        Group::EasyShift,
        "easy-shift-verrou",
        "Verrouiller Easy-Shift[+]",
    ),
    e(
        0x0a04,
        Group::EasyShift,
        "easy-shift-partout",
        "Easy-Shift[+] sur tous les appareils",
    ),
    e(
        0x0a05,
        Group::EasyShift,
        "easy-shift-partout-verrou",
        "Verrouiller Easy-Shift[+] sur tous les appareils",
    ),
    e(
        0x0a0b,
        Group::EasyShift,
        "easy-shift-clavier",
        "Easy-Shift[+] du clavier",
    ),
    e(
        0x0801,
        Group::Profile,
        "profil-cycle",
        "Profil suivant en boucle",
    ),
    e(0x0802, Group::Profile, "profil-suivant", "Profil suivant"),
    e(
        0x0803,
        Group::Profile,
        "profil-précédent",
        "Profil précédent",
    ),
    e(0x0804, Group::Profile, "profil-1", "Profil 1"),
    e(0x0805, Group::Profile, "profil-2", "Profil 2"),
    e(0x0806, Group::Profile, "profil-3", "Profil 3"),
    e(0x0807, Group::Profile, "profil-4", "Profil 4"),
    e(0x0808, Group::Profile, "profil-5", "Profil 5"),
    e(0x0809, Group::Light, "lumière-plus", "Éclairage plus fort"),
    e(
        0x080a,
        Group::Light,
        "lumière-moins",
        "Éclairage plus faible",
    ),
    e(0x080c, Group::Light, "effet-précédent", "Effet précédent"),
    e(0x080d, Group::Light, "effet-suivant", "Effet suivant"),
    e(0x080e, Group::Light, "couleur-suivante", "Couleur suivante"),
    e(
        0x080f,
        Group::Light,
        "couleur-précédente",
        "Couleur précédente",
    ),
    e(0x0810, Group::Light, "effet-rapide", "Effet plus rapide"),
    e(0x0811, Group::Light, "effet-lent", "Effet plus lent"),
    e(0x080b, Group::Profile, "mode-jeu", "Mode jeu"),
    e(0x0302, Group::Media, "piste-précédente", "Piste précédente"),
    e(0x0303, Group::Media, "piste-suivante", "Piste suivante"),
    e(0x0304, Group::Media, "lecture", "Lecture / pause"),
    e(0x0305, Group::Media, "arrêt", "Arrêt de la lecture"),
    e(0x0306, Group::Media, "muet", "Couper le son"),
    e(0x0307, Group::Media, "volume-plus", "Volume +"),
    e(0x0308, Group::Media, "volume-moins", "Volume −"),
    e(0x0b08, Group::Media, "micro-muet", "Couper le micro"),
    e(
        0x0309,
        Group::Internet,
        "navigateur",
        "Ouvrir le navigateur",
    ),
    e(
        0x0313,
        Group::Internet,
        "navigateur-accueil",
        "Page d’accueil",
    ),
    e(
        0x0314,
        Group::Internet,
        "navigateur-précédent",
        "Navigateur : précédent",
    ),
    e(
        0x0315,
        Group::Internet,
        "navigateur-suivant",
        "Navigateur : suivant",
    ),
    e(
        0x030b,
        Group::Internet,
        "navigateur-recherche",
        "Navigateur : rechercher",
    ),
    e(
        0x030c,
        Group::Internet,
        "navigateur-arrêt",
        "Navigateur : arrêter",
    ),
    e(
        0x030d,
        Group::Internet,
        "navigateur-actualiser",
        "Navigateur : actualiser",
    ),
    e(0x030e, Group::Internet, "nouvel-onglet", "Nouvel onglet"),
    e(
        0x030f,
        Group::Internet,
        "nouvelle-fenêtre",
        "Nouvelle fenêtre",
    ),
    e(0x0312, Group::Internet, "courriel", "Courriel"),
    e(0x0401, Group::Navigation, "inser", "Inser"),
    e(0x0402, Group::Navigation, "suppr", "Suppr"),
    e(0x0403, Group::Navigation, "début", "Début"),
    e(0x0404, Group::Navigation, "fin", "Fin"),
    e(0x0405, Group::Navigation, "page-haut", "Page haut"),
    e(0x0406, Group::Navigation, "page-bas", "Page bas"),
    e(0x0407, Group::Navigation, "ctrl", "Ctrl"),
    e(0x0408, Group::Navigation, "maj", "Maj"),
    e(0x0409, Group::Navigation, "alt", "Alt"),
    e(0x040a, Group::Navigation, "super", "Super"),
    e(0x040b, Group::Navigation, "verr-maj", "Verr. maj."),
    e(0x0310, Group::Computer, "ordinateur", "Ordinateur"),
    e(0x0311, Group::Computer, "calculatrice", "Calculatrice"),
    e(
        0x0b01,
        Group::Computer,
        "application",
        "Ouvrir une application…",
    ),
    e(0x0b05, Group::Computer, "fichier", "Ouvrir un fichier…"),
    e(0x0b06, Group::Computer, "dossier", "Ouvrir un dossier…"),
    e(0x0b07, Group::Computer, "site", "Ouvrir un site web…"),
    e(
        0x0b02,
        Group::Computer,
        "réglages-appareils",
        "Ouvrir cette application",
    ),
    e(0x0b09, Group::Computer, "bureau", "Bureau"),
    e(0x0b0a, Group::Computer, "favoris", "Favoris"),
    e(0x0b0b, Group::Computer, "polices", "Polices"),
    e(0x0b0c, Group::Computer, "documents", "Documents"),
    e(
        0x0b0d,
        Group::Computer,
        "téléchargements",
        "Téléchargements",
    ),
    e(0x0b0e, Group::Computer, "musique", "Musique"),
    e(0x0b0f, Group::Computer, "images", "Images"),
    e(0x0b10, Group::Computer, "réseau", "Réseau"),
    e(0x0b11, Group::Computer, "imprimantes", "Imprimantes"),
    e(0x0b12, Group::Computer, "système", "Informations système"),
    e(0x0b27, Group::Settings, "panneau", "Réglages"),
    e(0x0b28, Group::Settings, "panneau-système", "Système"),
    e(
        0x0b29,
        Group::Settings,
        "gestionnaire-tâches",
        "Moniteur d’activité",
    ),
    e(0x0b2a, Group::Settings, "écran", "Affichage"),
    e(0x0b2b, Group::Settings, "économiseur", "Écran de veille"),
    e(0x0b2c, Group::Settings, "thèmes", "Thèmes"),
    e(0x0b2d, Group::Settings, "date", "Date et heure"),
    e(0x0b2e, Group::Settings, "réglages-réseau", "Réseau"),
    e(0x0b2f, Group::Settings, "administration", "Administration"),
    e(0x0b30, Group::Settings, "pare-feu", "Pare-feu"),
    e(
        0x0b31,
        Group::Settings,
        "registre",
        "Éditeur de configuration",
    ),
    e(0x0b32, Group::Settings, "journal", "Journal du système"),
    e(0x0b33, Group::Settings, "performances", "Performances"),
    e(0x0b34, Group::Settings, "son", "Son"),
    e(0x0b35, Group::Settings, "internet", "Réglages Internet"),
    e(
        0x0b36,
        Group::Settings,
        "diagnostic-graphique",
        "Diagnostic graphique",
    ),
    e(0x0b37, Group::Settings, "terminal", "Terminal"),
    e(0x0501, Group::Power, "éteindre", "Éteindre"),
    e(0x0502, Group::Power, "veille", "Mettre en veille"),
    e(0x0503, Group::Power, "réveil", "Réveiller"),
    e(0x0b23, Group::Power, "veille-prolongée", "Veille prolongée"),
    e(0x0b24, Group::Power, "redémarrer", "Redémarrer"),
    e(
        0x0b25,
        Group::Power,
        "verrouiller",
        "Verrouiller la session",
    ),
    e(0x0b26, Group::Power, "déconnexion", "Fermer la session"),
];

/// Emplacement qui reçoit la fonction ; tous n'acceptent pas les mêmes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Place {
    MouseButton,
    MouseEasyShift,
    KeyFunction,
    KeyMacroZone,
    KeyEasyShift,
    CapsLock,
}

impl Place {
    pub const fn accepts_macro(self) -> bool {
        !matches!(self, Self::KeyFunction | Self::CapsLock)
    }

    pub fn accepts(self, entry: &Entry) -> bool {
        let code = entry.code;
        match self {
            Self::MouseButton | Self::MouseEasyShift => !matches!(
                code,
                0x0a03 | 0x0a0b | 0x0313..=0x0315 | 0x080b..=0x0811
            ),
            Self::CapsLock => code == 0x0a0b,
            Self::KeyFunction | Self::KeyMacroZone | Self::KeyEasyShift => {
                !matches!(entry.group, Group::Dpi | Group::Wheel) && code != 0x0a01
            }
        }
    }
}

/// Répétition d'une macro, telle que la connaît l'appareil.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Playback {
    Times(u16),
    WhileHeld,
    Toggle,
}

impl Playback {
    pub fn label(self) -> String {
        match self {
            Self::Times(1) => "une fois".into(),
            Self::Times(n) => format!("{n} fois"),
            Self::WhileHeld => "tant que la touche est tenue".into(),
            Self::Toggle => "en boucle jusqu’au prochain appui".into(),
        }
    }
}

const FAMILY_KEYBOARD: u8 = 0x06;
const FAMILY_MACRO: u8 = 0x07;
const FAMILY_REMAP: u8 = 0x0c;
const EASY_AIM_CUSTOM: u16 = 0x020c;

impl Action {
    pub const DISABLED: Self = Self([0; 4]);

    pub const fn code(self) -> u16 {
        (self.0[3] as u16) << 8 | self.0[2] as u16
    }

    pub const fn from_code(code: u16) -> Self {
        Self([0, 0, code as u8, (code >> 8) as u8])
    }

    /// Raccourci : modificateurs + touche.
    pub const fn hotkey(modifiers: u8, usage: u8) -> Self {
        Self([0, usage, modifiers, FAMILY_KEYBOARD])
    }

    /// Touche simple, forme propre au clavier.
    pub const fn remap(usage: u8) -> Self {
        Self([0, 0, usage, FAMILY_REMAP])
    }

    /// Résolution précise tant que le bouton est tenu.
    pub fn easy_aim(dpi: u32) -> Result<Self> {
        let [hi, lo] = crate::kone::dpi_to_raw(dpi)?.to_be_bytes();
        Ok(Self([hi, lo, 0x0c, 0x02]))
    }

    pub const fn macro_id(id: u8) -> Self {
        Self([0, 1, id, FAMILY_MACRO])
    }

    pub const fn is_macro(self) -> bool {
        self.0[3] == FAMILY_MACRO
    }

    pub fn as_hotkey(self) -> Option<(u8, u8)> {
        match self.0[3] {
            FAMILY_KEYBOARD => Some((self.0[2], self.0[1])),
            FAMILY_REMAP => Some((0, self.0[2])),
            _ => None,
        }
    }

    pub fn as_easy_aim(self) -> Option<u32> {
        (self.code() == EASY_AIM_CUSTOM)
            .then(|| (u32::from(u16::from_be_bytes([self.0[0], self.0[1]])) + 1) * 50)
    }

    pub fn entry(self) -> Option<&'static Entry> {
        CATALOGUE.iter().find(|entry| entry.code == self.code())
    }

    /// Fonctions que l'appareil signale mais que l'ordinateur doit exécuter.
    pub const fn runs_on_computer(self) -> bool {
        self.0[3] == 0x0b
    }

    pub fn label(self) -> String {
        if self == Self::DISABLED {
            return "Désactivé".into();
        }
        if self.is_macro() {
            return "Macro".into();
        }
        if let Some(dpi) = self.as_easy_aim() {
            return format!("{dpi} DPI tant que tenu");
        }
        if let Some((modifiers, usage)) = self.as_hotkey() {
            let mut parts: Vec<String> = keys::MODIFIERS
                .iter()
                .enumerate()
                .filter(|(bit, _)| modifiers & (1 << bit) != 0)
                .map(|(_, name)| (*name).to_string())
                .collect();
            if usage != 0 || parts.is_empty() {
                parts.push(keys::label(usage));
            }
            return parts.join(" + ");
        }
        self.entry().map_or_else(
            || format!("Fonction 0x{:04x}", self.code()),
            |entry| entry.label.to_string(),
        )
    }

    /// Lit `désactivé`, un nom du catalogue, `visée:1600`, `touche:F13` ou un
    /// raccourci `ctrl+maj+t`. `keyboard` choisit la forme des touches simples.
    pub fn parse(text: &str, keyboard: bool) -> Result<Self> {
        let folded = keys::fold(text);
        if folded == "desactive" {
            return Ok(Self::DISABLED);
        }
        if let Some(raw) = folded.strip_prefix("brut:") {
            return match u32::from_str_radix(raw, 16) {
                Ok(value) if raw.len() == 8 => Ok(Self(value.to_be_bytes())),
                _ => invalid(format!(
                    "« {text} » : attendu brut: puis 8 chiffres hexadécimaux"
                )),
            };
        }
        if let Some(dpi) = folded.strip_prefix("visee:") {
            return match dpi.parse() {
                Ok(dpi) => Self::easy_aim(dpi),
                Err(_) => invalid(format!("résolution « {dpi} » invalide")),
            };
        }
        if let Some(entry) = CATALOGUE
            .iter()
            .find(|entry| keys::fold(entry.slug) == folded)
        {
            return Ok(Self::from_code(entry.code));
        }
        let combo = folded.strip_prefix("touche:").map_or(text.trim(), |_| {
            text.trim().split_once(':').map_or("", |(_, rest)| rest)
        });
        let mut modifiers = 0u8;
        let mut usage = 0u8;
        for part in split_combo(combo) {
            let code = keys::parse(part).map_err(|_| {
                crate::link::Error::Invalid(format!("fonction « {text} » inconnue"))
            })?;
            if keys::is_modifier(code) {
                modifiers |= 1 << (code - 0xe0);
            } else if usage == 0 {
                usage = code;
            } else {
                return invalid(format!("« {text} » : une seule touche hors modificateurs"));
            }
        }
        if usage == 0 && modifiers == 0 {
            return invalid("raccourci vide");
        }
        Ok(if keyboard && modifiers == 0 {
            Self::remap(usage)
        } else {
            Self::hotkey(modifiers, usage)
        })
    }

    /// Forme texte relue à l'identique par [`Action::parse`].
    pub fn slug(self) -> String {
        if self == Self::DISABLED {
            return "désactivé".into();
        }
        if let Some(entry) = self.entry()
            && self.0[..2] == [0, 0]
        {
            return entry.slug.into();
        }
        if let Some(dpi) = self.as_easy_aim() {
            return format!("visée:{dpi}");
        }
        let hotkey = self.as_hotkey().filter(|(modifiers, usage)| {
            keys::USAGES.iter().any(|(code, _, _)| code == usage)
                && !keys::is_modifier(*usage)
                && (self.0[3] == FAMILY_REMAP || *modifiers != 0)
        });
        if let Some((modifiers, usage)) = hotkey {
            let mut parts: Vec<String> = (0..8)
                .filter(|bit| modifiers & (1 << bit) != 0)
                .map(|bit| keys::slug(0xe0 + bit))
                .collect();
            parts.push(keys::slug(usage));
            return format!("touche:{}", parts.join("+"));
        }
        format!("brut:{:08x}", u32::from_be_bytes(self.0))
    }
}

/// `ctrl++` désigne bien la touche `+` ; un `+` seul aussi.
fn split_combo(text: &str) -> impl Iterator<Item = &str> {
    text.split('+')
        .map(str::trim)
        .filter(|part| !part.is_empty())
}

impl fmt::Display for Action {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.label())
    }
}
