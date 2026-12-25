//! Floating numbers: the delay, and more if wanted, small and on top of everything, also of a game.
//!
//! A plain window that lets clicks through, unless one wants them to change the preset, and never has the keyboard. It is drawn by Windows'
//! oldest means, into a small picture, and only when a number changes, so a game does not notice.
//! Nothing is put into the game itself, which some would take for cheating. That is why a game that
//! has the screen all to itself (exclusive fullscreen) hides it.

use crate::hub::{config, edit, for_voice, hub, look};
use crate::knobs::tuned;
use crate::ui::*;
use serde_json::{Value, json};
use zrstream_core::engine::LinkView;
use zrstream_core::model::PRESETS;
use zrstream_core::store::Config;

/// Whether this system can do it. In tests the settings for it are there everywhere.
pub const THERE: bool = cfg!(any(windows, test, feature = "demo"));

/// What may stand with the delay, by its name among the settings.
pub const PARTS: [(&str, &str); 8] = [
    ("preset", "Preset"),
    ("glitches", "Dropouts"),
    ("held", "Held back"),
    ("jitter", "Jitter"),
    ("lost", "Lost"),
    ("rate", "Traffic"),
    ("name", "Device"),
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
    /// The presets to go through with a key or a click.
    pub quick: Vec<String>,
    /// A click is for us and not for what is below.
    pub clicks: bool,
}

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
            size: number("size", d.size).clamp(0.7, 2.5),
            back: number("back", d.back).clamp(0., 1.),
            tint: TINTS.get(index("tint", 0)).map_or(d.tint, |t| t.0),
            flat: v["flat"].as_bool().unwrap_or(d.flat),
            parts: serde_json::from_value(v["parts"].clone()).unwrap_or_default(),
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

type Rgb = [u8; 3];
const WHITE: Rgb = [0xff; 3];
const GREY: Rgb = [0xb4, 0xbc, 0xc8];
const GOOD: Rgb = [0x4f, 0xc9, 0x8a];
const WARN: Rgb = [0xf0, 0xb0, 0x4a];
const BAD: Rgb = [0xff, 0x7a, 0x85];

