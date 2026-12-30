//! Bluetooth of Windows: which devices are paired, calling them, and being called. The line itself
//! is a socket like any other, see `zrstream_core::blue`.

use anyhow::{Result, anyhow, bail};
use socket2::{Domain, Protocol, SockAddr, Socket, Type};
use std::io;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use windows_sys::Win32::Devices::Bluetooth::*;
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::Networking::WinSock::*;
use windows_sys::core::GUID;
use windows_sys::w;
use zrstream_core::blue::{Blue, Paired, Radio, SERVICE};
use zrstream_core::host::Enter;

/// Of the address family, and of the place where services make themselves known.
const FAMILY: u16 = 32;
const NAMES: u32 = 16;
/// Any that is free.
const ANY: u32 = u32::MAX;

static ENTER: OnceLock<Enter> = OnceLock::new();
/// Someone waits at the door.
static OPEN: AtomicBool = AtomicBool::new(false);
/// Looking takes a moment, and two at once would open two doors.
static LOOKING: Mutex<()> = Mutex::new(());

pub fn door(enter: Enter) {
    let _ = ENTER.set(enter);
}

/// How it is now. Opens the door when there is none and Bluetooth is on.
pub fn look() -> Blue {
    let _one = LOOKING.lock().unwrap();
    if !on() {
        return Blue { radio: Radio::Off, paired: vec![] };
    }
    if !OPEN.load(Relaxed)
        && let Some(enter) = ENTER.get()
        && let Ok(s) = listen()
    {
        OPEN.store(true, Relaxed);
        let enter = enter.clone();
        std::thread::spawn(move || wait(&s, &enter));
    }
    Blue { radio: Radio::On, paired: paired() }
}

/// Windows shows no radio when there is none, and none when it is switched off.
fn on() -> bool {
    let how = BLUETOOTH_FIND_RADIO_PARAMS { dwSize: size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32 };
    let mut radio = null_mut();
    // SAFETY: both structures outlive the call, and what it opens is closed once.
    unsafe {
        let find = BluetoothFindFirstRadio(&how, &mut radio);
        if find.is_null() {
            return false;
        }
        CloseHandle(radio);
        BluetoothFindRadioClose(find);
    }
    true
}

fn paired() -> Vec<Paired> {
    let how = BLUETOOTH_DEVICE_SEARCH_PARAMS {
        dwSize: size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32,
        fReturnAuthenticated: 1,
        ..Default::default()
    };
    let mut d =
        BLUETOOTH_DEVICE_INFO { dwSize: size_of::<BLUETOOTH_DEVICE_INFO>() as u32, ..Default::default() };
    let mut all = vec![];
    // SAFETY: both structures outlive the calls and say how large they are. Every bit pattern of the
    // address is a number.
    unsafe {
        let find = BluetoothFindFirstDevice(&how, &mut d);
        if find.is_null() {
            return all;
        }
        loop {
            let n = d.szName.iter().position(|c| *c == 0).unwrap_or(d.szName.len());
            let name = String::from_utf16_lossy(&d.szName[..n]);
            let new = Paired::new(text(d.Address.Anonymous.ullLong), name, d.ulClassofDevice);
            all.extend(new.filter(|_| d.fAuthenticated != 0));
            if BluetoothFindNextDevice(find, &mut d) == 0 {
                break;
            }
        }
        BluetoothFindDeviceClose(find);
    }
    all.sort_by(|a, b| a.name.cmp(&b.name));
    all
}

fn text(addr: u64) -> String {
    addr.to_be_bytes()[2..].iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(":")
}

fn number(addr: &str) -> Option<u64> {
    let b: Vec<u8> = addr.split(':').map(|b| u8::from_str_radix(b, 16).ok()).collect::<Option<_>>()?;
    (b.len() == 6).then(|| b.iter().fold(0, |n, b| n << 8 | *b as u64))
}

fn socket() -> io::Result<Socket> {
    Socket::new(Domain::from(FAMILY as i32), Type::STREAM, Some(Protocol::from(BTHPROTO_RFCOMM as i32)))
}

