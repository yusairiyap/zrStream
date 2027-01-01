//! What only Windows has.

use std::ffi::c_void;
use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoIncrementMTAUsage, CoInitializeEx};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GAA_FLAG_INCLUDE_GATEWAYS, GetAdaptersAddresses, IP_ADAPTER_ADDRESSES_LH,
};
use windows_sys::Win32::Networking::WinHttp::*;
use windows_sys::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::Power::{
    GetPwrCapabilities, GetSystemPowerStatus, POWER_PLATFORM_ROLE_V2, PlatformRoleMobile, PlatformRoleSlate,
    PlatformRoleUnspecified, PowerDeterminePlatformRoleEx, SYSTEM_POWER_CAPABILITIES, SYSTEM_POWER_STATUS,
};
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW,
    RegSetKeyValueW,
};
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::{FOLDERID_Music, SHGetKnownFolderPath};
use windows_sys::w;
use zrstream_core::model::Battery;
use zrstream_core::wire::MediaKey;

/// A battery says little: one that only bridges a power cut looks the same. What the computer was
/// built as stands in its firmware, and if not, a lid gives it away.
pub fn laptop() -> bool {
    // SAFETY: plain calls, with a place to write that is valid if empty.
    unsafe {
        let role = PowerDeterminePlatformRoleEx(POWER_PLATFORM_ROLE_V2);
        if role != PlatformRoleUnspecified {
            return [PlatformRoleMobile, PlatformRoleSlate].contains(&role);
        }
        let mut can: SYSTEM_POWER_CAPABILITIES = std::mem::zeroed();
        GetPwrCapabilities(&mut can) && can.LidPresent
    }
}

/// How full the battery is, of what has one to be carried around with.
pub fn battery() -> Option<Battery> {
    if !laptop() {
        return None;
    }
    // SAFETY: a plain call, with a place to write that is valid if empty.
    let s = unsafe {
        let mut s: SYSTEM_POWER_STATUS = std::mem::zeroed();
        (GetSystemPowerStatus(&mut s) != 0).then_some(s)?
    };
    // 255 is not known. It counts as charging when plugged in, as full ones do on phones.
    (s.BatteryLifePercent <= 100)
        .then_some(Battery { percent: s.BatteryLifePercent, charging: s.ACLineStatus == 1 })
}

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

/// Which Windows this is. 11 starts at 22000. Asked in another way, it says what suits the program.
pub fn build() -> u32 {
    let mut b = [0u16; 16];
    let mut size = size_of_val(&b) as u32;
    let (at, name) = (w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"), w!("CurrentBuildNumber"));
    // SAFETY: Windows writes no more than `size` bytes.
    unsafe {
        RegGetValueW(HKEY_LOCAL_MACHINE, at, name, RRF_RT_REG_SZ, null_mut(), b.as_mut_ptr() as _, &mut size)
    };
    String::from_utf16_lossy(&b).trim_end_matches('\0').parse().unwrap_or(0)
}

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
