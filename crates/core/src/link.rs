//! A connection to one other device, and the sound that comes in over it.

use crate::clock::{ClockSync, now_us};
use crate::crypt::{Line, TAG};
use crate::dsp::SoundConfig;
use crate::model::{Flow, Kind, Source};
use crate::playout::{Packet, Shared};
use crate::record::Tap;
use crate::send::Tx;
use crate::wire::{self, AGAIN, AUDIO, Ctl, HEAD, MOST, PING, PONG, PROBE, Report, WAKE, write_media};
use anyhow::Result;
use rtrb::Producer;
use std::collections::HashSet;
use std::net::{Shutdown, SocketAddr, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug)]
pub struct Peer {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub laptop: bool,
    pub os: String,
}

/// Where received packets go, with an eye on what is missing.
#[derive(Default)]
pub struct Rx {
    pub queue: Option<Producer<Packet>>,
    epoch: u8,
    newest: Option<u32>,
    missing: Vec<Missing>,
    pub expected: u64,
    pub gaps: u64,
    /// Whether to ask again.
    pub resend: bool,
}

struct Missing {
    seq: u32,
    asked: i64,
    times: u8,
}

impl Rx {
    /// Note what came in, and list what to ask for again.
    fn track(&mut self, epoch: u8, first: u32, last: u32, now: i64, rtt: i64, ask: &mut Vec<u32>) {
        if epoch != self.epoch || self.newest.is_none_or(|n| last.wrapping_sub(n) as i32 > 200) {
            (self.epoch, self.newest) = (epoch, Some(last));
            self.missing.clear();
            self.expected += 1;
            return;
        }
        let newest = self.newest.unwrap_or(last);
        self.missing.retain(|m| m.seq < first || m.seq > last);
        let ahead = last.wrapping_sub(newest) as i32;
        if ahead > 0 {
            self.expected += ahead as u64;
            // The copies in this packet do not hide that the network lost some.
            self.gaps += ahead as u64 - 1;
            for seq in newest.wrapping_add(1)..first {
                self.missing.push(Missing { seq, asked: 0, times: 0 });
            }
            self.newest = Some(last);
        }
        self.missing.retain(|m| last.saturating_sub(m.seq) < 120);
        if self.resend {
            for m in &mut self.missing {
                if m.times < 3 && now - m.asked > rtt * 3 / 2 + 3000 && ask.len() < 32 {
                    (m.asked, m.times) = (now, m.times + 1);
                    ask.push(m.seq);
                }
            }
        }
    }
}

/// Test packets of a running connection test.
pub struct Probe {
    pub got: Vec<(u32, i64)>,
    pub until: i64,
    pub sent: Option<u32>,
    /// What the other side got of ours.
    pub theirs: Option<(u32, Vec<(u32, u32)>)>,
    pub complete: bool,
}

/// How the link carries sound at the moment.
#[derive(Default)]
pub struct Counters {
    pub sent: AtomicU64,
    pub got: AtomicU64,
}

/// Holes count since the preset was chosen, or nobody could tell whether another one is better.
#[derive(Default)]
pub struct CountFrom {
    /// What was chosen for each direction.
    pub flow: Flow,
    /// How many there were then: in the sound that came in, made by the speaker, and by the ear.
    pub was: [u64; 3],
}

impl CountFrom {
    /// A speaker that was opened again starts at nothing.
    pub fn since(&self, which: usize, now: u64) -> u64 {
        now.checked_sub(self.was[which]).unwrap_or(now)
    }
}

