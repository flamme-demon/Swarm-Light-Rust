//! Éléments d'interface partagés par toutes les pages.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    Anchor, AnyElement, Background, Bounds, BoxShadow, Context, Corners, Div, ElementId,
    FocusHandle, FontWeight, KeyDownEvent, MouseButton, MouseDownEvent, Pixels, Role, ScrollHandle,
    SharedString, Stateful, Toggled, Window, anchored, canvas, deferred, div, linear_color_stop,
    linear_gradient, point, prelude::*, px, rgb, size,
};
use peripheriques_linux::link::Rgb;

use super::Bureau;
use super::icons::{Icon, glyph};
use super::theme::{FOCUS, theme};

pub const SANS: &str = if cfg!(windows) {
    "Segoe UI"
} else {
    "Source Sans 3"
};

pub type Cx<'a> = Context<'a, Bureau>;

fn ring(color: u32, spread: f32) -> BoxShadow {
    let mut shadow = BoxShadow::new(px(0.0), px(0.0), rgb(color).into());
    shadow.spread_radius = px(spread);
    shadow
}

/// Base commune : focus clavier visible, rôle et nom pour les lecteurs d'écran.
pub fn control(id: impl Into<ElementId>, role: Role, name: SharedString) -> Stateful<Div> {
    div()
        .id(id)
        .tab_index(0)
        .role(role)
        .aria_label(name)
        // GPUI peint aussi l'ombre sous l'élément : sans la seconde, une commande
        // sans fond serait toute bleue.
        .focus_visible(|style| style.shadow(vec![ring(FOCUS, 3.0), ring(theme().panel, 0.0)]))
}

fn clickable(
    base: Stateful<Div>,
    cx: &Cx,
    action: impl Fn(&mut Bureau, &mut Window, &mut Cx) + 'static,
) -> Stateful<Div> {
    base.cursor_pointer()
        .on_click(cx.listener(move |view, _, window, cx| {
            action(view, window, cx);
            cx.notify();
        }))
}

fn pressed(on: bool) -> Toggled {
    if on { Toggled::True } else { Toggled::False }
}

/// Choix arrondi de l'en-tête : appareil, page, profil.
pub fn segment(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
    cx: &Cx,
    action: impl Fn(&mut Bureau, &mut Window, &mut Cx) + 'static,
) -> Stateful<Div> {
    let t = theme();
    let base = control(id, Role::RadioButton, label.into())
        .aria_toggled(pressed(selected))
        .flex_shrink_0()
        .h(px(44.0))
        .px(px(17.0))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(9.0))
        .rounded_full()
        .font_weight(FontWeight::SEMIBOLD)
        .whitespace_nowrap()
        .map(|this| {
            if selected {
                this.bg(rgb(t.strong)).text_color(rgb(t.strong_ink))
            } else {
                this.hover(|style| style.bg(rgb(t.scene_strong)))
            }
        });
    clickable(base, cx, action)
}

/// Bouton rond de l'en-tête, sans fond.
pub fn quiet(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    raised: bool,
    cx: &Cx,
    action: impl Fn(&mut Bureau, &mut Window, &mut Cx) + 'static,
) -> Stateful<Div> {
    let t = theme();
    let under_pointer = if raised { t.scene_strong } else { t.scene_soft };
    let base = control(id, Role::Button, label.into())
        .flex_shrink_0()
        .h(px(44.0))
        .px(px(11.0))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .rounded_full()
        .font_weight(FontWeight::SEMIBOLD)
        .when(raised, |this| this.bg(rgb(t.scene_soft)))
        .hover(|style| style.bg(rgb(under_pointer)));
    clickable(base, cx, action)
}

/// Choix ou action sur le fond des réglages. `None` : simple bouton.
pub fn chip(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    selected: Option<bool>,
    cx: &Cx,
    action: impl Fn(&mut Bureau, &mut Window, &mut Cx) + 'static,
) -> Stateful<Div> {
    let role = if selected.is_some() {
        Role::RadioButton
    } else {
        Role::Button
    };
    tile(id, role, label.into(), selected == Some(true), cx, action)
        .when_some(selected, |this, on| this.aria_toggled(pressed(on)))
}

