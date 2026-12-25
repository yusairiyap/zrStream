//! What only Windows has.

use std::ffi::c_void;
use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tokio::sync::mpsc::UnboundedSender;
use windows::Win32::Media::Audio::Endpoints::{
    IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl,
};
use windows::Win32::Media::Audio::{AUDIO_VOLUME_NOTIFICATION_DATA, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoIncrementMTAUsage, CoInitializeEx,
};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::core::{GUID, HSTRING, implement};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GAA_FLAG_INCLUDE_GATEWAYS, GetAdaptersAddresses, IP_ADAPTER_ADDRESSES_LH,
};
use windows_sys::Win32::Networking::WinHttp::*;
use windows_sys::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::{FOLDERID_Music, SHGetKnownFolderPath};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetMessageW, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, WM_APP, WM_HOTKEY,
};
use windows_sys::w;
use zrstream_core::wire::MediaKey;

/// As if the key on a keyboard was pressed, so it reaches whatever plays.
pub fn press(key: MediaKey) {
    let k = match key {
        MediaKey::Toggle => VK_MEDIA_PLAY_PAUSE,
        MediaKey::Next => VK_MEDIA_NEXT_TRACK,
        MediaKey::Previous => VK_MEDIA_PREV_TRACK,
        MediaKey::Louder => VK_VOLUME_UP,
        MediaKey::Quieter => VK_VOLUME_DOWN,
        MediaKey::Mute => VK_VOLUME_MUTE,
    };
    // SAFETY: plain calls.
    unsafe {
        keybd_event(k as u8, 0, KEYEVENTF_EXTENDEDKEY, 0);
        keybd_event(k as u8, 0, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP, 0);
    }
}

/// To be called before anything opens or looks for a speaker. Threads come and go here, and a
/// driver that comes with effects may be asked from another one than the first time. With all of
/// them in the same COM apartment that makes no difference to it.
pub fn com() {
    static STAY: std::sync::Once = std::sync::Once::new();
    // SAFETY: plain calls. Where the thread has another mode already, as the window's has, this
    // changes nothing.
    unsafe {
        STAY.call_once(|| drop(CoIncrementMTAUsage()));
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
}

/// Speakers that are silent because of us: which, how loud they were, and whether they were mute.
static SILENT: Mutex<Vec<(String, f32, bool)>> = Mutex::new(vec![]);
static KEEPER: Mutex<Option<Keeper>> = Mutex::new(None);

/// The same in a file, as Windows remembers a volume for longer than we may run.
fn write_down(all: &[(String, f32, bool)]) {
    let file = crate::home().join("quiet.json");
    let _ = if all.is_empty() {
        std::fs::remove_file(file)
    } else {
        std::fs::write(file, serde_json::to_vec(all).unwrap_or_default())
    };
}

/// After a crash, or when Windows was shut down in between: as it was before.
pub fn make_up() {
    let file = std::fs::read(crate::home().join("quiet.json"));
    if let Some(was) = file.ok().and_then(|b| serde_json::from_slice(&b).ok()) {
        *SILENT.lock().unwrap() = was;
        mute(false, &[]);
    }
}

fn volume(id: &str) -> windows::core::Result<IAudioEndpointVolume> {
    // SAFETY: COM calls on objects that live as long as this function.
    unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        all.GetDevice(&HSTRING::from(id))?.Activate(CLSCTX_ALL, None)
    }
}

/// Marks what we do to a volume ourselves.
const OURS: GUID = GUID::from_u128(0x7a72_5374_7265_616d_7175_6965_7400_0001);

/// Mute, with the volume at how loud the other device is: that is what it sets meanwhile.
fn silence(id: &str, v: &IAudioEndpointVolume) -> bool {
    // SAFETY: plain calls.
    unsafe {
        let is_mute = || v.GetMute().is_ok_and(|m| m.as_bool());
        let level = v.GetMasterVolumeLevelScalar().unwrap_or(0.);
        let mut all = SILENT.lock().unwrap();
        if !all.iter().any(|o| o.0 == id) {
            all.push((id.into(), level, is_mute()));
            write_down(&all);
        }
        // First of all this one: until then it can be heard.
        if !is_mute() {
            let _ = v.SetMute(true, &OURS);
        }
        let there = there();
        if is_mute() && (level - there).abs() > 0.004 {
            let _ = v.SetMasterVolumeLevelScalar(there, &OURS);
        }
        is_mute()
    }
}

