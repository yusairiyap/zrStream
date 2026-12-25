//! Colours, accents and the animated switch between them.
//!
//! `Skin` is the whole palette. Everything else, including the component
//! library's theme, is derived from it, so a blend of two skins is a valid
//! frame of the light/dark or accent transition.

use crate::hub::{Look, Mood};
use crate::ui::*;
use gpui_kit::component::{Theme, ThemeMode, scroll};
use std::time::{Duration, Instant};

pub const UI_FONT: &str = "Figtree";

/// Name, colour on dark, colour on light.
pub const ACCENTS: [(&str, u32, u32); 7] = [
    ("Ember", 0xff8f5a, 0xc2491d),
    ("Hibiscus", 0xf4647d, 0xd0304f),
    ("Mango", 0xf6a83c, 0xa96200),
    ("Pandan", 0x55c485, 0x1f7f4b),
    ("Orchid", 0xb78cf5, 0x7a48cf),
    ("Cobalt", 0x6c9bff, 0x2b5fd9),
    ("Lagoon", 0x35b6d1, 0x0f7f9b),
];

/// What the greys lean towards: name, a card on dark, a card on light. The first is the palette
/// as it is written below.
pub const BASES: [(&str, u32, u32); 7] = [
    ("Slate", 0x212939, 0xfafbfd),
    ("Graphite", 0x262626, 0xfafafa),
    ("Ink", 0x14161b, 0xffffff),
    ("Tide", 0x18303a, 0xf3fafc),
    ("Moss", 0x1e2d26, 0xf4faf6),
    ("Plum", 0x2c2339, 0xfaf6fd),
    ("Cocoa", 0x312823, 0xfdf9f4),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Skin {
    /// Window backdrop, between the cards. See-through when the window is frosted.
    pub bg: Hsla,
    /// The side panes: `well`, or see-through when the window is frosted.
    pub glass: Hsla,
    /// Cards: panes, sidebar.
    pub surface: Hsla,
    /// A step down from a card: tab strips, code, the response, the sidebar.
    pub well: Hsla,
    /// Inputs, hovered rows, chips.
    pub raised: Hsla,
    pub border: Hsla,
    pub text: Hsla,
    pub muted: Hsla,
    pub accent: Hsla,
    /// Text on top of `accent`.
    pub on_accent: Hsla,
    /// Sound that comes in. What goes out has the accent.
    pub incoming: Hsla,
    pub good: Hsla,
    pub warn: Hsla,
    pub bad: Hsla,
    /// Chart hues, colour-blind checked for each surface.
    pub hues: [Hsla; 6],
    pub dark: bool,
}

impl Global for Skin {}

fn c(hex: u32) -> Hsla {
    rgb(hex).into()
}

/// Relative luminance, 0 to 1: how bright a colour looks.
fn light(x: Hsla) -> f32 {
    let c = x.to_rgb();
    let f = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b)
}

fn accent_of(name: &str, dark: bool) -> Hsla {
    named(&ACCENTS, name, dark).unwrap_or(c(0xff8f5a))
}

/// The accent as it is on dark, in red, green and blue.
pub fn accent_rgb(name: &str) -> [u8; 3] {
    let c = accent_of(name, true).to_rgb();
    [c.r, c.g, c.b].map(|v| (v * 255.).round() as u8)
}

/// A colour of a palette, or any as `#rrggbb`.
fn named(all: &[(&str, u32, u32)], name: &str, dark: bool) -> Option<Hsla> {
    if let Some((_, d, l)) = all.iter().find(|a| a.0 == name) {
        return Some(c(if dark { *d } else { *l }));
    }
    let hex = name.strip_prefix('#').filter(|h| h.len() == 6)?;
    u32::from_str_radix(hex, 16).ok().map(c)
}

impl Skin {
    pub fn new(dark: bool, accent: &str, base: &str) -> Self {
        let k = Self::slate(dark, accent);
        match named(&BASES, base, dark).filter(|_| base != BASES[0].0) {
            Some(b) => k.lean(b),
            None => k,
        }
    }

