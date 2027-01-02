//! Whether Windows' audio enhancements are on for the speaker that programs play on, and turning
//! them off while a device is connected.
//!
//! On one computer they put a soft crackle into what programs play, as it is handed to us, see
//! docs/HOW-IT-WORKS.md. What cannot be found out counts as off: a false alarm is worse than none.
//! They are only changed when the person wants that, and afterwards they are as they were before.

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

/// A speaker whose enhancements we turned off, and what its switch said before. None: nothing.
#[cfg(any(windows, test))]
type Was = (String, Option<u32>);

/// What the switch says when they are off.
#[cfg(any(windows, test))]
const OFF: u32 = 1;

/// The switches of all speakers, and a place that outlives a crash.
#[cfg(any(windows, test))]
trait Switches {
    fn read(&self, speaker: &str) -> anyhow::Result<Option<u32>>;
    fn write(&self, speaker: &str, to: Option<u32>) -> anyhow::Result<()>;
    fn note(&self, all: &[Was]);
}

/// Off for this speaker, and every other one as it was before.
#[cfg(any(windows, test))]
fn settle(was: &mut Vec<Was>, off: Option<&str>, s: &impl Switches) -> anyhow::Result<()> {
    let before = was.len();
    was.retain(|(id, old)| {
        // Someone who turned them on again in the settings meanwhile has decided that.
        off == Some(id)
            || match s.read(id) {
                Ok(Some(OFF)) => s.write(id, *old).is_err(),
                Ok(_) => false,
                // One that was unplugged has its turn another time.
                Err(_) => true,
            }
    });
    if was.len() != before {
        s.note(was);
    }
    let Some(id) = off.filter(|id| was.iter().all(|w| w.0 != *id)) else { return Ok(()) };
    let old = s.read(id)?;
    if old.is_some_and(|v| v != 0) {
        return Ok(());
    }
    // First the note, in case we do not get further than the change.
    was.push((id.into(), old));
    s.note(was);
    let done = s.write(id, Some(OFF)).and_then(|()| {
        anyhow::ensure!(s.read(id)? == Some(OFF), "Windows keeps its audio enhancements as they are");
        Ok(())
    });
    if done.is_err() {
        was.pop();
        s.note(was);
    }
    done
}

#[cfg(windows)]
pub use sys::*;

