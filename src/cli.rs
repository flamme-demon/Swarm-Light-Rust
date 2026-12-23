//! Ligne de commande : chaque réglage de la fenêtre a son équivalent ici.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use peripheriques_linux::action::{Action, CATALOGUE, Group, Playback};
use peripheriques_linux::ambience::Ambience;
use peripheriques_linux::catalog::{self, Id};
use peripheriques_linux::hid::Light;
use peripheriques_linux::lamp::Zones;
use peripheriques_linux::link::{self, Error, Result, Rgb, invalid};
use peripheriques_linux::macros::Macro;
use peripheriques_linux::profile::{self, Profile};
use peripheriques_linux::sound::Sound;
use peripheriques_linux::store::{self, Store};
use peripheriques_linux::{
    DeviceModel, desktop, firmware, hid, keys, kone, listener, live, swarm, vulcan,
};

pub const HELP: &str = "\
Sans argument, ouvre la fenêtre.

  etat                                   appareils, versions et profils actifs
  actions                                fonctions que l’on peut poser sur une touche
  veille                                 ouvre les programmes demandés par les touches,
                                         partage Easy-Shift[+], change de profil selon le jeu,
                                         anime les effets que le clavier ne sait pas faire
  auto <programme> <clavier|souris> <1-5|non>
                                         active un profil tant qu’un programme tourne

