//! "Quiet here while sending": this computer's speakers are silent, and its volume is that of the
//! device that plays instead.
//!
//! Windows ends that a speaker is mute as soon as someone touches its volume. The keys are taken
//! before Windows sees them, so with those nothing is heard. Its slider cannot be: there the speaker
//! is muted once more, a few thousandths of a second later.
//!
//! Muting each program in Windows' mixer instead does not work: a trial on Windows 11 showed that
//! what is sent is taken after that, so it is silent as well.

use crate::win::com;
use serde_json::json;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tokio::sync::mpsc::UnboundedSender;
use windows::Win32::Media::Audio::Endpoints::{
    IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl,
};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::core::{GUID, HSTRING, Result, implement};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Marks what we do to a volume ourselves.
pub const OURS: GUID = GUID::from_u128(0x7a72_5374_7265_616d_7175_6965_7400_0001);

/// A speaker whose volume shows another device meanwhile: which, how loud it was, whether mute.
type Was = (String, f32, bool);
static SPEAKERS: Mutex<Vec<Was>> = Mutex::new(vec![]);
/// Leave them silent afterwards, as the settings say, also when Windows ends before we do.
pub static STAY: AtomicBool = AtomicBool::new(false);
static ON: AtomicBool = AtomicBool::new(false);
static KEEPER: Mutex<Option<Keeper>> = Mutex::new(None);

/// The same in a file, as Windows remembers it for longer than we may run.
fn write_down(all: &[Was]) {
    let stay = STAY.load(Relaxed);
    let all: Vec<_> = all.iter().map(|(id, level, mute)| (id, level, *mute || stay)).collect();
    let file = file();
    let _ = if all.is_empty() {
        std::fs::remove_file(file)
    } else {
        std::fs::write(file, json!(all).to_string())
    };
}

fn file() -> std::path::PathBuf {
    crate::home().join("quiet.json")
}

/// After a crash, or when Windows was shut down in between: as it was before.
pub fn make_up() {
    let was: Vec<Was> =
        serde_json::from_slice(&std::fs::read(file()).unwrap_or_default()).unwrap_or_default();
    if !was.is_empty() {
        *SPEAKERS.lock().unwrap() = was;
        mute(false, false, &[]);
    }
}

pub fn on() -> bool {
    ON.load(Relaxed)
}

fn volume(speaker: &str) -> Result<IAudioEndpointVolume> {
    // SAFETY: COM calls on objects that live as long as this function.
    unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        all.GetDevice(&HSTRING::from(speaker))?.Activate(CLSCTX_ALL, None)
    }
}

/// All as it was: how loud, and whether mute. With `stay` mute in any case.
fn give_back(stay: bool) {
    let mut speakers = SPEAKERS.lock().unwrap();
    // One that was unplugged meanwhile has its turn the next time.
    speakers.retain(|(id, level, mute)| {
        // SAFETY: plain calls.
        let back = volume(id).and_then(|v| unsafe {
            v.SetMasterVolumeLevelScalar(*level, &OURS)?;
            v.SetMute(*mute || stay, &OURS)
        });
        back.is_err()
    });
    write_down(&speakers);
}

/// Silence these speakers and keep them so, or make all as it was before that. Gives the ones that
/// go on.
pub fn mute(on: bool, stay: bool, speakers: &[String]) -> Vec<String> {
    com();
    STAY.store(stay, Relaxed);
    let mut keeper = KEEPER.lock().unwrap();
    // Waits for it, or it would silence them once more.
    *keeper = None;
    if !on {
        give_back(stay);
        ON.store(false, Relaxed);
        return vec![];
    }
    ON.store(true, Relaxed);
    let (new, loud) = Keeper::new(speakers.to_vec());
    *keeper = new;
    loud
}

/// Someone turned the volume of this computer while it is silent, which is meant for the other
/// device: how loud that should be now, and how much that is more or less than before.
#[derive(Clone, Copy, Debug)]
pub struct Turn {
    pub to: f32,
    pub by: f32,
}

