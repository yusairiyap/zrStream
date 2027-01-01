//! Floating numbers: the delay, and more if wanted, small and on top of everything, also of a game.
//!
//! How it gets on top is in pane.rs. Clicks go through it, unless one wants them to change the preset.

use crate::hub::{config, edit, for_voice, hub, look};
use crate::knobs::tuned;
use crate::pane::{BAD, Canvas, GOOD, GREY, Ink, Pane, Rgb, Stand, Text, WARN, WHITE};
use crate::ui::*;
use serde_json::{Value, json};
use zrstream_core::engine::LinkView;
use zrstream_core::model::{Battery, Kind, PRESETS, Power};
use zrstream_core::store::Config;

/// Whether this system can do it. In tests the settings for it are there everywhere.
pub const THERE: bool = cfg!(any(windows, test, feature = "demo"));

/// What may stand with the delay, by its name among the settings.
pub const PARTS: [(&str, &str); 9] = [
    ("preset", "Preset"),
    ("glitches", "Dropouts"),
    ("held", "Held back"),
    ("jitter", "Jitter"),
    ("lost", "Lost"),
    ("rate", "Traffic"),
    ("name", "Device"),
    ("battery", "Battery"),
    ("graph", "Graph"),
];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Tint {
    /// Green, yellow or white, by how long the delay is.
    #[default]
    Delay,
    Accent,
    White,
}

pub const TINTS: [(Tint, &str); 3] =
    [(Tint::Delay, "By delay"), (Tint::Accent, "Accent"), (Tint::White, "White")];

/// How a battery is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Cells {
    #[default]
    Both,
    Percent,
    Icon,
}

pub const CELLS: [(Cells, &str); 3] =
    [(Cells::Both, "Both"), (Cells::Percent, "Percent"), (Cells::Icon, "Icon")];

/// Whose battery: the other device's, those of its earbuds, and this one's. This computer knows
/// nothing of what is worn on it.
pub const WHOSE: [&str; 3] = ["there", "worn", "here"];

#[derive(Clone, Debug, PartialEq)]
pub struct Float {
    pub on: bool,
    /// Which of the six places, from the top left to the bottom right.
    pub place: usize,
    pub size: f32,
    /// How dark it is behind the numbers.
    pub back: f32,
    pub tint: Tint,
    /// All in one line.
    pub flat: bool,
    pub parts: Vec<String>,
    pub cells: Cells,
    /// Some of `WHOSE`.
    pub whose: Vec<String>,
    /// The presets to go through with a key or a click.
    pub quick: Vec<String>,
    /// A click is for us and not for what is below.
    pub clicks: bool,
}

/// Of the usual size.
pub const SMALLEST: f32 = 0.3;

const QUICK: [&str; 4] = ["auto", "game", "hifi", "solid"];

impl Default for Float {
    fn default() -> Self {
        Self {
            on: false,
            place: 2,
            size: 1.,
            back: 0.6,
            tint: Tint::Delay,
            flat: false,
            parts: vec![],
            cells: Cells::Both,
            whose: ["there", "worn"].map(String::from).to_vec(),
            quick: QUICK.map(String::from).to_vec(),
            clicks: false,
        }
    }
}

impl Float {
    pub fn to_json(&self) -> Value {
        json!({
            "on": self.on, "place": self.place, "size": self.size, "back": self.back,
            "tint": TINTS.iter().position(|t| t.0 == self.tint), "flat": self.flat, "parts": self.parts,
            "cells": CELLS.iter().position(|c| c.0 == self.cells), "whose": self.whose,
            "quick": self.quick, "clicks": self.clicks,
        })
    }

    pub fn of(v: &Value) -> Self {
        let d = Self::default();
        let number = |k: &str, d: f32| v[k].as_f64().map_or(d, |n| n as f32);
        let index = |k: &str, d: usize| v[k].as_u64().map_or(d, |n| n as usize);
        Self {
            on: v["on"].as_bool().unwrap_or(d.on),
            place: index("place", d.place).min(5),
            size: number("size", d.size).clamp(SMALLEST, 2.5),
            back: number("back", d.back).clamp(0., 1.),
            tint: TINTS.get(index("tint", 0)).map_or(d.tint, |t| t.0),
            flat: v["flat"].as_bool().unwrap_or(d.flat),
            parts: serde_json::from_value(v["parts"].clone()).unwrap_or_default(),
            cells: CELLS.get(index("cells", 0)).map_or(d.cells, |c| c.0),
            whose: serde_json::from_value(v["whose"].clone()).unwrap_or(d.whose),
            quick: serde_json::from_value(v["quick"].clone()).unwrap_or(d.quick),
            clicks: v["clicks"].as_bool().unwrap_or(d.clicks),
        }
    }

