//! What only Windows has.

use std::net::Ipv4Addr;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eConsole, eRender};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoIncrementMTAUsage, CoInitializeEx,
};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GAA_FLAG_INCLUDE_GATEWAYS, GetAdaptersAddresses, IP_ADAPTER_ADDRESSES_LH,
};
use windows_sys::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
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

/// Silence the speakers. What is sent is taken before this.
pub fn mute(on: bool) {
    let set = || -> windows::core::Result<()> {
        com();
        // SAFETY: COM calls on objects that live as long as this function.
        unsafe {
            let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let speaker = all.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let volume: IAudioEndpointVolume = speaker.Activate(CLSCTX_ALL, None)?;
            volume.SetMute(on, std::ptr::null())
        }
    };
    let _ = set();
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