fn place(addr: u64, service: GUID, port: u32) -> io::Result<SockAddr> {
    let at = SOCKADDR_BTH { addressFamily: FAMILY, btAddr: addr, serviceClassId: service, port };
    // SAFETY: there is room for any kind of address, and we say how much of it this one takes.
    let made = unsafe {
        SockAddr::try_init(|to, len| {
            to.cast::<SOCKADDR_BTH>().write_unaligned(at);
            *len = size_of::<SOCKADDR_BTH>() as i32;
            Ok(())
        })
    };
    made.map(|((), a)| a)
}

fn read(a: &SockAddr) -> SOCKADDR_BTH {
    // SAFETY: only for addresses of Bluetooth sockets, and the room is larger than this.
    unsafe { a.as_ptr().cast::<SOCKADDR_BTH>().read_unaligned() }
}

/// Call one. Windows asks it first where our service is.
pub fn call(addr: &str) -> Result<Socket> {
    let to = number(addr).ok_or_else(|| anyhow!("that is not a Bluetooth address"))?;
    let s = socket()?;
    let Err(e) = s.connect(&place(to, GUID::from_u128(SERVICE), 0)?) else { return Ok(s) };
    match e.raw_os_error() {
        // It did not answer at all.
        Some(WSAETIMEDOUT | WSAEHOSTDOWN) => bail!("it does not answer. Is it near, with Bluetooth on?"),
        Some(WSAEACCES) => bail!("it does not trust this PC. Remove both from each other and pair again"),
        _ => bail!("zrStream does not answer there. Open it, and tap Bluetooth in it once"),
    }
}

/// A socket to wait at, and the note about it that others can find.
fn listen() -> Result<Socket> {
    let s = socket()?;
    s.bind(&place(0, GUID::from_u128(0), ANY)?)?;
    s.listen(4)?;
    let mut at = read(&s.local_addr()?);
    let mut service = GUID::from_u128(SERVICE);
    let mut here = CSADDR_INFO {
        LocalAddr: SOCKET_ADDRESS {
            lpSockaddr: (&raw mut at).cast(),
            iSockaddrLength: size_of::<SOCKADDR_BTH>() as i32,
        },
        RemoteAddr: SOCKET_ADDRESS { lpSockaddr: null_mut(), iSockaddrLength: 0 },
        iSocketType: SOCK_STREAM,
        iProtocol: BTHPROTO_RFCOMM as i32,
    };
    let note = WSAQUERYSETW {
        dwSize: size_of::<WSAQUERYSETW>() as u32,
        lpszServiceInstanceName: w!("zrStream").cast_mut(),
        lpServiceClassId: &mut service,
        dwNameSpace: NAMES,
        dwNumberOfCsAddrs: 1,
        lpcsaBuffer: &mut here,
        ..Default::default()
    };
    // SAFETY: all it points to outlives the call. Windows takes the note down with the socket.
    if unsafe { WSASetServiceW(&note, RNRSERVICE_REGISTER, 0) } != 0 {
        return Err(io::Error::last_os_error().into());
    }
    Ok(s)
}

/// Until Bluetooth is switched off. Then `look` opens another one, once it is on again.
fn wait(s: &Socket, enter: &Enter) {
    while let Ok((guest, from)) = s.accept() {
        enter(guest, text(read(&from).btAddr));
    }
    // Not over and over, should it fail at once.
    std::thread::sleep(std::time::Duration::from_secs(2));
    OPEN.store(false, Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_read_as_it_is_written() {
        assert_eq!(text(0x001A_7DDA_7113), "00:1A:7D:DA:71:13");
        assert_eq!(number("00:1a:7D:DA:71:13"), Some(0x001A_7DDA_7113));
        assert_eq!((number("00:1A"), number("192.168.1.2")), (None, None));
        let a = place(7, GUID::from_u128(SERVICE), 3).unwrap();
        let (b, port) = (read(&a).btAddr, read(&a).port);
        assert_eq!((b, port, a.len() as usize), (7, 3, 30));
    }

    /// With the real Windows, which may have no Bluetooth. That is an answer too.
    #[test]
    fn windows_says_how_it_is() {
        let b = look();
        assert!(b.radio == Radio::On || b.paired.is_empty(), "{b:?}");
        if b.radio == Radio::Off {
            assert!(call("00:1A:7D:DA:71:13").is_err());
        }
    }
}
