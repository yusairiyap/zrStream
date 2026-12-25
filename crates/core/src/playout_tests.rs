//! Minutes of network, good and bad, in a moment.

use crate::codec::Encoder;
use crate::dsp::ticks;
use crate::model::{Codec, Tuning, preset};
use crate::playout::{Packet, Playout, Shared, queue};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

struct Dice(u64);
impl Dice {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as f64 / (1u64 << 31) as f64
    }
}

/// What the network does to packet `n`, made at `t`: how long it takes, or lost.
type Net<'a> = &'a mut dyn FnMut(usize, f64, &mut Dice) -> Option<f64>;

struct Heard {
    shared: Arc<Shared>,
    sound: Vec<f32>,
    /// How far behind it played at the end of each second, in ms.
    delay: Vec<f64>,
    /// Glitches by then.
    glitches: Vec<u64>,
}

/// `drift` is how much faster their clock runs, in parts per million.
fn listen(t: Tuning, seconds: usize, drift: f64, block: usize, net: Net) -> Heard {
    listen_in_gulps(t, seconds, drift, (block, 1), net)
}

/// A speaker that asks for several blocks at once, and then for a while for none.
fn listen_in_gulps(t: Tuning, seconds: usize, drift: f64, (block, gulp): (usize, usize), net: Net) -> Heard {
    let shared = Arc::new(Shared::default());
    shared.tune(&t);
    shared.sound.set(&Default::default(), 1., false);
    let (mut tx, rx) = queue();
    let mut play = Playout::new(shared.clone(), rx, 48_000).unwrap();
    let mut enc = Encoder::new(&t).unwrap();
    let mut dice = Dice(7);
    let n = t.frame as usize;
    let far = 3_600_000_000f64;
    let mut on_the_way: Vec<(f64, Packet)> = vec![];
    let mut seq = 0usize;
    let mut h = Heard { shared, sound: vec![], delay: vec![], glitches: vec![] };
    let blocks = seconds * 48_000 / block;
    for b in 0..blocks {
        let now = (b / gulp * gulp * block) as f64 / 0.048;
        // Everything made until now, on our clock.
        while (seq + 1) as f64 * n as f64 / 0.048 / (1. + drift / 1e6) <= now {
            let x: Vec<f32> = (0..n)
                .flat_map(|i| {
                    let t = ((seq * n + i) % 48_000) as f64 / 48_000.;
                    [(t * 440. * std::f64::consts::TAU).sin() as f32 * 0.4; 2]
                })
                .collect();
            let mut p = Packet::new(enc.encode(&x)).unwrap();
            let made = (seq + 1) as f64 * n as f64 / 0.048;
            (p.codec, p.stereo, p.frame, p.seq) = (t.codec, t.stereo, t.frame as u16, seq as u32);
            p.made = (made + far) as i64;
            let sent = made / (1. + drift / 1e6);
            if let Some(ms) = net(seq, sent / 1e6, &mut dice) {
                p.came = (sent + ms * 1000.) as i64;
                on_the_way.push((sent + ms * 1000., p));
            }
            seq += 1;
        }
        on_the_way.sort_by(|a, b| a.0.total_cmp(&b.0));
        while on_the_way.first().is_some_and(|p| p.0 <= now) {
            let _ = tx.push(on_the_way.remove(0).1);
        }
        let mut out = vec![0.; block * 2];
        h.shared.offset.store(far as i64, Relaxed);
        play.fill(&mut out, now as i64, 0);
        h.sound.extend(out.as_chunks::<2>().0.iter().map(|f| f[0]));
        if (b + 1) * block / 48_000 > h.delay.len() {
            h.delay.push(h.shared.delay_us.load(Relaxed) as f64 / 1000.);
            h.glitches.push(h.shared.glitches.load(Relaxed));
        }
    }
    h
}

/// The largest step between two samples that a 440 Hz tone of this loudness does not make.
fn worst_click(x: &[f32]) -> f32 {
    x.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0., f32::max)
}

fn tuning(id: &str) -> Tuning {
    preset(id).unwrap().tuning
}

#[test]
fn a_good_network_is_quick_and_clean() {
    let h = listen(tuning("game"), 30, 0., 96, &mut |_, _, d| Some(1. + d.next()));
    assert_eq!(h.glitches[29], 0);
    assert!(h.delay[29] < 7.5, "{:?}", h.delay);
    let h = listen(tuning("auto"), 30, 0., 240, &mut |_, _, d| Some(1. + 2. * d.next()));
    assert_eq!(h.glitches[29], 0);
    assert!(h.delay[29] < 28., "{:?}", h.delay);
    assert!(worst_click(&h.sound[48_000..]) < 0.05);
}