    /// Give the greys the hue of `base`, and cards its lightness as far as text on them stays
    /// easy to read. The steps between the shades stay the same.
    fn lean(self, base: Hsla) -> Self {
        let (low, high, most) = if self.dark { (0.07, 0.2, 0.45) } else { (0.95, 1., 0.7) };
        let shift = base.l.clamp(low, high) - self.surface.l;
        let strength = base.s.min(most) / self.surface.s;
        let shade = |x: Hsla, shift: f32| {
            let as_bright = light(Hsla { l: (x.l + shift).clamp(0.02, 1.), ..x });
            // Yellow looks far brighter than blue of the same lightness, so look for the
            // lightness that is as bright. Contrast then stays what it was.
            let mut new = Hsla { h: base.h, s: (x.s * strength).min(most), ..x };
            let (mut low, mut high) = (0., 1.);
            for _ in 0..12 {
                new.l = (low + high) / 2.;
                if light(new) < as_bright { low = new.l } else { high = new.l }
            }
            new
        };
        Self {
            bg: shade(self.bg, shift),
            glass: shade(self.glass, shift),
            surface: shade(self.surface, shift),
            well: shade(self.well, shift),
            raised: shade(self.raised, shift),
            border: shade(self.border, shift),
            text: shade(self.text, 0.),
            muted: shade(self.muted, 0.),
            ..self
        }
    }

    fn slate(dark: bool, accent: &str) -> Self {
        let accent = accent_of(accent, dark);
        let on_accent = if light(accent) > 0.3 { c(0x101624) } else { c(0xffffff) };
        // Always a colour well away from the accent.
        let cool = (0.38..0.7).contains(&accent.h);
        let incoming = c(match (dark, cool) {
            (true, false) => 0x4ecbd6,
            (false, false) => 0x0d7f8c,
            (true, true) => 0xffa36b,
            (false, true) => 0xb84e16,
        });
        if dark {
            Self {
                bg: c(0x10151f),
                surface: c(0x212939),
                glass: c(0x191f2d),
                well: c(0x191f2d),
                raised: c(0x2e394e),
                border: c(0x3a4660),
                // Short of white: thin light text on a dark card glares.
                text: c(0xd6dce9),
                muted: c(0x9caac4),
                accent,
                on_accent,
                incoming,
                good: c(0x4fc98a),
                warn: c(0xf0b04a),
                bad: c(0xff7a85),
                hues: [0x3987e5, 0xd95926, 0x199e70, 0xc98500, 0xd55181, 0x9085e9].map(c),
                dark,
            }
        } else {
            Self {
                bg: c(0xe2e7ef),
                surface: c(0xfafbfd),
                glass: c(0xeff2f7),
                well: c(0xeff2f7),
                raised: c(0xe3e9f2),
                border: c(0xccd5e3),
                text: c(0x1b2437),
                muted: c(0x5b6982),
                accent,
                on_accent,
                incoming,
                good: c(0x1d8a55),
                warn: c(0xa86600),
                bad: c(0xcf3044),
                hues: [0x2a78d6, 0xeb6834, 0x1baf7a, 0xeda100, 0xe87ba4, 0x4a3aa7].map(c),
                dark,
            }
        }
    }

    /// Let what is behind the window through. The request, code and answers stay solid, so
    /// they read the same over anything. `clash`: Windows is light and the app dark, or the
    /// other way round. Its glass then works against the text, so less of it shows.
    fn frost(self, clash: bool) -> Self {
        let (bg, glass) = if clash { (0.86, 0.7) } else { (0.62, 0.5) };
        Self { bg: self.bg.alpha(bg), glass: self.glass.alpha(glass), ..self }
    }

    /// What to paint behind everything: nothing when the glass has the colour already.
    pub fn backdrop(&self) -> Hsla {
        if self.bg.a < 1. && crate::frost::TINTED { self.bg.alpha(0.) } else { self.bg }
    }

    fn of(s: &Look, cx: &App) -> Self {
        let dark = wants_dark(s.mood, cx);
        let k = Self::new(dark, &s.accent, &s.base);
        if s.frosted { k.frost(dark != wants_dark(Mood::System, cx)) } else { k }
    }

