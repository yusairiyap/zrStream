//! The end of the line: packets in, smooth sound out. This decides how the app sounds.
//!
//! `fill` runs where the system asks for sound, so it never waits, locks or allocates. Packets
//! come through a queue, settings and numbers through atomics. Time is handed in, so tests can
//! run minutes of bad network in a moment.
//!
//! - **How much is held back** follows the network, see `aim.rs`.
//! - **Two clocks never agree**, so sound plays up to 0.2 % faster or slower to stay at that aim,
//!   which nobody hears.
//! - **Too much held back**, after a hiccup, goes away in tiny cuts where the wave fits itself.
//! - **Another setting** counts at once: it waits, or skips, one time, and does not creep there.
//! - **A packet that is missing** is made up by Opus, and a longer gap fades to silence.

use crate::aim::Aim;
use crate::clock::now_us;
use crate::codec::Decoder;
use crate::dsp::{Equalizer, Meter, Sound};
use crate::model::{Codec, RATE, Tuning};
use crate::record::Tap;
use crate::resample::Resampler;
use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicU64, Ordering::Relaxed};

/// The largest sound data in one packet.
pub const LARGEST: usize = 1300;
/// More than the longest buffer in the shortest packets.
const SLOTS: usize = 1024;
const MAX_FRAME: usize = 960;

#[derive(Clone, Copy)]
pub struct Packet {
    /// Goes up when the sender starts anew.
    pub epoch: u8,
    pub codec: Codec,
    pub stereo: bool,
    /// Silence follows, so nothing after this one is not a problem.
    pub quiet: bool,
    /// The first time this one is sent, so it tells something about the network.
    pub fresh: bool,
    pub frame: u16,
    pub seq: u32,
    /// When its last sample was heard there, on their clock.
    pub made: i64,
    /// When it came in, on ours.
    pub came: i64,
    pub len: u16,
    pub data: [u8; LARGEST],
}

impl Packet {
    pub fn new(data: &[u8]) -> Option<Self> {
        let mut p = Packet {
            epoch: 0,
            codec: Codec::Opus,
            stereo: true,
            quiet: false,
            fresh: true,
            frame: 240,
            seq: 0,
            made: 0,
            came: 0,
            len: data.len() as u16,
            data: [0; LARGEST],
        };
        p.data.get_mut(..data.len())?.copy_from_slice(data);
        Some(p)
    }
}

/// What the person changes and what the screen shows, shared with the sound thread.
#[derive(Default)]
pub struct Shared {
    pub sound: Sound,
    pub meter: Meter,
    /// For recording what comes in, whatever its loudness here.
    pub tap: Tap,
    // Settings.
    auto: AtomicBool,
    quick: AtomicBool,
    buffer_us: AtomicI64,
    max_us: AtomicI64,
    on_time: AtomicU32,
    /// Their clock minus ours, if `synced`.
    pub offset: AtomicI64,
    pub synced: AtomicBool,
    // Numbers.
    pub playing: AtomicBool,
    /// From the sound being made there to it being handed to the speaker here.
    pub delay_us: AtomicI64,
    pub speaker_us: AtomicI64,
    pub held_us: AtomicI64,
    pub aim_us: AtomicI64,
    pub jitter_us: AtomicI64,
    pub got: AtomicU64,
    pub lost: AtomicU64,
    pub saved: AtomicU64,
    /// Times the sound had a hole.
    pub glitches: AtomicU64,
    /// Times a tiny piece was taken out, as too much was held back.
    pub cuts: AtomicU64,
    /// Parts per million it now plays faster.
    pub speed_ppm: AtomicI64,
}

