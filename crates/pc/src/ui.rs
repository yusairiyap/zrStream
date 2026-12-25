//! Shared imports and small building blocks.

pub use crate::theme::skin;
pub use gpui_kit::assets::IconName;
pub use gpui_kit::component::button::{Button, ButtonVariants as _};
pub use gpui_kit::component::input::{Input, InputEvent, InputState};
pub use gpui_kit::component::scroll::ScrollableElement as _;
pub use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
pub use gpui_kit::component::switch::Switch;
pub use gpui_kit::component::{Disableable as _, Icon, Sizable as _, WindowExt as _, h_flex, v_flex};
pub use gpui_kit::prelude::*;
pub use gpui_kit::*;
pub use std::rc::Rc;
pub use std::time::Duration;

use std::time::Instant;

use gpui_kit::component::tooltip::Tooltip;

pub fn icon(i: IconName) -> Icon {
    Icon::new(i)
}

/// A hint under the pointer.
pub trait Tip: StatefulInteractiveElement + Sized {
    fn tip(self, text: impl Into<SharedString>) -> Self {
        let text = text.into();
        self.tooltip(move |w, cx| Tooltip::new(text.clone()).build(w, cx))
    }
}
impl<E: StatefulInteractiveElement> Tip for E {}

/// A round icon to click.
pub fn tool(id: impl Into<ElementId>, i: IconName, tip: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
    let k = skin(cx);
    div()
        .id(id)
        .flex()
        .flex_none()
        .size(rems(2.2))
        .items_center()
        .justify_center()
        .rounded_full()
        .cursor_pointer()
        .text_color(k.muted)
        .hover(move |d| d.bg(k.raised).text_color(k.text))
        .child(icon(i).size(rems(1.1)))
        .tip(tip)
}

/// An option with its picture.
pub fn faced<T>((v, i, label): (T, IconName, &'static str)) -> (T, Option<IconName>, SharedString) {
    (v, Some(i), label.into())
}

/// Pick one of a few options.
pub fn segmented<T: Clone + PartialEq + 'static>(
    id: &'static str,
    options: impl IntoIterator<Item = (T, Option<IconName>, SharedString)>,
    current: T,
    cx: &App,
    on: impl Fn(T, &mut Window, &mut App) + 'static,
) -> Div {
    let k = skin(cx);
    let on = Rc::new(on);
    h_flex().flex_none().p(px(3.)).gap(px(2.)).rounded_full().bg(k.raised).children(
        options.into_iter().enumerate().map(move |(i, (v, face, label))| {
            let (on, active) = (on.clone(), v == current);
            let el = h_flex()
                .id((id, i))
                .gap_1p5()
                .px_3()
                .py(px(4.))
                .rounded_full()
                .text_sm()
                .cursor_pointer()
                .map(|d| {
                    if active {
                        d.bg(k.accent).text_color(k.on_accent).font_weight(FontWeight::SEMIBOLD)
                    } else {
                        d.text_color(k.muted).hover(|d| d.text_color(k.text))
                    }
                })
                .children(face.map(|i| icon(i).size(rems(0.95))))
                .child(label)
                .on_click(move |_, w, cx| on(v.clone(), w, cx));
            if !active {
                return el.test_support().into_any_element();
            }
            let key = SharedString::from(format!("on-{id}-{i}"));
            animate(key, 200, el, cx, move |d, t| d.bg(k.accent.opacity(0.3 + 0.7 * t)))
        }),
    )
}

/// Plays once when `key` is first drawn: `f` gets the element and 0 to 1, easing out. Without
/// animations it is the plain element, so `f` at 1 must change nothing.
pub fn animate<E: IntoElement + 'static>(
    key: impl Into<ElementId>,
    millis: u64,
    el: E,
    cx: &App,
    f: impl Fn(E, f32) -> E + 'static,
) -> AnyElement {
    if !crate::hub::look(cx).animations {
        return el.into_any_element();
    }
    let a = Animation::new(Duration::from_millis(millis)).with_easing(ease_out_quint());
    el.with_animation(key, a, f).into_any_element()
}

/// Content that rises into place when `key` changes.
pub fn reveal(key: impl Into<ElementId>, el: Div, cx: &App) -> AnyElement {
    animate(key, 260, el.relative(), cx, move |d, t| d.opacity(t).top(px(14. * (1. - t))))
}

