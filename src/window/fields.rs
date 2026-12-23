//! Saisie dans les champs de texte de la fenêtre.

use gpui::{KeyDownEvent, ScrollStrategy, Window};
use peripheriques_linux::action::Playback;
use peripheriques_linux::apps;
use peripheriques_linux::kone;
use peripheriques_linux::link::Rgb;

use super::colors::to_hsv;
use super::lang::tr;
use super::ui::{Cx, FieldId};
use super::{Bureau, Popup};

impl Bureau {
    pub fn set_field(&mut self, id: FieldId, text: String) {
        if let Some(field) = self.fields.get_mut(&id) {
            field.text = text;
        }
    }

    pub fn type_in_field(&mut self, id: FieldId, event: &KeyDownEvent, cx: &mut Cx) {
        let key = &event.keystroke;
        let command = key.modifiers.control || key.modifiers.platform;
        let numeric = matches!(
            id,
            FieldId::Dpi | FieldId::AimDpi | FieldId::MacroCount | FieldId::MacroDelay
        );
        let Some(field) = self.fields.get_mut(&id) else {
            return;
        };
        match key.key.as_str() {
            "tab" | "escape" => return,
            "enter" => {
                match id {
                    FieldId::Program if !field.text.trim().is_empty() => self.add_rule(),
                    FieldId::ProfileName => self.save_to_library(),
                    FieldId::Dpi => self.commit_dpi(),
                    _ => {}
                }
                cx.stop_propagation();
                cx.notify();
                return;
            }
            "backspace" if command => field.text.clear(),
            "backspace" => {
                field.text.pop();
            }
            "v" if command => {
                let pasted = cx.read_from_clipboard().and_then(|item| item.text());
                let pasted = pasted.unwrap_or_default();
                field
                    .text
                    .push_str(pasted.lines().next().unwrap_or_default());
            }
            _ if command => return,
            _ => match &key.key_char {
                Some(text) if !text.chars().any(char::is_control) => field.text.push_str(text),
                _ => return,
            },
        }
        if numeric {
            field.text.retain(|c| c.is_ascii_digit());
        }
        let text: String = field.text.chars().take(400).collect();
        field.text.clone_from(&text);
        self.field_changed(id, &text);
        cx.stop_propagation();
        cx.notify();
    }

    /// Reporte un texte valide dans le réglage ; sinon le bord vire au rouge.
    fn field_changed(&mut self, id: FieldId, text: &str) {
        match id {
            FieldId::Color => {
                if let (Ok(color), Some(Popup::Color(target))) = (Rgb::parse(text), self.popup) {
                    self.hsv = to_hsv(color);
                    self.set_color(target, color, Some("code"));
                }
            }
            FieldId::MacroName => self.macro_draft.name = text.into(),
            FieldId::MacroGroup => self.macro_draft.group = text.into(),
            FieldId::MacroCount => {
                self.macro_draft.playback = Playback::Times(text.parse().unwrap_or(1).max(1));
            }
            FieldId::MacroDelay => {
                let delay = text.parse().unwrap_or(0);
                if let Some(event) = self
                    .macro_step
                    .and_then(|index| self.macro_draft.events.get_mut(index))
                {
                    event.delay_ms = delay;
                }
            }
            FieldId::Target => self.set_target(text),
            FieldId::Dpi => {
                self.typed_stage = self.mouse().map(|profile| profile.settings.stage());
            }
            FieldId::AimDpi
            | FieldId::ProfileName
            | FieldId::Program
            | FieldId::TryTyping
            | FieldId::Search => {}
            // La liste filtrée se lit depuis le début.
            FieldId::App => self.app_scroll.scroll_to_item(0, ScrollStrategy::Top),
        }
    }

    /// Le nombre tapé part avec Entrée ou en quittant le champ : « 5000 »
    /// passerait sinon par 50 DPI.
    fn commit_dpi(&mut self) {
        let stage = self.typed_stage.take();
        let typed = self.fields[&FieldId::Dpi].text.parse();
        if let (Ok(dpi), Some(stage)) = (typed, stage)
            && kone::dpi_to_raw(dpi).is_ok()
        {
            self.set_dpi(stage, dpi);
            self.end_gesture();
        }
    }

    pub fn set_target(&mut self, text: &str) {
        let (model, slot) = (self.model, self.slot());
        let Some(place) = self.place_slug() else {
            return;
        };
        self.edit(
            tr("programme à ouvrir", "program to open"),
            Some("cible"),
            |view| {
                view.preferences.set_launch(model, slot, &place, text);
                Ok(())
            },
        );
    }

    /// Les champs liés à un réglage suivent sa valeur tant qu'on n'y écrit pas.
    pub fn refresh_fields(&mut self, window: &Window) {
        let focused = self
            .fields
            .iter()
            .find(|(_, field)| field.focus.is_focused(window))
            .map(|(id, _)| *id);
        let before = std::mem::replace(&mut self.focused_field, focused);
        if before == Some(FieldId::Dpi) && focused != before {
            self.commit_dpi();
        }
        let mut texts = Vec::new();
        if let Some(Popup::Color(target)) = self.popup
            && let Some(color) = self.color_of(target)
        {
            texts.push((FieldId::Color, color.to_string()));
        }
        if let Some(profile) = self.mouse() {
            let settings = &profile.settings;
            texts.push((FieldId::Dpi, settings.dpi(settings.stage()).to_string()));
        }
        if let Some(place) = self.place_slug() {
            let target = self.preferences.launch(self.model, self.slot(), &place);
            let typed = target.filter(|target| !apps::is_app(target));
            texts.push((FieldId::Target, typed.unwrap_or_default().to_string()));
        }
        for (id, text) in texts {
            if self.focused_field != Some(id) {
                self.set_field(id, text);
            }
        }
    }
}
