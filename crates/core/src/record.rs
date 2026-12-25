//! Sound on its way into a file. The threads that carry the sound leave a copy in a [`Tap`],
//! which costs them a few writes to memory. Another thread takes it out and writes it down.

use crate::model::RATE;
use crate::resample::ToOurs;
use std::fs::File;
use std::io::{Result, Seek, SeekFrom, Write};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::*};

/// Stereo samples that fit in: more than two seconds, for a disk that thinks.
const ROOM: usize = 1 << 17;

/// One thread puts sound in, another one takes it out, and neither waits.
#[derive(Default)]
pub struct Tap {
    on: AtomicBool,
    rate: AtomicU32,
    /// Made when it is first needed, as most never are.
    room: OnceLock<Box<[AtomicU64]>>,
    put: AtomicUsize,
    took: AtomicUsize,
}

impl Tap {
    /// Stereo samples at this rate. `quiet` leaves their time and takes their sound.
    pub fn feed(&self, sound: &[f32], rate: u32, quiet: bool) {
        if !self.on.load(Acquire) {
            return;
        }
        let Some(room) = self.room.get() else { return };
        self.rate.store(rate, Relaxed);
        let put = self.put.load(Relaxed);
        let free = ROOM.saturating_sub(put.wrapping_sub(self.took.load(Acquire)));
        let frames = sound.as_chunks::<2>().0;
        let n = frames.len().min(free);
        for (i, f) in frames[..n].iter().enumerate() {
            let [l, r] = if quiet { [0.; 2] } else { *f };
            let both = (l.to_bits() as u64) << 32 | r.to_bits() as u64;
            room[put.wrapping_add(i) % ROOM].store(both, Relaxed);
        }
        self.put.store(put.wrapping_add(n), Release);
    }

    pub fn open(&self) {
        self.room.get_or_init(|| (0..ROOM).map(|_| AtomicU64::new(0)).collect());
        self.took.store(self.put.load(Acquire), Release);
        self.on.store(true, Release);
    }

    pub fn close(&self) {
        self.on.store(false, Release);
    }

    /// Take out what is there. Says at which rate it is.
    fn drain(&self, out: &mut Vec<f32>) -> u32 {
        out.clear();
        if let Some(room) = self.room.get() {
            let (put, took) = (self.put.load(Acquire), self.took.load(Relaxed));
            // More than fits is what two threads leave that change places at this moment.
            for i in 0..Some(put.wrapping_sub(took)).filter(|n| *n <= ROOM).unwrap_or(0) {
                let both = room[took.wrapping_add(i) % ROOM].load(Relaxed);
                out.extend([f32::from_bits((both >> 32) as u32), f32::from_bits(both as u32)]);
            }
            self.took.store(put, Release);
        }
        self.rate.load(Relaxed)
    }
}

const HEAD: u64 = 44;
/// A WAV file counts its bytes in 32 bits. After six hours another one goes on.
const MOST: u64 = u32::MAX as u64 - 1_000_000;

fn head(sound: u64) -> [u8; HEAD as usize] {
    let mut h = [0; HEAD as usize];
    let mut at = 0;
    let mut put = |b: &[u8]| {
        h[at..at + b.len()].copy_from_slice(b);
        at += b.len();
    };
    put(b"RIFF");
    put(&(sound as u32 + HEAD as u32 - 8).to_le_bytes());
    put(b"WAVEfmt ");
    put(&16u32.to_le_bytes());
    // Plain samples, in two channels.
    put(&1u16.to_le_bytes());
    put(&2u16.to_le_bytes());
    put(&RATE.to_le_bytes());
    put(&(RATE * 4).to_le_bytes());
    put(&4u16.to_le_bytes());
    put(&16u16.to_le_bytes());
    put(b"data");
    put(&(sound as u32).to_le_bytes());
    h
}

/// A WAV file, whole at every moment: also when the app or the computer ends without a word.
pub struct Wav {
    file: File,
    sound: u64,
    /// How much of it the head knows about.
    said: u64,
    rate: u32,
    to: ToOurs,
    bytes: Vec<u8>,
}

impl Wav {
    pub fn new(mut file: File) -> Result<Self> {
        file.write_all(&head(0))?;
        Ok(Self { file, sound: 0, said: 0, rate: RATE, to: ToOurs::new(RATE), bytes: vec![] })
    }

    fn write(&mut self, sound: &[f32], rate: u32) -> Result<()> {
        if rate != self.rate {
            (self.rate, self.to) = (rate, ToOurs::new(rate));
        }
        self.bytes.clear();
        self.to.run(sound, |f| {
            for v in f {
                self.bytes.extend(((v.clamp(-1., 1.) * 32_767.).round() as i16).to_le_bytes());
            }
        });
        self.file.write_all(&self.bytes)?;
        self.sound += self.bytes.len() as u64;
        if self.sound - self.said >= RATE as u64 * 4 {
            self.settle()?;
        }
        Ok(())
    }

