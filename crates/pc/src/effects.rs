//! Whether Windows' audio enhancements are on for the speaker that programs play on.
//!
//! On one computer they put a soft crackle into what programs play, as it is handed to us, see
//! docs/HOW-IT-WORKS.md. This only looks. What cannot be found out counts as off: a false alarm is
//! worse than none.

/// What Windows says about a speaker.
#[cfg(any(windows, test))]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    /// The switch in the settings of Windows. None: nobody touched it, or it stands where we do not look.
    pub switch: Option<bool>,
    /// How many effects run in what is played, or None on a Windows that cannot tell.
    pub running: Option<usize>,
    /// Its driver brought effects, other than those that every speaker gets from Windows.
    pub brought: bool,
}

#[cfg(any(windows, test))]
impl Facts {
    pub fn on(&self) -> bool {
        match (self.switch, self.running) {
            (Some(false), _) => false,
            (_, Some(1..)) => true,
            // Not every driver tells what its effects do, but then the switch has to say so clearly.
            (switch, _) => switch == Some(true) && self.brought,
        }
    }
}

#[cfg(windows)]
pub use sys::*;

#[cfg(windows)]
mod sys {
    use super::Facts;
    use std::ptr::{null, null_mut};
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::PROPERTYKEY;
    use windows::Win32::Media::Audio::*;
    use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, STGM_READ};
    use windows::Win32::System::Variant::VT_UI4;
    use windows::core::{PCWSTR, Result, implement};
    use windows_sys::Win32::System::Registry::*;

    /// Whether what programs play can be taken before the speaker, see apps.rs. If not, it is taken
    /// at the speaker, and then there is nothing to say.
    pub static TAKEN: AtomicBool = AtomicBool::new(false);
    /// Goes up when something about any speaker changes.
    static CHANGES: AtomicU32 = AtomicU32::new(0);

    /// What was found, at which count of changes, when that count was new, and when it was looked at.
    struct Seen {
        count: u32,
        since: Instant,
        at: Instant,
        on: bool,
    }
    static SEEN: Mutex<Option<Seen>> = Mutex::new(None);

    /// Takes a moment when something changed, so not for the thread that draws.
    pub fn on() -> bool {
        if !TAKEN.load(Relaxed) {
            return false;
        }
        crate::win::com();
        watch();
        let mut seen = SEEN.lock().unwrap();
        let (now, count) = (Instant::now(), CHANGES.load(Relaxed));
        let mut since = now;
        if let Some(s) = seen.as_ref().filter(|s| s.count == count) {
            // Windows needs a moment to follow its own switch. And as long as we say something, it is
            // looked at now and then even if no change was told.
            let settled = now - s.since > Duration::from_secs(5);
            if settled && !(s.on && now - s.at > Duration::from_secs(15)) {
                return s.on;
            }
            since = s.since;
        }
        let on = facts().is_ok_and(|f| f.on());
        *seen = Some(Seen { count, since, at: now, on });
        on
    }

    #[implement(IMMNotificationClient)]
    struct Changed;

    impl IMMNotificationClient_Impl for Changed_Impl {
        fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
            Ok(())
        }
        fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
            Ok(())
        }
        fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
            Ok(())
        }
        fn OnDefaultDeviceChanged(&self, _: EDataFlow, _: ERole, _: &PCWSTR) -> Result<()> {
            CHANGES.fetch_add(1, Relaxed);
            Ok(())
        }
        fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
            CHANGES.fetch_add(1, Relaxed);
            Ok(())
        }
    }

    /// Have Windows tell, from now to the end.
    fn watch() {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            // SAFETY: COM calls. What is told, and what tells, are never given back.
            let _ = unsafe {
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).and_then(
                    |all: IMMDeviceEnumerator| {
                        let to: IMMNotificationClient = Changed.into();
                        let r = all.RegisterEndpointNotificationCallback(&to);
                        std::mem::forget((all, to));
                        r
                    },
                )
            };
        });
    }

    /// Of the speaker that programs play on by default.
    pub fn facts() -> Result<Facts> {
        crate::win::com();
        // SAFETY: COM calls on objects that live as long as this function. The text is read before it
        // is given back.
        unsafe {
            let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let d = all.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let id = d.GetId()?;
            let name = id.to_string().unwrap_or_default();
            CoTaskMemFree(Some(id.0 as _));
            let mut f = kept(&name);
            // Where Microsoft says it is. The settings of Windows seem to write it only to the other
            // place, so here it counts only when it says off.
            let v = d.OpenPropertyStore(STGM_READ)?.GetValue(&PKEY_AudioEndpoint_Disable_SysFx)?;
            let v = &v.Anonymous.Anonymous;
            if v.vt == VT_UI4 && v.Anonymous.ulVal != ENDPOINT_SYSFX_ENABLED {
                f.switch = Some(false);
            }
            if f.switch != Some(false) {
                f.running = running(&d).ok();
            }
            Ok(f)
        }
    }

    /// Windows 11 tells for a stream which effects it goes through. This one never plays.
    unsafe fn running(d: &IMMDevice) -> Result<usize> {
        // SAFETY: as above, and both lists are given back once.
        unsafe {
            let client: IAudioClient = d.Activate(CLSCTX_ALL, None)?;
            let format = client.GetMixFormat()?;
            let r = client.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 0, 0, format, None);
            CoTaskMemFree(Some(format as _));
            r?;
            let effects: IAudioEffectsManager = client.GetService()?;
            let (mut at, mut n) = (null_mut(), 0);
            effects.GetAudioEffects(&mut at, &mut n)?;
            if at.is_null() {
                return Ok(0);
            }
            let all = std::slice::from_raw_parts(at, n as usize);
            let on = all.iter().filter(|e| e.state == AUDIO_EFFECT_STATE_ON).count();
            CoTaskMemFree(Some(at as _));
            Ok(on)
        }
    }

    /// PKEY_AudioEndpoint_Disable_SysFx, as the registry calls it.
    const DISABLE: &str = "{1da5d803-d492-4edd-8c23-e0c0ffee7f0e},5";
    /// The PKEY_FX_... and PKEY_CompositeFX_... that name an effect, and their numbers.
    const EFFECT: &str = "{d04e05a6-594b-4fb6-a80d-01af5eed7d1d},";
    const EFFECTS: [&str; 12] = ["1", "2", "5", "6", "7", "11", "12", "13", "14", "15", "19", "20"];
    /// What Windows gives to speakers whose driver has none.
    const PLAIN: [&str; 2] =
        ["{62dc1a93-ae24-464c-a43e-452f824c4250}", "{637c490d-eee3-4c0a-973f-371958802da2}"];

    /// What is kept about a speaker's effects. Programs have no other way to it than the registry.
    fn kept(speaker: &str) -> Facts {
        let mut f = Facts::default();
        let Some((_, id)) = speaker.rsplit_once('.') else { return f };
        let at = format!(
            "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\MMDevices\\Audio\\Render\\{id}\\FxProperties"
        );
        look(HKEY_LOCAL_MACHINE, &at, 0, &mut |name, kind, data| {
            let name = name.to_lowercase();
            if name == DISABLE {
                // Off in any of them is off, and so is what we cannot read.
                let on = kind == REG_DWORD && data.iter().all(|b| *b == 0);
                f.switch = Some(on && f.switch != Some(false));
            } else if name.strip_prefix(EFFECT).is_some_and(|n| EFFECTS.contains(&n)) {
                let text: Vec<u16> = data.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).collect();
                let text = String::from_utf16_lossy(&text).to_lowercase();
                f.brought |= text
                    .split('\0')
                    .any(|c| c.starts_with('{') && !c.starts_with("{00000000-") && !PLAIN.contains(&c));
            }
        });
        f
    }

    /// Shows every value under a key: its name, kind and data.
    fn look(parent: HKEY, name: &str, depth: u8, f: &mut dyn FnMut(&str, u32, &[u8])) {
        let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
        let mut key = null_mut();
        // SAFETY: Windows writes no more than the sizes we name, and the key is closed once.
        unsafe {
            if RegOpenKeyExW(parent, name.as_ptr(), 0, KEY_READ, &mut key) != 0 {
                return;
            }
            let mut b = [0u16; 512];
            let mut data = vec![0u8; 4096];
            for i in 0.. {
                let (mut n, mut size, mut kind) = (b.len() as u32, data.len() as u32, 0);
                let (to, at) = (b.as_mut_ptr(), data.as_mut_ptr());
                match RegEnumValueW(key, i, to, &mut n, null(), &mut kind, at, &mut size) {
                    0 => f(&String::from_utf16_lossy(&b[..n as usize]), kind, &data[..size as usize]),
                    // Too long for what we look for.
                    234 => {}
                    _ => break,
                }
            }
            for i in (0..).take_while(|_| depth < 4) {
                let mut n = b.len() as u32;
                let (to, no) = (b.as_mut_ptr(), null_mut());
                if RegEnumKeyExW(key, i, to, &mut n, null(), no, null_mut(), null_mut()) != 0 {
                    break;
                }
                look(key, &String::from_utf16_lossy(&b[..n as usize]), depth + 1, f);
            }
            RegCloseKey(key);
        }
    }
}

