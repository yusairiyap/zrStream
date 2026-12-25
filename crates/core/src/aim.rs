//! How long sound has to be held back so that nearly every packet is in time.
//!
//! A packet's *transit* is when it arrived here minus when it was made there. The clocks differ,
//! so the number itself means nothing, but the fastest transit of the last seconds is the floor,
//! and how far the others are above it is the jitter to be covered.

const STEP_US: i64 = 500;
const STEPS: usize = 1200;
/// The floor is the least of this many half seconds.
const FLOORS: usize = 24;
const FLOOR_US: i64 = 500_000;
/// Old packets count for less and less. Who wants nearly all of them in time also wants it to
/// remember for longer: Wi-Fi hiccups come back every now and then.
const FADE_US: f64 = 8_000_000.;
const LONG_US: f64 = 12_000_000.;
/// Nothing is known at first, so be careful, and less so as time goes by.
const CAREFUL_US: i64 = 15_000;
const LEARNT_US: i64 = 3_000_000;

pub struct Aim {
    floors: [i64; FLOORS],
    floor_at: i64,
    floor: i64,
    late: Box<[f64; STEPS]>,
    all: f64,
    weight: f64,
    seen_at: i64,
    first_at: i64,
    /// Kept up to date by `observe`, so asking is cheap.
    need: i64,
    share: f64,
    jitter: f64,
    last: i64,
}

impl Aim {
    pub fn new() -> Self {
        Self {
            floors: [i64::MAX; FLOORS],
            floor_at: 0,
            floor: 0,
            late: Box::new([0.; STEPS]),
            all: 0.,
            weight: 1.,
            seen_at: 0,
            first_at: 0,
            need: 0,
            share: 0.995,
            jitter: 0.,
            last: 0,
        }
    }

    pub fn clear(&mut self) {
        let share = self.share;
        self.floors.fill(i64::MAX);
        self.late.fill(0.);
        (self.floor_at, self.floor, self.all, self.weight) = (0, 0, 0., 1.);
        (self.seen_at, self.need, self.jitter, self.last) = (0, 0, 0., 0);
        self.share = share;
        self.first_at = 0;
    }

    /// The share of packets to be in time, 0 to 1.
    pub fn share(&mut self, share: f64) {
        self.share = share;
    }

    pub fn known(&self) -> bool {
        self.seen_at != 0
    }

    pub fn observe(&mut self, transit: i64, now: i64) {
        let slot = now.div_euclid(FLOOR_US);
        if self.floor_at == 0 {
            self.floor_at = slot;
        }
        // Empty the half seconds that went by.
        for _ in 0..(slot - self.floor_at).clamp(0, FLOORS as i64) {
            self.floor_at += 1;
            self.floors[self.floor_at.rem_euclid(FLOORS as i64) as usize] = i64::MAX;
        }
        self.floor_at = self.floor_at.max(slot);
        let f = &mut self.floors[slot.rem_euclid(FLOORS as i64) as usize];
        *f = transit.min(*f);
        self.floor = *self.floors.iter().min().unwrap_or(&transit);

        if self.first_at == 0 {
            self.first_at = now;
        }
        if self.known() {
            let fade = if self.share >= 0.995 { LONG_US } else { FADE_US };
            self.weight *= ((now - self.seen_at).max(0) as f64 / fade).exp();
            self.jitter += ((transit - self.last).abs() as f64 - self.jitter) / 16.;
        }
        (self.last, self.seen_at) = (transit, now);
        if self.weight > 1e9 {
            self.late.iter_mut().for_each(|l| *l /= self.weight);
            self.all /= self.weight;
            self.weight = 1.;
        }
        let step = ((transit - self.floor) / STEP_US).clamp(0, STEPS as i64 - 1) as usize;
        self.late[step] += self.weight;
        self.all += self.weight;

        let mut left = self.all * (1. - self.share);
        let mut i = STEPS - 1;
        while i > 0 && self.late[i] <= left {
            left -= self.late[i];
            i -= 1;
        }
        let left = (LEARNT_US - (now - self.first_at)).max(0);
        self.need = (i as i64 + 1) * STEP_US + CAREFUL_US * left / LEARNT_US;
    }

    /// The fastest transit.
    pub fn floor(&self) -> i64 {
        self.floor
    }

    /// What to add to it.
    pub fn need(&self) -> i64 {
        self.need
    }

    /// How much one packet differs from the next, on average.
    pub fn jitter(&self) -> i64 {
        self.jitter as i64
    }
}

impl Default for Aim {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_covers_the_usual_and_forgets_a_burst() {
        let mut a = Aim::new();
        a.share(0.99);
        let mut now = 1_000_000;
        let mut go = |a: &mut Aim, n: i64, f: &dyn Fn(i64) -> i64| {
            for i in 0..n {
                now += 5000;
                a.observe(-77_000_000 + f(i), now);
            }
        };
        go(&mut a, 2000, &|i| 1000 + (i % 10) * 500);
        assert_eq!(a.floor(), -76_999_000);
        assert_eq!(a.need(), 5000);
        go(&mut a, 40, &|_| 60_000);
        assert!(a.need() > 55_000);
        go(&mut a, 12_000, &|i| 1000 + (i % 10) * 500);
        assert_eq!(a.need(), 5000);
    }
}
