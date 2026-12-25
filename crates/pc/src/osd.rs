//! The volume panel: shows for a moment how loud it is now, over any program, when that changes.
//! Windows' own one looks the same for everybody, and does not know about the other device.
//!
//! It has a thread of its own that sleeps until something happens, and then draws in step with the
//! screen, whatever the window is busy with.

use crate::pane::{Canvas, GREY, Ink, Rgb, Text, WHITE};
use crate::ui::*;
use serde_json::{Value, json};

/// Whether this system can do it. In tests the settings for it are there everywhere.
pub const THERE: bool = cfg!(any(windows, test, feature = "demo"));

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Shape {
    #[default]
    Bar,
    Tall,
    Ring,
}

pub const SHAPES: [(Shape, &str); 3] = [(Shape::Bar, "Bar"), (Shape::Tall, "Upright"), (Shape::Ring, "Ring")];

#[derive(Clone, Debug, PartialEq)]
pub struct Osd {
    pub on: bool,
    pub shape: Shape,
    /// Which of the six places, from the top left to the bottom right.
    pub place: usize,
    pub size: f32,
    /// How dark it is behind it.
    pub back: f32,
    /// In the accent, or in white.
    pub accent: bool,
    /// Say whose volume it is.
    pub name: bool,
    /// How long it stays, in seconds.
    pub stays: f32,
}

impl Default for Osd {
    fn default() -> Self {
        Self {
            on: false,
            shape: Shape::Bar,
            place: 4,
            size: 1.,
            back: 0.8,
            accent: true,
            name: true,
            stays: 1.5,
        }
    }
}

impl Osd {
    pub fn to_json(&self) -> Value {
        json!({
            "on": self.on, "shape": SHAPES.iter().position(|s| s.0 == self.shape), "place": self.place,
            "size": self.size, "back": self.back, "accent": self.accent, "name": self.name,
            "stays": self.stays,
        })
    }

    pub fn of(v: &Value) -> Self {
        let d = Self::default();
        let flag = |k: &str, d: bool| v[k].as_bool().unwrap_or(d);
        let number = |k: &str, d: f32| v[k].as_f64().map_or(d, |n| n as f32);
        let index = |k: &str, d: usize| v[k].as_u64().map_or(d, |n| n as usize);
        Self {
            on: flag("on", d.on),
            shape: SHAPES.get(index("shape", 0)).map_or(d.shape, |s| s.0),
            place: index("place", d.place).min(5),
            size: number("size", d.size).clamp(0.5, 2.5),
            back: number("back", d.back).clamp(0., 1.),
            accent: flag("accent", d.accent),
            name: flag("name", d.name),
            stays: number("stays", d.stays).clamp(0.5, 5.),
        }
    }
}

/// Do as the settings say. While they are open, each change shows what it does.
pub fn install(cx: &mut App) {
    if !cfg!(windows) {
        return;
    }
    let mut was = None;
    let mut follow = move |cx: &mut App| {
        let l = crate::hub::look(cx);
        let now = (l.osd.clone(), crate::theme::accent_rgb(&l.accent), l.animations);
        if was.as_ref() != Some(&now) {
            #[cfg(windows)]
            set(&now.0, now.1, now.2, was.is_some());
            was = Some(now);
        }
    };
    follow(cx);
    cx.observe(&crate::hub::hub(cx), move |_, cx| follow(cx)).detach();
}

// ---- Drawing ---------------------------------------------------------------------------

/// How loud, whether silent all the same, and whose volume that is.
#[derive(Clone, Debug, Default, PartialEq)]
struct Loud {
    level: f32,
    mute: bool,
    whose: String,
}