static TURNED: Mutex<Option<UnboundedSender<Turn>>> = Mutex::new(None);
/// How loud the other device is, as the bits of a float.
static THERE: AtomicU32 = AtomicU32::new(0x3F80_0000);
static LATELY: Mutex<Option<Instant>> = Mutex::new(None);

fn there() -> f32 {
    f32::from_bits(THERE.load(Relaxed))
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.004
}

pub fn on_turn(to: UnboundedSender<Turn>) {
    *TURNED.lock().unwrap() = Some(to);
}

/// So loud is the other device, whoever changed that.
pub fn show(v: f32) {
    let v = v.clamp(0., 1.);
    // While someone turns it, what comes back from there is older than what is on its way.
    let lately = || LATELY.lock().unwrap().is_some_and(|t| t.elapsed() < Duration::from_millis(800));
    if near(v, there()) || lately() {
        return;
    }
    THERE.store(v.to_bits(), Relaxed);
    if let Ok(k) = KEEPER.try_lock()
        && let Some(k) = &*k
    {
        k.say(SHOW);
        crate::osd::touched(v);
    }
}

fn turn_to(to: f32) {
    let to = to.clamp(0., 1.);
    let by = to - there();
    *LATELY.lock().unwrap() = Some(Instant::now());
    THERE.store(to.to_bits(), Relaxed);
    crate::osd::touched(to);
    if let Some(t) = &*TURNED.lock().unwrap() {
        let _ = t.send(Turn { to, by });
    }
}

/// The thread that keeps the speakers silent, and passes on what is done to their volume.
struct Keeper {
    thread: Option<JoinHandle<()>>,
    id: u32,
}

const SHOW: u32 = WM_APP;
/// The volume of a speaker changed, and is now this.
const TOUCHED: u32 = WM_APP + 1;
const END: u32 = WM_APP + 2;
/// What each key does: up, down, silent.
const KEYS: [VIRTUAL_KEY; 3] = [VK_VOLUME_UP, VK_VOLUME_DOWN, VK_VOLUME_MUTE];
/// As far as Windows goes with one press.
const STEP: f32 = 0.02;

/// Says that a volume changed. What Windows calls must not take long, so all else is done elsewhere.
#[implement(IAudioEndpointVolumeCallback)]
struct Touched(u32);

impl IAudioEndpointVolumeCallback_Impl for Touched_Impl {
    fn OnNotify(&self, what: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        // SAFETY: Windows hands over one that lives as long as this call.
        if let Some(w) = unsafe { what.as_ref() }
            && w.guidEventContext != OURS
        {
            let level = w.fMasterVolume;
            // SAFETY: a plain call. If the thread is gone, nothing happens.
            unsafe { PostThreadMessageW(self.0, TOUCHED, level.to_bits() as usize, 0) };
        }
        Ok(())
    }
}

struct Speaker {
    volume: IAudioEndpointVolume,
    touched: IAudioEndpointVolumeCallback,
}

impl Speaker {
    /// Shows how loud the other device is.
    fn show(&self) {
        // SAFETY: plain calls.
        unsafe {
            if !self.silent() {
                // First of all this one: until then it can be heard.
                let _ = self.volume.SetMute(true, &OURS);
            }
            if !near(self.volume.GetMasterVolumeLevelScalar().unwrap_or(-1.), there()) {
                let _ = self.volume.SetMasterVolumeLevelScalar(there(), &OURS);
            }
        }
    }

    fn silent(&self) -> bool {
        // SAFETY: a plain call.
        unsafe { self.volume.GetMute() }.is_ok_and(|m| m.as_bool())
    }
}

impl Keeper {
    fn new(speakers: Vec<String>) -> (Option<Self>, Vec<String>) {
        let (tx, rx) = mpsc::channel();
        let ids = speakers.clone();
        let thread = std::thread::Builder::new().name("quiet".into()).spawn(move || Self::keep(&ids, &tx));
        // It says who it is once it can be spoken to.
        match (thread, rx.recv()) {
            (Ok(t), Ok((id, loud))) => (Some(Self { thread: Some(t), id }), loud),
            _ => (None, speakers),
        }
    }

