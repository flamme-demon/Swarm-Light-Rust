//! Langue de la fenêtre et noms des touches selon la disposition.
//!
//! Le cœur et la ligne de commande parlent français. Les textes propres à la
//! fenêtre donnent leurs deux versions sur place ; ceux qui viennent du cœur
//! passent par le dictionnaire, y compris les messages à trous.

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use peripheriques_linux::action::{Action, Playback};
use peripheriques_linux::keys;
use peripheriques_linux::system;
use peripheriques_linux::vulcan::keys::Key;
use peripheriques_linux::vulcan::layout::Layout;

use super::english::{MESSAGES, NAMES};

static ENGLISH: AtomicBool = AtomicBool::new(false);
static LAYOUT: AtomicU8 = AtomicU8::new(0);

pub fn english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

pub fn set_english(on: bool) {
    ENGLISH.store(on, Ordering::Relaxed);
}

pub fn layout() -> Layout {
    Layout::ALL[usize::from(LAYOUT.load(Ordering::Relaxed))]
}

pub fn set_layout(layout: Layout) {
    let rank = Layout::ALL.iter().position(|item| *item == layout);
    LAYOUT.store(rank.unwrap_or(0) as u8, Ordering::Relaxed);
}

/// Vrai si la session du bureau n'est pas en français.
pub fn desktop_is_english() -> bool {
    system::language().is_some_and(|value| !value.starts_with("fr"))
}

pub fn tr(french: &'static str, english_text: &'static str) -> &'static str {
    if english() { english_text } else { french }
}

/// Nom fixe donné par le cœur : effet, fonction, zone, son.
pub fn name(french: &'static str) -> &'static str {
    if english() { translate(french) } else { french }
}

fn translate(french: &'static str) -> &'static str {
    NAMES
        .iter()
        .find(|(from, _)| *from == french)
        .map_or(french, |(_, to)| *to)
}

/// Message du cœur, éventuellement à trous.
pub fn message(french: &str) -> String {
    if english() {
        in_english(french)
    } else {
        french.to_string()
    }
}

/// Vrai si ce texte a sa version anglaise.
#[cfg(test)]
pub fn translated(french: &str) -> bool {
    NAMES.iter().any(|(from, _)| *from == french)
        || MESSAGES
            .iter()
            .any(|(from, _)| fill(from, french).is_some())
}

fn in_english(french: &str) -> String {
    if let Some((_, to)) = NAMES.iter().find(|(from, _)| *from == french) {
        return (*to).to_string();
    }
    for (from, to) in MESSAGES {
        if let Some(holes) = fill(from, french) {
            let mut parts = to.split("{}");
            let mut text = parts.next().unwrap_or_default().to_string();
            for (hole, part) in holes.into_iter().zip(parts) {
                text.push_str(&in_english(hole));
                text.push_str(part);
            }
            return text;
        }
    }
    french.to_string()
}

/// Contenu des trous si `text` suit le modèle.
fn fill<'a>(model: &str, text: &'a str) -> Option<Vec<&'a str>> {
    let mut parts = model.split("{}");
    let mut rest = text.strip_prefix(parts.next()?)?;
    let mut holes = Vec::new();
    let mut parts = parts.peekable();
    while let Some(part) = parts.next() {
        let at = if parts.peek().is_none() {
            rest.len()
                .checked_sub(part.len())
                .filter(|at| rest.ends_with(part) && rest.is_char_boundary(*at))
        } else {
            rest.find(part)
        }?;
        holes.push(&rest[..at]);
        rest = &rest[at + part.len()..];
    }
    rest.is_empty().then_some(holes)
}

/// Majuscule au début et point à la fin.
pub fn sentence(text: &str) -> String {
    let text = message(text);
    let mut letters = text.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    let end = if text.ends_with(['.', '…', '?']) {
        ""
    } else {
        "."
    };
    first.chain(letters).chain(end.chars()).collect()
}