    pub fn has(&self, part: &str) -> bool {
        self.parts.iter().any(|p| p == part)
    }
}

/// Take it out of the list, or put it in.
pub fn flip(list: &mut Vec<String>, id: &str) {
    if list.iter().any(|p| p == id) {
        list.retain(|p| p != id);
    } else {
        list.push(id.into());
    }
}

/// Every preset there is, by id and name, one's own last.
pub fn presets(c: &Config) -> Vec<(String, String)> {
    let own = c.own.iter().map(|o| (o.id.clone(), o.name.clone()));
    PRESETS.iter().map(|p| (p.id.into(), p.name.into())).chain(own).collect()
}

/// The one after `now` among those chosen, in the order they have everywhere.
fn after(now: &str, all: &[(String, String)], quick: &[String]) -> Option<String> {
    let of: Vec<_> = all.iter().filter(|p| quick.contains(&p.0)).collect();
    // One that is not among them leads to the first.
    let at = of.iter().position(|p| p.0 == now).map_or(0, |i| i + 1);
    of.get(at % of.len().max(1)).map(|p| p.0.clone()).filter(|id| id != now)
}

pub fn next_preset(cx: &mut App) {
    let c = config(cx);
    let voice = for_voice(cx);
    if let Some(id) = after(tuned(c, voice), &presets(c), &look(cx).float.quick) {
        edit(cx, |c| if voice { c.voice = id } else { c.music = id });
    }
}

// ---- What it says --------------------------------------------------------------------

/// A name and what it is, as words, as a battery with how full it is and its colour, or as both.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    name: String,
    value: String,
    cell: Option<(f32, Rgb)>,
}

fn plain(name: &str, value: impl Into<String>) -> Line {
    Line { name: name.into(), value: value.into(), cell: None }
}

#[derive(Clone, Debug, PartialEq)]
struct Said {
    /// The delay, or nothing while no sound flows.
    ms: String,
    color: Rgb,
    /// The sound had a hole just now.
    hole: bool,
    lines: Vec<Line>,
    graph: Vec<f32>,
}

/// The batteries that were chosen, each by name.
pub fn batteries(f: &Float, l: &LinkView, here: &Power) -> Vec<Line> {
    let line = |name: String, b: Battery| {
        let color = match b.percent {
            _ if b.charging => GOOD,
            0..=15 => BAD,
            16..=30 => WARN,
            _ => WHITE,
        };
        Line {
            name,
            value: if f.cells == Cells::Icon { String::new() } else { format!("{} %", b.percent) },
            cell: (f.cells != Cells::Percent).then_some((b.percent as f32 / 100., color)),
        }
    };
    let there = match l.kind {
        Kind::Phone => "Phone",
        Kind::Tablet => "Tablet",
        Kind::Pc if l.laptop => "Laptop",
        Kind::Pc => "PC",
    };
    let worn = l.power.worn.iter().filter_map(|w| {
        Some((w.name.chars().take(18).collect(), Battery { percent: w.percent?, charging: false }))
    });
    let has = |id: &str| f.whose.iter().any(|w| w == id);
    let there = l.power.battery.filter(|_| has("there")).map(|b| (there.into(), b));
    let here = here.battery.filter(|_| has("here")).map(|b| ("This PC".into(), b));
    let all = there.into_iter().chain(worn.filter(|_| has("worn"))).chain(here);
    all.map(|(name, b)| line(name, b)).collect()
}

