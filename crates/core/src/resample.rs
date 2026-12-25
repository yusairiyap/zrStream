//! Changes the speed of sound a little, or its rate a lot. All sound goes through here, so it looks
//! at 32 neighbours for every sample: with 16, the highs above 10 kHz were not what they had been.

use std::sync::LazyLock;

const TAPS: usize = 32;
const PHASES: usize = 256;

static SINC: LazyLock<Box<[[f32; TAPS]]>> = LazyLock::new(|| {
    use std::f64::consts::PI;
    (0..=PHASES)
        .map(|p| {
            let at = p as f64 / PHASES as f64;
            let mut taps = [0.; TAPS];
            for (i, t) in taps.iter_mut().enumerate() {
                let x = i as f64 - (TAPS as f64 / 2. - 1.) - at;
                let sinc = if x.abs() < 1e-9 { 1. } else { (PI * x).sin() / (PI * x) };
                // Kaiser's window. This steep, what it adds stays 90 dB below, up to 19 kHz.
                let r = x / (TAPS as f64 / 2.);
                let w = if r.abs() < 1. { bessel(9. * (1. - r * r).sqrt()) / bessel(9.) } else { 0. };
                *t = (sinc * w) as f32;
            }
            let sum: f32 = taps.iter().sum();
            taps.map(|t| t / sum)
        })
        .collect()
});

/// Of the first kind and order zero.
fn bessel(x: f64) -> f64 {
    let (mut sum, mut part) = (1., 1.);
    for k in 1..40 {
        part *= (x / 2. / k as f64).powi(2);
        sum += part;
    }
    sum
}

/// Stereo in, stereo out. Room is made once, so it may run where sound is played.
pub struct Resampler {
    /// What came in and is not used up.
    inbox: Vec<[f32; 2]>,
    /// The first sample of `inbox` that counts.
    start: usize,
    /// Between `start` and the next.
    frac: f64,
}

impl Resampler {
    /// `most` is the most stereo samples it ever holds.
    pub fn new(most: usize) -> Self {
        LazyLock::force(&SINC);
        let mut inbox = Vec::with_capacity(most + TAPS);
        inbox.resize(TAPS / 2 - 1, [0.; 2]);
        Self { inbox, start: 0, frac: 0. }
    }

    pub fn clear(&mut self) {
        self.inbox.clear();
        self.inbox.resize(TAPS / 2 - 1, [0.; 2]);
        (self.start, self.frac) = (0, 0.);
    }

    pub fn push(&mut self, samples: &[[f32; 2]]) {
        if self.start > 0 && self.inbox.len() + samples.len() > self.inbox.capacity() {
            self.inbox.drain(..self.start);
            self.start = 0;
        }
        self.inbox.extend_from_slice(samples);
    }

    /// Stereo samples that were pushed and not heard yet.
    pub fn held(&self) -> usize {
        (self.inbox.len() - self.start).saturating_sub(TAPS / 2 - 1)
    }

    /// What is held, for looking at and cutting in. The first few were partly heard.
    pub fn view(&mut self) -> &mut Vec<[f32; 2]> {
        self.inbox.drain(..self.start);
        self.start = 0;
        &mut self.inbox
    }

    /// The next sample, `step` further than the last one, or `None` when more has to come first.
    #[inline]
    pub fn next(&mut self, step: f64) -> Option<[f32; 2]> {
        let near: &[[f32; 2]; TAPS] = self.inbox.get(self.start..self.start + TAPS)?.try_into().ok()?;
        let at = self.frac * PHASES as f64;
        let (p, t) = (at as usize, at.fract() as f32);
        let (a, b) = (&SINC[p], &SINC[p + 1]);
        let mut out = [0f32; 2];
        for i in 0..TAPS {
            let w = a[i] + (b[i] - a[i]) * t;
            out[0] += near[i][0] * w;
            out[1] += near[i][1] * w;
        }
        self.frac += step;
        self.start += self.frac as usize;
        self.frac = self.frac.fract();
        Some(out)
    }
}

/// Every second sample of a fast device, after taking out what fewer samples cannot hold. It would
/// come back as a wrong tone.
struct Half {
    taps: [f32; Self::TAPS],
    /// Twice the same, so that there is always a whole piece without a seam.
    past: [[f32; 2]; Self::TAPS * 2],
    at: usize,
    odd: bool,
}

