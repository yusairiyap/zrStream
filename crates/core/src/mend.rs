//! Mends tiny holes in what a computer plays, as Windows hands it over. Its own speaker does not have
//! them.
//!
//! On some computers a few samples are now and then missing, with exact silence in their place, and
//! nobody is told. Eight samples are enough for a tick, which quiet
//! music does not hide. Real sound is never exactly zero on both sides for so short a time, so such
//! a hole is easy to see, and the sound around it says what must have been there.
//!
//! And when the speaker's clock is slower than the computer's own, Windows now and then has nothing to
//! give and puts about 30 ms of silence in between. There nothing is lost: the sound goes on right
//! after it. So it is taken out, if both ends fit.

/// Longer ones are pauses, or too long to guess.
const LONGEST: usize = 64;
const SHORTEST: usize = 3;
/// How much of the sound before it is looked at: 10 ms.
const BEFORE: usize = 480;
/// How many samples each one is worked out from.
const ORDER: usize = 24;
/// Holes are rare. Silence that comes back sooner belongs to the sound, as in the pulses of old
/// games.
const APART: usize = 900;
/// Silence put in between is shorter than this, in ms.
const PUT_IN: usize = 45;

type Frame = [f32; 2];

pub struct Mend {
    /// `BEFORE` frames that are gone, then those that are not.
    all: Vec<Frame>,
    /// Frames since the last silence, however short.
    since: usize,
    /// The most frames that are taken out at once.
    put_in: usize,
}

impl Mend {
    pub fn new(rate: u32) -> Self {
        let put_in = rate as usize * PUT_IN / 1000;
        let mut all = Vec::with_capacity(BEFORE + put_in + 48_000);
        all.resize(BEFORE, [0.; 2]);
        Self { all, since: 0, put_in }
    }

    /// Gives on all of `x`, mended. Only when it ends in the middle of a hole, that comes with the
    /// next. Makes no allocations, so it may run where sound comes in.
    pub fn run(&mut self, x: &[f32], mut on: impl FnMut(&[f32])) {
        for part in x.as_chunks::<2>().0.chunks(24_000) {
            self.all.extend_from_slice(part);
            let end = self.look();
            on(self.all[BEFORE..end].as_flattened());
            self.all.drain(..end - BEFORE);
        }
    }

    /// Mends what it finds, and says how far it is done.
    fn look(&mut self) -> usize {
        let all = &mut self.all;
        let mut i = BEFORE;
        while i < all.len() {
            if all[i] != [0.; 2] {
                self.since += 1;
                i += 1;
                continue;
            }
            let n = all[i..].iter().take_while(|f| **f == [0.; 2]).count();
            let after = all.len() - i - n;
            let sound = all[i - 1] != [0.; 2];
            if sound && n <= LONGEST && after < 4 {
                return i;
            }
            if sound && n > LONGEST && n <= self.put_in && sudden(&all[i - 48..i]) {
                if after < ORDER {
                    return i;
                }
                if goes_on(&all[i - BEFORE..i], &all[i + n..i + n + ORDER]) {
                    all.drain(i..i + n);
                    continue;
                }
            }
            if self.since > APART && (SHORTEST..=LONGEST).contains(&n) {
                mend(&mut all[i - BEFORE..i + n + after.min(ORDER)], n);
            }
            if n >= SHORTEST {
                self.since = 0;
            }
            i += n;
        }
        all.len()
    }
}

/// Still sound, and not at the end of a fade.
fn sudden(last: &[Frame]) -> bool {
    last.as_flattened().iter().map(|v| v * v).sum::<f32>() > last.len() as f32 * 2e-8
}

/// Whether `after` is what comes right after `before`.
fn goes_on(before: &[Frame], after: &[Frame]) -> bool {
    (0..2).all(|c| {
        let (a, usual) = habits(before, c);
        let at = |i: usize| before.get(i).unwrap_or_else(|| &after[i - BEFORE])[c] as f64;
        let off = |r| (0..=ORDER).map(|k| a[k] * at(BEFORE + r - k)).sum::<f64>();
        let much = (0..after.len()).map(|r| off(r).powi(2)).sum::<f64>();
        much < (25. * usual).max(1e-9) * after.len() as f64
    })
}

/// `all` is what was before, a hole of `n`, and what comes after.
fn mend(all: &mut [Frame], n: usize) {
    let new = [0, 1].map(|c| guess(all, n, c));
    // Both sides have the same hole. One of them may have been near zero there anyway.
    if new.iter().any(|g| g.1) {
        for (i, f) in all[BEFORE..BEFORE + n].iter_mut().enumerate() {
            *f = [new[0].0[i], new[1].0[i]];
        }
    }
}