Autres claviers et souris ROCCAT et Turtle Beach :
  fiche <numéros>                        ce que l’appareil annonce, pour aider à l’ajouter
  lumiere <numéros>                      ce que l’ordinateur lui fait afficher
  lumiere <numéros> [effet=vague] [vitesse=6] [luminosite=80] [degrade=2]
                    [couleur=#ff0000] [zone1=#ff0000] [touche:F1=#00ff00] …
  lumiere <numéros> origine              rend sa lumière à l’appareil
  numéros : ceux que donne « etat », comme 1e7d:311a ; il faut la fenêtre ou « veille »

Pour « clavier » et « souris » :
  … profil [1-5]                         lit ou change le profil actif
  … lire <1-5>                           montre tous les réglages d’un profil
  … exporter <1-5> <fichier>             enregistre un profil
  … importer <1-5> <fichier>             écrit un profil enregistré
  … copier <1-5> <1-5>                   recopie un profil sur un autre
  … annuler <1-5>                        remet le profil d’avant la dernière écriture
  … sauver <fichier>                     enregistre les cinq profils
  … restaurer <fichier>                  remet les cinq profils
  … touche <1-5> <touche> <fonction>     pose une fonction
  … macro <1-5> <touche> <fichier>       pose une macro
  … cible <1-5> <touche> <programme ou adresse>
  … touches-origine <1-5>                remet les fonctions d’origine

Clavier :
  clavier eclairage <1-5> [effet=vague] [vitesse=6] [luminosite=80] [degrade=2]
                          [couleur=#ff0000] [touche:F1=#00ff00] …
  clavier jeu <1-5> <touche> <touche|muette>
  clavier animer <1-5>                   calcule l’effet sur l’ordinateur (Ctrl+C pour finir)
  clavier frappes <oui|non>              suit vos frappes, pour les effets et les sons
  clavier son <1-5> <clic|machine|rayon|science-fiction|aucun> [volume]
  clavier sons-evenements <oui|non>      profil changé, mise en veille, réveil
  touches : f:F5  fn:F5  m:1 à m:6  molette:1 à molette:4  shift:A  verrmaj

Souris :
  souris reglages <1-5> [dpi1=800] [palier1=oui] [palier=2] [couleur-palier1=#ff0000]
                        [frequence=1000] [lissage=non] [effet=vague] [vitesse=6]
                        [luminosite=80] [veille=15] [couleur=#ff0000] [zone1=#ff0000] …
  souris capteur [decollage=1|2|calibree] [rebond=0-10]
  souris calibrer
  souris usine --confirmer               efface les cinq profils de la souris
  touches : gauche droit milieu molette-gauche molette-droite molette-haut molette-bas
            dpi-plus dpi-moins avant arrière easy-shift ; shift:… pour Easy-Shift[+]

Macros :
  macro liste
  macro creer <nom> <pas> [fois=3|tenue|boucle]
        pas séparés par des espaces : « ctrl+c 200 ctrl+v » (nombres = attente en ms)
  macro jeux <fichier>                   jeux trouvés dans ROCCAT_Swarm_Monitor.exe
                                         ou dans macro_list.dat
  macro importer <fichier> <jeu|tout>    ajoute leurs macros à votre bibliothèque

Bureau KDE :
  bureau                                 montre les réglages actuels
  bureau clavier [delai=600] [repetition=25] [curseur=1000]
  bureau souris [vitesse=0] [acceleration=oui] [molette=100] [inverser=non]
                [gaucher=non] [double-clic=400]

Essai réel :
  essai <clavier|souris> --confirmer     change puis remet quelques réglages du profil 5

Microprogramme :
  firmware etat
  firmware telecharger <clavier|souris>      récupère l’image officielle chez Turtle Beach
  firmware verifier <image>
  firmware installer <image> --confirmer      Kone II ; ne la débranchez pas
";

pub fn run(args: &[String]) -> Result<()> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["aide" | "--aide" | "-h" | "--help"] => print!("{HELP}"),
        ["etat" | "--list"] => status()?,
        ["actions"] => list_actions(),
        ["fiche", device] => match hid::sheet(id(device)?) {
            Some(sheet) => print!("{sheet}"),
            None => return invalid(format!("{device} n’est pas branché")),
        },
        ["lumiere", device, options @ ..] => ambience(id(device)?, options)?,
        ["veille"] => {
            println!("À l’écoute des appareils. Ctrl+C pour arrêter.");
            catch_interrupt();
            let store = Store::open()?;
            // La plus récente l'emporte : une ancienne peut dater d'une session fermée.
            store.relieve_watch()?;
            let control = Arc::new(live::Control::default());
            watch_relief(store.clone(), Arc::clone(&control));
            listener::run(&store, &INTERRUPTED, &control, |line| {
                println!("{line}");
            });
        }
        ["auto", program, device, slot] => auto(program, model(device)?, slot)?,
        ["firmware", "etat"] => status()?,
        ["firmware", "telecharger", device] => download(model(device)?)?,
        ["firmware", "verifier", path] => {
            let image = firmware::identify(Path::new(path))?;
            println!(
                "Image officielle : {} version {}, {} octets",
                image.model,
                image.version,
                image.bytes.len()
            );
        }
        ["firmware", "installer", path, "--confirmer"] => install(Path::new(path))?,
        ["firmware", "installer", ..] => {
            return invalid(
                "ajoutez --confirmer : la mémoire de la souris sera effacée puis réécrite",
            );
        }
        ["essai", device, "--confirmer"] => rehearse(model(device)?)?,
        ["essai", ..] => {
            return invalid(
                "essai <clavier|souris> --confirmer : le profil 5 sera modifié, puis remis",
            );
        }
        ["macro", "liste"] => {
            for item in Store::open()?.macros() {
                println!(
                    "{}\t{}\t{}",
                    item.content.group,
                    item.name,
                    item.path.display()
                );
            }
        }
        ["macro", "creer", name, steps, rest @ ..] => {
            let mut content = Macro::new(*name);
            type_steps(&mut content, steps)?;
            content.playback = match rest {
                [] => Playback::Times(1),
                ["tenue"] => Playback::WhileHeld,
                ["boucle"] => Playback::Toggle,
                [option] => {
                    Playback::Times(number(option.strip_prefix("fois=").unwrap_or(option))?)
                }
                _ => return invalid("options de macro en trop"),
            };
            println!("{}", Store::open()?.save_macro(&content)?.display());
        }
        ["macro", "jeux", path] => {
            for game in swarm::read_macros(Path::new(path))? {
                println!("{}\t{} macros", game.name, game.macros.len());
            }
        }
        ["macro", "importer", path, wanted] => import_macros(Path::new(path), wanted)?,
        ["bureau"] => {
            show_keyboard(desktop::read_keyboard()?);
            show_pointer(desktop::read_pointer()?);
        }
        ["bureau", "clavier", options @ ..] => desktop_keyboard(options)?,
        ["bureau", "souris", options @ ..] => desktop_pointer(options)?,
        ["clavier", "frappes", answer] => {
            let wanted = yes_no(answer)?;
            preferences(|preferences| preferences.frappes = wanted)?;
        }
        ["clavier", "sons-evenements", answer] => {
            let wanted = yes_no(answer)?;
            preferences(|preferences| preferences.sons_evenements = wanted)?;
        }
        ["clavier", "son", profile, name, volume @ ..] => {
            let slot = slot(profile)?;
            let volume = match volume {
                [] => 60,
                [volume] => number(volume)?,
                _ => return invalid("un seul volume, de 0 à 100"),
            };
            let sound = match *name {
                "aucun" => None,
                name => Some((Sound::typing(name)?, volume)),
            };
            preferences(|preferences| preferences.set_typing_sound(slot, sound))?;
        }
        [device @ ("clavier" | "souris"), rest @ ..] => device_command(model(device)?, rest)?,
        _ => return invalid(format!("commande inconnue\n\n{HELP}")),
    }
    Ok(())
}

fn model(name: &str) -> Result<DeviceModel> {
    match name {
        "clavier" => Ok(DeviceModel::VulcanPro),
        "souris" => Ok(DeviceModel::KoneIi),
        _ => invalid("appareil attendu : clavier ou souris"),
    }
}

/// Numéros USB d'un appareil de la liste.
fn id(text: &str) -> Result<Id> {
    Id::parse(text)
        .filter(|id| catalog::find(*id).is_some())
        .map_or_else(
            || invalid(format!("appareil « {text} » inconnu, voyez « etat »")),
            Ok,
        )
}

/// Lit ou change l'éclairage prêté à un modèle simplement reconnu.
fn ambience(id: Id, options: &[&str]) -> Result<()> {
    let store = Store::open()?;
    let model = catalog::find(id);
    let Some(lamp) = model.and_then(|model| model.lamp) else {
        return invalid(format!("la lumière de {id} ne se règle pas ainsi"));
    };
    if options == ["origine"] {
        return preferences(|preferences| preferences.set_ambience(id, None));
    }
    let now = store.preferences()?.ambience(id);
    if options.is_empty() {
        match now {
            None => println!("{id} garde sa propre lumière."),
            Some(now) => show_ambience(&now, &lamp.zones),
        }
        return Ok(());
    }
    let mut wanted = now.unwrap_or_default();
    // La couleur commune efface les autres : elle passe d'abord.
    let mut own = Vec::new();
    for option in options {
        let (name, value) = split_option(option)?;
        match name.as_str() {
            "effet" => wanted.effect = vulcan::Effect::parse(value)?,
            "vitesse" => wanted.speed = number(value)?,
            "luminosite" => wanted.percent = number(value)?,
            "degrade" => match number::<usize>(value)? {
                0 => return invalid("dégradé : de 1 à 10"),
                rank => wanted.theme = rank - 1,
            },
            "couleur" => wanted.fill(Rgb::parse(value)?),
            name => own.push((mark(name, &lamp.zones)?, Rgb::parse(value)?)),
        }
    }
    for (mark, color) in own {
        wanted.set_color(mark, color);
    }
    wanted.check(&lamp.zones)?;
    show_ambience(&wanted, &lamp.zones);
    preferences(|preferences| preferences.set_ambience(id, Some(&wanted)))
}

/// Lumière désignée par `zone2` ou `touche:F1`.
fn mark(name: &str, zones: &Zones) -> Result<u8> {
    let mark = match zones {
        Zones::Keys(_) => name
            .strip_prefix("touche:")
            .and_then(vulcan::keys::by_name)
            .map(|key| key.led),
        Zones::Areas(_) => name
            .strip_prefix("zone")
            .and_then(|rank| rank.parse::<u8>().ok()?.checked_sub(1)),
    };
    mark.filter(|mark| zones.has(*mark))
        .map_or_else(|| invalid(format!("lumière « {name} » inconnue")), Ok)
}

fn show_ambience(ambience: &Ambience, zones: &Zones) {
    println!(
        "effet {}, vitesse {}, luminosité {} %, dégradé {}, couleur {}",
        ambience.effect.label(),
        ambience.speed,
        ambience.percent,
        ambience.theme + 1,
        ambience.color
    );
    for (mark, color) in &ambience.own {
        match zones {
            Zones::Keys(_) => {
                let key = vulcan::keys::every().find(|key| key.led == *mark);
                println!("  touche:{} {color}", key.map_or("?", |key| key.label));
            }
            Zones::Areas(areas) => {
                let name = areas.get(usize::from(*mark)).map_or("?", |area| area.name);
                println!("  zone{} {color}  {name}", mark + 1);
            }
        }
    }
}

fn slot(text: &str) -> Result<u8> {
    match text.parse::<u8>() {
        Ok(number @ 1..=5) => Ok(number - 1),
        _ => invalid(format!("profil « {text} » : attendu 1 à 5")),
    }
}

fn number<T: std::str::FromStr>(text: &str) -> Result<T> {
    text.parse()
        .or_else(|_| invalid(format!("nombre « {text} » invalide")))
}

fn yes_no(text: &str) -> Result<bool> {
    match text {
        "oui" => Ok(true),
        "non" => Ok(false),
        _ => invalid(format!("« {text} » : attendu oui ou non")),
    }
}

fn status() -> Result<()> {
    for status in hid::scan()? {
        let Some(version) = status.firmware_version().filter(|_| status.is_present()) else {
            println!("{}\t{}\tabsent", status.model.id(), status.model);
            continue;
        };
        let active = hid::open(status.model)
            .and_then(|mut port| link::read_active(&mut port))
            .map_or_else(
                |error| error.to_string(),
                |slot| format!("profil {} actif", slot + 1),
            );
        let update = match firmware::latest_known(status.model) {
            latest if latest > version => format!("version {version}, {latest} existe"),
            _ => format!("version {version}, à jour"),
        };
        println!(
            "{}\t{}\t{update}\t{active}",
            status.model.id(),
            status.model
        );
    }
    for found in hid::others() {
        let light = match found.light {
            Light::Unknown => "reconnu, pas encore réglable",
            Light::Different => "reconnu, mais ne répond pas comme prévu",
            Light::Denied => "lumière réglable, accès à autoriser",
            Light::Ready => "lumière réglable, jamais essayé",
        };
        println!("{}\t{}\t{light}", found.model.id, found.model.name);
    }
    Ok(())
}

fn list_actions() {
    for group in Group::ALL {
        println!("{}", group.label());
        for entry in CATALOGUE.iter().filter(|entry| entry.group == group) {
            println!("  {:<28}{}", entry.slug, entry.label);
        }
    }
    println!("Autres formes");
    for (form, meaning) in [
        (
            "visée:1600",
            "résolution précise tant que le bouton est tenu",
        ),
        ("touche:f13", "une touche du clavier"),
        ("ctrl+maj+t", "un raccourci"),
        ("désactivé", "aucune fonction"),
    ] {
        println!("  {form:<28}{meaning}");
    }
}

fn rehearse(model: DeviceModel) -> Result<()> {
    let mut port = hid::open(model)?;
    let backup = Store::open()?.backup_whole(&mut port, model)?;
    println!("Sauvegarde complète : {}", backup.display());
    profile::rehearse(&mut port, model, 4, |step| println!("{step}")).inspect_err(|_| {
        println!("Pour tout remettre : restaurez la sauvegarde ci-dessus.");
    })?;
    println!("{model} : l’écriture fonctionne.");
    Ok(())
}

fn preferences(change: impl FnOnce(&mut store::Preferences)) -> Result<()> {
    let store = Store::open()?;
    let mut preferences = store.preferences()?;
    change(&mut preferences);
    store.save_preferences(&preferences)
}

fn import_macros(path: &Path, wanted: &str) -> Result<()> {
    let store = Store::open()?;
    let mut count = 0;
    for game in swarm::read_macros(path)? {
        if wanted == "tout" || keys::fold(&game.name) == keys::fold(wanted) {
            count += store.save_game(&game)?;
        }
    }
    if count == 0 {
        return invalid(format!("jeu « {wanted} » absent de ce fichier"));
    }
    println!("{count} macros ajoutées à votre bibliothèque.");
    Ok(())
}

fn show_keyboard(keyboard: desktop::Keyboard) {
    println!(
        "Clavier : répétition après {} ms, {} par seconde, curseur {} ms",
        keyboard.delay_ms, keyboard.rate, keyboard.blink_ms
    );
}

fn show_pointer(pointer: desktop::Pointer) {
    let word = |on| if on { "oui" } else { "non" };
    println!(
        "Souris : vitesse {}, accélération {}, molette {} %, défilement inversé {}, gaucher {}, double-clic {} ms",
        pointer.speed,
        word(pointer.acceleration),
        pointer.scroll,
        word(pointer.natural_scroll),
        word(pointer.left_handed),
        pointer.double_click_ms
    );
}

fn desktop_keyboard(options: &[&str]) -> Result<()> {
    let mut wanted = desktop::read_keyboard()?;
    for option in options {
        let (name, value) = split_option(option)?;
        match name.as_str() {
            "delai" => wanted.delay_ms = number(value)?,
            "repetition" => wanted.rate = number(value)?,
            "curseur" => wanted.blink_ms = number(value)?,
            _ => return invalid(format!("réglage « {option} » inconnu")),
        }
    }
    show_keyboard(desktop::write_keyboard(wanted)?);
    Ok(())
}

fn desktop_pointer(options: &[&str]) -> Result<()> {
    let mut wanted = desktop::read_pointer()?;
    for option in options {
        let (name, value) = split_option(option)?;
        match name.as_str() {
            "vitesse" => wanted.speed = number(value)?,
            "acceleration" => wanted.acceleration = yes_no(value)?,
            "molette" => wanted.scroll = number(value)?,
            "inverser" => wanted.natural_scroll = yes_no(value)?,
            "gaucher" => wanted.left_handed = yes_no(value)?,
            "double-clic" => wanted.double_click_ms = number(value)?,
            _ => return invalid(format!("réglage « {option} » inconnu")),
        }
    }
    show_pointer(desktop::write_pointer(wanted)?);
    Ok(())
}

fn auto(program: &str, model: DeviceModel, slot_text: &str) -> Result<()> {
    let store = Store::open()?;
    let mut preferences = store.preferences()?;
    let device = store::model_slug(model);
    preferences
        .automatismes
        .retain(|rule| rule.programme != program || rule.appareil != device);
    if slot_text != "non" {
        preferences.automatismes.push(store::AutoProfile {
            programme: program.into(),
            appareil: device.into(),
            profil: slot(slot_text)? + 1,
        });
    }
    store.save_preferences(&preferences)
}

/// `ctrl+c 200 ctrl+v` : touches frappées, séparées par des attentes en ms.
fn type_steps(content: &mut Macro, steps: &str) -> Result<()> {
    use peripheriques_linux::macros::Event;
    let mut wait = 0;
    for step in steps.split_whitespace() {
        if step.len() > 1
            && let Ok(delay) = step.parse::<u32>()
        {
            wait += delay;
            continue;
        }
        let codes = step
            .split('+')
            .filter(|part| !part.is_empty())
            .map(keys::parse)
            .collect::<Result<Vec<_>>>()?;
        for (index, usage) in codes.iter().enumerate() {
            let delay_ms = if index == 0 {
                std::mem::take(&mut wait)
            } else {
                10
            };
            content.events.push(Event {
                delay_ms,
                usage: *usage,
                pressed: true,
            });
        }
        for usage in codes.iter().rev() {
            content.events.push(Event {
                delay_ms: 20,
                usage: *usage,
                pressed: false,
            });
        }
    }
    content.validate()
}

/// Lit, modifie, sauvegarde, écrit et relit un profil.
fn edit(
    model: DeviceModel,
    slot: u8,
    change: impl FnOnce(&mut Profile) -> Result<()>,
) -> Result<()> {
    let store = Store::open()?;
    let mut port = hid::open(model)?;
    let before = Profile::read(&mut port, model, slot)?;
    let mut wanted = before.clone();
    change(&mut wanted)?;
    if wanted.has_same_settings(&before) {
        println!("Profil {} inchangé.", slot + 1);
        return Ok(());
    }
    profile::apply(&mut port, slot, Some(&before), &wanted, |p| {
        store.backup_slot(slot, p)
    })?;
    println!("Profil {} écrit et relu.", slot + 1);
    Ok(())
}

fn set_action(profile: &mut Profile, place: &str, text: &str) -> Result<()> {
    match profile {
        Profile::Vulcan(p) => p.set_action(vulcan::Spot::parse(place)?, Action::parse(text, true)?),
        Profile::Kone(p) => p.set_action(kone::Button::parse(place)?, Action::parse(text, false)?),
    }
}

fn device_command(model: DeviceModel, args: &[&str]) -> Result<()> {
    match args {
        ["profil"] => {
            println!("{}", link::read_active(&mut hid::open(model)?)? + 1);
            Ok(())
        }
        ["profil", target] => {
            let target = slot(target)?;
            link::write_active(&mut hid::open(model)?, target)
        }
        ["lire", target] => {
            let profile = Profile::read(&mut hid::open(model)?, model, slot(target)?)?;
            print!("{}", describe(&profile));
            Ok(())
        }
        ["exporter", target, path] => {
            let target = slot(target)?;
            let profile = Profile::read(&mut hid::open(model)?, model, target)?;
            store::save_profile_to(Path::new(path), &format!("Profil {}", target + 1), &profile)
        }
        ["importer", target, path] => {
            let (_, imported) = store::load_profile(Path::new(path))?;
            edit(model, slot(target)?, |profile| profile.copy_from(&imported))
        }
        ["copier", from, to] => {
            let source = Profile::read(&mut hid::open(model)?, model, slot(from)?)?;
            edit(model, slot(to)?, |profile| profile.copy_from(&source))
        }
        ["annuler", target] => {
            let target = slot(target)?;
            let previous = Store::open()?.last_backup(model, target).ok_or_else(|| {
                Error::Invalid(format!("aucune sauvegarde du profil {}", target + 1))
            })?;
            edit(model, target, |profile| profile.copy_from(&previous))
        }
        ["sauver", path] => {
            store::backup_device(&mut hid::open(model)?, model, Path::new(path))?;
            println!("Cinq profils enregistrés dans {path}");
            Ok(())
        }
        ["restaurer", path] => {
            let store = Store::open()?;
            store::restore_device(&mut hid::open(model)?, model, Path::new(path), &store)?;
            println!("Sauvegarde remise et relue.");
            Ok(())
        }
        ["touche", target, place, action @ ..] if !action.is_empty() => {
            edit(model, slot(target)?, |p| {
                set_action(p, place, &action.join(" "))
            })
        }
        ["macro", target, place, path] => {
            let content = store::load_macro(&PathBuf::from(path))?;
            edit(model, slot(target)?, |profile| match profile {
                Profile::Vulcan(p) => p.set_macro(vulcan::Spot::parse(place)?, content),
                Profile::Kone(p) => p.set_macro(kone::Button::parse(place)?, content),
            })
        }
        ["cible", target, place, destination @ ..] => {
            let place = match model {
                DeviceModel::VulcanPro => vulcan::Spot::parse(place)?.slug(),
                DeviceModel::KoneIi => kone::Button::parse(place)?.slug(),
            };
            let store = Store::open()?;
            let mut preferences = store.preferences()?;
            preferences.set_launch(model, slot(target)?, &place, &destination.join(" "));
            store.save_preferences(&preferences)
        }
        ["touches-origine", target] => edit(model, slot(target)?, |profile| {
            match profile {
                Profile::Vulcan(p) => p.reset_keys(),
                Profile::Kone(p) => p.reset_buttons(),
            }
            Ok(())
        }),
        ["eclairage", target, options @ ..] if model == DeviceModel::VulcanPro => {
            edit(model, slot(target)?, |profile| {
                let profile = profile.as_vulcan_mut().ok_or(Error::NotFound(model))?;
                options
                    .iter()
                    .try_for_each(|option| light_option(&mut profile.lighting, option))
            })
        }
        ["jeu", target, key, usage] if model == DeviceModel::VulcanPro => {
            let key = vulcan::keys::by_name(key)
                .ok_or_else(|| Error::Invalid(format!("touche « {key} » inconnue")))?;
            let usage = if *usage == "muette" {
                0
            } else {
                keys::parse(usage)?
            };
            edit(model, slot(target)?, |profile| {
                let profile = profile.as_vulcan_mut().ok_or(Error::NotFound(model))?;
                profile.set_game_usage(key, usage)
            })
        }
        ["animer", target] if model == DeviceModel::VulcanPro => animate(slot(target)?),
        ["reglages", target, options @ ..] if model == DeviceModel::KoneIi => {
            edit(model, slot(target)?, |profile| {
                let profile = profile.as_kone_mut().ok_or(Error::NotFound(model))?;
                options
                    .iter()
                    .try_for_each(|option| mouse_option(&mut profile.settings, option))
            })
        }
        ["capteur", options @ ..] if model == DeviceModel::KoneIi => sensor(options),
        ["calibrer"] if model == DeviceModel::KoneIi => {
            println!(
                "Déplacez la souris en grands cercles sur votre tapis, sans la soulever, jusqu’au message de fin (une minute au plus)."
            );
            let sensor = kone::calibrate(&mut hid::open(model)?)?;
            println!(
                "Calibrage enregistré. Décollage : {}.",
                sensor.lift_off.label()
            );
            Ok(())
        }
        ["usine", "--confirmer"] if model == DeviceModel::KoneIi => {
            let store = Store::open()?;
            let mut port = hid::open(model)?;
            let backup = store.backup_whole(&mut port, model)?;
            kone::factory_reset(&mut port)?;
            println!("Réglages d’usine remis. Sauvegarde : {}", backup.display());
            Ok(())
        }
        ["usine", ..] => invalid("ajoutez --confirmer : les cinq profils seront effacés"),
        _ => invalid(format!("commande inconnue\n\n{HELP}")),
    }
}

fn download(model: DeviceModel) -> Result<()> {
    let package = firmware::official::latest(model)?;
    let folder = Store::open()?.firmware();
    let (image, path) = firmware::official::download(model, &package, &folder)?;
    println!(
        "Paquet officiel {} : microprogramme {} vérifié, dans {}",
        package.version,
        image.version,
        path.display()
    );
    if let Some(newer) = package.newer {
        println!(
            "Turtle Beach a publié depuis le module {newer} : il contient peut-être un microprogramme que cette application ne connaît pas"
        );
    }
    status()
}

fn install(path: &Path) -> Result<()> {
    let image = firmware::identify(path)?;
    if image.model != DeviceModel::KoneIi {
        return invalid(format!(
            "l’installation n’existe que pour la Kone II ; cette image est celle du {}",
            image.model
        ));
    }
    // Une souris restée dans son chargeur n'a plus de réglages à lire.
    match hid::open(image.model) {
        Ok(mut port) => {
            let backup = Store::open()?.backup_whole(&mut port, image.model)?;
            println!("Sauvegarde : {}", backup.display());
        }
        Err(Error::NotFound(_)) => {}
        Err(error) => return Err(error),
    }
    println!(
        "Installation de la version {}. Ne débranchez pas la souris.",
        image.version
    );
    let mut last = "";
    firmware::install(&mut hid::FirmwareBus, &image, |step, percent| {
        if step != last || percent % 10 == 0 {
            println!("{percent:3} %  {step}");
            last = step;
        }
    })
}

fn split_option(option: &str) -> Result<(String, &str)> {
    option
        .rsplit_once('=')
        .map(|(name, value)| (keys::fold(name), value))
        .ok_or_else(|| Error::Invalid(format!("« {option} » : attendu nom=valeur")))
}

fn light_option(lighting: &mut vulcan::Lighting, option: &str) -> Result<()> {
    let (name, value) = split_option(option)?;
    match name.as_str() {
        "effet" => lighting.set_effect(vulcan::Effect::parse(value)?),
        "vitesse" => lighting.set_speed(number(value)?)?,
        "luminosite" => lighting.set_percent(number(value)?)?,
        "degrade" => lighting.set_theme(number::<usize>(value)?.wrapping_sub(1))?,
        "couleur" => lighting.fill(Rgb::parse(value)?),
        _ => match name.strip_prefix("touche:").and_then(vulcan::keys::by_name) {
            Some(key) => lighting.set_color(key.led, Rgb::parse(value)?),
            None => return invalid(format!("réglage « {name} » inconnu")),
        },
    }
    Ok(())
}

fn mouse_option(settings: &mut kone::Settings, option: &str) -> Result<()> {
    let (name, value) = split_option(option)?;
    let indexed = |prefix: &str| {
        name.strip_prefix(prefix)
            .and_then(|rest| rest.parse::<usize>().ok())
            .and_then(|number| number.checked_sub(1))
    };
    match name.as_str() {
        "palier" => settings.set_stage(number::<usize>(value)?.wrapping_sub(1)),
        "frequence" => settings.set_polling_hz(number(value)?),
        "lissage" => {
            settings.set_angle_snapping(yes_no(value)?);
            Ok(())
        }
        "effet" => {
            settings.set_effect(kone::Effect::parse(value)?);
            Ok(())
        }
        "vitesse" => settings.set_speed(number(value)?),
        "luminosite" => settings.set_percent(number(value)?),
        "veille" => settings.set_sleep_minutes(number(value)?),
        "couleur" => {
            let color = Rgb::parse(value)?;
            (0..kone::ZONES).try_for_each(|zone| settings.set_zone_color(zone, color))
        }
        _ => {
            if let Some(stage) = indexed("couleur-palier") {
                settings.set_stage_color(stage, Rgb::parse(value)?)
            } else if let Some(stage) = indexed("dpi") {
                settings.set_dpi(stage, number(value)?)
            } else if let Some(stage) = indexed("palier") {
                settings.set_stage_enabled(stage, yes_no(value)?)
            } else if let Some(zone) = indexed("zone") {
                settings.set_zone_color(zone, Rgb::parse(value)?)
            } else {
                invalid(format!("réglage « {name} » inconnu"))
            }
        }
    }
}

fn sensor(options: &[&str]) -> Result<()> {
    let mut port = hid::open(DeviceModel::KoneIi)?;
    let mut sensor = kone::read_sensor(&mut port)?;
    for option in options {
        let (name, value) = split_option(option)?;
        match (name.as_str(), value) {
            ("decollage", "1") => sensor.lift_off = kone::LiftOff::Low,
            ("decollage", "2") => sensor.lift_off = kone::LiftOff::High,
            ("decollage", "calibree") => sensor.lift_off = kone::LiftOff::Calibrated,
            ("rebond", value) => sensor.debounce_ms = number(value)?,
            _ => return invalid(format!("réglage « {option} » inconnu")),
        }
    }
    if !options.is_empty() {
        sensor = kone::write_sensor(&mut port, sensor)?;
    }
    println!(
        "Décollage {}, anti-rebond {} ms",
        sensor.lift_off.label(),
        sensor.debounce_ms
    );
    Ok(())
}

fn animate(slot: u8) -> Result<()> {
    let lighting = vulcan::read_lighting(&mut hid::open(DeviceModel::VulcanPro)?, slot)?;
    if lighting
        .effect()
        .is_some_and(vulcan::Effect::follows_typing)
        && !Store::open()?.preferences()?.frappes
    {
        return invalid(
            "cet effet a besoin du suivi des frappes : « clavier frappes oui » l’active",
        );
    }
    catch_interrupt();
    let scene = Some(live::Scene::new(
        &Store::open()?.preferences()?,
        slot,
        lighting,
    ));
    live::run(
        &INTERRUPTED,
        &AtomicBool::new(false),
        || scene.clone(),
        || println!("Animation en cours. Ctrl+C pour rendre la main au clavier."),
    )
}

static INTERRUPTED: AtomicBool = AtomicBool::new(false);

extern "C" fn on_interrupt(_: libc::c_int) {
    INTERRUPTED.store(true, Ordering::Relaxed);
}

/// Laisse le temps de rendre la main au clavier avant de quitter.
fn catch_interrupt() {
    let handler = on_interrupt as extern "C" fn(libc::c_int);
    // SAFETY : le gestionnaire se limite à une écriture atomique.
    unsafe {
        libc::signal(libc::SIGINT, handler as libc::sighandler_t);
        libc::signal(libc::SIGTERM, handler as libc::sighandler_t);
    }
}

/// La fenêtre fait le même travail : quand elle s'ouvre, la veille s'arrête.
fn watch_relief(store: Store, control: Arc<live::Control>) {
    let since = store::now_millis();
    std::thread::spawn(move || {
        while !store.watch_relieved(since) {
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
        println!("La fenêtre ou une autre veille prend le relais.");
        control.pass_on();
        INTERRUPTED.store(true, Ordering::Relaxed);
        control.wake();
    });
}

pub fn describe(profile: &Profile) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    match profile {
        Profile::Vulcan(p) => {
            let light = &p.lighting;
            let _ = writeln!(
                out,
                "Éclairage\t{}, vitesse {}, luminosité {} %, dégradé {} ({})",
                light
                    .effect()
                    .map_or("effet inconnu", vulcan::Effect::label),
                light.speed(),
                light.percent(),
                light.theme() + 1,
                vulcan::THEMES[light.theme()].0
            );
            for spot in vulcan::Spot::all() {
                let action = p.action(spot);
                let detail = p.macros.get(&spot).map_or_else(
                    || action.label(),
                    |m| format!("Macro « {} », {}", m.name, m.playback.label()),
                );
                let _ = writeln!(out, "{}\t{}\t{detail}", spot.slug(), spot.label());
            }
            for key in vulcan::keys::KEYS
                .iter()
                .filter(|key| p.game_usage(key) != key.usage)
            {
                let usage = p.game_usage(key);
                let label = if usage == 0 {
                    "muette".into()
                } else {
                    keys::label(usage)
                };
                let _ = writeln!(out, "jeu:{}\t{label}", key.label);
            }
        }
        Profile::Kone(p) => {
            let s = &p.settings;
            for stage in 0..kone::STAGES {
                let _ = writeln!(
                    out,
                    "Palier {}\t{} DPI\t{}{}\t{}",
                    stage + 1,
                    s.dpi(stage),
                    if s.stage_enabled(stage) {
                        "actif"
                    } else {
                        "désactivé"
                    },
                    if s.stage() == stage { ", choisi" } else { "" },
                    s.stage_color(stage)
                );
            }
            let _ = writeln!(
                out,
                "Fréquence\t{}\nLissage de trajectoire\t{}\nMise en veille\t{} min",
                s.polling_hz()
                    .map_or("inconnue".into(), |hz| format!("{hz} Hz")),
                if s.angle_snapping() { "oui" } else { "non" },
                s.sleep_minutes()
            );
            let _ = writeln!(
                out,
                "Éclairage\t{}, vitesse {}, luminosité {} %, zones {} {} {}",
                s.effect().map_or("effet inconnu", kone::Effect::label),
                s.speed(),
                s.percent(),
                s.zone_color(0),
                s.zone_color(1),
                s.zone_color(2)
            );
            for button in kone::Button::all() {
                let action = p.action(button);
                let detail = p.macros.get(&button).map_or_else(
                    || action.label(),
                    |m| format!("Macro « {} », {}", m.name, m.playback.label()),
                );
                let _ = writeln!(out, "{}\t{}\t{detail}", button.slug(), button.label());
            }
        }
    }
    out
}