/// `z` is a point in dots.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn draw(l: &Loud, o: &Osd, accent: Rgb, z: f32, ink: &mut dyn Ink) -> Canvas {
    let color = match o.accent {
        _ if l.mute => GREY,
        true => accent,
        false => WHITE,
    };
    let number = format!("{:.0}", l.level * 100.);
    let name = (o.name && o.shape != Shape::Tall && !l.whose.is_empty()).then_some(l.whose.as_str());
    let rest = |c: &mut Canvas, a, b, thick| c.stroke(a, b, WHITE, 0.2, thick);
    match o.shape {
        Shape::Bar => {
            let high = if name.is_some() { 64. } else { 48. };
            let mut c = Canvas::new((268. * z, high * z));
            c.back(18. * z, o.back);
            let y = (high - 24.) * z;
            speaker(&mut c, (28. * z, high / 2. * z), 24. * z, l, WHITE);
            let (a, b) = (54. * z, 206. * z);
            rest(&mut c, (a, y), (b, y), 7. * z);
            if l.level > 0.002 {
                c.stroke((a, y), (a + (b - a) * l.level, y), color, 1., 7. * z);
            }
            let size = 15. * z;
            let wide = ink.wide(size, true, &number);
            let at = (250. * z - wide, y - size * 0.62);
            ink.write(&mut c, &Text { at, size, bold: true, color: WHITE, text: number });
            if let Some(n) = name {
                let text = fit(n, 12. * z, (b - a) + 8. * z, ink);
                let at = (a - 3. * z, 12. * z);
                ink.write(&mut c, &Text { at, size: 12. * z, bold: false, color: GREY, text });
            }
            c
        }
        Shape::Tall => {
            let mut c = Canvas::new((54. * z, 214. * z));
            c.back(18. * z, o.back);
            let size = 15. * z;
            let wide = ink.wide(size, true, &number);
            let at = ((54. * z - wide) / 2., 11. * z);
            ink.write(&mut c, &Text { at, size, bold: true, color: WHITE, text: number });
            let (x, a, b) = (27. * z, 166. * z, 44. * z);
            rest(&mut c, (x, a), (x, b), 7. * z);
            if l.level > 0.002 {
                c.stroke((x, a), (x, a + (b - a) * l.level), color, 1., 7. * z);
            }
            speaker(&mut c, (26. * z, 191. * z), 22. * z, l, WHITE);
            c
        }
        Shape::Ring => {
            let high = if name.is_some() { 138. } else { 116. };
            let mut c = Canvas::new((116. * z, high * z));
            c.back(22. * z, o.back);
            let at = (58. * z, 58. * z, 42. * z);
            c.arc(at, 0., 1., WHITE, 0.2, 7. * z);
            if l.level > 0.002 {
                c.arc(at, 0., l.level, color, 1., 7. * z);
            }
            speaker(&mut c, (57. * z, 41. * z), 19. * z, l, WHITE);
            let size = 22. * z;
            let wide = ink.wide(size, true, &number);
            let at = (58. * z - wide / 2., 52. * z);
            ink.write(&mut c, &Text { at, size, bold: true, color: WHITE, text: number });
            if let Some(n) = name {
                let text = fit(n, 12. * z, 98. * z, ink);
                let at = (58. * z - ink.wide(12. * z, false, &text) / 2., 112. * z);
                ink.write(&mut c, &Text { at, size: 12. * z, bold: false, color: GREY, text });
            }
            c
        }
    }
}

/// As much of a text as there is room for.
fn fit(text: &str, size: f32, room: f32, ink: &mut dyn Ink) -> String {
    let mut n = text.chars().count();
    let mut out = text.to_owned();
    while n > 1 && ink.wide(size, false, &out) > room {
        n -= 1;
        out = text.chars().take(n).collect::<String>().trim_end().to_owned() + "\u{2026}";
    }
    out
}

