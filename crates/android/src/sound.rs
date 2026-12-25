//! AAudio: the phone's quickest way to its speaker and from its microphone.

use anyhow::{Context, Result, bail};
use ndk::audio::{
    AudioCallbackResult, AudioContentType, AudioDirection, AudioFormat, AudioInputPreset,
    AudioPerformanceMode, AudioSharingMode, AudioStream, AudioStreamBuilder, AudioUsage, Clockid,
};
use serde_json::Value;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use zrstream_core::host::{Device, Devices, MakeListen, MakeRender, Running};

struct Open {
    stream: AudioStream,
    lost: Arc<AtomicBool>,
}

// SAFETY: AAudio streams may be used from any thread, as long as not from two at once, and only
// this owner calls it after it was opened. The sound thread has its own reference.
unsafe impl Send for Open {}

impl Running for Open {
    fn lost(&self) -> bool {
        self.lost.load(Relaxed)
    }

    fn holes(&self) -> u64 {
        self.stream.x_run_count().max(0) as u64
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        let _ = self.stream.request_stop();
    }
}

pub fn devices(v: &Value) -> Devices {
    let list = |k: &str| {
        let all = v[k].as_array().map(Vec::as_slice).unwrap_or_default();
        all.iter()
            .map(|d| Device {
                id: d["id"].as_str().unwrap_or_default().into(),
                name: d["name"].as_str().unwrap_or_default().into(),
                default: false,
                cable: false,
            })
            .collect()
    };
    Devices { speakers: list("speakers"), microphones: list("microphones") }
}

fn now_ns() -> i64 {
    let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: only writes to `t`.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut t) };
    (t.tv_sec as u64 * 1_000_000_000 + t.tv_nsec as u64) as i64
}

/// Phones refuse some wishes, so ask for less each time.
fn open(tries: &[AudioStreamBuilderFn], lost: &Arc<AtomicBool>) -> Result<Open> {
    let mut last = None;
    for t in tries {
        let flag = lost.clone();
        let b = t()?.error_callback(Box::new(move |_, _| flag.store(true, Relaxed)));
        match b.open_stream().and_then(|s| s.request_start().map(|()| s)) {
            Ok(stream) => return Ok(Open { stream, lost: lost.clone() }),
            Err(e) => last = Some(e),
        }
    }
    match last {
        Some(e) => bail!("Android does not open it: {e}"),
        None => bail!("nothing to try"),
    }
}

type AudioStreamBuilderFn<'a> = &'a dyn Fn() -> Result<AudioStreamBuilder>;

fn base(
    direction: AudioDirection,
    device: Option<&str>,
    fast: bool,
    share: bool,
) -> Result<AudioStreamBuilder> {
    // Not the one that saves power: it has the phone's effects as well, but holds back far more.
    let mode = if fast { AudioPerformanceMode::LowLatency } else { AudioPerformanceMode::None };
    let b = AudioStreamBuilder::new()
        .context("AAudio")?
        .direction(direction)
        .format(AudioFormat::PCM_Float)
        .sample_rate(48_000)
        .performance_mode(mode)
        .sharing_mode(if share { AudioSharingMode::Shared } else { AudioSharingMode::Exclusive });
    Ok(match device.and_then(|d| d.parse().ok()) {
        Some(id) => b.device_id(id),
        None => b,
    })
}

/// How far the speaker is behind what was given to it, and more room when it runs dry.
struct Pace {
    delay_us: i64,
    round: u32,
    dry: i32,
}

impl Pace {
    fn look(&mut self, s: &AudioStream) {
        self.round = self.round.wrapping_add(1);
        if !self.round.is_multiple_of(16) {
            return;
        }
        if let Ok(t) = s.timestamp(Clockid::Monotonic) {
            let ahead = (s.frames_written() - t.frame_position) * 1_000_000 / 48_000;
            let us = ahead - (now_ns() - t.time_nanoseconds) / 1000;
            if (0..500_000).contains(&us) {
                self.delay_us += (us - self.delay_us) / 4;
            }
        }
        // It starts with very little. When that was not enough it takes a good deal more, as each
        // time is heard, and quiet music does not hide it.
        let dry = s.x_run_count();
        if dry > self.dry {
            let more = s.frames_per_burst().max(240);
            let _ = s.set_buffer_size_in_frames((s.buffer_size_in_frames() + more).max(576));
            self.dry = dry;
        }
    }
}

pub fn speaker(device: Option<&str>, fast: bool, make: MakeRender) -> Result<Box<dyn Running>> {
    // One render for all tries: only the stream that opens in the end calls it.
    let render = Arc::new(std::sync::Mutex::new(make(48_000)?));
    let lost = Arc::new(AtomicBool::new(false));
    let with = |device: Option<&str>, fast: bool, share: bool| -> Result<AudioStreamBuilder> {
        let render = render.clone();
        let mut pace = Pace { delay_us: 20_000, round: 0, dry: 0 };
        Ok(base(AudioDirection::Output, device, fast, share)?
            .channel_count(2)
            .usage(AudioUsage::Media)
            .content_type(AudioContentType::Music)
            .data_callback(Box::new(move |s, to, frames| {
                // SAFETY: AAudio gives room for this many frames of two floats.
                let to = unsafe { std::slice::from_raw_parts_mut(to.cast::<f32>(), frames as usize * 2) };
                pace.look(s);
                match render.try_lock() {
                    Ok(mut r) => r(to, pace.delay_us),
                    Err(_) => to.fill(0.),
                }
                AudioCallbackResult::Continue
            })))
    };
    let s = open(
        &[
            &|| with(device, fast, !fast),
            &|| with(device, fast, true),
            // The chosen one may be unplugged.
            &|| with(None, fast, true),
        ],
        &lost,
    )?;
    // At least 6 ms: every time that this is too little is heard. The way other apps play, with the
    // phone's effects, comes with a size that suits it.
    if fast {
        let burst = s.stream.frames_per_burst().max(48);
        let _ = s.stream.set_buffer_size_in_frames(burst * ((287 + burst) / burst).max(2));
    }
    Ok(Box::new(s))
}

pub fn microphone(
    device: Option<&str>,
    fast: bool,
    echo: bool,
    make: MakeListen,
) -> Result<Box<dyn Running>> {
    let listen = Arc::new(std::sync::Mutex::new(make(48_000)));
    let lost = Arc::new(AtomicBool::new(false));
    let with = |device: Option<&str>, preset: AudioInputPreset, share: bool| -> Result<AudioStreamBuilder> {
        let listen = listen.clone();
        let mut two = vec![0f32; 4096];
        Ok(base(AudioDirection::Input, device, fast, share)?
            .channel_count(1)
            .input_preset(preset)
            .data_callback(Box::new(move |_, from, frames| {
                // SAFETY: AAudio gives this many mono floats.
                let one = unsafe { std::slice::from_raw_parts(from.cast::<f32>(), frames as usize) };
                for part in one.chunks(two.len() / 2) {
                    let to = &mut two[..part.len() * 2];
                    for (t, v) in to.as_chunks_mut::<2>().0.iter_mut().zip(part) {
                        t.fill(*v);
                    }
                    if let Ok(mut l) = listen.try_lock() {
                        l(to);
                    }
                }
                AudioCallbackResult::Continue
            })))
    };
    let best = if echo { AudioInputPreset::VoiceCommunication } else { AudioInputPreset::VoicePerformance };
    let s = open(
        &[&|| with(device, best, echo || !fast), &|| with(device, best, true), &|| {
            with(None, AudioInputPreset::VoiceRecognition, true)
        }],
        &lost,
    )?;
    Ok(Box::new(s))
}
