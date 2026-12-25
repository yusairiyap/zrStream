//! A device that is not there, to try the app with:
//! `cargo run -p zrstream-core --features demo --example pretend -- "Pixel 10" phone 192.168.1.20 play`
//!
//! The last two are who to call (or `-`) and what for: `play`, `mic`, `hear`, `headset` or `none`.
//! It says what it does, for tools/phone-test.sh. `mic` or `system` typed into it asks for
//! a microphone, or for what the other one plays.

use std::sync::Arc;
use std::time::Duration;
use zrstream_core::demo::Demo;
use zrstream_core::engine::{Command, Engine};
use zrstream_core::model::{Kind, Source, Way};

fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let get = |i: usize, d: &str| a.get(i).cloned().unwrap_or(d.into());
    let kind = match get(1, "phone").as_str() {
        "pc" => Kind::Pc,
        "tablet" => Kind::Tablet,
        _ => Kind::Phone,
    };
    let name = get(0, "Pretend phone");
    let dir = std::env::temp_dir().join(format!("zrstream-pretend-{}", name.replace(' ', "-")));
    let os = if kind == Kind::Pc { "Windows" } else { "Android 16" };
    let e = Engine::start(&dir, Arc::new(Demo { name, kind, os: os.into() }))?;
    // Nobody is there to be asked.
    let (system, mic) = (Some(Source::System), Some(Source::Mic));
    let way = match get(3, "none").as_str() {
        "play" => Way { give: None, take: system },
        "mic" => Way { give: mic, take: None },
        "hear" => Way { give: system, take: None },
        "headset" => Way { give: mic, take: system },
        _ => Way::default(),
    };
    if let Some(at) = a.get(2).filter(|a| *a != "-") {
        e.send(Command::Open { at: at.clone(), way });
    }
    println!("link {}", e.snapshot().me.link);
    let typed = e.clone();
    std::thread::spawn(move || {
        for line in std::io::stdin().lines().map_while(Result::ok) {
            let way = match line.as_str() {
                "mic" => Way { give: system, take: mic },
                "system" => Way { give: None, take: system },
                _ => continue,
            };
            for l in typed.snapshot().links {
                typed.send(Command::Way { peer: l.peer, way });
            }
        }
    });
    let mut last = String::new();
    loop {
        std::thread::sleep(Duration::from_millis(300));
        let s = e.snapshot();
        let mut now = String::new();
        for l in &s.links {
            for (what, lane) in [("sends to", &l.give), ("hears", &l.take)] {
                let Some(r) = lane.as_ref().map(|l| l.report) else { continue };
                let how = if r.playing && r.delay_ms > 0. { "playing" } else { "waiting" };
                now += &format!("{what} {}: {how}\n", l.name);
            }
            let level = if l.take.is_some() { e.meters(&l.peer, &mut [0.; 24])[0] } else { 0. };
            if level > 0.1 {
                now += "loud\n";
            } else if level > 0.0005 {
                now += "soft\n";
            }
            if let Some(why) = &l.trouble {
                now += &format!("trouble: {why}\n");
            }
        }
        if now != last {
            print!("{now}");
            last = now;
        }
        for q in s.asks {
            e.send(Command::Answer { ask: q.id, yes: true, always: true });
        }
        for n in s.notices {
            println!("{}", n.text);
            e.send(Command::Seen { notice: n.id });
        }
    }
}