/// A small speaker with as many waves as it is loud, or a cross.
fn speaker(c: &mut Canvas, (x, y): (f32, f32), size: f32, l: &Loud, color: Rgb) {
    let p = |a: f32, b: f32| (x + a * size, y + b * size);
    let body =
        [p(-0.46, -0.15), p(-0.26, -0.15), p(-0.02, -0.36), p(-0.02, 0.36), p(-0.26, 0.15), p(-0.46, 0.15)];
    c.solid(&body, color);
    let thick = 0.095 * size;
    if l.mute || l.level < 0.005 {
        c.stroke(p(0.16, -0.14), p(0.44, 0.14), color, 1., thick);
        c.stroke(p(0.16, 0.14), p(0.44, -0.14), color, 1., thick);
        return;
    }
    let middle = p(-0.02, 0.);
    for (far, from) in [(0.21, 0.), (0.4, 0.5)] {
        let solid = if l.level > from { 1. } else { 0.3 };
        c.arc((middle.0, middle.1, far * size), 0.12, 0.26, color, solid, thick);
    }
}

#[cfg(windows)]
pub use sys::{other, set, touched, try_out};

#[cfg(windows)]
mod sys {
    use super::*;
    use crate::pane::{Pane, Stand};
    use crate::win::com;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
    use std::time::Instant;
    use windows::Win32::Foundation::PROPERTYKEY;
    use windows::Win32::Media::Audio::Endpoints::{
        IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl,
    };
    use windows::Win32::Media::Audio::*;
    use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::core::{PCWSTR, Result, implement};
    use windows_sys::Win32::Graphics::Dwm::DwmFlush;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    /// How it is to look, and what the other device is called.
    struct Wish {
        osd: Osd,
        accent: Rgb,
        animations: bool,
        other: String,
    }

    static WISH: Mutex<Option<Wish>> = Mutex::new(None);
    /// The thread, or 0.
    static THREAD: AtomicU32 = AtomicU32::new(0);
    /// How much of it is seen, for the trial, as the bits of a float.
    static SEEN: AtomicU32 = AtomicU32::new(0);

    /// The volume of this computer is now so, or if the last is 1 that of the other device.
    const LOUD: u32 = WM_APP;
    /// There may be another speaker to listen to.
    const SPEAKER: u32 = WM_APP + 1;
    /// Show how it looks.
    const SHOW: u32 = WM_APP + 2;
    const END: u32 = WM_APP + 3;

    fn tell(what: u32, w: usize, l: isize) {
        let to = THREAD.load(Relaxed);
        if to != 0 {
            // SAFETY: a plain call. If the thread is gone, nothing happens.
            unsafe { PostThreadMessageW(to, what, w, l) };
        }
    }

    /// Follow the settings. `show` it once, so that one sees what they do.
    pub fn set(osd: &Osd, accent: Rgb, animations: bool, show: bool) {
        let on = osd.on;
        {
            let mut w = WISH.lock().unwrap();
            let other = w.take().map(|w| w.other).unwrap_or_default();
            *w = Some(Wish { osd: osd.clone(), accent, animations, other });
        }
        let runs = THREAD.load(Relaxed) != 0;
        if on && !runs {
            let (tx, rx) = std::sync::mpsc::channel();
            let made = std::thread::Builder::new().name("volume".into()).spawn(move || {
                com();
                // SAFETY: a plain call. It makes the place where messages for this thread land.
                unsafe {
                    let mut m = MSG::default();
                    PeekMessageW(&mut m, std::ptr::null_mut(), 0, 0, PM_NOREMOVE);
                    THREAD.store(GetCurrentThreadId(), Relaxed);
                }
                let _ = tx.send(());
                run();
            });
            if made.is_ok() {
                let _ = rx.recv();
            }
        }
        if !on && runs {
            tell(END, 0, 0);
            THREAD.store(0, Relaxed);
        } else if on && show {
            tell(SHOW, 0, 0);
        }
    }

    /// Whose volume this computer's keys and slider change while it is quiet here.
    pub fn other(name: &str) {
        if let Some(w) = &mut *WISH.lock().unwrap()
            && w.other != name
        {
            w.other = name.into();
        }
    }

    /// The other device is so loud now.
    pub fn touched(level: f32) {
        tell(LOUD, level.to_bits() as usize, 2 | (level <= 0.) as isize);
    }

