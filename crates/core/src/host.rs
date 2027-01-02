//! What the core needs from the device it runs on.

use crate::blue::Blue;
use crate::model::{Kind, Power};
use crate::wire::MediaKey;
use anyhow::Result;
use serde::Serialize;
use socket2::Socket;
use std::fs::File;
use std::net::Ipv4Addr;
use std::sync::Arc;

/// Fills stereo samples, given how many microseconds until they are heard.
pub type Render = Box<dyn FnMut(&mut [f32], i64) + Send>;
/// Takes stereo samples.
pub type Listen = Box<dyn FnMut(&[f32]) + Send>;
/// Told the rate the device runs at, gives what to call.
pub type MakeRender<'a> = &'a mut dyn FnMut(u32) -> Result<Render>;
pub type MakeListen<'a> = &'a mut dyn FnMut(u32) -> Listen;

/// Who called over Bluetooth, and its address there.
pub type Enter = Arc<dyn Fn(Socket, String) + Send + Sync>;

/// What sound flows over.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Busy {
    #[default]
    No,
    /// Only over Bluetooth, which shares the air with Wi-Fi.
    Bluetooth,
    Network,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Device {
    /// To find it again.
    pub id: String,
    pub name: String,
    pub default: bool,
    /// Another app can use it as a microphone, like a virtual cable.
    pub cable: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Devices {
    pub speakers: Vec<Device>,
    pub microphones: Vec<Device>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ear {
    System,
    Mic,
}

/// Sound is running for as long as this is kept.
pub trait Running: Send {
    /// The device is gone or changed, and has to be opened again.
    fn lost(&self) -> bool {
        false
    }

    /// How often the system itself lost sound, as we were too slow for it.
    fn holes(&self) -> u64 {
        0
    }
}

/// The person has to allow it first, on this device.
#[derive(Debug)]
pub struct NeedsYes;

impl std::fmt::Display for NeedsYes {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("This has to be allowed first")
    }
}

impl std::error::Error for NeedsYes {}

pub trait Host: Send + Sync + 'static {
    /// The device's own name, what it is, and its system.
    fn about(&self) -> (String, Kind, String);
    /// A computer to carry around, so its picture is one with a keyboard.
    fn laptop(&self) -> bool {
        false
    }
    fn devices(&self) -> Devices {
        Devices::default()
    }
    /// The system works on what programs play, in a way that can be heard in what is sent.
    fn enhanced(&self) -> bool {
        false
    }
    /// Have the system leave alone what programs play, or do as before. Asked again and again, as
    /// another speaker may be used now. False if the system does not let us.
    fn plain(&self, _on: bool) -> bool {
        true
    }
    fn speaker(&self, device: Option<&str>, fast: bool, make: MakeRender) -> Result<Box<dyn Running>>;
    fn listen(
        &self,
        ear: Ear,
        device: Option<&str>,
        fast: bool,
        make: MakeListen,
    ) -> Result<Box<dyn Running>>;
    fn key(&self, _: MediaKey) {}
    /// Addresses worth asking even when nobody answers a call to all, such as a hotspot's.
    fn gateways(&self) -> Vec<Ipv4Addr> {
        vec![]
    }
    /// Sound flows, or no longer does.
    fn busy(&self, _: Busy) {}
    /// How Bluetooth is and who it is paired with. Asked every few seconds, which is also the time to
    /// open the door for calls, as Bluetooth may have been off before.
    fn blue(&self) -> Blue {
        Blue::default()
    }
    /// Who calls over Bluetooth is to be let in here.
    fn blue_door(&self, _: Enter) {}
    /// Call a paired device. Takes as long as it takes.
    fn blue_call(&self, _addr: &str) -> Result<Socket> {
        anyhow::bail!("this device has no Bluetooth")
    }
    /// The batteries here. Asked every few seconds.
    fn power(&self) -> Power {
        Power::default()
    }
    /// Silence the device's own speakers, or no longer do so. Then `stay` leaves them silent, but as
    /// anyone would: a touch of the volume ends it.
    fn mute(&self, _on: bool, _stay: bool) -> Result<()> {
        Ok(())
    }
    /// A new file for a recording, among the person's music, and what to call that place. Its
    /// name has the date and what it is, such as "from Pixel 9".
    fn record(&self, _what: &str) -> Result<(File, String)> {
        anyhow::bail!("This device has no place for recordings")
    }
    /// All of it is written.
    fn recorded(&self, _place: &str) {}
    /// What this address on the internet says.
    fn fetch(&self, _url: &str) -> Option<String> {
        None
    }
}
