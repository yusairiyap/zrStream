//! What goes over the network.
//!
//! One TCP connection carries control messages: a length, then sealed JSON. Sound goes over UDP,
//! each packet sealed on its own: `session (4) | number (8) | sealed`. When UDP does not get
//! through, or over a cable with ADB, the same packets travel in the TCP connection. Bluetooth has
//! one line for both as well.

use crate::dsp::SoundConfig;
use crate::model::{Codec, Flow, Kind, Power, Source};
use crate::playout::Packet;
use serde::{Deserialize, Serialize};
use std::io::{self, Read, Write};

/// Where devices find each other.
pub const FIND_PORT: u16 = 47_800;
/// Where they connect, over TCP and UDP both.
pub const PORT: u16 = 47_801;
/// Session and number, before what is sealed.
pub const HEAD: usize = 12;
/// Fits every network, also with a VPN around it.
pub const MOST: usize = 1400;
/// In the length of a TCP frame: this is a sound packet.
const MEDIA: u32 = 1 << 31;

pub fn write_frame(w: &mut impl Write, b: &[u8]) -> io::Result<()> {
    let mut all = Vec::with_capacity(b.len() + 4);
    all.extend((b.len() as u32).to_le_bytes());
    all.extend(b);
    w.write_all(&all)
}

pub fn write_media(w: &mut impl Write, b: &[u8]) -> io::Result<()> {
    let mut all = [0; MOST + 4];
    all[..4].copy_from_slice(&(b.len() as u32 | MEDIA).to_le_bytes());
    all[4..4 + b.len()].copy_from_slice(b);
    w.write_all(&all[..4 + b.len()])
}

pub fn read_frame(r: &mut impl Read, most: usize) -> io::Result<Vec<u8>> {
    match read_any(r, most)? {
        (false, b) => Ok(b),
        _ => Err(io::ErrorKind::InvalidData.into()),
    }
}

/// Whether it is sound, and the frame.
pub fn read_any(r: &mut impl Read, most: usize) -> io::Result<(bool, Vec<u8>)> {
    let mut len = [0; 4];
    r.read_exact(&mut len)?;
    let len = u32::from_le_bytes(len);
    let (media, len) = (len & MEDIA != 0, (len & !MEDIA) as usize);
    if len > most {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut b = vec![0; len];
    r.read_exact(&mut b)?;
    Ok((media, b))
}

/// Control messages.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Ctl {
    /// The first message, from both sides.
    Hello {
        name: String,
        kind: Kind,
        os: String,
        /// The number of this connection, chosen by the caller.
        session: u32,
        /// Where sound can be sent to.
        port: u16,
        /// Sound has to go over this very connection.
        inline: bool,
        /// From a scanned code, so no question has to be asked.
        #[serde(default)]
        token: Option<String>,
        /// You asked for this call. After your welcome I have one to give too.
        #[serde(default)]
        back: bool,
        #[serde(default)]
        laptop: bool,
    },
    /// Come in.
    Welcome,
    /// Someone has to say yes first.
    Knocking,
    Refuse {
        why: String,
    },
    /// What goes where, as the one who says it sees it. The highest number counts.
    Flow {
        rev: u32,
        flow: Flow,
    },
    /// A lane cannot start or stays silent, and why. Empty when that is over.
    Trouble {
        source: Source,
        why: String,
    },
    /// UDP does not get through. Use this connection for sound.
    Inline,
    /// How what you send arrives here.
    Report(Report),
    /// Set how loud your side plays, 0 to 1.
    Volume {
        v: f32,
    },
    /// This is how loud it is here.
    VolumeIs {
        v: f32,
    },
    /// Set the equaliser, balance and all that for what your side plays.
    Sound {
        sound: SoundConfig,
    },
    /// This is how that is set here.
    SoundIs {
        sound: SoundConfig,
    },
    /// Press a key of the media keyboard.
    Key {
        key: MediaKey,
    },
    /// Send test packets for this long, and I will do so too.
    Probe {
        ms: u32,
        every_us: u32,
        size: u16,
    },
    /// What arrived of them.
    Probed {
        sent: u32,
        /// Another part follows: a long test does not fit one message.
        #[serde(default)]
        more: bool,
        /// The number and how long it took, in tenths of a millisecond above the fastest.
        got: Vec<(u32, u32)>,
    },
    /// Play the test sound.
    Chime,
    /// What you send is being recorded here, or no longer.
    Recording {
        on: bool,
    },
    /// How full the batteries are here. Nothing when that is not to be told.
    Power {
        power: Power,
    },
    Bye,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MediaKey {
    Toggle,
    Next,
    Previous,
    Louder,
    Quieter,
    Mute,
}

/// The receiving end tells the sending end once a second.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Report {
    pub playing: bool,
    /// From there to the speaker here.
    pub delay_ms: f32,
    pub held_ms: f32,
    pub jitter_ms: f32,
    /// Of the last second, in percent, before repair.
    pub loss: f32,
    pub glitches: u64,
}

