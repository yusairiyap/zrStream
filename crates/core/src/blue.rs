//! Sound over Bluetooth: the same connection as over a network, on Bluetooth's own serial line
//! (RFCOMM) between two devices that are paired. That line works in both directions and between any
//! two of them. The usual Bluetooth sound does not, as Android lets no app be a speaker.
//!
//! Opening the line is up to the system, see `Host`. Here is what all of them share.

use crate::model::Kind;
use serde::{Deserialize, Serialize};
use socket2::Socket;
use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

/// What both sides look for: `7a725374-7265-616d-0001-626c75657a72`. The Android app has it too.
pub const SERVICE: u128 = 0x7a72_5374_7265_616d_0001_626c_7565_7a72;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Radio {
    /// This device has none, as far as we know.
    #[default]
    None,
    Off,
    /// The person has to allow it first.
    Ask,
    On,
}

/// A device that the system is paired with.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Paired {
    /// As `AA:BB:CC:DD:EE:FF`.
    pub addr: String,
    pub name: String,
    pub kind: Kind,
    pub laptop: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Blue {
    pub radio: Radio,
    pub paired: Vec<Paired>,
}

impl Paired {
    /// Nothing for what cannot run this app, such as headphones, by its Bluetooth class.
    pub fn new(addr: String, name: String, class: u32) -> Option<Self> {
        let (major, minor) = (class >> 8 & 0x1F, class >> 2 & 0x3F);
        let (kind, laptop) = match major {
            1 if minor == 7 => (Kind::Tablet, false),
            1 => (Kind::Pc, minor == 3),
            // Some do not say. Better one too many than the right one missing.
            0 | 2 | 0x1F => (Kind::Phone, false),
            _ => return None,
        };
        let name = if name.trim().is_empty() { addr.clone() } else { name };
        Some(Self { addr, name, kind, laptop })
    }
}

/// What a connection runs on.
pub enum Stream {
    Net(TcpStream),
    Blue(Socket),
}

impl Stream {
    pub fn read_timeout(&self, t: Duration) -> io::Result<()> {
        match self {
            Stream::Net(s) => s.set_read_timeout(Some(t)),
            Stream::Blue(s) => {
                // Not every system has this for Bluetooth, and there a broken line ends by itself.
                let _ = s.set_read_timeout(Some(t));
                Ok(())
            }
        }
    }

    pub fn shutdown(&self) {
        let _ = match self {
            Stream::Net(s) => s.shutdown(Shutdown::Both),
            Stream::Blue(s) => s.shutdown(Shutdown::Both),
        };
    }
}

impl Read for &Stream {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        match self {
            Stream::Net(s) => (&*s).read(b),
            Stream::Blue(s) => (&*s).read(b),
        }
    }
}

impl Write for &Stream {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        match self {
            Stream::Net(s) => (&*s).write(b),
            // Without this, writing to one that was closed ends the whole app.
            #[cfg(unix)]
            Stream::Blue(s) => s.send_with_flags(b, libc::MSG_NOSIGNAL),
            #[cfg(not(unix))]
            Stream::Blue(s) => (&*s).write(b),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Sound that was sent this long ago and is not there yet means that the line is too slow for it.
const LATE_US: i64 = 250_000;

/// Keeps sound from piling up. Bluetooth takes whatever it is given and hands it over later, and
/// the system's own queues for it can hold seconds. So the other side says how much has arrived,
/// and what would only come too late is not sent at all.
#[derive(Default)]
pub struct Pace {
    sent: u64,
    /// How much was sent by when.
    way: VecDeque<(u64, i64)>,
}

impl Pace {
    /// Whether a packet of this size may go now. If so, it counts as sent.
    pub fn may(&mut self, size: usize, now: i64) -> bool {
        if self.way.front().is_some_and(|w| now - w.1 > LATE_US) {
            return false;
        }
        self.sent += size as u64;
        self.way.push_back((self.sent, now));
        true
    }

    /// So much of it is there.
    pub fn arrived(&mut self, all: u64) {
        while self.way.front().is_some_and(|w| w.0 <= all) {
            self.way.pop_front();
        }
    }
}

/// Says how much arrived, but not for every packet.
#[derive(Default)]
pub struct Tally {
    got: u64,
    said: u64,
    at: i64,
}

impl Tally {
    /// Another packet came in. Gives what to tell the other side, if it is time to.
    pub fn count(&mut self, size: usize, now: i64) -> Option<u64> {
        self.got += size as u64;
        self.rest(now)
    }

