//! Shared imports and small building blocks.

pub use crate::theme::skin;
pub use gpui_kit::assets::IconName;
pub use gpui_kit::component::button::{Button, ButtonVariants as _};
pub use gpui_kit::component::input::{Input, InputEvent, InputState};
pub use gpui_kit::component::scroll::ScrollableElement as _;
pub use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
pub use gpui_kit::component::switch::Switch;
pub use gpui_kit::component::{Icon, Sizable as _, WindowExt as _, h_flex, v_flex};
pub use gpui_kit::prelude::*;
pub use gpui_kit::*;
pub use std::rc::Rc;
pub use std::time::Duration;

use std::cell::RefCell;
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
    let spots = Spots::default();
    let options: Vec<_> = options.into_iter().collect();
    let now = options.iter().position(|o| o.0 == current);
    let all: Vec<_> = options
        .into_iter()
        .enumerate()
        .map(|(i, (v, face, label))| {
            let (on, active) = (on.clone(), now == Some(i));
            let el = h_flex()
                .id((id, i))
                .gap_1p5()
                .px_3()
                .py(px(4.))
                .rounded_full()
                .text_sm()
                // The same for all of them, or the others would move aside for a bolder one.
                .font_weight(FontWeight::MEDIUM)
                .cursor_pointer()
                .when(!active, |d| d.hover(|d| d.text_color(k.text)))
                .child(spots.at(i))
                .children(face.map(|i| icon(i).size(rems(0.95))))
                .child(label)
                .on_click(move |_, w, cx| on(v.clone(), w, cx))
                .test_support();
            turn(("face", i), active, el, cx, move |d, t| d.text_color(mix(k.muted, k.on_accent, t)))
        })
        .collect();
    h_flex()
        .flex_none()
        .p(px(3.))
        .gap(px(2.))
        .rounded_full()
        .bg(k.raised)
        .child(spots.mark(id, now, k.accent, cx))
        .children(all)
}

/// There to see, but not to click.
pub fn resting(off: bool, el: impl IntoElement) -> Div {
    div()
        .child(div().when(off, |d| d.opacity(0.4)).child(el))
        .when(off, |d| d.child(div().absolute().inset_0().occlude()))
}

pub fn mix(a: Hsla, b: Hsla, t: f32) -> Hsla {
    let (a, b) = (Rgba::from(a), Rgba::from(b));
    let m = |a: f32, b: f32| a + (b - a) * t;
    Rgba { r: m(a.r, b.r), g: m(a.g, b.g), b: m(a.b, b.b), a: m(a.a, b.a) }.into()
}

/// The window coming and going.
#[derive(Clone, Copy, Default)]
pub struct Scene {
    /// How often it was opened: what it shows comes in anew each time.
    pub opened: u32,
    /// It is hidden, and shows nothing.
    pub away: bool,
}
impl Global for Scene {}

pub fn scene(cx: &App) -> Scene {
    cx.try_global().copied().unwrap_or_default()
}

/// How long it takes to get to another place, size or state, in seconds. One for all, so that
/// what grows and what makes room for it stay together.
const TAKES: f32 = 0.32;

/// How much of the way is left, 1 to 0, and whether it still moves.
fn left(since: Instant) -> (f32, bool) {
    let t = since.elapsed().as_secs_f32() / TAKES;
    (1. - ease_out_quint()(t.min(1.)), t < 1.)
}

/// Where each of a few choices is, so that one mark can move from one to the next.
#[derive(Clone, Default)]
pub struct Spots(Rc<RefCell<Vec<Bounds<Pixels>>>>);

impl Spots {
    /// Goes into choice `i`, and only notes where that is.
    pub fn at(&self, i: usize) -> impl IntoElement + use<> {
        let all = self.0.clone();
        let note = move |b: Bounds<Pixels>, _: &mut Window, _: &mut App| {
            let mut all = all.borrow_mut();
            if all.len() <= i {
                all.resize(i + 1, Bounds::default());
            }
            all[i] = b;
        };
        canvas(note, |_, _, _, _| ()).absolute().inset_0()
    }