/// The page of Windows' settings with the switch: from Windows 11 that of the speaker in use, before
/// that the one about sound.
pub fn page() -> &'static str {
    #[cfg(windows)]
    if crate::win::build() < 22_000 {
        return "ms-settings:sound";
    }
    "ms-settings:sound-defaultoutputproperties"
}

#[cfg(test)]
mod tests {
    use super::Facts;

    #[test]
    fn only_what_is_sure_counts_as_on() {
        let on = |switch, running, brought| Facts { switch, running, brought }.on();
        // They run, whether or not someone touched the switch.
        assert!(on(None, Some(2), true) && on(Some(true), Some(1), false));
        // Switched off, whatever else is said.
        assert!(!on(Some(false), Some(3), true) && !on(Some(false), None, true));
        // No effects at all.
        assert!(!on(None, Some(0), false) && !on(Some(true), Some(0), false));
        // The driver has some and does not tell about them: only if the switch clearly says on.
        assert!(on(Some(true), Some(0), true) && on(Some(true), None, true));
        assert!(!on(None, Some(0), true) && !on(None, None, true));
        assert!(!Facts::default().on());
    }

    /// With the real Windows, so only there.
    #[cfg(windows)]
    #[test]
    fn windows_can_be_asked() {
        assert!(crate::win::build() > 10_000);
        // Nothing is taken from programs here.
        assert!(!super::on());
        println!("{:?}", super::facts());
    }
}
