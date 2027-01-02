//! The computer's speakers and microphones, through cpal.

use anyhow::{Context, Result, anyhow};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, ErrorKind, SampleFormat, Stream, StreamConfig};
use std::fs::File;
use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use zrstream_core::host::{Device, Devices, Ear, Host, MakeListen, MakeRender, Running};
use zrstream_core::model::Kind;
use zrstream_core::wire::MediaKey;

pub struct Computer;

/// What all programs play, see apps.rs.
#[cfg(windows)]
struct Programs {
    apps: crate::apps::Apps,
    /// Another speaker is a reason to start again: it may have to be silenced.
    speaker: String,
    /// And so is another rate, see `apps::rate`.
    rate: u32,
}

#[cfg(windows)]
impl Running for Programs {
    fn lost(&self) -> bool {
        self.apps.lost.load(Relaxed)
            || host().default_output_device().is_some_and(|d| name(&d) != self.speaker)
            || crate::apps::rate() != self.rate
    }

    fn holes(&self) -> u64 {
        self.apps.holes.load(Relaxed)
    }
}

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
                let h = host();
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
    let h = host();
    let what = if speaker { "speaker" } else { "microphone" };
    if let Some(w) = wanted {
        let all: Vec<_> = if speaker { h.output_devices()?.collect() } else { h.input_devices()?.collect() };
        // One that is unplugged is no reason for silence.
        if let Some(d) = all.into_iter().find(|d| name(d) == w) {
            return Ok((d, false));
        }
    }
    let d = if speaker { h.default_output_device() } else { h.default_input_device() };
    let d = d.with_context(|| format!("This computer has no {what}"))?;
    Ok((itself(&h, speaker, d), true))
}

/// Asking for its format is what opens a device. Some drivers bring effects that refuse it
/// depending on what the thread did before, so the second try is on one that did nothing yet.
fn opened<T: Send>(ask: impl Fn() -> Result<T, cpal::Error> + Sync) -> Result<T, cpal::Error> {
    ask().or_else(|e| std::thread::scope(|s| s.spawn(&ask).join().unwrap_or(Err(e))))
}

fn host() -> cpal::Host {
    #[cfg(windows)]
    crate::win::com();
    cpal::default_host()
}

/// The device behind Windows' "default one". That one has a way of opening of its own, and that
/// failed on a Realtek driver with THX in it after a pause: "Cannot change thread mode after it is
/// set". We notice ourselves when another one becomes the default, see `lost`.
fn itself(h: &cpal::Host, speaker: bool, default: cpal::Device) -> cpal::Device {
    if !cfg!(windows) {
        return default;
    }
    let Ok(id) = default.id() else { return default };
    let all = h.devices().into_iter().flatten();
    let same = |d: &cpal::Device| d.id().is_ok_and(|i| i == id);
    all.filter(|d| if speaker { d.supports_output() } else { d.supports_input() })
        .find(same)
        .unwrap_or(default)
}

/// Two channels out of as many as a speaker has. The voices of a film are in the third.
fn two(ch: usize, at: impl Fn(usize) -> f32) -> [f32; 2] {
    match ch {
        1 => [at(0); 2],
        4 => [at(0) + 0.5 * at(2), at(1) + 0.5 * at(3)],
        6 | 8 => [0, 1].map(|c| {
            let around: f32 = (4 + c..ch).step_by(2).map(&at).sum();
            at(c) + 0.7 * at(2) + 0.5 * around
        }),
        _ => [at(0), at(1)],
    }
}