/// Goes to its new place instead of jumping there, when things above or before it come and go.
pub fn glide(key: impl Into<ElementId>, el: impl IntoElement, cx: &App) -> AnyElement {
    if !crate::hub::look(cx).animations {
        return el.into_any_element();
    }
    Glide { key: key.into(), el: Some(el.into_any_element()) }.into_any_element()
}

/// Cards below each other, or in two columns where there is room: each goes to the shorter one.
pub struct Shelves {
    columns: usize,
    /// How wide all of it is.
    wide: Pixels,
    animations: bool,
    all: Vec<Shelf>,
}

struct Shelf {
    /// With one it glides to a new place.
    key: Option<SharedString>,
    /// Over both columns.
    across: bool,
    el: AnyElement,
}

pub fn shelves(columns: usize, wide: Pixels, cx: &App) -> Shelves {
    Shelves { columns, wide, animations: crate::hub::look(cx).animations, all: vec![] }
}

impl Shelves {
    pub fn put(mut self, key: &'static str, el: impl IntoElement) -> Self {
        self.all.push(Shelf { key: Some(key.into()), across: false, el: el.into_any_element() });
        self
    }

    pub fn across(mut self, el: impl IntoElement) -> Self {
        self.all.push(Shelf { key: None, across: true, el: el.into_any_element() });
        self
    }
}

impl ParentElement for Shelves {
    fn extend(&mut self, all: impl IntoIterator<Item = AnyElement>) {
        self.all.extend(all.into_iter().map(|el| Shelf { key: None, across: false, el }));
    }
}

impl IntoElement for Shelves {
    type Element = AnyElement;

    fn into_element(self) -> AnyElement {
        if self.columns > 1 {
            return Columns(self).into_any_element();
        }
        let glides = self.animations;
        v_flex()
            .w_full()
            .gap_3()
            .children(self.all.into_iter().map(|s| match s.key {
                Some(key) if glides => Glide { key: key.into(), el: Some(s.el) }.into_any_element(),
                _ => s.el,
            }))
            .into_any_element()
    }
}

struct Columns(Shelves);

impl Element for Columns {
    /// Where each one goes.
    type RequestLayoutState = Vec<Point<Pixels>>;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some("columns".into())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Vec<Point<Pixels>>) {
        let Shelves { columns, wide, all, .. } = &mut self.0;
        let gap = rems(0.75).to_pixels(window.rem_size());
        let narrow = (*wide - gap * (*columns - 1) as f32) / *columns as f32;
        let mut ends = vec![px(0.); *columns];
        let spots = all
            .iter_mut()
            .map(|s| {
                let w = if s.across { *wide } else { narrow };
                let room = size(AvailableSpace::Definite(w), AvailableSpace::MinContent);
                // On its own it would be as wide as what is in it.
                let el = std::mem::replace(&mut s.el, Empty.into_any_element());
                s.el = div().w(w).child(el).into_any_element();
                let high = s.el.layout_as_root(room, window, cx).height;
                let least =
                    (0..*columns).min_by(|a, b| ends[*a].partial_cmp(&ends[*b]).unwrap()).unwrap_or(0);
                let (column, y) = match s.across {
                    true => (0, ends.iter().copied().fold(px(0.), Pixels::max)),
                    false => (least, ends[least]),
                };
                let end = y + high + gap;
                if s.across {
                    ends.fill(end)
                } else {
                    ends[column] = end
                }
                point((narrow + gap) * column as f32, y)
            })
            .collect();
        let high = ends.into_iter().fold(gap, Pixels::max) - gap;
        let style = Style { size: size((*wide).into(), high.into()), flex_shrink: 0., ..Default::default() };
        (window.request_layout(style, None, cx), spots)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        spots: &mut Vec<Point<Pixels>>,
        window: &mut Window,
        cx: &mut App,
    ) {
        for (s, spot) in self.0.all.iter_mut().zip(spots) {
            let away = match &s.key {
                Some(key) if self.0.animations => {
                    window.with_global_id(key.clone().into(), |id, window| slide(id, *spot, window))
                }
                _ => Point::default(),
            };
            s.el.prepaint_at(bounds.origin + *spot + away, window, cx);
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Vec<Point<Pixels>>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        for s in &mut self.0.all {
            s.el.paint(window, cx);
        }
    }
}