#[derive(Clone, Debug, PartialEq)]
struct Said {
    /// The delay, or nothing while no sound flows.
    ms: String,
    color: Rgb,
    /// The sound had a hole just now.
    hole: bool,
    lines: Vec<(&'static str, String)>,
    graph: Vec<f32>,
}

/// `new` says that the preset was changed just now, which is told even to who does not want to see it
/// all the time.
fn say(f: &Float, l: Option<&LinkView>, accent: Rgb, hole: bool, preset: &str, new: bool) -> Said {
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
    let lines = PARTS.iter().filter(|p| p.0 != "graph" && (f.has(p.0) || new && p.0 == "preset"));
    Said {
        ms: if flows { ms(r.delay_ms) } else { "\u{2013}".into() },
        color,
        hole,
        lines: lines.map(|p| (p.1, text(p.0).unwrap_or("\u{2013}".into()))).collect(),
        graph: l.filter(|_| f.has("graph")).map(|l| l.past.clone()).unwrap_or_default(),
    }
}

// ---- Where each thing stands -----------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
struct Text {
    at: (f32, f32),
    size: f32,
    bold: bool,
    color: Rgb,
    text: String,
}

/// All in dots of the screen.
#[derive(Clone, Debug, Default, PartialEq)]
struct Drawing {
    size: (f32, f32),
    texts: Vec<Text>,
    /// A round spot: its middle and how far it reaches.
    spot: Option<(f32, f32, f32)>,
    /// Where the graph is: left, top, width, height.
    graph: Option<(f32, f32, f32, f32)>,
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
    let mut x = pad_x + 13. * z;
    let line = BIG * 1.2 * z;
    x += put((x, pad_y), BIG, true, s.color, &s.ms) + 4. * z;
    x += put((x, pad_y + 10.6 * z), UNIT, false, GREY, "ms");
    let mut right = x;
    let mut y = pad_y + line;
    if flat {
        for (name, value) in &s.lines {
            x += 14. * z;
            x += put((x, pad_y + 11.6 * z), SMALL, false, GREY, name) + 5. * z;
            x += put((x, pad_y + 11.6 * z), SMALL, true, WHITE, value);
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
        let need = |l: &(&str, String)| {
            let (a, b) = (wide(SMALL * z, false, l.0), wide(SMALL * z, true, &l.1));
            pad_x + a + gap + b
        };
        right = s.lines.iter().map(need).fold(right, f32::max);
        if graph {
            right = right.max(pad_x + 96. * z);
        }
        if !s.lines.is_empty() {
            y += 2. * z;
        }
        for (name, value) in &s.lines {
            put((pad_x, y), SMALL, false, GREY, name);
            put((right - wide(SMALL * z, true, value), y), SMALL, true, WHITE, value);
            y += ROW * z;
        }
        if graph {
            y += 4. * z;
            d.graph = Some((pad_x, y, right - pad_x, 24. * z));
            y += 24. * z;
        }
    }
    d.spot = Some((pad_x + 4. * z, pad_y + line * 0.53, 4. * z));
    d.size = ((right + pad_x).ceil(), (y + pad_y).ceil());
    d
}

/// Where its corner goes: `screen` and the result are left, top, right and bottom.
fn corner(place: usize, screen: [i32; 4], size: (i32, i32), edge: i32) -> (i32, i32) {
    let [l, t, r, b] = screen;
    let x = match place % 3 {
        0 => l + edge,
        1 => (l + r - size.0) / 2,
        _ => r - edge - size.0,
    };
    (x, if place < 3 { t + edge } else { b - edge - size.1 })
}

// ---- Drawing ---------------------------------------------------------------------------

/// Rows of pixels from the top, as Windows wants them: blue, green, red, and how solid, with the
/// colours already multiplied by that.
struct Canvas {
    size: (usize, usize),
    dots: Vec<[u8; 4]>,
}

impl Canvas {
    fn new(size: (f32, f32)) -> Self {
        let size = (size.0.max(1.) as usize, size.1.max(1.) as usize);
        Self { size, dots: vec![[0; 4]; size.0 * size.1] }
    }

    fn dot(&mut self, x: usize, y: usize, c: Rgb, how: f32) {
        if x >= self.size.0 || y >= self.size.1 || how <= 0. {
            return;
        }
        let d = &mut self.dots[y * self.size.0 + x];
        let new = [c[2], c[1], c[0], 0xff];
        for (d, n) in d.iter_mut().zip(new) {
            *d = (*d as f32 * (1. - how) + n as f32 * how).round() as u8;
        }
    }

    /// Everything within half a dot of `edge`, which says how far outside a point is.
    fn shape(&mut self, at: [f32; 4], c: Rgb, solid: f32, edge: impl Fn(f32, f32) -> f32) {
        let [l, t, r, b] = at;
        for y in t.max(0.) as usize..(b.ceil().max(0.) as usize).min(self.size.1) {
            for x in l.max(0.) as usize..(r.ceil().max(0.) as usize).min(self.size.0) {
                let out = edge(x as f32 + 0.5, y as f32 + 0.5);
                self.dot(x, y, c, (0.5 - out).clamp(0., 1.) * solid);
            }
        }
    }

    fn back(&mut self, round: f32, solid: f32) {
        let (w, h) = (self.size.0 as f32, self.size.1 as f32);
        let r = round.min(h / 2.);
        self.shape([0., 0., w, h], [0x0c, 0x0f, 0x14], solid, |x, y| {
            let (dx, dy) = ((x - w / 2.).abs() - w / 2. + r, (y - h / 2.).abs() - h / 2. + r);
            dx.max(0.).hypot(dy.max(0.)) + dx.max(dy).min(0.) - r
        });
    }

    fn spot(&mut self, (x, y, r): (f32, f32, f32), c: Rgb) {
        self.shape([x - r - 1., y - r - 1., x + r + 2., y + r + 2.], c, 1., |a, b| (a - x).hypot(b - y) - r);
    }