    /// The mark on choice `on`. It goes before the choices, into what holds them all.
    pub fn mark(&self, id: impl Into<SharedString>, on: Option<usize>, color: Hsla, cx: &App) -> Mark {
        Mark {
            key: SharedString::from(format!("mark-{}", id.into())).into(),
            spots: self.0.clone(),
            on,
            color,
            edge: None,
            back: None,
            round: px(999.),
            motion: crate::hub::look(cx).animations,
        }
    }
}

pub struct Mark {
    key: ElementId,
    spots: Rc<RefCell<Vec<Bounds<Pixels>>>>,
    on: Option<usize>,
    color: Hsla,
    edge: Option<Hsla>,
    back: Option<Hsla>,
    round: Pixels,
    motion: bool,
}

impl Mark {
    /// A line around it.
    pub fn edge(mut self, c: Hsla) -> Self {
        self.edge = Some(c);
        self
    }

    /// What is below every choice. Theirs would hide the mark on its way.
    pub fn back(mut self, c: Hsla) -> Self {
        self.back = Some(c);
        self
    }

    pub fn round(mut self, r: Pixels) -> Self {
        self.round = r;
        self
    }
}

/// From where a mark comes and where it goes, inside what holds the choices.
#[derive(Clone, Copy)]
struct Way {
    from: Bounds<Pixels>,
    to: Bounds<Pixels>,
    since: Instant,
    /// Which choice, and how large all of it was: in a window of another size nothing glides.
    of: (usize, Size<Pixels>),
}

impl Way {
    fn now(&self) -> (Bounds<Pixels>, bool) {
        let (l, moving) = left(self.since);
        let on = |a: Pixels, b: Pixels| b + (a - b) * l;
        let (a, b) = (self.from, self.to);
        let at = point(on(a.origin.x, b.origin.x), on(a.origin.y, b.origin.y));
        let size = size(on(a.size.width, b.size.width), on(a.size.height, b.size.height));
        (Bounds::new(at, size), moving && a != b)
    }
}

impl Element for Mark {
    type RequestLayoutState = ();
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
    ) -> (LayoutId, ()) {
        let mut style = Style { position: Position::Absolute, ..Default::default() };
        style.inset = Edges::all(px(0.).into());
        (window.request_layout(style, None, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut Window,
        _: &mut App,
    ) {
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        _: &mut App,
    ) {
        let spots = self.spots.borrow();
        let round = |b: &Bounds<Pixels>| self.round.min(b.size.height / 2.);
        if let Some(back) = self.back {
            for b in spots.iter() {
                window.paint_quad(fill(*b, back).corner_radii(round(b)));
            }
        }
        let to = self.on.and_then(|i| {
            let b = spots.get(i)?;
            Some((Bounds::new(b.origin - bounds.origin, b.size), (i, bounds.size)))
        });
        let motion = self.motion;
        let now = window.with_element_state(id.expect("has a key"), |was: Option<Option<Way>>, _| {
            let way = to.map(|(to, of)| match was.flatten() {
                // Another choice, or the same one that is elsewhere now while on the way.
                Some(w) if motion && w.of.1 == of.1 && w.to != to => {
                    Way { from: w.now().0, to, since: Instant::now(), of }
                }
                Some(w) if motion && w.of == of => w,
                _ => Way { from: to, to, since: Instant::now(), of },
            });
            (way.map(|w| w.now()), way)
        });
        let Some((at, moving)) = now else { return };
        if moving {
            window.request_animation_frame();
        }
        let at = Bounds::new(at.origin + bounds.origin, at.size);
        let q = fill(at, self.color).corner_radii(round(&at));
        window.paint_quad(match self.edge {
            Some(c) => q.border_widths(px(2.)).border_color(c),
            None => q,
        });
    }
}

/// Goes from off to on and back instead of jumping: `f` gets the element, and 0 for off to 1
/// for on. The first time it is what it is at once.
pub fn turn<E: IntoElement + 'static>(
    key: impl Into<ElementId>,
    on: bool,
    el: E,
    cx: &App,
    f: impl Fn(E, f32) -> E + 'static,
) -> AnyElement {
    let motion = crate::hub::look(cx).animations;
    Turn { key: key.into(), to: on as u8 as f32, el: Some(el), f: Box::new(f), motion }.into_any_element()
}

