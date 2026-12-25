//! "Quiet here while sending": this computer's speakers are silent, and its volume is that of the
//! device that plays instead.
//!
//! Muting the speaker is not enough. Windows ends that as soon as someone touches the volume, and
//! a bit of sound slips out. So each program is muted at the speaker instead, as its own volume in
//! Windows' mixer does. What is sent is taken before that. The speaker itself stays as it is, and
//! its keys, slider and icon work as always, only that another device follows them.
//!
//! An older Windows does not let us hear the programs, only the speaker, where a muted program is
//! gone as well. There the speaker has to be muted after all, and once more after every touch.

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
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::core::{GUID, HSTRING, Interface, Ref, Result, implement};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Marks what we do to a volume ourselves.
const OURS: GUID = GUID::from_u128(0x7a72_5374_7265_616d_7175_6965_7400_0001);

/// A speaker whose volume shows another device meanwhile: which, how loud it was, whether mute.
type Was = (String, f32, bool);
static SPEAKERS: Mutex<Vec<Was>> = Mutex::new(vec![]);
/// The programs that were muted here and not by the person. Windows remembers that for each, also
/// after they end, so they have to be freed one by one.
static PROGRAMS: Mutex<Vec<Program>> = Mutex::new(vec![]);
static KEEPER: Mutex<Option<Keeper>> = Mutex::new(None);
/// Whether what is sent is taken from the programs, before their own volume.
static BEFORE: AtomicBool = AtomicBool::new(false);

struct Program {
    /// Windows' name for it, which is the same the next time it runs.
    id: String,
    volume: Option<ISimpleAudioVolume>,
}

// SAFETY: these objects of Windows may be used from any thread of the apartment `com` puts it in.
unsafe impl Send for Program {}

const FILE_SPEAKERS: &str = "quiet.json";
const FILE_PROGRAMS: &str = "quiet-programs.json";

/// The same in files, as Windows remembers it for longer than we may run.
fn write_down(file: &str, what: serde_json::Value) {
    let file = crate::home().join(file);
    let _ = if what.as_array().is_none_or(Vec::is_empty) {
        std::fs::remove_file(file)
    } else {
        std::fs::write(file, what.to_string())
    };
}

fn write_programs(all: &[Program]) {
    let mut ids: Vec<_> = all.iter().map(|p| &p.id).collect();
    ids.sort();
    ids.dedup();
    write_down(FILE_PROGRAMS, json!(ids));
}

/// After a crash, or when Windows was shut down in between: as it was before.
pub fn make_up() {
    let read = |file| std::fs::read(crate::home().join(file)).unwrap_or_default();
    let speakers: Vec<Was> = serde_json::from_slice(&read(FILE_SPEAKERS)).unwrap_or_default();
    let programs: Vec<String> = serde_json::from_slice(&read(FILE_PROGRAMS)).unwrap_or_default();
    if !speakers.is_empty() || !programs.is_empty() {
        *SPEAKERS.lock().unwrap() = speakers;
        PROGRAMS.lock().unwrap().extend(programs.into_iter().map(|id| Program { id, volume: None }));
        mute(false, &[]);
    }
}

/// A program that ended while it was mute can only be freed once it runs again.
fn wait_for_the_rest() {
    static WAITS: AtomicBool = AtomicBool::new(false);
    if PROGRAMS.lock().unwrap().is_empty() || WAITS.swap(true, Relaxed) {
        return;
    }
    let wait = || {
        com();
        loop {
            std::thread::sleep(Duration::from_secs(3));
            let keeper = KEEPER.lock().unwrap();
            // Quiet again. When that ends, all are freed anyway.
            if keeper.is_none() {
                give_back();
                if !PROGRAMS.lock().unwrap().is_empty() {
                    continue;
                }
            }
            WAITS.store(false, Relaxed);
            break;
        }
    };
    let _ = std::thread::Builder::new().name("make-up".into()).spawn(wait);
}

