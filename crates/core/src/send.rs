//! From a microphone or what the device plays, to everyone who listens.
//!
//! The system's sound thread only puts samples in a queue. One thread per source takes them out
//! and makes packets for each listener, who may all have their own quality.

use crate::clock::now_us;
use crate::codec::Encoder;
use crate::dsp::{Meter, MicChain, MicConfig};
use crate::host::{Ear, Host, MakeListen, Running};
use crate::link::Link;
use crate::mend::Mend;
use crate::model::{Codec, RATE, Source, Tuning};
use crate::resample::ToOurs;
use crate::wire::{AudioHead, ROOM, mark_old, pack_audio};
use anyhow::Result;
use rtrb::{Consumer, RingBuffer};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, Weak};
use std::thread::JoinHandle;
use std::time::Duration;

/// Quieter than anyone hears, about -94 dB.
const SILENT: f32 = 2e-5;
/// Packets kept in case one is asked for again.
const KEPT: usize = 128;

/// One listener.
pub struct Tx {
    link: Weak<Link>,
    state: Mutex<TxState>,
}

struct TxState {
    tuning: Tuning,
    encoder: Encoder,
    /// Samples that do not fill a packet yet.
    pending: Vec<f32>,
    seq: u32,
    epoch: u8,
    made: i64,
    recent: VecDeque<Vec<u8>>,
    kept: VecDeque<(u32, Vec<u8>)>,
    silent_us: i64,
    /// What the network allows now, at most what was asked for.
    copies: u8,
    kbps: u32,
    clean: u32,
    /// What gets lost is what the line is too slow for, as over Bluetooth. More of it does not help.
    narrow: bool,
}

impl Tx {
    pub fn new(link: &Arc<Link>, tuning: Tuning, epoch: u8) -> Result<Arc<Self>> {
        let state = TxState {
            encoder: Encoder::new(&tuning)?,
            pending: Vec::with_capacity(4000),
            seq: 100,
            epoch,
            made: 0,
            recent: VecDeque::new(),
            kept: VecDeque::new(),
            silent_us: 0,
            copies: tuning.copies,
            kbps: tuning.kbps,
            clean: 0,
            narrow: link.air.is_some(),
            tuning,
        };
        Ok(Arc::new(Self { link: Arc::downgrade(link), state: Mutex::new(state) }))
    }

    pub fn retune(&self, t: Tuning) -> Result<()> {
        let mut s = self.state.lock().unwrap();
        if s.tuning != t {
            // Starting Opus anew is heard, so only when it has to.
            let opus = |t: &Tuning| (t.codec, t.stereo, t.effort, t.kbps > 64);
            if opus(&s.tuning) != opus(&t) {
                s.encoder = Encoder::new(&t)?;
                s.recent.clear();
            } else if s.tuning.frame != t.frame {
                s.recent.clear();
            }
            s.encoder.bitrate(t.kbps);
            (s.copies, s.kbps, s.clean, s.tuning) = (t.copies, t.kbps, 0, t);
        }
        Ok(())
    }

    /// The quality now, and how many copies go along.
    pub fn now(&self) -> (u32, u8) {
        let s = self.state.lock().unwrap();
        (s.kbps, s.copies)
    }

    /// Once a second, how much of it got lost: give way at once, come back slowly.
    pub fn adapt(&self, loss: f32) {
        let mut s = self.state.lock().unwrap();
        if !s.tuning.adapt || s.tuning.codec != Codec::Opus {
            return;
        }
        if loss > 1. {
            s.clean = 0;
            if s.narrow {
                s.kbps = (s.kbps * 3 / 4).max(48.min(s.tuning.kbps));
            } else if s.copies < 1 || (loss > 6. && s.copies < 2) {
                s.copies += 1;
            } else if loss > 3. {
                s.kbps = (s.kbps * 3 / 4).max(64.min(s.tuning.kbps));
            }
        } else {
            s.clean += 1;
            if s.clean >= 15 {
                s.clean = 0;
                if s.kbps < s.tuning.kbps {
                    s.kbps = (s.kbps * 5 / 4).min(s.tuning.kbps);
                } else if s.copies > s.tuning.copies {
                    s.copies -= 1;
                }
            }
        }
        let k = s.kbps;
        s.encoder.bitrate(k);
    }