/// A bar that runs to its new length, a share of what it is in.
pub fn run(key: impl Into<ElementId>, to: f32, el: Div, cx: &App) -> AnyElement {
    let motion = crate::hub::look(cx).animations;
    let f = Box::new(|d: Div, t: f32| d.w(relative(t)));
    Turn { key: key.into(), to, el: Some(el), f, motion }.into_any_element()
}

struct Turn<E> {
    key: ElementId,
    to: f32,
    el: Option<E>,
    #[allow(clippy::type_complexity)]
    f: Box<dyn Fn(E, f32) -> E>,
    motion: bool,
}

/// From where to where, and since when.
#[derive(Clone, Copy)]
pub struct Going {
    from: f32,
    to: f32,
    since: Instant,
}

impl Going {
    pub fn at(to: f32) -> Self {
        Self { from: to, to, since: Instant::now() }
    }

    pub fn now(&self) -> (f32, bool) {
        let (l, moving) = left(self.since);
        (self.to + (self.from - self.to) * l, moving && self.from != self.to)
    }

    pub fn towards(self, to: f32) -> Self {
        if self.to == to { self } else { Self { from: self.now().0, to, since: Instant::now() } }
    }
}

impl<E: IntoElement + 'static> Element for Turn<E> {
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
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, AnyElement) {
        let (to, motion) = (self.to, self.motion);
        let (v, moving) = window.with_element_state(id.expect("has a key"), |was: Option<Going>, _| {
            let g = was.filter(|_| motion).map_or(Going::at(to), |g| g.towards(to));
            (g.now(), g)
        });
        if moving {
            window.request_animation_frame();
        }
        let mut el = (self.f)(self.el.take().expect("laid out once"), v).into_any_element();
        (el.request_layout(window, cx), el)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        el: &mut AnyElement,
        window: &mut Window,
        cx: &mut App,
    ) {
        el.prepaint(window, cx);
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

/// The same for something drawn anew for every step, from 0 to 1.
pub fn drawn<E: IntoElement + 'static>(
    key: impl Into<ElementId>,
    millis: u64,
    cx: &App,
    f: impl Fn(f32) -> E + 'static,
) -> AnyElement {
    if !crate::hub::look(cx).animations {
        return f(1.).into_any_element();
    }
    let a = Animation::new(Duration::from_millis(millis)).with_easing(ease_out_quint());
    div().size_full().with_animation(key, a, move |d, t| d.child(f(t))).into_any_element()
}

/// Content that rises into place when `key` changes.
pub fn reveal(key: impl Into<ElementId>, el: Div, cx: &App) -> AnyElement {
    arrive(key, el, 0., point(px(0.), px(14.)), cx)
}

/// Fades in and moves into place from `by` beside it, after `wait` seconds. One after another
/// that is a wave.
pub fn arrive(key: impl Into<ElementId>, el: Div, wait: f32, by: Point<Pixels>, cx: &App) -> AnyElement {
    if !crate::hub::look(cx).animations {
        return el.into_any_element();
    }
    Arrive { key: key.into(), el: Some(el), wait, by }.into_any_element()
}

struct Arrive {
    key: ElementId,
    el: Option<Div>,
    wait: f32,
    by: Point<Pixels>,
}

impl Element for Arrive {
    type RequestLayoutState = (AnyElement, f32);
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.key.clone())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, (AnyElement, f32)) {
        const PLAYS: f32 = 0.44;
        let wait = self.wait;
        let t = window.with_element_state(id.expect("has a key"), |was: Option<(Instant, f32)>, _| {
            // How long it waits is settled when it comes.
            let (since, wait) = was.unwrap_or_else(|| (Instant::now(), wait));
            (((since.elapsed().as_secs_f32() - wait) / PLAYS).clamp(0., 1.), (since, wait))
        });
        if t < 1. {
            window.request_animation_frame();
        }
        let t = ease_out_quint()(t);
        let mut el = self.el.take().expect("laid out once").opacity(t).into_any_element();
        (el.request_layout(window, cx), (el, 1. - t))
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (el, left): &mut (AnyElement, f32),
        window: &mut Window,
        cx: &mut App,
    ) {
        // Not a move in the layout, or what glides inside would follow it a second time.
        window.with_element_offset(self.by * *left, |window| el.prepaint(window, cx));
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (el, _): &mut (AnyElement, f32),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        el.paint(window, cx);
    }
}

