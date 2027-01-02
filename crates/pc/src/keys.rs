//! Shortcuts that work in any program, also in a game. Windows hands them to us while another
//! window has the keyboard.

use crate::hub::{edit, edit_look, hub, look, send};
use crate::ui::*;
use zrstream_core::engine::Command;

/// What a shortcut does.
#[derive(Clone, Copy, Debug, PartialEq)]
// Only Windows can call them.
#[cfg_attr(not(windows), allow(dead_code))]
pub enum Act {
    Pause,
    Mic,
    Record,
    Float,
    Preset,
    Window,
}

/// With the name it has among the settings, and the words for it.
pub const ACTS: [(Act, &str, &str, &str); 6] = [
    (Act::Pause, "pause", "Pause or go on", "The device on the picture"),
    (Act::Mic, "mic", "Mute the microphone", "This one, or the one that is heard here"),
    (Act::Record, "record", "Record or stop", ""),
    (Act::Float, "float", "Floating numbers", "Show or hide them"),
    (Act::Preset, "preset", "Next preset", "One of those chosen under Floating numbers"),
    (Act::Window, "window", "Open or hide zrStream", ""),
];

/// Whether this system can do it. In tests the settings for it are there everywhere.
pub const THERE: bool = cfg!(any(windows, test, feature = "demo"));

/// Keep Windows up to date with what is set.
pub fn install(window: &mut Window, cx: &mut App) {
    if !cfg!(windows) {
        return;
    }
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    sys::listen(window, tx);
    window
        .spawn(cx, async move |cx| {
            while let Some(act) = rx.recv().await {
                let _ = cx.update(|window, cx| run(act, window, cx));
            }
        })
        .detach();
    let mut now = vec![];
    let mut follow = move |window: &mut Window, cx: &mut App| {
        // While a new one is being pressed, the old ones are only keys.
        let new: Vec<_> = match hub(cx).read(cx).pressing {
            Some(_) => vec![],
            None => look(cx).keys.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
        };
        if new != now {
            now = new;
            let refused = sys::set(window, &now);
            cx.defer(move |cx| {
                hub(cx).update(cx, |h, cx| {
                    if h.pressing.is_none() && h.refused != refused {
                        h.refused = refused;
                        cx.notify();
                    }
                })
            });
        }
    };
    follow(window, cx);
    window.observe(&hub(cx), cx, move |_, window, cx| follow(window, cx)).detach();
}

pub fn run(act: Act, window: &mut Window, cx: &mut App) {
    let link = hub(cx).read(cx).link().map(|l| (l.peer.clone(), l.paused, l.recording.is_some()));
    match (act, link) {
        (Act::Pause, Some((peer, paused, _))) => send(cx, Command::Pause { peer, on: !paused }),
        (Act::Record, Some((peer, _, recording))) => send(cx, Command::Record { peer, on: !recording }),
        (Act::Mic, _) => edit(cx, |c| c.mic.muted = !c.mic.muted),
        (Act::Float, _) => edit_look(cx, |l| l.float.on = !l.float.on),
        (Act::Preset, _) => crate::float::next_preset(cx),
        (Act::Window, _) => crate::tray::toggle(window, cx),
        _ => {}
    }
}

const CTRL: u32 = 2;
const ALT: u32 = 1;
const SHIFT: u32 = 4;
const WIN: u32 = 8;
const MODS: [(u32, &str, &str); 4] =
    [(CTRL, "ctrl", "Ctrl"), (ALT, "alt", "Alt"), (SHIFT, "shift", "Shift"), (WIN, "win", "Win")];

/// Keys that have the same number on every keyboard.
const NAMED: [(&str, u32); 11] = [
    ("space", 0x20),
    ("pageup", 0x21),
    ("pagedown", 0x22),
    ("end", 0x23),
    ("home", 0x24),
    ("left", 0x25),
    ("up", 0x26),
    ("right", 0x27),
    ("down", 0x28),
    ("insert", 0x2D),
    ("delete", 0x2E),
];

/// Windows' number for a key.
fn number(key: &str) -> Option<u32> {
    if let [c] = key.as_bytes() {
        return c.is_ascii_alphanumeric().then(|| c.to_ascii_uppercase() as u32);
    }
    let f = key.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()).filter(|n| (1..=24).contains(n));
    f.map(|n| 0x6F + n).or_else(|| NAMED.iter().find(|n| n.0 == key).map(|n| n.1))
}

/// The keys Windows should watch for, from what is in the settings.
#[cfg_attr(not(windows), allow(dead_code))]
fn parse(text: &str) -> Option<(u32, u32)> {
    let mut parts: Vec<_> = text.split('+').collect();
    let key = number(parts.pop()?)?;
    let mods = parts.iter().map(|p| MODS.iter().find(|m| m.1 == *p).map(|m| m.0)).sum::<Option<u32>>()?;
    Some((mods, key))
}

