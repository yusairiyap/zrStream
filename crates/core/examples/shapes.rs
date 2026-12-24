//! What the core says to the Android app, from two devices that are really connected. Its tests
//! read this, so run it again after changing a shape:
//! `cargo run -p zrstream-core --features demo --example shapes > android/app/src/test/resources/shapes.json`

use std::sync::Arc;
use std::time::Duration;
use zrstream_core::demo::Demo;
use zrstream_core::engine::{Command, Engine, Snapshot};
use zrstream_core::model::{Kind, PRESETS, Source, Way};

fn device(name: &str, kind: Kind, os: &str) -> anyhow::Result<Arc<Engine>> {
    let dir = std::env::temp_dir().join(format!("zrstream-shapes-{kind:?}-{}", std::process::id()));
    Engine::start_at(&dir, Arc::new(Demo { name: name.into(), kind, os: os.into() }), 42_800)
}

fn until(e: &Engine, f: impl Fn(&Snapshot) -> bool) -> Snapshot {
    loop {
        let s = e.snapshot();
        if f(&s) {
            return s;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn main() -> anyhow::Result<()> {
    let pc = device("Studio PC", Kind::Pc, "Windows 11")?;
    let phone = device("Pixel 10", Kind::Phone, "Android 16")?;
    let way = Way { give: Some(Source::Mic), take: Some(Source::System) };
    phone.send(Command::Open { at: format!("127.0.0.1:{}", pc.snapshot().me.port), way });
    let calling = until(&phone, |s| s.calling.as_ref().is_some_and(|c| c.code.is_some()));
    let asks = until(&pc, |s| !s.asks.is_empty());
    pc.send(Command::Answer { ask: asks.asks[0].id, yes: true, always: false });
    let wants_mic =
        until(&phone, |s| s.links.iter().any(|l| l.take.as_ref().is_some_and(|t| t.report.playing)));
    phone.send(Command::Test { peer: pc.id.clone(), seconds: 5 });
    until(&phone, |s| s.test.as_ref().is_some_and(|t| t.done.is_some()));
    std::thread::sleep(Duration::from_secs(3));
    let config = zrstream_core::store::Config { key: String::new(), ..phone.config() };
    let all = serde_json::json!({
        "presets": PRESETS, "calling": calling, "asks": asks, "first": wants_mic,
        "connected": phone.snapshot(), "config": config, "devices": phone.devices(),
    });
    println!("{}", serde_json::to_string_pretty(&all)?);
    phone.shut();
    pc.shut();
    Ok(())
}
