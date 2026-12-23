//! Récupération des microprogrammes chez Turtle Beach.
//!
//! Vulcan Pro : la demande publique de Swarm I, un modèle et rien de personnel.
//! Kone II : l'adresse publique du paquet. Les notes de version, publiques elles
//! aussi, disent si un module plus récent est sorti.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::{Image, identify_bytes};
use crate::DeviceModel;
use crate::link::{Error, Result};

const SERVER: &str = "https://acpv.prod.turtlebeach.com/swarm1/autoupdate/en";
/// Zéro partout : le serveur décrit alors le dernier paquet publié.
const QUESTION: &str = r#"data={"system":27,"version":"0.0","protocol":2,"hardware":{"30F7":{"driver":"0.0","firmware":0}},"software":{}}"#;
const MAX_ARCHIVE: usize = 32 * 1024 * 1024;

const KONE_NOTES: &str =
    "https://acpr.prod.turtlebeach.com/swarm2/releasetextnotes/complete/383/2-3/0.json";
const KONE_PACKAGE: &str = "https://acpr.prod.turtlebeach.com/swarm2/download/2648/917/firmware.7z";
const KONE_PACKAGE_SIZE: usize = 35_631;
/// Module qui a publié ce paquet, donc le microprogramme 1.15.
const KONE_MODULE: [u16; 4] = [1, 0, 0, 9];

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Package {
    pub version: String,
    size: usize,
    file: String,
    /// Module publié après ce paquet, au contenu inconnu de l'application.
    #[serde(skip)]
    pub newer: Option<String>,
}

fn fail<T>(text: impl Into<String>) -> Result<T> {
    Err(Error::File(text.into()))
}

fn parse(answer: &[u8]) -> Result<Package> {
    #[derive(Deserialize)]
    struct Details {
        hardware: std::collections::BTreeMap<String, Package>,
    }
    let (status, mut details): (String, Details) = serde_json::from_slice(answer)
        .map_err(|_| Error::File("réponse inattendue de Turtle Beach".into()))?;
    match details.hardware.remove("30F7") {
        Some(package) if status == "successfully" => Ok(package),
        _ => fail("Turtle Beach n’annonce aucun paquet pour ce clavier"),
    }
}

/// Dernière version du module de la Kone II dans les notes publiques.
fn latest_module(notes: &[u8]) -> Result<[u16; 4]> {
    let notes: serde_json::Value = serde_json::from_slice(notes)
        .map_err(|_| Error::File("réponse inattendue de Turtle Beach".into()))?;
    let version = |text: &String| {
        let parts: Option<Vec<u16>> = text.split('.').map(|part| part.parse().ok()).collect();
        <[u16; 4]>::try_from(parts?).ok()
    };
    notes
        .pointer("/Hardware/10F5/5008/Kone II/en/DEVICE")
        .and_then(|versions| versions.as_object()?.keys().filter_map(version).max())
        .ok_or_else(|| Error::File("Turtle Beach n’annonce aucun paquet pour cette souris".into()))
}

fn kone_package(module: [u16; 4]) -> Package {
    let text = |module: [u16; 4]| module.map(|part| part.to_string()).join(".");
    Package {
        version: text(KONE_MODULE),
        size: KONE_PACKAGE_SIZE,
        file: KONE_PACKAGE.into(),
        newer: (module > KONE_MODULE).then(|| text(module)),
    }
}

fn run(program: &str, args: &[&str]) -> Result<Vec<u8>> {
    match crate::system::quiet(program).args(args).output() {
        Ok(done) if done.status.success() => Ok(done.stdout),
        Ok(done) => fail(format!(
            "{program} : {}",
            String::from_utf8_lossy(&done.stderr).trim()
        )),
        Err(error) => fail(format!("{program} est nécessaire : {error}")),
    }
}

fn fetch(url: &str, more: &[&str]) -> Result<Vec<u8>> {
    if !url.starts_with("https://") {
        return fail("adresse de téléchargement refusée : elle n’est pas chiffrée");
    }
    let limit = MAX_ARCHIVE.to_string();
    let mut args = vec!["-sS", "--fail", "--proto", "=https", "--max-time", "120"];
    args.extend(["--max-filesize", &limit]);
    args.extend(more);
    args.extend(["--url", url]);
    run("curl", &args)
}

/// Demande à Turtle Beach le dernier paquet connu pour ce modèle.
pub fn latest(model: DeviceModel) -> Result<Package> {
    match model {
        DeviceModel::VulcanPro => parse(&fetch(SERVER, &["--data-urlencode", QUESTION])?),
        DeviceModel::KoneIi => Ok(kone_package(latest_module(&fetch(KONE_NOTES, &[])?)?)),
    }
}

