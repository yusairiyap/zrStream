//! What makes sound nicer: volume, equaliser, a quiet background for the microphone, and the
//! meters that the screen draws.

use crate::model::RATE;
use nnnoiseless::DenoiseState;
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::Relaxed};

pub const BANDS: [f32; 10] = [31., 62., 125., 250., 500., 1000., 2000., 4000., 8000., 16_000.];

/// How received sound is played.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SoundConfig {
    /// 0 to 1, and up to 2 for a boost.
    pub volume: f32,
    /// -1 left, 1 right.
    pub balance: f32,
    pub mono: bool,
    pub eq_on: bool,
    /// In dB, -12 to 12.
    pub eq: [f32; 10],
}

impl Default for SoundConfig {
    fn default() -> Self {
        Self { volume: 1., balance: 0., mono: false, eq_on: false, eq: [0.; 10] }
    }
}

/// How the microphone is cleaned up before it is sent.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MicConfig {
    pub gain_db: f32,
    /// Take out fans, keyboards and traffic. Adds 10 ms.
    pub denoise: bool,
    pub gate_on: bool,
    /// Quieter than this is silence, in dB.
    pub gate_db: f32,
    pub muted: bool,
}

impl Default for MicConfig {
    fn default() -> Self {
        Self { gain_db: 0., denoise: true, gate_on: false, gate_db: -50., muted: false }
    }
}

#[derive(Default)]
struct F(AtomicU32);

impl F {
    fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Relaxed))
    }
    fn set(&self, v: f32) {
        self.0.store(v.to_bits(), Relaxed)
    }
}

/// [`SoundConfig`] as the sound thread reads it.
#[derive(Default)]
pub struct Sound {
    volume: F,
    now: [F; 2],
    balance: F,
    mono: AtomicBool,
    eq_on: AtomicBool,
    eq: [F; 10],
    /// Goes up with every change of the equaliser.
    eq_rev: AtomicU32,
    /// It is a microphone, and the person does not want it to be heard.
    muted: AtomicBool,
}

impl Sound {
    pub fn muted(&self) -> bool {
        self.muted.load(Relaxed)
    }

    pub fn set(&self, c: &SoundConfig, volume: f32, muted: bool) {
        self.muted.store(muted, Relaxed);
        self.volume.set(if muted { 0. } else { (c.volume * volume).clamp(0., 2.) });
        self.balance.set(c.balance.clamp(-1., 1.));
        self.mono.store(c.mono, Relaxed);
        self.eq_on.store(c.eq_on && c.eq.iter().any(|g| *g != 0.), Relaxed);
        self.eq.iter().zip(c.eq).for_each(|(a, b)| a.set(b.clamp(-12., 12.)));
        self.eq_rev.fetch_add(1, Relaxed);
    }

    /// Volume, balance, and nothing louder than full. What was not made louder here is not bent
    /// either: music is often as loud as can be, and comes out just as it went in.
    pub fn apply(&self, out: &mut [f32]) {
        // Loudness is felt in steps, not in numbers.
        let v = self.volume.get();
        let v = if v <= 1. { v * v } else { v };
        let b = self.balance.get();
        let to = [v * (1. - b.max(0.)), v * (1. + b.min(0.))];
        let mut now = [self.now[0].get(), self.now[1].get()];
        let mono = self.mono.load(Relaxed);
        let bend = v > 1. || self.eq_on.load(Relaxed);
        for f in out.as_chunks_mut::<2>().0 {
            if mono {
                *f = [(f[0] + f[1]) * 0.5; 2];
            }
            for c in 0..2 {
                now[c] += (to[c] - now[c]) * 0.002;
                let x = f[c] * now[c];
                f[c] = if bend { soft(x) } else { x.clamp(-1., 1.) };
            }
        }
        self.now[0].set(now[0]);
        self.now[1].set(now[1]);
    }
}

/// Untouched up to 0.9, then bent so it never passes 1.
#[inline]
fn soft(x: f32) -> f32 {
    let a = x.abs();
    if a <= 0.9 { x } else { (0.9 + 0.1 * ((a - 0.9) / 0.1).tanh()).copysign(x) }
}

#[derive(Clone, Copy, Default)]
struct Biquad {
    b: [f32; 3],
    a: [f32; 2],
    z: [[f32; 2]; 2],
}

impl Biquad {
    fn peak(&mut self, hz: f32, db: f32) {
        let a = 10f32.powf(db / 40.);
        let w = 2. * PI * hz / RATE as f32;
        let alpha = w.sin() / (2. * 1.41);
        let a0 = 1. + alpha / a;
        self.b = [(1. + alpha * a) / a0, -2. * w.cos() / a0, (1. - alpha * a) / a0];
        self.a = [-2. * w.cos() / a0, (1. - alpha / a) / a0];
    }

