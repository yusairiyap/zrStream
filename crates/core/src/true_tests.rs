//! How far what comes out is from what went in.

use crate::codec::Encoder;
use crate::model::{RATE, Tuning, preset};
use crate::playout::{Packet, Playout, Shared, queue};
use std::f64::consts::TAU;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

/// Seconds of it through a network that is a little uneven, as float samples of the left side.
fn through(t: Tuning, seconds: usize, sound: &dyn Fn(usize) -> f32) -> Vec<f32> {
    let shared = Arc::new(Shared::default());
    shared.tune(&t);
    shared.sound.set(&Default::default(), 1., false);
    let (mut tx, rx) = queue();
    let mut play = Playout::new(shared.clone(), rx, RATE).unwrap();
    let mut enc = Encoder::new(&t).unwrap();
    let (n, mut seq, mut all) = (t.frame as usize, 0usize, vec![]);
    let mut out = [0.; 480];
    for b in 0..seconds * 200 {
        let now = 1_000_000 + b as i64 * 5000;
        while (seq + 1) * n <= b * 240 {
            let x: Vec<f32> = (0..n).flat_map(|i| [sound(seq * n + i); 2]).collect();
            let mut p = Packet::new(enc.encode(&x)).unwrap();
            (p.codec, p.stereo, p.frame, p.seq) = (t.codec, t.stereo, t.frame as u16, seq as u32);
            p.made = 1_000_000 + ((seq + 1) * n) as i64 * 1_000_000 / RATE as i64;
            p.came = p.made + 1000 + (seq as i64 * 7919) % 3000;
            tx.push(p).ok().unwrap();
            seq += 1;
        }
        play.fill(&mut out, now, 0);
        all.extend(out.as_chunks::<2>().0.iter().map(|f| f[0]));
    }
    assert_eq!(shared.glitches.load(Relaxed), 0);
    all
}

/// What is left of these samples, as a share, when the tone nearest to this pitch is taken out.
fn rest(x: &[f32], hz: f64) -> f64 {
    let (mut s, mut c, mut all, mut ss, mut cc, mut sc) = (0., 0., 0., 0., 0., 0.);
    for (i, v) in x.iter().enumerate() {
        let (a, b) = (i as f64 * hz * TAU / RATE as f64).sin_cos();
        let v = *v as f64;
        (s, c, all) = (s + v * a, c + v * b, all + v * v);
        (ss, cc, sc) = (ss + a * a, cc + b * b, sc + a * b);
    }
    let d = ss * cc - sc * sc;
    let (p, q) = ((s * cc - c * sc) / d, (c * ss - s * sc) / d);
    (all - p * s - q * c).max(1e-14) / all
}

/// How loud all that is not this tone is, in dB below the tone, in the worst tenth of a second.
/// The tone itself may be a hair off, as the sound plays a little faster or slower.
fn dirt(x: &[f32], hz: f64) -> f64 {
    let worst = x.as_chunks::<4800>().0.iter().map(|x| {
        // Coarse first, then closer and closer.
        let (mut at, mut step) = (hz, hz * 0.0005);
        for _ in 0..12 {
            let near = (-6..=6).map(|i| at + i as f64 * step);
            at = near.min_by(|a, b| rest(x, *a).total_cmp(&rest(x, *b))).unwrap();
            step /= 4.;
        }
        10. * rest(x, at).log10()
    });
    worst.fold(-200., f64::max)
}

/// Hi-Fi is to be the original, also where music is loudest and highest.
#[test]
fn what_comes_out_is_what_went_in() {
    for (hz, loud, least) in [(1000., 1., -75.), (16_000., 0.5, -52.)] {
        let x = through(preset("hifi").unwrap().tuning, 12, &|i| {
            ((i as f64 * hz * TAU / RATE as f64).sin() * loud) as f32
        });
        let x = &x[10 * RATE as usize..];
        let peak = x.iter().fold(0f32, |a, v| a.max(v.abs()));
        assert!((peak - loud as f32).abs() < 0.003, "{hz} Hz: {peak} of {loud}");
        assert!(dirt(x, hz) < least, "{hz} Hz: {:.1} dB", dirt(x, hz));
    }
}
