//! Two whole engines on one computer, with made-up speakers and microphones that keep real time.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use zrstream_core::blue::{Blue, Paired, Radio};
use zrstream_core::engine::{Command, Engine, LinkView, Snapshot};
use zrstream_core::find::Road;
use zrstream_core::host::{Ear, Enter, Host, MakeListen, MakeRender, NeedsYes, Running};
use zrstream_core::model::{Battery, Codec, Kind, Power, Source, Way, Worn};
use zrstream_core::wire::MediaKey;

#[derive(Default)]
struct Room {
    kind: Kind,
    /// The loudest sample that was played lately, times 1000.
    heard: AtomicU32,
    keys: Mutex<Vec<MediaKey>>,
    /// The system has not allowed listening yet.
    shy: AtomicBool,
    /// Nothing plays there yet, though it is listened to.
    silent: AtomicBool,
    /// Neither speaker nor microphone opens.
    broken: AtomicBool,
    /// Those that the system made.
    holes: AtomicU32,
    /// Files that are done.
    recorded: Mutex<Vec<String>>,
    /// The kilobytes a second that go through its Bluetooth. 0 is off.
    blue: AtomicU32,
    /// In percent. 0 is none.
    battery: AtomicU32,
    /// What GitHub would say.
    news: Mutex<Option<String>>,
}

struct Thread(Arc<AtomicBool>, Option<std::thread::JoinHandle<()>>);
impl Running for Thread {}

/// One that says how many holes its system made.
struct Holes(#[allow(dead_code)] Box<dyn Running>, Arc<Room>);
impl Running for Holes {
    fn holes(&self) -> u64 {
        self.1.holes.load(Relaxed).into()
    }
}

impl Drop for Thread {
    fn drop(&mut self) {
        self.0.store(true, Relaxed);
        let _ = self.1.take().unwrap().join();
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
            let at = Duration::from_millis(n * ms);
            std::thread::sleep(at.saturating_sub(start.elapsed()));
            f();
        }
    });
    Box::new(Thread(stop, Some(t)))
}

/// Who can be called over Bluetooth, by name.
static DOORS: Mutex<Option<HashMap<String, Enter>>> = Mutex::new(None);

/// One direction of a Bluetooth line, as quick as its room says at that moment. With a queue in
/// between, as the real one has.
fn through(mut from: TcpStream, mut to: TcpStream, room: Arc<Room>) {
    std::thread::spawn(move || {
        let (tx, rx) = std::sync::mpsc::channel::<Vec<u8>>();
        std::thread::spawn(move || {
            for b in rx {
                let quick = room.blue.load(Relaxed);
                if quick == 0 || to.write_all(&b).is_err() {
                    break;
                }
                std::thread::sleep(Duration::from_micros(b.len() as u64 * 1000 / quick as u64));
            }
            let _ = to.shutdown(Shutdown::Both);
        });
        let mut b = [0; 600];
        while let Ok(n @ 1..) = from.read(&mut b) {
            if tx.send(b[..n].to_vec()).is_err() {
                break;
            }
        }
        let _ = from.shutdown(Shutdown::Both);
    });
}