/// `new` says that the preset was changed just now, which is told even to who does not want to see it
/// all the time.
fn say(
    f: &Float,
    l: Option<&LinkView>,
    accent: Rgb,
    hole: bool,
    preset: &str,
    new: bool,
    here: &Power,
) -> Said {
    let lane = l.and_then(|l| {
        l.take.as_ref().filter(|t| t.report.playing).or(l.give.as_ref()).or(l.take.as_ref()).map(|t| (l, t))
    });
    let r = lane.map(|l| l.1.report).unwrap_or_default();
    let flows = r.playing && r.delay_ms > 0. && lane.is_some_and(|l| !l.0.paused);
    let color = match f.tint {
        _ if !flows => GREY,
        Tint::Accent => accent,
        Tint::Delay if r.delay_ms < 45. => GOOD,
        Tint::Delay if r.delay_ms < 120. => WARN,
        _ => WHITE,
    };
    let text = |id: &str| -> Option<String> {
        if id == "preset" {
            return Some(preset.chars().take(24).collect());
        }
        if id == "battery" {
            return None;
        }
        let (l, lane) = lane?;
        Some(match id {
            "glitches" => r.glitches.to_string(),
            "held" => format!("{} ms", ms(r.held_ms)),
            "jitter" => format!("{} ms", ms(r.jitter_ms)),
            "lost" => format!("{:.1} %", r.loss),
            "rate" => format!("{:.0} kbit/s", lane.kbps),
            _ => l.name.chars().take(24).collect(),
        })
    };
    let line = |(id, name): &(&str, &str)| {
        let some = l.filter(|_| *id == "battery").map(|l| batteries(f, l, here)).unwrap_or_default();
        match some.is_empty() {
            true => vec![plain(name, text(id).unwrap_or("\u{2013}".into()))],
            false => some,
        }
    };
    let lines = PARTS.iter().filter(|p| p.0 != "graph" && (f.has(p.0) || new && p.0 == "preset"));
    Said {
        ms: if flows { ms(r.delay_ms) } else { "\u{2013}".into() },
        color,
        hole,
        lines: lines.flat_map(line).collect(),
        graph: l.filter(|_| f.has("graph")).map(|l| l.past.clone()).unwrap_or_default(),
    }
}

// ---- Where each thing stands -----------------------------------------------------------

/// All in dots of the screen.
#[derive(Clone, Debug, Default, PartialEq)]
struct Drawing {
    size: (f32, f32),
    texts: Vec<Text>,
    /// A round spot: its middle and how far it reaches.
    spot: Option<(f32, f32, f32)>,
    /// Where the graph is: left, top, width, height.
    graph: Option<(f32, f32, f32, f32)>,
    /// Batteries: where, how full, and the colour of that.
    cells: Vec<([f32; 4], f32, Rgb)>,
}

/// `wide` says how wide a text is: how large, whether bold, and the text. `z` is a point in dots.
fn lay(s: &Said, flat: bool, graph: bool, z: f32, wide: &dyn Fn(f32, bool, &str) -> f32) -> Drawing {
    const BIG: f32 = 25.;
    const UNIT: f32 = 13.;
    const SMALL: f32 = 12.;
    const ROW: f32 = 17.;
    let (pad_x, pad_y) = (12. * z, 8. * z);
    let mut d = Drawing::default();
    let mut put = |at: (f32, f32), size: f32, bold: bool, color: Rgb, text: &str| {
        let size = size * z;
        d.texts.push(Text { at, size, bold, color, text: text.into() });
        wide(size, bold, text)
    };
    // A battery stands before its number, and alone if there is none.
    const CELL: (f32, f32) = (21., 10.);
    let before = |l: &Line| match (l.cell, l.value.is_empty()) {
        (None, _) => 0.,
        (_, true) => CELL.0 * z,
        _ => (CELL.0 + 5.) * z,
    };
    let mut cells = vec![];
    let mut cell = |l: &Line, x: f32, y: f32| {
        if let Some((full, c)) = l.cell {
            cells.push(([x, y + 2.4 * z, CELL.0 * z, CELL.1 * z], full, c));
        }
    };
    let mut x = pad_x + 13. * z;
    let line = BIG * 1.2 * z;
    x += put((x, pad_y), BIG, true, s.color, &s.ms) + 4. * z;
    x += put((x, pad_y + 10.6 * z), UNIT, false, GREY, "ms");
    let mut right = x;
    let mut y = pad_y + line;
    if flat {
        for l in &s.lines {
            x += 14. * z;
            x += put((x, pad_y + 11.6 * z), SMALL, false, GREY, &l.name) + 5. * z;
            cell(l, x, pad_y + 11.6 * z);
            x += before(l);
            x += put((x, pad_y + 11.6 * z), SMALL, true, WHITE, &l.value);
        }
        if graph {
            x += 14. * z;
            d.graph = Some((x, pad_y + 5. * z, 64. * z, line - 10. * z));
            x += 64. * z;
        }
        right = x;
    } else {
        // Names at the left, numbers at the right edge.
        let gap = 14. * z;
        let need = |l: &Line| {
            let (a, b) = (wide(SMALL * z, false, &l.name), wide(SMALL * z, true, &l.value));
            pad_x + a + gap + before(l) + b
        };
        right = s.lines.iter().map(need).fold(right, f32::max);
        if graph {
            right = right.max(pad_x + 96. * z);
        }
        if !s.lines.is_empty() {
            y += 2. * z;
        }
        for l in &s.lines {
            put((pad_x, y), SMALL, false, GREY, &l.name);
            let at = right - wide(SMALL * z, true, &l.value);
            cell(l, at - before(l), y);
            put((at, y), SMALL, true, WHITE, &l.value);
            y += ROW * z;
        }
        if graph {
            y += 4. * z;
            d.graph = Some((pad_x, y, right - pad_x, 24. * z));
            y += 24. * z;
        }
    }
    d.cells = cells;
    d.spot = Some((pad_x + 4. * z, pad_y + line * 0.53, 4. * z));
    d.size = ((right + pad_x).ceil(), (y + pad_y).ceil());
    d
}

