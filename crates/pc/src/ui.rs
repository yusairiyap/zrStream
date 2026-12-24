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

/// Pick one of a few options.
pub fn segmented<T: Clone + PartialEq + 'static>(
    id: &'static str,
    options: impl IntoIterator<Item = (T, SharedString)>,
    current: T,
    cx: &App,
    on: impl Fn(T, &mut Window, &mut App) + 'static,
) -> Div {
    let k = skin(cx);
    let on = Rc::new(on);
    h_flex().flex_none().p(px(3.)).gap(px(2.)).rounded_full().bg(k.raised).children(
        options.into_iter().enumerate().map(move |(i, (v, label))| {
            let (on, active) = (on.clone(), v == current);
            let el = div()
                .id((id, i))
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
    name: impl Into<SharedString>,
    help: impl Into<SharedString>,
    control: impl IntoElement,
    cx: &App,
) -> Div {
    let k = skin(cx);
    let (name, help) = (name.into(), help.into());
    h_flex()
        .w_full()
        .min_h(rems(2.4))
        .gap_4()
        .justify_between()
        .child(
            v_flex()
                .min_w_0()
                .flex_1()
                .child(div().text_sm().child(name))
                .when(!help.is_empty(), |d| d.child(div().text_xs().text_color(k.muted).child(help))),
        )
        .child(div().flex_none().child(control))
}

pub fn switch(id: &'static str, on: bool, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Switch {
    Switch::new(id).checked(on).on_click(move |v, w, cx| f(*v, w, cx))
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
