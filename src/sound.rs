//! Sons de frappe et d'événements, fabriqués par l'application.

use std::f32::consts::TAU;
use std::path::{Path, PathBuf};
#[cfg(unix)]
use std::process::{Child, Command, Stdio};

use crate::keys::fold;
#[cfg(unix)]
use crate::link::invalid;
use crate::link::{Error, Result};

const RATE: u32 = 48_000;
/// Au-delà, les nouvelles frappes restent muettes plutôt que de s'empiler.
#[cfg(unix)]
const PLAYING_MAX: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sound {
    Click,
    Typewriter,
    Beam,
    SciFi,
    Profile,
    Sleep,
    Wake,
}

impl Sound {
    /// Sons proposés pour la frappe.
    pub const TYPING: [Self; 4] = [Self::Click, Self::Typewriter, Self::Beam, Self::SciFi];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Click => "Clic",
            Self::Typewriter => "Machine à écrire",
            Self::Beam => "Rayon",
            Self::SciFi => "Science-fiction",
            Self::Profile => "Changement de profil",
            Self::Sleep => "Mise en veille",
            Self::Wake => "Réveil",
        }
    }

    pub const fn slug(self) -> &'static str {
        match self {
            Self::Click => "clic",
            Self::Typewriter => "machine",
            Self::Beam => "rayon",
            Self::SciFi => "science-fiction",
            Self::Profile => "profil",
            Self::Sleep => "veille",
            Self::Wake => "reveil",
        }
    }

    pub fn typing(text: &str) -> Result<Self> {
        let wanted = fold(text);
        Self::TYPING
            .into_iter()
            .find(|sound| fold(sound.slug()) == wanted)
            .ok_or_else(|| Error::Invalid(format!("son « {text} » inconnu")))
    }

    /// Durée en secondes, puis forme d'onde entre −1 et 1.
    fn wave(self) -> (f32, fn(f32, f32) -> f32) {
        fn tone(t: f32, hz: f32) -> f32 {
            (TAU * hz * t).sin()
        }
        /// Fréquence qui glisse de `from` à `to` pendant `length`.
        fn slide(t: f32, from: f32, to: f32, length: f32) -> f32 {
            (TAU * (from * t + (to - from) * t * t / (2.0 * length))).sin()
        }
        match self {
            Self::Click => (0.03, |t, noise| {
                (0.6 * noise + 0.4 * tone(t, 2_100.0)) * (-t * 260.0).exp()
            }),
            Self::Typewriter => (0.11, |t, noise| {
                let strike = (0.7 * noise + 0.3 * tone(t, 900.0)) * (-t * 120.0).exp();
                let later = (t - 0.045).max(0.0);
                let back = if t > 0.045 {
                    noise * (-later * 170.0).exp()
                } else {
                    0.0
                };
                strike + 0.35 * back
            }),
            Self::Beam => (0.16, |t, _| {
                0.8 * slide(t, 1_900.0, 260.0, 0.16) * (-t * 16.0).exp()
            }),
            Self::SciFi => (0.18, |t, _| {
                0.8 * (TAU * 620.0 * t + 4.0 * tone(t, 95.0)).sin() * (-t * 17.0).exp()
            }),
            Self::Profile => (0.26, |t, _| {
                let hz = if t < 0.1 { 660.0 } else { 990.0 };
                0.6 * tone(t, hz) * (-(t % 0.1) * 9.0).exp() * (1.0 - t / 0.26)
            }),
            Self::Sleep => (0.6, |t, _| {
                0.6 * slide(t, 620.0, 210.0, 0.6) * (1.0 - t / 0.6)
            }),
            Self::Wake => (0.6, |t, _| {
                0.6 * slide(t, 210.0, 620.0, 0.6) * (1.0 - t / 0.6)
            }),
        }
    }

    /// Fichier WAV mono, 16 bits.
    pub fn wav(self, percent: u8) -> Vec<u8> {
        let (length, wave) = self.wave();
        let count = (length * RATE as f32) as u32;
        let gain = f32::from(percent.min(100)) / 100.0 * 0.8 * f32::from(i16::MAX);
        let size = count * 2;
        let mut bytes = b"RIFF".to_vec();
        bytes.extend((36 + size).to_le_bytes());
        bytes.extend(b"WAVEfmt ");
        bytes.extend(16u32.to_le_bytes());
        bytes.extend([1, 0, 1, 0]);
        bytes.extend(RATE.to_le_bytes());
        bytes.extend((RATE * 2).to_le_bytes());
        bytes.extend([2, 0, 16, 0]);
        bytes.extend(b"data");
        bytes.extend(size.to_le_bytes());
        // Bruit reproductible : le même son à chaque fois.
        let mut seed = 0x2545_f491_u32;
        for index in 0..count {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let noise = seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
            let value = wave(index as f32 / RATE as f32, noise).clamp(-1.0, 1.0);
            bytes.extend(((value * gain) as i16).to_le_bytes());
        }
        bytes
    }
}

/// Joue des sons avec le lecteur du système.
pub struct Player {
    folder: PathBuf,
    #[cfg(unix)]
    playing: Vec<Child>,
}

impl Player {
    pub fn new(folder: PathBuf) -> Self {
        Self {
            folder,
            #[cfg(unix)]
            playing: Vec::new(),
        }
    }

    pub fn play(&mut self, sound: Sound, percent: u8) -> Result<()> {
        if percent == 0 {
            return Ok(());
        }
        let path = self.folder.join(format!("{}-{percent}.wav", sound.slug()));
        if !path.exists() {
            std::fs::create_dir_all(&self.folder)
                .and_then(|()| std::fs::write(&path, sound.wav(percent)))
                .map_err(|error| Error::File(format!("{} : {error}", path.display())))?;
        }
        self.start(&path)
    }

    #[cfg(windows)]
    fn start(&mut self, path: &Path) -> Result<()> {
        crate::windows::play(path)
    }

    #[cfg(unix)]
    fn start(&mut self, path: &Path) -> Result<()> {
        self.playing
            .retain_mut(|child| matches!(child.try_wait(), Ok(None)));
        if self.playing.len() >= PLAYING_MAX {
            return Ok(());
        }
        for program in ["pw-play", "paplay", "aplay"] {
            let started = Command::new(program)
                .arg(path)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
            if let Ok(child) = started {
                self.playing.push(child);
                return Ok(());
            }
        }
        invalid("aucun lecteur de son : installez pw-play, paplay ou aplay")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sound_is_audible_and_ends_quietly() {
        for sound in [
            Sound::Click,
            Sound::Typewriter,
            Sound::Beam,
            Sound::SciFi,
            Sound::Profile,
            Sound::Sleep,
            Sound::Wake,
        ] {
            let bytes = sound.wav(100);
            assert_eq!(bytes[4..8], (bytes.len() as u32 - 8).to_le_bytes());
            let samples: Vec<i16> = bytes[44..]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| i16::from_le_bytes(*pair))
                .collect();
            let peak = |part: &[i16]| part.iter().map(|v| v.unsigned_abs()).max().unwrap();
            assert!(peak(&samples) > 9_000, "{sound:?}");
            assert!(peak(&samples[samples.len() - 40..]) < 3_000, "{sound:?}");
            assert!(sound.wav(0)[44..].iter().all(|byte| *byte == 0));
        }
    }
}