/// Nom d'une touche par son code, tel qu'il est gravé sur ce clavier.
pub fn usage_name(usage: u8) -> String {
    let known = keys::USAGES.iter().find(|(code, _, _)| *code == usage);
    match (layout().sign(usage), known) {
        (Some(sign), _) => sign.to_string(),
        (None, Some((_, label, _))) => name(label).to_string(),
        (None, None) => message(&keys::label(usage)),
    }
}

/// Nom complet d'une touche du dessin.
pub fn key_name(key: &'static Key) -> String {
    match key.id {
        // La touche Fn n'envoie aucun code.
        116 => "Fn".into(),
        _ => usage_name(key.usage),
    }
}

pub fn action_name(action: Action) -> String {
    let Some((modifiers, usage)) = action.as_hotkey() else {
        return message(&action.label());
    };
    let mut parts: Vec<String> = keys::MODIFIERS
        .into_iter()
        .enumerate()
        .filter(|(bit, _)| modifiers & (1 << bit) != 0)
        .map(|(_, label)| name(label).to_string())
        .collect();
    if usage != 0 || parts.is_empty() {
        parts.push(usage_name(usage));
    }
    parts.join(" + ")
}

pub fn playback_name(playback: Playback) -> String {
    message(&playback.label())
}

#[cfg(test)]
mod tests {
    use super::*;
    use peripheriques_linux::action::{CATALOGUE, Group};
    use peripheriques_linux::kone::{self, BUTTONS};
    use peripheriques_linux::sound::Sound;
    use peripheriques_linux::vulcan::{self, THEMES};

    #[test]
    fn every_name_of_the_core_has_an_english_version() {
        let names = CATALOGUE
            .iter()
            .map(|entry| entry.label)
            .chain(Group::ALL.map(Group::label))
            .chain(vulcan::Effect::ALL.map(vulcan::Effect::label))
            .chain(kone::Effect::ALL.map(kone::Effect::label))
            .chain(kone::LiftOff::ALL.map(kone::LiftOff::label))
            .chain(BUTTONS.map(|(_, label)| label))
            .chain(THEMES.map(|(label, _)| label))
            .chain(Sound::TYPING.map(Sound::label))
            .chain(Layout::ALL.map(Layout::label))
            .chain(keys::MODIFIERS)
            .chain(
                keys::USAGES
                    .iter()
                    .filter(|(usage, _, _)| Layout::French.sign(*usage).is_none())
                    .map(|(_, label, _)| *label),
            );
        for label in names {
            assert!(
                NAMES.iter().any(|(from, _)| *from == label),
                "sans traduction : {label}"
            );
        }
    }

    #[test]
    fn the_dictionary_has_no_duplicate_and_keeps_its_holes() {
        for (rank, (from, _)) in NAMES.iter().enumerate() {
            assert!(
                !NAMES[..rank].iter().any(|(other, _)| other == from),
                "{from}"
            );
        }
        for (from, to) in MESSAGES {
            assert_eq!(
                from.matches("{}").count(),
                to.matches("{}").count(),
                "{from}"
            );
        }
    }

    #[test]
    fn messages_with_holes_are_translated_inside_too() {
        use peripheriques_linux::DeviceModel;
        use peripheriques_linux::link::Error;

        let lost = Error::Unapplied {
            cause: Box::new(Error::Refused),
            restored: true,
        };
        assert_eq!(
            in_english(&lost.to_string()),
            "the device refused the command. The previous settings were put back"
        );
        assert_eq!(
            in_english(&Error::NotFound(DeviceModel::KoneIi).to_string()),
            "Turtle Beach Kone II is not plugged in"
        );
        let access = Error::Access("la frappe (règle facultative)".into());
        assert!(in_english(&access.to_string()).starts_with("access denied to typing"));
        assert_eq!(in_english("5 fois"), "5 times");
        assert_eq!(in_english("texte inconnu"), "texte inconnu");
    }

    #[test]
    fn keys_are_named_after_their_engraving() {
        let q = keys::parse("a").unwrap();
        assert_eq!(usage_name(q), "A");
        assert_eq!(Layout::American.sign(q), Some("Q"));
    }
}