fn all() -> Result<IMMDeviceEnumerator> {
    // SAFETY: a plain call.
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

fn part<T: Interface>(speaker: &str) -> Result<T> {
    // SAFETY: COM calls on objects that live as long as this function.
    unsafe { all()?.GetDevice(&HSTRING::from(speaker))?.Activate(CLSCTX_ALL, None) }
}

fn volume(speaker: &str) -> Result<IAudioEndpointVolume> {
    part(speaker)
}

/// Each program at this speaker, also one that is silent now.
fn programs(m: &IAudioSessionManager2, mut f: impl FnMut(&IAudioSessionControl)) -> Result<()> {
    // SAFETY: COM calls on objects that live as long as this function.
    unsafe {
        let list = m.GetSessionEnumerator()?;
        for i in 0..list.GetCount()? {
            f(&list.GetSession(i)?);
        }
    }
    Ok(())
}

fn name_of(c: &IAudioSessionControl) -> Result<String> {
    // SAFETY: the text is ours, and is given back after it was copied.
    unsafe {
        let text = c.cast::<IAudioSessionControl2>()?.GetSessionIdentifier()?;
        let name = text.to_string();
        CoTaskMemFree(Some(text.0.cast()));
        Ok(name?)
    }
}

/// Mute a program, unless the person did that already. Those stay so afterwards.
fn hush(c: &IAudioSessionControl) -> Result<()> {
    let v: ISimpleAudioVolume = c.cast()?;
    // SAFETY: plain calls.
    unsafe {
        if v.GetMute()?.as_bool() {
            return Ok(());
        }
        v.SetMute(true, &OURS)?;
    }
    let mut all = PROGRAMS.lock().unwrap();
    all.push(Program { id: name_of(c)?, volume: Some(v) });
    write_programs(&all);
    Ok(())
}

/// All as it was: first how loud, and then the programs, or they are heard too loud for a moment.
fn give_back() {
    let mut speakers = SPEAKERS.lock().unwrap();
    // One that was unplugged meanwhile has its turn the next time.
    speakers.retain(|(id, level, mute)| {
        // SAFETY: plain calls.
        let back = volume(id).and_then(|v| unsafe {
            v.SetMasterVolumeLevelScalar(*level, &OURS)?;
            v.SetMute(*mute, &OURS)
        });
        back.is_err()
    });
    write_down(FILE_SPEAKERS, json!(*speakers));
    let mut gone = PROGRAMS.lock().unwrap();
    if gone.is_empty() {
        return;
    }
    let mut free = vec![];
    // SAFETY: plain calls.
    unsafe {
        for p in gone.iter() {
            if let Some(v) = &p.volume
                && v.SetMute(false, &OURS).is_ok()
            {
                free.push(p.id.clone());
            }
        }
        // Another one of the same name may have come and taken over that it is mute.
        let list = all().and_then(|a| a.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE));
        let count = list.as_ref().map_or(0, |l| l.GetCount().unwrap_or(0));
        for i in 0..count {
            let Ok(m) = list.as_ref().unwrap().Item(i).and_then(|d| d.Activate(CLSCTX_ALL, None)) else {
                continue;
            };
            let _ = programs(&m, |c| {
                if let Ok(id) = name_of(c)
                    && gone.iter().any(|p| p.id == id)
                    && c.cast::<ISimpleAudioVolume>().and_then(|v| v.SetMute(false, &OURS)).is_ok()
                {
                    free.push(id);
                }
            });
        }
    }
    gone.retain(|p| !free.contains(&p.id));
    write_programs(&gone);
}

/// How what is sent is taken now: from the programs, or from a speaker.
pub fn taken(before: bool) {
    if BEFORE.swap(before, Relaxed) != before {
        let now = KEEPER.lock().unwrap().as_ref().map(|k| k.speakers.clone());
        if let Some(speakers) = now {
            mute(false, &[]);
            mute(true, &speakers);
        }
    }
}

