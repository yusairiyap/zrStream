//! A small picture on top of everything, also of a game: see float.rs and osd.rs.
//!
//! A plain window of its own that never has the keyboard. It is drawn by Windows' oldest means and
//! only when something changes, so a game does not notice. Nothing is put into the game itself,
//! which some would take for cheating. That is why a game that has the screen all to itself
//! (exclusive fullscreen) hides it.

pub type Rgb = [u8; 3];
pub const WHITE: Rgb = [0xff; 3];
pub const GREY: Rgb = [0xb4, 0xbc, 0xc8];
pub const GOOD: Rgb = [0x4f, 0xc9, 0x8a];
pub const WARN: Rgb = [0xf0, 0xb0, 0x4a];
pub const BAD: Rgb = [0xff, 0x7a, 0x85];

#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    pub at: (f32, f32),
    pub size: f32,
    pub bold: bool,
    pub color: Rgb,
    pub text: String,
}

/// Where its corner goes: `screen` and the result are left, top, right and bottom.
pub fn corner(place: usize, screen: [i32; 4], size: (i32, i32), edge: i32) -> (i32, i32) {
    let [l, t, r, b] = screen;
    let x = match place % 3 {
        0 => l + edge,
        1 => (l + r - size.0) / 2,
        _ => r - edge - size.0,
    };
    (x, if place < 3 { t + edge } else { b - edge - size.1 })
}

/// Rows of pixels from the top, as Windows wants them: blue, green, red, and how solid, with the
/// colours already multiplied by that.
#[derive(Clone)]
pub struct Canvas {
    pub size: (usize, usize),
    pub dots: Vec<[u8; 4]>,
}

impl Canvas {
    pub fn new(size: (f32, f32)) -> Self {
        let size = (size.0.max(1.) as usize, size.1.max(1.) as usize);
        Self { size, dots: vec![[0; 4]; size.0 * size.1] }
    }

    pub fn dot(&mut self, x: usize, y: usize, c: Rgb, how: f32) {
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
    pub fn shape(&mut self, at: [f32; 4], c: Rgb, solid: f32, edge: impl Fn(f32, f32) -> f32) {
        let [l, t, r, b] = at;
        for y in t.max(0.) as usize..(b.ceil().max(0.) as usize).min(self.size.1) {
            for x in l.max(0.) as usize..(r.ceil().max(0.) as usize).min(self.size.0) {
                let out = edge(x as f32 + 0.5, y as f32 + 0.5);
                self.dot(x, y, c, (0.5 - out).clamp(0., 1.) * solid);
            }
        }
    }

    pub fn back(&mut self, round: f32, solid: f32) {
        let (w, h) = (self.size.0 as f32, self.size.1 as f32);
        self.shape([0., 0., w, h], [0x0c, 0x0f, 0x14], solid, from_box([0., 0., w, h], round));
    }

    /// A battery: left, top, width and height, how full it is, 0 to 1, and the colour of that.
    pub fn battery(&mut self, [x, y, w, h]: [f32; 4], full: f32, c: Rgb) {
        let (line, nub) = (h * 0.11, h * 0.14);
        let body = [x, y, w - nub * 1.6, h];
        let edge = from_box(body, h * 0.3);
        let all = [x, y, x + w, y + h];
        self.shape(all, GREY, 1., |a, b| (edge(a, b) + line / 2.).abs() - line / 2.);
        let gap = line * 2.1;
        let inside = [x + gap, y + gap, (body[2] - gap * 2.) * full.clamp(0.08, 1.), h - gap * 2.];
        self.shape(all, c, 1., from_box(inside, h * 0.14));
        self.shape(all, GREY, 1., from_box([x + w - nub, y + h * 0.32, nub, h * 0.36], nub / 2.));
    }

    /// A line with round ends.
    pub fn stroke(&mut self, a: (f32, f32), b: (f32, f32), c: Rgb, solid: f32, thick: f32) {
        let r = thick / 2.;
        let at = [a.0.min(b.0) - r - 1., a.1.min(b.1) - r - 1., a.0.max(b.0) + r + 2., a.1.max(b.1) + r + 2.];
        self.shape(at, c, solid, |x, y| from_line((x, y), a, b) - r);
    }

    /// Part of a ring: its middle and how large, and from where to where, as shares of the way round
    /// from the top.
    pub fn arc(&mut self, at: (f32, f32, f32), from: f32, to: f32, c: Rgb, solid: f32, thick: f32) {
        use std::f32::consts::TAU;
        let ((x, y, r), h) = (at, thick / 2.);
        let end = |t: f32| (x + (t * TAU).sin() * r, y - (t * TAU).cos() * r);
        let (a, b, far) = (end(from), end(to), r + h + 1.);
        self.shape([x - far, y - far, x + far + 1., y + far + 1.], c, solid, |px, py| {
            let t = ((px - x).atan2(y - py) / TAU).rem_euclid(1.);
            if to - from >= 1. || (from..=to).contains(&t) {
                ((px - x).hypot(py - y) - r).abs() - h
            } else {
                (px - a.0).hypot(py - a.1).min((px - b.0).hypot(py - b.1)) - h
            }
        });
    }

    /// All between these corners.
    pub fn solid(&mut self, all: &[(f32, f32)], c: Rgb) {
        let far = |f: fn(f32, f32) -> f32, d: f32| all.iter().fold((d, d), |m, p| (f(m.0, p.0), f(m.1, p.1)));
        let ((l, t), (r, b)) = (far(f32::min, f32::MAX), far(f32::max, 0.));
        self.shape([l - 1., t - 1., r + 1., b + 1.], c, 1., |x, y| {
            let (mut near, mut inside) = (f32::MAX, false);
            for (i, a) in all.iter().enumerate() {
                let b = all[(i + 1) % all.len()];
                near = near.min(from_line((x, y), *a, b));
                // Each side that is crossed on the way out turns in into out.
                if (a.1 > y) != (b.1 > y) && x < a.0 + (y - a.1) / (b.1 - a.1) * (b.0 - a.0) {
                    inside = !inside;
                }
            }
            if inside { -near } else { near }
        });
    }

    pub fn spot(&mut self, (x, y, r): (f32, f32, f32), c: Rgb) {
        self.shape([x - r - 1., y - r - 1., x + r + 2., y + r + 2.], c, 1., |a, b| (a - x).hypot(b - y) - r);
    }

    pub fn graph(&mut self, (l, t, w, h): (f32, f32, f32, f32), v: &[f32], c: Rgb, thick: f32) {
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
            self.shape(ends, c, 1., |x, y| from_line((x, y), a, b) - thick / 2.);
        }
    }
}