/// Quiet music does not hide the softest tick, and none of them counts as a dropout. A sample too
/// many or too few would be 0.06 here.
#[test]
fn nothing_ticks() {
    for id in ["hifi", "solid", "auto"] {
        for (drift, speaker) in [(60., (240, 1)), (-60., (96, 1)), (30., (480, 8))] {
            let mut net = |_: usize, _: f64, d: &mut Dice| Some(2. + 12. * d.next() * d.next());
            let h = listen_in_gulps(tuning(id), 20, drift, speaker, &mut net);
            let all = ticks(&h.sound[96_000..], 440., 48_000, 5e-4);
            assert!(all.is_empty(), "{id} with {speaker:?}: {all:?}");
        }
    }
}

/// 200 ppm is worse than any two real devices. Without steering, two minutes would be 24 ms.
#[test]
fn clocks_that_drift_apart_are_not_heard() {
    for drift in [200., -200.] {
        let h = listen(tuning("auto"), 120, drift, 240, &mut |_, _, d| Some(2. + 2. * d.next()));
        assert_eq!(h.glitches[119], 0, "at {drift}");
        // The offset between the clocks moves in this test, so take it out again.
        let at = |s: usize| h.delay[s] + s as f64 * drift / 1000.;
        assert!((at(119) - at(20)).abs() < 3., "{} then {}", at(20), at(119));
        assert!(worst_click(&h.sound[48_000..]) < 0.05);
    }
}

#[test]
fn wifi_with_jitter_is_followed() {
    // Mostly quick, one in twenty up to 25 ms late, never overtaking.
    let mut last = 0f64;
    let mut net = |_: usize, t: f64, d: &mut Dice| {
        let ms = if d.next() < 0.05 { 5. + 20. * d.next() } else { 1. + 2. * d.next() };
        last = (t * 1000. + ms).max(last);
        Some(last - t * 1000.)
    };
    let h = listen(tuning("auto"), 60, 50., 240, &mut net);
    let late = h.glitches[59] - h.glitches[9];
    assert!(late <= 40, "{late} glitches in 50 s: {:?}", h.glitches);
    assert!(h.delay[59] < 45., "{:?}", h.delay);
    let h = listen(tuning("solid"), 60, 50., 960, &mut |_, _, d| Some(1. + 60. * d.next()));
    assert_eq!(h.glitches[59], 0);
}

/// Wi-Fi goes away for 150 ms, as when it looks for other networks.
#[test]
fn after_a_hiccup_the_delay_goes_back() {
    let mut net = |_: usize, t: f64, d: &mut Dice| {
        let hole = 10.0..10.15;
        let wait = if hole.contains(&t) { (hole.end - t) * 1000. } else { 0. };
        Some(wait + 1. + d.next())
    };
    let h = listen(tuning("auto"), 40, 0., 240, &mut net);
    assert!(h.glitches[39] <= 2, "{:?}", h.glitches);
    // It stays careful for a while, as one hiccup is seldom the only one.
    // And it goes back without cutting anything out, which would be heard in quiet music.
    assert!(h.delay[8] < 28. && h.delay[39] < 110., "{:?}", h.delay);
    assert_eq!(h.shared.cuts.load(Relaxed), 0);
}

/// The phone's way with its own effects takes much at once: here 40 ms, in two or four pieces.
#[test]
fn a_speaker_that_gulps_gets_enough() {
    for gulp in [(1920, 1), (960, 2), (480, 4)] {
        let h = listen_in_gulps(tuning("hifi"), 30, 0., gulp, &mut |_, _, d| Some(1. + 30. * d.next()));
        assert_eq!(h.glitches[29], 0, "{gulp:?} {:?}", h.glitches);
        assert!(h.delay[29] < 175., "{gulp:?} {:?}", h.delay);
        let cuts = h.shared.cuts.load(Relaxed);
        assert!(cuts < 5, "{gulp:?} {cuts} cuts");
    }
}

/// Now and then a few packets take 90 ms: too few to count as usual, but each time is heard.
#[test]
fn a_late_packet_is_a_lesson() {
    for (id, most) in [("hifi", 2), ("auto", 6)] {
        let mut last = 0f64;
        let mut net = |_: usize, t: f64, d: &mut Dice| {
            let ms = if t % 7. > 6.99 { 90. } else { 1. + 2. * d.next() };
            last = (t * 1000. + ms).max(last);
            Some(last - t * 1000.)
        };
        let t = Tuning { buffer_ms: 20, ..tuning(id) };
        let h = listen(t, 120, 0., 240, &mut net);
        assert!(h.glitches[119] <= most, "{id} {:?} {:?}", h.glitches, h.delay);
    }
}

