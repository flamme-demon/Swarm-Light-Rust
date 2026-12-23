//! Accès aux appareils : pourquoi il en faut, le donner, le retirer.
//!
//! L'application n'a jamais de droits d'administrateur. Elle prépare un petit
//! script, et c'est le système qui demande le mot de passe avant de le lancer.

use std::process::{Command, Stdio};
use std::sync::OnceLock;

use gpui::{AnyElement, ClipboardItem, Div, IntoElement, ParentElement};

use super::Bureau;
use super::lang::tr;
use super::ui::{Cx, callout, row, strong};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Permission {
    /// Lire et changer les réglages.
    Settings,
    /// Animer la lumière du clavier, réagir aux frappes et jouer des sons.
    Typing,
    /// Ouvrir un programme depuis la souris.
    Buttons,
    /// Installer un microprogramme.
    Update,
    /// Éclairer les modèles simplement reconnus.
    Others,
}

/// Règle udev, telle qu'elle est livrée avec l'application.
macro_rules! rule {
    ($name:literal) => {
        (
            concat!("69-peripheriques-", $name, ".rules"),
            include_str!(concat!(
                "../../packaging/linux/69-peripheriques-",
                $name,
                ".rules"
            )),
        )
    };
}

const FOLDER: &str = "/etc/udev/rules.d";

impl Permission {
    const fn rules(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Settings => &[rule!("kone-ii"), rule!("vulcan-pro")],
            Self::Typing => &[rule!("effets"), rule!("frappes")],
            Self::Buttons => &[rule!("services")],
            Self::Update => &[rule!("mise-a-jour")],
            Self::Others => &[rule!("autres-modeles")],
        }
    }

    /// Commandes qui donnent l'accès, chacune précédée de `sudo` s'il le faut.
    fn grant(self, sudo: &str) -> String {
        let mut script = String::new();
        for (name, text) in self.rules() {
            script.push_str(&format!(
                "{sudo}tee {FOLDER}/{name} >/dev/null <<'FIN'\n{}\nFIN\n",
                text.trim_end()
            ));
        }
        script.push_str(&reload(sudo));
        script
    }

    fn revoke(self, sudo: &str) -> String {
        let files: Vec<String> = self
            .rules()
            .iter()
            .map(|(name, _)| format!("{FOLDER}/{name}"))
            .collect();
        format!("{sudo}rm -f {}\n{}", files.join(" "), reload(sudo))
    }
}

fn reload(sudo: &str) -> String {
    format!(
        "{sudo}udevadm control --reload-rules\n{sudo}udevadm trigger --subsystem-match=hidraw\n"
    )
}

#[derive(Debug, PartialEq, Eq)]
enum Answer {
    Done,
    Cancelled,
    Failed(String),
}

/// Vrai si le système sait demander un mot de passe dans une fenêtre.
fn can_ask() -> bool {
    static FOUND: OnceLock<bool> = OnceLock::new();
    *FOUND.get_or_init(|| {
        std::env::var_os("PATH").is_some_and(|path| {
            std::env::split_paths(&path).any(|folder| folder.join("pkexec").is_file())
        })
    })
}

/// Fait lancer `script` par le système, après accord et mot de passe.
fn ask(script: &str) -> Answer {
    let output = Command::new("pkexec")
        .args(["/bin/sh", "-c", &format!("set -e\numask 022\n{script}")])
        .stdin(Stdio::null())
        .output();
    match output {
        Ok(output) if output.status.success() => Answer::Done,
        // 126 : fenêtre fermée. Les autres codes viennent de pkexec ou du script.
        Ok(output) if output.status.code() == Some(126) => Answer::Cancelled,
        Ok(output) => Answer::Failed(
            String::from_utf8_lossy(&output.stderr)
                .lines()
                .rfind(|line| !line.trim().is_empty())
                .unwrap_or_default()
                .to_string(),
        ),
        Err(error) => Answer::Failed(error.to_string()),
    }
}

impl Bureau {
    /// Vrai si le clavier peut montrer tous ses effets et jouer ses sons.
    pub fn unlocked(&self) -> bool {
        self.access.lights && self.access.typing
    }