pub struct Link {
    pub session: u32,
    /// We called them.
    pub first: bool,
    pub peer: Peer,
    pub line: Line,
    writer: Mutex<TcpStream>,
    udp: Arc<UdpSocket>,
    pub to: Mutex<SocketAddr>,
    pub inline: AtomicBool,
    pub since: i64,
    pub pong_at: AtomicI64,
    pub closed: AtomicBool,
    /// It said goodbye, so do not call again.
    pub bye: AtomicBool,
    pub flow: Mutex<(u32, Flow)>,
    pub allowed: Mutex<HashSet<Source>>,
    pub give: Mutex<Option<(Source, Arc<Tx>)>>,
    pub shared: Arc<Shared>,
    /// For recording what goes out.
    pub given: Tap,
    /// They record what goes out.
    pub recorded: AtomicBool,
    pub rx: Mutex<Rx>,
    pub clock: Mutex<ClockSync>,
    pub rtt_us: AtomicI64,
    pub theirs: Mutex<Report>,
    pub mine: Mutex<Report>,
    pub their_volume: Mutex<Option<f32>>,
    /// Their equaliser and so on. None from older versions.
    pub their_sound: Mutex<Option<SoundConfig>>,
    /// A speaker or microphone does not open. Tried again from time to time: this counts the seconds.
    pub stuck: AtomicU32,
    /// The other side was told of a reason for silence, and has to hear when it is over.
    pub told: AtomicBool,
    pub trouble: Mutex<Option<String>>,
    pub probe: Mutex<Option<Probe>>,
    pub count: Counters,
    /// In kbit/s, of the last second.
    pub rate: (AtomicU32, AtomicU32),
    /// Delay of the last minute, in ms, for a line on screen.
    pub past: Mutex<Vec<f32>>,
    /// What holes are counted for.
    pub count_from: Mutex<CountFrom>,
    #[cfg(windows)]
    pub lane: Mutex<Option<crate::rt::qos::Fast>>,
}

