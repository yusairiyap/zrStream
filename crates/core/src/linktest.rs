//! The connection test: packets like those of real sound go both ways for a few seconds. What
//! arrived, and when, is then played back against every preset, so each gets its own verdict.

use crate::aim::Aim;
use crate::model::{Codec, Preset, Tuning};
use serde::Serialize;

/// How often a test packet goes out.
pub const EVERY_US: u32 = 5000;
pub const SIZE: u16 = 260;
/// Speakers and microphones add about this much, in ms.
pub const DEVICES_MS: f32 = 14.;
/// And a phone this much more on the way that has its own sound effects.
pub const EFFECTS_MS: f32 = 80.;

/// Test packets that went one way.
#[derive(Clone, Debug, Default)]
pub struct Trace {
    pub sent: u32,
    /// Number, and microseconds above the fastest.
    pub got: Vec<(u32, i64)>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Measured {
    pub loss: f32,
    /// How late the middle one, 95 of 100 and the last one were, in ms.
    pub middle: f32,
    pub most: f32,
    pub worst: f32,
    /// For a picture: the latest of each small piece of time, in ms. Below 0 is a lost one.
    pub line: Vec<f32>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Verdict {
    pub preset: String,
    pub name: String,
    /// 0 to 100: how sure it is that nothing is heard of the network.
    pub score: u32,
    pub delay_ms: f32,
    /// Dropouts in a minute.
    pub dropouts: f32,
}

impl Trace {
    /// From arrival times on our clock and send times on theirs.
    pub fn new(sent: u32, raw: &[(u32, i64)]) -> Self {
        let least = raw.iter().map(|r| r.1).min().unwrap_or(0);
        Self { sent: sent.max(raw.len() as u32), got: raw.iter().map(|r| (r.0, r.1 - least)).collect() }
    }

    pub fn measure(&self) -> Measured {
        if self.got.is_empty() {
            return Measured { loss: 100., ..Default::default() };
        }
        let mut late: Vec<i64> = self.got.iter().map(|g| g.1).collect();
        late.sort_unstable();
        let at = |share: f32| late[((late.len() - 1) as f32 * share) as usize] as f32 / 1000.;
        const POINTS: usize = 120;
        let mut line = vec![-1f32; POINTS];
        for (n, us) in &self.got {
            let i = (*n as usize * POINTS / self.sent.max(1) as usize).min(POINTS - 1);
            line[i] = line[i].max(*us as f32 / 1000.);
        }
        Measured {
            loss: 100. * (1. - self.got.len() as f32 / self.sent.max(1) as f32),
            middle: at(0.5),
            most: at(0.95),
            worst: at(1.),
            line,
        }
    }

    /// Play the trace back with a preset's buffer. `rtt` decides whether asking again helps.
    pub fn judge(&self, id: &str, name: &str, t: &Tuning, rtt_us: i64) -> Verdict {
        let mut when: Vec<Option<i64>> = vec![None; self.sent as usize];
        for (n, us) in &self.got {
            if let Some(w) = when.get_mut(*n as usize) {
                *w = Some(*us);
            }
        }
        let every = EVERY_US as i64;
        let mut aim = Aim::new();
        aim.share(t.on_time as f64 / 1000.);
        let floor = t.buffer_ms as i64 * 1000;
        let (mut holes, mut hole, mut hold_sum, mut counted) = (0u32, 0u32, 0i64, 0i64);
        // The first bit is for learning, as with real sound.
        let learn = (1_000_000 / every) as usize;
        for (n, w) in when.iter().enumerate() {
            let now = (n as i64 + 1) * every;
            let hold = if t.auto_buffer {
                aim.need().max(floor).min((t.max_ms as i64 * 1000).max(floor))
            } else {
                floor
            };
            if let Some(us) = w {
                aim.observe(*us, now + us);
            }
            if n < learn {
                continue;
            }
            hold_sum += hold;
            counted += 1;
            let in_time = |us: i64| us <= hold;
            let copy = |k: usize| {
                let ahead = k as i64 * t.frame_us();
                let m = n + (ahead / every).max(1) as usize;
                when.get(m).copied().flatten().is_some_and(|us| in_time(us + ahead))
            };
            // The first later one that arrives shows that this one is missing, or very late.
            let noticed = |n: usize| {
                let later = when.iter().skip(n + 1).take(120).zip(1i64..);
                later.filter_map(|(w, i)| w.map(|us| i * every + us)).min()
            };
            let fine = w.is_some_and(in_time)
                || (1..=t.copies as usize).any(copy)
                || (t.resend && noticed(n).is_some_and(|at| in_time(at + rtt_us * 3 / 2)));
            // A long hole is worse than a short one: it counts again every 100 ms.
            hole = if fine { 0 } else { hole + 1 };
            if hole % (100_000 / EVERY_US) == 1 {
                holes += 1;
            }
        }
        let minutes = (counted * every) as f32 / 60e6;
        let dropouts = if counted > 0 { holes as f32 / minutes } else { 999. };
        let codec_ms = if t.codec == Codec::Opus { 2.5 } else { 0. };
        let frame_ms = t.frame_us() as f32 / 1000.;
        let devices_ms = DEVICES_MS + if t.fast_path { 0. } else { EFFECTS_MS };
        let hold_ms = hold_sum as f32 / counted.max(1) as f32 / 1000.;
        // One dropout in a few seconds may well be the only one for long, so it counts as if the
        // test took at least this long.
        let score = 100. * (-(holes as f32 / minutes.max(0.25)) / 12.).exp();
        let score = if counted > 0 { score } else { 0. };
        Verdict {
            preset: id.into(),
            name: name.into(),
            score: score.round() as u32,
            delay_ms: hold_ms + frame_ms + codec_ms + devices_ms + rtt_us as f32 / 2000.,
            dropouts,
        }
    }
}

/// The quickest of those that hold, or the steadiest when none does. `both` directions count.
pub fn best(all: &[Verdict]) -> Option<&Verdict> {
    let holds = |v: &&Verdict| v.score >= 90;
    all.iter()
        .filter(holds)
        .min_by(|a, b| a.delay_ms.total_cmp(&b.delay_ms))
        .or(all.iter().max_by(|a, b| a.score.cmp(&b.score).then(b.delay_ms.total_cmp(&a.delay_ms))))
}

pub fn all_of(own: &[crate::store::Own]) -> Vec<(String, String, Tuning)> {
    let builtin = |p: &Preset| (p.id.to_owned(), p.name.to_owned(), p.tuning);
    let own = own.iter().map(|o| (o.id.clone(), o.name.clone(), o.tuning.sane()));
    crate::model::PRESETS.iter().map(builtin).chain(own).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn judge(raw: &[(u32, i64)], sent: u32) -> Vec<Verdict> {
        let t = Trace::new(sent, raw);
        all_of(&[]).iter().map(|(id, name, tuning)| t.judge(id, name, tuning, 4000)).collect()
    }

    fn of<'a>(all: &'a [Verdict], id: &str) -> &'a Verdict {
        all.iter().find(|v| v.preset == id).unwrap()
    }

