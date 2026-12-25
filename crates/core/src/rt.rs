//! Asking the system to treat sound as urgent.

/// The calling thread handles sound: let it go before others.
pub fn urgent() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Threading::{
            AvSetMmThreadCharacteristicsW, GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
        };
        let mut index = 0;
        // SAFETY: a constant name and a valid out pointer. The handle ends with the thread.
        unsafe {
            if AvSetMmThreadCharacteristicsW(windows_sys::w!("Pro Audio"), &mut index).is_null() {
                SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
            }
        }
    }
    #[cfg(unix)]
    // SAFETY: plain system call. Without the right to do so nothing changes. Android gives apps
    // that right; -16 is what it calls audio priority.
    unsafe {
        libc::setpriority(libc::PRIO_PROCESS as _, 0, -16);
    }
}

/// Mark packets as voice, which gives them Wi-Fi's fast lane (WMM, access category VO).
pub fn fast_lane(s: &socket2::Socket) {
    #[cfg(not(windows))]
    let _ = s.set_tos_v4(0xb8);
    let _ = s.set_send_buffer_size(1 << 18);
    let _ = s.set_recv_buffer_size(1 << 19);
}

/// Windows ignores the mark on the socket and wants to be told for every destination.
#[cfg(windows)]
pub mod qos {
    use std::net::SocketAddr;
    use std::os::windows::io::AsRawSocket;
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::NetworkManagement::QoS::{
        QOS_NON_ADAPTIVE_FLOW, QOS_VERSION, QOSAddSocketToFlow, QOSCloseHandle, QOSCreateHandle,
        QOSTrafficTypeVoice,
    };

    pub struct Fast(HANDLE);

    // SAFETY: the handle may be used and closed from any thread.
    unsafe impl Send for Fast {}
    unsafe impl Sync for Fast {}

    impl Fast {
        pub fn new(s: &impl AsRawSocket, to: SocketAddr) -> Option<Self> {
            let version = QOS_VERSION { MajorVersion: 1, MinorVersion: 0 };
            let to = socket2::SockAddr::from(to);
            let (mut h, mut flow) = (std::ptr::null_mut(), 0);
            // SAFETY: all pointers outlive the calls.
            unsafe {
                if QOSCreateHandle(&version, &mut h) == 0 {
                    return None;
                }
                let kind = QOSTrafficTypeVoice;
                let socket = s.as_raw_socket() as usize;
                QOSAddSocketToFlow(h, socket, to.as_ptr().cast(), kind, QOS_NON_ADAPTIVE_FLOW, &mut flow);
            }
            Some(Self(h))
        }
    }

    impl Drop for Fast {
        fn drop(&mut self) {
            // SAFETY: made by `QOSCreateHandle`, closed once.
            unsafe { QOSCloseHandle(self.0) };
        }
    }
}

/// While this lives, Windows leaves the Wi-Fi alone: no search for other networks, which would
/// stop everything for up to 150 ms about once a minute. Drivers may ignore it.
#[cfg(windows)]
pub mod calm {
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::NetworkManagement::WiFi::{
        WLAN_INTERFACE_INFO_LIST, WlanCloseHandle, WlanEnumInterfaces, WlanFreeMemory, WlanOpenHandle,
        WlanSetInterface, wlan_intf_opcode_background_scan_enabled, wlan_intf_opcode_media_streaming_mode,
    };

    pub struct CalmWifi(HANDLE);

    // SAFETY: the handle may be used and closed from any thread.
    unsafe impl Send for CalmWifi {}

    impl CalmWifi {
        pub fn new() -> Option<Self> {
            let (mut h, mut version) = (std::ptr::null_mut(), 0);
            // SAFETY: valid out pointers, results are checked.
            unsafe {
                if WlanOpenHandle(2, std::ptr::null(), &mut version, &mut h) != 0 {
                    return None;
                }
                set(h, true);
            }
            Some(Self(h))
        }
    }

    unsafe fn set(h: HANDLE, calm: bool) {
        let mut list: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
        // SAFETY: the list is only read when the call says it is there, and freed after.
        unsafe {
            if WlanEnumInterfaces(h, std::ptr::null(), &mut list) != 0 || list.is_null() {
                return;
            }
            let n = (*list).dwNumberOfItems as usize;
            let first = (&raw const (*list).InterfaceInfo)
                .cast::<windows_sys::Win32::NetworkManagement::WiFi::WLAN_INTERFACE_INFO>();
            for i in 0..n {
                let id = &(*first.add(i)).InterfaceGuid;
                for (what, v) in [
                    (wlan_intf_opcode_media_streaming_mode, calm as i32),
                    (wlan_intf_opcode_background_scan_enabled, !calm as i32),
                ] {
                    WlanSetInterface(h, id, what, 4, (&raw const v).cast(), std::ptr::null());
                }
            }
            WlanFreeMemory(list.cast());
        }
    }

    impl Drop for CalmWifi {
        fn drop(&mut self) {
            // SAFETY: made by `WlanOpenHandle`, closed once.
            unsafe {
                set(self.0, false);
                WlanCloseHandle(self.0, std::ptr::null());
            }
        }
    }
}