/// Silence these speakers and keep them so, or make all as it was before that. Gives the ones that
/// go on.
pub fn mute(on: bool, speakers: &[String]) -> Vec<String> {
    com();
    let mut keeper = KEEPER.lock().unwrap();
    // Waits for it, or it would silence them once more.
    *keeper = None;
    if !on {
        give_back();
        wait_for_the_rest();
        return vec![];
    }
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
    }
}

fn turn_to(to: f32) {
    let to = to.clamp(0., 1.);
    let by = to - there();
    *LATELY.lock().unwrap() = Some(Instant::now());
    THERE.store(to.to_bits(), Relaxed);
    if let Some(t) = &*TURNED.lock().unwrap() {
        let _ = t.send(Turn { to, by });
    }
}

/// The thread that keeps the speakers silent, and passes on what is done to their volume.
struct Keeper {
    thread: Option<JoinHandle<()>>,
    id: u32,
    speakers: Vec<String>,
}

const SHOW: u32 = WM_APP;
/// The volume of a speaker changed: how loud it is, and its place in the list with whether it is
/// mute in the lowest bit.
const TOUCHED: u32 = WM_APP + 1;
const END: u32 = WM_APP + 2;
/// What each key does: up, down, silent.
const KEYS: [VIRTUAL_KEY; 3] = [VK_VOLUME_UP, VK_VOLUME_DOWN, VK_VOLUME_MUTE];
/// As far as Windows goes with one press.
const STEP: f32 = 0.02;

/// Says that a volume changed. What Windows calls must not take long, so all else is done elsewhere.
#[implement(IAudioEndpointVolumeCallback)]
struct Touched(u32, usize);

impl IAudioEndpointVolumeCallback_Impl for Touched_Impl {
    fn OnNotify(&self, what: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        // SAFETY: Windows hands over one that lives as long as this call.
        if let Some(w) = unsafe { what.as_ref() }
            && w.guidEventContext != OURS
        {
            let level = w.fMasterVolume;
            let which = self.1 << 1 | usize::from(w.bMuted.as_bool());
            // SAFETY: a plain call. If the thread is gone, nothing happens.
            unsafe { PostThreadMessageW(self.0, TOUCHED, level.to_bits() as usize, which as isize) };
        }
        Ok(())
    }
}

/// A program that has just come. It is muted here and now, before it plays.
#[implement(IAudioSessionNotification)]
struct Came;

impl IAudioSessionNotification_Impl for Came_Impl {
    fn OnSessionCreated(&self, c: Ref<IAudioSessionControl>) -> Result<()> {
        c.as_ref().map_or(Ok(()), hush)
    }
}

struct Speaker {
    volume: IAudioEndpointVolume,
    touched: IAudioEndpointVolumeCallback,
    /// Its programs, when it is them who are muted.
    programs: Option<IAudioSessionManager2>,
}

impl Speaker {
    /// Shows how loud the other device is.
    fn show(&self, mute: Option<bool>) {
        // SAFETY: plain calls.
        unsafe {
            if self.programs.is_none() && !self.volume.GetMute().is_ok_and(|m| m.as_bool()) {
                // First of all this one: until then it can be heard.
                let _ = self.volume.SetMute(true, &OURS);
            }
            if let (Some(mute), Some(_)) = (mute, &self.programs) {
                let _ = self.volume.SetMute(mute, &OURS);
            }
            if mute != Some(true) && !near(self.volume.GetMasterVolumeLevelScalar().unwrap_or(-1.), there()) {
                let _ = self.volume.SetMasterVolumeLevelScalar(there(), &OURS);
            }
        }
    }

    fn silent(&self) -> bool {
        match &self.programs {
            Some(m) => programs(m, |c| drop(hush(c))).is_ok(),
            // SAFETY: a plain call.
            None => unsafe { self.volume.GetMute() }.is_ok_and(|m| m.as_bool()),
        }
    }
}