    #[inline]
    fn run(&mut self, x: f32, c: usize) -> f32 {
        let z = &mut self.z[c];
        let y = self.b[0] * x + z[0];
        z[0] = self.b[1] * x - self.a[0] * y + z[1];
        z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

/// Ten bands.
#[derive(Default)]
pub struct Equalizer {
    bands: [Biquad; 10],
    rev: u32,
}

impl Equalizer {
    pub fn run(&mut self, s: &Sound, out: &mut [f32]) {
        if !s.eq_on.load(Relaxed) {
            return;
        }
        let rev = s.eq_rev.load(Relaxed);
        if rev != self.rev {
            self.rev = rev;
            for (i, b) in self.bands.iter_mut().enumerate() {
                b.peak(BANDS[i], s.eq[i].get());
            }
        }
        for f in out.as_chunks_mut::<2>().0 {
            for b in &mut self.bands {
                *f = [b.run(f[0], 0), b.run(f[1], 1)];
            }
        }
    }
}

/// Where a plain tone has a tick, however soft: the samples that do not follow from the two before.
/// Says how far off each is, as a share of the tone. For tests and for `--try-sound`.
pub fn ticks(x: &[f32], hz: f64, rate: u32, share: f32) -> Vec<(usize, f32)> {
    let turn = 2. * (std::f64::consts::TAU * hz / rate as f64).cos();
    let loud = x.iter().fold(1e-9f32, |a, v| a.max(v.abs())) as f64;
    let off = |w: &[f32]| ((w[2] as f64 - turn * w[1] as f64 + w[0] as f64).abs() / loud) as f32;
    let mut all: Vec<(usize, f32)> = vec![];
    for (i, w) in x.windows(3).enumerate() {
        let by = off(w);
        match all.last_mut() {
            _ if by < share => (),
            // The same one, still going on.
            Some(l) if i < l.0 + 480 => l.1 = l.1.max(by),
            _ => all.push((i, by)),
        }
    }
    all
}

const TAP: usize = 1024;

/// The last bit of sound, so the screen can draw it. Never makes the sound thread wait: at worst
/// a picture is made of two moments.
pub struct Meter {
    tap: Box<[AtomicU32]>,
    at: AtomicUsize,
    peak: [F; 2],
}

impl Default for Meter {
    fn default() -> Self {
        Self {
            tap: (0..TAP).map(|_| AtomicU32::new(0)).collect(),
            at: AtomicUsize::new(0),
            peak: [F::default(), F::default()],
        }
    }
}

impl Meter {
    pub fn feed(&self, stereo: &[f32]) {
        let mut at = self.at.load(Relaxed);
        let mut peak = [self.peak[0].get(), self.peak[1].get()];
        for f in stereo.as_chunks::<2>().0 {
            peak = [(peak[0] * 0.9998).max(f[0].abs()), (peak[1] * 0.9998).max(f[1].abs())];
            self.tap[at % TAP].store(((f[0] + f[1]) * 0.5).to_bits(), Relaxed);
            at = at.wrapping_add(1);
        }
        self.at.store(at, Relaxed);
        self.peak[0].set(peak[0]);
        self.peak[1].set(peak[1]);
    }

    /// The loudest of the last moment, left and right, 0 to 1.
    pub fn peaks(&self) -> [f32; 2] {
        [self.peak[0].get().min(1.), self.peak[1].get().min(1.)]
    }

    /// From low to high, 0 to 1 each, on a scale that follows the ear.
    pub fn bands(&self, out: &mut [f32]) {
        let at = self.at.load(Relaxed);
        let mut re = [0f32; TAP];
        let mut im = [0f32; TAP];
        for (i, r) in re.iter_mut().enumerate() {
            let w = 0.5 - 0.5 * (2. * PI * i as f32 / TAP as f32).cos();
            *r = f32::from_bits(self.tap[(at + i) % TAP].load(Relaxed)) * w;
        }
        fft(&mut re, &mut im);
        let n = out.len() as f32;
        // 40 Hz to 16 kHz, each band the same number of notes.
        let bin = |t: f32| 40. * (400f32).powf(t) * TAP as f32 / RATE as f32;
        for (i, o) in out.iter_mut().enumerate() {
            let (a, b) = (bin(i as f32 / n), bin((i + 1) as f32 / n));
            let (a, b) = (a.floor() as usize, (b.ceil() as usize).max(a.floor() as usize + 1));
            let most = (a.max(1)..b.clamp(2, TAP / 2)).map(|k| re[k].hypot(im[k])).fold(0f32, f32::max);
            let db = 20. * (most * 4. / TAP as f32 + 1e-6).log10();
            // Highs carry less power, so they get a little help.
            *o = ((db + 62. + 14. * i as f32 / n) / 62.).clamp(0., 1.);
        }
    }
}

fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let bits = n.trailing_zeros();
    for i in 0..n {
        let j = i.reverse_bits() >> (usize::BITS - bits);
        if j > i {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        for k in 0..len / 2 {
            let (s, c) = (-2. * PI * k as f32 / len as f32).sin_cos();
            for i in (k..n).step_by(len) {
                let j = i + len / 2;
                let (r, m) = (re[j] * c - im[j] * s, re[j] * s + im[j] * c);
                (re[j], im[j]) = (re[i] - r, im[i] - m);
                (re[i], im[i]) = (re[i] + r, im[i] + m);
            }
        }
        len *= 2;
    }
}

/// Cleans the microphone: gain, noise out, gate.
pub struct MicChain {
    net: Box<DenoiseState<'static>>,
    pending: Vec<f32>,
    gate: f32,
    hold: usize,
    level: f32,
}

impl Default for MicChain {
    fn default() -> Self {
        Self { net: DenoiseState::new(), pending: vec![], gate: 1., hold: 0, level: 0. }
    }
}

impl MicChain {
    /// `out` gets what is ready, which is less than came in at first when noise is taken out.
    pub fn run(&mut self, c: &MicConfig, input: &[[f32; 2]], out: &mut Vec<[f32; 2]>) {
        const N: usize = DenoiseState::FRAME_SIZE;
        let gain = 10f32.powf(c.gain_db.clamp(-20., 40.) / 20.);
        let from = out.len();
        if c.denoise {
            // The net wants one channel, in the range of 16-bit numbers.
            self.pending.extend(input.iter().map(|f| (f[0] + f[1]) * 0.5 * 32_768.));
            let whole = self.pending.len() / N * N;
            let mut clean = [0f32; N];
            for part in self.pending[..whole].as_chunks::<N>().0 {
                self.net.process_frame(&mut clean, part);
                out.extend(clean.iter().map(|v| [v / 32_768.; 2]));
            }
            self.pending.drain(..whole);
        } else {
            self.pending.clear();
            out.extend_from_slice(input);
        }
        let least = 10f32.powf(c.gate_db / 20.);
        for f in &mut out[from..] {
            if c.gate_on {
                self.level = (self.level * 0.999).max(f[0].abs());
                self.hold = if self.level > least { RATE as usize / 5 } else { self.hold.saturating_sub(1) };
                let to = if self.hold > 0 { 1. } else { 0. };
                self.gate += (to - self.gate) * if to > 0. { 0.02 } else { 0.0006 };
            } else {
                self.gate = 1.;
            }
            let g = if c.muted { 0. } else { gain * self.gate };
            *f = f.map(|v| soft(v * g));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f32, n: usize) -> Vec<f32> {
        (0..n).flat_map(|i| [(i as f32 * hz * 2. * PI / RATE as f32).sin() * 0.25; 2]).collect()
    }

    fn loud(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }

    #[test]
    fn the_equaliser_lifts_its_band_only() {
        let s = Sound::default();
        let mut c = SoundConfig { eq_on: true, ..Default::default() };
        c.eq[5] = 12.;
        s.set(&c, 1., false);
        for (hz, times) in [(1000., 3.98), (62., 1.)] {
            let mut x = tone(hz, 48_000);
            let before = loud(&x);
            Equalizer::default().run(&s, &mut x);
            assert!((loud(&x[20_000..]) / before - times).abs() < 0.1, "{hz}");
        }
    }

    #[test]
    fn the_meter_sees_a_tone_where_it_is() {
        let m = Meter::default();
        m.feed(&tone(1000., 2000));
        let mut b = [0.; 32];
        m.bands(&mut b);
        let top = (0..32).max_by(|x, y| b[*x].total_cmp(&b[*y])).unwrap();
        // 1000 = 40 * 400^t
        assert!((top as f32 / 32. - 0.537).abs() < 0.05, "band {top}");
        assert!((m.peaks()[0] - 0.25).abs() < 0.01);
    }

    #[test]
    fn noise_is_taken_out_and_the_gate_closes() {
        let (mut seed, mut low) = (1u32, 0f32);
        // Like a fan: more of the lows.
        let hiss: Vec<[f32; 2]> = (0..96_000)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                low = low * 0.8 + ((seed >> 16) as f32 / 65_536. - 0.5) * 0.02;
                [low; 2]
            })
            .collect();
        for c in [
            MicConfig { denoise: true, ..Default::default() },
            MicConfig { denoise: false, gate_on: true, gate_db: -20., ..Default::default() },
        ] {
            let mut out = vec![];
            MicChain::default().run(&c, &hiss, &mut out);
            let left = loud(out[72_000..].as_flattened());
            assert!(left < loud(hiss.as_flattened()) / 4., "{c:?}: {left} of {}", loud(hiss.as_flattened()));
        }
    }
}
