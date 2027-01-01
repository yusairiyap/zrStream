//! A device without speakers or microphones: it plays into nothing and hears a made-up tune. For
//! pictures of the app, and for trying it on a computer that has no sound.

use crate::blue::{Blue, Paired, Radio};
use crate::host::{Device, Devices, Ear, Host, MakeListen, MakeRender, Running};
use crate::model::{Battery, Kind, Power, Worn};
use anyhow::Result;
use std::f32::consts::TAU;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub struct Demo {
    pub name: String,
    pub kind: Kind,
    pub os: String,
}

struct Beat(Arc<AtomicBool>, Option<JoinHandle<()>>);

impl Running for Beat {}

impl Drop for Beat {
    fn drop(&mut self) {
        self.0.store(true, Relaxed);
        if let Some(t) = self.1.take() {
            let _ = t.join();
        }
    }
}

fn every(ms: u64, mut f: impl FnMut() + Send + 'static) -> Box<dyn Running> {
    let stop = Arc::new(AtomicBool::new(false));
    let s = stop.clone();
    let t = std::thread::spawn(move || {
        let start = Instant::now();
        let mut n = 0;
        while !s.load(Relaxed) {
            n += 1;
            std::thread::sleep(Duration::from_millis(n * ms).saturating_sub(start.elapsed()));
            f();
        }
    });
    Box::new(Beat(stop, Some(t)))
}

/// Four chords, a bass and a hat, at 48 kHz.
fn tune(n: u64) -> f32 {
    let t = n as f32 / 48_000.;
    let (bar, beat) = ((t / 2.) as usize % 4, t * 2. % 1.);
    let chord =
        [[220., 261.6, 329.6], [174.6, 220., 261.6], [196., 246.9, 293.7], [164.8, 196., 246.9f32]][bar];
    let pad: f32 =
        chord.iter().flat_map(|f| (1..7).map(move |h| (t * f * h as f32 * TAU).sin() / (h * h) as f32)).sum();
    let pluck = (t * chord[(t * 4.) as usize % 3] * 4. * TAU).sin() * (-(t * 4. % 1.) * 5.).exp();
    let kick = (t * 55. * TAU + 6. * (-beat * 30.).exp()).sin() * (-beat * 9.).exp();
    let noise = ((n.wrapping_mul(6_364_136_223_846_793_005) >> 40) as f32 / 8_388_608. - 1.)
        * (-((beat + 0.5) % 1.) * 40.).exp();
    pad * 0.09 + pluck * 0.13 + kick * 0.4 + noise * 0.12
}

impl Host for Demo {
    fn about(&self) -> (String, Kind, String) {
        (self.name.clone(), self.kind, self.os.clone())
    }

    fn laptop(&self) -> bool {
        self.kind == Kind::Pc && std::env::var_os("ZRSTREAM_LAPTOP").is_some()
    }

    fn devices(&self) -> Devices {
        let d = |name: &str, default: bool| Device {
            id: name.into(),
            name: name.into(),
            default,
            cable: name.starts_with("CABLE"),
        };
        Devices {
            speakers: vec![d("Speakers (Realtek Audio)", true), d("CABLE Input (VB-Audio)", false)],
            microphones: vec![d("Microphone (Realtek Audio)", true)],
        }
    }

    fn blue(&self) -> Blue {
        let p = |n: u8, name: &str, kind, laptop| Paired {
            addr: format!("5C:F3:70:00:00:{n:02X}"),
            name: name.into(),
            kind,
            laptop,
        };
        let paired = match self.kind {
            Kind::Pc if std::env::var_os("ZRSTREAM_BLUETOOTH").is_none() => return Blue::default(),
            Kind::Pc => vec![p(1, "Galaxy Tab", Kind::Tablet, false), p(2, "Pixel 10", Kind::Phone, false)],
            _ => vec![p(1, "Studio PC", Kind::Pc, false), p(2, "Travel laptop", Kind::Pc, true)],
        };
        Blue { radio: Radio::On, paired }
    }

    fn power(&self) -> Power {
        let battery = |percent, charging| Some(Battery { percent, charging });
        match self.kind {
            Kind::Pc if self.laptop() => Power { battery: battery(71, true), worn: vec![] },
            Kind::Pc => Power::default(),
            _ => Power {
                battery: battery(82, false),
                worn: vec![Worn { name: "Galaxy Buds3 Pro".into(), percent: Some(64) }],
            },
        }
    }

    fn enhanced(&self) -> bool {
        self.kind == Kind::Pc && std::env::var_os("ZRSTREAM_ENHANCED").is_some()
    }

    fn speaker(&self, _: Option<&str>, _: bool, make: MakeRender) -> Result<Box<dyn Running>> {
        let mut render = make(48_000)?;
        let mut b = [0f32; 480];
        Ok(every(5, move || render(&mut b, 9000)))
    }

    fn listen(&self, _: Ear, _: Option<&str>, _: bool, make: MakeListen) -> Result<Box<dyn Running>> {
        let mut to = make(48_000);
        let mut n = 0u64;
        Ok(every(5, move || {
            let b: Vec<f32> = (n..n + 240).flat_map(|i| [tune(i); 2]).collect();
            n += 240;
            to(&b);
        }))
    }

    fn record(&self, what: &str) -> Result<(std::fs::File, String)> {
        let at = std::env::temp_dir().join(format!("zrstream demo {what}.wav"));
        Ok((std::fs::File::create(&at)?, at.display().to_string()))
    }
}
