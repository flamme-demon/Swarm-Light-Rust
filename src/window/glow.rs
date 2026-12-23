//! Lumières du clavier, peintes sous le reste de la fenêtre.
//!
//! Un effet animé ne redessine que cette couche : les touches, les textes et les
//! boutons, qui coûtent bien plus, sont repris tels quels de l'image d'avant.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, Bounds, BoxShadow, ContentMask, Context, Corners, Entity, Hsla, Pixels,
    StyleRefinement, WeakEntity, Window, canvas, div, fill, point, prelude::*, px, rgb, size,
};

use super::Bureau;
use super::theme::{SHELL, theme};

/// Proportions de la coque, en part de sa largeur.
pub const SIDE: f32 = 0.014;
pub const TOP: f32 = 0.015;
pub const RADIUS: f32 = 16.0;

/// Emplacement de la coque à l'écran, relevé pendant la mise en page.
pub type Place = Rc<Cell<Option<Bounds<Pixels>>>>;

/// Ce qu'il faut peindre sous les touches.
pub struct Picture {
    pub halo: Hsla,
    /// Position et taille en touches, puis couleur.
    pub lights: Vec<([f32; 4], u32)>,
    /// Largeur du dessin, en touches.
    pub wide: f32,
}

impl Picture {
    fn paint(&self, plate: Bounds<Pixels>, window: &mut Window) {
        let mut halo = BoxShadow::new(px(0.0), px(6.0), self.halo);
        halo.blur_radius = px(44.0);
        let mut below = BoxShadow::new(px(0.0), px(10.0), rgb(0x101114).into());
        below.blur_radius = px(0.0);
        window.paint_drop_shadows(plate, Corners::all(px(RADIUS)), &[halo, below]);
        window.paint_quad(fill(plate, rgb(SHELL)).corner_radii(px(RADIUS)));
        let wide = f32::from(plate.size.width);
        let unit = wide * (1.0 - 2.0 * SIDE) / self.wide;
        let start = plate.origin + point(px(wide * SIDE), px(wide * TOP));
        for ([x, y, w, h], color) in &self.lights {
            let light = Bounds::new(
                start + point(px(x * unit), px(y * unit)),
                size(px(w * unit), px(h * unit)),
            );
            window.paint_quad(fill(light, rgb(*color)).corner_radii(px(unit * 0.124)));
        }
    }
}

pub struct Glow {
    desk: WeakEntity<Bureau>,
}

impl Glow {
    pub const fn new(desk: WeakEntity<Bureau>) -> Self {
        Self { desk }
    }
}

impl Render for Glow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = self.desk.upgrade().and_then(|desk| {
            let desk = desk.read(cx);
            Some((desk.picture()?, desk.place.clone(), desk.scroll.clone()))
        });
        canvas(
            |_, _, _| {},
            move |_, (), window, _| {
                let Some((picture, place, scroll)) = shown else {
                    return;
                };
                // La mise en page vient d'avoir lieu : la place est à jour.
                if let Some(plate) = place.get() {
                    let mask = ContentMask {
                        bounds: scroll.bounds(),
                    };
                    window.with_content_mask(Some(mask), |window| picture.paint(plate, window));
                }
            },
        )
        .absolute()
        .size_full()
    }
}

/// Racine de la fenêtre : le fond, les lumières, puis tout le reste.
pub struct Stage {
    desk: Entity<Bureau>,
    glow: Entity<Glow>,
}

impl Stage {
    pub fn new(desk: Entity<Bureau>, cx: &gpui::App) -> Self {
        let glow = desk.read(cx).glow.clone();
        Self { desk, glow }
    }
}

impl Render for Stage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.desk.read(cx).set_look(window);
        let desk = self.desk.clone();
        // Un lecteur d'écran a besoin que tout soit décrit à chaque image.
        let desk: AnyElement = if window.is_a11y_active() {
            desk.into_any_element()
        } else {
            desk.cached(StyleRefinement::default().size_full())
                .into_any_element()
        };
        div()
            .relative()
            .size_full()
            .bg(rgb(theme().scene))
            .child(self.glow.clone())
            .child(div().absolute().size_full().child(desk))
    }
}