/// How far a point is outside a box with round corners: left, top, width and height.
fn from_box([l, t, w, h]: [f32; 4], round: f32) -> impl Fn(f32, f32) -> f32 {
    let r = round.min(h / 2.).min(w / 2.);
    move |x, y| {
        let (dx, dy) = ((x - l - w / 2.).abs() - w / 2. + r, (y - t - h / 2.).abs() - h / 2. + r);
        dx.max(0.).hypot(dy.max(0.)) + dx.max(dy).min(0.) - r
    }
}

/// How far a point is from the line between two others.
fn from_line((x, y): (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let s = (((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0., 1.);
    (x - a.0 - dx * s).hypot(y - a.1 - dy * s)
}

/// Knows letters.
pub trait Ink {
    fn wide(&mut self, size: f32, bold: bool, text: &str) -> f32;
    fn write(&mut self, to: &mut Canvas, t: &Text);
}

/// Letters that are only as wide as they would be, where there is no Windows to draw them.
#[cfg(any(test, not(windows)))]
pub struct Plain;

#[cfg(any(test, not(windows)))]
impl Ink for Plain {
    fn wide(&mut self, size: f32, _: bool, text: &str) -> f32 {
        size * 0.55 * text.chars().count() as f32
    }
    fn write(&mut self, _: &mut Canvas, _: &Text) {}
}

/// How it stands on the screen.
#[derive(Clone, Copy, Debug)]
pub struct Stand {
    /// Which of the six places, from the top left to the bottom right.
    pub place: usize,
    /// How far from the edge, in points.
    pub edge: f32,
    /// A click is for us and not for what is below.
    pub clicks: bool,
}

#[cfg(not(windows))]
pub use none::Pane;
#[cfg(windows)]
pub use sys::{Pane, picture};

#[cfg(not(windows))]
mod none {
    use super::*;

    pub struct Pane;

    impl Pane {
        pub fn new(_: Option<tokio::sync::mpsc::UnboundedSender<()>>) -> Self {
            Self
        }
        pub fn put(&mut self, at: Stand, _: f32, draw: &mut dyn FnMut(f32, &mut dyn Ink) -> Canvas) {
            // Drawn all the same, for the tests.
            draw(1., &mut Plain);
            let _ = (corner(at.place, [0; 4], (0, 0), at.edge as i32), at.clicks);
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
    }

    impl Ink for Pen {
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
        pub(super) window: HWND,
        pen: Pen,
        shown: bool,
        /// Where it stands and what is on it, and which way it comes from.
        pub last: Option<(Canvas, (i32, i32), i32)>,
    }

    impl Pane {
        pub fn new(click: Option<UnboundedSender<()>>) -> Self {
            if let Some(tx) = click {
                let _ = CLICK.set(tx);
            }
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

        /// `draw` is told how many dots a point has.
        pub fn put(&mut self, at: Stand, seen: f32, draw: &mut dyn FnMut(f32, &mut dyn Ink) -> Canvas) {
            let screen = self.screen();
            // Onto that screen first: its scale may be another.
            let dots = unsafe {
                // SAFETY: plain calls on our window.
                let quiet = SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER;
                if !self.shown {
                    SetWindowPos(self.window, null_mut(), screen[0], screen[1], 0, 0, quiet);
                }
                GetDpiForWindow(self.window).max(96) as f32 / 96.
            };
            // SAFETY: plain calls on our window.
            unsafe {
                let now = GetWindowLongPtrW(self.window, GWL_EXSTYLE);
                let through = WS_EX_TRANSPARENT as isize;
                let new = if at.clicks { now & !through } else { now | through };
                if new != now {
                    SetWindowLongPtrW(self.window, GWL_EXSTYLE, new);
                }
            }
            let c = draw(dots, &mut self.pen);
            let size = (c.size.0 as i32, c.size.1 as i32);
            let from = (if at.place < 3 { -12. } else { 12. } * dots) as i32;
            self.last = Some((c, corner(at.place, screen, size, (at.edge * dots) as i32), from));
            self.fade(seen);
        }

        /// How much of it is seen. On its way it moves a little too, from the edge it is at.
        pub fn fade(&mut self, seen: f32) {
            let Some((c, at, from)) = &self.last else { return };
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
                let away = (*from as f32 * (1. - seen)).round() as i32;
                let to = POINT { x: at.0, y: at.1 + away };
                let (size, zero) = (SIZE { cx: size.0, cy: size.1 }, POINT { x: 0, y: 0 });
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: (seen * 255.) as u8,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };
                let w = self.window;
                UpdateLayeredWindow(w, null_mut(), &to, &size, sheet.dc, &zero, 0, &blend, ULW_ALPHA);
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

    /// What Windows has to say to the windows of this thread.
    pub fn pump() {
        // SAFETY: plain calls with a structure made here.
        unsafe {
            let mut m = MSG::default();
            while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&m);
            }
        }
    }

    impl Pane {
        /// For a trial: whether it is seen, on top, out of the way of clicks and keys, and how much
        /// bright there is on it.
        pub fn check(&self, clicks: bool) -> (bool, String) {
            pump();
            let (c, at, _) = self.last.as_ref().expect("put there before");
            // SAFETY: plain calls on our window.
            let (seen, style, under, front) = unsafe {
                let middle = POINT { x: at.0 + c.size.0 as i32 / 2, y: at.1 + c.size.1 as i32 / 2 };
                let style = GetWindowLongPtrW(self.window, GWL_EXSTYLE) as u32;
                (IsWindowVisible(self.window) != 0, style, WindowFromPoint(middle), GetForegroundWindow())
            };
            let top = style & WS_EX_TOPMOST != 0;
            let through = (under != self.window) != clicks;
            let keys = front != self.window;
            let ink = c.dots.iter().filter(|d| d[1] > 150).count();
            (
                seen && top && through && keys && ink > 40,
                format!(
                    "{:?} at {at:?}: visible {seen}, on top {top}, clicks go where they should {through}, leaves the keys alone {keys}, {ink} bright dots\n",
                    c.size
                ),
            )
        }
    }

    /// One below the other on grey, as a picture any program opens.
    pub fn picture(at: &std::path::Path, all: &[Canvas]) -> bool {
        let (w, h): (usize, usize) =
            (all.iter().map(|s| s.size.0).max().unwrap_or(0), all.iter().map(|s| s.size.1 + 8).sum());
        let mut sheet = vec![[0x90u8, 0x80, 0x70, 0xff]; w * h];
        let mut top = 0;
        for c in all {
            let (sw, sh) = c.size;
            for (i, d) in c.dots.iter().enumerate() {
                let to = &mut sheet[(top + i / sw) * w + i % sw];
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
        file.extend(sheet.as_flattened());
        std::fs::write(at, file).is_ok()
    }
}
