//! The picture in the middle: this computer, the other device, and the sound between them.

use crate::hub::{Hub, Mode, Visual, hub, kind_icon, look};
use crate::ui::*;
use std::f32::consts::{PI, TAU};
use std::time::Instant;
use zrstream_core::engine::LinkView;
use zrstream_core::find::Road;
use zrstream_core::model::{Kind, Level, Power};
use zrstream_core::wire::Report;

const BANDS: usize = 28;

pub struct Stage {
    hub: Entity<Hub>,
    bands: [f32; BANDS],
    peaks: [f32; 2],
    time: f32,
    /// Made-up sound instead of real, to show what this is about.
    pub show: bool,
    /// How wide the picture may be, in rems.
    pub room: f32,
    /// How much the lines between the devices are there, 0 to 1.
    awake: f32,
    /// The delay as shown, on its way to the real one.
    ms: Option<f32>,
    /// For a picture that stands still: when sound was last there, and whether it says so.
    heard: Option<Instant>,
    sound: bool,
    _tick: Task<()>,
}

pub fn road(r: Road) -> (IconName, &'static str) {
    match r {
        Road::Adb => (IconName::Usb, "USB cable"),
        Road::Usb => (IconName::Usb, "USB network"),
        Road::Cable => (IconName::Cable, "Wired"),
        Road::Wifi => (IconName::Wifi, "Wi-Fi"),
        Road::Vpn => (IconName::Globe, "VPN or far away"),
        Road::Bluetooth => (IconName::Bluetooth, "Bluetooth"),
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
        Self {
            hub,
            bands: [0.; BANDS],
            peaks: [0.; 2],
            time: 0.,
            show: false,
            room: 50.,
            awake: 0.,
            ms: None,
            heard: None,
            sound: false,
            _tick: tick,
        }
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
            let calling = h.snap.calling.is_some();
            let settled = self.settle(calling, None, l.animations);
            let moving = l.animations && (calling || !settled);
            if moving {
                self.time += 0.033;
                cx.notify();
            }
            self.bands = [0.; BANDS];
            (self.heard, self.sound) = (None, false);
            return moving;
        };
        let live = !link.paused;
        let delay = delay_of(link).filter(|_| live);
        let mut new = [0.; BANDS];
        self.peaks = h.engine.meters(&link.peer, &mut new);
        // Up at once, down slowly, as the eye likes it.
        for (b, n) in self.bands.iter_mut().zip(new) {
            *b = if n > *b { *b + (n - *b) * 0.7 } else { (*b - 0.045).max(n) };
        }
        self.time += 0.033;
        // A pause between two words is no silence yet.
        if live && new.iter().any(|b| *b > 0.04) {
            self.heard = Some(Instant::now());
        }
        let sound = live && self.heard.is_some_and(|h| h.elapsed() < Duration::from_millis(1500));
        if std::mem::replace(&mut self.sound, sound) != sound {
            cx.notify();
        }
        let settled = self.settle(live, delay, l.animations);
        // Paused, there is nothing to see move once the lines lie still.
        let on = l.animations && (!settled || live && (l.visual != Visual::Calm || delay.is_none()));
        if on {
            cx.notify();
        }
        on
    }

    /// One step nearer to how things are. True once there.
    fn settle(&mut self, awake: bool, ms: Option<f32>, animations: bool) -> bool {
        let to = awake as u8 as f32;
        if !animations {
            (self.awake, self.ms) = (to, ms);
            return true;
        }
        self.awake += (to - self.awake) * 0.18;
        if (to - self.awake).abs() < 0.01 {
            self.awake = to;
        }
        // The delay counts up from nothing when sound starts, and runs along after that.
        self.ms = ms.map(|to| {
            let from = self.ms.unwrap_or(0.);
            if (to - from).abs() < 0.2 { to } else { from + (to - from) * 0.16 }
        });
        self.awake == to && self.ms == ms
    }
}

/// The lane that plays, or the one that is sent.
fn report_of(l: &LinkView) -> Option<Report> {
    Some(l.take.as_ref().filter(|t| t.report.playing).or(l.give.as_ref())?.report)
}