impl Half {
    const TAPS: usize = 63;

    fn new() -> Self {
        use std::f64::consts::PI;
        let half = Self::TAPS as f64 / 2.;
        let taps: [f64; Self::TAPS] = std::array::from_fn(|i| {
            let x = i as f64 - (Self::TAPS / 2) as f64;
            let sinc = if x == 0. { 0.5 } else { (PI * x / 2.).sin() / (PI * x) };
            sinc * bessel(8. * (1. - (x / half).powi(2)).sqrt()) / bessel(8.)
        });
        let sum: f64 = taps.iter().sum();
        Self { taps: taps.map(|t| (t / sum) as f32), past: [[0.; 2]; Self::TAPS * 2], at: 0, odd: false }
    }

    fn run(&mut self, f: [f32; 2]) -> Option<[f32; 2]> {
        (self.past[self.at], self.past[self.at + Self::TAPS]) = (f, f);
        self.at = (self.at + 1) % Self::TAPS;
        self.odd = !self.odd;
        self.odd.then(|| {
            let near = &self.past[self.at..self.at + Self::TAPS];
            let mut out = [0f32; 2];
            for (n, t) in near.iter().zip(&self.taps) {
                out[0] += n[0] * t;
                out[1] += n[1] * t;
            }
            out
        })
    }
}

/// From a device's own rate to ours.
pub struct ToOurs {
    halves: Vec<Half>,
    inner: Resampler,
    step: f64,
}

impl ToOurs {
    pub fn new(rate: u32) -> Self {
        let mut left = rate as f64;
        let mut halves = vec![];
        while left > 80_000. {
            left /= 2.;
            halves.push(Half::new());
        }
        Self { halves, inner: Resampler::new(48_000), step: left / crate::model::RATE as f64 }
    }

    pub fn run(&mut self, stereo: &[f32], mut on: impl FnMut([f32; 2])) {
        let frames = stereo.as_chunks::<2>().0;
        for f in frames {
            let mut now = Some(*f);
            for h in &mut self.halves {
                now = now.and_then(|f| h.run(f));
            }
            let Some(f) = now else { continue };
            if self.step == 1. {
                on(f);
                continue;
            }
            self.inner.push(&[f]);
            while let Some(f) = self.inner.next(self.step) {
                on(f);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    /// Whatever a sound card runs at, and what is too high to be heard does not come back as something
    /// that is.
    #[test]
    fn any_rate_becomes_ours() {
        for rate in [44_100, 48_000, 88_200, 96_000, 176_400, 192_000] {
            let hear = |hz: f64| {
                let mut to = ToOurs::new(rate);
                let tone = |i| (i as f64 * hz * TAU / rate as f64).sin() as f32;
                let x: Vec<f32> = (0..rate).flat_map(|i| [tone(i); 2]).collect();
                let mut all = vec![];
                x.chunks(882).for_each(|x| to.run(x, |f| all.push(f[0])));
                assert!(all.len().abs_diff(48_000) < 40, "{} from {rate}", all.len());
                all.split_off(200)
            };
            let x = hear(440.);
            assert!(crate::dsp::ticks(&x, 440., 48_000, 3e-4).is_empty(), "{rate}");
            assert!((x.iter().fold(0f32, |a, v| a.max(*v)) - 1.).abs() < 1e-3, "{rate}");
            if rate > 80_000 {
                let loud = hear(30_000.).iter().fold(0f32, |a, v| a.max(v.abs()));
                assert!(loud < 1e-3, "{loud} at {rate}");
            }
        }
    }

    #[test]
    fn a_tone_stays_a_tone() {
        for (hz, step, most) in [(1000., 1.003, 1e-4), (18_000., 0.997, 1e-4), (1000., 48. / 44.1, 1e-4)] {
            let mut r = Resampler::new(48_000);
            let x: Vec<[f32; 2]> =
                (0..40_000).map(|i| [(i as f64 * hz * TAU / 48_000.).sin() as f32; 2]).collect();
            r.push(&x);
            let mut worst = 0f64;
            for n in 0..30_000 {
                let y = r.next(step).unwrap()[0] as f64;
                if n > 100 {
                    worst = worst.max((y - (n as f64 * step * hz * TAU / 48_000.).sin()).abs());
                }
            }
            assert!(worst < most, "{hz} Hz at {step}: off by {worst}");
        }
    }
}
