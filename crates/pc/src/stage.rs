//! The picture in the middle: this computer, the other device, and the sound between them.

use crate::hub::{Hub, Mode, Visual, hub, kind_icon, look};
use crate::ui::*;
use std::f32::consts::{PI, TAU};
use zrstream_core::find::Road;
use zrstream_core::model::{Kind, Level};

const BANDS: usize = 28;

pub struct Stage {
    hub: Entity<Hub>,
    bands: [f32; BANDS],
    peaks: [f32; 2],
    time: f32,
    /// Made-up sound instead of real, to show what this is about.
    pub show: bool,
    _tick: Task<()>,
}

pub fn road(r: Road) -> (IconName, &'static str) {
    match r {
        Road::Adb => (IconName::Usb, "USB cable"),
        Road::Usb => (IconName::Usb, "USB network"),
        Road::Cable => (IconName::Cable, "Wired"),
        Road::Wifi => (IconName::Wifi, "Wi-Fi"),
        Road::Vpn => (IconName::Globe, "VPN or far away"),
    }
}

impl Stage {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let hub = hub(cx);
        cx.observe(&hub, |_, _, cx| cx.notify()).detach();
        // Thirty pictures a second while sound flows, none otherwise.
        let tick = cx.spawn(async move |this, cx| {
            loop {
                let Ok(moving) = this.update(cx, |s: &mut Stage, cx| s.step(cx)) else { break };
                let wait = if moving { 33 } else { 200 };
                cx.background_executor().timer(Duration::from_millis(wait)).await;
            }
        });
        Self { hub, bands: [0.; BANDS], peaks: [0.; 2], time: 0., show: false, _tick: tick }
    }

    fn step(&mut self, cx: &mut Context<Self>) -> bool {
        let h = self.hub.read(cx);
        let l = h.look.clone();
        if self.show {
            if l.animations {
                self.time += 0.033;
                cx.notify();
            }
            for (i, b) in self.bands.iter_mut().enumerate() {
                let x = i as f32 / BANDS as f32;
                let t = self.time;
                *b = (0.62 - 0.35 * x + 0.24 * (x * 19. + t * 2.3).sin() + 0.12 * (x * 47. - t * 3.1).cos())
                    .clamp(0.08, 0.95);
            }
            return l.animations;
        }
        let Some(link) = h.link() else {
            let moving = h.snap.calling.is_some() && l.animations;
            if moving {
                self.time += 0.033;
                cx.notify();
            }
            self.bands = [0.; BANDS];
            return moving;
        };
        let mut new = [0.; BANDS];
        self.peaks = h.engine.meters(&link.peer, &mut new);
        // Up at once, down slowly, as the eye likes it.
        for (b, n) in self.bands.iter_mut().zip(new) {
            *b = if n > *b { *b + (n - *b) * 0.7 } else { (*b - 0.045).max(n) };
        }
        self.time += 0.033;
        let on = l.animations && l.visual != Visual::Calm;
        if on {
            cx.notify();
        }
        on
    }
}

/// Bars, dots or a wave inside a screen.
fn screen(bands: [f32; BANDS], v: Visual, time: f32, color: Hsla, faint: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
            let step = w / BANDS as f32;
            for (i, v0) in bands.iter().enumerate() {
                let x = b.left() + px(i as f32 * step + step * 0.18);
                let wide = px(step * 0.64);
                match v {
                    Visual::Dots => {
                        let dots = 9;
                        for d in 0..dots {
                            let on = d as f32 / (dots as f32) < *v0;
                            let side = (step * 0.5).min(h / dots as f32 * 0.62);
                            let y = b.bottom() - px((d as f32 + 0.8) * h / dots as f32);
                            let at = Bounds::new(point(x, y), size(px(side), px(side)));
                            let c =
                                if on { color.opacity(0.45 + 0.55 * d as f32 / dots as f32) } else { faint };
                            window.paint_quad(fill(at, c).corner_radii(px(side / 2.)));
                        }
                    }
                    Visual::Waves => {
                        let tall = (h * (0.05 + 0.9 * v0)).max(3.);
                        let y = b.center().y - px(tall / 2.);
                        let at = Bounds::new(point(x, y), size(wide, px(tall)));
                        let sway = 0.75 + 0.25 * (time * 2. + i as f32 * 0.35).sin();
                        window.paint_quad(fill(at, color.opacity(sway)).corner_radii(wide / 2.));
                    }
                    _ => {
                        let tall = (h * (0.02 + 0.96 * v0)).max(3.);
                        let at = Bounds::new(point(x, b.bottom() - px(tall)), size(wide, px(tall)));
                        window.paint_quad(fill(at, color).corner_radii(px(3.)));
                    }
                }
            }
        },
    )
    .size_full()
}