fn delay_of(l: &LinkView) -> Option<f32> {
    report_of(l).filter(|r| r.playing && r.delay_ms > 0.).map(|r| r.delay_ms)
}

/// Three dots that hop one after the other: something is to come.
fn hopping(time: f32, color: Hsla, animations: bool) -> impl IntoElement {
    h_flex().gap(px(4.)).children((0..3).map(move |i| {
        let up = if animations { ((time * 5.7 - i as f32 * 0.9).sin()).max(0.) } else { 0. };
        div().relative().size(px(6.)).rounded_full().top(px(-5. * up)).bg(color.opacity(0.45 + 0.55 * up))
    }))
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

/// Instead of that when nothing is to move: lit as long as there is sound.
fn sign(i: IconName, lit: bool, grow: f32, cx: &App) -> impl IntoElement + use<> {
    let k = skin(cx);
    let (size, on, off) = (3.4 * grow, k.accent, k.muted);
    let el = div()
        .size(rems(size))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .child(icon(i).size(rems(size * 0.52)));
    div().size_full().flex().items_center().justify_center().child(turn("sign", lit, el, cx, move |d, t| {
        d.bg(mix(off.opacity(0.10), on.opacity(0.22), t)).text_color(mix(off.opacity(0.6), on, t))
    }))
}

/// Strands of sound on their way. `flow` 1 goes right, -1 left.
fn stream(level: f32, time: f32, flow: f32, color: Hsla, awake: f32, still: bool) -> impl IntoElement {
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
                    let high = if still { 0. } else { h * 0.42 * (0.12 + 0.88 * level) * awake };
                    let y = phase.sin() * high * ends * (1. - s * 0.2);
                    let at = point(b.left() + px(t * w), mid + px(y));
                    if i == 0 { p.move_to(at) } else { p.line_to(at) }
                }
                if let Ok(path) = p.build() {
                    window.paint_path(path, color.opacity([1., 0.55, 0.3][s as usize]));
                }
                if still {
                    break;
                }
            }
            if still && awake > 0.02 {
                // Which way it goes.
                for i in [-1., 0., 1.] {
                    let (x, r) = (b.center().x + px(i * 13. + 3. * flow), px(6.));
                    let mut p = PathBuilder::stroke(px(3.));
                    p.move_to(point(x - r * flow, mid - r));
                    p.line_to(point(x, mid));
                    p.line_to(point(x - r * flow, mid + r));
                    if let Ok(path) = p.build() {
                        window.paint_path(path, color.opacity(awake));
                    }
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

/// What a screen of this width stands on: its own keyboard, or a foot.
fn stand(wide: f32, laptop: bool, grow: f32, color: Hsla) -> Div {
    let big = |r: f32| rems(r * grow);
    v_flex().items_center().map(|d| {
        if laptop {
            d.child(div().w(big(wide * 1.13)).h(big(0.55)).rounded_b(big(0.5)).rounded_t(px(2.)).bg(color))
        } else {
            d.child(div().w(big(wide * 0.18)).h(big(0.9)).bg(color))
                .child(div().w(big(wide * 0.41)).h(rems(0.4)).rounded_full().bg(color))
        }
    })
}

/// How tall the lines of `power` are, and what is around them, in rems.
const LINE: f32 = 1.5;
const EDGE: f32 = 0.375;
/// And what is between it and the name above.
const FOOT: f32 = 0.5;
/// The least it is wide.
const CARD: f32 = 8.5;

/// In a small picture what is worn has its battery below its name, or the name would be cut off.
fn worn_tall(tight: bool) -> f32 {
    if tight { 2.5 } else { LINE }
}

/// The room `power` takes, in rems.
fn power_tall(p: &Power, tight: bool) -> f32 {
    if p.is_empty() {
        return 0.;
    }
    let own = if p.battery.is_some() { LINE + EDGE } else { 0. };
    own + p.worn.len() as f32 * (worn_tall(tight) + EDGE) + EDGE
}

/// The battery of a device, and within it what it is heard through, with theirs.
fn power(p: &Power, kind: IconName, wide: f32, tight: bool, cx: &App) -> Option<Div> {
    let k = skin(cx);
    if p.is_empty() {
        return None;
    }
    let sign = |i: IconName| icon(i).size(rems(0.9)).text_color(k.muted);
    let own = p.battery.map(|b| {
        let words = if b.charging { "Charging" } else { "Battery" };
        h_flex()
            .w_full()
            .h(rems(LINE))
            .px_1p5()
            .gap_1p5()
            .child(sign(kind))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_xs()
                    .text_color(k.muted)
                    .when(wide >= 10., |d| d.child(words)),
            )
            .child(battery(b.percent, b.charging, cx))
    });
    let tall = worn_tall(tight);
    let worn = p.worn.iter().enumerate().map(|(n, w)| {
        let name = div().min_w_0().truncate().text_xs().child(w.name.clone());
        let full = w.percent.map(|p| battery(p, false, cx));
        let words = match tight {
            true => v_flex().flex_1().min_w_0().gap(px(2.)).child(name).children(full),
            false => h_flex().flex_1().min_w_0().gap_1p5().child(name.flex_1()).children(full),
        };
        let el = h_flex()
            .id(("worn", n))
            .w_full()
            .h(rems(tall))
            .px_1p5()
            .gap_1p5()
            .rounded(px(9.))
            .bg(k.raised)
            .child(sign(IconName::Headphones))
            .child(words)
            .tip(w.name.clone())
            .test_support();
        // A line from the device to what hangs on it.
        let hook = div()
            .flex_none()
            .w(rems(0.5))
            .h(rems(tall / 2. + EDGE))
            .mb(rems(tall / 2. + EDGE))
            .ml(rems(0.75))
            .border_l_1()
            .border_b_1()
            .border_color(k.muted.opacity(0.5))
            .rounded_bl(px(5.));
        h_flex()
            .w_full()
            .h(rems(tall))
            .gap_1()
            .when(p.battery.is_some(), |d| d.child(hook))
            .child(div().flex_1().min_w_0().child(el))
    });
    let all = v_flex().w(rems(wide)).p(rems(EDGE)).gap(rems(EDGE)).rounded(px(14.)).bg(k.surface);
    Some(all.children(own).children(worn))
}

impl Render for Stage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let k = skin(cx);
        let l = look(cx).clone();
        let h = self.hub.read(cx);
        let link = h.link().cloned();
        let calling = h.snap.calling.clone();
        let here = h.snap.me.laptop;
        let there = link.as_ref().is_some_and(|l| l.laptop);
        let (name, kind, os) = match (&link, &calling) {
            (Some(l), _) => (l.name.clone(), l.kind, l.os.clone()),
            (_, Some(c)) => (c.name.clone(), Kind::Phone, String::new()),
            _ => ("Other device".into(), Kind::Phone, String::new()),
        };
        let (w, high) = match kind {
            Kind::Phone => (5.6, 10.6),
            Kind::Tablet => (12., 9.),
            Kind::Pc => (13., 8.6),
        };
        let (our_power, their_power) = match &link {
            Some(l) if !self.show => (h.snap.me.power.clone(), l.power.clone()),
            _ => Default::default(),
        };
        let tight = self.room < 46.;
        // Both have the same below them, so that the screens stay beside each other.
        let feet = power_tall(&our_power, tight).max(power_tall(&their_power, tight));
        // As big as there is room for: beside each other, and above the rest of the page.
        let tall = window.viewport_size().height / window.rem_size();
        let below = if crate::hub::level(cx) == Level::Basic { 36. } else { 45. } + feet;
        let middle = if self.room < 34. { 8. } else { 12. };
        let grow = (1. + (tall - below) / 13.).max(1.).min((self.room - 1. - middle) / (16.5 + w));
        // The card with the batteries is wider than a phone.
        let most = if feet > 0. { (self.room - 8. - CARD) / 14.5 } else { f32::MAX };
        let grow = grow.min(most).clamp(0.35, 1.7);
        let big = |r: f32| rems(r * grow);
        // In a small picture thick frames would leave nothing of the screens.
        let fine = grow < 0.8;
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
        let color = if live { k.accent } else { k.muted.opacity(0.45) };
        let v = l.visual;
        // A picture that only changes now and then must not look like one that got stuck.
        let calm = v == Visual::Calm || !l.animations;
        let sound = self.show || self.sound;
        // Where the sound is made, and where it is heard.
        let made =
            if way.give.or(way.take).is_some_and(|s| s.has_mic()) { IconName::Mic } else { IconName::Music };
        let (mine, theirs) = match (out, into) {
            (true, true) => (IconName::Headphones, IconName::Headphones),
            (true, _) => (made, IconName::Volume2),
            _ => (IconName::Volume2, made),
        };
        let part = |i: IconName| match calm {
            true if live => sign(i, sound, grow, cx).into_any_element(),
            true => div().into_any_element(),
            false => screen(bands, v, self.time, color, faint).into_any_element(),
        };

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
                            .map(|d| if fine { d.p_1p5().border_3() } else { d.p_3().border_4() })
                            .rounded(px(16. * grow.min(1.)))
                            .border_color(k.border)
                            .bg(k.well)
                            .child(part(mine)),
                    )
                    .child(stand(14.5, here, grow, k.border)),
            )
            .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).max_w(big(14.5)).truncate().child(me));

        // ---- the other one
        let (laptop, there) = (there, link.is_some() || calling.is_some() || self.show);
        let other = v_flex()
            .items_center()
            .gap_2()
            .opacity(if there { 1. } else { 0.55 })
            .child(
                v_flex()
                    .w(big(w))
                    .h(big(high))
                    .map(|d| if fine { d.p_1().gap_1().border_3() } else { d.p_2().gap_2().border_4() })
                    .items_center()
                    .rounded(px(if kind == Kind::Phone { 22. } else { 16. } * grow.min(1.)))
                    .border_color(k.border)
                    .bg(k.well)
                    .when(kind != Kind::Pc, |d| {
                        d.child(
                            div().w(big(1.4)).h(px(if fine { 3. } else { 4. })).rounded_full().bg(k.border),
                        )
                    })
                    .child(if live {
                        div().flex_1().w_full().child(part(theirs))
                    } else {
                        div().flex_1().w_full().flex().items_center().justify_center().child(
                            icon(kind_icon(kind, laptop))
                                .size(rems(2. * grow.min(1.)))
                                .text_color(k.muted.opacity(0.6)),
                        )
                    }),
            )
            .when(kind == Kind::Pc, |d| d.gap_0().child(stand(w, laptop, grow, k.border)))
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .max_w(rems((w * grow).max(if fine { 6.5 } else { 12. })))
                    .truncate()
                    .child(if os.is_empty() || crate::hub::level(cx) == Level::Basic {
                        name.clone()
                    } else {
                        format!("{name} · {os}")
                    }),
            );

        // ---- between them
        let report = link.as_ref().and_then(report_of);
        let waits = calling.is_some()
            || link.as_ref().is_some_and(|l| {
                !l.paused && l.trouble.is_none() && mode.is_some() && !report.is_some_and(|r| r.playing)
            });
        let words = match (&link, &calling) {
            _ if self.show => String::new(),
            (Some(l), _) if l.paused => "Paused".to_owned(),
            (Some(l), _) if l.trouble.is_some() => l.trouble.clone().unwrap_or_default(),
            (Some(_), _) if mode.is_none() => "Connected. Choose what to do".into(),
            (Some(_), _) if report.is_some_and(|r| r.playing) => match (calm, sound) {
                (false, _) => String::new(),
                (_, true) => "There is sound".into(),
                (_, false) => "Quiet right now".into(),
            },
            (Some(_), _) => "Waiting for sound".into(),
            (None, Some(c)) => match &c.code {
                Some(_) => format!("{} on {name}", c.step),
                None => format!("{} {name}", c.step),
            },
            _ => "Pick a device, or scan the code".into(),
        };
        let delay = link.as_ref().filter(|_| live).and_then(delay_of);
        let good = |d: f32| {
            if d < 45. {
                k.good
            } else if d < 120. {
                k.warn
            } else {
                k.muted
            }
        };
        let still = !live && calling.is_none() && self.awake < 0.02;
        let level = if calling.is_some() { 0.5 } else { level };
        let strands = |flow: f32, c: Hsla| {
            let c = if calm && !sound && live { k.muted.opacity(0.5) } else { c };
            let c = mix(k.border, c, self.awake);
            div().flex_1().min_h(rems(if fine { 1.7 } else { 2.4 })).w_full().child(stream(
                level,
                self.time,
                flow,
                c,
                self.awake,
                still || calm,
            ))
        };
        let between = v_flex()
            .flex_1()
            .min_w(rems(if fine { 6. } else { 9. }))
            .max_w(rems(36.))
            .h(rems((12.5 * grow).max(9.)))
            .items_center()
            .justify_center()
            .gap_1()
            .when_some(delay, |d, to| {
                // Coloured by what it is, showing what it has run to so far.
                let ms_ = self.ms.unwrap_or(to);
                let el = div().child(
                    h_flex()
                        .items_end()
                        .gap_1()
                        .child(
                            div()
                                .id("delay")
                                .text_size(rems(2.4))
                                .line_height(rems(2.4))
                                .font_weight(FontWeight::BOLD)
                                .text_color(good(to))
                                .child(ms(ms_))
                                .tip("From being made there to being heard here"),
                        )
                        .child(div().text_sm().pb_1().text_color(k.muted).child("ms delay")),
                );
                d.child(reveal("delay-in", el, cx))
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
                    // Only when sound runs both ways at once, the way in needs a colour of its own.
                    .when(into, |d| d.child(strands(-1., if out { k.incoming } else { k.accent }))),
            )
            .when(!words.is_empty(), |d| {
                let key = SharedString::from(format!("words-{words}"));
                let el = v_flex()
                    .w_full()
                    .px_2()
                    .gap_2()
                    .items_center()
                    .text_color(k.muted)
                    .child(div().w_full().text_sm().text_center().child(words))
                    .when(waits, |d| d.child(hopping(self.time, k.accent, l.animations)));
                d.child(div().w_full().child(reveal(key, el, cx)))
            })
            .when_some(link.as_ref(), |d, l| {
                let (i, text) = road(l.road);
                d.child(h_flex().gap_1p5().child(chip(Some(i), text, k.muted)).when(
                    l.inline && ![Road::Adb, Road::Bluetooth].contains(&l.road),
                    |d| {
                        d.child(div().id("inline").child(chip(None, "TCP", k.warn)).tip(
                            "UDP is blocked, so sound takes the slower way. \
                                     Allow zrStream in the firewall.",
                        ))
                    },
                ))
            });
        // ---- and below them their batteries
        if feet == 0. {
            return h_flex().w_full().justify_center().gap_2().child(pc).child(between).child(other);
        }
        let own = kind_icon(Kind::Pc, here);
        let wide = (self.room - 14.5 * grow - if fine { 7. } else { 10. })
            .min(if tight { 11. } else { 16. })
            .max(w * grow)
            .max(CARD);
        let below = |key: &'static str, el: Option<Div>| {
            let el = el.map(|el| reveal(key, div().child(el), cx));
            div().h(rems(feet)).mt(rems(FOOT)).children(el)
        };
        let pc = v_flex()
            .items_center()
            .child(pc)
            .child(below("power-here", power(&our_power, own, (14.5 * grow).clamp(7., 11.), tight, cx)));
        let other = v_flex()
            .items_center()
            .child(other)
            .child(below("power-there", power(&their_power, kind_icon(kind, laptop), wide, tight, cx)));
        let between = between.mb(rems(feet + FOOT));
        h_flex().w_full().justify_center().gap_2().child(pc).child(between).child(other)
    }
}