/// Goes to its new place instead of jumping there, when things above or before it come and go.
pub fn glide(key: impl Into<ElementId>, el: impl IntoElement, cx: &App) -> AnyElement {
    if !crate::hub::look(cx).animations {
        return el.into_any_element();
    }
    Glide { key: key.into(), el: Some(el.into_any_element()) }.into_any_element()
}

/// Cards below each other, or in columns where there is room: each goes to the shortest one.
/// They come in one after another, make room for new ones, and close the gap of those that leave.
pub struct Shelves {
    columns: usize,
    /// How wide all of it is.
    wide: Pixels,
    animations: bool,
    /// On a page that just opened: how long the first one waits, in seconds.
    fresh: Option<f32>,
    all: Vec<Shelf>,
}

struct Shelf {
    /// It glides to a new place, and there is only one of it.
    key: &'static str,
    /// Over how many columns.
    span: usize,
    el: AnyElement,
}

pub fn shelves(columns: usize, wide: Pixels, fresh: Option<f32>, cx: &App) -> Shelves {
    Shelves { columns, wide, animations: crate::hub::look(cx).animations, fresh, all: vec![] }
}

impl Shelves {
    pub fn put(self, key: &'static str, el: impl IntoElement) -> Self {
        self.add(key, 1, el)
    }

    pub fn across(self, key: &'static str, el: impl IntoElement) -> Self {
        self.add(key, usize::MAX, el)
    }

    /// Over two columns, also where there are three.
    pub fn double(self, key: &'static str, el: impl IntoElement) -> Self {
        self.add(key, 2, el)
    }

    pub fn columns(mut self, n: usize) -> Self {
        self.columns = n;
        self
    }

    fn add(mut self, key: &'static str, span: usize, el: impl IntoElement) -> Self {
        let wait = self.fresh.map_or(0., |first| first + self.all.len().min(12) as f32 * 0.045);
        // On its own it would be as wide as what is in it.
        let el = div().w_full().child(el);
        let el = match self.animations {
            true => Arrive {
                key: SharedString::from(format!("in-{key}")).into(),
                el: Some(el),
                wait,
                by: point(px(0.), px(18.)),
            }
            .into_any_element(),
            false => el.into_any_element(),
        };
        self.all.push(Shelf { key, span, el });
        self
    }
}

impl IntoElement for Shelves {
    type Element = AnyElement;