    /// Pourquoi le clavier a besoin de cet accès, et ce que ça ouvre.
    pub fn typing_reason() -> &'static str {
        tr(
            "Votre clavier ne fait seul que « Fixe » et « Vague ». Le reste vient de l’ordinateur, comme avec Swarm. Linux bloque cet accès d’office, contre les logiciels espions. L’application ne garde rien de vos frappes, mais les autres programmes de votre session pourront aussi les lire, mots de passe compris.",
            "On its own, your keyboard only does “Static” and “Wave”. The rest comes from the computer, as with Swarm. Linux blocks this access by default, against spyware. The application keeps nothing of what you type, but the other programs in your session will be able to read it too, passwords included.",
        )
    }

    /// Une fois cet accès donné, tous les effets et les sons marchent.
    pub fn unlock_keyboard(&self, title: &'static str, cx: &Cx) -> Div {
        let allow = self.allow_button(Permission::Typing, cx);
        callout(title, Self::typing_reason()).child(row().child(allow))
    }

    /// Demande l'accès au système ; à défaut, copie la commande à lancer soi-même.
    pub fn allow_button(&self, permission: Permission, cx: &Cx) -> AnyElement {
        if can_ask() {
            let label = tr("Autoriser…", "Allow…");
            return strong(!self.asking, "autoriser", label, cx, move |view, _, cx| {
                view.request(permission, true, cx);
            })
            .into_any_element();
        }
        let label = tr("Copier la commande", "Copy the command");
        strong(true, "copier-commande", label, cx, move |view, _, cx| {
            if permission == Permission::Typing && !view.preferences.frappes {
                view.follow_typing();
            }
            cx.write_to_clipboard(ClipboardItem::new_string(permission.grant("sudo ")));
            view.tell(tr(
                "Commande copiée. Collez-la dans un terminal, donnez votre mot de passe, puis revenez ici. L’application s’en aperçoit toute seule.",
                "Command copied. Paste it in a terminal, enter your password, then come back here. The application notices by itself.",
            ));
        })
        .into_any_element()
    }

    /// Donne (`grant`) ou retire un accès, après accord du système.
    pub fn request(&mut self, permission: Permission, grant: bool, cx: &mut Cx) {
        if std::mem::replace(&mut self.asking, true) {
            return;
        }
        self.tell(tr(
            "Le système vous demande votre mot de passe. L’application ne le voit pas.",
            "The system is asking for your password. The application cannot see it.",
        ));
        let script = if grant {
            permission.grant("")
        } else {
            permission.revoke("")
        };
        cx.spawn(async move |this, cx| {
            let answer = cx
                .background_executor()
                .spawn(async move { ask(&script) })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.asking = false;
                view.answered(permission, grant, answer);
                cx.notify();
            });
        })
        .detach();
    }

    fn answered(&mut self, permission: Permission, grant: bool, answer: Answer) {
        match answer {
            Answer::Done if grant => {
                // Demander cet accès, c'est vouloir s'en servir.
                if permission == Permission::Typing && !self.preferences.frappes {
                    self.follow_typing();
                }
                self.tell(tr("C’est autorisé.", "Access granted."));
            }
            Answer::Done => {
                if permission == Permission::Typing {
                    self.stop_following();
                }
                self.tell(tr(
                    "Accès retiré. Débranchez puis rebranchez l’appareil pour qu’il se ferme.",
                    "Access removed. Unplug the device and plug it back in to close it.",
                ));
            }
            Answer::Cancelled => self.tell(tr(
                "Vous avez annulé. Rien n’a changé.",
                "You cancelled. Nothing has changed.",
            )),
            Answer::Failed(reason) if reason.contains("Not authorized") => self.warn(tr(
                "le système a refusé, sans doute à cause du mot de passe. Rien n’a changé",
                "the system refused, probably because of the password. Nothing has changed",
            )),
            Answer::Failed(reason) => self.warn(format!(
                "{} {reason}",
                tr(
                    "le système n’a pas donné l’accès :",
                    "the system did not grant access:"
                )
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    const ALL: [Permission; 5] = [
        Permission::Settings,
        Permission::Typing,
        Permission::Buttons,
        Permission::Update,
        Permission::Others,
    ];

    #[test]
    fn the_command_shows_the_rules_it_installs() {
        let both = Permission::Typing.grant("sudo ");
        assert!(both.contains("sudo tee /etc/udev/rules.d/69-peripheriques-effets.rules >"));
        assert!(both.contains("ENV{ID_USB_INTERFACE_NUM}==\"03\""));
        assert!(both.contains("frappes.rules >"));
        assert_eq!(both.matches("\nFIN\n").count(), 2);
        let buttons = Permission::Buttons.grant("");
        assert!(buttons.contains("ENV{ID_USB_INTERFACE_NUM}==\"02\""));
        assert!(!buttons.contains("sudo"));
    }

    #[test]
    fn the_rule_covers_every_light_and_nothing_else() {
        use peripheriques_linux::catalog::MODELS;

        let (_, text) = Permission::Others.rules()[0];
        let lines: Vec<&str> = text.lines().filter(|line| !line.starts_with('#')).collect();
        for model in MODELS {
            let vendor = format!("ENV{{ID_VENDOR_ID}}==\"{:04x}\"", model.id.0);
            let product = format!("{:04x}", model.id.1);
            let mine: Vec<&&str> = lines
                .iter()
                .filter(|line| line.contains(&vendor) && line.contains(&product))
                .collect();
            assert_eq!(
                mine.len(),
                usize::from(model.lamp.is_some()),
                "{}",
                model.name
            );
            let port = model.lamp.and_then(|lamp| lamp.port);
            if let (Some(port), [line]) = (port, mine.as_slice()) {
                let faces = format!("ENV{{ID_USB_INTERFACE_NUM}}==\"01|{port:02}\"");
                assert!(line.contains(&faces), "{}", model.name);
            }
        }
        // Jamais l'interface où passe la frappe normale.
        assert!(!text.contains("=\"00"));
    }

    /// Lance les vrais scripts dans un dossier d'essai, sans `udevadm`.
    #[cfg(unix)]
    #[test]
    fn granting_then_revoking_leaves_nothing_behind() {
        let folder = std::env::temp_dir().join(format!("peripheriques-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let run = |script: String| {
            let script = script.replace(FOLDER, folder.to_str().unwrap());
            let status = Command::new("/bin/sh")
                .args(["-c", &format!("set -e\nudevadm() {{ :; }}\n{script}")])
                .status()
                .unwrap();
            assert!(status.success());
        };
        for permission in ALL {
            run(permission.grant(""));
            for (name, text) in permission.rules() {
                assert_eq!(std::fs::read_to_string(folder.join(name)).unwrap(), *text);
            }
            run(permission.revoke(""));
            assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
        }
        std::fs::remove_dir(&folder).unwrap();
    }
}