/// Strands of sound on their way. `flow` 1 goes right, -1 left.
fn stream(level: f32, time: f32, flow: f32, color: Hsla, still: bool) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
            let mid = b.center().y;
            for s in 0..3 {
                let s = s as f32;
                let mut p =
                    PathBuilder::stroke(px(3.2 - s * 0.8)).with_style(PathStyle::Stroke(StrokeOptions {
                        line_width: 3.2 - s * 0.8,
                        line_cap: LineCap::Round,
                        ..Default::default()
                    }));
                const N: usize = 48;
                for i in 0..=N {
                    let t = i as f32 / N as f32;
                    let ends = (t * PI).sin().max(0.).powf(0.8);
                    let phase = t * (1.6 + s * 0.45) * TAU - flow * time * (3.2 + s * 0.9) + s * 1.3;
                    let high = if still { 0. } else { h * 0.42 * (0.12 + 0.88 * level) };
                    let y = phase.sin() * high * ends * (1. - s * 0.2);
                    let at = point(b.left() + px(t * w), mid + px(y));
                    if i == 0 { p.move_to(at) } else { p.line_to(at) }
                }
                if let Ok(path) = p.build() {
                    window.paint_path(path, color.opacity([1., 0.55, 0.3][s as usize]));
                }
            }
            // An arrow head of dots that travel along.
            if !still {
                for d in 0..4 {
                    let t = (time * 0.35 + d as f32 / 4.).fract();
                    let x = if flow > 0. { t } else { 1. - t };
                    let r = 3.5 * (t * PI).sin() + 0.5;
                    let at = point(b.left() + px(x * w - r), mid - px(r));
                    let q = Bounds::new(at, size(px(r * 2.), px(r * 2.)));
                    window.paint_quad(fill(q, color).corner_radii(px(r)));
                }
            }
        },
    )
    .size_full()
}

