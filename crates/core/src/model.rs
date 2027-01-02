//! What can be chosen: codecs, tunings, presets, and what flows where.

use serde::{Deserialize, Serialize};

/// Everything inside runs at this rate, two channels, `f32`.
pub const RATE: u32 = 48_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Codec {
    #[default]
    Opus,
    /// Nothing is lost, but 1.5 Mbit/s.
    Pcm16,
    /// The same with 24 bits, 2.3 Mbit/s.
    Pcm24,
}

impl Codec {
    /// The most samples of it that fit a packet.
    pub fn longest(self) -> u32 {
        match self {
            Codec::Opus => 960,
            Codec::Pcm16 => 240,
            Codec::Pcm24 => 120,
        }
    }
}

/// How a stream is made and kept smooth. Both ends know the whole of it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tuning {
    pub codec: Codec,
    /// Opus only, 32 to 510.
    pub kbps: u32,
    pub stereo: bool,
    /// Samples in a packet: 120, 240, 480 or 960, so 2.5 to 20 ms.
    pub frame: u32,
    /// Follow the network, or stay at `buffer_ms`.
    pub auto_buffer: bool,
    /// The least that is held back, or all of it when it does not follow the network.
    pub buffer_ms: u32,
    /// It never follows the network further than this.
    pub max_ms: u32,
    /// The share of packets that must be in time: the more nines, the fewer dropouts and the
    /// more delay. In tenths of a percent, 900 to 999.
    pub on_time: u32,
    /// Every packet also carries this many of the ones before it, 0 to 2.
    pub copies: u8,
    /// Ask again for what is missing, when there is time.
    pub resend: bool,
    /// Turn quality down and copies up while the network struggles.
    pub adapt: bool,
    /// Get rid of delay by cutting out tiny pieces, instead of only playing a little faster.
    pub quick: bool,
    /// Send something this often so the phone's Wi-Fi does not doze off. 0 is never.
    pub wake_ms: u32,
    /// Ask the system for its fast way to the speaker. On Android that one leaves out the phone's
    /// own sound effects, such as Dolby and its equaliser, so it sounds unlike other apps.
    pub fast_path: bool,
    /// Opus' effort, 0 to 10.
    pub effort: u8,
}

impl Default for Tuning {
    fn default() -> Self {
        PRESETS[0].tuning
    }
}

impl Tuning {
    /// Values from a file or another device, brought within what works.
    pub fn sane(mut self) -> Self {
        self.kbps = self.kbps.clamp(32, 510);
        if ![120, 240, 480, 960].contains(&self.frame) {
            self.frame = 240;
        }
        // Larger ones would not fit a packet.
        self.frame = self.frame.min(self.codec.longest());
        self.buffer_ms = self.buffer_ms.min(1000);
        self.max_ms = self.max_ms.clamp(self.buffer_ms.max(10), 1500);
        self.on_time = self.on_time.clamp(900, 999);
        self.copies = self.copies.min(2);
        if self.codec != Codec::Opus {
            self.copies = 0;
        }
        self.wake_ms = if self.wake_ms == 0 { 0 } else { self.wake_ms.clamp(5, 200) };
        self.effort = self.effort.min(10);
        self
    }

    /// As it goes over Bluetooth, whatever the preset: that line has room for about a tenth of a
    /// Wi-Fi's. So it is always Opus, in packets that are not too many. Nothing gets lost there, only
    /// late, so copies and asking again would make it worse. Both ends do this to the same tuning.
    pub fn over_bluetooth(mut self) -> Self {
        if self.codec != Codec::Opus {
            (self.codec, self.kbps, self.effort) = (Codec::Opus, 320, 8);
        }
        self.kbps = self.kbps.min(320);
        self.frame = self.frame.max(480);
        (self.copies, self.resend, self.adapt, self.wake_ms) = (0, false, true, 0);
        if self.auto_buffer {
            // Other radio traffic holds it up for longer than on Wi-Fi.
            self.buffer_ms = self.buffer_ms.max(30);
            self.max_ms = self.max_ms.max(400);
        }
        self.sane()
    }

    pub fn frame_us(&self) -> i64 {
        self.frame as i64 * 1_000_000 / RATE as i64
    }

    /// What it takes from the network, in kbit/s, headers included.
    pub fn network_kbps(&self) -> u32 {
        let ch = if self.stereo { 2 } else { 1 };
        let sound = match self.codec {
            Codec::Opus => self.kbps * (1 + self.copies as u32),
            Codec::Pcm16 => 48 * 16 * ch,
            Codec::Pcm24 => 48 * 24 * ch,
        };
        sound + 78 * 8 * (RATE / self.frame) / 1000
    }
}

/// A named tuning that ships with the app.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Preset {
    pub id: &'static str,
    pub name: &'static str,
    pub line: &'static str,
    pub tuning: Tuning,
}