    /// Windows calls these, and must not wait. So all else happens on our thread.
    #[implement(IAudioEndpointVolumeCallback, IMMNotificationClient)]
    struct Ear;

    impl IAudioEndpointVolumeCallback_Impl for Ear_Impl {
        fn OnNotify(&self, what: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
            // SAFETY: Windows hands over one that lives as long as this call.
            if let Some(w) = unsafe { what.as_ref() }
                && w.guidEventContext != crate::quiet::OURS
                && !crate::quiet::on()
            {
                let level = w.fMasterVolume;
                tell(LOUD, level.to_bits() as usize, w.bMuted.as_bool() as isize);
            }
            Ok(())
        }
    }

    impl IMMNotificationClient_Impl for Ear_Impl {
        fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
            Ok(())
        }
        fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
            Ok(())
        }
        fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
            Ok(())
        }
        fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
            if flow == eRender && role == eConsole {
                tell(SPEAKER, 0, 0);
            }
            Ok(())
        }
        fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
            Ok(())
        }
    }

    /// Hears when the speaker in use is turned up or down.
    struct Watch {
        all: IMMDeviceEnumerator,
        ear: IMMNotificationClient,
        on: IAudioEndpointVolumeCallback,
        speaker: Option<IAudioEndpointVolume>,
    }

    impl Watch {
        fn new() -> Result<Self> {
            // SAFETY: COM calls on objects that live as long as this, or are let go of in `drop`.
            unsafe {
                let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
                let mut w = Self { all, ear: Ear.into(), on: Ear.into(), speaker: None };
                let _ = w.all.RegisterEndpointNotificationCallback(&w.ear);
                w.find();
                Ok(w)
            }
        }

        fn find(&mut self) {
            self.leave();
            // SAFETY: as above.
            self.speaker = unsafe {
                self.all.GetDefaultAudioEndpoint(eRender, eConsole).and_then(|d| {
                    let v: IAudioEndpointVolume = d.Activate(CLSCTX_ALL, None)?;
                    v.RegisterControlChangeNotify(&self.on)?;
                    Ok(v)
                })
            }
            .ok();
        }

        fn leave(&mut self) {
            if let Some(v) = self.speaker.take() {
                // SAFETY: as above.
                let _ = unsafe { v.UnregisterControlChangeNotify(&self.on) };
            }
        }

        fn now(&self) -> Option<(f32, bool)> {
            let v = self.speaker.as_ref()?;
            // SAFETY: as above.
            unsafe { Some((v.GetMasterVolumeLevelScalar().ok()?, v.GetMute().ok()?.as_bool())) }
        }
    }

    impl Drop for Watch {
        fn drop(&mut self) {
            self.leave();
            // SAFETY: as above.
            let _ = unsafe { self.all.UnregisterEndpointNotificationCallback(&self.ear) };
        }
    }

    fn run() {
        let none = std::ptr::null_mut();
        let mut watch = Watch::new().ok();
        let mut pane = Pane::new(None);
        let mut loud = Loud { level: 0.5, ..Default::default() };
        // What is drawn runs after what is.
        let (mut shown, mut seen) = (None::<f32>, 0f32);
        let mut until = Instant::now();
        let mut last = Instant::now();
        let mut m = MSG::default();
        loop {
            // SAFETY: plain calls with a structure made here.
            let got = unsafe {
                let wait = until.saturating_duration_since(Instant::now());
                if seen > 0. && !wait.is_zero() && seen == 1. && shown == Some(loud.level) {
                    // All stands still until it is time to go.
                    SetTimer(none, 1, wait.as_millis().max(10) as u32, None);
                }
                let still = seen == 0. && until <= Instant::now()
                    || seen == 1. && shown == Some(loud.level) && until > Instant::now();
                if still {
                    GetMessageW(&mut m, none, 0, 0) > 0
                } else {
                    PeekMessageW(&mut m, none, 0, 0, PM_REMOVE) != 0
                }
            };
            let idle = last.elapsed();
            if got {
                let stays = {
                    let w = WISH.lock().unwrap();
                    w.as_ref().map_or(1.5, |w| w.osd.stays)
                };
                let show = match m.message {
                    LOUD => {
                        let level = f32::from_bits(m.wParam as u32).clamp(0., 1.);
                        let whose = match m.lParam & 2 {
                            0 => "This computer".to_owned(),
                            _ => WISH.lock().unwrap().as_ref().map(|w| w.other.clone()).unwrap_or_default(),
                        };
                        if whose != loud.whose {
                            // Another device's level is not on the way to this one.
                            shown = None;
                        }
                        loud = Loud { level, mute: m.lParam & 1 != 0, whose };
                        true
                    }
                    SPEAKER => {
                        if let Some(w) = &mut watch {
                            w.find();
                        }
                        false
                    }
                    SHOW => {
                        if loud.whose.is_empty()
                            && let Some((level, mute)) = watch.as_ref().and_then(Watch::now)
                        {
                            loud = Loud { level, mute, whose: "This computer".into() };
                        }
                        true
                    }
                    END => break,
                    _ => {
                        // SAFETY: as Windows wants it.
                        unsafe { DispatchMessageW(&m) };
                        false
                    }
                };
                if show {
                    until = Instant::now() + Duration::from_secs_f32(stays);
                    if seen == 0. {
                        // The time asleep is no time to move in.
                        last = Instant::now();
                    }
                    // Straight away, as the look may be another one.
                    shown = shown.or(Some(loud.level));
                } else {
                    continue;
                }
            }
            let to = if until > Instant::now() { 1. } else { 0. };
            let past = if got { idle.min(Duration::from_millis(16)) } else { last.elapsed() };
            let past = past.as_secs_f32().min(0.05);
            last = Instant::now();
            {
                let w = WISH.lock().unwrap();
                let Some(w) = &*w else { continue };
                if w.animations {
                    let step = past / if to > seen { 0.16 } else { 0.28 };
                    seen += (to - seen).clamp(-step, step);
                    let from = shown.unwrap_or(loud.level);
                    let on = from + (loud.level - from) * (1. - (-past * 22.).exp());
                    shown = Some(if (on - loud.level).abs() < 0.002 { loud.level } else { on });
                } else {
                    (seen, shown) = (to, Some(loud.level));
                }
                let soft = seen * seen * (3. - 2. * seen);
                SEEN.store(soft.to_bits(), Relaxed);
                let now = Loud { level: shown.unwrap_or(loud.level), ..loud.clone() };
                let o = &w.osd;
                let at = Stand { place: o.place, edge: 40., clicks: false };
                if seen > 0. {
                    pane.put(at, soft, &mut |dots, ink| draw(&now, o, w.accent, dots * o.size, ink));
                } else {
                    pane.fade(0.);
                }
            }
            // In step with the screen. Where Windows does not wait for it, by the clock.
            let before = Instant::now();
            // SAFETY: a plain call.
            if unsafe { DwmFlush() } < 0 || before.elapsed() < Duration::from_millis(1) {
                std::thread::sleep(Duration::from_millis(8));
            }
        }
        SEEN.store(0, Relaxed);
    }

    /// For `--try-float`: how each shape looks, and whether it comes and goes when the volume changes.
    pub fn try_out(picture: &std::path::Path) -> (bool, String) {
        com();
        let (mut good, mut said, mut saved) = (true, String::new(), vec![]);
        let accent = crate::theme::accent_rgb("Ember");
        let mut p = Pane::new(None);
        for (shape, place, level, mute) in
            [(Shape::Bar, 4, 0.64, false), (Shape::Tall, 0, 0.3, true), (Shape::Ring, 5, 0.86, false)]
        {
            let o = Osd { shape, place, ..Default::default() };
            let l = Loud { level, mute, whose: "Galaxy Tab S11 Ultra of the family".into() };
            let at = Stand { place, edge: 40., clicks: false };
            p.put(at, 1., &mut |dots, ink| draw(&l, &o, accent, dots, ink));
            let (fine, words) = p.check(false);
            good &= fine;
            said += &words;
            saved.extend(p.last.as_ref().map(|l| l.0.clone()));
        }
        good &= crate::pane::picture(picture, &saved);
        drop(p);
        let o = Osd { on: true, stays: 0.5, ..Default::default() };
        set(&o, accent, true, false);
        let seen = || f32::from_bits(SEEN.load(Relaxed));
        let mut follow = |what: &str| {
            let start = Instant::now();
            let mut all = vec![];
            while start.elapsed() < Duration::from_millis(1500) {
                if all.last() != Some(&seen()) {
                    all.push(seen());
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            let most = all.iter().copied().fold(0., f32::max);
            let jump = all.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0., f32::max);
            said += &format!(
                "{what}: seen up to {most}, in {} steps of at most {jump:.2}, at last {}\n",
                all.len(),
                seen()
            );
            most == 1. && seen() == 0. && all.len() > 8
        };
        touched(0.4);
        good &= follow("The other device was turned");
        // As someone does it with the keys or the slider.
        let speaker = Watch::new().ok().and_then(|w| w.speaker.clone().zip(w.now()));
        if let Some((v, was)) = speaker {
            let to = if was.0 > 0.5 { was.0 - 0.2 } else { was.0 + 0.2 };
            // SAFETY: plain calls.
            let _ = unsafe { v.SetMasterVolumeLevelScalar(to, std::ptr::null()) };
            good &= follow("This computer was turned");
            // SAFETY: plain calls.
            let _ = unsafe { v.SetMasterVolumeLevelScalar(was.0, std::ptr::null()) };
        } else {
            said += "No speaker to turn\n";
        }
        set(&Osd::default(), accent, true, false);
        (good, said)
    }
}

