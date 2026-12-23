//! Icônes au trait et dessins vectoriels, faits pour ce projet.

use gpui::{Svg, prelude::*, px, rgb, svg};

/// Dessin d'une seule couleur : au trait si `stroke` est donné, plein sinon.
/// `view` donne l'origine puis la taille du repère.
pub fn vector(view: [u16; 4], path: &str, stroke: Option<f32>, color: u32) -> Svg {
    let [x, y, width, height] = view;
    let paint = stroke.map_or_else(
        || "fill='#000'".to_string(),
        |stroke| {
            format!(
                "fill='none' stroke='#000' stroke-width='{stroke}' stroke-linecap='round' stroke-linejoin='round'"
            )
        },
    );
    let image = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' viewBox='{x} {y} {width} {height}' {paint}><path d='{path}'/></svg>"
    );
    svg().data(image.as_bytes()).text_color(rgb(color))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Keyboard,
    Mouse,
    Undo,
    Sun,
    Moon,
    Globe,
    Fixed,
    Wave,
    Breathing,
    Heartbeat,
    Blinking,
    Snake,
    Aimo,
    Cycle,
    CycleBreathing,
    CycleHeartbeat,
    TypingFade,
    TypingRipple,
    Off,
}

impl Icon {
    const fn path(self) -> &'static str {
        match self {
            Self::Keyboard => {
                "M4 6h16a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2ZM6 10h.01M10 10h.01M14 10h.01M18 10h.01M8 14h8"
            }
            Self::Mouse => "M12 2.5a6 6 0 0 1 6 6v7a6 6 0 0 1-12 0v-7a6 6 0 0 1 6-6ZM12 6.5v3.5",
            Self::Undo => "M8 5 4 9l4 4M4 9h10a5.5 5.5 0 0 1 0 11H9",
            Self::Sun => {
                "M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8ZM12 2.5v2M12 19.5v2M5.3 5.3l1.4 1.4M17.3 17.3l1.4 1.4M2.5 12h2M19.5 12h2M5.3 18.7l1.4-1.4M17.3 6.7l1.4-1.4"
            }
            Self::Moon => "M20 14.5A8.5 8.5 0 0 1 9.5 4a8.5 8.5 0 1 0 10.5 10.5Z",
            Self::Globe => {
                "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18ZM3 12h18M12 3c2.5 2.6 3.7 5.6 3.7 9s-1.2 6.4-3.7 9c-2.5-2.6-3.7-5.6-3.7-9S9.5 5.6 12 3Z"
            }
            Self::Fixed => "M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16ZM12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6Z",
            Self::Wave => {
                "M2 9.5c2-3.5 4.5-3.5 6.7 0s4.6 3.5 6.7 0 4.6-3.5 6.6 0M2 16c2-3.5 4.5-3.5 6.7 0s4.6 3.5 6.7 0 4.6-3.5 6.6 0"
            }
            Self::Breathing => {
                "M3 9h10.5a3 3 0 1 0-3-3M3 13h15a3 3 0 1 1-3 3M3 17h5.5a2.2 2.2 0 1 1-2.2 2.2"
            }
            Self::Heartbeat => {
                "M12 20S4 15.2 4 9.3a4 4 0 0 1 8-1.3 4 4 0 0 1 8 1.3C20 15.2 12 20 12 20Z"
            }
            Self::Blinking => "M13 2.5 5 13.5h6l-1 8 8-11h-6Z",
            Self::Snake => "M4 19h10.5a3.5 3.5 0 0 0 0-7h-5a3.5 3.5 0 0 1 0-7H16M20 5h.01",
            Self::Aimo => "M12 3l2.2 6.8L21 12l-6.8 2.2L12 21l-2.2-6.8L3 12l6.8-2.2Z",
            Self::Cycle => {
                "M20 12a8 8 0 0 1-14.5 4.7M4 12a8 8 0 0 1 14.5-4.7M18.5 3v4.5h-4.5M5.5 21v-4.5H10"
            }
            Self::CycleBreathing => {
                "M20 12a8 8 0 0 1-14.5 4.7M4 12a8 8 0 0 1 14.5-4.7M18.5 3v4.5h-4.5M5.5 21v-4.5H10M8.5 12c1.2-1.7 2.3-1.7 3.5 0s2.3 1.7 3.5 0"
            }
            Self::CycleHeartbeat => {
                "M20 12a8 8 0 0 1-14.5 4.7M4 12a8 8 0 0 1 14.5-4.7M18.5 3v4.5h-4.5M5.5 21v-4.5H10M12 15s-3-1.9-3-4a1.5 1.5 0 0 1 3-.5 1.5 1.5 0 0 1 3 .5c0 2.1-3 4-3 4Z"
            }
            Self::TypingFade => {
                "M4 6h8a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1ZM16.5 7.5v9M19.5 9.5v5M22 11.5v1"
            }
            Self::TypingRipple => {
                "M12 12h.01M8.5 8.5a5 5 0 0 0 0 7M15.5 8.5a5 5 0 0 1 0 7M5.5 5.5a9.2 9.2 0 0 0 0 13M18.5 5.5a9.2 9.2 0 0 1 0 13"
            }
            Self::Off => "M12 3v9M7 6.5a8 8 0 1 0 10 0",
        }
    }
}

pub fn glyph(icon: Icon, size: f32, color: u32) -> Svg {
    vector([0, 0, 24, 24], icon.path(), Some(1.8), color)
        .size(px(size))
        .flex_shrink_0()
}