fn tile(
    id: impl Into<ElementId>,
    role: Role,
    label: SharedString,
    strong: bool,
    cx: &Cx,
    action: impl Fn(&mut Bureau, &mut Window, &mut Cx) + 'static,
) -> Stateful<Div> {
    let base = control(id, role, label.clone())
        .flex_shrink_0()
        .max_w_full()
        .min_h(px(44.0))
        .px(px(16.0))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .rounded(px(12.0))
        .font_weight(FontWeight::MEDIUM)
        .map(|this| {
            let t = theme();
            if strong {
                this.bg(rgb(t.strong)).text_color(rgb(t.strong_ink))
            } else {
                this.bg(rgb(t.chip))
                    .text_color(rgb(t.panel_ink))
                    .hover(|style| style.bg(rgb(t.chip_hover)))
            }
        });
    clickable(base, cx, action).child(div().min_w_0().truncate().child(label))
}

pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    cx: &Cx,
    action: impl Fn(&mut Bureau, &mut Window, &mut Cx) + 'static,
) -> Stateful<Div> {
    chip(id, label, None, cx, action)
}

/// Le même, inerte tant que `ready` est faux.
pub fn button_if(
    ready: bool,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    cx: &Cx,
    action: impl Fn(&mut Bureau, &mut Window, &mut Cx) + 'static,
) -> Stateful<Div> {
    button(id, label, cx, guarded(ready, action)).when(!ready, faded)
}

/// Action qui efface : même forme, texte rouge.
pub fn danger(button: Stateful<Div>) -> Stateful<Div> {
    button.text_color(rgb(theme().danger))
}

/// Action principale d'un volet.
pub fn strong(
    ready: bool,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    cx: &Cx,
    action: impl Fn(&mut Bureau, &mut Window, &mut Cx) + 'static,
) -> Stateful<Div> {
    let action = guarded(ready, action);
    tile(id, Role::Button, label.into(), true, cx, action).when(!ready, faded)
}

/// Action sans effet tant que `ready` est faux.
fn guarded(
    ready: bool,
    action: impl Fn(&mut Bureau, &mut Window, &mut Cx) + 'static,
) -> impl Fn(&mut Bureau, &mut Window, &mut Cx) + 'static {
    move |view, window, cx| {
        if ready {
            action(view, window, cx);
        }
    }
}

fn faded(button: Stateful<Div>) -> Stateful<Div> {
    button.opacity(0.4).cursor_default()
}

/// Choix précédé d'une icône.
pub fn pictured(
    id: impl Into<ElementId>,
    icon: Icon,
    label: &'static str,
    selected: bool,
    cx: &Cx,
    action: impl Fn(&mut Bureau, &mut Window, &mut Cx) + 'static,
) -> Stateful<Div> {
    let t = theme();
    let ink = if selected { t.strong_ink } else { t.panel_ink };
    framed(id, label, selected, cx, action)
        .child(glyph(icon, 22.0, ink))
        .child(label)
}

/// Le même, dont le contenu reste à poser.
pub fn framed(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
    cx: &Cx,
    action: impl Fn(&mut Bureau, &mut Window, &mut Cx) + 'static,
) -> Stateful<Div> {
    let t = theme();
    let base = control(id, Role::RadioButton, label.into())
        .aria_toggled(pressed(selected))
        .flex_shrink_0()
        .h(px(44.0))
        .pl(px(11.0))
        .pr(px(14.0))
        .flex()
        .items_center()
        .gap(px(8.0))
        .rounded(px(12.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(if selected { t.strong_ink } else { t.panel_ink }))
        .bg(rgb(if selected { t.strong } else { t.chip }))
        .when(!selected, |this| {
            this.hover(|style| style.bg(rgb(t.chip_hover)))
        });
    clickable(base, cx, action)
}

/// Texte souligné qui agit comme un bouton.
pub fn link(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    cx: &Cx,
    action: impl Fn(&mut Bureau, &mut Window, &mut Cx) + 'static,
) -> Stateful<Div> {
    let label = label.into();
    let base = control(id, Role::Button, label.clone())
        .flex_shrink_0()
        .min_h(px(44.0))
        .px(px(3.0))
        .flex()
        .items_center()
        .rounded(px(12.0))
        .font_weight(FontWeight::MEDIUM)
        .underline();
    clickable(base, cx, action).child(label)
}

pub fn toggle(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on: bool,
    cx: &Cx,
    action: impl Fn(&mut Bureau, bool, &mut Cx) + 'static,
) -> AnyElement {
    let t = theme();
    let base = control(id, Role::Switch, label.into())
        .aria_toggled(pressed(on))
        .flex_shrink_0()
        .w(px(56.0))
        .h(px(32.0))
        .my(px(6.0))
        .rounded_full()
        .p(px(4.0))
        .flex()
        .when(on, |this| this.justify_end())
        .bg(rgb(if on { t.strong } else { t.rail }));
    clickable(base, cx, move |view, _, cx| action(view, !on, cx))
        .child(div().size(px(24.0)).rounded_full().bg(rgb(t.panel)))
        .into_any_element()
}

/// Titre d'un bloc de réglages, avec sa valeur à droite.
pub fn heading(text: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .min_h(px(26.0))
        .text_size(px(19.0))
        .font_weight(FontWeight::BOLD)
        .child(text.into())
}

pub fn note(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(15.0))
        .text_color(rgb(theme().panel_muted))
        .child(text.into())
}