// ---- Drawing ---------------------------------------------------------------------------

fn draw(d: &Drawing, s: &Said, back: f32, z: f32, ink: &mut dyn Ink) -> Canvas {
    let mut c = Canvas::new(d.size);
    c.back(14. * z, back);
    if let Some(g) = d.graph {
        c.graph(g, &s.graph, s.color, 1.7 * z);
    }
    d.cells.iter().for_each(|(at, full, color)| c.battery(*at, *full, *color));
    if let Some(p) = d.spot {
        c.spot(p, if s.hole { BAD } else { s.color });
    }
    d.texts.iter().for_each(|t| ink.write(&mut c, t));
    c
}

// ---- Keeping it up to date -------------------------------------------------------------

struct Live {
    pane: Pane,
    /// What is on it now, and how it was to look.
    now: Option<(Said, Float)>,
    /// As wide as it was, so that it does not twitch with every number.
    wide: f32,
    /// Holes until now, on which connection, and when the last one was.
    holes: (String, u64),
    hole_at: Option<Instant>,
    /// The preset, and when it was changed.
    preset: String,
    preset_at: Option<Instant>,
    seen: f32,
    fades: bool,
}

/// Whether it says the same things, if with other numbers. If not, it may become narrower again.
fn same_lines(a: &Said, b: &Said) -> bool {
    a.lines.iter().map(|l| &l.name).eq(b.lines.iter().map(|l| &l.name))
}

fn put(pane: &mut Pane, s: &Said, f: &Float, wide: &mut f32, seen: f32) {
    let at = Stand { place: f.place, edge: 14., clicks: f.clicks };
    pane.put(at, seen, &mut |dots, ink| {
        let z = dots * f.size;
        let mut d = {
            let ink = std::cell::RefCell::new(&mut *ink);
            lay(s, f.flat, f.has("graph"), z, &|size, bold, t| ink.borrow_mut().wide(size, bold, t))
        };
        *wide = wide.max(d.size.0);
        d.size.0 = *wide;
        draw(&d, s, f.back, z, ink)
    });
}

struct Handle(Entity<Live>);
impl Global for Handle {}

use std::time::Instant;

/// How long it shows that there was a hole, or another preset.
const WHILE: Duration = Duration::from_secs(3);

pub fn install(cx: &mut App) {
    if !cfg!(windows) {
        return;
    }
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    cx.spawn(async move |cx| {
        while rx.recv().await.is_some() {
            cx.update(next_preset);
        }
    })
    .detach();
    let live = cx.new(|_| Live {
        pane: Pane::new(Some(tx)),
        now: None,
        wide: 0.,
        holes: Default::default(),
        hole_at: None,
        preset: String::new(),
        preset_at: None,
        seen: 0.,
        fades: false,
    });
    cx.set_global(Handle(live));
    follow(cx);
    cx.observe(&hub(cx), |_, cx| follow(cx)).detach();
}

fn follow(cx: &mut App) {
    let live = cx.global::<Handle>().0.clone();
    live.update(cx, |live, cx| live.follow(cx));
}