    fn blend(a: &Self, b: &Self, t: f32) -> Self {
        let m = |x: Hsla, y: Hsla| {
            let (x, y) = (x.to_rgb(), y.to_rgb());
            let l = |p: f32, q: f32| p + (q - p) * t;
            Hsla::from(Rgba { r: l(x.r, y.r), g: l(x.g, y.g), b: l(x.b, y.b), a: l(x.a, y.a) })
        };
        Self {
            bg: m(a.bg, b.bg),
            glass: m(a.glass, b.glass),
            surface: m(a.surface, b.surface),
            well: m(a.well, b.well),
            raised: m(a.raised, b.raised),
            border: m(a.border, b.border),
            text: m(a.text, b.text),
            muted: m(a.muted, b.muted),
            accent: m(a.accent, b.accent),
            on_accent: m(a.on_accent, b.on_accent),
            incoming: m(a.incoming, b.incoming),
            good: m(a.good, b.good),
            warn: m(a.warn, b.warn),
            bad: m(a.bad, b.bad),
            hues: std::array::from_fn(|i| m(a.hues[i], b.hues[i])),
            dark: if t < 0.5 { a.dark } else { b.dark },
        }
    }
}

pub fn skin(cx: &App) -> Skin {
    *cx.global::<Skin>()
}

pub fn wants_dark(look: Mood, cx: &App) -> bool {
    match look {
        Mood::Light => false,
        Mood::Dark => true,
        Mood::System => {
            matches!(cx.window_appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark)
        }
    }
}

pub fn init(s: &Look, cx: &mut App) {
    let skin = Skin::of(s, cx);
    cx.set_global(skin);
    install(skin, s, cx);
}

/// Take on a skin. The glass behind the window has its colour too, so both change together.
fn wear(from: Skin, k: Skin, s: &Look, cx: &mut App) {
    cx.set_global(k);
    install(k, s, cx);
    if from.bg != k.bg {
        // Later: a click in the window may have led here, and it cannot be updated twice at once.
        cx.defer(move |cx| {
            for w in cx.windows() {
                let _ = w.update(cx, |_, w, _| crate::frost::backdrop(w, k.bg, from.bg.a >= 1.));
            }
        });
    }
}