#[test]
fn lost_packets_are_covered_without_a_click() {
    for codec in [Codec::Opus, Codec::Pcm16] {
        let t = Tuning { codec, ..tuning("auto") }.sane();
        let h = listen(t, 20, 0., 240, &mut |_, _, d| (d.next() > 0.02).then(|| 1. + d.next()));
        let lost = h.shared.lost.load(Relaxed);
        assert!((20..130).contains(&lost), "{lost}");
        assert!(worst_click(&h.sound[48_000..]) < 0.1, "{codec:?}: {}", worst_click(&h.sound[48_000..]));
    }
}

#[test]
fn a_fixed_buffer_stays_fixed() {
    let t = Tuning { auto_buffer: false, buffer_ms: 100, ..tuning("auto") };
    let h = listen(t, 30, 0., 480, &mut |_, _, d| Some(1. + 30. * d.next()));
    assert_eq!(h.glitches[29], 0);
    assert!((h.delay[29] - 111.).abs() < 4., "{:?}", h.delay);
}

/// The other side stops without a word, and goes on later. For a while there is nothing to skip
/// to, and looking for it once took the sound thread many seconds.
#[test]
fn a_long_hole_ends_when_sound_comes_back() {
    for id in ["auto", "hifi", "solid", "game"] {
        let start = std::time::Instant::now();
        let mut net = |_: usize, t: f64, d: &mut Dice| (!(10.0..13.).contains(&t)).then(|| 1. + d.next());
        let h = listen(tuning(id), 20, 0., 240, &mut net);
        assert!(h.sound[14 * 48_000..].iter().fold(0f32, |a, v| a.max(v.abs())) > 0.3, "{id}");
        assert!(start.elapsed().as_secs() < 5, "{id} took {:?}", start.elapsed());
    }
}

/// The person moves a slider or picks another preset while it plays.
#[test]
fn another_setting_counts_at_once() {
    let shared = Arc::new(Shared::default());
    let with = |ms: u32| Tuning { buffer_ms: ms, max_ms: 400, ..tuning("auto") };
    shared.tune(&with(20));
    shared.sound.set(&Default::default(), 1., false);
    let (mut tx, rx) = queue();
    let mut play = Playout::new(shared.clone(), rx, 48_000).unwrap();
    let mut enc = Encoder::new(&Tuning { codec: Codec::Pcm16, ..with(20) }).unwrap();
    let (mut out, mut all) = ([0.; 480], vec![]);
    let mut held = vec![];
    for i in 0..2400u32 {
        let now = 5_000_000 + i as i64 * 5000;
        match i {
            600 => shared.tune(&with(300)),
            1400 => shared.tune(&with(20)),
            _ => {}
        }
        let tone = |n: u32| ((i * 240 + n) as f32 * 440. * std::f32::consts::TAU / 48_000.).sin() * 0.4;
        let x: Vec<f32> = (0..240).flat_map(|n| [tone(n); 2]).collect();
        let mut p = Packet::new(enc.encode(&x)).unwrap();
        (p.codec, p.seq, p.made, p.came) = (Codec::Pcm16, i, now, now + 1000);
        tx.push(p).ok().unwrap();
        play.fill(&mut out, now + 1500, 0);
        all.extend(out.as_chunks::<2>().0.iter().map(|f| f[0]));
        held.push(shared.held_us.load(Relaxed) / 1000);
    }
    assert!(held[590] < 32, "{}", held[590]);
    // Half a second to be sure the slider rests, and the pause itself.
    assert!((295..320).contains(&held[740]), "{}", held[740]);
    assert!(held[1500] < 40, "{}", held[1500]);
    assert_eq!(shared.glitches.load(Relaxed), 0);
    assert!(worst_click(&all) < 0.06, "{}", worst_click(&all));
}

#[test]
fn silence_is_not_a_glitch() {
    let shared = Arc::new(Shared::default());
    shared.tune(&tuning("auto"));
    let (mut tx, rx) = queue();
    let mut play = Playout::new(shared.clone(), rx, 48_000).unwrap();
    let mut out = [0.; 480];
    let mut send = |seq: u32, now: i64, quiet: bool| {
        let mut p = Packet::new(&[0; 960]).unwrap();
        (p.codec, p.seq, p.made, p.came, p.quiet) = (Codec::Pcm16, seq, now, now + 1000, quiet);
        tx.push(p).ok().unwrap();
    };
    let mut now = 5_000_000;
    let mut seq = 0;
    for _ in 0..3 {
        for i in 0..100 {
            send(seq, now, i == 99);
            seq += 1;
            play.fill(&mut out, now + 1500, 0);
            now += 5000;
        }
        for _ in 0..400 {
            play.fill(&mut out, now + 1500, 0);
            now += 5000;
        }
        assert!(!shared.playing.load(Relaxed));
    }
    assert_eq!(shared.glitches.load(Relaxed), 0);
    assert_eq!(shared.got.load(Relaxed), 300);
}