    /// Send some of the last packets once more.
    pub fn again(&self, seqs: impl Iterator<Item = u32>) {
        let Some(link) = self.link.upgrade() else { return };
        let mut s = self.state.lock().unwrap();
        for seq in seqs {
            if let Some((_, b)) = s.kept.iter_mut().find(|k| k.0 == seq) {
                mark_old(b);
                link.send(b);
            }
        }
    }

    fn feed(&self, samples: &[[f32; 2]], now: i64) {
        let Some(link) = self.link.upgrade() else { return };
        link.given.feed(samples.as_flattened(), RATE, false);
        let mut guard = self.state.lock().unwrap();
        let s = &mut *guard;
        s.pending.extend_from_slice(samples.as_flattened());
        let n = s.tuning.frame as usize * 2;
        let frame_us = s.tuning.frame_us();
        let whole = s.pending.len() / n * n;
        for f in s.pending[..whole].chunks_exact(n) {
            // Packets are as far apart as their sound is long, however unevenly it comes in. The
            // little pull keeps this clock at the real one.
            let next = s.made + frame_us;
            let off = now - next;
            s.made = if s.made == 0 || off.abs() > 100_000 { now } else { next + off / 500 };

            let loud = f.iter().any(|v| v.abs() > SILENT);
            let was = s.silent_us;
            s.silent_us = if loud { 0 } else { s.silent_us + frame_us };
            const REST: i64 = 500_000;
            if was >= REST && !loud {
                continue;
            }
            let quiet = s.silent_us >= REST;
            let head = AudioHead {
                codec: s.tuning.codec,
                stereo: s.tuning.stereo,
                quiet,
                epoch: s.epoch,
                frame: s.tuning.frame as u16,
                seq: s.seq,
                made: s.made,
            };
            let new = s.encoder.encode(f);
            debug_assert!(new.len() <= ROOM - 2);
            let mut b = if s.kept.len() >= KEPT { s.kept.pop_front().unwrap().1 } else { vec![] };
            let old = s.recent.iter().take(s.copies as usize).map(|r| r.as_slice());
            pack_audio(&head, std::iter::once(new).chain(old), &mut b);
            link.send(&b);
            if s.tuning.codec == Codec::Opus {
                let mut r = if s.recent.len() >= 2 { s.recent.pop_back().unwrap() } else { vec![] };
                r.clear();
                r.extend_from_slice(new);
                s.recent.push_front(r);
                if was >= REST {
                    // What was before the silence is not the packet before this one.
                    s.recent.truncate(1);
                }
            }
            s.kept.push_back((s.seq, b));
            s.seq = s.seq.wrapping_add(1);
        }
        s.pending.drain(..whole);
    }
}