/// What the computer plays, as something to listen to.
fn monitor(wanted: Option<&str>) -> Result<(cpal::Device, bool)> {
    let (speaker, default) = pick(true, wanted)?;
    if cfg!(windows) {
        return Ok((speaker, default));
    }
    let n = format!("Monitor of {}", name(&speaker));
    let h = host();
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
    let c = opened(|| d.default_output_config())?;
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
    let c = opened(|| if loopback { d.default_output_config() } else { d.default_input_config() })?;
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
                        stereo.extend(two(ch, |i| $from(f[i])));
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

/// What a small program says, where the system has no call for it.
#[cfg(not(windows))]
fn said(program: &str, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new(program).args(args).output().ok().filter(|o| o.status.success())?;
    String::from_utf8(out.stdout).ok()
}

/// Where recordings go.
pub fn recordings() -> Option<PathBuf> {
    #[cfg(windows)]
    let music = crate::win::music();
    #[cfg(not(windows))]
    let music = std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Music"));
    Some(music?.join("zrStream"))
}

impl Host for Computer {
    fn about(&self) -> (String, Kind, String) {
        let name = std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).ok();
        let name = name.or_else(|| std::fs::read_to_string("/etc/hostname").ok());
        let os = if cfg!(windows) { "Windows" } else { "Linux" };
        (name.map_or("My computer".into(), |n| n.trim().to_owned()), Kind::Pc, os.into())
    }

    #[cfg(windows)]
    fn power(&self) -> zrstream_core::model::Power {
        zrstream_core::model::Power { battery: crate::win::battery(), worn: vec![] }
    }

    fn laptop(&self) -> bool {
        #[cfg(windows)]
        return crate::win::laptop();
        #[cfg(not(windows))]
        std::fs::read_to_string("/sys/class/dmi/id/chassis_type")
            .is_ok_and(|t| matches!(t.trim(), "8" | "9" | "10" | "14" | "30" | "31" | "32"))
    }

    fn devices(&self) -> Devices {
        let h = host();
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

    #[cfg(windows)]
    fn enhanced(&self) -> bool {
        crate::effects::on()
    }

    #[cfg(windows)]
    fn plain(&self, on: bool) -> bool {
        crate::effects::plain(on)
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
        #[cfg(windows)]
        if system && device.is_none() {
            let rate = crate::apps::rate();
            match crate::apps::listen(rate, &mut *make) {
                Ok(apps) => {
                    crate::effects::TAKEN.store(true, Relaxed);
                    let speaker = host().default_output_device().map(|d| name(&d)).unwrap_or_default();
                    return Ok(Box::new(Programs { apps, speaker, rate }));
                }
                // An older Windows. What the speaker plays is nearly the same.
                Err(e) => {
                    crate::effects::TAKEN.store(false, Relaxed);
                    eprintln!("zrstream: {e:#}");
                }
            }
        }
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

    #[cfg(windows)]
    fn blue(&self) -> zrstream_core::blue::Blue {
        crate::blue::look()
    }

    #[cfg(windows)]
    fn blue_door(&self, enter: zrstream_core::host::Enter) {
        crate::blue::door(enter);
    }

    #[cfg(windows)]
    fn blue_call(&self, addr: &str) -> Result<socket2::Socket> {
        crate::blue::call(addr)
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

    fn record(&self, what: &str) -> Result<(File, String)> {
        #[cfg(windows)]
        let now = crate::win::stamp();
        #[cfg(not(windows))]
        let now = said("date", &["+%Y-%m-%d %H.%M.%S"]).context("no date")?;
        let dir = recordings().context("There is no music folder")?;
        let name = format!("{} {what}.wav", now.trim());
        std::fs::create_dir_all(&dir).and_then(|()| File::create_new(dir.join(&name))).map_or_else(
            |e| Err(anyhow!("{} does not take a new file: {e}", dir.display())),
            |f| Ok((f, format!("Music/zrStream/{name}"))),
        )
    }

    fn fetch(&self, url: &str) -> Option<String> {
        #[cfg(windows)]
        return crate::win::fetch(url);
        #[cfg(not(windows))]
        said("curl", &["-fsSL", "-m", "20", "-A", "zrStream", url])
    }

    fn mute(&self, on: bool, stay: bool) -> Result<()> {
        #[cfg(windows)]
        {
            // All of them: with sound effects of its own, such as THX, a computer has a speaker that
            // is not real and passes the sound on to another one. Not a cable, which is no speaker.
            let all: Vec<_> = host().output_devices()?.filter(|d| !is_cable(&name(d))).collect();
            let ids: Vec<_> = all.iter().filter_map(|d| Some(d.id().ok()?.id().to_owned())).collect();
            let refused = crate::quiet::mute(on, stay, &ids);
            if let Some(d) = all.iter().find(|d| d.id().is_ok_and(|i| refused.iter().any(|r| r == i.id()))) {
                return Err(anyhow!("{} does not let itself be muted", name(d)));
            }
        }
        #[cfg(not(windows))]
        let _ = (on, stay);
        Ok(())
    }
}

/// Plays a tone for a while, also when the speaker changes meanwhile. What the programs play is heard
/// without this one, so for trying that it takes a second one: `zrstream --hum`.
pub fn hum(seconds: u64, rate: Option<u32>) -> Result<()> {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(seconds);
    let mut open = None;
    while std::time::Instant::now() < until {
        if open.as_ref().is_none_or(|(_, lost): &(Stream, Arc<AtomicBool>)| lost.load(Relaxed)) {
            drop(open.take());
            let (d, _) = pick(true, None)?;
            let lost = Arc::new(AtomicBool::new(false));
            let mut c = d.default_output_config()?.config();
            c.sample_rate = rate.unwrap_or(c.sample_rate);
            let (ch, mut render, mut two) = (c.channels as usize, tone(c.sample_rate)?, vec![]);
            let play = move |out: &mut [f32], _: &_| {
                two.resize(out.len() / ch * 2, 0.);
                render(&mut two, 0);
                out.chunks_exact_mut(ch).zip(two.as_chunks::<2>().0).for_each(|(o, t)| o.fill(t[0]));
            };
            let s = d.build_output_stream(c, play, on_error(&lost), None)?;
            s.play()?;
            open = Some((s, lost));
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    Ok(())
}

const TONE: f64 = 440.;

fn tone(rate: u32) -> Result<zrstream_core::host::Render> {
    let mut n = 0u32;
    Ok(Box::new(move |out, _| {
        for f in out.as_chunks_mut::<2>().0 {
            *f = [((n as f64 * TONE * std::f64::consts::TAU / rate as f64).sin() * 0.3) as f32; 2];
            n = (n + 1) % rate;
        }
    }))
}

/// Turns the enhancements off and back on while listening, as connecting and disconnecting do.
#[cfg(windows)]
fn try_plain() -> Result<(bool, String)> {
    use std::sync::atomic::AtomicU32;
    use std::time::Duration;
    let switch = || crate::effects::facts().map(|f| f.switch);
    let got = Arc::new(AtomicU32::new(0));
    let listen = || {
        Computer.listen(Ear::System, None, true, &mut |_| {
            let got = got.clone();
            Box::new(move |x| {
                got.fetch_max((x.iter().fold(0f32, |a, v| a.max(v.abs())) * 1000.) as u32, Relaxed);
            })
        })
    };
    let before = switch()?;
    let mut open = listen()?;
    let mut said = format!("Audio enhancements, the switch: {before:?}\n");
    let mut good = true;
    for off in [true, false] {
        let fine = Computer.plain(off);
        let now = switch()?;
        good &= fine && now == if off { Some(false) } else { before };
        // Windows may end what listens when this changes. The engine opens it again, as here.
        std::thread::sleep(Duration::from_millis(1500));
        let lost = open.lost();
        if lost {
            open = listen()?;
        }
        got.store(0, Relaxed);
        std::thread::sleep(Duration::from_millis(900));
        let loud = got.load(Relaxed) as f32 / 1000.;
        good &= loud > 0.05;
        said += &format!("  off: {off}, done: {fine}, now {now:?}, opened again: {lost}, heard {loud}\n");
    }
    Ok((good, said))
}

/// Plays a tone on the speaker and listens to what the computer plays, again and again, as pausing
/// and going on does. `zrstream --try-sound file` writes down how it went: for CI, and for anyone
/// whose computer stays silent. Something else has to play meanwhile, or `--hum`.
pub fn try_out() -> (bool, String) {
    use std::sync::atomic::AtomicU32;
    use std::time::Duration;
    let mut said = format!("{:#?}\n", Computer.devices());
    #[cfg(windows)]
    if let Ok(f) = crate::effects::facts() {
        said += &format!("Audio enhancements on: {}, {f:?}\n", f.on());
    }
    let mut good = true;
    let cable = Computer.devices().microphones.into_iter().find(|d| d.cable).map(|d| d.id);
    for round in 1..=6 {
        // The engine opens things on a new thread each time.
        // Every other time as with "Quiet here while sending": what is heard must stay.
        let quiet = round % 2 == 0;
        let cable = cable.clone().filter(|_| !quiet);
        let t = std::thread::spawn(move || -> Result<Vec<(String, f32, u32, u64)>> {
            Computer.mute(quiet, false)?;
            let speaker = Computer.speaker(None, true, &mut tone)?;
            let its_name = name(&pick(true, None)?.0);
            // How loud it was, how many ms of it came in 900, and how often some was missing.
            let hear = |name: &str, ear: Ear, device: Option<&str>| -> Result<(String, f32, u32, u64)> {
                let got = Arc::new((AtomicU32::new(0), AtomicU32::new(0)));
                let open = Computer.listen(ear, device, true, &mut |rate| {
                    let got = got.clone();
                    Box::new(move |x| {
                        let v = x.iter().fold(0f32, |a, v| a.max(v.abs()));
                        got.0.fetch_max((v * 1000.) as u32, Relaxed);
                        got.1.fetch_add(x.len() as u32 * 500_000 / rate, Relaxed);
                    })
                })?;
                std::thread::sleep(Duration::from_millis(900));
                let holes = open.holes();
                drop(open);
                Ok((name.into(), got.0.load(Relaxed) as f32 / 1000., got.1.load(Relaxed) / 1000, holes))
            };
            let mut all = vec![
                hear("what the programs play", Ear::System, None)?,
                hear("what the speaker plays", Ear::System, Some(&its_name))?,
            ];
            if let Some(c) = cable {
                all.push(hear(&c, Ear::Mic, Some(&c))?);
            }
            drop(speaker);
            Ok(all)
        });
        let r = t.join().unwrap_or_else(|_| Err(anyhow!("it panicked")));
        good &= r.as_ref().is_ok_and(|all| all.iter().all(|a| a.1 > 0.05 && a.3 == 0));
        said += &format!("{round}: {r:?}\n");
        let _ = Computer.mute(false, false);
        std::thread::sleep(Duration::from_millis(200));
    }
    #[cfg(windows)]
    for (what, r) in [("Audio enhancements", try_plain()), ("Quiet", try_quiet())] {
        match r {
            Ok((fine, how)) => {
                good &= fine;
                said += &how;
            }
            Err(e) => {
                good = false;
                said += &format!("{what}: {e:#}\n");
            }
        }
    }
    (good, said + if good { "All good\n" } else { "Something is wrong\n" })
}

/// Whether the tone of `--hum` comes in as it was played, or with ticks that Windows does not tell
/// about. All ways of listening at once, so that they hear the same. `zrstream --try-ticks file`.
#[cfg(windows)]
pub fn try_ticks() -> Result<(bool, String)> {
    use std::sync::Mutex;
    use std::time::Duration;
    use zrstream_core::dsp::ticks;
    use zrstream_core::resample::ToOurs;
    const SECONDS: usize = 6;
    type Heard = Arc<Mutex<(u32, Vec<f32>)>>;
    let into = |to: &Heard, ours: bool| {
        let to = to.clone();
        move |rate: u32| -> zrstream_core::host::Listen {
            let mut turn = ToOurs::new(rate);
            *to.lock().unwrap() = (if ours { 48_000 } else { rate }, vec![]);
            let to = to.clone();
            Box::new(move |x| {
                let to = &mut to.lock().unwrap().1;
                if ours {
                    turn.run(x, |f| to.push(f[0]));
                } else {
                    to.extend(x.as_chunks::<2>().0.iter().map(|f| f[0]));
                }
            })
        }
    };
    let speaker = name(&pick(true, None)?.0);
    let mut all: Vec<(String, Heard, Box<dyn Running>)> = vec![];
    let ours = Heard::default();
    all.push((
        "as zrStream does".into(),
        ours.clone(),
        Computer.listen(Ear::System, None, true, &mut into(&ours, true))?,
    ));
    for rate in [44_100, 48_000, 96_000, 192_000] {
        let heard = Heard::default();
        let apps = crate::apps::listen(rate, &mut into(&heard, false))?;
        let open = Programs { apps, speaker: String::new(), rate };
        all.push((format!("programs at {rate}"), heard, Box::new(open)));
    }
    let heard = Heard::default();
    all.push((
        "the speaker".into(),
        heard.clone(),
        Computer.listen(Ear::System, Some(&speaker), true, &mut into(&heard, false))?,
    ));
    std::thread::sleep(Duration::from_secs(SECONDS as u64));
    let (mut good, mut said) = (true, format!("{speaker} plays {} Hz\n", crate::apps::rate()));
    for (i, (name, heard, open)) in all.into_iter().enumerate() {
        let holes = open.holes();
        drop(open);
        let (rate, x) = &*heard.lock().unwrap();
        // Not the first moment, when it may still open.
        let x = x.get(*rate as usize / 2..).unwrap_or_default();
        let loud = x.iter().fold(0f32, |a, v| a.max(v.abs()));
        let n = |share| ticks(x, TONE, *rate, share).len();
        let worst = ticks(x, TONE, *rate, 0.).iter().fold(0f32, |a, t| a.max(t.1));
        said += &format!(
            "Ticks, {name} ({rate}): {:.1} s, loud {loud:.3}, holes {holes}, over 0.0003: {}, over 0.001: {}, worst {worst}\n",
            x.len() as f32 / *rate as f32,
            n(3e-4),
            n(1e-3),
        );
        good &= i > 0 || loud > 0.1 && n(1e-3) == 0;
    }
    Ok((good, said))
}

/// "Quiet here while sending", with someone who turns the volume all the time. What comes out of
/// the speaker then, if that is a virtual cable, what the other device is told, and whether what is
/// sent has holes.
#[cfg(windows)]
fn try_quiet() -> Result<(bool, String)> {
    use crate::quiet::{level, mute, show, turn};
    use std::sync::atomic::AtomicU32;
    use std::time::{Duration, Instant};
    use zrstream_core::wire::MediaKey;
    let id = pick(true, None)?.0.id()?.id().to_owned();
    // The loudest and the least loud piece that is sent, in millionths.
    let sent = Arc::new([AtomicU32::new(0), AtomicU32::new(u32::MAX)]);
    let _open = Computer.listen(Ear::System, None, true, &mut |_| {
        let sent = sent.clone();
        Box::new(move |x| {
            let v = (x.iter().fold(0f32, |a, v| a.max(v.abs())) * 1e6) as u32;
            sent[0].fetch_max(v, Relaxed);
            sent[1].fetch_min(v, Relaxed);
        })
    })?;
    let look = || (sent[0].swap(0, Relaxed), sent[1].swap(u32::MAX, Relaxed));
    let (tx, mut turns) = tokio::sync::mpsc::unbounded_channel();
    crate::quiet::on_turn(tx);
    let rest = |ms| std::thread::sleep(Duration::from_millis(ms));
    let near = |a: f32, b: f32| (a - b).abs() < 0.01;
    rest(300);
    let before = level(&id)?;
    show(0.5);
    mute(true, false, std::slice::from_ref(&id));
    rest(500);
    look();
    let start = level(&id)?;
    let mut good = near(start.0, 0.5) && start.1;
    let mut said = format!("Speaker before: {before:?}, silent: {start:?}\n");

    let mut heard = 0;
    for key in [MediaKey::Louder; 10].into_iter().chain([MediaKey::Quieter; 5]) {
        Computer.key(key);
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(60) {
            heard += u32::from(!level(&id)?.1);
        }
    }
    let told: Vec<f32> = std::iter::from_fn(|| turns.try_recv().ok()).map(|t| t.to).collect();
    let now = level(&id)?;
    good &= heard == 0 && told.len() == 15 && near(now.0, 0.6);
    said += &format!("With the volume keys: heard {heard} times, told {told:?}, now {now:?}\n");

    let mut waits = vec![];
    for i in 0..40 {
        let start = Instant::now();
        turn(&id, 0.3 + i as f32 / 100.)?;
        while !level(&id)?.1 && start.elapsed() < Duration::from_secs(1) {}
        waits.push(start.elapsed().as_micros() as f32 / 1000.);
        rest(30);
    }
    waits.sort_by(f32::total_cmp);
    let told = std::iter::from_fn(|| turns.try_recv().ok()).last().map(|t| t.to);
    good &= waits[39] < 500. && told.is_some_and(|t| near(t, 0.69));
    said +=
        &format!("With the slider: silent after {} ms, at most {}, told {told:?}\n", waits[20], waits[39]);

    let went = look();
    mute(false, false, &[]);
    rest(300);
    let after = level(&id)?;
    // Left silent, if one wants that, but at its own loudness again.
    mute(true, true, std::slice::from_ref(&id));
    rest(200);
    mute(false, true, &[]);
    let left = level(&id)?;
    turn(&id, before.0)?;
    good &= near(left.0, before.0) && left.1;
    good &= near(after.0, before.0) && after.1 == before.1 && went.1 > 100_000;
    said +=
        &format!("Afterwards: {after:?}, or if it is to stay silent {left:?}\nSent meanwhile: {went:?}\n");
    Ok((good, said))
}