    /// Bring the head up to date.
    pub fn settle(&mut self) -> Result<()> {
        self.file.seek(SeekFrom::Start(0))?;
        self.file.write_all(&head(self.sound))?;
        self.file.seek(SeekFrom::End(0))?;
        self.said = self.sound;
        Ok(())
    }

    pub fn seconds(&self) -> u32 {
        (self.sound / (RATE as u64 * 4)) as u32
    }

    fn full(&self) -> bool {
        self.sound > MOST
    }
}

/// One direction of a recording. A file is made when the first sound comes.
#[derive(Default)]
pub struct Track {
    now: Option<Wav>,
    /// Where they are, for the person.
    pub files: Vec<String>,
    /// Of the files that are full.
    before: u32,
    sound: Vec<f32>,
}

impl Track {
    pub fn take(
        &mut self,
        tap: &Tap,
        open: impl FnOnce() -> anyhow::Result<(File, String)>,
    ) -> anyhow::Result<()> {
        let rate = tap.drain(&mut self.sound);
        if self.sound.is_empty() {
            return Ok(());
        }
        if self.now.as_ref().is_some_and(Wav::full) {
            self.finish();
        }
        let w = match &mut self.now {
            Some(w) => w,
            none => {
                let (file, at) = open()?;
                self.files.push(at);
                none.insert(Wav::new(file)?)
            }
        };
        Ok(w.write(&self.sound, rate)?)
    }

    pub fn finish(&mut self) {
        if let Some(mut w) = self.now.take() {
            let _ = w.settle();
            self.before += w.seconds();
        }
    }

    pub fn seconds(&self) -> u32 {
        self.before + self.now.as_ref().map_or(0, Wav::seconds)
    }
}

/// A name as part of a file's name, on any system. It comes from another device, so nothing in it
/// may lead somewhere else.
pub fn plain(name: &str) -> String {
    let good = |c: char| if c.is_alphanumeric() || " -_".contains(c) { c } else { ' ' };
    let s: String = name.chars().map(good).take(40).collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.is_empty() { "a device".into() } else { s }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_whole_at_every_moment() {
        let at = std::env::temp_dir().join(format!("zrstream-wav-{}.wav", std::process::id()));
        let tap = Tap::default();
        tap.feed(&[1.; 200], 48_000, false);
        tap.open();
        let mut t = Track::default();
        let mut made = 0;
        // Nothing yet, so there is no file either.
        t.take(&tap, || unreachable!()).unwrap();
        for i in 0..30u32 {
            // A speaker of another kind in the middle, and a microphone that is muted at the end.
            let rate = if i < 15 { 48_000 } else { 44_100 };
            tap.feed(&vec![0.5; rate as usize / 5], rate, i >= 28);
            let open = || {
                made += 1;
                Ok((File::create(&at)?, "Music/x.wav".into()))
            };
            t.take(&tap, open).unwrap();
        }
        let read = || {
            let b = std::fs::read(&at).unwrap();
            let n = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
            assert_eq!((&b[..4], &b[8..16], n(24)), (&b"RIFF"[..], &b"WAVEfmt "[..], 48_000));
            assert_eq!(n(4), n(40) + 36);
            (n(40) as usize, b)
        };
        // Cut off here, all but the last second would play.
        let (sound, b) = read();
        assert!(sound + 200_000 > b.len() - 44 && sound > 300_000, "{sound} of {}", b.len());
        t.finish();
        let (sound, b) = read();
        assert_eq!((sound, made, t.seconds()), (b.len() - 44, 1, 2));
        let sample = |i: usize| i16::from_le_bytes(b[44 + i * 2..][..2].try_into().unwrap());
        assert!((sample(1000) - 16_384).abs() < 3);
        assert_eq!(sample(sound / 2 - 1), 0);
        let _ = std::fs::remove_file(at);
    }

    #[test]
    fn a_name_leads_nowhere_else() {
        assert_eq!(plain("..\\..\\Start: \"me\"/x"), "Start me x");
        assert_eq!(plain("Zoë's  Pixel-9"), "Zoë s Pixel-9");
        assert_eq!(plain("///"), "a device");
    }

    #[test]
    fn a_disk_that_stops_costs_sound_but_nothing_else() {
        let tap = Tap::default();
        tap.open();
        for _ in 0..300 {
            tap.feed(&[0.1; 960], 48_000, false);
        }
        let mut out = vec![];
        tap.drain(&mut out);
        assert_eq!(out.len(), ROOM * 2);
        tap.feed(&[0.2; 960], 48_000, false);
        tap.drain(&mut out);
        assert_eq!((out.len(), out[0]), (960, 0.2));
    }
}