impl Keeper {
    fn new(speakers: Vec<String>) -> (Option<Self>, Vec<String>) {
        let (tx, rx) = mpsc::channel();
        let ids = speakers.clone();
        let thread = std::thread::Builder::new().name("quiet".into()).spawn(move || Self::keep(&ids, &tx));
        // It says who it is once it can be spoken to.
        match (thread, rx.recv()) {
            (Ok(t), Ok((id, loud))) => (Some(Self { thread: Some(t), id, speakers }), loud),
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
        let before = BEFORE.load(Relaxed);
        // SAFETY: plain calls. What Windows calls lives until all speakers have let go of it.
        unsafe {
            let me = GetCurrentThreadId();
            let mut m: MSG = std::mem::zeroed();
            // Makes the place where messages for this thread land.
            PeekMessageW(&mut m, none, 0, 0, PM_NOREMOVE);
            let came: IAudioSessionNotification = Came.into();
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
                        write_down(FILE_SPEAKERS, json!(*was));
                    }
                }
                let programs = part::<IAudioSessionManager2>(id).ok().filter(|_| before);
                if let Some(p) = &programs {
                    // Windows only tells about new ones after the list was asked for.
                    let _ = p.GetSessionEnumerator();
                    let _ = p.RegisterSessionNotification(&came);
                }
                let s = Speaker { volume, touched: Touched(me, all.len()).into(), programs };
                // Before it gets louder.
                let silent = before && s.silent();
                s.show(Some(false));
                if !silent && !s.silent() {
                    loud.push(id.clone());
                }
                let _ = s.volume.RegisterControlChangeNotify(&s.touched);
                all.push(s);
            }
            if !before {
                // Windows would let the speakers be heard with every press. If another program has
                // a key already, that one works as the slider does.
                for (i, k) in KEYS.iter().enumerate() {
                    RegisterHotKey(none, i as i32, 0, u32::from(*k));
                }
            }
            let _ = started.send((me, loud));
            // In case someone frees a program in the mixer, or one came unnoticed.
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
                        all.iter().for_each(|s| s.show(None));
                    }
                    TOUCHED => {
                        let mute = m.lParam & 1 == 1 && before;
                        let to = if mute { 0. } else { f32::from_bits(m.wParam as u32) };
                        if !near(to, now) {
                            turn_to(to);
                        }
                        // The one that was touched is as the person wants it already.
                        for (i, s) in all.iter().enumerate() {
                            if !before || i != m.lParam as usize >> 1 {
                                s.show(Some(mute));
                            }
                        }
                    }
                    SHOW => all.iter().for_each(|s| s.show(Some(false))),
                    WM_TIMER => all.iter().filter(|s| !s.silent()).for_each(|s| s.show(None)),
                    _ => {}
                }
            }
            KillTimer(none, clock);
            for i in 0..KEYS.len() {
                UnregisterHotKey(none, i as i32);
            }
            for s in &all {
                let _ = s.volume.UnregisterControlChangeNotify(&s.touched);
                if let Some(p) = &s.programs {
                    let _ = p.UnregisterSessionNotification(&came);
                }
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

/// The programs at a speaker, and whether each is mute.
pub fn muted(speaker: &str) -> Result<Vec<(String, bool)>> {
    com();
    let mut found = vec![];
    programs(&part(speaker)?, |c| {
        // SAFETY: a plain call.
        let mute = c.cast::<ISimpleAudioVolume>().and_then(|v| unsafe { v.GetMute() });
        let name = name_of(c).unwrap_or_default();
        let name = name.rsplit('\\').next().unwrap_or_default().split('%').next().unwrap_or_default();
        found.push((name.to_owned(), mute.is_ok_and(|m| m.as_bool())));
    })?;
    Ok(found)
}