impl Live {
    fn follow(&mut self, cx: &mut Context<Self>) {
        let f = look(cx).float.clone();
        let accent = crate::theme::accent_rgb(&look(cx).accent);
        let h = hub(cx);
        let h = h.read(cx);
        let link = h.link();
        // While its settings are open it can be seen without a connection too.
        let on = f.on && (link.is_some() || h.arranging);
        if on {
            if let Some(l) = link {
                let holes = [&l.give, &l.take].into_iter().flatten().map(|l| l.report.glitches).sum();
                if self.holes.0 == l.peer && holes > self.holes.1 {
                    self.hole_at = Some(Instant::now());
                }
                self.holes = (l.peer.clone(), holes);
            }
            let hole = self.hole_at.is_some_and(|t| t.elapsed() < WHILE);
            let c = config(cx);
            let id = tuned(c, for_voice(cx));
            let name = presets(c).into_iter().find(|p| p.0 == *id).map(|p| p.1).unwrap_or_default();
            if self.preset != name {
                let first = self.preset.is_empty();
                self.preset.clone_from(&name);
                self.preset_at = (!first).then(Instant::now);
            }
            let new = self.preset_at.is_some_and(|t| t.elapsed() < WHILE);
            let said = say(&f, link, accent, hole, &name, new, &h.snap.me.power);
            if self.now.as_ref().is_none_or(|n| n.1 != f || !same_lines(&n.0, &said)) {
                self.wide = 0.;
            }
            put(&mut self.pane, &said, &f, &mut self.wide, self.seen);
            self.now = Some((said, f));
        }
        if on != (self.seen > 0.) && !self.fades {
            self.fades = true;
            self.fade(cx);
        }
    }

    /// Comes and goes in a moment.
    fn fade(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                let more = this.update(cx, |live, cx| {
                    let l = look(cx);
                    let h = hub(cx);
                    let h = h.read(cx);
                    let to = if l.float.on && (h.link().is_some() || h.arranging) { 1. } else { 0. };
                    let step = if l.animations { 0.12 } else { 1. };
                    live.seen += (to - live.seen).clamp(-step, step);
                    live.pane.fade(live.seen);
                    live.fades = live.seen != to;
                    live.fades
                });
                if !more.unwrap_or(false) {
                    break;
                }
                cx.background_executor().timer(Duration::from_millis(16)).await;
            }
        })
        .detach();
    }
}

/// Shows it for a moment and looks whether it is on top and out of the way, and leaves a picture.
#[cfg(windows)]
pub fn try_out(picture: &std::path::Path) -> (bool, String) {
    let (mut good, mut said, mut saved) = (true, String::new(), vec![]);
    let phone = Line { cell: Some((0.82, WHITE)), ..plain("Phone", "82 %") };
    let lines = vec![plain("Dropouts", "3"), plain("Jitter", "3.6 ms"), phone];
    let graph = (0..60).map(|i| 30. + (i as f32 * 0.4).sin() * 6.).collect();
    let s = Said { ms: "38".into(), color: GOOD, hole: false, lines, graph };
    let mut p = Pane::new(None);
    for (flat, back, place, clicks, size) in [
        (false, 0.6, 2, false, 1.),
        (true, 0.6, 4, true, 1.),
        (false, 0., 0, false, 1.),
        (false, 0.6, 3, false, SMALLEST),
        (false, 0.6, 3, false, 0.5),
    ] {
        let f = Float { flat, back, place, clicks, size, parts: vec!["graph".into()], ..Default::default() };
        put(&mut p, &s, &f, &mut 0., 1.);
        let (fine, words) = p.check(clicks);
        good &= fine;
        said += &words;
        saved.extend(p.last.as_ref().map(|l| l.0.clone()));
    }
    good &= crate::pane::picture(picture, &saved);
    (good, said)
}

#[cfg(test)]
mod tests {
    use super::{
        Cells, Float, Line, SMALLEST, Said, Tint, Value, after, draw, lay, plain, presets, put, same_lines,
    };
    use crate::pane::{GOOD, Pane, Plain, corner};

    fn said() -> Said {
        let phone = Line { cell: Some((0.5, GOOD)), ..plain("Phone", "50 %") };
        let worn = Line { cell: Some((0.1, GOOD)), ..plain("Earbuds", "") };
        let lines = vec![plain("Dropouts", "0"), plain("Held back", "110 ms"), phone, worn];
        Said { ms: "24".into(), color: GOOD, hole: false, lines, graph: vec![20., 40., 30.] }
    }