/// Encadré qu'on ne peut pas manquer : un réglage choisi reste sans effet.
pub fn callout(title: &'static str, why: impl Into<SharedString>) -> Div {
    let t = theme();
    stack(10.0)
        .p(px(16.0))
        .rounded(px(14.0))
        .border_2()
        .border_color(rgb(t.strong))
        .child(heading(title))
        .child(div().text_color(rgb(t.panel_ink)).child(why.into()))
}

pub fn row() -> Div {
    div().flex().items_center().gap(px(8.0))
}

pub fn wrap() -> Div {
    div().flex().flex_wrap().items_center().gap(px(8.0))
}

pub fn stack(gap: f32) -> Div {
    div().flex().flex_col().gap(px(gap)).min_w_0()
}

/// Cinq pastilles par ligne.
pub fn swatches() -> Div {
    div().w(px(268.0)).flex().flex_wrap().gap(px(12.0))
}

/// Pastille ronde : une couleur, ou un dégradé de trois.
pub fn swatch(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    colors: &[Rgb],
    selected: bool,
    cx: &Cx,
    action: impl Fn(&mut Bureau, &mut Window, &mut Cx) + 'static,
) -> AnyElement {
    let t = theme();
    let base = control(id, Role::RadioButton, name.into())
        .aria_toggled(pressed(selected))
        .flex_shrink_0()
        .size(px(44.0))
        .rounded_full()
        .when(selected, |this| {
            this.shadow(vec![ring(t.strong, 6.0), ring(t.panel, 3.0)])
        });
    clickable(base, cx, action)
        .child(
            painted(colors, 22.0)
                .border_1()
                .border_color(gpui::rgba(0x88888866)),
        )
        .into_any_element()
}

/// Passage d'une couleur à l'autre, de gauche à droite.
fn blend(from: Rgb, to: Rgb) -> Background {
    linear_gradient(
        90.0,
        linear_color_stop(rgb(from.to_u32()), 0.0),
        linear_color_stop(rgb(to.to_u32()), 1.0),
    )
}

/// Fond d'une ou de trois couleurs, aux coins arrondis.
pub fn painted(colors: &[Rgb], radius: f32) -> Div {
    let base = div()
        .size_full()
        .relative()
        .rounded(px(radius))
        .overflow_hidden();
    match colors {
        [a, b, c, ..] => {
            let half = |from: Rgb, to: Rgb| {
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .w(gpui::relative(0.505))
                    .bg(blend(from, to))
            };
            base.child(half(*a, *b).left_0().rounded_l(px(radius)))
                .child(half(*b, *c).right_0().rounded_r(px(radius)))
        }
        [only, ..] => base.bg(rgb(only.to_u32())),
        [] => base,
    }
}

pub type SliderChange = Rc<dyn Fn(&mut Bureau, f32, &mut Cx)>;

/// Glissement en cours : suivi depuis la racine, même hors du curseur.
#[derive(Clone)]
pub struct Drag {
    bounds: Bounds<Pixels>,
    change: SliderChange,
}

/// Rayon du bouton d'un curseur ; il reste entier aux deux bouts.
const THUMB: f32 = 13.0;

impl Drag {
    pub fn moved(&self, view: &mut Bureau, x: Pixels, cx: &mut Cx) {
        let width = (f32::from(self.bounds.size.width) - 2.0 * THUMB).max(1.0);
        let fraction = (f32::from(x - self.bounds.origin.x) - THUMB) / width;
        (self.change)(view, fraction.clamp(0.0, 1.0), cx);
    }
}

/// Bornes et pas d'un curseur, dans l'unité du réglage.
#[derive(Clone, Copy)]
pub struct Range {
    pub min: i32,
    pub max: i32,
    pub step: i32,
    /// Pas des flèches du clavier.
    pub keys: i32,
}

pub const fn range(min: i32, max: i32, step: i32) -> Range {
    let keys = step;
    Range {
        min,
        max,
        step,
        keys,
    }
}

