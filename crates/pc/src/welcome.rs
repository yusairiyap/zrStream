//! The first start: choose what to do, get the app on the phone, connect. Three steps.

use crate::hub::{self, MODES, Mode, config, edit, edit_look, hub, kind_icon, look, their};
use crate::shell::{Shell, logo, qr_code};
use crate::ui::*;
use zrstream_core::model::Level;

/// The phone's camera opens this, and the browser there downloads the app.
const APK: &str = "https://github.com/yusairiyap/zrStream/releases/latest/download/zrStream.apk";

impl Shell {
    /// Connected from the other side meanwhile: there is nothing left to look for.
    pub fn move_on(&mut self, cx: &mut Context<Self>) {
        if !look(cx).seen_welcome && self.step < 2 && hub(cx).read(cx).link().is_some() {
            self.step = 2;
        }
        let show = !look(cx).seen_welcome && self.step == 0;
        self.stage.update(cx, |s, cx| {
            if show != s.show {
                s.show = show;
                cx.notify();
            }
        });
    }

    pub fn welcome(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let k = skin(cx);
        let step = self.step;
        let dots = h_flex().gap_1p5().children((0..3).map(|i| {
            let on = i <= step;
            div().h(px(8.)).w(px(if i == step { 28. } else { 8. })).rounded_full().bg(if on {
                k.accent
            } else {
                k.border
            })
        }));
        let (title, text) = match step {
            0 => (
                "Your devices, one sound",
                "Hear this computer on a phone or tablet, or speak into it. What first?",
            ),
            1 => (
                "Now the other device",
                "Two scans with the camera of a phone or tablet, and you are connected.",
            ),
            _ => ("It works", "How much would you like to see? Basic is enough for most."),
        };
        let body = match step {
            0 => self.wishes(cx).into_any_element(),
            1 => self.find_phone(cx).into_any_element(),
            _ => self.amounts(cx).into_any_element(),
        };
        let next = match step {
            0 => Some("Next"),
            1 => None,
            _ => Some("Done"),
        };
        v_flex().id("welcome").size_full().overflow_y_scroll().items_center().px_6().pb_6().child(
            v_flex()
                .w_full()
                .max_w(rems(56.))
                .my_auto()
                .gap_4()
                .child(
                    h_flex().justify_between().child(dots).child(
                        Button::new("skip")
                            .ghost()
                            .small()
                            .label(if step < 2 { "Skip" } else { "" })
                            .on_click(|_, _, cx| edit_look(cx, |l| l.seen_welcome = true)),
                    ),
                )
                .child(reveal(
                    ("step", step),
                    v_flex()
                        .gap_4()
                        .child(
                            v_flex()
                                .gap_1()
                                .child(
                                    div()
                                        .text_size(rems(2.1))
                                        .line_height(rems(2.6))
                                        .font_weight(FontWeight::BOLD)
                                        .child(title),
                                )
                                .child(div().text_color(k.muted).child(text)),
                        )
                        .child(body),
                    cx,
                ))
                .child(
                    h_flex()
                        .justify_between()
                        .child(
                            Button::new("back")
                                .ghost()
                                .icon(icon(IconName::ArrowLeft))
                                .label("Back")
                                .when(step != 1, |b| b.invisible())
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.step = 0;
                                    this.move_on(cx);
                                    cx.notify();
                                })),
                        )
                        .when_some(next, |d, label| {
                            d.child(
                                Button::new("next")
                                    .primary()
                                    .large()
                                    .rounded(px(24.))
                                    .min_w(rems(9.))
                                    .icon(icon(if step == 0 {
                                        IconName::ArrowRight
                                    } else {
                                        IconName::Check
                                    }))
                                    .label(label)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if this.step == 0 {
                                            this.step = 1;
                                            this.move_on(cx);
                                            cx.notify();
                                        } else {
                                            cx.defer(|cx| edit_look(cx, |l| l.seen_welcome = true));
                                        }
                                    })),
                            )
                        }),
                ),
        )
    }

    fn wishes(&self, cx: &App) -> Div {
        let k = skin(cx);
        let now = look(cx).mode;
        v_flex()
            .gap_4()
            .child(v_flex().p_5().rounded(px(26.)).bg(k.surface.opacity(0.6)).child(self.stage.clone()))
            .child(h_flex().gap_2().flex_wrap().items_stretch().children(
                MODES.into_iter().filter(|m| *m != Mode::Talk).map(|m| {
                    choice(m.name(), Some(m.icon()), m.name(), their(m.line(), cx), m == now, cx)
                        .on_click(move |_, _, cx| hub::choose(m, cx))
                        .test_support()
                }),
            ))
    }

    fn find_phone(&self, cx: &App) -> Div {
        let k = skin(cx);
        let h = hub(cx).read(cx);
        let here: Vec<_> = h.snap.devices.iter().filter(|d| d.online).cloned().collect();
        let calling = h.snap.calling.clone();
        let get = qrcode::QrCode::with_error_correction_level(APK, qrcode::EcLevel::L).ok();
        let scan = |n: &'static str, title: &'static str, text: &'static str, q: Option<&qrcode::QrCode>| {
            v_flex()
                .flex_1()
                .min_w(rems(15.))
                .p_5()
                .gap_3()
                .items_center()
                .rounded(px(26.))
                .bg(k.surface)
                .child(
                    h_flex()
                        .gap_2()
                        .child(
                            div()
                                .size(rems(1.7))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_full()
                                .bg(k.accent)
                                .text_color(k.on_accent)
                                .font_weight(FontWeight::BOLD)
                                .child(n),
                        )
                        .child(div().text_lg().font_weight(FontWeight::BOLD).child(title)),
                )
                .children(q.map(qr_code))
                .child(div().text_sm().text_center().text_color(k.muted).child(text))
        };
        v_flex()
            .gap_3()
            .child(
                h_flex()
                    .gap_3()
                    .flex_wrap()
                    .items_stretch()
                    .child(scan(
                        "1",
                        "Get the app",
                        "It downloads by itself. Say yes when Android asks whether to install it.",
                        get.as_ref(),
                    ))
                    .child(scan(
                        "2",
                        "Connect",
                        "Open zrStream there and tap Scan code. On the same Wi-Fi it also shows up below.",
                        self.qr.as_ref().map(|q| &q.1),
                    )),
            )
            .child(h_flex().p_4().gap_3().flex_wrap().rounded(px(22.)).bg(k.surface).map(|d| {
                match calling {
                    Some(c) => d
                        .child(icon(IconName::Radar).size(rems(1.4)).text_color(k.accent))
                        .child(div().flex_1().min_w_0().child(format!("{} {}…", c.step, c.name)))
                        .children(c.code.map(|c| {
                            div().text_2xl().font_weight(FontWeight::BOLD).text_color(k.accent).child(c)
                        })),
                    None if here.is_empty() => {
                        d.child(icon(IconName::Radar).size(rems(1.4)).text_color(k.accent)).child(
                            div().flex_1().min_w_0().text_sm().text_color(k.muted).child(if cfg!(windows) {
                                "Looking for other devices… If Windows asks about its firewall, choose Allow."
                            } else {
                                "Looking for other devices…"
                            }),
                        )
                    }
                    None => d.children(here.into_iter().map(|p| {
                        Button::new(SharedString::from(format!("here-{}", p.id)))
                            .primary()
                            .large()
                            .rounded(px(24.))
                            .icon(icon(kind_icon(p.kind, p.laptop)))
                            .label(format!("Connect to {}", p.name))
                            .on_click(move |_, _, cx| hub::connect(p.id.clone(), cx))
                    })),
                }
            }))
    }

    fn amounts(&self, cx: &App) -> Div {
        let now = config(cx).level;
        let k = skin(cx);
        v_flex()
            .gap_4()
            .child(v_flex().p_5().rounded(px(26.)).bg(k.surface.opacity(0.6)).child(self.stage.clone()))
            .child(
                h_flex().gap_2().flex_wrap().items_stretch().children(
                    [
                        (Level::Basic, IconName::Leaf, "Basic", "Pick a preset, press play"),
                        (
                            Level::More,
                            IconName::SlidersHorizontal,
                            "More",
                            "Equaliser, delay, bitrate, live numbers",
                        ),
                        (Level::Power, IconName::Zap, "Power", "Every knob there is"),
                    ]
                    .map(|(l, i, name, line)| {
                        choice(name, Some(i), name, line, l == now, cx)
                            .on_click(move |_, _, cx| edit(cx, |c| c.level = l))
                            .test_support()
                    }),
                ),
            )
            .child(h_flex().justify_center().child(logo(2.4, cx)))
    }
}

/// A big thing to pick.
fn choice(
    id: &'static str,
    i: Option<IconName>,
    name: impl Into<SharedString>,
    line: impl Into<SharedString>,
    on: bool,
    cx: &App,
) -> Stateful<Div> {
    let k = skin(cx);
    v_flex()
        .id(id)
        .flex_1()
        .min_w(rems(9.))
        .p_4()
        .gap_1()
        .rounded(px(22.))
        .cursor_pointer()
        .bg(if on { k.accent } else { k.surface })
        .text_color(if on { k.on_accent } else { k.text })
        .hover(|d| if on { d } else { d.bg(k.raised) })
        .children(i.map(|i| icon(i).size(rems(1.5))))
        .child(div().pt_1().font_weight(FontWeight::BOLD).child(name.into()))
        .child(div().text_sm().opacity(0.85).child(line.into()))
}