    fn graph(&mut self, (l, t, w, h): (f32, f32, f32, f32), v: &[f32], c: Rgb, thick: f32) {
        if v.len() < 2 {
            return;
        }
        // From the least to the most, but a calm line stays calm.
        let (min, max) = v.iter().fold((f32::MAX, 0f32), |(a, b), v| (a.min(*v), b.max(*v)));
        let (middle, span) = ((min + max) / 2., (max - min).max(10.) * 1.1);
        let at = |i: usize| {
            let up = (v[i] - middle) / span + 0.5;
            (l + w * i as f32 / (v.len() - 1) as f32, t + h * (1. - up))
        };
        for i in 1..v.len() {
            let (a, b) = (at(i - 1), at(i));
            // Each piece up to where the next one starts, or the joints would be drawn twice.
            let ends =
                [a.0.floor(), t - 2., if i + 1 == v.len() { b.0 + 1. } else { b.0.floor() }, t + h + 2.];
            self.shape(ends, c, 1., |x, y| {
                let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                let s = (((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0., 1.);
                (x - a.0 - dx * s).hypot(y - a.1 - dy * s) - thick / 2.
            });
        }
    }
}

fn draw(d: &Drawing, s: &Said, back: f32, z: f32, write: &mut dyn FnMut(&mut Canvas, &Text)) -> Canvas {
    let mut c = Canvas::new(d.size);
    c.back(14. * z, back);
    if let Some(g) = d.graph {
        c.graph(g, &s.graph, s.color, 1.7 * z);
    }
    if let Some(p) = d.spot {
        c.spot(p, if s.hole { BAD } else { s.color });
    }
    d.texts.iter().for_each(|t| write(&mut c, t));
    c
}

// ---- Keeping it up to date -------------------------------------------------------------

struct Live {
    pane: sys::Pane,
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
        pane: sys::Pane::new(tx),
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
            let said = say(&f, link, accent, hole, &name, new);
            if self.now.as_ref().is_none_or(|n| n.1 != f) {
                self.wide = 0.;
            }
            self.pane.put(&said, &f, &mut self.wide, self.seen);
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

/// Shows it for a moment and looks whether it is on top and out of the way. Gives what it found,
/// and leaves a picture of it.
#[cfg(windows)]
pub fn try_out(picture: &std::path::Path) -> (bool, String) {
    sys::try_out(picture)
}

#[cfg(not(windows))]
mod sys {
    use super::*;
    pub struct Pane;
    impl Pane {
        pub fn new(_: tokio::sync::mpsc::UnboundedSender<()>) -> Self {
            Self
        }
        pub fn put(&mut self, s: &Said, f: &Float, _: &mut f32, _: f32) {
            // Drawn all the same, for the tests.
            let d = lay(s, f.flat, f.has("graph"), f.size, &|z, _, t| z * 0.55 * t.chars().count() as f32);
            draw(&d, s, f.back, f.size, &mut |_, _| ());
            corner(f.place, [0; 4], (0, 0), 0);
        }
        pub fn fade(&mut self, _: f32) {}
    }
}

#[cfg(windows)]
mod sys {
    use super::*;
    use std::collections::HashMap;
    use std::ptr::{null, null_mut};
    use std::sync::OnceLock;
    use tokio::sync::mpsc::UnboundedSender;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    use windows_sys::w;

    /// A picture of Windows that can be written to directly.
    struct Sheet {
        dc: HDC,
        map: HBITMAP,
        was: HGDIOBJ,
        at: *mut [u8; 4],
        size: (i32, i32),
    }

    impl Sheet {
        fn new(size: (i32, i32)) -> Option<Self> {
            let head = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size.0,
                // From the top.
                biHeight: -size.1,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            };
            let i = BITMAPINFO { bmiHeader: head, ..Default::default() };
            // SAFETY: plain calls. What was made is given back in `drop`.
            unsafe {
                let dc = CreateCompatibleDC(null_mut());
                let mut at = null_mut();
                let map = CreateDIBSection(dc, &i, DIB_RGB_COLORS, &mut at, null_mut(), 0);
                if map.is_null() || at.is_null() {
                    DeleteDC(dc);
                    return None;
                }
                Some(Self { dc, map, was: SelectObject(dc, map as _), at: at.cast(), size })
            }
        }

        fn dots(&mut self) -> &mut [[u8; 4]] {
            // SAFETY: Windows is done with it after `GdiFlush`, and it has this many.
            unsafe {
                GdiFlush();
                std::slice::from_raw_parts_mut(self.at, (self.size.0 * self.size.1) as usize)
            }
        }
    }

    impl Drop for Sheet {
        fn drop(&mut self) {
            // SAFETY: made in `new`, once.
            unsafe {
                SelectObject(self.dc, self.was);
                DeleteObject(self.map as _);
                DeleteDC(self.dc);
            }
        }
    }

    struct Pen {
        dc: HDC,
        fonts: HashMap<(i32, bool), HFONT>,
    }

    impl Pen {
        fn take(&mut self, size: f32, bold: bool) {
            let high = size.round() as i32;
            // SAFETY: plain calls. The few fonts stay for as long as the program runs, or until
            // there are too many, as when someone drags the slider for the size.
            unsafe {
                if self.fonts.len() > 24 {
                    SelectObject(self.dc, GetStockObject(SYSTEM_FONT));
                    for (_, f) in self.fonts.drain() {
                        DeleteObject(f as _);
                    }
                }
                let font = *self.fonts.entry((high, bold)).or_insert_with(|| {
                    CreateFontW(
                        -high,
                        0,
                        0,
                        0,
                        if bold { FW_BOLD } else { FW_NORMAL } as i32,
                        0,
                        0,
                        0,
                        DEFAULT_CHARSET as u32,
                        OUT_DEFAULT_PRECIS as u32,
                        CLIP_DEFAULT_PRECIS as u32,
                        ANTIALIASED_QUALITY as u32,
                        0,
                        w!("Figtree"),
                    )
                });
                SelectObject(self.dc, font as _);
            }
        }

        /// How wide each letter is. Digits all get the same room, so numbers do not dance.
        fn steps(&mut self, size: f32, bold: bool, text: &str) -> (Vec<u16>, Vec<i32>, Vec<i32>) {
            self.take(size, bold);
            let wide = |c: u16| {
                let mut s = SIZE::default();
                // SAFETY: one letter, and a structure of ours.
                unsafe { GetTextExtentPoint32W(self.dc, &c, 1, &mut s) };
                s.cx
            };
            let digit = (b'0'..=b'9').map(|c| wide(c as u16)).max().unwrap_or(0);
            let letters: Vec<u16> = text.encode_utf16().collect();
            let own: Vec<i32> = letters.iter().map(|c| wide(*c)).collect();
            let is_digit = |c: &u16| (0x30..0x3a).contains(c);
            let room = letters.iter().zip(&own).map(|(c, w)| if is_digit(c) { digit } else { *w });
            let room = room.collect();
            (letters, own, room)
        }

        fn wide(&mut self, size: f32, bold: bool, text: &str) -> f32 {
            self.steps(size, bold, text).2.iter().sum::<i32>() as f32
        }

        /// Windows draws letters without saying how solid each dot is. White on black tells.
        fn write(&mut self, to: &mut Canvas, t: &Text) {
            let (letters, own, room) = self.steps(t.size, t.bold, &t.text);
            let size = (room.iter().sum::<i32>() + 4, (t.size * 1.5).ceil() as i32);
            let Some(mut sheet) = Sheet::new(size) else { return };
            // SAFETY: plain calls on what lives here.
            unsafe {
                let font = GetCurrentObject(self.dc, OBJ_FONT as u32);
                let was = SelectObject(sheet.dc, font);
                SetTextColor(sheet.dc, 0xff_ffff);
                SetBkMode(sheet.dc, TRANSPARENT as i32);
                let mut x = 2;
                for ((c, own), room) in letters.iter().zip(&own).zip(&room) {
                    TextOutW(sheet.dc, x + (room - own) / 2, 0, c, 1);
                    x += room;
                }
                SelectObject(sheet.dc, was);
            }
            let (left, top) = (t.at.0.round() as i32 - 2, t.at.1.round() as i32);
            let dots = sheet.dots();
            // A little shadow first, for when nothing dark is behind it.
            for (move_by, color, solid) in [(1, [0; 3], 0.55), (0, t.color, 1.)] {
                for (i, d) in dots.iter().enumerate().filter(|d| d.1[1] > 0) {
                    let (x, y) = (left + i as i32 % size.0, top + i as i32 / size.0 + move_by);
                    if x >= 0 && y >= 0 {
                        to.dot(x as usize, y as usize, color, d[1] as f32 / 255. * solid);
                    }
                }
            }
        }
    }

    static CLICK: OnceLock<UnboundedSender<()>> = OnceLock::new();

    unsafe extern "system" fn on(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        match msg {
            // The game keeps the keyboard.
            WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
            WM_LBUTTONUP => {
                if let Some(tx) = CLICK.get() {
                    let _ = tx.send(());
                }
            }
            _ => {}
        }
        // SAFETY: called by Windows with what it wants back.
        unsafe { DefWindowProcW(h, msg, w, l) }
    }

    pub struct Pane {
        window: HWND,
        pen: Pen,
        shown: bool,
        /// Where it stands and what is on it.
        last: Option<(Canvas, (i32, i32))>,
    }

    impl Pane {
        pub fn new(tx: UnboundedSender<()>) -> Self {
            let _ = CLICK.set(tx);
            // SAFETY: plain calls. The class is only made once, after that Windows says no.
            unsafe {
                for f in [crate::FONTS[0], crate::FONTS[3]] {
                    let n = 0u32;
                    AddFontMemResourceEx(f.as_ptr() as _, f.len() as u32, null(), &n);
                }
                let me = GetModuleHandleW(null());
                let class = WNDCLASSW {
                    lpfnWndProc: Some(on),
                    hCursor: LoadCursorW(null_mut(), IDC_HAND),
                    hInstance: me,
                    lpszClassName: w!("zrStreamFloat"),
                    ..Default::default()
                };
                RegisterClassW(&class);
                let how =
                    WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
                let (class, name) = (w!("zrStreamFloat"), w!("zrStream"));
                let window = CreateWindowExW(
                    how,
                    class,
                    name,
                    WS_POPUP,
                    0,
                    0,
                    1,
                    1,
                    null_mut(),
                    null_mut(),
                    me,
                    null(),
                );
                let pen = Pen { dc: CreateCompatibleDC(null_mut()), fonts: HashMap::new() };
                Self { window, pen, shown: false, last: None }
            }
        }

        /// The screen of the window that is in front, without the bar unless a game covers that.
        fn screen(&self) -> [i32; 4] {
            // SAFETY: plain calls with structures made here.
            unsafe {
                let front = GetForegroundWindow();
                let m = MonitorFromWindow(front, MONITOR_DEFAULTTOPRIMARY);
                let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                GetMonitorInfoW(m, &mut i);
                let mut r = RECT::default();
                GetWindowRect(front, &mut r);
                let all = i.rcMonitor;
                let covers =
                    r.left <= all.left && r.top <= all.top && r.right >= all.right && r.bottom >= all.bottom;
                // The desktop itself is as large as the screen too.
                let desktop = front == GetShellWindow() || front.is_null();
                let r = if covers && !desktop { all } else { i.rcWork };
                [r.left, r.top, r.right, r.bottom]
            }
        }

        pub fn put(&mut self, s: &Said, f: &Float, wide: &mut f32, seen: f32) {
            let screen = self.screen();
            // Onto that screen first: its scale may be another.
            let dots = unsafe {
                // SAFETY: plain calls on our window.
                let quiet = SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER;
                if self.last.is_none() {
                    SetWindowPos(self.window, null_mut(), screen[0], screen[1], 0, 0, quiet);
                }
                GetDpiForWindow(self.window).max(96) as f32 / 96.
            };
            // SAFETY: plain calls on our window.
            unsafe {
                let now = GetWindowLongPtrW(self.window, GWL_EXSTYLE);
                let through = WS_EX_TRANSPARENT as isize;
                let new = if f.clicks { now & !through } else { now | through };
                if new != now {
                    SetWindowLongPtrW(self.window, GWL_EXSTYLE, new);
                }
            }
            let z = dots * f.size;
            let pen = std::cell::RefCell::new(&mut self.pen);
            let mut d =
                lay(s, f.flat, f.has("graph"), z, &|size, bold, t| pen.borrow_mut().wide(size, bold, t));
            *wide = wide.max(d.size.0);
            d.size.0 = *wide;
            let c = draw(&d, s, f.back, z, &mut |c, t| pen.borrow_mut().write(c, t));
            let size = (c.size.0 as i32, c.size.1 as i32);
            let at = corner(f.place, screen, size, (14. * dots) as i32);
            self.last = Some((c, at));
            self.fade(seen);
        }

        pub fn fade(&mut self, seen: f32) {
            let Some((c, at)) = &self.last else { return };
            let size = (c.size.0 as i32, c.size.1 as i32);
            // SAFETY: plain calls on our window, with structures that live as long as they take.
            unsafe {
                if seen <= 0. {
                    if self.shown {
                        ShowWindow(self.window, SW_HIDE);
                        self.shown = false;
                    }
                    return;
                }
                let Some(mut sheet) = Sheet::new(size) else { return };
                sheet.dots().copy_from_slice(&c.dots);
                let to = POINT { x: at.0, y: at.1 };
                let (size, from) = (SIZE { cx: size.0, cy: size.1 }, POINT { x: 0, y: 0 });
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: (seen * 255.) as u8,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };
                let w = self.window;
                UpdateLayeredWindow(w, null_mut(), &to, &size, sheet.dc, &from, 0, &blend, ULW_ALPHA);
                // Again each time: a game may have put itself above.
                let quiet = SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
                SetWindowPos(w, HWND_TOPMOST, 0, 0, 0, 0, quiet);
                self.shown = true;
            }
        }
    }

    impl Drop for Pane {
        fn drop(&mut self) {
            // SAFETY: made in `new`, once.
            unsafe { DestroyWindow(self.window) };
        }
    }

    pub fn try_out(picture: &std::path::Path) -> (bool, String) {
        let mut good = true;
        let mut said = String::new();
        let mut saved = vec![];
        let lines = vec![("Dropouts", "3".to_owned()), ("Jitter", "3.6 ms".into())];
        let graph = (0..60).map(|i| 30. + (i as f32 * 0.4).sin() * 6.).collect();
        let s = Said { ms: "38".into(), color: GOOD, hole: false, lines, graph };
        let mut p = Pane::new(tokio::sync::mpsc::unbounded_channel().0);
        for (flat, back, place, clicks) in
            [(false, 0.6, 2, false), (true, 0.6, 4, true), (false, 0., 0, false)]
        {
            let f = Float { flat, back, place, clicks, parts: vec!["graph".into()], ..Default::default() };
            p.put(&s, &f, &mut 0., 1.);
            let (c, at) = p.last.as_ref().expect("just put there");
            // SAFETY: plain calls on our window.
            let (seen, style, under) = unsafe {
                let mut m = MSG::default();
                while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    DispatchMessageW(&m);
                }
                let middle = POINT { x: at.0 + c.size.0 as i32 / 2, y: at.1 + c.size.1 as i32 / 2 };
                let style = GetWindowLongPtrW(p.window, GWL_EXSTYLE) as u32;
                (IsWindowVisible(p.window) != 0, style, WindowFromPoint(middle))
            };
            let top = style & WS_EX_TOPMOST != 0;
            let through = (under != p.window) != clicks;
            let keys = unsafe { GetForegroundWindow() } != p.window;
            let ink = c.dots.iter().filter(|d| d[1] > 150).count();
            good &= seen && top && through && keys && ink > 200;
            said += &format!(
                "{:?} at {at:?}: visible {seen}, on top {top}, clicks go where they should {through}, leaves the keys alone {keys}, {ink} bright dots\n",
                c.size
            );
            saved.push((c.size, c.dots.clone()));
        }
        // One below the other on grey, as a picture any program opens.
        let (w, h): (usize, usize) =
            (saved.iter().map(|s| s.0.0).max().unwrap_or(0), saved.iter().map(|s| s.0.1 + 8).sum());
        let mut all = vec![[0x90u8, 0x80, 0x70, 0xff]; w * h];
        let mut top = 0;
        for ((sw, sh), dots) in &saved {
            for (i, d) in dots.iter().enumerate() {
                let to = &mut all[(top + i / sw) * w + i % sw];
                for c in 0..3 {
                    to[c] = d[c] + (to[c] as u32 * (255 - d[3] as u32) / 255) as u8;
                }
            }
            top += sh + 8;
        }
        let mut file = b"BM".to_vec();
        let n = (w * h * 4) as u32;
        [54 + n, 0, 54, 40, w as u32].iter().for_each(|v| file.extend(v.to_le_bytes()));
        file.extend((-(h as i32)).to_le_bytes());
        [0x20_0001, 0, n, 0, 0, 0, 0u32].iter().for_each(|v| file.extend(v.to_le_bytes()));
        file.extend(all.as_flattened());
        good &= std::fs::write(picture, file).is_ok();
        (good, said)
    }
}

#[cfg(test)]
mod tests {
    use super::{Float, GOOD, Said, Tint, Value, after, corner, draw, lay, presets};

