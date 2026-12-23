//! Bibliothèque, fichiers, macros et microprogrammes.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use gpui::{Div, Modifiers, ParentElement, PathPromptOptions, Window};
use peripheriques_linux::action::Playback;
use peripheriques_linux::link::{Error, Result};
use peripheriques_linux::macros::{Event, Macro};
use peripheriques_linux::profile::Profile;
use peripheriques_linux::sound::{Player, Sound};
use peripheriques_linux::store::{self, AutoProfile, Stored};
use peripheriques_linux::{DeviceModel, firmware, hid, kone, live, swarm, system};

use super::advanced::Drawer;
use super::lang::{message, sentence, tr};
use super::ui::{Cx, FieldId, callout, row, strong};
use super::{Bureau, position};

pub struct Recording {
    last: Instant,
    held: Vec<u8>,
    modifiers: Modifiers,
}

impl Bureau {
    /// L'accès est donné, mais le suivi des frappes a été coupé à la main.
    pub fn follow_block(&self, title: &'static str, cx: &Cx) -> Div {
        let why = tr(
            "Le suivi des frappes est coupé. Rien n’est enregistré quand il marche.",
            "Typing follow-up is off. Nothing is recorded while it is on.",
        );
        let follow = tr("Suivre mes frappes", "Follow my typing");
        let enable = strong(true, "suivre-frappes", follow, cx, |view, _, _| {
            view.follow_typing();
        });
        callout(title, why).child(row().child(enable))
    }

    pub fn follow_typing(&mut self) {
        self.edit(tr("suivi des frappes", "typing follow-up"), None, |view| {
            view.preferences.frappes = true;
            Ok(())
        });
    }

    pub fn stop_following(&mut self) {
        self.edit(tr("suivi des frappes", "typing follow-up"), None, |view| {
            view.preferences.frappes = false;
            Ok(())
        });
    }

    // --- Bibliothèque ---------------------------------------------------------

    pub fn reload_library(&mut self) {
        if let Some(store) = &self.store {
            self.library_profiles = store.profiles(self.model);
            self.library_macros = store.macros();
        }
    }

    pub fn save_to_library(&mut self) {
        let name = self.fields[&FieldId::ProfileName].text.trim().to_string();
        let (Some(store), Some(draft)) = (&self.store, self.draft()) else {
            return;
        };
        match store.save_profile(&name, draft) {
            Ok(_) => {
                self.say(format!("{} {name}", tr("Profil gardé :", "Profile kept:")));
                self.set_field(FieldId::ProfileName, String::new());
            }
            Err(error) => self.warn(error),
        }
        self.reload_library();
    }

    /// Remplace les réglages du profil affiché ; « Annuler » les remet.
    fn load_into_draft(&mut self, name: String, source: &Profile) {
        self.edit(name, None, |view| {
            view.draft_mut()
                .map_or(Ok(()), |draft| draft.copy_from(source))
        });
    }

    pub fn load_from_library(&mut self, index: usize) {
        if let Some(item) = self.library_profiles.get(index) {
            let (name, content) = (item.name.clone(), item.content.clone());
            self.load_into_draft(format!("{} {name}", tr("profil", "profile")), &content);
        }
    }

    fn delete_file(&mut self, path: &Path) {
        if let Some(Err(error)) = self.store.as_ref().map(|store| store.delete(path)) {
            self.warn(error);
        }
        self.reload_library();
    }

    pub fn delete_profile(&mut self, index: usize) {
        if let Some(item) = self.library_profiles.get(index) {
            let path = item.path.clone();
            self.delete_file(&path);
        }
    }

    pub fn copy_to(&mut self, target: u8) {
        let Some(draft) = self.draft().cloned() else {
            return;
        };
        let name = format!(
            "{} {}",
            tr("copie vers le profil", "copy to profile"),
            target + 1
        );
        self.edit_slot(target, name, None, |view| {
            view.device_mut().slots[usize::from(target)]
                .draft
                .as_mut()
                .map_or(Ok(()), |other| other.copy_from(&draft))
        });
    }

    /// Remet une copie prise avant une série de changements.
    pub fn load_version(&mut self, date: String, path: &Path) {
        match store::load_profile(path) {
            Ok((_, profile)) => {
                let name = format!("{} {date}", tr("version du", "version of"));
                self.load_into_draft(name, &profile);
            }
            Err(error) => self.warn(error),
        }
    }

    // --- Fichiers ----------------------------------------------------------------

