//! Réglages que Swarm changeait dans Windows : répétition des touches, vitesse
//! du pointeur, double-clic. Ici, ceux du bureau KDE Plasma.

use std::process::Command;

use crate::DeviceModel;
use crate::link::{Error, Result, invalid};

const NEEDS_KDE: &str = if cfg!(windows) {
    "la répétition des touches et le pointeur se règlent dans Windows"
} else {
    "ces réglages demandent le bureau KDE Plasma 6"
};

/// Ce que KDE applique quand rien n'est écrit dans ses fichiers.
const DELAY_MS: u32 = 600;
const RATE: u32 = 25;
const BLINK_MS: u32 = 1000;
const DOUBLE_CLICK_MS: u32 = 400;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Keyboard {
    /// Attente avant la première répétition.
    pub delay_ms: u32,
    /// Répétitions par seconde.
    pub rate: u32,
    /// Période du curseur de texte ; 0 pour un curseur fixe.
    pub blink_ms: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pointer {
    /// De −100 à 100 ; 0 laisse la vitesse de la souris.
    pub speed: i32,
    pub acceleration: bool,
    /// Vitesse de la molette, en pourcentage.
    pub scroll: u32,
    pub natural_scroll: bool,
    pub left_handed: bool,
    pub double_click_ms: u32,
}

impl Keyboard {
    pub fn check(&self) -> Result<()> {
        if (100..=2_000).contains(&self.delay_ms)
            && (1..=100).contains(&self.rate)
            && (self.blink_ms == 0 || (200..=2_000).contains(&self.blink_ms))
        {
            Ok(())
        } else {
            invalid("délai de 100 à 2000 ms, 1 à 100 répétitions, curseur de 200 à 2000 ms ou 0")
        }
    }
}

impl Pointer {
    pub fn check(&self) -> Result<()> {
        if (-100..=100).contains(&self.speed)
            && (10..=500).contains(&self.scroll)
            && (100..=2_000).contains(&self.double_click_ms)
        {
            Ok(())
        } else {
            invalid("vitesse de -100 à 100, molette de 10 à 500 %, double-clic de 100 à 2000 ms")
        }
    }
}

fn output(program: &str, args: &[&str]) -> Result<String> {
    if cfg!(windows) {
        return invalid(NEEDS_KDE);
    }
    let result = Command::new(program).args(args).output();
    match result {
        Ok(done) if done.status.success() => {
            Ok(String::from_utf8_lossy(&done.stdout).trim().to_string())
        }
        // Un autre bureau n'a pas de KWin sur son bus.
        Ok(done) if String::from_utf8_lossy(&done.stderr).contains("was not provided") => {
            invalid(NEEDS_KDE)
        }
        Ok(done) => Err(Error::File(format!(
            "{program} : {}",
            String::from_utf8_lossy(&done.stderr).trim()
        ))),
        Err(_) => invalid(NEEDS_KDE),
    }
}

fn read_key(file: &str, group: &str, key: &str, fallback: u32) -> Result<u32> {
    let text = output(
        "kreadconfig6",
        &["--file", file, "--group", group, "--key", key],
    )?;
    Ok(text
        .parse::<f64>()
        .map_or(fallback, |value| value.round().max(0.0) as u32))
}

fn write_key(file: &str, group: &str, key: &str, value: u32) -> Result<()> {
    let value = value.to_string();
    let args = [
        "--notify", "--file", file, "--group", group, "--key", key, &value,
    ];
    output("kwriteconfig6", &args).map(|_| ())
}

pub fn read_keyboard() -> Result<Keyboard> {
    Ok(Keyboard {
        delay_ms: read_key("kcminputrc", "Keyboard", "RepeatDelay", DELAY_MS)?,
        rate: read_key("kcminputrc", "Keyboard", "RepeatRate", RATE)?,
        blink_ms: read_key("kdeglobals", "KDE", "CursorBlinkRate", BLINK_MS)?,
    })
}

/// N'écrit que ce qui change, puis relit.
pub fn write_keyboard(wanted: Keyboard) -> Result<Keyboard> {
    wanted.check()?;
    let now = read_keyboard()?;
    if now.delay_ms != wanted.delay_ms {
        write_key("kcminputrc", "Keyboard", "RepeatDelay", wanted.delay_ms)?;
    }
    if now.rate != wanted.rate {
        write_key("kcminputrc", "Keyboard", "RepeatRate", wanted.rate)?;
    }
    if now.blink_ms != wanted.blink_ms {
        write_key("kdeglobals", "KDE", "CursorBlinkRate", wanted.blink_ms)?;
    }
    let after = read_keyboard()?;
    if after == wanted {
        Ok(after)
    } else {
        Err(Error::Mismatch("clavier du bureau".into()))
    }
}

/// Première disposition de clavier du bureau, nommée comme par XKB (`fr`, `us`).
#[cfg(windows)]
pub fn keyboard_language() -> Option<String> {
    crate::windows::keyboard_layout().map(str::to_string)
}

/// Première disposition de clavier du bureau, nommée comme par XKB (`fr`, `us`).
#[cfg(unix)]
pub fn keyboard_language() -> Option<String> {
    let first = |text: &str| {
        let name = text.split(',').next().unwrap_or_default().trim();
        (!name.is_empty()).then(|| name.to_string())
    };
    let kde = [
        "--file",
        "kxkbrc",
        "--group",
        "Layout",
        "--key",
        "LayoutList",
    ];
    output("kreadconfig6", &kde)
        .ok()
        .and_then(|text| first(&text))
        .or_else(|| {
            let status = output("localectl", &["status"]).ok()?;
            let (_, rest) = status.split_once("X11 Layout:")?;
            first(rest.lines().next()?)
        })
}

const KWIN: &str = "org.kde.KWin";
const DEVICE: &str = "org.kde.KWin.InputDevice";

fn device_path(name: &str) -> String {
    format!("/org/kde/KWin/InputDevice/{name}")
}

/// Une valeur par ligne, sans son type : `d 0.2` donne `0.2`.
fn values(text: &str) -> Vec<&str> {
    text.lines()
        .map(|line| line.split_once(' ').map_or("", |(_, value)| value.trim()))
        .collect()
}

fn properties(name: &str, wanted: &[&str]) -> Result<Vec<String>> {
    let path = device_path(name);
    let mut args = vec!["--user", "get-property", KWIN, &path, DEVICE];
    args.extend(wanted);
    let text = output("busctl", &args)?;
    let found = values(&text);
    if found.len() == wanted.len() {
        Ok(found.into_iter().map(str::to_string).collect())
    } else {
        Err(Error::Protocol("réponse inattendue de KWin".into()))
    }
}

/// La souris présente plusieurs périphériques ; un seul règle le pointeur.
fn find_mouse() -> Result<String> {
    let manager = "org.kde.KWin.InputDeviceManager";
    let args = [
        "--user",
        "get-property",
        KWIN,
        "/org/kde/KWin/InputDevice",
        manager,
        "devicesSysNames",
    ];
    let model = DeviceModel::KoneIi;
    let identity = [
        model.vendor_id().to_string(),
        model.product_id().to_string(),
        "true".to_string(),
        "true".to_string(),
    ];
    let wanted = [
        "vendor",
        "product",
        "pointer",
        "supportsPointerAcceleration",
    ];
    output("busctl", &args)?
        .split('"')
        .filter(|name| name.starts_with("event"))
        .find(|name| properties(name, &wanted).is_ok_and(|found| found == identity))
        .map(str::to_string)
        .ok_or(Error::NotFound(model))
}

pub fn read_pointer() -> Result<Pointer> {
    let found = properties(
        &find_mouse()?,
        &[
            "pointerAcceleration",
            "pointerAccelerationProfileFlat",
            "scrollFactor",
            "naturalScroll",
            "leftHanded",
        ],
    )?;
    let percent = |text: &str| {
        text.parse::<f64>()
            .map(|value| (value * 100.0).round() as i32)
            .map_err(|_| Error::Protocol("réponse inattendue de KWin".into()))
    };
    Ok(Pointer {
        speed: percent(&found[0])?,
        acceleration: found[1] != "true",
        scroll: percent(&found[2])?.unsigned_abs(),
        natural_scroll: found[3] == "true",
        left_handed: found[4] == "true",
        double_click_ms: read_key("kdeglobals", "KDE", "DoubleClickInterval", DOUBLE_CLICK_MS)?,
    })
}

/// Écrit ce qui change pour la Kone II seulement, puis relit. Le double-clic
/// est commun à toutes les souris.
pub fn write_pointer(wanted: Pointer) -> Result<Pointer> {
    wanted.check()?;
    let now = read_pointer()?;
    let path = device_path(&find_mouse()?);
    let set = |name: &str, kind: &str, value: String| {
        let args = [
            "--user",
            "set-property",
            KWIN,
            &path,
            DEVICE,
            name,
            kind,
            "--",
            &value,
        ];
        output("busctl", &args).map(|_| ())
    };
    let ratio = |percent: i32| (f64::from(percent) / 100.0).to_string();
    if now.acceleration != wanted.acceleration {
        let profile = if wanted.acceleration {
            "Adaptive"
        } else {
            "Flat"
        };
        let name = format!("pointerAccelerationProfile{profile}");
        set(&name, "b", "true".into())?;
    }
    if now.speed != wanted.speed {
        set("pointerAcceleration", "d", ratio(wanted.speed))?;
    }
    if now.scroll != wanted.scroll {
        set("scrollFactor", "d", ratio(wanted.scroll as i32))?;
    }
    if now.natural_scroll != wanted.natural_scroll {
        set("naturalScroll", "b", wanted.natural_scroll.to_string())?;
    }
    if now.left_handed != wanted.left_handed {
        set("leftHanded", "b", wanted.left_handed.to_string())?;
    }
    if now.double_click_ms != wanted.double_click_ms {
        write_key(
            "kdeglobals",
            "KDE",
            "DoubleClickInterval",
            wanted.double_click_ms,
        )?;
    }
    let after = read_pointer()?;
    if after == wanted {
        Ok(after)
    } else {
        Err(Error::Mismatch("pointeur du bureau".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kwin_answers_lose_their_type() {
        assert_eq!(values("u 4341\nd -0.2\nb true"), ["4341", "-0.2", "true"]);
    }

    #[test]
    fn unusable_values_are_refused() {
        let keyboard = Keyboard {
            delay_ms: 600,
            rate: 25,
            blink_ms: 0,
        };
        assert!(keyboard.check().is_ok());
        assert!(
            Keyboard {
                rate: 0,
                ..keyboard
            }
            .check()
            .is_err()
        );
        assert!(
            Keyboard {
                blink_ms: 50,
                ..keyboard
            }
            .check()
            .is_err()
        );
    }
}