/// How far from its new place it still is.
fn slide(id: &GlobalElementId, at: Point<Pixels>, window: &mut Window) -> Point<Pixels> {
    const TAKES: f32 = 0.32;
    let (now, room) = (Instant::now(), window.viewport_size());
    let left = |p: &Place| {
        let t = (now.duration_since(p.since).as_secs_f32() / TAKES).min(1.);
        (p.from - p.at) * (1. - ease_out_quint()(t))
    };
    let (offset, moving) = window.with_element_state(id, |was: Option<Place>, _| {
        let place = match was {
            Some(p) if p.at == at && p.window == room => p,
            // From where it is on the screen at this moment.
            Some(p) if p.window == room => Place { from: p.at + left(&p), at, since: now, window: room },
            _ => Place { from: at, at, since: now, window: room },
        };
        let moving = place.from != at && now.duration_since(place.since).as_secs_f32() < TAKES;
        ((left(&place), moving), place)
    });
    if moving {
        window.request_animation_frame();
    }
    offset
}

struct Glide {
    key: ElementId,
    el: Option<AnyElement>,
}

/// Where it stands, from where it comes and since when.
#[derive(Clone, Copy)]
struct Place {
    at: Point<Pixels>,
    from: Point<Pixels>,
    since: Instant,
    window: Size<Pixels>,
}

impl Element for Glide {
    type RequestLayoutState = AnyElement;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.key.clone())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, AnyElement) {
        let mut el = self.el.take().expect("laid out once");
        (el.request_layout(window, cx), el)
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        el: &mut AnyElement,
        window: &mut Window,
        cx: &mut App,
    ) {
        // Scrolling, and a parent that glides itself, are no moves of its own.
        let at = bounds.origin - window.element_offset();
        let offset = slide(id.expect("has a key"), at, window);
        window.with_element_offset(offset, |window| el.prepaint(window, cx));
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        el: &mut AnyElement,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        el.paint(window, cx);
    }
}

/// A card with a title.
pub fn card(title: impl Into<SharedString>, i: IconName, cx: &App) -> Div {
    let k = skin(cx);
    v_flex().flex_none().p_4().gap_3().rounded(px(20.)).bg(k.surface).child(
        h_flex()
            .gap_2()
            .text_color(k.muted)
            .child(icon(i).size(rems(1.)))
            .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(k.text).child(title.into())),
    )
}

/// A setting: its name, what it does, and something to change it with.
pub fn row(
    i: IconName,
    name: impl Into<SharedString>,
    help: impl Into<SharedString>,
    control: impl IntoElement,
    cx: &App,
) -> Div {
    let k = skin(cx);
    let (name, help) = (name.into(), help.into());
    // Below each other where there is no room for both.
    h_flex()
        .w_full()
        .min_h(rems(2.4))
        .gap_x_4()
        .gap_y_1()
        .flex_wrap()
        .justify_between()
        .child(
            h_flex()
                .gap_3()
                .flex_1()
                .min_w(rems(10.5))
                .child(icon(i).size(rems(1.05)).text_color(k.muted))
                .child(
                    v_flex()
                        .min_w_0()
                        .flex_1()
                        .child(div().text_sm().child(name))
                        .when(!help.is_empty(), |d| d.child(div().text_xs().text_color(k.muted).child(help))),
                ),
        )
        .child(div().flex_none().max_w_full().child(control))
}

pub fn switch(id: &'static str, on: bool, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Switch {
    Switch::new(id).checked(on).on_click(move |v, w, cx| f(*v, w, cx))
}

/// Puts a setting back. Its place is there all the time, so that nothing moves when it comes.
pub fn reset(id: &'static str, shown: bool, cx: &App, f: impl Fn(&mut Window, &mut App) + 'static) -> Div {
    let k = skin(cx);
    div().size(rems(1.6)).flex_none().when(shown, |d| {
        let name = SharedString::from(format!("reset-{id}"));
        let el = div()
            .id(name.clone())
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(k.raised)
            .text_color(k.muted)
            .cursor_pointer()
            .hover(|d| d.text_color(k.text))
            .child(icon(IconName::RotateCcw).size(rems(0.85)))
            .tip("Reset")
            .on_click(move |_, w, cx| f(w, cx))
            .test_support();
        d.child(animate(name, 200, el, cx, |d, t| d.opacity(t)))
    })
}

/// A small coloured label.
pub fn chip(i: Option<IconName>, text: impl Into<SharedString>, color: Hsla) -> Div {
    h_flex()
        .flex_none()
        .gap_1()
        .px_2()
        .py(px(2.))
        .rounded_full()
        .bg(color.opacity(0.16))
        .text_color(color)
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .children(i.map(|i| icon(i).size(rems(0.8))))
        .child(text.into())
}

pub fn ms(v: f32) -> String {
    if v < 10. { format!("{v:.1}") } else { format!("{v:.0}") }
}