/// Silence these speakers and keep them so, or make all as it was before that. What is sent is
/// taken before this. Gives the ones that go on.
pub fn mute(on: bool, speakers: &[String]) -> Vec<String> {
    com();
    let mut keeper = KEEPER.lock().unwrap();
    // Waits for it, or it would silence them once more.
    *keeper = None;
    if on {
        let loud = speakers.iter().filter(|id| !volume(id).is_ok_and(|v| silence(id, &v)));
        let loud = loud.cloned().collect();
        *keeper = Keeper::new(speakers.to_vec());
        return loud;
    }
    let mut all = SILENT.lock().unwrap();
    // One that was unplugged meanwhile has its turn the next time.
    all.retain(|(id, level, mute)| {
        // SAFETY: plain calls.
        let back = volume(id).and_then(|v| unsafe {
            v.SetMasterVolumeLevelScalar(*level, null())?;
            v.SetMute(*mute, null())
        });
        back.is_err()
    });
    write_down(&all);
    vec![]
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

pub fn on_turn(to: UnboundedSender<Turn>) {
    *TURNED.lock().unwrap() = Some(to);
}

/// So loud is the other device, whoever changed that.
pub fn show(v: f32) {
    let v = v.clamp(0., 1.);
    if (v - there()).abs() < 0.004 {
        return;
    }
    // While someone turns it, what comes back from there is older than what is on its way.
    if LATELY.lock().unwrap().is_some_and(|t| t.elapsed() < Duration::from_millis(800)) {
        return;
    }
    THERE.store(v.to_bits(), Relaxed);
    if let Ok(k) = KEEPER.try_lock()
        && let Some(k) = &*k
    {
        k.say(SHOW, 0);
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

/// Keeps the speakers silent, and passes on what is done to their volume. The volume keys come
/// here instead of to Windows, which would let the speakers be heard with every press. With its
/// slider that cannot be prevented, so they are silenced again at once.
struct Keeper(u32, Option<JoinHandle<()>>);

const SHOW: u32 = WM_APP;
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
    fn OnNotify(&self, what: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> windows::core::Result<()> {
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

impl Keeper {
    fn new(speakers: Vec<String>) -> Option<Self> {
        let (tx, rx) = mpsc::channel();
        let thread = std::thread::Builder::new().name("quiet".into());
        let thread = thread.spawn(move || Self::keep(&speakers, &tx)).ok()?;
        // It says who it is once it can be spoken to.
        Some(Self(rx.recv().ok()?, Some(thread)))
    }

    fn say(&self, what: u32, w: usize) {
        // SAFETY: a plain call.
        unsafe { PostThreadMessageW(self.0, what, w, 0) };
    }

    fn keep(speakers: &[String], started: &mpsc::Sender<u32>) {
        com();
        zrstream_core::rt::urgent();
        // SAFETY: plain calls. `by` lives until all speakers have let go of it.
        unsafe {
            let me = GetCurrentThreadId();
            let mut m: MSG = std::mem::zeroed();
            // Makes the place where messages for this thread land.
            PeekMessageW(&mut m, null_mut(), 0, 0, PM_NOREMOVE);
            let all: Vec<_> = speakers.iter().filter_map(|id| Some((id, volume(id).ok()?))).collect();
            let by: IAudioEndpointVolumeCallback = Touched(me).into();
            for (_, v) in &all {
                let _ = v.RegisterControlChangeNotify(&by);
            }
            // If another program has one already, that key works as the slider does.
            for (i, k) in KEYS.iter().enumerate() {
                RegisterHotKey(null_mut(), i as i32, 0, u32::from(*k));
            }
            let _ = started.send(me);
            let silent = || {
                for (id, v) in &all {
                    silence(id, v);
                }
            };
            // Something may have happened before this was told.
            silent();
            let mut before = 0.5;
            while GetMessageW(&mut m, null_mut(), 0, 0) > 0 && m.message != END {
                match m.message {
                    WM_HOTKEY => {
                        let now = there();
                        match m.wParam {
                            0 => turn_to(now + STEP),
                            1 => turn_to(now - STEP),
                            _ if now > 0. => {
                                before = now;
                                turn_to(0.);
                            }
                            _ => turn_to(before),
                        }
                    }
                    TOUCHED => {
                        let to = f32::from_bits(m.wParam as u32);
                        if (to - there()).abs() > 0.004 {
                            turn_to(to);
                        }
                    }
                    _ => {}
                }
                silent();
            }
            for i in 0..KEYS.len() {
                UnregisterHotKey(null_mut(), i as i32);
            }
            for (_, v) in &all {
                let _ = v.UnregisterControlChangeNotify(&by);
            }
        }
    }
}

impl Drop for Keeper {
    fn drop(&mut self) {
        self.say(END, 0);
        if let Some(t) = self.1.take() {
            let _ = t.join();
        }
    }
}

/// Turns its volume as someone does with the slider of Windows. For `--try-sound`.
pub fn turn(id: &str, to: f32) -> windows::core::Result<()> {
    com();
    let v = volume(id)?;
    // SAFETY: plain calls.
    unsafe {
        v.SetMasterVolumeLevelScalar(to, null())?;
        v.SetMute(false, null())
    }
}

pub fn level(id: &str) -> windows::core::Result<(f32, bool)> {
    com();
    let v = volume(id)?;
    // SAFETY: plain calls.
    unsafe { Ok((v.GetMasterVolumeLevelScalar()?, v.GetMute()?.as_bool())) }
}

/// The way out of each network. On a phone's hotspot or cable that is the phone.
pub fn gateways() -> Vec<Ipv4Addr> {
    let mut size = 32_768u32;
    let mut found = vec![];
    for _ in 0..3 {
        // Aligned for the list that Windows writes into it.
        let mut b = vec![0u64; size as usize / 8 + 1];
        let first = b.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        // SAFETY: `b` has the size we name, and the list in it is only read while it lives.
        unsafe {
            let r = GetAdaptersAddresses(
                AF_INET as u32,
                GAA_FLAG_INCLUDE_GATEWAYS,
                std::ptr::null(),
                first,
                &mut size,
            );
            if r == 111 {
                // Larger than thought. `size` now says how large.
                continue;
            }
            if r != 0 {
                break;
            }
            let mut a = first.cast_const();
            while !a.is_null() {
                let mut g = (*a).FirstGatewayAddress;
                while !g.is_null() {
                    let s = (*g).Address.lpSockaddr;
                    if !s.is_null() && (*s).sa_family == AF_INET {
                        let ip = (*s.cast::<SOCKADDR_IN>()).sin_addr.S_un.S_addr;
                        found.push(Ipv4Addr::from(ip.to_ne_bytes()));
                    }
                    g = (*g).Next;
                }
                a = (*a).Next;
            }
        }
        break;
    }
    found
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// The person's music folder, which may have been moved.
pub fn music() -> Option<PathBuf> {
    let mut at = null_mut();
    // SAFETY: Windows gives a text that ends with 0, and wants it back.
    unsafe {
        let r = SHGetKnownFolderPath(&FOLDERID_Music, 0, null_mut(), &mut at);
        let path = (r == 0 && !at.is_null()).then(|| {
            let n = (0..).take_while(|i| *at.add(*i) != 0).count();
            PathBuf::from(String::from_utf16_lossy(std::slice::from_raw_parts(at, n)))
        });
        CoTaskMemFree(at as _);
        path
    }
}

/// The date and time here, in a form that files can have in their name.
pub fn stamp() -> String {
    let mut t = Default::default();
    // SAFETY: fills in a structure of ours.
    unsafe { GetLocalTime(&mut t) };
    let (h, m, s) = (t.wHour, t.wMinute, t.wSecond);
    format!("{:04}-{:02}-{:02} {h:02}.{m:02}.{s:02}", t.wYear, t.wMonth, t.wDay)
}

const RUN: windows_sys::core::PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const NAME: windows_sys::core::PCWSTR = w!("zrStream");

/// What Windows starts for this person after signing in, if that is us.
pub fn started() -> Option<String> {
    let mut b = [0u16; 1024];
    let mut size = size_of_val(&b) as u32;
    // SAFETY: Windows writes no more than `size` bytes, and ends them with a 0.
    let r = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, RUN, NAME, RRF_RT_REG_SZ, null_mut(), b.as_mut_ptr() as _, &mut size)
    };
    (r == 0).then(|| String::from_utf16_lossy(&b[..(size as usize / 2).saturating_sub(1)]))
}

/// Have Windows start this, or nothing.
pub fn start(command: Option<&str>) {
    // SAFETY: plain calls with texts that end with 0.
    unsafe {
        match command {
            Some(c) => {
                let c = wide(c);
                RegSetKeyValueW(HKEY_CURRENT_USER, RUN, NAME, REG_SZ, c.as_ptr() as _, c.len() as u32 * 2);
            }
            None => {
                RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME);
            }
        }
    }
}

/// Something of WinHTTP that has to be given back.
struct Web(*mut c_void);
impl Drop for Web {
    fn drop(&mut self) {
        // SAFETY: a handle that was opened, once.
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn web(h: *mut c_void) -> Option<Web> {
    (!h.is_null()).then_some(Web(h))
}

/// What a page says, with Windows' own HTTPS and proxy settings.
pub fn fetch(url: &str) -> Option<String> {
    let (host, path) = url.strip_prefix("https://")?.split_once('/')?;
    let (host, path) = (wide(host), wide(&format!("/{path}")));
    // SAFETY: each handle lives until the end of this, and the texts end with 0.
    unsafe {
        let how = WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY;
        let me = web(WinHttpOpen(w!("zrStream"), how, null(), null(), 0))?;
        WinHttpSetTimeouts(me.0, 10_000, 10_000, 10_000, 10_000);
        let to = web(WinHttpConnect(me.0, host.as_ptr(), INTERNET_DEFAULT_HTTPS_PORT, 0))?;
        let safe = WINHTTP_FLAG_SECURE;
        let ask = web(WinHttpOpenRequest(to.0, w!("GET"), path.as_ptr(), null(), null(), null(), safe))?;
        if WinHttpSendRequest(ask.0, null(), 0, null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(ask.0, null_mut()) == 0
        {
            return None;
        }
        let mut all = vec![];
        let mut b = [0u8; 8192];
        loop {
            let mut n = 0;
            if WinHttpReadData(ask.0, b.as_mut_ptr() as _, b.len() as u32, &mut n) == 0 {
                return None;
            }
            all.extend(&b[..n as usize]);
            // Nothing asked for here is that long.
            if n == 0 || all.len() > 1 << 20 {
                return String::from_utf8(all).ok();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With the real Windows, so only there.
    #[test]
    fn windows_starts_it_and_gives_it_a_place_and_news() {
        let before = started();
        let mine = "\"C:\\Some folder\\zrStream.exe\" --hidden";
        start(Some(mine));
        assert_eq!(started().as_deref(), Some(mine));
        start(None);
        assert_eq!(started(), None);
        start(before.as_deref());

        assert!(music().is_some_and(|m| m.is_absolute()));
        assert!(stamp().starts_with("20") && stamp().len() == 19, "{}", stamp());

        // Without a release yet, or when asked too often, there is still an answer.
        let said = fetch(zrstream_core::news::ASK).unwrap_or_default();
        assert!(said.contains("tag_name") || said.contains("message"), "{said}");
        assert_eq!(fetch("https://nowhere.invalid/x"), None);
    }
}