impl Link {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        session: u32,
        first: bool,
        peer: Peer,
        line: Line,
        writer: TcpStream,
        udp: Arc<UdpSocket>,
        to: SocketAddr,
        inline: bool,
    ) -> Arc<Self> {
        let now = now_us();
        Arc::new(Self {
            session,
            first,
            peer,
            line,
            writer: Mutex::new(writer),
            udp,
            to: Mutex::new(to),
            inline: AtomicBool::new(inline),
            since: now,
            pong_at: AtomicI64::new(0),
            closed: AtomicBool::new(false),
            bye: AtomicBool::new(false),
            flow: Mutex::default(),
            allowed: Mutex::default(),
            give: Mutex::default(),
            shared: Arc::default(),
            given: Tap::default(),
            recorded: AtomicBool::new(false),
            rx: Mutex::default(),
            clock: Mutex::default(),
            rtt_us: AtomicI64::new(5000),
            theirs: Mutex::default(),
            mine: Mutex::default(),
            their_volume: Mutex::default(),
            their_sound: Mutex::default(),
            stuck: AtomicU32::new(0),
            told: AtomicBool::new(false),
            trouble: Mutex::default(),
            probe: Mutex::default(),
            count: Counters::default(),
            rate: Default::default(),
            past: Mutex::default(),
            count_from: Mutex::default(),
            #[cfg(windows)]
            lane: Mutex::default(),
        })
    }

    /// A control message.
    pub fn say(&self, m: &Ctl) -> Result<()> {
        let mut w = self.writer.lock().unwrap();
        let r = self.line.say(&mut *w, &serde_json::to_vec(m)?);
        if r.is_err() {
            self.close();
        }
        r
    }

    /// A sound packet, sealed. Losing one is no disaster, so errors stay here.
    pub fn send(&self, plain: &[u8]) {
        let mut b = [0u8; MOST];
        if plain.len() + HEAD + TAG > MOST || self.closed.load(Relaxed) {
            return;
        }
        let Ok((n, len)) = self.line.seal(plain, &mut b[HEAD..]) else { return };
        b[..4].copy_from_slice(&self.session.to_le_bytes());
        b[4..HEAD].copy_from_slice(&n.to_le_bytes());
        let all = &b[..HEAD + len];
        self.count.sent.fetch_add(all.len() as u64 + 28, Relaxed);
        if self.inline.load(Relaxed) {
            if write_media(&mut *self.writer.lock().unwrap(), all).is_err() {
                self.close();
            }
        } else {
            let to = *self.to.lock().unwrap();
            let _ = self.udp.send_to(all, to);
        }
    }

    pub fn close(&self) {
        if !self.closed.swap(true, Relaxed) {
            // Not through `writer`: someone may be stuck writing.
            if let Ok(w) = self.writer.try_lock() {
                let _ = w.shutdown(Shutdown::Both);
            }
        }
    }

    pub fn ping(&self) {
        let mut b = [PING; 9];
        b[1..].copy_from_slice(&now_us().to_le_bytes());
        self.send(&b);
    }

    pub fn wake(&self) {
        self.send(&[WAKE]);
    }

    /// A sealed packet came in, over UDP from `from` or over TCP.
    pub fn receive(&self, sealed: &[u8], from: Option<SocketAddr>, came: i64) {
        let mut b = [0u8; MOST];
        let Some(n) = sealed.get(4..HEAD).and_then(|n| n.try_into().ok()).map(u64::from_le_bytes) else {
            return;
        };
        if sealed.len() > MOST {
            return;
        }
        let Some(len) = self.line.unseal(n, &sealed[HEAD..], &mut b) else { return };
        self.count.got.fetch_add(sealed.len() as u64 + 28, Relaxed);
        // It is really them, so this is where they can be reached.
        if let Some(from) = from {
            let mut to = self.to.lock().unwrap();
            if *to != from {
                *to = from;
            }
        }
        let b = &b[..len];
        let time = |i: usize| b.get(i..i + 8).and_then(|t| t.try_into().ok()).map(i64::from_le_bytes);
        match b.first() {
            Some(&AUDIO) => self.audio(b, came),
            Some(&PING) => {
                if let Some(t1) = time(1) {
                    let mut p = [PONG; 25];
                    p[1..9].copy_from_slice(&t1.to_le_bytes());
                    p[9..17].copy_from_slice(&came.to_le_bytes());
                    p[17..].copy_from_slice(&now_us().to_le_bytes());
                    self.send(&p);
                }
            }
            Some(&PONG) => {
                if let (Some(t1), Some(t2), Some(t3)) = (time(1), time(9), time(17)) {
                    let mut c = self.clock.lock().unwrap();
                    c.pong(t1, t2, t3, came);
                    if let Some((_, offset)) = c.best() {
                        self.shared.offset.store(offset, Relaxed);
                        self.shared.synced.store(true, Relaxed);
                    }
                    self.rtt_us.store(c.rtt().unwrap_or(5000), Relaxed);
                    self.pong_at.store(came, Relaxed);
                }
            }
            Some(&PROBE) => {
                let seq = b.get(1..5).and_then(|s| s.try_into().ok()).map(u32::from_le_bytes);
                if let (Some(seq), Some(made), Some(p)) = (seq, time(5), &mut *self.probe.lock().unwrap())
                    && p.got.len() < 20_000
                {
                    p.got.push((seq, came.saturating_sub(made)));
                }
            }
            Some(&AGAIN) => {
                if let Some((_, tx)) = &*self.give.lock().unwrap() {
                    tx.again(b[1..].as_chunks::<4>().0.iter().take(32).map(|s| u32::from_le_bytes(*s)));
                }
            }
            _ => {}
        }
    }

    fn audio(&self, b: &[u8], came: i64) {
        let mut ask = vec![];
        {
            let mut rx = self.rx.lock().unwrap();
            let Some(mut queue) = rx.queue.take() else { return };
            let mut seen: Option<(u8, u32, u32)> = None;
            wire::unpack_audio(b, came, |p| {
                seen = Some(seen.map_or((p.epoch, p.seq, p.seq), |s| (s.0, p.seq, s.2)));
                // Full means the speaker stands still. Then there is no use for it either.
                let _ = queue.push(p);
            });
            rx.queue = Some(queue);
            if let Some((epoch, first, last)) = seen {
                rx.track(epoch, first, last, came, self.rtt_us.load(Relaxed), &mut ask);
            }
        }
        if !ask.is_empty() {
            let mut m = vec![AGAIN];
            ask.iter().for_each(|s| m.extend(s.to_le_bytes()));
            self.send(&m);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_asks_for_what_is_missing_and_counts_it() {
        let mut rx = Rx { resend: true, ..Default::default() };
        let mut ask = vec![];
        rx.track(0, 100, 100, 1_000_000, 4000, &mut ask);
        rx.track(0, 103, 103, 1_010_000, 4000, &mut ask);
        assert_eq!(ask, [101, 102]);
        ask.clear();
        // Not again before the answer can be here.
        rx.track(0, 101, 101, 1_012_000, 4000, &mut ask);
        assert!(ask.is_empty());
        rx.track(0, 104, 104, 1_025_000, 4000, &mut ask);
        assert_eq!(ask, [102]);
        ask.clear();
        // Lost on the way, but a copy came with the next packet.
        rx.track(0, 105, 106, 1_050_000, 4000, &mut ask);
        assert_eq!(ask, [102]);
        assert_eq!((rx.gaps, rx.expected), (3, 7));
    }
}