/// Télécharge le paquet et range dans `folder` l'image qu'il contient, si son
/// empreinte est celle d'une version officielle connue.
pub fn download(model: DeviceModel, package: &Package, folder: &Path) -> Result<(Image, PathBuf)> {
    // Le serveur répond par l'adresse de l'archive, pas par l'archive.
    let link = String::from_utf8(fetch(&package.file, &[])?)
        .map_err(|_| Error::File("lien de téléchargement illisible".into()))?;
    let archive = fetch(link.trim(), &[])?;
    if archive.len() != package.size {
        return fail("téléchargement incomplet");
    }
    let io = |error: std::io::Error| Error::File(format!("{} : {error}", folder.display()));
    fs::create_dir_all(folder).map_err(io)?;
    let temporary = folder.join(format!("paquet-{}.7z", std::process::id()));
    fs::write(&temporary, archive).map_err(io)?;
    let bytes = extract(model, &temporary);
    let _ = fs::remove_file(&temporary);
    let image = identify_bytes(bytes?).map_err(|_| {
        Error::File(format!(
            "le paquet officiel {} contient une image que cette version de l’application ne connaît pas encore",
            package.version
        ))
    })?;
    if image.model != model {
        return fail("le paquet officiel contient l’image d’un autre appareil");
    }
    let name = match model {
        DeviceModel::KoneIi => "Kone_II",
        DeviceModel::VulcanPro => "Vulcan_Pro",
    };
    let path = folder.join(format!("{name}_{}.bin", image.version));
    fs::write(&path, &image.bytes).map_err(io)?;
    Ok((image, path))
}

/// Lit les archives 7z. Windows livre le même outil sous un autre nom.
const ARCHIVER: &str = if cfg!(windows) { "tar" } else { "bsdtar" };

/// Sort l'image en mémoire : aucun nom de l'archive ne sert de chemin.
fn extract(model: DeviceModel, archive: &Path) -> Result<Vec<u8>> {
    let start = match model {
        DeviceModel::KoneIi => "data/Firmware/KONE_II/10F5_5008/",
        DeviceModel::VulcanPro => "data/VULCAN_PRO/firmware/fw_",
    };
    let archive = archive.to_string_lossy();
    let names = run(ARCHIVER, &["-tf", &archive])?;
    let names = String::from_utf8_lossy(&names);
    let Some(name) = names
        .lines()
        .find(|name| name.starts_with(start) && name.ends_with(".bin"))
    else {
        return fail("ce paquet ne contient aucun microprogramme");
    };
    run(ARCHIVER, &["-xOf", &archive, name])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_server_answer_names_the_package() {
        let answer = br#"["successfully",{"swarm":{"version":"19482"},"hardware":{"30F7":{"id":223,"version":"1.0013","size":6224250,"file":"https:\/\/exemple.test\/4012"}},"software":null}]"#;
        let package = parse(answer).unwrap();
        assert_eq!(
            (package.version.as_str(), package.size),
            ("1.0013", 6_224_250)
        );
        assert_eq!(package.file, "https://exemple.test/4012");
    }

    #[test]
    fn an_empty_or_foreign_answer_is_refused() {
        for answer in [
            &b""[..],
            b"No api version found.",
            br#"["successfully",{"hardware":{}}]"#,
        ] {
            assert!(parse(answer).is_err());
        }
    }

    #[test]
    fn the_public_notes_tell_when_a_newer_module_exists() {
        let notes = |versions: &str| {
            format!(
                r#"{{"Hardware":{{"10F5":{{"5008":{{"Kone II":{{"en":{{"DEVICE":{{{versions}}}}}}}}}}}}}}}"#
            )
        };
        let known = latest_module(notes(r#""1.0.0.9":[],"1.0.0.8":[]"#).as_bytes()).unwrap();
        assert_eq!(kone_package(known).newer, None);
        let later = latest_module(notes(r#""1.0.0.9":[],"1.0.0.10":[]"#).as_bytes()).unwrap();
        assert_eq!(kone_package(later).newer.as_deref(), Some("1.0.0.10"));
        assert!(latest_module(notes("").as_bytes()).is_err());
        assert!(latest_module(b"No api version found.").is_err());
    }

    #[test]
    fn only_encrypted_addresses_are_followed() {
        assert!(fetch("http://exemple.test/a.7z", &[]).is_err());
        assert!(fetch("-o/tmp/a", &[]).is_err());
    }
}