struct Fade(#[allow(dead_code)] Task<()>);
impl Global for Fade {}

/// Move to the look described by `s`, fading over a quarter of a second.
pub fn apply(s: &Look, cx: &mut App) {
    let from = skin(cx);
    let to = Skin::of(s, cx);
    let s = s.clone();
    if from == to || !s.animations {
        wear(from, to, &s, cx);
        return;
    }
    let start = Instant::now();
    let task = cx.spawn(async move |cx| {
        loop {
            let t = (start.elapsed().as_secs_f32() / 0.28).min(1.0);
            let eased = t * t * (3.0 - 2.0 * t);
            cx.update(|cx| {
                let k = if t >= 1.0 { to } else { Skin::blend(&from, &to, eased) };
                wear(skin(cx), k, &s, cx);
            });
            if t >= 1.0 {
                break;
            }
            cx.background_executor().timer(Duration::from_millis(16)).await;
        }
    });
    cx.set_global(Fade(task));
}

/// Project a skin onto the component library.
fn install(k: Skin, s: &Look, cx: &mut App) {
    // Dialogs, menus and messages move by themselves, unless told otherwise.
    use gpui_kit::base::{ReduceMotionPreference, set_reduce_motion_preference};
    let motion = if s.animations { ReduceMotionPreference::System } else { ReduceMotionPreference::Reduce };
    set_reduce_motion_preference(motion, cx);
    let mode = if k.dark { ThemeMode::Dark } else { ThemeMode::Light };
    if Theme::global(cx).mode != mode {
        Theme::change(mode, None, cx);
    }
    let scale = s.scale;
    Theme::update(cx, |t| {
        t.font_family = UI_FONT.into();
        t.font_size = px(15. * scale);
        t.radius = px(7.);
        t.radius_lg = px(12.);
        t.shadow = false;
        t.scrollbar_mode = scroll::ScrollbarMode::Hover;

        let c = &mut t.colors;
        c.background = k.surface;
        c.foreground = k.text;
        c.border = k.border;
        c.input = k.border;
        c.window_border = k.border;
        c.muted = k.raised;
        c.muted_foreground = k.muted;
        c.accent = k.raised;
        c.accent_foreground = k.text;
        c.popover = k.surface;
        c.popover_foreground = k.text;
        c.primary = k.accent;
        c.primary_hover = k.accent.opacity(0.88);
        c.primary_active = k.accent.opacity(0.76);
        c.primary_foreground = k.on_accent;
        c.button_primary = c.primary;
        c.button_primary_hover = c.primary_hover;
        c.button_primary_active = c.primary_active;
        c.button_primary_foreground = k.on_accent;
        c.secondary = k.raised;
        c.secondary_hover = k.border;
        c.secondary_active = k.border;
        c.secondary_foreground = k.text;
        c.button = k.raised;
        c.button_hover = k.border;
        c.button_active = k.border;
        c.button_foreground = k.text;
        c.button_secondary = k.raised;
        c.button_secondary_hover = k.border;
        c.button_secondary_active = k.border;
        c.button_secondary_foreground = k.text;
        c.danger = k.bad;
        c.success = k.good;
        c.warning = k.warn;
        c.info = k.accent;
        c.ring = k.accent.opacity(0.55);
        c.caret = k.accent;
        c.selection = k.accent.opacity(0.28);
        c.link = k.accent;
        c.link_hover = k.accent;
        c.progress_bar = k.accent;
        c.slider_bar = k.accent;
        c.slider_thumb = k.on_accent;
        c.switch = k.border;
        c.title_bar = k.bg;
        c.title_bar_border = k.bg;
        c.list = k.surface;
        c.list_hover = k.raised;
        c.list_active = k.accent.opacity(0.16);
        c.scrollbar = k.surface.opacity(0.);
        c.scrollbar_thumb = k.muted.opacity(0.35);
        c.scrollbar_thumb_hover = k.muted.opacity(0.6);
        c.overlay = c.overlay.alpha(if k.dark { 0.55 } else { 0.3 });
        c.chart_grid = k.border.opacity(0.7);
        c.chart_1 = k.hues[0];
        c.chart_2 = k.hues[1];
        c.chart_3 = k.hues[2];
        c.chart_4 = k.hues[3];
        c.chart_5 = k.hues[4];
    });
}

#[cfg(test)]
mod tests {
    use super::{BASES, Skin, light};
    use gpui_kit::Hsla;

    #[test]
    fn frost_leaves_the_work_solid() {
        for dark in [true, false] {
            let k = Skin::new(dark, "Ember", "Slate").frost(false);
            assert!(k.bg.a < 1. && k.glass.a < 1.);
            assert_eq!((k.surface.a, k.well.a, k.raised.a, k.text.a), (1., 1., 1., 1.));
        }
    }

    /// Whatever base someone picks, text stays readable on every shade it is put on.
    #[test]
    fn text_reads_on_any_base() {
        let ratio = |a: Hsla, b: Hsla| {
            let (a, b) = (light(a), light(b));
            (a.max(b) + 0.05) / (a.min(b) + 0.05)
        };
        let own = ["#000000", "#ffffff", "#ff0000", "#00ff00", "#0000ff", "#ffff00", "#808080", "#nope"];
        for base in BASES.iter().map(|b| b.0).chain(own) {
            for dark in [true, false] {
                let k = Skin::new(dark, "Ember", base);
                for (name, on) in
                    [("bg", k.bg), ("surface", k.surface), ("well", k.well), ("raised", k.raised)]
                {
                    let (text, muted) = (ratio(k.text, on), ratio(k.muted, on));
                    assert!(text > 7. && muted > 3.5, "{base} dark {dark} on {name}: {text:.1} {muted:.1}");
                }
                assert_ne!(k.surface, k.well);
            }
        }
        assert_eq!(Skin::new(true, "Ember", "#nope"), Skin::new(true, "Ember", "Slate"));
    }
}
