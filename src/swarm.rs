//! Macros de jeux de Swarm, lues dans la copie que possède l'utilisateur.
//!
//! Swarm les range dans `macro_list.dat`, que son programme contient aussi sous
//! forme compressée. Ces fichiers appartiennent au constructeur : l'application
//! sait les lire, elle ne les fournit pas.

use std::io::Read;
use std::path::Path;

use flate2::read::ZlibDecoder;

use crate::link::{Error, Result};
use crate::macros::{Event, Macro};

const MAGIC: &[u8] = b"ROCCAT01";
const SIZE_MAX: u64 = 64 << 20;
const RECORD_LEN: usize = 16_471;
const NAME: std::ops::Range<usize> = 5..85;
const EVENTS: usize = 87;

/// Les macros d'un jeu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Game {
    pub name: String,
    pub macros: Vec<Macro>,
}

fn broken() -> Error {
    Error::File("liste de macros Swarm abîmée".into())
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, len: usize) -> Result<&'a [u8]> {
        let (head, tail) = self.0.split_at_checked(len).ok_or_else(broken)?;
        self.0 = tail;
        Ok(head)
    }

    fn count(&mut self) -> Result<usize> {
        let bytes = self.take(4)?.try_into().map_err(|_| broken())?;
        Ok(u32::from_be_bytes(bytes) as usize)
    }
}

/// Coupe sans casser un caractère : l'appareil limite la longueur des noms.
fn shorten(text: &str, max: usize) -> String {
    let end = (0..=max.min(text.len()))
        .rev()
        .find(|at| text.is_char_boundary(*at))
        .unwrap_or(0);
    text[..end].trim().to_string()
}

fn parse_macro(game: &str, record: &[u8]) -> Result<Macro> {
    if record.len() != RECORD_LEN {
        return Err(broken());
    }
    let name = record[NAME].split(|byte| *byte == 0).next().unwrap_or(&[]);
    let mut content = Macro::new(shorten(&String::from_utf8_lossy(name), 31));
    content.group = shorten(game, 39);
    let count = usize::from(u16::from_le_bytes([record[85], record[86]]));
    let events = record.get(EVENTS..EVENTS + 8 * count).ok_or_else(broken)?;
    // Swarm note l'attente après chaque étape ; l'application, avant.
    let mut wait = 0;
    for event in events.as_chunks::<8>().0 {
        content.events.push(Event {
            delay_ms: wait,
            usage: event[0],
            pressed: match event[1] {
                1 => true,
                2 => false,
                _ => return Err(broken()),
            },
        });
        wait = u32::from_le_bytes([event[4], event[5], event[6], event[7]]);
    }
    content.validate()?;
    Ok(content)
}

pub fn parse(bytes: &[u8]) -> Result<Vec<Game>> {
    let mut reader = Reader(bytes.strip_prefix(MAGIC).ok_or_else(broken)?);
    let mut games = Vec::new();
    for _ in 0..reader.count()? {
        let len = reader.count()?;
        let units: Vec<u16> = reader
            .take(len)?
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_be_bytes(*pair))
            .collect();
        let name = String::from_utf16_lossy(&units);
        let mut macros = Vec::new();
        for _ in 0..reader.count()? {
            let len = reader.count()?;
            macros.push(parse_macro(&name, reader.take(len)?)?);
        }
        games.push(Game { name, macros });
    }
    Ok(games)
}

/// Cherche la liste compressée dans un programme : longueur, puis flux zlib.
fn unpack(bytes: &[u8]) -> Option<Vec<u8>> {
    bytes.windows(2).enumerate().skip(4).find_map(|(at, head)| {
        if head[0] != 0x78 || !matches!(head[1], 0x01 | 0x5e | 0x9c | 0xda) {
            return None;
        }
        let len = u32::from_be_bytes(bytes[at - 4..at].try_into().ok()?);
        if len < 1024 || u64::from(len) > SIZE_MAX {
            return None;
        }
        let mut stream = ZlibDecoder::new(&bytes[at..]);
        let mut magic = [0; MAGIC.len()];
        stream.read_exact(&mut magic).ok()?;
        if magic != MAGIC {
            return None;
        }
        let mut list = magic.to_vec();
        stream.take(u64::from(len)).read_to_end(&mut list).ok()?;
        (list.len() == len as usize).then_some(list)
    })
}

/// Accepte `macro_list.dat` ou le programme `ROCCAT_Swarm_Monitor.exe`.
pub fn read_macros(path: &Path) -> Result<Vec<Game>> {
    let failed = |error: std::io::Error| Error::File(format!("{} : {error}", path.display()));
    let file = std::fs::File::open(path).map_err(failed)?;
    if file.metadata().map_err(failed)?.len() > SIZE_MAX {
        return Err(Error::File(format!(
            "{} est trop volumineux",
            path.display()
        )));
    }
    let mut bytes = Vec::new();
    file.take(SIZE_MAX)
        .read_to_end(&mut bytes)
        .map_err(failed)?;
    if bytes.starts_with(MAGIC) {
        return parse(&bytes);
    }
    let list =
        unpack(&bytes).ok_or_else(|| Error::File("aucune macro Swarm dans ce fichier".into()))?;
    parse(&list)
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    fn list() -> Vec<u8> {
        let mut record = vec![0; RECORD_LEN];
        record[5..9].copy_from_slice(b"Saut");
        record[85] = 2;
        record[87..95].copy_from_slice(&[0x2c, 1, 0, 0, 50, 0, 0, 0]);
        record[95..97].copy_from_slice(&[0x2c, 2]);
        let mut bytes = MAGIC.to_vec();
        bytes.extend(1u32.to_be_bytes());
        bytes.extend(6u32.to_be_bytes());
        "Jeu"
            .encode_utf16()
            .for_each(|unit| bytes.extend(unit.to_be_bytes()));
        bytes.extend(1u32.to_be_bytes());
        bytes.extend((RECORD_LEN as u32).to_be_bytes());
        bytes.extend(record);
        bytes
    }

    #[test]
    fn a_swarm_list_keeps_its_delays() {
        let games = parse(&list()).unwrap();
        let found = &games[0].macros[0];
        assert_eq!(
            (games[0].name.as_str(), found.name.as_str()),
            ("Jeu", "Saut")
        );
        let steps: Vec<_> = found
            .events
            .iter()
            .map(|e| (e.pressed, e.delay_ms))
            .collect();
        assert_eq!(steps, [(true, 0), (false, 50)]);
    }

    #[test]
    fn the_list_is_found_inside_a_program() {
        let list = list();
        let mut packed = flate2::write::ZlibEncoder::new(Vec::new(), Default::default());
        packed.write_all(&list).unwrap();
        let mut program = b"MZ x\x9c faux debut".to_vec();
        program.extend((list.len() as u32).to_be_bytes());
        program.extend(packed.finish().unwrap());
        program.extend([0; 64]);
        assert_eq!(unpack(&program), Some(list));
    }

    #[test]
    fn a_truncated_list_is_refused() {
        let list = list();
        for len in [0, 8, 12, 30, list.len() - 1] {
            assert!(parse(&list[..len]).is_err(), "{len}");
        }
    }
}
