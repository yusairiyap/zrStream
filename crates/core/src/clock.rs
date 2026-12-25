//! Time in microseconds, and how far the other device's clock is from ours.

use std::sync::LazyLock;
use std::time::Instant;

static START: LazyLock<Instant> = LazyLock::new(Instant::now);

/// Microseconds since the app started, never 0.
pub fn now_us() -> i64 {
    START.elapsed().as_micros() as i64 + 1_000_000
}

/// Four times of one ping tell the round trip and the difference between two clocks. The faster
/// the ping, the less room there is for error, so the fastest of the last few counts.
#[derive(Default)]
pub struct ClockSync {
    last: [Option<(i64, i64)>; 16],
    at: usize,
}

impl ClockSync {
    /// Sent at `t1` here, there at `t2`, back from there at `t3`, here at `t4`.
    pub fn pong(&mut self, t1: i64, t2: i64, t3: i64, t4: i64) {
        let rtt = (t4 - t1) - (t3 - t2);
        if !(0..5_000_000).contains(&rtt) {
            return;
        }
        self.last[self.at] = Some((rtt, ((t2 - t1) + (t3 - t4)) / 2));
        self.at = (self.at + 1) % self.last.len();
    }

    /// Round trip and what to add to our clock to get theirs.
    pub fn best(&self) -> Option<(i64, i64)> {
        self.last.iter().flatten().min().copied()
    }

    /// The usual round trip: the middle one, not the best.
    pub fn rtt(&self) -> Option<i64> {
        let mut all: Vec<i64> = self.last.iter().flatten().map(|l| l.0).collect();
        all.sort_unstable();
        all.get(all.len() / 2).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fastest_ping_tells_the_offset() {
        let mut c = ClockSync::default();
        // Their clock is 5000 ahead. The first ping was held up on its way back.
        c.pong(0, 5100, 5110, 9000);
        c.pong(10_000, 15_100, 15_120, 10_220);
        assert_eq!(c.best(), Some((200, 5000)));
    }
}