    fn into_element(self) -> AnyElement {
        Columns(self).into_any_element()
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
                let span = s.span.min(*columns);
                let w = narrow * span as f32 + gap * (span - 1) as f32;
                let room = size(AvailableSpace::Definite(w), AvailableSpace::MinContent);
                let el = std::mem::replace(&mut s.el, Empty.into_any_element());
                s.el = div().w(w).child(el).into_any_element();
                let high = s.el.layout_as_root(room, window, cx).height;
                // Where it can go highest up.
                let top = |c: usize| ends[c..c + span].iter().copied().fold(px(0.), Pixels::max);
                let column = (0..=*columns - span)
                    .min_by(|a, b| f32::from(top(*a)).total_cmp(&f32::from(top(*b))))
                    .unwrap_or(0);
                let y = top(column);
                ends[column..column + span].fill(y + high + gap);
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
            let away = match self.0.animations {
                true => window.with_global_id(s.key.into(), |id, window| slide(id, *spot, window)),
                false => Point::default(),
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
    let (now, room) = (Instant::now(), window.viewport_size());
    let left = |p: &Place| (p.from - p.at) * left(p.since).0;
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

/// A card with a title. When what is in it needs more or less room, it grows or shrinks to that.
pub fn card(title: impl Into<SharedString>, i: IconName, cx: &App) -> Card {
    let k = skin(cx);
    let title = title.into();
    let el =
        v_flex().flex_none().p_4().gap_3().child(
            h_flex().gap_2().text_color(k.muted).child(icon(i).size(rems(1.))).child(
                div().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(k.text).child(title.clone()),
            ),
        );
    Card { key: title, el, back: k.surface, motion: crate::hub::look(cx).animations }
}

pub struct Card {
    key: SharedString,
    el: Div,
    back: Hsla,
    motion: bool,
}

impl Styled for Card {
    fn style(&mut self) -> &mut StyleRefinement {
        self.el.style()
    }
}

impl ParentElement for Card {
    fn extend(&mut self, all: impl IntoIterator<Item = AnyElement>) {
        self.el.extend(all);
    }
}

impl IntoElement for Card {
    type Element = Unfold;
    fn into_element(self) -> Unfold {
        Unfold { key: self.key, el: Some(self.el.into_any_element()), back: self.back, motion: self.motion }
    }
}

/// In the layout it has its new height at once, so what is below it glides there. It is drawn
/// as high as it is on its way, for just as long.
pub struct Unfold {
    key: SharedString,
    el: Option<AnyElement>,
    back: Hsla,
    motion: bool,
}

impl Element for Unfold {
    type RequestLayoutState = AnyElement;
    /// What is drawn of it, and whether that is not all.
    type PrepaintState = (Bounds<Pixels>, bool);

    fn id(&self) -> Option<ElementId> {
        Some(self.key.clone().into())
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
    ) -> (Bounds<Pixels>, bool) {
        let (to, motion) = (f32::from(bounds.size.height), self.motion);
        // In a window of another width the words wrap elsewhere, which is no change of its own.
        let wide = bounds.size.width;
        let state = |was: Option<(Going, Pixels)>, _: &mut Window| {
            let g = was.filter(|w| motion && w.1 == wide).map_or(Going::at(to), |w| w.0.towards(to));
            (g.now(), (g, wide))
        };
        let (high, moving) = window.with_element_state(id.expect("has a key"), state);
        let shown = Bounds::new(bounds.origin, size(wide, px(high)));
        if moving {
            window.request_animation_frame();
            let mask = Some(ContentMask { bounds: shown });
            window.with_content_mask(mask, |window| el.prepaint(window, cx));
        } else {
            el.prepaint(window, cx);
        }
        (shown, moving)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        el: &mut AnyElement,
        (shown, moving): &mut (Bounds<Pixels>, bool),
        window: &mut Window,
        cx: &mut App,
    ) {
        window.paint_quad(fill(*shown, self.back).corner_radii(px(20.)));
        let mask = moving.then_some(ContentMask { bounds: *shown });
        window.with_content_mask(mask, |window| el.paint(window, cx));
    }
}

/// A setting: its name, what it does, and something to change it with.
pub fn row(
    i: IconName,
    name: impl Into<SharedString>,
    help: impl Into<SharedString>,
    control: impl IntoElement,
    cx: &App,
) -> AnyElement {
    let k = skin(cx);
    let (name, help) = (name.into(), help.into());
    let key = name.clone();
    // Below each other where there is no room for both.
    let el = h_flex()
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
        .child(div().flex_none().max_w_full().child(control));
    // One that comes makes the others move aside.
    let el = reveal("in", el, cx);
    glide(key, el, cx)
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

/// How tall `battery` is, in rems.
const CELL: f32 = 0.72;

/// A small battery, as full as the real one, and how full that is in words.
pub fn battery(percent: u8, charging: bool, cx: &App) -> Div {
    let k = skin(cx);
    let color = match percent {
        _ if charging => k.good,
        0..=15 => k.bad,
        16..=30 => k.warn,
        _ => k.text,
    };
    let wide = CELL * 1.9;
    let inside = div().h_full().rounded(px(1.5)).w(relative(percent.clamp(6, 100) as f32 / 100.)).bg(color);
    let shape = h_flex()
        .gap(px(1.))
        .child(
            div()
                .w(rems(wide))
                .h(rems(CELL))
                .p(px(1.5))
                .rounded(px(4.))
                .border_1()
                .border_color(k.muted)
                .child(inside),
        )
        .child(div().w(px(1.5)).h(rems(CELL * 0.4)).rounded_r(px(1.)).bg(k.muted));
    h_flex()
        .flex_none()
        .gap_1()
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .when(charging, |d| d.child(icon(IconName::Zap).size(rems(0.7)).text_color(k.good)))
        .child(shape)
        .child(format!("{percent}%"))
}

pub fn ms(v: f32) -> String {
    if v < 10. { format!("{v:.1}") } else { format!("{v:.0}") }
}