    /// The last ones before a pause have to be told as well, or the other side waits for that.
    pub fn rest(&mut self, now: i64) -> Option<u64> {
        if self.got == self.said || now - self.at < 30_000 {
            return None;
        }
        (self.said, self.at) = (self.got, now);
        Some(self.got)
    }
}

/// Far more than there can be unless the line stands still.
const FULL: usize = 1 << 18;

/// What waits to be written. Writing to Bluetooth may take long, and nobody who has something to
/// say should wait for that, least of all the thread with the sound.
#[derive(Default)]
pub struct Outbox {
    state: Mutex<(Vec<u8>, bool)>,
    news: Condvar,
}

impl Outbox {
    /// Writes until it is closed or the line breaks.
    pub fn run(self: &Arc<Self>, to: &Stream) {
        let mut b = vec![];
        loop {
            {
                let mut s = self.state.lock().unwrap();
                while s.0.is_empty() && !s.1 {
                    s = self.news.wait(s).unwrap();
                }
                // What was said before the end is still written, such as a goodbye.
                if s.0.is_empty() {
                    break;
                }
                std::mem::swap(&mut s.0, &mut b);
            }
            if (&mut &*to).write_all(&b).is_err() {
                self.close();
                return to.shutdown();
            }
            b.clear();
        }
        // It is in the system's hands now, which may forget it when the line is closed at once.
        std::thread::sleep(Duration::from_millis(200));
        to.shutdown();
    }

    pub fn close(&self) {
        self.state.lock().unwrap().1 = true;
        self.news.notify_all();
    }
}

impl Write for &Outbox {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        let mut s = self.state.lock().unwrap();
        if s.1 || s.0.len() > FULL {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        s.0.extend_from_slice(b);
        self.news.notify_all();
        Ok(b.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_that_is_too_slow_gets_less_instead_of_later() {
        // 32 bytes a millisecond wanted, 20 come through, each 20 ms after it left the queue.
        let (mut pace, mut tally) = (Pace::default(), Tally::default());
        let (mut queue, mut busy) = (VecDeque::new(), 0i64);
        let (mut told, mut latest, mut dropped) = (VecDeque::new(), 0, 0);
        for ms in 0..20_000i64 {
            let now = 1_000_000 + ms * 1000;
            while told.front().is_some_and(|t: &(i64, u64)| t.0 <= now) {
                pace.arrived(told.pop_front().unwrap().1);
            }
            if ms % 10 == 0 {
                if pace.may(320, now) {
                    busy = busy.max(now) + 16_000;
                    queue.push_back((busy + 20_000, now));
                } else {
                    dropped += 1;
                }
            }
            while queue.front().is_some_and(|q: &(i64, i64)| q.0 <= now) {
                latest = latest.max(now - queue.pop_front().unwrap().1);
                told.extend(tally.count(320, now).map(|all| (now + 20_000, all)));
            }
            if ms % 100 == 0 {
                told.extend(tally.rest(now).map(|all| (now + 20_000, all)));
            }
        }
        assert!(latest < 420_000, "{latest}");
        // A little more than a third is too much for it.
        assert!((600..900).contains(&dropped), "{dropped}");
    }

    #[test]
    fn a_line_that_is_quick_enough_gets_everything() {
        let (mut pace, mut tally) = (Pace::default(), Tally::default());
        for i in 0..5000i64 {
            let now = 1_000_000 + i * 10_000;
            // With pauses, after which it goes on at once.
            if i % 100 < 70 {
                assert!(pace.may(400, now), "{i}");
                tally.count(400, now).into_iter().for_each(|all| pace.arrived(all));
            } else if i % 10 == 0 {
                tally.rest(now).into_iter().for_each(|all| pace.arrived(all));
            }
        }
    }

    #[test]
    fn only_what_may_run_the_app_is_shown() {
        let p = |class| Paired::new("AA".into(), " ".into(), class);
        assert_eq!(p(0x240404), None, "headphones");
        assert_eq!(p(0x000704), None, "a watch");
        let kind = |class| p(class).map(|p| (p.kind, p.laptop, p.name));
        assert_eq!(kind(0x2A010C), Some((Kind::Pc, true, "AA".into())));
        assert_eq!(kind(0x2A0104), Some((Kind::Pc, false, "AA".into())));
        assert_eq!(kind(0x5A020C), Some((Kind::Phone, false, "AA".into())));
        assert_eq!(kind(0x5A011C), Some((Kind::Tablet, false, "AA".into())));
    }

    #[test]
    fn what_was_said_before_the_end_is_written() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let to = Stream::Blue(TcpStream::connect(l.local_addr().unwrap()).unwrap().into());
        let mut from = l.accept().unwrap().0;
        let o = Arc::new(Outbox::default());
        (&*o).write_all(b"bye").unwrap();
        o.close();
        assert!((&*o).write_all(b"more").is_err());
        o.run(&to);
        let mut got = vec![];
        from.read_to_end(&mut got).unwrap();
        assert_eq!(got, b"bye");
    }
}