/// What fits best between both ends, and whether silence does not fit at all.
fn guess(all: &[Frame], n: usize, c: usize) -> ([f32; LONGEST], bool) {
    let mut out = [0f32; LONGEST];
    let (a, usual) = habits(all, c);
    let at = |i: usize| all[i][c] as f64;
    // How far each sample is from what those before it lead to. The hole is silent here.
    let rows = all.len() - BEFORE;
    let mut off = [0f64; LONGEST + ORDER];
    for (r, off) in off[..rows].iter_mut().enumerate() {
        *off = (0..=ORDER).map(|k| a[k] * at(BEFORE + r - k)).sum();
    }
    let much = off[..rows].iter().map(|v| v * v).sum::<f64>();
    let hole = much > 25. * usual * rows as f64 && much > 1e-7;
    // The least squares: each sample of the hole counts in the row it is in and `ORDER` after it.
    let mut m = [[0f64; LONGEST]; LONGEST];
    let mut b = [0f64; LONGEST];
    for i in 0..n {
        let until = rows.min(i + ORDER + 1);
        b[i] = -(i..until).map(|r| a[r - i] * off[r]).sum::<f64>();
        for j in 0..=i {
            m[i][j] = (i..until.min(j + ORDER + 1)).map(|r| a[r - i] * a[r - j]).sum();
        }
        m[i][i] += 1e-9;
    }
    // Cholesky, then down and up.
    for i in 0..n {
        for j in 0..=i {
            let s = m[i][j] - (0..j).map(|k| m[i][k] * m[j][k]).sum::<f64>();
            m[i][j] = if i == j { s.max(1e-12).sqrt() } else { s / m[j][j] };
        }
        b[i] = (b[i] - (0..i).map(|k| m[i][k] * b[k]).sum::<f64>()) / m[i][i];
    }
    for i in (0..n).rev() {
        b[i] = (b[i] - (i + 1..n).map(|k| m[k][i] * b[k]).sum::<f64>()) / m[i][i];
        out[i] = b[i].clamp(-1., 1.) as f32;
    }
    (out, hole)
}

/// How each sample follows from those before it, and by how much it is off on average, squared.
fn habits(all: &[Frame], c: usize) -> ([f64; ORDER + 1], f64) {
    let mut x = [0f64; BEFORE];
    let mut weight = 0.;
    for (i, x) in x.iter_mut().enumerate() {
        let w = (std::f64::consts::PI * (i as f64 + 0.5) / BEFORE as f64).sin().powi(2);
        weight += w * w;
        *x = all[i][c] as f64 * w;
    }
    let like = |k: usize| x[k..].iter().zip(&x).map(|(a, b)| a * b).sum::<f64>();
    let r: [f64; ORDER + 1] = std::array::from_fn(like);
    let mut a = [0f64; ORDER + 1];
    a[0] = 1.;
    let mut e = r[0] * (1. + 1e-7) + 1e-12;
    // Levinson and Durbin.
    for i in 1..=ORDER {
        let k = -(0..i).map(|j| a[j] * r[i - j]).sum::<f64>() / e;
        let was = a;
        for j in 1..=i {
            a[j] = was[j] + k * was[i - j];
        }
        e *= 1. - k * k;
    }
    (a, e / weight)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    fn music(n: usize) -> Vec<Frame> {
        let tone = |i: usize, hz: f32| (i as f32 * hz * TAU / 48_000.).sin();
        (0..n)
            .map(|i| {
                let a = 0.05 * tone(i, 220.) + 0.03 * tone(i, 554.) + 0.01 * tone(i, 3100.);
                [a, a * 0.6 + 0.02 * tone(i, 331.)]
            })
            .collect()
    }

    fn run(x: &[Frame], block: usize) -> Vec<Frame> {
        let mut m = Mend::new(48_000);
        let mut out = vec![];
        x.chunks(block).for_each(|b| m.run(b.as_flattened(), |o| out.extend_from_slice(o.as_chunks().0)));
        out
    }

    /// As a real computer did: eight samples of silence at the start of a block, seven times in nine
    /// seconds. However it is cut into pieces.
    #[test]
    fn a_hole_is_filled_with_what_was_there() {
        let real = music(96_000);
        for n in [3, 8, 32] {
            let mut x = real.clone();
            for at in (4800..90_000).step_by(9600) {
                x[at..at + n].fill([0.; 2]);
            }
            for block in [480, 128, 37, 5, 96_000] {
                let y = run(&x, block);
                assert_eq!(y.len(), x.len());
                let off = |a: &Frame, b: &Frame| (a[0] - b[0]).abs().max((a[1] - b[1]).abs());
                let worst = y.iter().zip(&real).map(|(a, b)| off(a, b)).fold(0., f32::max);
                assert!(worst < 0.004, "{n} in blocks of {block}: off by {worst}");
            }
        }
    }

    /// As others measured it: 30 ms of silence, and then the sound goes on where it was.
    #[test]
    fn silence_that_was_put_in_between_is_taken_out() {
        let real = music(48_000);
        let mut x = real.clone();
        for at in [40_000, 21_111, 9_600] {
            x.splice(at..at, vec![[0.; 2]; 1440]);
        }
        for block in [480, 128, 37, 96_000] {
            assert_eq!(run(&x, block), real, "{block}");
        }
    }

    #[test]
    fn what_has_no_hole_stays_as_it_is() {
        let mut all = vec![music(48_000), vec![[0.; 2]; 9600]];
        // Starts and stops, as between songs.
        let mut parts = music(48_000);
        parts[10_000..30_000].fill([0.; 2]);
        all.push(parts);
        // Short breaks in the music itself.
        let mut parts = music(48_000);
        for at in (10_000..40_000).step_by(6000) {
            parts[at..at + 1500].fill([0.; 2]);
        }
        all.push(parts);
        // An old game: a pulse that is silent for a part of every wave.
        let wave = |i: usize| [[0.3f32, 0., 0., -0.3, -0.3, 0., 0., 0.3][i / 14 % 8]; 2];
        all.push((0..48_000).map(wave).collect());
        // Very quiet, in the 16 bits of a CD: it passes zero often.
        all.push(music(48_000).iter().map(|f| f.map(|v| (v * 40.).round() / 32_768.)).collect());
        for (i, x) in all.iter().enumerate() {
            let y = run(x, 480);
            assert_eq!(y[..], x[..y.len()], "{i}");
            assert!(y.len() + LONGEST >= x.len());
        }
    }
}