struct Fake(Arc<Room>, &'static str);

impl Host for Fake {
    fn about(&self) -> (String, Kind, String) {
        (self.1.into(), self.0.kind, "Test".into())
    }
    fn speaker(&self, _: Option<&str>, _: bool, make: MakeRender) -> anyhow::Result<Box<dyn Running>> {
        anyhow::ensure!(!self.0.broken.load(Relaxed), "The speaker does not open");
        let (mut render, room) = (make(48_000)?, self.0.clone());
        let mut b = [0f32; 480];
        let of = room.clone();
        let running = every(5, move || {
            render(&mut b, 10_000);
            let top = b.iter().fold(0f32, |a, v| a.max(v.abs()));
            room.heard.store((top * 1000.) as u32, Relaxed);
        });
        Ok(Box::new(Holes(running, of)))
    }
    fn listen(&self, _: Ear, _: Option<&str>, _: bool, make: MakeListen) -> anyhow::Result<Box<dyn Running>> {
        if self.0.shy.load(Relaxed) {
            return Err(NeedsYes.into());
        }
        anyhow::ensure!(!self.0.broken.load(Relaxed), "The microphone does not open");
        // A device with a rate of its own.
        let mut to = make(44_100);
        let (mut n, room) = (0, self.0.clone());
        Ok(every(10, move || {
            if room.silent.load(Relaxed) {
                return to(&[0.; 882]);
            }
            let b: Vec<f32> = (0..441)
                .flat_map(|i| [((n + i) as f32 * 440. * std::f32::consts::TAU / 44_100.).sin() * 0.5; 2])
                .collect();
            n += 441;
            to(&b);
        }))
    }
    fn blue(&self) -> Blue {
        let doors = DOORS.lock().unwrap();
        let names = doors.iter().flatten().map(|d| d.0.clone()).filter(|n| n != self.1);
        let paired =
            names.map(|n| Paired { addr: n.clone(), name: n, kind: Kind::Pc, laptop: false }).collect();
        Blue { radio: if self.0.blue.load(Relaxed) > 0 { Radio::On } else { Radio::Off }, paired }
    }
    fn blue_door(&self, enter: Enter) {
        DOORS.lock().unwrap().get_or_insert_default().insert(self.1.into(), enter);
    }
    fn blue_call(&self, addr: &str) -> anyhow::Result<socket2::Socket> {
        anyhow::ensure!(self.0.blue.load(Relaxed) > 0, "Bluetooth is off");
        let enter = DOORS.lock().unwrap().as_ref().unwrap().get(addr).cloned().expect("a paired one");
        let l = TcpListener::bind("127.0.0.1:0")?;
        let pair = || -> anyhow::Result<_> { Ok((TcpStream::connect(l.local_addr()?)?, l.accept()?.0)) };
        let ((ours, a), (theirs, b)) = (pair()?, pair()?);
        through(a.try_clone()?, b.try_clone()?, self.0.clone());
        through(b, a, self.0.clone());
        enter(theirs.into(), self.1.into());
        Ok(ours.into())
    }
    fn power(&self) -> Power {
        let percent = self.0.battery.load(Relaxed) as u8;
        if percent == 0 {
            return Power::default();
        }
        let worn = Worn { name: "Earbuds".into(), percent: Some(percent / 2) };
        Power { battery: Some(Battery { percent, charging: false }), worn: vec![worn] }
    }
    fn key(&self, k: MediaKey) {
        self.0.keys.lock().unwrap().push(k);
    }
    fn record(&self, what: &str) -> anyhow::Result<(std::fs::File, String)> {
        let at = std::env::temp_dir().join(format!("zrstream-{}-{what}.wav", std::process::id()));
        Ok((std::fs::File::create(&at)?, at.display().to_string()))
    }
    fn recorded(&self, place: &str) {
        self.0.recorded.lock().unwrap().push(place.into());
    }
    fn fetch(&self, url: &str) -> Option<String> {
        assert!(url.starts_with("https://api.github.com/"));
        self.0.news.lock().unwrap().clone()
    }
}

struct Device {
    e: Arc<Engine>,
    room: Arc<Room>,
    dir: PathBuf,
}

impl Drop for Device {
    fn drop(&mut self) {
        self.e.shut();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn device(name: &'static str, kind: Kind, find: u16) -> Device {
    let dir = std::env::temp_dir().join(format!("zrstream-{name}-{find}-{}", std::process::id()));
    let room = Arc::new(Room { kind, ..Default::default() });
    let e = Engine::start_at(&dir, Arc::new(Fake(room.clone(), name)), find).unwrap();
    Device { e, room, dir }
}

fn wait<T>(what: &str, d: &Device, f: impl Fn(&Snapshot) -> Option<T>) -> T {
    let start = Instant::now();
    loop {
        let s = d.e.snapshot();
        if let Some(t) = f(&s) {
            return t;
        }
        assert!(start.elapsed() < Duration::from_secs(12), "waiting for {what}: {s:#?}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn link(s: &Snapshot) -> Option<LinkView> {
    s.links.first().cloned()
}

fn hears(l: &LinkView) -> bool {
    l.take.as_ref().is_some_and(|t| t.report.playing)
}

fn port(d: &Device) -> String {
    format!("127.0.0.1:{}", d.e.snapshot().me.port)
}

const LISTEN: Way = Way { give: None, take: Some(Source::System) };

#[test]
fn sound_goes_from_pc_to_phone_and_back() {
    let (pc, phone) = (device("pc", Kind::Pc, 41_801), device("phone", Kind::Phone, 41_801));
    phone.e.send(Command::Open { at: port(&pc), way: LISTEN });
    // The first time someone has to say yes, and both see the same code.
    let ask = wait("the question", &pc, |s| s.asks.first().cloned());
    let code = wait("the code", &phone, |s| s.calling.as_ref()?.code.clone());
    assert_eq!(ask.code.as_deref(), Some(&*code));
    pc.e.send(Command::Answer { ask: ask.id, yes: true, always: false });
    let l = wait("sound", &phone, |s| {
        link(s).filter(|l| l.take.as_ref().is_some_and(|t| t.report.delay_ms > 0.))
    });
    assert_eq!((l.name.as_str(), l.inline), ("pc", false));
    std::thread::sleep(Duration::from_secs(2));
    assert!((440..=560).contains(&phone.room.heard.load(Relaxed)), "{:?}", phone.room.heard);
    let l = link(&phone.e.snapshot()).unwrap();
    let r = l.take.unwrap().report;
    assert!(r.delay_ms > 10. && r.delay_ms < 80. && r.glitches < 5, "{r:?}");
    assert!(phone.e.meters(&l.peer, &mut [0.; 24])[0] > 0.3);

    // Loudness and keys from the other side.
    pc.e.send(Command::TheirVolume { peer: phone.e.id.clone(), v: 0.5 });
    wait("volume", &phone, |s| link(s).filter(|l| l.volume == 0.5));
    phone.e.send(Command::Key { peer: pc.e.id.clone(), key: MediaKey::Next });
    // Pause stops it, and going on starts it.
    phone.e.send(Command::Pause { peer: pc.e.id.clone(), on: true });
    wait("silence", &pc, |s| link(s).filter(|l| l.paused && l.give.as_ref().is_some_and(|g| g.kbps < 40.)));
    phone.e.send(Command::Pause { peer: pc.e.id.clone(), on: false });
    wait("sound again", &phone, |s| link(s).filter(|l| hears(l) && !l.paused));
    assert_eq!(*pc.room.keys.lock().unwrap(), [MediaKey::Next]);

    // A new preset reaches the other side while it plays.
    phone.e.edit(|c| c.music = "solid".into());
    wait("the preset", &pc, |s| {
        link(s).filter(|l| l.give.as_ref().is_some_and(|g| g.lane.preset == "solid"))
    });

    // The computer wants the phone's microphone. The phone has a say in that.
    pc.e.send(Command::Way { peer: phone.e.id.clone(), way: Way { give: None, take: Some(Source::Mic) } });
    let ask = wait("a question", &phone, |s| s.asks.first().cloned());
    assert_eq!(ask.source, Some(Source::Mic));
    wait("why nothing happens", &pc, |s| link(s)?.trouble);
    phone.room.shy.store(true, Relaxed);
    phone.e.send(Command::Answer { ask: ask.id, yes: true, always: false });
    std::thread::sleep(Duration::from_millis(200));
    phone.room.shy.store(false, Relaxed);
    phone.e.send(Command::Allowed);
    wait("the microphone, and no reason for silence", &pc, |s| {
        link(s).filter(|l| hears(l) && l.trouble.is_none())
    });

    // Known now, so no question the second time.
    phone.e.send(Command::Disconnect { peer: pc.e.id.clone() });
    wait("the end", &pc, |s| s.links.is_empty().then_some(()));
    phone.e.send(Command::Open { at: port(&pc), way: LISTEN });
    wait("the second time", &phone, link);
    assert!(pc.e.snapshot().asks.is_empty());
}

#[test]
fn a_scanned_code_needs_no_question_and_the_test_has_a_verdict() {
    let (pc, phone) = (device("pc", Kind::Pc, 41_802), device("phone", Kind::Phone, 41_802));
    let me = pc.e.snapshot().me;
    let at = me.link.replace("?h=", "?h=127.0.0.1,");
    phone.e.send(Command::Open { at, way: LISTEN });
    wait("a connection", &phone, link);
    phone.e.send(Command::Test { peer: pc.e.id.clone(), seconds: 3 });
    let t = wait("the verdict", &phone, |s| s.test.as_ref()?.done.clone());
    assert!(t.down.loss < 5. && t.up.loss < 5., "{t:?}");
    assert_eq!(t.presets.len(), 7);
    assert!(t.best.is_some());
}

#[test]
fn one_computer_plays_on_three_phones() {
    let pc = device("pc", Kind::Pc, 41_803);
    let phones = [("a", 41_804), ("b", 41_805), ("c", 41_806)].map(|(n, p)| device(n, Kind::Phone, p));
    for p in &phones {
        let at = pc.e.snapshot().me.link.replace("?h=", "?h=127.0.0.1,");
        p.e.send(Command::Open { at, way: LISTEN });
    }
    for p in &phones {
        wait("sound", p, |s| link(s).filter(hears));
    }
    assert_eq!(pc.e.snapshot().links.len(), 3);
}

#[test]
fn a_broken_connection_comes_back() {
    let phone = device("phone", Kind::Phone, 41_807);
    let mut pc = device("pc", Kind::Pc, 41_808);
    let at = pc.e.snapshot().me.link.replace("?h=", "?h=127.0.0.1,");
    phone.e.send(Command::Open { at, way: LISTEN });
    let l = wait("a connection", &phone, link);
    // The same computer, started again: same key, same port.
    let port = pc.e.snapshot().me.port;
    pc.e.edit(|c| c.port = port);
    let keep = pc.dir.with_extension("kept");
    std::fs::create_dir_all(&keep).unwrap();
    std::fs::copy(pc.dir.join("zrstream.json"), keep.join("zrstream.json")).unwrap();
    pc.e.crash();
    drop(pc);
    wait("noticing", &phone, |s| s.calling.as_ref().map(|_| ()));
    let room = Arc::new(Room { kind: Kind::Pc, ..Default::default() });
    // The old one lets go of its port within a moment.
    std::thread::sleep(Duration::from_millis(1200));
    let e = Engine::start_at(&keep, Arc::new(Fake(room.clone(), "pc")), 41_808).unwrap();
    pc = Device { e, room, dir: keep };
    assert_eq!(pc.e.id, l.peer);
    wait("coming back", &phone, |s| link(s).filter(hears));
}

/// Windows asks about its firewall, and until someone says yes nobody can call the computer.
#[test]
fn connecting_again_while_the_other_says_goodbye_works() {
    let (pc, phone) = (device("pc", Kind::Pc, 41_818), device("phone", Kind::Phone, 41_818));
    let at = pc.e.snapshot().me.link.replace("?h=", "?h=127.0.0.1,");
    let connect = || phone.e.send(Command::Open { at: at.clone(), way: LISTEN });
    connect();
    for i in 0..15 {
        // The goodbye is somewhere on its way by now.
        std::thread::sleep(Duration::from_millis(100));
        wait(&format!("connection {i}"), &pc, |s| link(s).filter(|l| l.give.is_some()));
        wait("the other end", &phone, link);
        pc.e.send(Command::Disconnect { peer: phone.e.id.clone() });
        std::thread::sleep(Duration::from_micros(i * 300));
        connect();
    }
}

#[test]
fn behind_a_firewall_the_computer_calls_back() {
    let (pc, phone) = (device("pc", Kind::Pc, 41_809), device("phone", Kind::Phone, 41_809));
    pc.e.wall();
    let link_text = pc.e.snapshot().me.link;
    // Without the token of a scanned code, someone at the computer has to say yes.
    let (stranger, _) = link_text.split_once("&t=").unwrap();
    phone.e.send(Command::Open { at: stranger.into(), way: LISTEN });
    let ask = wait("the question", &pc, |s| s.asks.first().cloned());
    let code = wait("the code", &phone, |s| s.calling.as_ref()?.code.clone());
    assert_eq!(ask.code.as_deref(), Some(&*code));
    std::thread::sleep(Duration::from_millis(1500));
    assert!(pc.e.snapshot().links.is_empty() && phone.e.snapshot().links.is_empty());
    pc.e.send(Command::Answer { ask: ask.id, yes: false, always: false });
    wait("the no", &phone, |s| s.calling.is_none().then_some(()));
    assert!(phone.e.snapshot().links.is_empty());
    // With it there is no question.
    phone.e.send(Command::Open { at: link_text, way: LISTEN });
    wait("sound", &phone, |s| link(s).filter(hears));
    assert!(pc.e.snapshot().asks.is_empty());
}

#[test]
fn both_calling_at_once_is_one_connection() {
    let (pc, phone) = (device("pc", Kind::Pc, 41_810), device("phone", Kind::Phone, 41_810));
    let at = |d: &Device| d.e.snapshot().me.link.replace("?h=", "?h=127.0.0.1,");
    let (to_pc, to_phone) = (at(&pc), at(&phone));
    for round in 0..12 {
        // One, the other, or both at the very same moment.
        let pause = Duration::from_micros([0, 300, 1000, 3000][round % 4]);
        phone.e.send(Command::Open { at: to_pc.clone(), way: LISTEN });
        std::thread::sleep(pause);
        pc.e.send(Command::Open {
            at: to_phone.clone(),
            way: Way { give: Some(Source::System), take: None },
        });
        std::thread::sleep(Duration::from_millis(500));
        let l = wait("a connection", &phone, |s| link(s).filter(hears));
        wait("it at the other end", &pc, link);
        phone.e.send(Command::Disconnect { peer: l.peer });
        for d in [&pc, &phone] {
            wait("the end", d, |s| (s.links.is_empty() && s.calling.is_none()).then_some(()));
        }
    }
}

#[test]
fn what_does_not_open_is_said_and_tried_again() {
    let (pc, phone) = (device("pc", Kind::Pc, 41_811), device("phone", Kind::Phone, 41_811));
    let at = pc.e.snapshot().me.link.replace("?h=", "?h=127.0.0.1,");
    phone.e.send(Command::Open { at, way: LISTEN });
    wait("sound", &phone, |s| link(s).filter(hears));
    for (broken, why) in [(&pc, "The microphone does not open"), (&phone, "The speaker does not open")] {
        let peer = pc.e.id.clone();
        phone.e.send(Command::Pause { peer: peer.clone(), on: true });
        wait("silence", &phone, |s| link(s).filter(|l| l.paused && !hears(l)));
        broken.room.broken.store(true, Relaxed);
        phone.e.send(Command::Pause { peer, on: false });
        // Both sides know, and nobody has to do anything once it works.
        for d in [&pc, &phone] {
            wait("the reason", d, |s| link(s)?.trouble.filter(|t| t.contains(why)));
        }
        broken.room.broken.store(false, Relaxed);
        wait("sound again", &phone, |s| link(s).filter(|l| hears(l) && l.trouble.is_none()));
        wait("no complaint", &pc, |s| link(s).filter(|l| l.trouble.is_none()));
    }
}

#[test]
fn sound_that_starts_later_is_heard() {
    let (pc, phone) = (device("pc", Kind::Pc, 41_816), device("phone", Kind::Phone, 41_816));
    let at = pc.e.snapshot().me.link.replace("?h=", "?h=127.0.0.1,");
    phone.e.send(Command::Open { at, way: Way { give: Some(Source::Mic), take: Some(Source::System) } });
    wait("sound", &phone, |s| link(s).filter(hears));
    for ms in [200, 700, 1300, 2600] {
        phone.room.silent.store(true, Relaxed);
        let peer = phone.e.id.clone();
        for way in
            [Way { give: None, take: Some(Source::Mic) }, Way { give: None, take: Some(Source::System) }]
        {
            pc.e.send(Command::Way { peer: peer.clone(), way });
            wait("the question", &phone, |s| {
                for a in &s.asks {
                    phone.e.send(Command::Answer { ask: a.id, yes: true, always: true });
                }
                link(s)?.give.filter(|g| Some(g.lane.source) == way.take).map(|_| ())
            });
            std::thread::sleep(Duration::from_millis(300));
        }
        std::thread::sleep(Duration::from_millis(ms));
        phone.room.silent.store(false, Relaxed);
        wait("what plays now", &pc, |_| (pc.room.heard.load(Relaxed) > 300).then_some(()));
    }
}

#[test]
fn going_quiet_here_does_not_interrupt_the_sound() {
    let (pc, phone) = (device("pc", Kind::Pc, 41_812), device("phone", Kind::Phone, 41_812));
    let at = pc.e.snapshot().me.link.replace("?h=", "?h=127.0.0.1,");
    phone.e.send(Command::Open { at, way: LISTEN });
    wait("sound", &phone, |s| link(s).filter(hears));
    // Opening anything again would fail now, and be told.
    pc.room.broken.store(true, Relaxed);
    pc.e.edit(|c| c.mute_here = true);
    std::thread::sleep(Duration::from_millis(1200));
    let s = pc.e.snapshot();
    assert!(link(&s).is_some_and(|l| l.trouble.is_none()));
    assert!(hears(&link(&phone.e.snapshot()).unwrap()));
}

#[test]
fn a_change_on_one_device_shows_on_the_other() {
    let (pc, phone) = (device("pc", Kind::Pc, 41_814), device("phone", Kind::Phone, 41_814));
    let at = pc.e.snapshot().me.link.replace("?h=", "?h=127.0.0.1,");
    phone.e.send(Command::Open { at, way: LISTEN });
    wait("sound", &phone, |s| link(s).filter(hears));
    let revised = pc.e.snapshot().revised;
    let count = |s: &Snapshot| Some(link(s)?.give?.report.glitches);
    phone.room.holes.store(1000, Relaxed);
    wait("holes", &pc, |s| count(s).filter(|n| *n >= 1000));
    phone.e.edit(|c| c.music = "game".into());
    wait("a new count", &pc, |s| count(s).filter(|n| *n < 500));
    phone.room.holes.store(2000, Relaxed);
    wait("new holes", &pc, |s| count(s).filter(|n| (1000..1500).contains(n)));
    wait("the preset", &pc, |s| (s.revised > revised).then_some(()));
    assert_eq!(pc.e.config().music, "game");
    // One of their own, with its name, and then a change to it from the other end.
    let mine = std::sync::Mutex::new(String::new());
    phone.e.edit(|c| {
        c.music = c.make_own("solid");
        *mine.lock().unwrap() = c.music.clone();
    });
    let mine = mine.into_inner().unwrap();
    wait("their own preset", &pc, |_| (pc.e.config().music == mine).then_some(()));
    pc.e.edit(|c| c.own[0].tuning.kbps = 100);
    wait("the change", &phone, |_| (phone.e.config().own[0].tuning.kbps == 100).then_some(()));
    assert_eq!((&*phone.e.config().own[0].name, pc.e.config().own.len()), ("My rock solid", 1));
    // The sound plays on the phone, so the computer sets the phone's equaliser.
    let mut sound = wait("their sound", &pc, |s| link(s)?.their_sound);
    sound.mono = true;
    pc.e.send(Command::TheirSound { peer: phone.e.id.clone(), sound: sound.clone() });
    wait("one channel", &phone, |_| phone.e.config().sound.mono.then_some(()));
    assert!(!pc.e.config().sound.mono);
    phone.e.edit(|c| c.sound.balance = 0.5);
    wait("the balance", &pc, |s| (link(s)?.their_sound?.balance == 0.5).then_some(()));
}

#[test]
fn each_shows_how_full_the_other_is() {
    let (pc, phone) = (device("pc", Kind::Pc, 41_834), device("phone", Kind::Phone, 41_834));
    phone.room.battery.store(80, Relaxed);
    let at = pc.e.snapshot().me.link.replace("?h=", "?h=127.0.0.1,");
    phone.e.send(Command::Open { at, way: LISTEN });
    phone.e.send(Command::Watch { on: true });
    let power = |s: &Snapshot| link(s).map(|l| l.power);
    let p = wait("its battery", &pc, |s| power(s).filter(|p| p.battery.is_some()));
    assert_eq!((p.battery.unwrap().percent, &*p.worn[0].name, p.worn[0].percent), (80, "Earbuds", Some(40)));
    // This one has none, and says so to nobody.
    assert!(power(&phone.e.snapshot()).unwrap().is_empty());
    phone.room.battery.store(79, Relaxed);
    wait("less of it", &pc, |s| power(s)?.battery.filter(|b| b.percent == 79));
    phone.e.edit(|c| c.batteries = false);
    wait("no more word of it", &pc, |s| power(s)?.is_empty().then_some(()));
    phone.e.edit(|c| c.batteries = true);
    wait("its battery again", &pc, |s| power(s)?.battery);
    pc.e.edit(|c| c.batteries = false);
    wait("nothing", &pc, |s| power(s)?.is_empty().then_some(()));
}

#[test]
fn a_long_test_brings_back_all_it_measured() {
    let (pc, phone) = (device("pc", Kind::Pc, 41_813), device("phone", Kind::Phone, 41_813));
    let at = pc.e.snapshot().me.link.replace("?h=", "?h=127.0.0.1,");
    phone.e.send(Command::Open { at, way: LISTEN });
    let peer = wait("a link", &phone, link).peer;
    phone.e.send(Command::Test { peer, seconds: 18 });
    std::thread::sleep(Duration::from_secs(17));
    let t = wait("the verdict", &phone, |s| s.test.as_ref()?.done.clone());
    assert!(t.up.loss < 5. && t.down.loss < 5., "{} {}", t.up.loss, t.down.loss);
}

#[test]
fn two_phones_hear_each_other() {
    let (tablet, phone) = (device("tablet", Kind::Tablet, 41_814), device("phone", Kind::Phone, 41_814));
    let at = tablet.e.snapshot().me.link.replace("?h=", "?h=127.0.0.1,");
    phone.e.send(Command::Open { at, way: LISTEN });
    // Unlike a computer, a tablet does not hand out what it plays without a yes, code or not.
    let ask = wait("the question", &tablet, |s| s.asks.first().cloned());
    assert_eq!((ask.source, ask.kind), (Some(Source::System), Kind::Phone));
    assert!(phone.e.snapshot().links.first().is_some_and(|l| !hears(l)));
    tablet.e.send(Command::Answer { ask: ask.id, yes: true, always: true });
    wait("the tablet's sound", &phone, |s| link(s).filter(|l| hears(l) && l.trouble.is_none()));
    // The other way round, as a headset: its sound there, the phone's voice here.
    let way = Way { give: Some(Source::Mic), take: Some(Source::System) };
    phone.e.send(Command::Way { peer: tablet.e.id.clone(), way });
    wait("the phone's voice", &tablet, |s| link(s).filter(hears));
    wait("still its sound", &phone, |s| link(s).filter(hears));
    // Now the phone sends what it plays, which was its own choice.
    let way = Way { give: Some(Source::System), take: None };
    phone.e.send(Command::Way { peer: tablet.e.id.clone(), way });
    wait("the phone's sound", &tablet, |s| {
        link(s).filter(|l| hears(l) && l.take.as_ref().is_some_and(|t| t.lane.source == Source::System))
    });
}

/// Seconds and the loudest sample of a finished file.
fn wav(path: &str) -> (f32, f32) {
    let b = std::fs::read(path).unwrap();
    let _ = std::fs::remove_file(path);
    assert_eq!(u32::from_le_bytes(b[40..44].try_into().unwrap()) as usize, b.len() - 44, "{path}");
    let v = b[44..].as_chunks::<2>().0.iter().map(|v| i16::from_le_bytes(*v).unsigned_abs());
    ((b.len() - 44) as f32 / 192_000., v.max().unwrap_or(0) as f32 / 32_768.)
}

#[test]
fn both_directions_are_recorded_and_a_muted_microphone_is_not() {
    let (pc, phone) = (device("desk", Kind::Pc, 41_815), device("mobile", Kind::Phone, 41_815));
    let at = pc.e.snapshot().me.link.replace("?h=", "?h=127.0.0.1,");
    let way = Way { give: Some(Source::Mic), take: Some(Source::System) };
    phone.e.send(Command::Open { at, way });
    wait("sound here", &phone, |s| link(s).filter(hears));
    let peer = wait("sound there", &pc, |s| link(s).filter(hears)).peer;
    // Before it starts, so nothing of it is in the file.
    pc.e.edit(|c| c.mic.muted = true);
    wait("quiet", &pc, |_| (pc.room.heard.load(Relaxed) == 0).then_some(()));
    // How loud it plays here is no matter.
    pc.e.edit(|c| c.sound.volume = 0.1);
    pc.e.send(Command::Record { peer: peer.clone(), on: true });
    wait("a sign there", &phone, |s| link(s).filter(|l| l.recorded));
    wait("a while", &pc, |s| link(s)?.recording.filter(|n| *n >= 2));
    pc.e.send(Command::Record { peer: peer.clone(), on: false });
    let said = wait("where they are", &pc, |s| {
        s.notices.iter().find(|n| n.text.starts_with("Saved")).map(|n| n.text.clone())
    });
    assert!(said.contains("from mobile") && said.contains("to mobile"), "{said}");
    wait("no more sign", &phone, |s| link(s).filter(|l| !l.recorded));
    let files = pc.room.recorded.lock().unwrap().clone();
    let (from, to) = (wav(&files[0]), wav(&files[1]));
    // The longer of the two had two whole seconds. The other one may have started a little later.
    assert!(from.0.max(to.0) >= 2. && from.0.min(to.0) > 1.7 && from.0.max(to.0) < 4., "{from:?} {to:?}");
    assert!(from.1 == 0. && to.1 > 0.4, "{from:?} {to:?}");
    // What is running when the app closes is saved as well.
    pc.e.send(Command::Record { peer, on: true });
    wait("again", &pc, |s| link(s)?.recording.filter(|n| *n >= 1));
    pc.e.shut();
    let files = pc.room.recorded.lock().unwrap().clone();
    assert_eq!(files.len(), 4);
    files[2..].iter().for_each(|f| assert!(wav(f).0 > 0.7));
}

#[test]
fn a_new_version_is_told_once() {
    let pc = device("pc", Kind::Pc, 41_816);
    let files = r#"[{"name":"zrStream.exe"},{"name":"zrStream.apk"}]"#;
    *pc.room.news.lock().unwrap() = Some(format!(r#"{{"tag_name":"v99.1.0","assets":{files}}}"#));
    let v = wait("the news", &pc, |s| s.update.clone());
    assert_eq!(v, "99.1.0");
    assert_eq!(pc.e.snapshot().notices.len(), 1);
    // The app's copy of the settings may be older than that.
    let old = serde_json::to_string(&zrstream_core::store::Config::default()).unwrap();
    pc.e.set_config(&old).unwrap();
    assert_eq!(pc.e.config().told, "99.1.0");
    pc.e.edit(|c| c.updates = false);
    assert_eq!(pc.e.snapshot().update, None);
}

#[test]
fn sound_goes_over_bluetooth_and_gives_way_when_it_is_slow() {
    // Not on the same port for finding each other, so there is no other way.
    let (pc, phone) = (device("Blue PC", Kind::Pc, 47_961), device("Blue phone", Kind::Phone, 47_962));
    phone.e.edit(|c| c.music = "hifi".into());
    let call = || phone.e.send(Command::Bluetooth { addr: "Blue PC".into(), way: LISTEN });
    call();
    let said = wait("why not", &phone, |s| s.notices.first().map(|n| n.text.clone()));
    assert!(said.contains("Bluetooth is off"), "{said}");
    phone.room.blue.store(120, Relaxed);
    wait("the list", &phone, |s| s.blue.paired.iter().any(|p| p.name == "Blue PC").then_some(()));
    call();
    let ask = wait("the question", &pc, |s| s.asks.first().cloned());
    assert_eq!(ask.name, "Blue phone");
    pc.e.send(Command::Answer { ask: ask.id, yes: true, always: false });
    let l = wait("sound", &phone, |s| link(s).filter(hears));
    assert_eq!((l.road, l.addr.as_str(), l.inline), (Road::Bluetooth, "Blue PC", true));
    // Uncompressed sound does not fit, so it goes as Opus. What was chosen stays chosen.
    let lane = l.take.unwrap().lane;
    assert_eq!((&*lane.preset, lane.tuning.codec), ("hifi", Codec::Opus));
    std::thread::sleep(Duration::from_secs(2));
    assert!(phone.room.heard.load(Relaxed) > 300);
    assert_eq!(wait("the road there", &pc, link).road, Road::Bluetooth);

    // Someone else needs the air: 20 kB a second, half of what it wants.
    phone.room.blue.store(20, Relaxed);
    let kbps = |s: &Snapshot| link(s)?.give?.now.map(|n| n.0);
    wait("less quality", &pc, |s| kbps(s).filter(|k| *k < 160));
    std::thread::sleep(Duration::from_secs(4));
    let l = wait("sound", &phone, |s| link(s).filter(hears));
    let r = l.take.unwrap().report;
    // It does not pile up. What was held back at the worst moment is worked off later.
    assert!(r.delay_ms < 900. && r.loss < 10., "{r:?}");
    assert_eq!(kbps(&pc.e.snapshot()).filter(|k| *k > 160), None);

    // Gone and back again, by itself and over Bluetooth.
    phone.room.blue.store(0, Relaxed);
    wait("the break", &phone, |s| s.links.is_empty().then_some(()));
    phone.room.blue.store(120, Relaxed);
    wait("it again", &phone, |s| link(s).filter(|l| hears(l) && l.road == Road::Bluetooth));
    // And a goodbye is one.
    pc.e.send(Command::Disconnect { peer: phone.e.id.clone() });
    wait("the end", &phone, |s| (s.links.is_empty() && s.calling.is_none()).then_some(()));
    std::thread::sleep(Duration::from_secs(2));
    assert!(phone.e.snapshot().links.is_empty() && phone.e.snapshot().calling.is_none());
    // Among the devices it stays, and is called the same way as before.
    phone.e.send(Command::Connect { id: pc.e.id.clone(), way: LISTEN });
    wait("the last way", &phone, |s| link(s).filter(|l| hears(l) && l.road == Road::Bluetooth));
}