impl Shared {
    pub fn tune(&self, t: &Tuning) {
        self.auto.store(t.auto_buffer, Relaxed);
        self.quick.store(t.quick, Relaxed);
        self.buffer_us.store(t.buffer_ms as i64 * 1000, Relaxed);
        self.max_us.store(t.max_ms as i64 * 1000, Relaxed);
        self.on_time.store(t.on_time, Relaxed);
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum State {
    /// Nothing to play.
    Idle,
    /// Something came in, and is held back a little before it starts.
    Filling,
    Playing,
}

pub struct Playout {
    shared: Arc<Shared>,
    packets: Consumer<Packet>,
    slots: Box<[Packet]>,
    /// The seq in each slot, plus one. 0 is empty.
    full: Box<[u64; SLOTS]>,
    aim: Aim,
    decoder: Decoder,
    eq: Equalizer,
    speed: Resampler,
    rate: u32,
    rate_step: f64,
    state: State,
    epoch: u8,
    next: u32,
    newest: u32,
    quiet_after: Option<u32>,
    frame: usize,
    codec: Codec,
    /// The time at the end of what was decoded, on their clock.
    decoded: i64,
    /// How far behind their clock we play, smoothed. Includes the difference between the clocks.
    behind: f64,
    /// How much faster it plays, as a share. Changes slowly, as a wobble would be heard.
    pace: f64,
    settled: bool,
    /// How the speaker takes its sound.
    gulps: Gulps,
    /// What late packets taught, on top of what is usual: how much to hold back, and since when.
    lesson: (i64, i64),
    /// Samples that were made up as the next packet was late, not lost.
    late: usize,
    /// What was held back when it did not come.
    had: i64,
    learnt: bool,
    /// Samples made up because nothing was there.
    starved: usize,
    cut_at: i64,
    /// The settings that say how much to hold back, and when to follow a change of them.
    set: (bool, i64, i64),
    follow_at: Option<i64>,
    gain: f32,
    gain_to: f32,
    /// What the speaker got last, so that an end is never a click.
    last: [f32; 2],
    /// What the last sample and the next differ by after a jump, fading away.
    bump: [f32; 2],
    /// The last sample that was decoded.
    tail: [f32; 2],
    jumped: bool,
    scratch: Box<[f32; MAX_FRAME * 2]>,
    /// The same, equalised.
    heard: Box<[f32; MAX_FRAME * 2]>,
}

/// Some speakers take a lot at once, or a little several times in a row, and then nothing for a
/// while. How far they are ahead then says nothing about the network, but has to be covered.
#[derive(Default)]
struct Gulps {
    /// All they ever asked for, in microseconds.
    asked: f64,
    /// That minus the time: now, on average, and at most.
    now: f64,
    usual: f64,
    most: f64,
}

impl Gulps {
    fn take(&mut self, us: f64, now: i64) {
        self.asked += us;
        self.now = self.asked - now as f64;
        // It is new, or was away.
        if (self.now - self.usual).abs() > 200_000. {
            (self.usual, self.most) = (self.now, self.now);
        }
        self.usual += (self.now - self.usual) * 0.05;
        // Forgotten at 5 ms a second.
        self.most = (self.most - us * 0.005).max(self.now);
    }

    /// How much more it takes at worst than on average. A little is no more than a late thread.
    fn extra(&self) -> i64 {
        ((self.most - self.usual) as i64 - 3 * MS).max(0)
    }

    /// How much more than on average it has taken now.
    fn off(&self) -> i64 {
        (self.now - self.usual) as i64
    }
}

pub fn queue() -> (Producer<Packet>, Consumer<Packet>) {
    RingBuffer::new(512)
}

const MS: i64 = 1000;

impl Playout {
    /// `rate` is what the speaker wants.
    pub fn new(shared: Arc<Shared>, packets: Consumer<Packet>, rate: u32) -> anyhow::Result<Self> {
        let none = Packet::new(&[]).expect("fits");
        Ok(Self {
            shared,
            packets,
            slots: vec![none; SLOTS].into(),
            full: Box::new([0; SLOTS]),
            aim: Aim::new(),
            decoder: Decoder::new()?,
            eq: Equalizer::default(),
            speed: Resampler::new(48_000),
            rate,
            rate_step: RATE as f64 / rate as f64,
            state: State::Idle,
            epoch: 0,
            next: 0,
            newest: 0,
            quiet_after: None,
            frame: 240,
            codec: Codec::Opus,
            decoded: 0,
            behind: 0.,
            pace: 0.,
            settled: false,
            gulps: Gulps::default(),
            lesson: (0, 0),
            late: 0,
            had: 0,
            learnt: false,
            starved: 0,
            cut_at: 0,
            set: (false, 0, 0),
            follow_at: None,
            gain: 0.,
            gain_to: 1.,
            last: [0.; 2],
            bump: [0.; 2],
            tail: [0.; 2],
            jumped: true,
            scratch: Box::new([0.; MAX_FRAME * 2]),
            heard: Box::new([0.; MAX_FRAME * 2]),
        })
    }

    /// Stereo samples for the speaker, which plays them `speaker` microseconds from now.
    pub fn play(&mut self, out: &mut [f32], speaker: i64) {
        self.fill(out, now_us(), speaker);
    }

    pub fn fill(&mut self, out: &mut [f32], now: i64, speaker: i64) {
        let s = self.shared.clone();
        self.aim.share(s.on_time.load(Relaxed).clamp(500, 999) as f64 / 1000.);
        while let Ok(p) = self.packets.pop() {
            self.take(p);
        }
        let set = (s.auto.load(Relaxed), s.buffer_us.load(Relaxed), s.max_us.load(Relaxed));
        if set != self.set {
            self.set = set;
            // Once the slider rests.
            self.follow_at = Some(now + 300 * MS);
        }
        let frames = out.as_chunks_mut::<2>().0;
        let block = frames.len() as i64 * 1_000_000 / self.rate as i64;
        self.gulps.take(frames.len() as f64 * 1e6 / self.rate as f64, now);
        self.forget(now);
        if self.state == State::Idle && self.has(self.next) {
            self.state = State::Filling;
        }
        if self.state == State::Filling {
            // It would be behind by this if it started now.
            let start = self.slots[self.next as usize % SLOTS].made - self.frame_us();
            if now - start - block + self.gulps.off() >= self.target() {
                self.state = State::Playing;
                self.decoded = start;
                (self.settled, self.starved, self.late, self.learnt) = (false, 0, 0, false);
                self.drop_old(now);
                // From silence, whatever came before.
                (self.gain, self.gain_to) = (0., 1.);
                (self.tail, self.bump, self.jumped, self.follow_at) = ([0.; 2], [0.; 2], false, None);
                self.speed.clear();
            }
        }
        if self.state != State::Playing {
            for f in frames.iter_mut() {
                self.last = self.last.map(|v| if v.abs() < 1e-6 { 0. } else { v * 0.985 });
                *f = self.last;
            }
        } else {
            self.pace += (self.ratio() - self.pace) * 0.02;
            let step = self.rate_step * (1. + self.pace);
            let mut rest = frames.iter_mut();
            let mut slot = rest.next();
            while let Some(f) = slot.take() {
                match self.speed.next(step) {
                    Some(x) => {
                        *f = self.finish(x);
                        slot = rest.next();
                    }
                    None => {
                        self.decode();
                        slot = Some(f);
                    }
                }
            }
            self.last = frames.last().copied().unwrap_or_default();
            self.steer(now);
        }
        s.tap.feed(out, self.rate, s.sound.muted());
        s.sound.apply(out);
        s.meter.feed(out);

        let playing = self.state == State::Playing;
        s.playing.store(playing, Relaxed);
        s.speaker_us.store(speaker, Relaxed);
        s.jitter_us.store(self.aim.jitter(), Relaxed);
        s.aim_us.store(self.target() - self.aim.floor(), Relaxed);
        if playing {
            s.held_us.store(self.behind as i64 - self.aim.floor(), Relaxed);
            let real = self.behind as i64 + s.offset.load(Relaxed);
            s.delay_us.store(real, Relaxed);
            s.speed_ppm.store((self.pace * 1e6) as i64, Relaxed);
        }
    }

    fn frame_us(&self) -> i64 {
        self.frame as i64 * 1_000_000 / RATE as i64
    }

    fn has(&self, seq: u32) -> bool {
        self.full[seq as usize % SLOTS] == seq as u64 + 1
    }

    /// How far behind their clock to be, on the scale of `behind`.
    fn target(&self) -> i64 {
        self.aim.floor() + self.frame_us() + self.hold() + self.gulps.extra()
    }

    /// How much of that is for the network.
    fn hold(&self) -> i64 {
        let s = &self.shared;
        let least = s.buffer_us.load(Relaxed);
        if s.auto.load(Relaxed) {
            self.aim.need().max(self.lesson.0).max(least).min(s.max_us.load(Relaxed).max(least))
        } else {
            least
        }
    }

    /// Whether every hole is one too many.
    fn careful(&self) -> bool {
        let s = &self.shared;
        s.auto.load(Relaxed) && s.on_time.load(Relaxed) >= 995
    }

    /// A packet came, but too late. Hold back so much that the next time it would not be.
    fn learn(&mut self, now: i64) {
        let by = self.late as i64 * 1_000_000 / RATE as i64;
        self.late = 0;
        if by > 0 && self.careful() {
            let most = self.shared.max_us.load(Relaxed);
            self.lesson = ((self.had + by + 10 * MS).max(self.lesson.0).min(most), now);
            self.learnt = true;
        }
    }

    /// Lessons fade, slowly for those who want no holes at all.
    fn forget(&mut self, now: i64) {
        let (much, at) = self.lesson;
        let passed = now - at;
        if much > 0 && passed > 1000 * MS {
            let fade = if self.shared.on_time.load(Relaxed) >= 999 { 90. } else { 20. };
            self.lesson = ((much as f64 * (1. - passed as f64 / 1e6 / fade).max(0.)) as i64, now);
        }
    }

    fn take(&mut self, p: Packet) {
        let s = &self.shared;
        let ahead = p.seq.wrapping_sub(self.next) as i32;
        // The sender started anew, or we lost track of it.
        if self.state == State::Idle || p.epoch != self.epoch || ahead.unsigned_abs() >= SLOTS as u32 {
            if self.state == State::Idle && p.epoch == self.epoch && !p.fresh {
                return;
            }
            if p.epoch != self.epoch {
                self.aim.clear();
                self.decoder.reset();
            }
            self.full.fill(0);
            self.state = State::Filling;
            (self.epoch, self.next, self.newest, self.quiet_after) = (p.epoch, p.seq, p.seq, None);
        } else if ahead < 0 {
            // While filling, one that was overtaken can still be the first.
            if self.state != State::Filling || ahead < -8 {
                return;
            }
            self.next = p.seq;
        }
        if p.fresh {
            self.aim.observe(p.came - p.made, p.came);
        }
        if self.has(p.seq) {
            return;
        }
        if (p.seq.wrapping_sub(self.newest) as i32) > 0 {
            self.newest = p.seq;
        } else if p.seq != self.newest {
            s.saved.fetch_add(1, Relaxed);
        }
        if p.quiet {
            self.quiet_after = Some(p.seq);
        }
        s.got.fetch_add(1, Relaxed);
        self.frame = (p.frame as usize).clamp(120, MAX_FRAME);
        let i = p.seq as usize % SLOTS;
        self.full[i] = p.seq as u64 + 1;
        self.slots[i] = p;
    }

    /// Put the next packet, or something in its place, behind what is decoded.
    fn decode(&mut self) {
        let i = self.next as usize % SLOTS;
        let n;
        if self.has(self.next) {
            let p = &self.slots[i];
            n = (p.frame as usize).clamp(120, MAX_FRAME);
            let out = &mut self.scratch[..n * 2];
            if !self.decoder.decode(p.codec, p.stereo, &p.data[..p.len as usize], out) {
                self.decoder.conceal(out);
            }
            self.codec = p.codec;
            self.decoded = p.made;
            self.full[i] = 0;
            if self.quiet_after == Some(self.next) {
                self.quiet_after = None;
                self.gain_to = 0.;
                self.state = State::Idle;
            } else {
                self.gain_to = 1.;
            }
            self.next = self.next.wrapping_add(1);
            if self.starved > 0 {
                self.starved = 0;
                self.jumped = true;
            }
        } else {
            n = self.frame;
            let passed = self.later();
            if self.starved == 0 {
                self.had = self.hold();
                self.shared.glitches.fetch_add(1, Relaxed);
            }
            if self.codec == Codec::Opus {
                self.decoder.conceal(&mut self.scratch[..n * 2]);
            } else {
                // Plain samples have no memory. What was last, backwards, goes on without a step.
                let f = self.scratch[..n * 2].as_chunks_mut::<2>().0;
                f.reverse();
                f.iter_mut().for_each(|f| *f = f.map(|v| v * 0.7));
                self.jumped = true;
            }
            self.starved += n;
            self.late += n;
            if passed {
                // Later ones are here, so this one is lost.
                self.shared.lost.fetch_add(1, Relaxed);
                self.late = 0;
                self.decoded += self.frame_us();
                self.next = self.next.wrapping_add(1);
            }
            // Made-up sound turns into a buzz soon.
            if self.starved > 48 * 40 {
                self.gain_to = 0.;
            }
            if self.starved > 48_000 {
                self.state = State::Idle;
            }
        }
        let out = &mut self.scratch[..n * 2];
        let frames = out.as_chunks_mut::<2>().0;
        if self.jumped {
            self.jumped = false;
            self.bump = [self.tail[0] - frames[0][0], self.tail[1] - frames[0][1]];
        }
        if self.bump != [0.; 2] {
            for f in frames.iter_mut() {
                *f = [f[0] + self.bump[0], f[1] + self.bump[1]];
                self.bump = self.bump.map(|b| b * 0.985);
            }
            if self.bump[0].abs() + self.bump[1].abs() < 1e-5 {
                self.bump = [0.; 2];
            }
        }
        self.tail = frames[n - 1];
        // After looking at the last sample: concealing goes on from what is in `scratch`.
        self.heard[..n * 2].copy_from_slice(frames.as_flattened());
        let out = &mut self.heard[..n * 2];
        self.eq.run(&self.shared.sound, out);
        self.speed.push(out.as_chunks::<2>().0);
    }

    /// Fades take 4 ms.
    #[inline]
    fn finish(&mut self, x: [f32; 2]) -> [f32; 2] {
        self.gain += (self.gain_to - self.gain).clamp(-1. / 192., 1. / 192.);
        x.map(|v| v * self.gain)
    }

    /// How much faster to play now, as a share.
    fn ratio(&self) -> f64 {
        if !self.settled {
            return 0.;
        }
        // Small errors are gone in about 4 seconds. More than this would be heard as another pitch,
        // and a little more only where the other way is to cut.
        let over = self.behind - self.target() as f64;
        (over / 4e6).clamp(-0.002, if over > 60_000. { 0.004 } else { 0.002 })
    }

    fn steer(&mut self, now: i64) {
        let heard = self.decoded - self.speed.held() as i64 * 1_000_000 / RATE as i64;
        // As if the speaker took its sound evenly.
        let behind = (now - heard + self.gulps.off()) as f64;
        if self.settled && (behind - self.behind).abs() < 30_000. {
            self.behind += (behind - self.behind) * 0.05;
        } else {
            self.behind = behind;
            self.settled = true;
        }
        if self.late > 0 && self.starved == 0 {
            self.learn(now);
        }
        let over = self.behind as i64 - self.target();
        if std::mem::take(&mut self.learnt) && self.state == State::Playing && over < -8 * MS {
            // One pause that is a little longer, or many more would follow.
            return self.wait();
        }
        if self.state == State::Playing && self.follow_at.is_some_and(|at| now >= at) {
            self.follow_at = None;
            if over > 25 * MS {
                return self.drop_old(now);
            } else if over < -25 * MS {
                return self.wait();
            }
        }
        let quick = self.shared.quick.load(Relaxed);
        if over > 400 * MS {
            self.drop_old(now);
        } else if quick && over > 6 * MS + self.frame_us() / 2 {
            // A few a second go unnoticed, but not in quiet music. So this is for who wants little
            // delay above all, and the others only play a little faster. When far off, getting back
            // matters more.
            let far = over > 50 * MS;
            let wait = if far { 15 * MS } else { 90 * MS };
            if now - self.cut_at >= wait {
                // Nothing that fits: look again in a moment.
                let done = self.cut(if far { -1. } else { 0.9 });
                self.shared.cuts.fetch_add(done as u64, Relaxed);
                self.cut_at = if done { now } else { now - wait + 20 * MS };
            }
        }
    }

    /// Stop until enough is held back.
    fn wait(&mut self) {
        while self.later() && !self.has(self.next) {
            self.next = self.next.wrapping_add(1);
        }
        self.state = if self.has(self.next) { State::Filling } else { State::Idle };
    }

    /// Whether there is anything after the next packet. When all was played, the next one is past
    /// the newest.
    fn later(&self) -> bool {
        self.newest.wrapping_sub(self.next) as i32 > 0
    }

    /// Far too late: go on with what is recent.
    fn drop_old(&mut self, now: i64) {
        let mut any = false;
        while self.later() && now - self.slots_made(self.next) > self.target() - self.frame_us() {
            self.full[self.next as usize % SLOTS] = 0;
            self.next = self.next.wrapping_add(1);
            any = true;
        }
        if any {
            self.decoded = self.slots_made(self.next) - self.frame_us();
            (self.settled, self.jumped) = (false, true);
        }
    }

    /// When a packet was made, also of one that is missing.
    fn slots_made(&self, seq: u32) -> i64 {
        let n = &self.slots[self.newest as usize % SLOTS];
        if self.has(seq) {
            self.slots[seq as usize % SLOTS].made
        } else {
            n.made - self.newest.wrapping_sub(seq) as i32 as i64 * self.frame_us()
        }
    }

    /// Take 2 to 10 ms out, there where the sound before and after are most alike, if they are at
    /// least this much: 1 is the same.
    fn cut(&mut self, alike: f32) -> bool {
        const BLEND: usize = 192;
        const LEAST: usize = 96;
        const MOST: usize = 480;
        while self.speed.held() < BLEND + MOST + 32 {
            if self.state != State::Playing || !self.has(self.next) {
                break;
            }
            self.decode();
        }
        let from = 16;
        let v = self.speed.view();
        let most = v.len().saturating_sub(from + BLEND + 16).min(MOST);
        if most < LEAST {
            return false;
        }
        let mono = |i: usize| v[i][0] + v[i][1];
        let mut best = (f32::MIN, LEAST);
        for lag in (LEAST..=most).step_by(2) {
            let (mut both, mut a2, mut b2) = (0., 1e-9, 1e-9);
            for i in (from..from + BLEND).step_by(4) {
                let (a, b) = (mono(i), mono(i + lag));
                both += a * b;
                a2 += a * a;
                b2 += b * b;
            }
            let like = both / f32::sqrt(a2 * b2);
            // Among equals the longest.
            if like >= best.0 - 0.002 {
                best = (like.max(best.0), lag);
            }
        }
        if best.0 < alike {
            return false;
        }
        let lag = best.1;
        for i in 0..BLEND {
            let t = (i as f32 + 0.5) / BLEND as f32;
            for c in 0..2 {
                v[from + i][c] = v[from + i][c] * (1. - t) + v[from + i + lag][c] * t;
            }
        }
        v.drain(from + BLEND..from + BLEND + lag);
        self.behind -= lag as f64 * 1e6 / RATE as f64;
        true
    }
}