    #[test]
    fn a_good_network_suits_games_and_a_bad_one_does_not() {
        let good: Vec<_> = (0..2000).map(|n| (n, 500 + (n as i64 * 7919) % 900)).collect();
        let v = judge(&good, 2000);
        assert_eq!(best(&v).unwrap().preset, "game", "{v:#?}");
        assert!(of(&v, "game").delay_ms < 25.);

        // Every second a burst of 90 ms, and one in fifty is gone.
        let bad: Vec<_> = (0..2000u32)
            .filter(|n| n % 50 != 7)
            .map(|n| (n, if n % 200 < 18 { 90_000 - (n % 200) as i64 * 5000 } else { 1000 }))
            .collect();
        let v = judge(&bad, 2000);
        assert!(of(&v, "game").score < 50, "{v:#?}");
        assert!(of(&v, "solid").score >= 95, "{v:#?}");
        let m = Trace::new(2000, &bad).measure();
        assert!((m.loss - 2.).abs() < 0.1 && m.worst > 80.);
    }

    #[test]
    fn a_few_lost_together_are_asked_for_again() {
        let raw: Vec<_> = (0..2000u32).filter(|n| !(1000..1004).contains(n)).map(|n| (n, 1000)).collect();
        let v = judge(&raw, 2000);
        assert_eq!(of(&v, "solid").score, 100, "{v:#?}");
        assert_eq!(of(&v, "hifi").score, 100, "{v:#?}");
        assert!(of(&v, "game").score < 100);
    }

    #[test]
    fn one_dropout_in_a_short_test_is_no_disaster() {
        // Nothing for 300 ms, once in five seconds.
        let raw: Vec<_> = (0..1000u32).map(|n| (n, if n == 600 { 300_000 } else { 1000 })).collect();
        let v = judge(&raw, 1000);
        assert!((60..90).contains(&of(&v, "game").score), "{v:#?}");
        assert_eq!(best(&v).unwrap().score, 100, "{v:#?}");
    }

    #[test]
    fn nothing_arriving_is_the_worst() {
        let v = judge(&[], 1000);
        assert!(v.iter().all(|v| v.score == 0));
    }
}