    fn open_file(
        &mut self,
        prompt: &'static str,
        cx: &mut Cx,
        done: impl FnOnce(&mut Self, PathBuf, &mut Cx) + 'static,
    ) {
        self.open_path(false, prompt, cx, done);
    }

    fn open_path(
        &mut self,
        folder: bool,
        prompt: &'static str,
        cx: &mut Cx,
        done: impl FnOnce(&mut Self, PathBuf, &mut Cx) + 'static,
    ) {
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: !folder,
            directories: folder,
            multiple: false,
            prompt: Some(prompt.into()),
        });
        cx.spawn(async move |this, cx| {
            let answer = answer.await;
            let _ = this.update(cx, |view, cx| {
                match answer {
                    Ok(Ok(Some(paths))) => {
                        if let Some(path) = paths.into_iter().next() {
                            done(view, path, cx);
                        }
                    }
                    Ok(Err(error)) => view.warn(error),
                    _ => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn new_file(
        &mut self,
        name: String,
        cx: &mut Cx,
        done: impl FnOnce(&mut Self, PathBuf, &mut Cx) + 'static,
    ) {
        let home = system::home().unwrap_or_default();
        let answer = cx.prompt_for_new_path(&home, Some(&name));
        cx.spawn(async move |this, cx| {
            let answer = answer.await;
            let _ = this.update(cx, |view, cx| {
                match answer {
                    Ok(Ok(Some(path))) => done(view, path, cx),
                    Ok(Err(error)) => view.warn(error),
                    _ => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn import_profile(&mut self, cx: &mut Cx) {
        self.open_file(
            tr("Importer", "Import"),
            cx,
            |view, path, _| match store::load_profile(&path) {
                Ok((name, profile)) => {
                    view.load_into_draft(format!("{} {name}", tr("profil", "profile")), &profile);
                }
                Err(error) => view.warn(error),
            },
        );
    }

    pub fn export_profile(&mut self, cx: &mut Cx) {
        let slot = self.slot() + 1;
        let Some(draft) = self.draft().cloned() else {
            return;
        };
        let name = format!("{}-profil-{slot}.json", store::model_slug(self.model));
        self.new_file(name, cx, move |view, path, _| {
            let result = store::save_profile_to(&path, &format!("Profil {slot}"), &draft);
            view.report(result, tr("Profil exporté", "Profile exported"));
        });
    }

    pub fn backup(&mut self, cx: &mut Cx) {
        let model = self.model;
        let name = format!("{}-sauvegarde.json", store::model_slug(model));
        self.new_file(name, cx, move |view, path, cx| {
            view.run(
                tr("Lecture des cinq profils…", "Reading the five profiles…"),
                cx,
                move || store::backup_device(&mut hid::open(model)?, model, &path),
                |view, (), _| {
                    view.say(tr(
                        "Les cinq profils sont sauvegardés",
                        "The five profiles are backed up",
                    ));
                },
            );
        });
    }

    pub fn restore(&mut self, cx: &mut Cx) {
        let model = self.model;
        self.open_file(tr("Restaurer", "Restore"), cx, move |view, path, cx| {
            let Some(store) = view.store.clone() else {
                return;
            };
            view.run(
                tr("Restauration…", "Restoring…"),
                cx,
                move || store::restore_device(&mut hid::open(model)?, model, &path, &store),
                move |view, (), cx| {
                    view.read_again(model, cx);
                    view.say(tr("Sauvegarde remise", "Backup restored"));
                },
            );
        });
    }

    pub fn browse_target(&mut self, folder: bool, cx: &mut Cx) {
        self.open_path(folder, tr("Choisir", "Choose"), cx, |view, path, _| {
            let text = path.to_string_lossy().into_owned();
            view.set_target(&text);
            view.set_field(FieldId::Target, text);
        });
    }

    // --- Profils selon le programme -------------------------------------------------

    pub fn browse_program(&mut self, cx: &mut Cx) {
        self.open_file(tr("Choisir", "Choose"), cx, |view, path, _| {
            if let Some(name) = path.file_name() {
                view.set_field(FieldId::Program, name.to_string_lossy().into_owned());
            }
        });
    }

    pub fn add_rule(&mut self) {
        let rule = AutoProfile {
            programme: self.fields[&FieldId::Program].text.trim().to_string(),
            appareil: store::model_slug(self.model).into(),
            profil: self.slot() + 1,
        };
        self.set_field(FieldId::Program, String::new());
        let name = format!("{} {}", tr("profil de", "profile for"), rule.programme);
        self.edit(name, None, |view| {
            let rules = &mut view.preferences.automatismes;
            rules.retain(|old| old.programme != rule.programme || old.appareil != rule.appareil);
            rules.push(rule);
            Ok(())
        });
    }

    pub fn remove_rule(&mut self, index: usize) {
        let Some(rule) = self.preferences.automatismes.get(index) else {
            return;
        };
        let name = format!("{} {}", tr("profil de", "profile for"), rule.programme);
        self.edit(name, None, |view| {
            view.preferences.automatismes.remove(index);
            Ok(())
        });
    }

    // --- Capteur -----------------------------------------------------------------------

    pub fn calibrate(&mut self, cx: &mut Cx) {
        let model = DeviceModel::KoneIi;
        self.run(
            tr("Calibrage…", "Calibrating…"),
            cx,
            move || kone::calibrate(&mut hid::open(model)?),
            move |view, sensor, _| {
                view.devices[position(model)].sensor = Some((sensor, sensor));
                view.tell(tr(
                    "Calibrage enregistré. Vous pouvez revenir à 1 ou 2 mm.",
                    "Calibration saved. You can go back to 1 or 2 mm.",
                ));
            },
        );
    }

    pub fn factory_reset(&mut self, cx: &mut Cx) {
        self.drawer = None;
        let model = DeviceModel::KoneIi;
        let Some(store) = self.store.clone() else {
            return;
        };
        self.run(
            tr("Remise à zéro…", "Resetting…"),
            cx,
            move || {
                let mut port = hid::open(model)?;
                let backup = store.backup_whole(&mut port, model)?;
                kone::factory_reset(&mut port)?;
                Ok(backup)
            },
            move |view, backup, cx| {
                view.read_again(model, cx);
                view.tell(format!(
                    "{} {}",
                    tr(
                        "Réglages d’usine remis. Pour revenir en arrière, restaurez",
                        "Factory settings are back. To go back, restore"
                    ),
                    backup.display()
                ));
            },
        );
    }

    // --- Microprogrammes -----------------------------------------------------------------

    pub fn choose_image(&mut self, cx: &mut Cx) {
        self.open_file(
            tr("Choisir", "Choose"),
            cx,
            |view, path, _| match firmware::identify(&path) {
                Ok(image) if image.model == DeviceModel::KoneIi => {
                    view.band = None;
                    view.image = Some(image);
                }
                Ok(image) => view.warn(format!(
                    "{} {}",
                    tr("cette image est celle du", "this image belongs to the"),
                    image.model
                )),
                Err(error) => view.warn(error),
            },
        );
    }

    /// Interroge le serveur officiel et récupère son image. Seul le modèle est
    /// envoyé.
    pub fn check_firmware(&mut self, cx: &mut Cx) {
        let Some(store) = self.store.clone() else {
            return;
        };
        let model = self.model;
        let installed = self
            .status(model)
            .and_then(|status| status.firmware_version());
        self.run(
            tr("Question à Turtle Beach…", "Asking Turtle Beach…"),
            cx,
            move || {
                let package = firmware::official::latest(model)?;
                let found = firmware::official::download(model, &package, &store.firmware())?;
                Ok((package.newer, found))
            },
            move |view, (newer, (image, _)), _| {
                let latest = image.version;
                let mut text = match installed {
                    Some(version) if version >= latest => format!(
                        "{} {version}{}",
                        tr("Version", "Version"),
                        tr(
                            ", la dernière chez Turtle Beach.",
                            ", the latest from Turtle Beach."
                        )
                    ),
                    _ => format!(
                        "{} {latest} {}",
                        tr("La version", "Version"),
                        tr("est disponible.", "is available.")
                    ),
                };
                if let Some(module) = newer {
                    text.push_str(&format!(
                        " {} ({module}).",
                        tr(
                            "Un module plus récent est sorti, encore inconnu de l’application",
                            "A newer module is out, still unknown to this application"
                        )
                    ));
                }
                let older = installed.is_none_or(|version| version < latest);
                if model == DeviceModel::VulcanPro && older {
                    text.push_str(tr(
                        " L’application ne sait pas encore l’installer sur le clavier.",
                        " This application cannot install it on the keyboard yet.",
                    ));
                }
                view.firmware_note[position(model)] = Some(text);
                if model == DeviceModel::KoneIi && older {
                    view.image = Some(image);
                    view.drawer = Some(Drawer::Firmware);
                    view.scroll.scroll_to_bottom();
                }
            },
        );
    }

    pub fn install_image(&mut self, cx: &mut Cx) {
        let (Some(image), Some(store)) = (self.image.take(), self.store.clone()) else {
            return;
        };
        let model = image.model;
        let version = image.version;
        let progress = Arc::new(Mutex::new(("Sauvegarde des profils", 0)));
        let shown = Arc::clone(&progress);
        self.run(
            tr("Mise à jour de la souris…", "Updating the mouse…"),
            cx,
            move || {
                // Une souris restée dans son chargeur n'a plus de réglages à lire.
                match hid::open(model) {
                    Ok(mut port) => drop(store.backup_whole(&mut port, model)?),
                    Err(Error::NotFound(_)) => {}
                    Err(error) => return Err(error),
                }
                firmware::install(&mut hid::FirmwareBus, &image, |step, percent| {
                    *live::lock(&progress) = (step, percent);
                })
            },
            move |view, (), cx| {
                view.read_again(model, cx);
                view.firmware_note[position(model)] = None;
                view.tell(format!(
                    "{} {version} {}",
                    tr("Version", "Version"),
                    tr("installée dans la souris.", "installed in the mouse.")
                ));
            },
        );
        self.flash = Some(shown);
    }

    /// État du microprogramme, en une phrase.
    pub fn firmware_state(&self) -> String {
        if let Some(note) = &self.firmware_note[position(self.model)] {
            return note.clone();
        }
        let installed = self
            .status(self.model)
            .and_then(|status| status.firmware_version());
        let latest = firmware::latest_known(self.model);
        match installed {
            None => tr("Appareil débranché.", "Device unplugged.").into(),
            Some(version) if version < latest => format!(
                "Version {version}. {} {latest} {}",
                tr("La version", "Version"),
                tr("existe.", "exists.")
            ),
            Some(version) => format!("Version {version}, {}", tr("à jour.", "up to date.")),
        }
    }

    // --- Macros -------------------------------------------------------------------------------

    pub fn new_macro(&mut self) {
        self.edit_macro(Macro::new(tr("Nouvelle macro", "New macro")));
    }

    pub fn edit_macro(&mut self, content: Macro) {
        self.macro_draft = content;
        self.macro_step = None;
        self.recording = None;
        self.fill_macro_fields();
    }

    pub fn macro_count(&self) -> u16 {
        match self.macro_draft.playback {
            Playback::Times(count) => count,
            _ => 1,
        }
    }

    pub fn saved_macro(&self) -> Option<&Stored<Macro>> {
        self.library_macros.iter().find(|item| {
            item.name == self.macro_draft.name && item.content.group == self.macro_draft.group
        })
    }

    pub fn save_macro(&mut self) {
        let Some(store) = &self.store else { return };
        let result = store.save_macro(&self.macro_draft).map(|_| ());
        self.report(result, tr("Macro gardée", "Macro kept"));
        self.reload_library();
    }

    pub fn delete_macro(&mut self) {
        if let Some(path) = self.saved_macro().map(|item| item.path.clone()) {
            self.delete_file(&path);
            self.new_macro();
        }
    }

    pub fn import_macro(&mut self, cx: &mut Cx) {
        self.open_file(tr("Importer", "Import"), cx, |view, path, _| {
            view.drawer = Some(Drawer::Macros);
            if path.extension().is_none_or(|kind| kind != "json") {
                match swarm::read_macros(&path) {
                    Ok(games) => view.games = games,
                    Err(error) => view.warn(error),
                }
                return;
            }
            match store::load_macro(&path) {
                Ok(content) => {
                    view.edit_macro(content);
                    view.save_macro();
                }
                Err(error) => view.warn(error),
            }
        });
    }

    pub fn import_game(&mut self, index: usize) {
        let (Some(store), Some(game)) = (&self.store, self.games.get(index)) else {
            return;
        };
        let text = format!("{} {}", tr("Macros ajoutées :", "Macros added:"), game.name);
        let result = store.save_game(game).map(|_| ());
        self.report(result, text);
        self.reload_library();
    }

    pub fn export_macro(&mut self, cx: &mut Cx) {
        let content = self.macro_draft.clone();
        self.new_file("macro.json".into(), cx, move |view, path, _| {
            let result = store::save_macro_to(&path, &content);
            view.report(result, tr("Macro exportée", "Macro exported"));
        });
    }

    /// Retire l'appui et le relâchement qui vont ensemble.
    pub fn remove_macro_key(&mut self, index: usize) {
        let events = &mut self.macro_draft.events;
        let Some(event) = events.get(index).copied() else {
            return;
        };
        let twin = if event.pressed {
            (index + 1..events.len()).find(|at| events[*at].usage == event.usage)
        } else {
            (0..index).rev().find(|at| events[*at].usage == event.usage)
        };
        let mut places: Vec<usize> = std::iter::once(index).chain(twin).collect();
        places.sort_unstable();
        for at in places.into_iter().rev() {
            events.remove(at);
        }
        self.macro_step = None;
    }

    pub fn toggle_recording(&mut self, window: &mut Window, cx: &mut Cx) {
        if let Some(recording) = self.recording.take() {
            // Une touche encore tenue à l'arrêt est relâchée dans la macro.
            for usage in recording.held {
                self.macro_draft.events.push(Event {
                    delay_ms: 20,
                    usage,
                    pressed: false,
                });
            }
            return;
        }
        self.macro_draft.events.clear();
        self.macro_step = None;
        self.recording = Some(Recording {
            last: Instant::now(),
            held: Vec::new(),
            modifiers: Modifiers::default(),
        });
        window.focus(&self.root, cx);
    }

    pub fn record(&mut self, usage: u8, pressed: bool) {
        let first = self.macro_draft.events.is_empty();
        let Some(recording) = &mut self.recording else {
            return;
        };
        let known = recording.held.contains(&usage);
        if known == pressed {
            return;
        }
        let delay_ms = if first {
            0
        } else {
            recording.last.elapsed().as_millis() as u32
        };
        recording.last = Instant::now();
        if pressed {
            recording.held.push(usage);
        } else {
            recording.held.retain(|held| *held != usage);
        }
        self.macro_draft.events.push(Event {
            delay_ms,
            usage,
            pressed,
        });
    }

    pub fn record_modifiers(&mut self, now: Modifiers) {
        let Some(before) = self.recording.as_ref().map(|recording| recording.modifiers) else {
            return;
        };
        for (was, is, usage) in [
            (before.control, now.control, 0xe0),
            (before.shift, now.shift, 0xe1),
            (before.alt, now.alt, 0xe2),
            (before.platform, now.platform, 0xe3),
        ] {
            if was != is {
                self.record(usage, is);
            }
        }
        if let Some(recording) = &mut self.recording {
            recording.modifiers = now;
        }
    }

    pub fn fill_macro_fields(&mut self) {
        let draft = &self.macro_draft;
        let delay = self
            .macro_step
            .and_then(|index| draft.events.get(index))
            .map_or(0, |event| event.delay_ms);
        let texts = [
            (FieldId::MacroName, draft.name.clone()),
            (FieldId::MacroGroup, draft.group.clone()),
            (FieldId::MacroCount, self.macro_count().to_string()),
            (FieldId::MacroDelay, delay.to_string()),
        ];
        for (id, text) in texts {
            self.set_field(id, text);
        }
    }

    /// Ce qui empêche de garder la macro, le cas échéant.
    pub fn macro_problem(&self) -> Option<String> {
        let error = self.macro_draft.validate().err()?;
        Some(sentence(&message(&error.to_string())))
    }

    // --- Sons -----------------------------------------------------------------------------------

    pub fn set_typing_sound(&mut self, sound: Option<(Sound, u8)>, gesture: Option<&'static str>) {
        let slot = self.slot();
        self.edit(tr("son à chaque touche", "typing sound"), gesture, |view| {
            view.preferences.set_typing_sound(slot, sound);
            // Choisir un son, c'est accepter le suivi dont il vit ; pas en réglant
            // seulement son volume.
            view.preferences.frappes |= sound.is_some() && gesture.is_none();
            Ok(())
        });
    }

    pub fn try_sound(&mut self) {
        let chosen = self.preferences.typing_sound(self.slot());
        let (Some(store), Some((sound, volume))) = (&self.store, chosen) else {
            return;
        };
        let folder = store.sounds();
        let player = self.player.get_or_insert_with(|| Player::new(folder));
        if let Err(error) = player.play(sound, volume) {
            self.warn(error);
        }
    }

    pub fn reset_keys(&mut self) {
        let name = tr("toutes les touches par défaut", "all keys to default");
        self.edit(name, None, |view| -> Result<()> {
            match view.draft_mut() {
                Some(Profile::Vulcan(profile)) => profile.reset_keys(),
                Some(Profile::Kone(profile)) => profile.reset_buttons(),
                None => {}
            }
            Ok(())
        });
    }
}