/// What was pressed, as it is kept. Nothing when it would be in the way: a letter alone, or with
/// Shift, belongs to who types.
pub fn of(k: &Keystroke) -> Option<String> {
    let m = &k.modifiers;
    let key = k.key.to_lowercase();
    number(&key)?;
    let function = key.len() > 1 && key.starts_with('f');
    if !(m.control || m.alt || m.platform || function) {
        return None;
    }
    let held = [(m.control, "ctrl"), (m.alt, "alt"), (m.shift, "shift"), (m.platform, "win")];
    let mut all: Vec<&str> = held.iter().filter(|h| h.0).map(|h| h.1).collect();
    all.push(&key);
    Some(all.join("+"))
}

/// For the person to read.
pub fn words(text: &str) -> String {
    let word = |p: &str| match MODS.iter().find(|m| m.1 == p) {
        Some(m) => m.2.to_owned(),
        None => match p {
            "pageup" => "Page up".into(),
            "pagedown" => "Page down".into(),
            _ => p[..1].to_uppercase() + &p[1..],
        },
    };
    text.split('+').map(word).collect::<Vec<_>>().join(" + ")
}

#[cfg(not(windows))]
mod sys {
    use super::*;
    pub fn listen(_: &Window, _: tokio::sync::mpsc::UnboundedSender<Act>) {}
    pub fn set(_: &Window, _: &[(String, String)]) -> Vec<String> {
        vec![]
    }
}

#[cfg(windows)]
mod sys {
    use super::*;
    use crate::frost::handle;
    use std::sync::OnceLock;
    use tokio::sync::mpsc::UnboundedSender;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey};
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::{WM_ENDSESSION, WM_HOTKEY};

    static ASK: OnceLock<UnboundedSender<Act>> = OnceLock::new();

    pub fn listen(window: &Window, tx: UnboundedSender<Act>) {
        let _ = ASK.set(tx);
        let Some(h) = handle(window) else { return };
        // SAFETY: a live window of this thread. The hook goes away with the window.
        unsafe { SetWindowSubclass(h, Some(on), 3, 0) };
    }

    /// Gives those that Windows or another program keeps for itself.
    pub fn set(window: &Window, all: &[(String, String)]) -> Vec<String> {
        let Some(h) = handle(window) else { return vec![] };
        let mut refused = vec![];
        for (i, (_, id, ..)) in ACTS.iter().enumerate() {
            let keys = all.iter().find(|a| a.0 == *id).and_then(|a| parse(&a.1));
            // SAFETY: plain calls for a live window of this thread.
            unsafe {
                UnregisterHotKey(h, i as i32);
                if let Some((mods, key)) = keys
                    && RegisterHotKey(h, i as i32, mods | MOD_NOREPEAT, key) == 0
                {
                    refused.push((*id).to_owned());
                }
            }
        }
        refused
    }

    unsafe extern "system" fn on(h: HWND, msg: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
        if msg == WM_ENDSESSION && w != 0 {
            // Windows remembers what is mute for longer than it lets us live now.
            let stay = crate::quiet::STAY.load(std::sync::atomic::Ordering::Relaxed);
            crate::quiet::mute(false, stay, &[]);
            crate::effects::end();
        }
        if msg == WM_HOTKEY
            && let (Some(tx), Some(act)) = (ASK.get(), ACTS.get(w))
        {
            let _ = tx.send(act.0);
            return 0;
        }
        // SAFETY: called by Windows with the window's own handle, on the window's thread.
        unsafe { DefSubclassProc(h, msg, w, l) }
    }
}

#[cfg(test)]
mod tests {
    use super::{ALT, CTRL, SHIFT, parse, words};
    use gpui_kit::Keystroke;

    #[test]
    fn keys_are_kept_and_found_again() {
        let of = |s: &'static str| super::of(&Keystroke::parse(s).unwrap());
        assert_eq!(of("ctrl-alt-m").as_deref(), Some("ctrl+alt+m"));
        assert_eq!(parse("ctrl+alt+m"), Some((CTRL | ALT, 0x4D)));
        assert_eq!(words("ctrl+alt+m"), "Ctrl + Alt + M");
        assert_eq!(parse(&of("f9").unwrap()), Some((0, 0x78)));
        assert_eq!(parse(&of("alt-shift-pageup").unwrap()), Some((ALT | SHIFT, 0x21)));
        assert_eq!(
            (words("shift+f13"), words("ctrl+pageup")),
            ("Shift + F13".into(), "Ctrl + Page up".into())
        );
        // These would be missing when typing, or are no keys of their own.
        for s in ["m", "shift-m", "space", "ctrl-ü", "ctrl-,"] {
            assert_eq!(of(s), None, "{s}");
        }
        assert_eq!((parse("hyper+m"), parse("ctrl+"), parse("")), (None, None, None));
    }
}