/// Luminosité en pour cent. Un appareil a moins de 100 niveaux : avec un pas de
/// 1 %, une flèche retomberait parfois sur le même.
pub const BRIGHTNESS: Range = Range {
    min: 0,
    max: 100,
    step: 1,
    keys: 5,
};

/// Curseur gradué.
pub fn slider(
    id: &'static str,
    label: &'static str,
    value: i32,
    shown: impl Into<SharedString>,
    range: Range,
    cx: &Cx,
    change: impl Fn(&mut Bureau, i32, &mut Cx) + 'static,
) -> AnyElement {
    let Range {
        min,
        max,
        step,
        keys,
    } = range;
    let width = (max - min) as f32;
    gauge(
        id,
        label,
        shown.into(),
        (value - min) as f32 / width,
        keys as f32 / width,
        None,
        cx,
        move |view, fraction, cx| {
            let steps = (fraction * width / step as f32).round() as i32;
            let next = (min + steps * step).clamp(min, max);
            change(view, next, cx);
        },
    )
}

/// Curseur continu ; `track` peint un dégradé sur la piste.
#[allow(clippy::too_many_arguments)]
pub fn gauge(
    id: &'static str,
    label: &'static str,
    shown: SharedString,
    fraction: f32,
    step: f32,
    track: Option<Vec<Rgb>>,
    cx: &Cx,
    change: impl Fn(&mut Bureau, f32, &mut Cx) + 'static,
) -> AnyElement {
    let change: SliderChange = Rc::new(change);
    let bounds: Rc<Cell<Bounds<Pixels>>> = Rc::default();
    let measured = Rc::clone(&bounds);
    let on_key = Rc::clone(&change);
    control(id, Role::Slider, label.into())
        .aria_value(shown.to_string())
        .w_full()
        .h(px(44.0))
        .rounded(px(12.0))
        .cursor_pointer()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |view, event: &MouseDownEvent, _, cx| {
                let drag = Drag {
                    bounds: bounds.get(),
                    change: Rc::clone(&change),
                };
                view.end_gesture();
                drag.moved(view, event.position.x, cx);
                view.drag = Some(drag);
                cx.notify();
            }),
        )
        .on_key_down(cx.listener(move |view, event: &KeyDownEvent, _, cx| {
            let target = match event.keystroke.key.as_str() {
                "left" | "down" => fraction - step,
                "right" | "up" => fraction + step,
                "home" => 0.0,
                "end" => 1.0,
                _ => return,
            };
            on_key(view, target.clamp(0.0, 1.0), cx);
            cx.stop_propagation();
            cx.notify();
        }))
        .child(
            canvas(
                move |bounds, _, _| measured.set(bounds),
                move |bounds, (), window, _| paint_slider(bounds, fraction, track, window),
            )
            .size_full(),
        )
        .into_any_element()
}

fn paint_slider(
    bounds: Bounds<Pixels>,
    fraction: f32,
    track: Option<Vec<Rgb>>,
    window: &mut Window,
) {
    let t = theme();
    let (left, top) = (bounds.origin.x, bounds.origin.y);
    let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let line = |x: f32, w: f32, h: f32| {
        Bounds::new(
            point(left + px(x), top + px((height - h) / 2.0)),
            size(px(w.max(0.0)), px(h)),
        )
    };
    match &track {
        Some(colors) if colors.len() > 1 => {
            let last = colors.len() - 2;
            let part = width / (last + 1) as f32;
            for (index, pair) in colors.windows(2).enumerate() {
                let cell = line(part * index as f32, part + 0.5, 10.0);
                let end = |at: usize| if index == at { px(5.0) } else { px(0.0) };
                let corners = Corners {
                    top_left: end(0),
                    bottom_left: end(0),
                    top_right: end(last),
                    bottom_right: end(last),
                };
                window.paint_quad(gpui::fill(cell, blend(pair[0], pair[1])).corner_radii(corners));
            }
        }
        _ => {
            window.paint_quad(gpui::fill(line(0.0, width, 8.0), rgb(t.rail)).corner_radii(px(4.0)));
        }
    }
    let x = (width - 2.0 * THUMB) * fraction.clamp(0.0, 1.0);
    let thumb = 2.0 * THUMB;
    if track.is_some() {
        // Un liseré garde le bouton visible sur toutes les teintes.
        window.paint_quad(
            gpui::fill(line(x - 2.0, thumb + 4.0, thumb + 4.0), rgb(t.panel))
                .corner_radii(px(THUMB + 2.0)),
        );
    }
    window.paint_quad(gpui::fill(line(x, thumb, thumb), rgb(t.strong)).corner_radii(px(THUMB)));
}