    fn wide(z: f32, _: bool, t: &str) -> f32 {
        z * 0.55 * t.chars().count() as f32
    }

    #[test]
    fn everything_stays_inside_and_nothing_overlaps() {
        for flat in [false, true] {
            for z in [SMALLEST, 1., 2.5] {
                let d = lay(&said(), flat, true, z, &wide);
                let boxes = d.texts.iter().map(|t| {
                    let (x, y) = t.at;
                    [x, y, x + wide(t.size, t.bold, &t.text), y + t.size]
                });
                let g = d.graph.unwrap();
                let cells = d.cells.iter().map(|c| [c.0[0], c.0[1], c.0[0] + c.0[2], c.0[1] + c.0[3]]);
                assert_eq!(d.cells.len(), 2);
                let boxes = boxes.filter(|b| b[2] > b[0]).chain(cells);
                let all: Vec<_> = boxes.chain([[g.0, g.1, g.0 + g.2, g.1 + g.3]]).collect();
                for (i, a) in all.iter().enumerate() {
                    assert!(
                        a[0] >= 0. && a[1] >= 0. && a[2] <= d.size.0 && a[3] <= d.size.1,
                        "{a:?} {:?}",
                        d.size
                    );
                    for b in &all[i + 1..] {
                        let apart = a[2] <= b[0] || b[2] <= a[0] || a[3] <= b[1] + 0.1 || b[3] <= a[1] + 0.1;
                        assert!(apart, "flat {flat}: {a:?} {b:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn it_becomes_narrow_again_when_a_line_goes() {
        let (f, mut pane, mut now) = (Float::default(), Pane::new(None), 0.);
        let few = said();
        let mut more = few.clone();
        more.lines.push(plain("Preset", "One with a really long name"));
        let mut numbers = few.clone();
        numbers.lines[0].value = "7".into();
        put(&mut pane, &few, &f, &mut now, 1.);
        let narrow = now;
        put(&mut pane, &more, &f, &mut now, 1.);
        assert!(now > narrow && !same_lines(&few, &more) && same_lines(&few, &numbers));
    }

    #[test]
    fn it_goes_to_all_six_places() {
        let at = |p| corner(p, [100, 0, 1100, 500], (200, 50), 10);
        assert_eq!([at(0), at(1), at(2)], [(110, 10), (500, 10), (890, 10)]);
        assert_eq!([at(3), at(4), at(5)], [(110, 440), (500, 440), (890, 440)]);
    }

    #[test]
    fn colours_never_shine_through_what_is_solid() {
        let s = said();
        let d = lay(&s, false, true, 1., &wide);
        let c = draw(&d, &s, 0.6, 1., &mut Plain);
        // Windows shows nonsense where a colour is stronger than it is solid.
        assert!(c.dots.iter().all(|d| d[..3].iter().all(|v| *v <= d[3])));
        assert_eq!(c.dots[0], [0; 4], "round corners");
        assert!(c.dots.iter().any(|d| d[3] == 255 && d[1] == GOOD[1]), "the spot");
        assert!(draw(&d, &s, 0., 1., &mut Plain).dots.iter().filter(|d| d[3] == 0).count() > 1000);
    }

    #[test]
    fn a_click_goes_round_the_presets_that_were_chosen() {
        let all = presets(&Default::default());
        let quick = ["solid", "game", "gone"].map(String::from);
        let next = |now| after(now, &all, &quick);
        assert_eq!(next("game").as_deref(), Some("solid"));
        assert_eq!(next("solid").as_deref(), Some("game"));
        assert_eq!(next("hifi").as_deref(), Some("game"));
        assert_eq!(after("game", &all, &quick[1..]), None);
        assert_eq!(after("game", &all, &[]), None);
    }

    #[test]
    fn it_is_remembered() {
        let f = Float {
            on: true,
            place: 4,
            size: 1.5,
            back: 0.25,
            tint: Tint::White,
            flat: true,
            parts: vec!["graph".into()],
            cells: Cells::Icon,
            whose: vec!["here".into()],
            quick: vec!["game".into()],
            clicks: true,
        };
        assert_eq!(Float::of(&f.to_json()), f);
        assert_eq!(Float::of(&Value::Null), Float::default());
    }
}
