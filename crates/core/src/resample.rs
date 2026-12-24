//! Changes the speed of sound a little, or its rate a lot. Sixteen neighbours for every sample.

use std::sync::LazyLock;

const TAPS: usize = 16;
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
                // Blackman-Harris would dull the highs with so few taps. Kaiser-like cosine it is.
                let w = (PI * x / TAPS as f64).cos().max(0.).powf(1.5);
                *t = (sinc * w) as f32;
            }
            let sum: f32 = taps.iter().sum();
            taps.map(|t| t / sum)
        })
        .collect()
});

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

/// From a device's own rate to ours.
pub struct ToOurs {
    inner: Resampler,
    step: f64,
}

impl ToOurs {
    pub fn new(rate: u32) -> Self {
        Self { inner: Resampler::new(rate as usize / 2), step: rate as f64 / crate::model::RATE as f64 }
    }

    pub fn run(&mut self, stereo: &[f32], mut on: impl FnMut([f32; 2])) {
        let frames = stereo.as_chunks::<2>().0;
        if self.step == 1. {
            return frames.iter().for_each(|f| on(*f));
        }
        for part in frames.chunks(1024) {
            self.inner.push(part);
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

    #[test]
    fn a_tone_stays_a_tone() {
        for (hz, step, most) in [(1000., 1.003, 1e-3), (10_000., 0.997, 1e-2), (1000., 48. / 44.1, 1e-3)] {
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