const BASE: Tuning = Tuning {
    codec: Codec::Opus,
    kbps: 256,
    stereo: true,
    frame: 480,
    auto_buffer: true,
    buffer_ms: 15,
    max_ms: 250,
    on_time: 998,
    copies: 0,
    resend: true,
    adapt: true,
    quick: false,
    wake_ms: 20,
    fast_path: true,
    effort: 6,
};

/// The first one is where everybody starts.
pub const PRESETS: [Preset; 7] = [
    Preset { id: "auto", name: "Auto", line: "Follows your network", tuning: BASE },
    Preset {
        id: "game",
        name: "Gaming",
        line: "The least delay",
        tuning: Tuning {
            kbps: 160,
            frame: 120,
            buffer_ms: 2,
            max_ms: 80,
            on_time: 970,
            quick: true,
            wake_ms: 10,
            effort: 4,
            ..BASE
        },
    },
    Preset {
        id: "movie",
        name: "Movies",
        line: "Smooth, lips in time",
        tuning: Tuning { buffer_ms: 30, max_ms: 200, ..BASE },
    },
    Preset {
        id: "hifi",
        name: "Hi-Fi",
        line: "Every bit, 24 of them",
        tuning: Tuning {
            codec: Codec::Pcm24,
            frame: 120,
            buffer_ms: 100,
            max_ms: 400,
            on_time: 999,
            adapt: false,
            fast_path: false,
            ..BASE
        },
    },
    Preset {
        id: "voice",
        name: "Voice",
        line: "For the microphone",
        tuning: Tuning { kbps: 64, stereo: false, buffer_ms: 8, on_time: 990, quick: true, ..BASE },
    },
    Preset {
        id: "solid",
        name: "Rock solid",
        line: "For weak or busy Wi-Fi",
        tuning: Tuning {
            kbps: 128,
            frame: 960,
            buffer_ms: 180,
            max_ms: 800,
            on_time: 999,
            copies: 1,
            fast_path: false,
            ..BASE
        },
    },
    Preset {
        id: "saver",
        name: "Battery saver",
        line: "Easy on the battery",
        tuning: Tuning {
            kbps: 96,
            frame: 960,
            buffer_ms: 140,
            max_ms: 600,
            on_time: 998,
            wake_ms: 0,
            fast_path: false,
            effort: 3,
            ..BASE
        },
    },
];

/// The id of the tuning people make themselves.
pub const CUSTOM: &str = "custom";

pub fn preset(id: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.id == id)
}

/// What is heard at the giving end.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// What the device itself plays.
    System,
    Mic,
    /// Both together.
    Both,
}

impl Source {
    pub fn has_mic(self) -> bool {
        self != Source::System
    }

    pub fn has_system(self) -> bool {
        self != Source::Mic
    }
}

/// One direction of a connection.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lane {
    pub source: Source,
    pub preset: String,
    /// What the person calls it, if they made it. The other side then has it too.
    #[serde(default)]
    pub name: String,
    pub tuning: Tuning,
    #[serde(default)]
    pub paused: bool,
}

/// What this device gives and what it takes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Flow {
    pub give: Option<Lane>,
    pub take: Option<Lane>,
}

impl Flow {
    /// The same as the other end sees it.
    pub fn turned(self) -> Self {
        Flow { give: self.take, take: self.give }
    }
}

/// The same without the details, as the person picks it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Way {
    pub give: Option<Source>,
    pub take: Option<Source>,
}

impl Way {
    pub fn turned(self) -> Self {
        Way { give: self.take, take: self.give }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Phone,
    Tablet,
    #[default]
    Pc,
}

/// How much of the app is on show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    #[default]
    Basic,
    More,
    Power,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_are_sane() {
        for p in PRESETS {
            assert_eq!(p.tuning, p.tuning.sane(), "{}", p.id);
        }
    }

    #[test]
    fn every_preset_fits_bluetooth() {
        for p in PRESETS {
            let t = p.tuning.over_bluetooth();
            assert!(t.codec == Codec::Opus && t.network_kbps() < 400, "{}: {}", p.id, t.network_kbps());
            assert_eq!(t, t.over_bluetooth(), "{}", p.id);
        }
    }
}

/// How full a battery is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Battery {
    pub percent: u8,
    pub charging: bool,
}

/// What a device is heard through, such as earbuds.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Worn {
    pub name: String,
    /// Not all of them say so.
    pub percent: Option<u8>,
}

/// The batteries of a device: its own, and those of what is connected to it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Power {
    pub battery: Option<Battery>,
    pub worn: Vec<Worn>,
}

impl Power {
    /// It may come from anyone, and has to fit the screen.
    pub fn sane(mut self) -> Self {
        if let Some(b) = &mut self.battery {
            b.percent = b.percent.min(100);
        }
        self.worn.retain(|w| !w.name.trim().is_empty());
        self.worn.truncate(3);
        for w in &mut self.worn {
            w.name = w.name.trim().chars().take(40).collect();
            w.percent = w.percent.filter(|p| *p <= 100);
        }
        self
    }

    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}