#[cfg(test)]
mod tests {
    use super::{Loud, Osd, SHAPES, Shape, Value, draw, fit};
    use crate::pane::{Ink as _, Plain, Rgb};

    #[test]
    fn it_is_remembered() {
        let o = Osd {
            on: true,
            shape: Shape::Ring,
            place: 1,
            size: 1.5,
            back: 0.25,
            accent: false,
            name: false,
            stays: 3.,
        };
        assert_eq!(Osd::of(&o.to_json()), o);
        assert_eq!(Osd::of(&Value::Null), Osd::default());
    }

    #[test]
    fn more_of_it_is_lit_the_louder_it_is() {
        const ACCENT: Rgb = [0xff, 0x8f, 0x5a];
        for (shape, _) in SHAPES {
            for size in [0.5, 1., 2.5] {
                let o = Osd { shape, ..Default::default() };
                let lit = |level: f32, mute: bool| {
                    let l = Loud { level, mute, whose: "Tablet".into() };
                    let c = draw(&l, &o, ACCENT, size, &mut Plain);
                    assert!(c.dots.iter().all(|d| d[..3].iter().all(|v| *v <= d[3])), "shines through");
                    c.dots.iter().filter(|d| d[..3] == [ACCENT[2], ACCENT[1], ACCENT[0]]).count()
                };
                let all = [0., 0.3, 0.6, 1.].map(|l| lit(l, false));
                assert!(all[0] == 0 && all.is_sorted_by(|a, b| a < b), "{shape:?} {size}: {all:?}");
                assert_eq!(lit(1., true), 0, "silent");
            }
        }
    }

    #[test]
    fn a_long_name_is_cut() {
        let long = "A computer with a name that goes on and on";
        let short = fit(long, 12., 98., &mut Plain);
        assert!(short.ends_with('\u{2026}') && Plain.wide(12., false, &short) <= 98.);
        assert_eq!(fit("Tab", 12., 98., &mut Plain), "Tab");
    }
}
