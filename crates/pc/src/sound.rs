//! The computer's speakers and microphones, through cpal.

use anyhow::{Context, Result, anyhow};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, ErrorKind, SampleFormat, Stream, StreamConfig};
use std::net::Ipv4Addr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use zrstream_core::host::{Device, Devices, Ear, Host, MakeListen, MakeRender, Running};
use zrstream_core::model::Kind;
use zrstream_core::wire::MediaKey;

pub struct Computer;

struct Open {
    _stream: Stream,
    /// Windows hands out nothing while nothing plays. Silence of our own keeps it going.
    _silence: Option<Stream>,
    lost: Arc<AtomicBool>,
    /// The device the system had as its own when this was opened, if that is the one we want.
    followed: Option<(bool, String)>,
}

impl Running for Open {
    fn lost(&self) -> bool {
        self.lost.load(Relaxed)
            || self.followed.as_ref().is_some_and(|(speaker, was)| {
                let h = cpal::default_host();
                let now = if *speaker { h.default_output_device() } else { h.default_input_device() };
                now.is_some_and(|d| name(&d) != *was)
            })
    }
}

fn name(d: &cpal::Device) -> String {
    d.description().map(|d| d.name().to_owned()).unwrap_or_default()
}

/// Sound played on these can be used as a microphone by other apps.
pub fn is_cable(name: &str) -> bool {
    let n = name.to_lowercase();
    ["cable", "voicemeeter", "virtual", "null output", "vb-audio"].iter().any(|w| n.contains(w))
}

fn is_monitor(name: &str) -> bool {
    name.starts_with("Monitor of ")
}

fn pick(speaker: bool, wanted: Option<&str>) -> Result<(cpal::Device, bool)> {
    let h = cpal::default_host();
    let what = if speaker { "speaker" } else { "microphone" };
    if let Some(w) = wanted {
        let all: Vec<_> = if speaker { h.output_devices()?.collect() } else { h.input_devices()?.collect() };
        // One that is unplugged is no reason for silence.
        if let Some(d) = all.into_iter().find(|d| name(d) == w) {
            return Ok((d, false));
        }
    }
    let d = if speaker { h.default_output_device() } else { h.default_input_device() };
    Ok((d.with_context(|| format!("This computer has no {what}"))?, true))
}

/// What the computer plays, as something to listen to.
fn monitor(wanted: Option<&str>) -> Result<(cpal::Device, bool)> {
    let (speaker, default) = pick(true, wanted)?;
    if cfg!(windows) {
        return Ok((speaker, default));
    }
    let n = format!("Monitor of {}", name(&speaker));
    let h = cpal::default_host();
    let all: Vec<_> = h.input_devices()?.filter(|d| is_monitor(&name(d))).collect();
    let i = all.iter().position(|d| name(d) == n).unwrap_or(0);
    let d = all.into_iter().nth(i).context("This system does not let apps hear what it plays")?;
    Ok((d, default))
}

fn on_error(lost: &Arc<AtomicBool>) -> impl FnMut(cpal::Error) + Send + 'static {
    let lost = lost.clone();
    // A hiccup, or no permission for a higher priority, is no reason to start over.
    move |e| {
        if !matches!(e.kind(), ErrorKind::Xrun | ErrorKind::RealtimeDenied) {
            lost.store(true, Relaxed);
        }
    }
}

fn config(c: &cpal::SupportedStreamConfig, fast: bool) -> StreamConfig {
    // Windows picks the smallest that works when it is not told. Elsewhere 5 ms is asked for.
    let size =
        if cfg!(windows) || !fast { BufferSize::Default } else { BufferSize::Fixed(c.sample_rate() / 200) };
    StreamConfig { channels: c.channels(), sample_rate: c.sample_rate(), buffer_size: size }
}

fn play(d: &cpal::Device, fast: bool, lost: &Arc<AtomicBool>, make: MakeRender) -> Result<Stream> {
    let c = d.default_output_config()?;
    let ch = c.channels() as usize;
    let mut render = make(c.sample_rate())?;
    let config = config(&c, fast);
    let mut stereo: Vec<f32> = Vec::with_capacity(1 << 15);
    // One place for the formats devices use.
    macro_rules! with {
        ($t:ty, $to:expr) => {
            d.build_output_stream::<$t, _, _>(
                config,
                move |out, i| {
                    let t = i.timestamp();
                    let wait = t.playback.checked_duration_since(t.callback).unwrap_or_default();
                    stereo.resize(out.len() / ch * 2, 0.);
                    render(&mut stereo, wait.as_micros() as i64);
                    for (o, s) in out.chunks_exact_mut(ch).zip(stereo.as_chunks::<2>().0) {
                        if ch == 1 {
                            o[0] = $to((s[0] + s[1]) * 0.5);
                        } else {
                            (o[0], o[1]) = ($to(s[0]), $to(s[1]));
                        }
                    }
                },
                on_error(lost),
                None,
            )
        };
    }
    let s = match c.sample_format() {
        SampleFormat::I16 => with!(i16, |v: f32| (v * 32_767.) as i16),
        SampleFormat::I32 => with!(i32, |v: f32| (v as f64 * 2_147_483_647.) as i32),
        _ => with!(f32, |v: f32| v),
    }?;
    s.play()?;
    Ok(s)
}