#[cfg(windows)]
mod sys {
    use super::{Facts, Switches, Was, settle};
    use anyhow::ensure;
    use std::ptr::{null, null_mut};
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::PROPERTYKEY;
    use windows::Win32::Media::Audio::*;
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, STGM_READ};
    use windows::Win32::System::Variant::{VT_EMPTY, VT_UI4};
    use windows::core::{
        GUID, HRESULT, HSTRING, IUnknown, IUnknown_Vtbl, PCWSTR, Result, implement, interface,
    };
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

    /// How the sound settings of Windows change what is kept about a speaker. Nowhere written down by
    /// Microsoft, but the same since Windows 7. A program that is not an administrator has no other way:
    /// the registry is closed to it, and so is a speaker's own `OpenPropertyStore`.
    #[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
    unsafe trait IPolicyConfig: IUnknown {
        unsafe fn mix_format(&self) -> HRESULT;
        unsafe fn device_format(&self) -> HRESULT;
        unsafe fn reset_device_format(&self) -> HRESULT;
        unsafe fn set_device_format(&self) -> HRESULT;
        unsafe fn period(&self) -> HRESULT;
        unsafe fn set_period(&self) -> HRESULT;
        unsafe fn share_mode(&self) -> HRESULT;
        unsafe fn set_share_mode(&self) -> HRESULT;
        unsafe fn value(&self, id: PCWSTR, fx: i32, key: *const PROPERTYKEY, to: *mut PROPVARIANT)
        -> HRESULT;
        unsafe fn set_value(
            &self,
            id: PCWSTR,
            fx: i32,
            key: *const PROPERTYKEY,
            to: *const PROPVARIANT,
        ) -> HRESULT;
    }

    const POLICY: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

    struct Windows(IPolicyConfig);

    impl Switches for Windows {
        fn read(&self, speaker: &str) -> anyhow::Result<Option<u32>> {
            let (id, mut v) = (HSTRING::from(speaker), PROPVARIANT::default());
            // SAFETY: a COM call. What it writes is ours and goes away with `v`.
            unsafe {
                self.0.value(PCWSTR(id.as_ptr()), 1, &PKEY_AudioEndpoint_Disable_SysFx, &mut v).ok()?;
                let v = &v.Anonymous.Anonymous;
                ensure!(v.vt == VT_UI4 || v.vt == VT_EMPTY, "Windows keeps its switch in another way");
                Ok((v.vt == VT_UI4).then(|| v.Anonymous.ulVal))
            }
        }

        fn write(&self, speaker: &str, to: Option<u32>) -> anyhow::Result<()> {
            let id = HSTRING::from(speaker);
            // An empty one takes it away, as where nobody ever touched the switch.
            let v = to.map_or_else(PROPVARIANT::default, PROPVARIANT::from);
            // SAFETY: a COM call that only reads what it is handed.
            unsafe { self.0.set_value(PCWSTR(id.as_ptr()), 1, &PKEY_AudioEndpoint_Disable_SysFx, &v).ok()? };
            Ok(())
        }

        fn note(&self, all: &[Was]) {
            let _ = if all.is_empty() {
                std::fs::remove_file(file())
            } else {
                std::fs::write(file(), serde_json::json!(all).to_string())
            };
        }
    }

    fn file() -> std::path::PathBuf {
        crate::home().join("effects.json")
    }

    #[derive(Default)]
    struct Kept {
        /// None until the note of the last time was read: it is still there after a crash.
        was: Option<Vec<Was>>,
        /// What was asked for last, at which count of changes, and how it went.
        last: Option<(bool, u32, bool)>,
        over: bool,
    }
    static KEPT: Mutex<Kept> = Mutex::new(Kept { was: None, last: None, over: false });

    /// Have them off for the speaker in use, or as they were before. Cheap to ask again and again: it
    /// follows when another speaker is used. False if Windows does not let us.
    pub fn plain(on: bool) -> bool {
        let mut k = KEPT.lock().unwrap();
        // One who asks late must not turn them off after we gave them back.
        let on = on && !k.over;
        crate::win::com();
        watch();
        let count = CHANGES.load(Relaxed);
        if let Some((_, _, fine)) = k.last.filter(|l| (l.0, l.1) == (on, count)) {
            return fine;
        }
        let was = k.was.get_or_insert_with(|| {
            serde_json::from_slice(&std::fs::read(file()).unwrap_or_default()).unwrap_or_default()
        });
        let r = if !on && was.is_empty() { Ok(()) } else { change(was, on) };
        if let Err(e) = &r {
            eprintln!("zrstream: audio enhancements: {e:#}");
        }
        k.last = Some((on, count, r.is_ok()));
        r.is_ok()
    }

    fn change(was: &mut Vec<Was>, on: bool) -> anyhow::Result<()> {
        // SAFETY: a COM call on an object that lives as long as this function.
        let windows = Windows(unsafe { CoCreateInstance(&POLICY, None, CLSCTX_ALL)? });
        let speaker = if on { Some(speaker()?.1) } else { None };
        settle(was, speaker.as_deref(), &windows)
    }

    /// The app ends: as they were before, and it stays so.
    pub fn end() {
        KEPT.lock().unwrap_or_else(|e| e.into_inner()).over = true;
        plain(false);
    }

    /// The one that programs play on by default, and how Windows calls it.
    fn speaker() -> Result<(IMMDevice, String)> {
        // SAFETY: COM calls on objects that live as long as this function. The text is read before it
        // is given back.
        unsafe {
            let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let d = all.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let id = d.GetId()?;
            let name = id.to_string().unwrap_or_default();
            CoTaskMemFree(Some(id.0 as _));
            Ok((d, name))
        }
    }

    /// Of the speaker that programs play on by default.
    pub fn facts() -> Result<Facts> {
        crate::win::com();
        let (d, name) = speaker()?;
        // SAFETY: COM calls on objects that live as long as this function.
        unsafe {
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
    use super::{Facts, OFF, Switches, Was, settle};
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    /// Speakers and their switches, and what the file would hold.
    #[derive(Default)]
    struct Pretend {
        all: RefCell<BTreeMap<String, Option<u32>>>,
        file: RefCell<Vec<Was>>,
        stubborn: bool,
    }

    impl Pretend {
        fn set(&self, id: &str, to: Option<u32>) {
            self.all.borrow_mut().insert(id.into(), to);
        }
        fn is(&self, id: &str) -> Option<u32> {
            self.all.borrow()[id]
        }
    }

    impl Switches for Pretend {
        fn read(&self, id: &str) -> anyhow::Result<Option<u32>> {
            self.all.borrow().get(id).copied().ok_or_else(|| anyhow::anyhow!("not there"))
        }
        fn write(&self, id: &str, to: Option<u32>) -> anyhow::Result<()> {
            if to == Some(OFF) {
                assert!(self.file.borrow().iter().any(|w| w.0 == id), "written down before the change");
            }
            if !self.stubborn {
                self.set(id, to);
            }
            Ok(())
        }
        fn note(&self, all: &[Was]) {
            *self.file.borrow_mut() = all.to_vec();
        }
    }

    #[test]
    fn enhancements_come_back_as_they_were() {
        let s = Pretend::default();
        // Never touched, on, and off because the person wants that.
        for (id, before) in [("new", None), ("on", Some(0)), ("off", Some(OFF))] {
            s.set(id, before);
            let mut was = vec![];
            settle(&mut was, Some(id), &s).unwrap();
            settle(&mut was, Some(id), &s).unwrap();
            assert_eq!(s.is(id), Some(OFF), "{id}");
            settle(&mut was, None, &s).unwrap();
            assert_eq!((s.is(id), was.len(), s.file.borrow().len()), (before, 0, 0), "{id}");
        }
    }

    #[test]
    fn enhancements_follow_the_speaker_the_person_and_a_crash() {
        let (s, mut was) = (Pretend::default(), vec![]);
        s.set("speaker", None);
        s.set("headset", Some(0));
        settle(&mut was, Some("speaker"), &s).unwrap();
        // Another one is used now: only that one.
        settle(&mut was, Some("headset"), &s).unwrap();
        assert_eq!((s.is("speaker"), s.is("headset")), (None, Some(OFF)));
        // Turned on by hand in between, and that is not changed again.
        s.set("headset", Some(0));
        settle(&mut was, Some("headset"), &s).unwrap();
        assert_eq!(s.is("headset"), Some(0));
        settle(&mut was, None, &s).unwrap();
        assert_eq!((s.is("headset"), was.len()), (Some(0), 0));
        // A crash: all that is left is the file.
        settle(&mut was, Some("speaker"), &s).unwrap();
        let mut was = s.file.borrow().clone();
        settle(&mut was, None, &s).unwrap();
        assert_eq!((s.is("speaker"), s.file.borrow().len()), (None, 0));
        // Unplugged when it should have been given back: when it is there again.
        settle(&mut was, Some("headset"), &s).unwrap();
        let gone = s.all.borrow_mut().remove("headset").unwrap();
        settle(&mut was, None, &s).unwrap();
        assert_eq!(s.file.borrow().len(), 1);
        s.set("headset", gone);
        settle(&mut was, None, &s).unwrap();
        assert_eq!((s.is("headset"), s.file.borrow().len()), (Some(0), 0));
    }

    #[test]
    fn windows_may_refuse() {
        let (s, mut was) = (Pretend { stubborn: true, ..Default::default() }, vec![]);
        s.set("speaker", None);
        assert!(settle(&mut was, Some("speaker"), &s).is_err());
        assert!(settle(&mut was, Some("nowhere"), &s).is_err());
        assert!(was.is_empty() && s.file.borrow().is_empty());
    }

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