    fn say(&self, what: u32) {
        // SAFETY: a plain call.
        unsafe { PostThreadMessageW(self.id, what, 0, 0) };
    }

    fn keep(ids: &[String], started: &mpsc::Sender<(u32, Vec<String>)>) {
        com();
        zrstream_core::rt::urgent();
        let none = std::ptr::null_mut();
        // SAFETY: plain calls. What Windows calls lives until all speakers have let go of it.
        unsafe {
            let me = GetCurrentThreadId();
            let mut m: MSG = std::mem::zeroed();
            // Makes the place where messages for this thread land.
            PeekMessageW(&mut m, none, 0, 0, PM_NOREMOVE);
            let (mut all, mut loud) = (vec![], vec![]);
            for id in ids {
                let Ok(volume) = volume(id) else {
                    loud.push(id.clone());
                    continue;
                };
                {
                    let mut was = SPEAKERS.lock().unwrap();
                    if !was.iter().any(|w| w.0 == *id) {
                        let level = volume.GetMasterVolumeLevelScalar().unwrap_or(0.);
                        was.push((id.clone(), level, volume.GetMute().is_ok_and(|m| m.as_bool())));
                        write_down(&was);
                    }
                }
                let s = Speaker { volume, touched: Touched(me).into() };
                s.show();
                if !s.silent() {
                    loud.push(id.clone());
                }
                let _ = s.volume.RegisterControlChangeNotify(&s.touched);
                all.push(s);
            }
            // Windows would let the speakers be heard with every press. If another program has a key
            // already, that one works as the slider does.
            for (i, k) in KEYS.iter().enumerate() {
                RegisterHotKey(none, i as i32, 0, u32::from(*k));
            }
            let _ = started.send((me, loud));
            // In case a touch went unnoticed.
            let clock = SetTimer(none, 0, 1000, None);
            let mut last = 0.5;
            while GetMessageW(&mut m, none, 0, 0) > 0 && m.message != END {
                let now = there();
                match m.message {
                    WM_HOTKEY => {
                        match m.wParam {
                            0 => turn_to(now + STEP),
                            1 => turn_to(now - STEP),
                            _ if now > 0. => {
                                last = now;
                                turn_to(0.);
                            }
                            _ => turn_to(last),
                        }
                        all.iter().for_each(Speaker::show);
                    }
                    TOUCHED => {
                        let to = f32::from_bits(m.wParam as u32);
                        if !near(to, now) {
                            turn_to(to);
                        }
                        all.iter().for_each(Speaker::show);
                    }
                    SHOW => all.iter().for_each(Speaker::show),
                    WM_TIMER => all.iter().filter(|s| !s.silent()).for_each(Speaker::show),
                    _ => {}
                }
            }
            KillTimer(none, clock);
            for i in 0..KEYS.len() {
                UnregisterHotKey(none, i as i32);
            }
            for s in &all {
                let _ = s.volume.UnregisterControlChangeNotify(&s.touched);
            }
        }
    }
}

impl Drop for Keeper {
    fn drop(&mut self) {
        self.say(END);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Turns the volume as someone does with the slider of Windows. For `--try-sound`.
pub fn turn(speaker: &str, to: f32) -> Result<()> {
    com();
    let v = volume(speaker)?;
    // SAFETY: plain calls.
    unsafe {
        v.SetMasterVolumeLevelScalar(to, std::ptr::null())?;
        v.SetMute(false, std::ptr::null())
    }
}

pub fn level(speaker: &str) -> Result<(f32, bool)> {
    com();
    let v = volume(speaker)?;
    // SAFETY: plain calls.
    unsafe { Ok((v.GetMasterVolumeLevelScalar()?, v.GetMute()?.as_bool())) }
}