fn hear(
    d: &cpal::Device,
    loopback: bool,
    fast: bool,
    lost: &Arc<AtomicBool>,
    make: MakeListen,
) -> Result<Stream> {
    let c = if loopback { d.default_output_config()? } else { d.default_input_config()? };
    let ch = c.channels() as usize;
    let config = config(&c, fast);
    let mut to = make(c.sample_rate());
    let mut stereo: Vec<f32> = Vec::with_capacity(1 << 15);
    macro_rules! with {
        ($t:ty, $from:expr) => {
            d.build_input_stream::<$t, _, _>(
                config,
                move |x, _| {
                    stereo.clear();
                    for f in x.chunks_exact(ch) {
                        stereo.extend([$from(f[0]), $from(f[if ch > 1 { 1 } else { 0 }])]);
                    }
                    to(&stereo);
                },
                on_error(lost),
                None,
            )
        };
    }
    let s = match c.sample_format() {
        SampleFormat::I16 => with!(i16, |v: i16| v as f32 / 32_768.),
        SampleFormat::I32 => with!(i32, |v: i32| (v as f64 / 2_147_483_648.) as f32),
        _ => with!(f32, |v: f32| v),
    }?;
    s.play()?;
    Ok(s)
}

impl Host for Computer {
    fn about(&self) -> (String, Kind, String) {
        let name = std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).ok();
        let name = name.or_else(|| std::fs::read_to_string("/etc/hostname").ok());
        let os = if cfg!(windows) { "Windows" } else { "Linux" };
        (name.map_or("My computer".into(), |n| n.trim().to_owned()), Kind::Pc, os.into())
    }

    fn devices(&self) -> Devices {
        let h = cpal::default_host();
        let list = |all: Vec<cpal::Device>, default: Option<cpal::Device>| {
            let default = default.map(|d| name(&d));
            let device = |n: String| Device {
                default: Some(&n) == default.as_ref(),
                cable: is_cable(&n),
                id: n.clone(),
                name: n,
            };
            let named = all.iter().map(name).filter(|n| !n.is_empty() && !is_monitor(n));
            named.map(device).collect()
        };
        Devices {
            speakers: list(
                h.output_devices().map(|d| d.collect()).unwrap_or_default(),
                h.default_output_device(),
            ),
            microphones: list(
                h.input_devices().map(|d| d.collect()).unwrap_or_default(),
                h.default_input_device(),
            ),
        }
    }

    fn speaker(&self, device: Option<&str>, fast: bool, make: MakeRender) -> Result<Box<dyn Running>> {
        let (d, default) = pick(true, device)?;
        let lost = Arc::new(AtomicBool::new(false));
        let s = play(&d, fast, &lost, make).with_context(|| format!("{} does not open", name(&d)))?;
        let followed = default.then(|| (true, name(&d)));
        Ok(Box::new(Open { _stream: s, _silence: None, lost, followed }))
    }

    fn listen(
        &self,
        ear: Ear,
        device: Option<&str>,
        fast: bool,
        make: MakeListen,
    ) -> Result<Box<dyn Running>> {
        let system = ear == Ear::System;
        let (d, default) = if system { monitor(device)? } else { pick(false, device)? };
        let lost = Arc::new(AtomicBool::new(false));
        let loopback = system && cfg!(windows);
        let silence = if loopback {
            play(&d, fast, &lost, &mut |_| Ok(Box::new(|out, _| out.fill(0.)))).ok()
        } else {
            None
        };
        let s = hear(&d, loopback, fast, &lost, make)
            .map_err(|e| anyhow!("{} cannot be heard: {e:#}", name(&d)))?;
        let followed = default.then(|| (system, name(&pick(system, None).map(|p| p.0).unwrap_or(d))));
        Ok(Box::new(Open { _stream: s, _silence: silence, lost, followed }))
    }

    fn key(&self, key: MediaKey) {
        #[cfg(windows)]
        crate::win::press(key);
        #[cfg(not(windows))]
        let _ = key;
    }

    fn gateways(&self) -> Vec<Ipv4Addr> {
        #[cfg(windows)]
        return crate::win::gateways();
        #[cfg(not(windows))]
        std::fs::read_to_string("/proc/net/route")
            .unwrap_or_default()
            .lines()
            .skip(1)
            .filter_map(|l| {
                let mut f = l.split_whitespace().skip(1);
                let (to, via) = (f.next()?, f.next()?);
                let via = u32::from_str_radix(via, 16).ok()?;
                (to == "00000000" && via != 0).then(|| Ipv4Addr::from(via.to_le_bytes()))
            })
            .collect()
    }

    fn mute(&self, on: bool) {
        #[cfg(windows)]
        crate::win::mute(on);
        #[cfg(not(windows))]
        let _ = on;
    }
}