/// One source, heard once however many listen.
pub struct Caster {
    pub source: Source,
    pub meter: Arc<Meter>,
    lanes: Arc<Mutex<Vec<Arc<Tx>>>>,
    streams: Vec<Box<dyn Running>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Caster {
    pub fn new(
        host: &dyn Host,
        source: Source,
        devices: (Option<&str>, Option<&str>),
        fast: bool,
        mic: Arc<Mutex<MicConfig>>,
    ) -> Result<Self> {
        let lanes: Arc<Mutex<Vec<Arc<Tx>>>> = Arc::default();
        let stop = Arc::new(AtomicBool::new(false));
        let meter = Arc::new(Meter::default());
        let (mut queues, mut makers) = (vec![], vec![]);
        for ear in [Ear::System, Ear::Mic] {
            let wanted = if ear == Ear::Mic { source.has_mic() } else { source.has_system() };
            if wanted {
                let (tx, rx) = RingBuffer::<[f32; 2]>::new(RATE as usize / 2);
                queues.push((ear, rx));
                makers.push((ear, Some(tx)));
            }
        }
        let thread = {
            let (lanes, stop, meter) = (lanes.clone(), stop.clone(), meter.clone());
            std::thread::Builder::new()
                .name("send".into())
                .spawn(move || run(queues, &lanes, &stop, &meter, &mic))?
        };
        let mut c = Self { source, meter, lanes, streams: vec![], stop, thread: Some(thread) };
        for (ear, mut tx) in makers {
            let wake = c.thread.as_ref().expect("just started").thread().clone();
            let make: MakeListen = &mut |rate| {
                let (mut to, wake) = (ToOurs::new(rate), wake.clone());
                let Some(mut tx) = tx.take() else { return Box::new(|_| ()) };
                let mut mend = (ear == Ear::System).then(|| Mend::new(rate));
                Box::new(move |x| {
                    // When the queue is full nobody takes from it, so there is no one to miss it.
                    let mut give = |x: &[f32]| {
                        to.run(x, |f| {
                            let _ = tx.push(f);
                        })
                    };
                    match &mut mend {
                        Some(m) => m.run(x, give),
                        None => give(x),
                    }
                    wake.unpark();
                })
            };
            let device = if ear == Ear::Mic { devices.1 } else { devices.0 };
            c.streams.push(host.listen(ear, device, fast, make)?);
        }
        Ok(c)
    }

    pub fn add(&self, t: Arc<Tx>) {
        self.lanes.lock().unwrap().push(t);
    }

    /// Whether anyone is left.
    pub fn remove(&self, t: &Arc<Tx>) -> bool {
        let mut l = self.lanes.lock().unwrap();
        l.retain(|o| !Arc::ptr_eq(o, t));
        !l.is_empty()
    }

    pub fn lanes(&self) -> Vec<Arc<Tx>> {
        self.lanes.lock().unwrap().clone()
    }

    pub fn lost(&self) -> bool {
        self.streams.iter().any(|s| s.lost())
    }

    pub fn holes(&self) -> u64 {
        self.streams.iter().map(|s| s.holes()).sum()
    }
}

impl Drop for Caster {
    fn drop(&mut self) {
        self.streams.clear();
        self.stop.store(true, Relaxed);
        if let Some(t) = self.thread.take() {
            t.thread().unpark();
            let _ = t.join();
        }
    }
}

type Queue = (Ear, Consumer<[f32; 2]>);

fn run(
    mut queues: Vec<Queue>,
    lanes: &Mutex<Vec<Arc<Tx>>>,
    stop: &AtomicBool,
    meter: &Meter,
    mic: &Mutex<MicConfig>,
) {
    crate::rt::urgent();
    let mut chain = MicChain::default();
    // One for each queue, cleaned up and waiting to be mixed.
    let mut ready: Vec<Vec<[f32; 2]>> = queues.iter().map(|_| Vec::with_capacity(9600)).collect();
    let mut raw = Vec::with_capacity(9600);
    let mut mixed: Vec<[f32; 2]> = Vec::with_capacity(9600);
    while !stop.load(Relaxed) {
        std::thread::park_timeout(Duration::from_millis(20));
        for ((ear, q), ready) in queues.iter_mut().zip(&mut ready) {
            raw.clear();
            while let Ok(f) = q.pop() {
                raw.push(f);
            }
            if *ear == Ear::Mic {
                let c = mic.lock().unwrap().clone();
                chain.run(&c, &raw, ready);
            } else {
                ready.extend_from_slice(&raw);
            }
        }
        // Two sources never bring the same amount. Wait a little for the slower one, then not.
        let least = ready.iter().map(Vec::len).min().unwrap_or(0);
        let most = ready.iter().map(Vec::len).max().unwrap_or(0);
        let n = if most > least + RATE as usize * 40 / 1000 { most - RATE as usize / 50 } else { least };
        if n == 0 {
            continue;
        }
        mixed.clear();
        mixed.resize(n, [0.; 2]);
        for r in &mut ready {
            let have = r.len().min(n);
            for (m, f) in mixed.iter_mut().zip(r.drain(..have)) {
                *m = [(m[0] + f[0]).clamp(-1., 1.), (m[1] + f[1]).clamp(-1., 1.)];
            }
        }
        meter.feed(mixed.as_flattened());
        let now = now_us();
        let all = lanes.lock().unwrap().clone();
        all.iter().for_each(|t| t.feed(&mixed, now));
    }
}