    fn said() -> Said {
        let lines = vec![("Dropouts", "0".into()), ("Held back", "110 ms".into())];
        Said { ms: "24".into(), color: GOOD, hole: false, lines, graph: vec![20., 40., 30.] }
    }

    fn wide(z: f32, _: bool, t: &str) -> f32 {
        z * 0.55 * t.chars().count() as f32
    }

    #[test]
    fn everything_stays_inside_and_nothing_overlaps() {
        for flat in [false, true] {
            for z in [0.7, 1., 2.5] {
                let d = lay(&said(), flat, true, z, &wide);
                let boxes = d.texts.iter().map(|t| {
                    let (x, y) = t.at;
                    [x, y, x + wide(t.size, t.bold, &t.text), y + t.size]
                });
                let g = d.graph.unwrap();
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
    fn it_goes_to_all_six_places() {
        let at = |p| corner(p, [100, 0, 1100, 500], (200, 50), 10);
        assert_eq!([at(0), at(1), at(2)], [(110, 10), (500, 10), (890, 10)]);
        assert_eq!([at(3), at(4), at(5)], [(110, 440), (500, 440), (890, 440)]);
    }

    #[test]
    fn colours_never_shine_through_what_is_solid() {
        let s = said();
        let d = lay(&s, false, true, 1., &wide);
        let c = draw(&d, &s, 0.6, 1., &mut |_, _| ());
        // Windows shows nonsense where a colour is stronger than it is solid.
        assert!(c.dots.iter().all(|d| d[..3].iter().all(|v| *v <= d[3])));
        assert_eq!(c.dots[0], [0; 4], "round corners");
        assert!(c.dots.iter().any(|d| d[3] == 255 && d[1] == GOOD[1]), "the spot");
        assert!(draw(&d, &s, 0., 1., &mut |_, _| ()).dots.iter().filter(|d| d[3] == 0).count() > 1000);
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
            quick: vec!["game".into()],
            clicks: true,
        };
        assert_eq!(Float::of(&f.to_json()), f);
        assert_eq!(Float::of(&Value::Null), Float::default());
    }
}