/// Réglage continu avec son nom et sa valeur au-dessus.
pub fn measured(label: &'static str, value: impl Into<SharedString>, slider: AnyElement) -> Div {
    div()
        .child(heading(label).child(value.into()))
        .child(slider)
}

/// Repère de défilement, fin et en retrait. Rien si tout tient à l'écran.
pub fn scroll_mark(handle: ScrollHandle) -> AnyElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let hidden = f32::from(handle.max_offset().y);
            if hidden < 1.0 {
                return;
            }
            let height = f32::from(bounds.size.height);
            let length = (height * height / (height + hidden)).max(40.0);
            let done = (-f32::from(handle.offset().y) / hidden).clamp(0.0, 1.0);
            let mark = Bounds::new(
                point(
                    bounds.origin.x,
                    bounds.origin.y + px((height - length) * done),
                ),
                size(bounds.size.width, px(length)),
            );
            window.paint_quad(gpui::fill(mark, gpui::rgba(0x8a8d9466)).corner_radii(px(2.0)));
        },
    )
    .absolute()
    .top(px(8.0))
    .bottom(px(8.0))
    .right(px(4.0))
    .w(px(4.0))
    .into_any_element()
}

/// Volet flottant accroché à `button`, au-dessus du reste de la page.
pub fn popover(button: impl IntoElement, open: bool, content: Option<AnyElement>, cx: &Cx) -> Div {
    let t = theme();
    let panel = || {
        div()
            .occlude()
            .mb(px(8.0))
            .p(px(18.0))
            .rounded(px(16.0))
            .bg(rgb(t.panel))
            .border_1()
            .border_color(rgb(t.line))
            .text_color(rgb(t.panel_ink))
            .shadow_lg()
            .on_mouse_down_out(cx.listener(|view, _, _, cx| {
                view.popup = None;
                cx.notify();
            }))
            .children(content)
    };
    // Placé avant le bouton, son bas s'aligne sur le haut de celui-ci.
    let above = open.then(|| {
        let panel = anchored()
            .anchor(Anchor::BottomLeft)
            .snap_to_window_with_margin(px(12.0))
            .child(panel());
        deferred(panel).with_priority(1)
    });
    div().relative().children(above).child(button)
}

/// Champs de texte de la fenêtre.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FieldId {
    Color,
    Dpi,
    AimDpi,
    ProfileName,
    MacroName,
    MacroGroup,
    MacroCount,
    MacroDelay,
    Target,
    Program,
    Search,
    App,
    TryTyping,
}

impl FieldId {
    pub const ALL: [Self; 13] = [
        Self::Color,
        Self::Dpi,
        Self::AimDpi,
        Self::ProfileName,
        Self::MacroName,
        Self::MacroGroup,
        Self::MacroCount,
        Self::MacroDelay,
        Self::Target,
        Self::Program,
        Self::Search,
        Self::App,
        Self::TryTyping,
    ];
}

pub struct Field {
    pub focus: FocusHandle,
    pub text: String,
}

pub fn field(
    view: &Bureau,
    id: FieldId,
    name: &'static str,
    placeholder: &'static str,
    valid: bool,
    cx: &Cx,
) -> Stateful<Div> {
    let t = theme();
    let field = &view.fields[&id];
    let focused = view.focused_field == Some(id);
    let empty = field.text.is_empty();
    let shown: SharedString = match (empty, focused) {
        (true, false) => placeholder.into(),
        (_, true) => format!("{}▏", field.text).into(),
        (false, false) => field.text.clone().into(),
    };
    let focus = field.focus.clone();
    control(
        SharedString::from(format!("{id:?}")),
        Role::TextInput,
        name.into(),
    )
    .aria_value(field.text.clone())
    .track_focus(&field.focus)
    .min_w_0()
    .h(px(46.0))
    .px(px(14.0))
    .flex()
    .items_center()
    .rounded(px(12.0))
    .bg(rgb(t.panel))
    .text_color(rgb(if empty && !focused {
        t.panel_muted
    } else {
        t.panel_ink
    }))
    .border_2()
    .border_color(rgb(match (valid, focused) {
        (false, _) => t.danger,
        (true, true) => FOCUS,
        (true, false) => t.panel_ink,
    }))
    .cursor_text()
    .overflow_hidden()
    .whitespace_nowrap()
    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
        window.focus(&focus, cx)
    })
    .on_key_down(cx.listener(move |view, event: &KeyDownEvent, _, cx| {
        view.type_in_field(id, event, cx);
    }))
    .child(shown)
}