// ---- Sound packets, before they are sealed.

pub const AUDIO: u8 = 1;
pub const PING: u8 = 2;
pub const PONG: u8 = 3;
pub const PROBE: u8 = 4;
pub const AGAIN: u8 = 5;
pub const WAKE: u8 = 6;
/// Over Bluetooth: how much sound arrived so far.
pub const GOT: u8 = 7;

const STEREO: u8 = 1;
const QUIET: u8 = 2;
const OLD: u8 = 4;
/// Before the frames of a sound packet.
const AUDIO_HEAD: usize = 18;

/// `audio | codec | flags | epoch | frame/8 (2) | seq (4) | made (8) |` then each frame with its
/// length, the newest first.
pub struct AudioHead {
    pub codec: Codec,
    pub stereo: bool,
    pub quiet: bool,
    pub epoch: u8,
    pub frame: u16,
    pub seq: u32,
    pub made: i64,
}

/// Room left for sound in one packet.
pub const ROOM: usize = MOST - HEAD - crate::crypt::TAG - AUDIO_HEAD;

pub fn pack_audio<'a>(h: &AudioHead, frames: impl Iterator<Item = &'a [u8]>, out: &mut Vec<u8>) {
    out.clear();
    let flags = if h.stereo { STEREO } else { 0 } | if h.quiet { QUIET } else { 0 };
    out.extend([AUDIO, h.codec as u8, flags, h.epoch]);
    out.extend(h.frame.to_le_bytes());
    out.extend(h.seq.to_le_bytes());
    out.extend(h.made.to_le_bytes());
    for f in frames {
        if out.len() + 2 + f.len() > ROOM + AUDIO_HEAD {
            break;
        }
        out.extend((f.len() as u16).to_le_bytes());
        out.extend(f);
    }
}

/// Mark a packet as sent before.
pub fn mark_old(b: &mut [u8]) {
    b[2] |= OLD;
}

pub fn unpack_audio(b: &[u8], came: i64, mut on: impl FnMut(Packet)) -> Option<()> {
    let h: &[u8; AUDIO_HEAD] = b.get(..AUDIO_HEAD)?.try_into().ok()?;
    let codec = match h[1] {
        0 => Codec::Opus,
        1 => Codec::Pcm16,
        2 => Codec::Pcm24,
        _ => return None,
    };
    let frame = u16::from_le_bytes([h[4], h[5]]);
    if ![120, 240, 480, 960].contains(&frame) {
        return None;
    }
    let seq = u32::from_le_bytes(h[6..10].try_into().ok()?);
    let made = i64::from_le_bytes(h[10..18].try_into().ok()?);
    let mut rest = &b[AUDIO_HEAD..];
    let mut i = 0u32;
    while rest.len() >= 2 {
        let len = u16::from_le_bytes([rest[0], rest[1]]) as usize;
        let mut p = Packet::new(rest.get(2..2 + len)?)?;
        (p.codec, p.epoch, p.frame, p.came) = (codec, h[3], frame, came);
        p.stereo = h[2] & STEREO != 0;
        p.quiet = i == 0 && h[2] & QUIET != 0;
        p.fresh = i == 0 && h[2] & OLD == 0;
        p.seq = seq.checked_sub(i)?;
        p.made = made.checked_sub(i as i64 * frame as i64 * 1_000_000 / 48_000)?;
        on(p);
        rest = &rest[2 + len..];
        i += 1;
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_packet_comes_out_as_it_went_in() {
        let h = AudioHead {
            codec: Codec::Pcm16,
            stereo: true,
            quiet: true,
            epoch: 3,
            frame: 240,
            seq: 9,
            made: 77_000,
        };
        let mut b = vec![];
        pack_audio(&h, [&[1u8, 2][..], &[3, 4, 5]].into_iter(), &mut b);
        let mut got = vec![];
        unpack_audio(&b, 5, |p| {
            got.push((p.seq, p.made, p.quiet, p.fresh, p.data[..p.len as usize].to_vec()))
        })
        .unwrap();
        assert_eq!(got, [(9, 77_000, true, true, vec![1, 2]), (8, 72_000, false, false, vec![3, 4, 5])]);
        mark_old(&mut b);
        unpack_audio(&b, 5, |p| assert!(!p.fresh)).unwrap();
        // Anything may arrive. Nothing of it may break the app.
        for n in 0..b.len() {
            unpack_audio(&b[..n], 5, |_| ());
        }
    }
}