impl Render for Stage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let k = skin(cx);
        let l = look(cx).clone();
        // As big as the window has room for, beside the devices and above the rest.
        let room = window.viewport_size().map(|v| v / window.rem_size());
        let below = if crate::hub::level(cx) == Level::Basic { 36. } else { 45. };
        let grow = (1. + (room.height - below) / 13.).min((room.width - 40.) / 20.).clamp(1., 1.7);
        let big = |r: f32| rems(r * grow);
        let h = self.hub.read(cx);
        let link = h.link().cloned();
        let calling = h.snap.calling.clone();
        let me = h.snap.me.name.clone();
        let mode = link.as_ref().map_or(Some(l.mode), Mode::of);
        let way = mode.map(Mode::way).unwrap_or_default();
        let live = link.as_ref().is_some_and(|l| !l.paused) || self.show;
        let loud = self.bands.iter().sum::<f32>() / BANDS as f32;
        let level = if live { (loud * 1.5).min(1.) } else { 0. };
        let faint = k.muted.opacity(0.16);
        let bands = if live { self.bands } else { [0.; BANDS] };
        let out = way.give.is_some();
        let into = way.take.is_some();
        let color = if out { k.accent } else { k.incoming };
        let color = if live { color } else { k.muted.opacity(0.45) };
        let v = l.visual;

        // ---- the computer
        let pc = v_flex()
            .items_center()
            .gap_2()
            .child(
                v_flex()
                    .items_center()
                    .child(
                        div()
                            .w(big(14.5))
                            .h(big(9.2))
                            .p_3()
                            .rounded(px(16.))
                            .border_4()
                            .border_color(k.border)
                            .bg(k.well)
                            .child(screen(bands, v, self.time, color, faint)),
                    )
                    .child(div().w(big(2.6)).h(big(0.9)).bg(k.border))
                    .child(div().w(big(6.)).h(rems(0.4)).rounded_full().bg(k.border)),
            )
            .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).max_w(rems(14.)).truncate().child(me));

        // ---- the other one
        let (name, kind, os) = match (&link, &calling) {
            (Some(l), _) => (l.name.clone(), l.kind, l.os.clone()),
            (_, Some(c)) => (c.name.clone(), Kind::Phone, String::new()),
            _ => ("Your phone".into(), Kind::Phone, String::new()),
        };
        let there = link.is_some() || calling.is_some() || self.show;
        let (w, high) = match kind {
            Kind::Phone => (5.6, 10.6),
            Kind::Tablet => (12., 9.),
            Kind::Pc => (13., 8.6),
        };
        let other = v_flex()
            .items_center()
            .gap_2()
            .opacity(if there { 1. } else { 0.55 })
            .child(
                v_flex()
                    .w(big(w))
                    .h(big(high))
                    .p_2()
                    .gap_2()
                    .items_center()
                    .rounded(px(if kind == Kind::Phone { 22. } else { 16. }))
                    .border_4()
                    .border_color(k.border)
                    .bg(k.well)
                    .child(div().w(rems(1.4)).h(px(4.)).rounded_full().bg(k.border))
                    .child(if live {
                        div().flex_1().w_full().child(screen(bands, v, self.time, color, faint))
                    } else {
                        div()
                            .flex_1()
                            .w_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon(kind_icon(kind)).size(rems(2.)).text_color(k.muted.opacity(0.6)))
                    }),
            )
            .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).max_w(rems(12.)).truncate().child(
                if os.is_empty() || crate::hub::level(cx) == Level::Basic {
                    name.clone()
                } else {
                    format!("{name} · {os}")
                },
            ));

        // ---- between them
        let report = link.as_ref().and_then(|l| {
            let lane = l.take.as_ref().filter(|t| t.report.playing).or(l.give.as_ref())?;
            Some(lane.report)
        });
        let words = match (&link, &calling) {
            _ if self.show => String::new(),
            (Some(l), _) if l.paused => "Paused".to_owned(),
            (Some(l), _) if l.trouble.is_some() => l.trouble.clone().unwrap_or_default(),
            (Some(_), _) if mode.is_none() => "Connected. Choose what to do".into(),
            (Some(_), _) if report.is_some_and(|r| r.playing) => String::new(),
            (Some(_), _) => "Waiting for sound".into(),
            (None, Some(c)) => match &c.code {
                Some(_) => format!("{} on {name}", c.step),
                None => format!("{} {name}", c.step),
            },
            _ => "Pick a device, or scan the code with your phone".into(),
        };
        let delay = report.filter(|r| r.playing && r.delay_ms > 0. && live).map(|r| r.delay_ms);
        let good = |d: f32| {
            if d < 45. {
                k.good
            } else if d < 120. {
                k.warn
            } else {
                k.muted
            }
        };
        let still = !live && calling.is_none();
        let level = if calling.is_some() { 0.5 } else { level };
        let calm = v == Visual::Calm;
        let strands = |flow: f32, c: Hsla| {
            let c = if still { k.border } else { c };
            div().flex_1().min_h(rems(2.4)).w_full().child(stream(level, self.time, flow, c, still || calm))
        };
        let between = v_flex()
            .flex_1()
            .min_w(rems(9.))
            .h(big(12.5))
            .items_center()
            .justify_center()
            .gap_1()
            .when_some(delay, |d, ms_| {
                d.child(
                    h_flex()
                        .items_end()
                        .gap_1()
                        .child(
                            div()
                                .id("delay")
                                .text_size(rems(2.4))
                                .line_height(rems(2.4))
                                .font_weight(FontWeight::BOLD)
                                .text_color(good(ms_))
                                .child(ms(ms_))
                                .tip("From being made there to being heard here"),
                        )
                        .child(div().text_sm().pb_1().text_color(k.muted).child("ms delay")),
                )
            })
            .when_some(calling.as_ref().and_then(|c| c.code.clone()), |d, code| {
                d.child(
                    div().text_size(rems(2.2)).font_weight(FontWeight::BOLD).text_color(k.accent).child(code),
                )
                .child(div().text_xs().text_color(k.muted).child("The other screen shows the same code"))
            })
            .child(
                v_flex()
                    .w_full()
                    .flex_1()
                    .max_h(big(6.4))
                    .px_3()
                    .when(out || !into, |d| d.child(strands(1., k.accent)))
                    .when(into, |d| d.child(strands(-1., k.incoming))),
            )
            .when(!words.is_empty(), |d| {
                d.child(div().text_sm().text_center().text_color(k.muted).max_w(rems(18.)).child(words))
            })
            .when_some(link.as_ref(), |d, l| {
                let (i, text) = road(l.road);
                d.child(h_flex().gap_1p5().child(chip(Some(i), text, k.muted)).when(
                    l.inline && l.road != Road::Adb,
                    |d| {
                        d.child(div().id("inline").child(chip(None, "TCP", k.warn)).tip(
                            "UDP is blocked, so sound takes the slower way. \
                                     Allow zrStream in the firewall.",
                        ))
                    },
                ))
            });
        h_flex().w_full().justify_center().gap_2().child(pc).child(between).child(other)
    }
}
