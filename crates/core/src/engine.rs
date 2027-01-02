//! Everything together. The apps start one `Engine`, give it commands and draw its `Snapshot`.

use crate::blue::{Blue, Radio, Stream};
use crate::clock::now_us;
use crate::crypt::{Line, hex, id_of, random, unhex};
use crate::dsp::{Meter, MicConfig, SoundConfig};
use crate::find::{Call, Net, Road, doors, nets, road_to, targets};
use crate::host::{Busy, Devices, Host, NeedsYes, Running};
use crate::link::{CountFrom, Link, Peer, Probe};
use crate::linktest::{EVERY_US, Measured, SIZE, Trace, Verdict, all_of, best};
use crate::model::{Flow, Kind, Lane, Power, Source, Way};
use crate::news;
use crate::playout::{Playout, queue};
use crate::record::{Track, plain};
use crate::send::{Caster, Tx};
use crate::store::{Config, Friend, Store, identity};
use crate::wire::{Ctl, FIND_PORT, MediaKey, PROBE, Report, read_any};
use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use socket2::{Domain, Protocol, Socket, Type};
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, RwLock, mpsc};
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// What the person wants. The phone app sends these as JSON.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Command {
    /// Connect to a device that was found.
    Connect {
        id: String,
        way: Way,
    },
    /// Connect to `1.2.3.4`, `1.2.3.4:5678` or the link of a scanned code.
    Open {
        at: String,
        way: Way,
    },
    /// Connect to a device that is paired over Bluetooth.
    Bluetooth {
        addr: String,
        way: Way,
    },
    /// Stop trying to connect.
    Stop,
    Disconnect {
        peer: String,
    },
    /// Other things flow, or the other way round.
    Way {
        peer: String,
        way: Way,
    },
    /// Hold all sound, or go on.
    Pause {
        peer: String,
        on: bool,
    },
    Answer {
        ask: u32,
        yes: bool,
        #[serde(default)]
        always: bool,
    },
    /// How loud this device plays it, 0 to 2.
    Volume {
        peer: String,
        v: f32,
    },
    /// How loud the other device plays ours.
    TheirVolume {
        peer: String,
        v: f32,
    },
    /// The equaliser, balance and all that of the other device.
    TheirSound {
        peer: String,
        sound: SoundConfig,
    },
    Key {
        peer: String,
        key: MediaKey,
    },
    /// Test the connection for this long.
    Test {
        peer: String,
        seconds: u32,
    },
    TestDone,
    /// Write what comes in and what goes out to files, or stop that.
    Record {
        peer: String,
        on: bool,
    },
    /// A sound to check the speakers: here, or over there.
    Chime {
        peer: Option<String>,
    },
    Forget {
        id: String,
    },
    Seen {
        notice: u32,
    },
    /// A microphone or screen recording was allowed just now.
    Allowed,
    /// Look for devices more eagerly, while someone is watching.
    Watch {
        on: bool,
    },
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Snapshot {
    pub me: Me,
    pub nets: Vec<Net>,
    pub devices: Vec<Found>,
    pub links: Vec<LinkView>,
    pub asks: Vec<Ask>,
    pub notices: Vec<Notice>,
    /// Who is being called, and how that goes.
    pub calling: Option<Calling>,
    pub test: Option<TestView>,
    pub blue: Blue,
    /// A newer version that can be had.
    pub update: Option<String>,
    /// Goes up when another device changed the settings here, so they have to be read again.
    pub revised: u32,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Me {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub laptop: bool,
    pub power: Power,
    pub port: u16,
    /// What the code to scan says.
    pub link: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Found {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub laptop: bool,
    pub os: String,
    /// Best first.
    pub roads: Vec<(Road, String)>,
    pub online: bool,
    pub friend: bool,
    pub auto: bool,
    pub linked: bool,
    #[serde(skip)]
    seen: Vec<(SocketAddr, i64)>,
}

#[derive(Clone, Debug, Serialize)]
pub struct LinkView {
    pub peer: String,
    pub name: String,
    pub kind: Kind,
    pub laptop: bool,
    pub os: String,
    pub road: Road,
    pub addr: String,
    /// Sound goes over TCP, so UDP is blocked.
    pub inline: bool,
    pub seconds: i64,
    pub give: Option<LaneView>,
    pub take: Option<LaneView>,
    pub paused: bool,
    pub rtt_ms: f32,
    pub volume: f32,
    pub their_volume: Option<f32>,
    pub their_sound: Option<SoundConfig>,
    pub power: Power,
    pub trouble: Option<String>,
    /// Delay of the last minute.
    pub past: Vec<f32>,
    /// How many seconds of it are in a file.
    pub recording: Option<u32>,
    /// The other side writes what goes there to a file.
    pub recorded: bool,
}

impl LinkView {
    /// Their equaliser and so on, if what is heard is heard over there. Then changing ours would
    /// do nothing.
    pub fn sound_there(&self) -> Option<&SoundConfig> {
        let music = self.give.as_ref()?.lane.source.has_system();
        self.their_sound.as_ref().filter(|_| music || self.take.is_none())
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct LaneView {
    pub lane: Lane,
    /// How it arrives where it is played.
    pub report: Report,
    pub kbps: f32,
    /// Opus' bitrate and the copies now, which may differ from what was chosen.
    pub now: Option<(u32, u8)>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Calling {
    pub id: Option<String>,
    pub name: String,
    pub step: &'static str,
    /// To compare with the other screen.
    pub code: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Ask {
    pub id: u32,
    pub name: String,
    pub kind: Kind,
    pub peer: String,
    /// A new device wants in, or one that is in wants to hear something.
    pub code: Option<String>,
    pub source: Option<Source>,
    #[serde(skip)]
    answer: Option<mpsc::Sender<(bool, bool)>>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Notice {
    pub id: u32,
    pub text: String,
    pub bad: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct TestView {
    pub peer: String,
    pub name: String,
    /// 0 to 1.
    pub progress: f32,
    pub done: Option<TestResult>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct TestResult {
    pub rtt_ms: f32,
    /// From them to us, and from us to them.
    pub down: Measured,
    pub up: Measured,
    /// For each preset, over the worse of the two directions.
    pub presets: Vec<Verdict>,
    pub best: Option<String>,
}

/// Two calls within this time were made at once.
const BOTH_US: i64 = 3_000_000;

/// A connection that ends this soon after someone wished for it was ending already: longer than a
/// goodbye is on its way, shorter than it takes to change one's mind.
const MET_US: i64 = 300_000;

/// A connection that is to be made, and again when it breaks.
#[derive(Clone)]
struct Want {
    id: Option<String>,
    name: String,
    way: Way,
    addrs: Vec<SocketAddr>,
    /// Only over Bluetooth, at this address.
    blue: Option<String>,
    key: Option<Vec<u8>>,
    token: Option<String>,
    until: i64,
    next: i64,
    busy: bool,
    again: bool,
    /// It asked us to call, for it cannot reach us.
    back: bool,
    /// It called back, and now someone there is asked.
    held: bool,
    step: &'static str,
    code: Option<String>,
    why: Option<String>,
}

/// Where to call.
#[derive(Clone)]
enum At {
    Net(SocketAddr),
    Blue(String),
}

/// Which of two connections between the same devices is the one, when both call at once.
struct Chosen {
    id: String,
    /// The one we made, not the one they made.
    ours: bool,
    at: i64,
}

struct Speaker {
    stream: Box<dyn Running>,
    source: Source,
    fast: bool,
    device: Option<String>,
}

/// A thread that writes to files.
struct Recording {
    stop: Arc<AtomicBool>,
    seconds: Arc<AtomicU32>,
    thread: JoinHandle<()>,
}

pub struct Engine {
    host: Arc<dyn Host>,
    store: Store,
    private: Vec<u8>,
    public: Vec<u8>,
    pub id: String,
    about: (String, Kind, String),
    laptop: bool,
    token: String,
    config: Mutex<Config>,
    mic: Arc<Mutex<MicConfig>>,
    udp: Arc<UdpSocket>,
    finder: UdpSocket,
    find_port: u16,
    port: u16,
    links: RwLock<Vec<Arc<Link>>>,
    casters: Mutex<Vec<Caster>>,
    speakers: Mutex<HashMap<u32, Speaker>>,
    /// One change of what is open at a time.
    arranging: Mutex<()>,
    found: Mutex<HashMap<String, Found>>,
    asks: Mutex<Vec<Ask>>,
    notices: Mutex<Vec<Notice>>,
    want: Mutex<Option<Want>>,
    /// Set while `want` is locked, as is `met`. Nothing else is locked while they are.
    chosen: Mutex<Option<Chosen>>,
    /// A wish that a connection already there took care of: which one, and when. The other side may
    /// just be saying goodbye on it, and then the wish still stands.
    met: Mutex<Option<(u32, i64, Want)>>,
    test: Mutex<Option<TestView>>,
    /// Devices the person disconnected from, so they are not called again by themselves.
    left: Mutex<Vec<String>>,
    nets: Mutex<Vec<Net>>,
    /// By the device whose sound it is.
    recordings: Mutex<HashMap<String, Recording>>,
    update: Mutex<Option<String>>,
    /// When to ask for it.
    news_at: AtomicI64,
    count: AtomicU64,
    watched: AtomicBool,
    stop: AtomicBool,
    walled: AtomicBool,
    muted: AtomicBool,
    revised: AtomicU32,
    blue: Mutex<Blue>,
    power: Mutex<Power>,
    busy: Mutex<Busy>,
    #[cfg(windows)]
    calm: Mutex<Option<crate::rt::calm::CalmWifi>>,
}

fn udp(port: u16, share: bool) -> Result<UdpSocket> {
    let s = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    if share {
        s.set_reuse_address(true)?;
        s.set_broadcast(true)?;
    } else {
        crate::rt::fast_lane(&s);
    }
    s.bind(&SocketAddr::from((Ipv4Addr::UNSPECIFIED, port)).into())?;
    Ok(s.into())
}

impl Engine {
    pub fn start(dir: &Path, host: Arc<dyn Host>) -> Result<Arc<Self>> {
        Self::start_at(dir, host, FIND_PORT)
    }

    /// Tests use a port of their own to find each other.
    pub fn start_at(dir: &Path, host: Arc<dyn Host>, find_port: u16) -> Result<Arc<Self>> {
        let (store, config) = Store::open(dir)?;
        let (private, public, id) = identity(&config);
        // The usual port, or any when something else has it. Some are free for one kind of connection
        // and not for the other, so ask for a few.
        let (tcp, sound) = [config.port, 0, 0, 0, 0, 0, 0, 0]
            .into_iter()
            .find_map(|p| {
                let tcp = TcpListener::bind((Ipv4Addr::UNSPECIFIED, p)).ok()?;
                let sound = udp(tcp.local_addr().ok()?.port(), false).ok()?;
                Some((tcp, sound))
            })
            .context("No port is free")?;
        let port = tcp.local_addr()?.port();
        let finder = udp(find_port, true).or_else(|_| udp(0, true))?;
        let e = Arc::new(Self {
            about: host.about(),
            laptop: host.laptop(),
            mic: Arc::new(Mutex::new(config.mic.clone())),
            token: hex(&random::<8>()),
            host,
            store,
            private,
            public,
            id,
            config: Mutex::new(config),
            udp: Arc::new(sound),
            finder,
            find_port,
            port,
            links: RwLock::default(),
            casters: Mutex::default(),
            speakers: Mutex::default(),
            arranging: Mutex::default(),
            found: Mutex::default(),
            asks: Mutex::default(),
            notices: Mutex::default(),
            want: Mutex::default(),
            chosen: Mutex::default(),
            met: Mutex::default(),
            test: Mutex::default(),
            left: Mutex::default(),
            nets: Mutex::new(nets()),
            recordings: Mutex::default(),
            update: Mutex::default(),
            news_at: AtomicI64::new(i64::MAX),
            count: AtomicU64::new(1),
            watched: AtomicBool::new(true),
            stop: AtomicBool::new(false),
            walled: AtomicBool::new(false),
            muted: AtomicBool::new(false),
            revised: AtomicU32::new(0),
            blue: Mutex::default(),
            power: Mutex::default(),
            busy: Mutex::default(),
            #[cfg(windows)]
            calm: Mutex::default(),
        });
        e.run("sound", |e| e.hear_sound());
        e.run("find", |e| e.hear_calls());
        e.run("beat", |e| e.beat());
        e.run("tick", |e| e.tick());
        let me = Arc::downgrade(&e);
        e.host.blue_door(Arc::new(move |s, addr| {
            if let Some(e) = me.upgrade().filter(|e| !e.stop.load(Relaxed)) {
                e.guest(Stream::Blue(s), Some(addr));
            }
        }));
        e.run("bluetooth", |e| e.look_at_bluetooth());
        e.run("door", move |e| {
            for s in tcp.incoming().flatten() {
                if e.stop.load(Relaxed) {
                    return;
                }
                if e.walled.load(Relaxed) {
                    continue;
                }
                e.guest(Stream::Net(s), None);
            }
        });
        Ok(e)
    }

    fn guest(self: &Arc<Self>, s: Stream, blue: Option<String>) {
        self.run("guest", move |e| {
            if let Err(x) = e.answer(s, blue) {
                e.log(&x);
            }
        });
    }

    fn run(self: &Arc<Self>, name: &str, f: impl FnOnce(&Arc<Self>) + Send + 'static) {
        let e = self.clone();
        let _ = thread::Builder::new().name(name.into()).spawn(move || f(&e));
    }

    fn log(&self, e: &anyhow::Error) {
        if cfg!(debug_assertions) {
            eprintln!("zrstream: {e:#}");
        }
    }

    /// Say goodbye and let go of everything.
    pub fn shut(&self) {
        self.stop.store(true, Relaxed);
        let recordings = std::mem::take(&mut *self.recordings.lock().unwrap());
        for r in recordings.into_values() {
            r.thread.thread().unpark();
            let _ = r.thread.join();
        }
        for l in self.links() {
            let _ = l.say(&Ctl::Bye);
            l.close();
        }
        self.speakers.lock().unwrap().clear();
        self.casters.lock().unwrap().clear();
        self.set_busy(Busy::No);
        // The threads that wait for someone notice by being called.
        let _ = TcpStream::connect((Ipv4Addr::LOCALHOST, self.port));
    }

    /// Let nobody call, as a firewall does. For tests.
    #[doc(hidden)]
    pub fn wall(&self) {
        self.walled.store(true, Relaxed);
    }

    /// End without a goodbye, as a crash does. For tests.
    #[doc(hidden)]
    pub fn crash(&self) {
        self.stop.store(true, Relaxed);
        self.links().iter().for_each(|l| l.close());
        self.links.write().unwrap().clear();
        self.shut();
    }

    fn next(&self) -> u32 {
        self.count.fetch_add(1, Relaxed) as u32
    }

    fn links(&self) -> Vec<Arc<Link>> {
        self.links.read().unwrap().clone()
    }

    fn link(&self, peer: &str) -> Option<Arc<Link>> {
        self.links.read().unwrap().iter().find(|l| l.peer.id == peer).cloned()
    }

    fn notice(&self, text: impl Into<String>, bad: bool) {
        let mut n = self.notices.lock().unwrap();
        n.push(Notice { id: self.next(), text: text.into(), bad });
        let extra = n.len().saturating_sub(5);
        n.drain(..extra);
    }

    // ---- Settings

    pub fn config(&self) -> Config {
        self.config.lock().unwrap().clone()
    }

    pub fn my_name(&self) -> String {
        let c = self.config.lock().unwrap();
        if c.name.trim().is_empty() { self.about.0.clone() } else { c.name.trim().to_owned() }
    }

    /// Change settings. They are saved, and running sound follows at once.
    pub fn edit(self: &Arc<Self>, f: impl FnOnce(&mut Config)) {
        let (old, new) = {
            let mut c = self.config.lock().unwrap();
            let old = c.clone();
            f(&mut c);
            c.key.clone_from(&old.key);
            if *c == old {
                return;
            }
            if let Err(e) = self.store.save(&c) {
                self.log(&e);
            }
            (old, c.clone())
        };
        if old.mic != new.mic {
            *self.mic.lock().unwrap() = new.mic.clone();
        }
        if old.sound != new.sound || old.mic.muted != new.mic.muted {
            for l in self.links() {
                self.set_sound(&l, &new);
                if old.sound != new.sound {
                    let _ = l.say(&Ctl::SoundIs { sound: new.sound.clone() });
                }
            }
        }
        let tuned = |c: &Config| (c.lane(Source::System), c.lane(Source::Mic));
        let retune = tuned(&old) != tuned(&new);
        let devices =
            |c: &Config| (c.speaker.clone(), c.microphone.clone(), c.capture.clone(), c.mic_speaker.clone());
        let reopen = devices(&old) != devices(&new);
        if old.batteries != new.batteries {
            self.run("power", |e| e.look_at_power());
        }
        if old.mute_here != new.mute_here {
            self.run("mute", |e| e.settle());
        }
        if retune || reopen {
            self.run("settings", move |e| {
                if reopen {
                    let _one = e.arranging.lock().unwrap();
                    e.close_casters(|_| true);
                    if (&old.speaker, &old.mic_speaker) != (&new.speaker, &new.mic_speaker) {
                        e.speakers.lock().unwrap().clear();
                    }
                }
                for l in e.links() {
                    if retune {
                        e.change_flow(&l, |f| {
                            for lane in [&mut f.give, &mut f.take].into_iter().flatten() {
                                *lane = Lane { paused: lane.paused, ..new.lane(lane.source) };
                            }
                        });
                    }
                    e.arrange(&l);
                }
            });
        }
    }

    /// Like `edit`, from the JSON the phone app keeps.
    pub fn set_config(self: &Arc<Self>, json: &str) -> Result<()> {
        let c: Config = serde_json::from_str(json)?;
        self.edit(move |old| {
            // Connections write here too, and the app's copy may be a moment old.
            let friends = std::mem::take(&mut old.friends);
            let told = std::mem::take(&mut old.told);
            *old = Config { told, ..c };
            for f in friends {
                match old.friend_mut(&f.id) {
                    Some(o) => (o.way, o.addr, o.blue, o.volume) = (f.way, f.addr, f.blue, f.volume),
                    None => old.friends.push(f),
                }
            }
        });
        Ok(())
    }

    pub fn devices(&self) -> Devices {
        self.host.devices()
    }

    /// See `Host::enhanced`. May take a moment.
    pub fn enhanced(&self) -> bool {
        self.host.enhanced()
    }

    /// See `Host::plain`. May take a moment.
    pub fn plain(&self, on: bool) -> bool {
        self.host.plain(on)
    }

    fn volume_of(&self, id: &str, c: &Config) -> f32 {
        c.friend(id).and_then(|f| f.volume).unwrap_or(1.)
    }

    fn set_sound(&self, l: &Link, c: &Config) {
        // The equaliser is for music. A microphone on its way to a call stays as it is.
        let mic = l.flow.lock().unwrap().1.take.as_ref().is_some_and(|t| t.source == Source::Mic);
        let mut s = c.sound.clone();
        s.eq_on &= !mic;
        l.shared.sound.set(&s, self.volume_of(&l.peer.id, c), mic && c.mic.muted);
    }

    // ---- Commands

    pub fn send(self: &Arc<Self>, c: Command) {
        // Opening devices and calling others takes time, and the caller is a window.
        self.run("command", move |e| {
            if let Err(x) = e.obey(c) {
                e.log(&x);
                e.notice(format!("{x:#}"), true);
            }
        });
    }

    fn obey(self: &Arc<Self>, c: Command) -> Result<()> {
        let need = |peer: &str| self.link(peer).ok_or_else(|| anyhow!("That device is not connected"));
        match c {
            Command::Connect { id, way } => {
                self.left.lock().unwrap().retain(|l| *l != id);
                let (name, mut addrs) = self.addresses(&id);
                // Not on any network here, and the last time it was Bluetooth.
                if addrs.is_empty()
                    && let Some(b) = self.config().friend(&id).and_then(|f| f.blue.clone())
                {
                    self.want_over(Some(id), name, way, vec![], Some(b), None, None, 20);
                    return Ok(());
                }
                if let Some(a) = self.config().friend(&id).and_then(|f| f.addr.clone()?.parse().ok())
                    && !addrs.contains(&a)
                {
                    addrs.push(a);
                }
                self.want(Some(id), name, way, addrs, None, None, 20);
            }
            Command::Open { at, way } => {
                let t = parse_link(&at).context("That is not an address")?;
                let name = t.name.unwrap_or_else(|| t.addrs[0].ip().to_string());
                let id = t.key.as_deref().map(id_of);
                self.want(id, name, way, t.addrs, t.key, t.token, 12);
            }
            Command::Bluetooth { addr, way } => {
                let known = self.blue.lock().unwrap().paired.iter().find(|p| p.addr == addr).cloned();
                let name = known.map_or("the device".into(), |p| p.name);
                // Someone may want to walk over and open the app there, but calling is slow enough.
                self.want_over(None, name, way, vec![], Some(addr), None, None, 15);
            }
            Command::Stop => self.give_up(|_| true),
            Command::Disconnect { peer } => {
                self.left.lock().unwrap().push(peer.clone());
                self.give_up(|w| w.id.as_deref() == Some(&*peer));
                if let Some(l) = self.link(&peer) {
                    l.bye.store(true, Relaxed);
                    let _ = l.say(&Ctl::Bye);
                    l.close();
                }
            }
            Command::Way { peer, way } => {
                let l = need(&peer)?;
                self.go(&l, way);
            }
            Command::Pause { peer, on } => {
                let l = need(&peer)?;
                self.change_flow(&l, |f| {
                    [&mut f.give, &mut f.take].into_iter().flatten().for_each(|l| l.paused = on);
                });
                self.arrange(&l);
            }
            Command::Answer { ask, yes, always } => {
                let mut asks = self.asks.lock().unwrap();
                let Some(i) = asks.iter().position(|a| a.id == ask) else { return Ok(()) };
                let a = asks.remove(i);
                drop(asks);
                if let Some(tx) = a.answer {
                    let _ = tx.send((yes, always));
                } else if let (Some(source), Some(l)) = (a.source, self.link(&a.peer)) {
                    if yes {
                        l.allowed.lock().unwrap().insert(source);
                        if always {
                            self.edit(|c| {
                                if let Some(f) = c.friend_mut(&a.peer) {
                                    f.may_listen = true;
                                }
                            });
                        }
                    } else {
                        self.change_flow(&l, |f| f.give = None);
                    }
                    self.arrange(&l);
                }
            }
            Command::Volume { peer, v } => {
                let v = v.clamp(0., 2.);
                self.edit(|c| {
                    if let Some(f) = c.friend_mut(&peer) {
                        f.volume = Some(v);
                    }
                });
                if let Some(l) = self.link(&peer) {
                    self.set_sound(&l, &self.config());
                    l.say(&Ctl::VolumeIs { v })?;
                }
            }
            Command::TheirVolume { peer, v } => {
                let l = need(&peer)?;
                *l.their_volume.lock().unwrap() = Some(v);
                l.say(&Ctl::Volume { v })?;
            }
            Command::TheirSound { peer, sound } => {
                let l = need(&peer)?;
                *l.their_sound.lock().unwrap() = Some(sound.clone());
                l.say(&Ctl::Sound { sound })?;
            }
            Command::Key { peer, key } => need(&peer)?.say(&Ctl::Key { key })?,
            Command::Test { peer, seconds } => {
                let l = need(&peer)?;
                self.test(&l, seconds.clamp(2, 60))?;
            }
            Command::TestDone => *self.test.lock().unwrap() = None,
            Command::Record { peer, on: true } => self.record(&need(&peer)?)?,
            Command::Record { peer, on: false } => {
                if let Some(r) = self.recordings.lock().unwrap().get(&peer) {
                    r.stop.store(true, Relaxed);
                    r.thread.thread().unpark();
                }
            }
            Command::Chime { peer: Some(p) } => need(&p)?.say(&Ctl::Chime)?,
            Command::Chime { peer: None } => self.chime()?,
            Command::Forget { id } => {
                if let Some(l) = self.link(&id) {
                    l.bye.store(true, Relaxed);
                    let _ = l.say(&Ctl::Bye);
                    l.close();
                }
                self.edit(|c| c.friends.retain(|f| f.id != id));
            }
            Command::Seen { notice } => self.notices.lock().unwrap().retain(|n| n.id != notice),
            Command::Allowed => {
                for l in self.links() {
                    self.arrange(&l);
                }
            }
            Command::Watch { on } => self.watched.store(on, Relaxed),
        }
        Ok(())
    }

    /// Let something else flow. Asked for here, so this device's part is allowed.
    fn go(self: &Arc<Self>, l: &Arc<Link>, way: Way) {
        if let Some(s) = way.give {
            l.allowed.lock().unwrap().insert(s);
        }
        let c = self.config();
        self.change_flow(l, |f| {
            *f = Flow { give: way.give.map(|s| c.lane(s)), take: way.take.map(|s| c.lane(s)) };
        });
        self.edit(|c| {
            if let Some(f) = c.friend_mut(&l.peer.id) {
                f.way = way;
            }
        });
        self.arrange(l);
    }

    fn change_flow(&self, l: &Link, f: impl FnOnce(&mut Flow)) {
        let m = {
            let mut now = l.flow.lock().unwrap();
            let old = now.1.clone();
            f(&mut now.1);
            if now.1 == old && now.0 > 0 {
                return;
            }
            now.0 += 1;
            Ctl::Flow { rev: now.0, flow: now.1.clone() }
        };
        let _ = l.say(&m);
    }

    // ---- Connecting

    fn addresses(&self, id: &str) -> (String, Vec<SocketAddr>) {
        let nets = self.nets.lock().unwrap().clone();
        let found = self.found.lock().unwrap();
        let Some(f) = found.get(id) else {
            let name = self.config().friend(id).map_or("the device".into(), |f| f.name.clone());
            return (name, vec![]);
        };
        let mut a: Vec<SocketAddr> = f.seen.iter().map(|s| s.0).collect();
        a.sort_by_key(|a| road_to(a.ip(), &nets));
        (f.name.clone(), a)
    }

    #[allow(clippy::too_many_arguments)]
    fn want(
        self: &Arc<Self>,
        id: Option<String>,
        name: String,
        way: Way,
        addrs: Vec<SocketAddr>,
        key: Option<Vec<u8>>,
        token: Option<String>,
        seconds: i64,
    ) {
        self.want_over(id, name, way, addrs, None, key, token, seconds);
    }

    #[allow(clippy::too_many_arguments)]
    fn want_over(
        self: &Arc<Self>,
        id: Option<String>,
        name: String,
        way: Way,
        addrs: Vec<SocketAddr>,
        blue: Option<String>,
        key: Option<Vec<u8>>,
        token: Option<String>,
        seconds: i64,
    ) {
        let w = Want {
            id,
            name,
            way,
            addrs,
            blue,
            key,
            token,
            until: now_us() + seconds * 1_000_000,
            next: 0,
            busy: false,
            again: false,
            back: false,
            held: false,
            step: "Calling",
            code: None,
            why: None,
        };
        {
            let mut want = self.want.lock().unwrap();
            *self.chosen.lock().unwrap() = None;
            *want = Some(w);
        }
        self.try_want();
    }

    /// It called us in the meantime, so there is nothing left to do but say what should flow.
    fn met(self: &Arc<Self>) {
        let mut want = self.want.lock().unwrap();
        let open = |l: &Arc<Link>| !l.bye.load(Relaxed) && !l.closed.load(Relaxed);
        let Some(l) = want.as_ref().and_then(|w| self.link(w.id.as_ref()?)).filter(open) else { return };
        let w = want.take().expect("just seen");
        let way = w.way;
        *self.met.lock().unwrap() = Some((l.session, now_us(), w));
        drop(want);
        if way != Way::default() {
            self.go(&l, way);
        }
    }

    /// Call the wanted device, when it is time to.
    fn try_want(self: &Arc<Self>) {
        self.met();
        let now = now_us();
        let w = {
            let mut want = self.want.lock().unwrap();
            let Some(w) = want.as_mut() else { return };
            if w.busy || w.held || now < w.next {
                return;
            }
            if now > w.until {
                let why =
                    w.why.take().unwrap_or_else(|| "it does not answer. Is zrStream open there?".into());
                let text = format!("Could not reach {}: {why}", w.name);
                *want = None;
                drop(want);
                return self.notice(text, true);
            }
            w.busy = true;
            w.clone()
        };
        self.run("call", move |e| {
            let mut addrs = w.id.as_deref().map(|id| e.addresses(id).1).unwrap_or_default();
            addrs.extend(w.addrs.iter().filter(|a| !addrs.contains(a)).copied().collect::<Vec<_>>());
            // Who chose Bluetooth does not want Wi-Fi, even if it is there.
            let addrs: Vec<At> = match &w.blue {
                Some(b) => vec![At::Blue(b.clone())],
                None => addrs.into_iter().map(At::Net).collect(),
            };
            let mut last = None;
            for a in addrs {
                if e.want.lock().unwrap().is_none() {
                    return;
                }
                match e.call(a, &w) {
                    Ok(()) => return,
                    Err(x) => last = Some(x),
                }
            }
            e.met();
            let mut want = e.want.lock().unwrap();
            // A call back may be on its way in.
            if let Some(w) = want.as_mut().filter(|w| !w.held) {
                w.busy = false;
                w.next = now_us() + 1_500_000;
                w.code = None;
                w.step = "Calling";
                if let Some(x) = last {
                    // A clear no is an answer. Do not keep asking.
                    let no = x.downcast_ref::<Refused>().is_some();
                    w.why = Some(format!("{x:#}"));
                    if no {
                        w.until = 0;
                    }
                }
            }
        });
    }

    fn step(&self, step: &'static str, code: Option<String>) {
        if let Some(w) = self.want.lock().unwrap().as_mut() {
            (w.step, w.code) = (step, code);
        }
    }

    fn hello(&self, session: u32, inline: bool, token: Option<String>, back: bool) -> Ctl {
        Ctl::Hello {
            name: self.my_name(),
            kind: self.about.1,
            os: self.about.2.clone(),
            session,
            port: self.port,
            inline,
            token,
            back,
            laptop: self.laptop,
        }
    }

    fn call(self: &Arc<Self>, at: At, w: &Want) -> Result<()> {
        let (s, at, blue) = match at {
            At::Net(at) => {
                let s = TcpStream::connect_timeout(&at, Duration::from_millis(1200))
                    .map_err(|_| anyhow!("it does not answer. Is zrStream open there?"))?;
                (Stream::Net(s), at, None)
            }
            At::Blue(b) => {
                let why = match self.host.blue().radio {
                    Radio::On => None,
                    Radio::Off => Some("Bluetooth is off here"),
                    Radio::Ask => Some("Bluetooth has to be allowed here first"),
                    Radio::None => Some("this device has no Bluetooth"),
                };
                match why {
                    None => (Stream::Blue(self.host.blue_call(&b)?), NOWHERE, Some(b)),
                    // Only of one that was connected before is it known who it is. That one is to come
                    // back, and Bluetooth may be on again in a moment.
                    Some(why) if w.id.is_some() => bail!(why),
                    Some(why) => return Err(Refused(why.into()).into()),
                }
            }
        };
        ready(&s)?;
        let stream = Arc::new(s);
        let mut s = &*stream;
        let line = Line::open(&mut s, &self.private, true)?;
        let id = id_of(&line.peer_key);
        if id == self.id {
            bail!("that is this device");
        }
        if w.key.as_ref().is_some_and(|k| *k != line.peer_key) || w.id.as_ref().is_some_and(|i| *i != id) {
            bail!("another device answered");
        }
        // Tests talk to this very computer. Otherwise that is the cable with ADB, which has no UDP.
        let inline = blue.is_some() || at.ip().is_loopback() && self.find_port == FIND_PORT;
        let session = u32::from_le_bytes(random());
        line.say(&mut s, &serde_json::to_vec(&self.hello(session, inline, w.token.clone(), w.back))?)?;
        let hello = |m: Ctl| match m {
            Ctl::Hello { name, kind, os, port, token, laptop, .. } => {
                let name = name.chars().take(60).collect();
                Ok((Peer { id: id.clone(), name, kind, laptop, os }, port, token))
            }
            Ctl::Refuse { why } => Err(Refused(why).into()),
            _ => Err(anyhow!("it said something odd")),
        };
        let (peer, port, token) = hello(serde_json::from_slice(&line.hear(&mut s)?)?)?;
        // Someone may have to walk over to it first.
        s.read_timeout(Duration::from_secs(75))?;
        loop {
            match serde_json::from_slice(&line.hear(&mut s)?)? {
                Ctl::Welcome => break,
                Ctl::Knocking => self.step("Say yes on the other device", Some(line.code.clone())),
                Ctl::Refuse { why } => return Err(Refused(why).into()),
                _ => bail!("it said something odd"),
            }
        }
        // It has not proven anything to us yet. That it wants us is no reason to let it in.
        if w.back && self.config().friend(&id).is_none() && token.as_deref() != Some(&*self.token) {
            line.say(&mut s, &serde_json::to_vec(&Ctl::Knocking)?)?;
            if !self.ask_in(&peer, &line.code)? {
                let no = Ctl::Refuse { why: format!("{} said no", self.my_name()) };
                self.give_up(|v| v.back);
                return line.say(&mut s, &serde_json::to_vec(&no)?);
            }
        }
        let mut to = at;
        to.set_port(port);
        let w = {
            let mut want = self.want.lock().unwrap();
            let mut chosen = self.chosen.lock().unwrap();
            if want.as_ref().is_some_and(|v| v.id.as_ref().is_none_or(|i| *i == id)) {
                *chosen = Some(Chosen { id: id.clone(), ours: true, at: now_us() });
                want.take().expect("just seen")
            } else if !w.back
                && self.id < id
                && chosen.as_ref().is_some_and(|c| c.id == id && !c.ours && now_us() - c.at < BOTH_US)
            {
                // It called too, and we took that. But of two, the one with the larger id chooses,
                // and with this welcome it did.
                *chosen = Some(Chosen { id: id.clone(), ours: true, at: now_us() });
                w.clone()
            } else {
                // Changed or given up meanwhile, or it goes over their call.
                return Ok(());
            }
        };
        if w.back {
            line.say(&mut s, &serde_json::to_vec(&Ctl::Welcome)?)?;
        }
        self.befriend(&peer, Some(at), blue.clone());
        self.join(stream.clone(), blue, session, true, peer, line, to, inline, Some(w.way))
    }

    /// Someone is at the door.
    fn answer(self: &Arc<Self>, s: Stream, blue: Option<String>) -> Result<()> {
        ready(&s)?;
        let from = match &s {
            Stream::Net(s) => s.peer_addr()?,
            Stream::Blue(_) => NOWHERE,
        };
        let stream = Arc::new(s);
        let mut s = &*stream;
        let line = Line::open(&mut s, &self.private, false)?;
        let id = id_of(&line.peer_key);
        let Ctl::Hello { name, kind, os, session, port, inline, token, back, laptop } =
            serde_json::from_slice(&line.hear(&mut s)?)?
        else {
            bail!("no hello");
        };
        let peer = Peer { id: id.clone(), name: name.chars().take(60).collect(), kind, laptop, os };
        let say = |s: &mut &Stream, m: &Ctl| line.say(s, &serde_json::to_vec(m)?);
        let is_it = |w: &Want| w.id.as_deref() == Some(&*id);
        let to = SocketAddr::new(from.ip(), port);
        if back {
            // We asked it to call, so the question is for the other side.
            let Some(ours) = self.want.lock().unwrap().clone().filter(|w| is_it(w)) else {
                bail!("called back, but nobody waits for it")
            };
            say(&mut s, &self.hello(session, inline, ours.token, false))?;
            say(&mut s, &Ctl::Welcome)?;
            s.read_timeout(Duration::from_secs(75))?;
            let hold = |on: bool, code: Option<String>| {
                if let Some(w) = self.want.lock().unwrap().as_mut().filter(|w| is_it(w)) {
                    (w.held, w.busy, w.code) = (on, on, code);
                    w.step = if on { "Say yes on the other device" } else { "Calling" };
                }
            };
            loop {
                let m = line.hear(&mut s).inspect_err(|_| hold(false, None))?;
                match serde_json::from_slice(&m)? {
                    Ctl::Welcome => break,
                    Ctl::Knocking => hold(true, Some(line.code.clone())),
                    Ctl::Refuse { why } => {
                        hold(false, None);
                        if let Some(w) = self.want.lock().unwrap().as_mut().filter(|w| is_it(w)) {
                            (w.until, w.why) = (0, Some(why));
                        }
                        return Ok(());
                    }
                    _ => {
                        hold(false, None);
                        bail!("it said something odd")
                    }
                }
            }
            let w = {
                let mut want = self.want.lock().unwrap();
                let Some(w) = want.take_if(|w| is_it(w)) else { bail!("not wanted any more") };
                *self.chosen.lock().unwrap() = Some(Chosen { id: id.clone(), ours: false, at: now_us() });
                w
            };
            self.befriend(&peer, Some(to), None);
            return self.join(stream.clone(), None, session, false, peer, line, to, inline, Some(w.way));
        }
        say(&mut s, &self.hello(session, inline, None, false))?;
        if self.config().friend(&id).is_none() && token.as_deref() != Some(&*self.token) {
            say(&mut s, &Ctl::Knocking)?;
            if !self.ask_in(&peer, &line.code)? {
                return say(&mut s, &Ctl::Refuse { why: format!("{} said no", self.my_name()) });
            }
        }
        // Two that call each other at the same time would close each other's connection.
        let wanted = {
            let mut want = self.want.lock().unwrap();
            if self.ours_won(&id) {
                bail!("our own call was quicker");
            }
            let w = want.take_if(|w| is_it(w));
            if w.is_some() {
                *self.chosen.lock().unwrap() = Some(Chosen { id: id.clone(), ours: false, at: now_us() });
            }
            w
        };
        say(&mut s, &Ctl::Welcome)?;
        self.befriend(&peer, (!inline).then_some(to), blue.clone());
        self.join(stream.clone(), blue, session, false, peer, line, to, inline, wanted.map(|w| w.way))
    }

    /// Ask the person whether a new device may come in.
    fn ask_in(&self, peer: &Peer, code: &str) -> Result<bool> {
        let (tx, rx) = mpsc::channel();
        let ask = Ask {
            id: self.next(),
            name: peer.name.clone(),
            kind: peer.kind,
            peer: peer.id.clone(),
            code: Some(code.into()),
            source: None,
            answer: Some(tx),
        };
        let n = ask.id;
        {
            let mut asks = self.asks.lock().unwrap();
            // Someone who knocks again and again is still one question.
            asks.retain(|a| a.peer != peer.id || a.code.is_none());
            if asks.len() >= 4 {
                bail!("too many at the door");
            }
            asks.push(ask);
        }
        let said = rx.recv_timeout(Duration::from_secs(60));
        self.asks.lock().unwrap().retain(|a| a.id != n);
        match said {
            Ok((yes, _)) => Ok(yes),
            Err(mpsc::RecvTimeoutError::Timeout) => Ok(false),
            Err(_) => bail!("it knocked again"),
        }
    }

    /// Whether both called just now, and our call is the one that counts.
    fn ours_won(&self, id: &str) -> bool {
        let c = self.chosen.lock().unwrap();
        c.as_ref().is_some_and(|c| c.id == id && c.ours && now_us() - c.at < BOTH_US)
    }

    /// Stop calling.
    fn give_up(&self, whom: impl Fn(&Want) -> bool) {
        let mut want = self.want.lock().unwrap();
        want.take_if(|w| whom(w));
        self.met.lock().unwrap().take_if(|m| whom(&m.2));
        *self.chosen.lock().unwrap() = None;
    }

    fn befriend(self: &Arc<Self>, p: &Peer, at: Option<SocketAddr>, blue: Option<String>) {
        self.edit(|c| {
            let i = c.friends.iter().position(|f| f.id == p.id).unwrap_or_else(|| {
                c.friends.push(Friend { id: p.id.clone(), ..Default::default() });
                c.friends.len() - 1
            });
            let f = &mut c.friends[i];
            (f.name, f.kind, f.laptop) = (p.name.clone(), p.kind, p.laptop);
            if let Some(at) = at.filter(|a| !a.ip().is_loopback() && !a.ip().is_unspecified()) {
                f.addr = Some(at.to_string());
            }
            f.blue = blue;
        });
    }

    /// Connected. This thread now listens to what the other side says, until the end.
    #[allow(clippy::too_many_arguments)]
    fn join(
        self: &Arc<Self>,
        s: Arc<Stream>,
        blue: Option<String>,
        session: u32,
        first: bool,
        peer: Peer,
        line: Line,
        to: SocketAddr,
        inline: bool,
        way: Option<Way>,
    ) -> Result<()> {
        let reader = s.clone();
        // Both sides say something every second.
        reader.read_timeout(Duration::from_secs(8))?;
        let link = Link::new(session, first, peer, line, s, blue, self.udp.clone(), to, inline);
        #[cfg(windows)]
        if !inline {
            *link.lane.lock().unwrap() = crate::rt::qos::Fast::new(&*self.udp, to);
        }
        {
            let mut all = self.links.write().unwrap();
            // One that comes in while the app closes would keep it going without anyone knowing.
            if self.stop.load(Relaxed) {
                link.close();
                bail!("closing");
            }
            // Meanwhile it went over our own call.
            if !first && self.ours_won(&link.peer.id) {
                link.close();
                bail!("our own call was quicker");
            }
            for old in all.extract_if(.., |l| l.peer.id == link.peer.id) {
                old.bye.store(true, Relaxed);
                old.close();
            }
            all.push(link.clone());
        }
        // Says where we are, and opens the way back through a firewall.
        link.ping();
        let c = self.config();
        self.set_sound(&link, &c);
        let _ = link.say(&Ctl::VolumeIs { v: self.volume_of(&link.peer.id, &c) });
        let _ = link.say(&Ctl::SoundIs { sound: c.sound.clone() });
        let power = self.power.lock().unwrap().clone();
        if !power.is_empty() {
            let _ = link.say(&Ctl::Power { power });
        }
        // Who only calls back says nothing: the other side knows what should flow.
        if let Some(way) = way.filter(|w| *w != Way::default()) {
            self.go(&link, way);
        }
        self.run("link", move |e| {
            let why = e.follow(&link, &mut &*reader);
            e.gone(&link, why.err());
        });
        Ok(())
    }

    fn follow(self: &Arc<Self>, l: &Arc<Link>, s: &mut &Stream) -> Result<()> {
        loop {
            let (sound, b) = read_any(s, 65_535)?;
            if sound {
                l.receive(&b, None, now_us());
                continue;
            }
            let m = l.line.open_control(&b)?;
            // A newer version may say things this one does not know.
            let Ok(m) = serde_json::from_slice::<Ctl>(&m) else { continue };
            match m {
                Ctl::Bye => {
                    // What comes next is another matter.
                    self.chosen.lock().unwrap().take_if(|c| c.id == l.peer.id);
                    l.bye.store(true, Relaxed);
                    return Ok(());
                }
                Ctl::Flow { rev, flow } => {
                    let mut now = l.flow.lock().unwrap();
                    // Both changed it at the same moment: the one who called wins.
                    if rev > now.0 || (rev == now.0 && !l.first) {
                        let mut flow = flow.turned();
                        for lane in [&mut flow.give, &mut flow.take].into_iter().flatten() {
                            lane.tuning = lane.tuning.sane();
                        }
                        let give = |f: &Flow| f.give.as_ref().map(|l| l.source);
                        if give(&flow) != give(&now.1) {
                            l.allowed.lock().unwrap().clear();
                        }
                        *now = (rev, flow.clone());
                        drop(now);
                        self.adopt(&flow);
                        *l.trouble.lock().unwrap() = None;
                        let e = self.clone();
                        self.set_sound(l, &self.config());
                        let l = l.clone();
                        // Opening a device may take a while, and the other side goes on talking.
                        self.run("arrange", move |_| e.arrange(&l));
                    }
                }
                Ctl::Trouble { why, .. } => {
                    *l.trouble.lock().unwrap() = Some(why).filter(|w| !w.is_empty());
                }
                Ctl::Inline => l.inline.store(true, Relaxed),
                Ctl::Report(r) => {
                    *l.theirs.lock().unwrap() = r;
                    if let Some((_, tx)) = &*l.give.lock().unwrap()
                        && r.playing
                    {
                        tx.adapt(r.loss);
                    }
                }
                Ctl::Volume { v } => self.obey(Command::Volume { peer: l.peer.id.clone(), v })?,
                Ctl::VolumeIs { v } => *l.their_volume.lock().unwrap() = Some(v),
                Ctl::Sound { sound } => {
                    self.edit(|c| c.sound = sound);
                    self.revised.fetch_add(1, Relaxed);
                }
                Ctl::SoundIs { sound } => *l.their_sound.lock().unwrap() = Some(sound),
                Ctl::Power { power } => *l.their_power.lock().unwrap() = power.sane(),
                Ctl::Key { key } => self.host.key(key),
                Ctl::Chime => drop(self.chime()),
                Ctl::Recording { on } => {
                    if !l.recorded.swap(on, Relaxed) && on {
                        self.notice(format!("{} records this", l.peer.name), false);
                    }
                }
                Ctl::Probe { ms, every_us, size } => {
                    let ms = ms.min(60_000);
                    // Tests that nobody waits for would leave this open.
                    self.probe(l, ms, every_us.clamp(1000, 100_000), size.min(1200));
                }
                Ctl::Probed { sent, more, got } => {
                    if let Some(p) = &mut *l.probe.lock().unwrap()
                        && p.got.len() < 20_000
                    {
                        let all = p.theirs.get_or_insert_with(|| (sent, vec![]));
                        if all.1.len() < 20_000 {
                            all.1.extend(got);
                        }
                        p.complete = !more;
                    }
                }
                Ctl::Hello { .. } | Ctl::Welcome | Ctl::Knocking | Ctl::Refuse { .. } => {}
            }
        }
    }

    fn gone(self: &Arc<Self>, l: &Arc<Link>, why: Option<anyhow::Error>) {
        l.close();
        let met = self.met.lock().unwrap().take_if(|m| m.0 == l.session);
        let met = met.filter(|m| now_us() - m.1 < MET_US);
        if let Some(e) = &why {
            self.log(e);
        }
        self.links.write().unwrap().retain(|o| !Arc::ptr_eq(o, l));
        self.asks.lock().unwrap().retain(|a| a.peer != l.peer.id || a.code.is_some());
        {
            let _one = self.arranging.lock().unwrap();
            self.stop_giving(l);
            l.rx.lock().unwrap().queue = None;
            self.speakers.lock().unwrap().remove(&l.session);
        }
        self.settle();
        let idle = self.want.lock().unwrap().is_none() && !self.stop.load(Relaxed);
        if let Some((_, _, w)) = met.filter(|_| idle) {
            return self.want_over(w.id, w.name, w.way, w.addrs, w.blue, w.key, w.token, 90);
        }
        if l.bye.load(Relaxed) || self.stop.load(Relaxed) {
            return;
        }
        let c = self.config();
        // The one who called does so again. The other one waits for that.
        if l.first && c.reconnect && self.want.lock().unwrap().is_none() {
            let f = l.flow.lock().unwrap().1.clone();
            let way = Way { give: f.give.map(|l| l.source), take: f.take.map(|l| l.source) };
            let blue = l.air.as_ref().map(|a| a.addr.clone());
            let at = if blue.is_some() { vec![] } else { vec![*l.to.lock().unwrap()] };
            self.want_over(Some(l.peer.id.clone()), l.peer.name.clone(), way, at, blue, None, None, 90);
            if let Some(w) = self.want.lock().unwrap().as_mut() {
                (w.again, w.step) = (true, "Reconnecting");
            }
        } else if !c.reconnect {
            self.notice(format!("The connection to {} broke", l.peer.name), true);
        }
    }

    /// They chose other presets, so these are chosen here too. Their sound is changed already, and
    /// that of other devices stays as it is.
    fn adopt(&self, flow: &Flow) {
        let mut c = self.config.lock().unwrap();
        let old = c.clone();
        [&flow.give, &flow.take].into_iter().flatten().for_each(|l| c.adopt(l));
        if *c != old {
            if let Err(e) = self.store.save(&c) {
                self.log(&e);
            }
            self.revised.fetch_add(1, Relaxed);
        }
    }

    // ---- Sound

    /// Open and close what is needed for a link's flow.
    fn arrange(self: &Arc<Self>, l: &Arc<Link>) {
        let _one = self.arranging.lock().unwrap();
        if l.closed.load(Relaxed) {
            return;
        }
        let flow = l.flow.lock().unwrap().1.clone();
        let c = self.config();
        let was_stuck = l.stuck.load(Relaxed) > 0;
        let (mut stuck, mut tell) = (false, false);
        if let Err(e) = self.arrange_give(l, flow.give.as_ref().filter(|l| !l.paused), &c) {
            let lane = flow.give.as_ref().expect("only then it can fail");
            let why = if e.downcast_ref::<NeedsYes>().is_some() {
                self.ask_to_listen(l, lane.source);
                "Waiting for a yes on the other device".to_owned()
            } else {
                stuck = true;
                if !was_stuck {
                    self.notice(format!("{e:#}"), true);
                }
                *l.trouble.lock().unwrap() = Some(format!("{e:#}"));
                format!("{e:#}")
            };
            tell = true;
            let _ = l.say(&Ctl::Trouble { source: lane.source, why });
        }
        if let Err(e) = self.arrange_take(l, flow.take.as_ref().filter(|l| !l.paused), &c) {
            (stuck, tell) = (true, true);
            let why = format!("{e:#}");
            if !was_stuck {
                self.notice(why.clone(), true);
            }
            *l.trouble.lock().unwrap() = Some(why.clone());
            // Or the other side waits, and wonders.
            let _ =
                l.say(&Ctl::Trouble { source: flow.take.as_ref().map_or(Source::System, |l| l.source), why });
        }
        if was_stuck && !stuck {
            *l.trouble.lock().unwrap() = None;
        }
        if l.told.swap(tell, Relaxed) && !tell {
            let _ = l.say(&Ctl::Trouble { source: Source::System, why: String::new() });
        }
        l.stuck.store(stuck as u32, Relaxed);
        self.count_anew(l, flow);
        self.settle();
    }

    /// Something is in the way of hearing what this device plays, or not any more. Both sides show it.
    pub fn unheard(self: &Arc<Self>, why: String) {
        // Not on the thread that asks: it may be the one with the sound, or the one that draws.
        self.run("unheard", move |e| {
            for l in e.links() {
                let source = l.flow.lock().unwrap().1.give.as_ref().map(|g| g.source);
                let Some(source) = source.filter(|s| s.has_system()) else { continue };
                *l.trouble.lock().unwrap() = Some(why.clone()).filter(|w| !w.is_empty());
                let _ = l.say(&Ctl::Trouble { source, why: why.clone() });
            }
        });
    }

    fn ask_to_listen(&self, l: &Link, source: Source) {
        let mut asks = self.asks.lock().unwrap();
        asks.retain(|a| a.peer != l.peer.id || a.source.is_none());
        asks.push(Ask {
            id: self.next(),
            name: l.peer.name.clone(),
            kind: l.peer.kind,
            peer: l.peer.id.clone(),
            code: None,
            source: Some(source),
            answer: None,
        });
    }

    fn stop_giving(&self, l: &Link) {
        if let Some((_, tx)) = l.give.lock().unwrap().take() {
            self.close_casters(|c| !c.remove(&tx));
        }
    }

    /// Dropping one waits for its thread, so not while others need the list.
    fn close_casters(&self, which: impl Fn(&Caster) -> bool) {
        let gone: Vec<Caster> = self.casters.lock().unwrap().extract_if(.., |c| which(c)).collect();
        drop(gone);
    }

    fn arrange_give(self: &Arc<Self>, l: &Arc<Link>, lane: Option<&Lane>, c: &Config) -> Result<()> {
        let Some(lane) = lane else {
            self.stop_giving(l);
            return Ok(());
        };
        let friend = c.friend(&l.peer.id).is_some_and(|f| f.may_listen);
        // A computer that let someone in lets them hear what it plays. All else needs a yes.
        let harmless = lane.source == Source::System && self.about.1 == Kind::Pc;
        if !(harmless || friend || l.allowed.lock().unwrap().contains(&lane.source)) {
            self.stop_giving(l);
            return Err(NeedsYes.into());
        }
        let have = l.give.lock().unwrap().clone();
        let running = |s: Source| self.casters.lock().unwrap().iter().any(|c| c.source == s);
        if let Some((source, tx)) = have {
            if source == lane.source && running(source) {
                return tx.retune(l.fit(lane.tuning));
            }
            self.stop_giving(l);
        }
        let tx = Tx::new(l, l.fit(lane.tuning), self.next() as u8)?;
        if !running(lane.source) {
            let devices = (c.capture.as_deref(), c.microphone.as_deref());
            let fast = lane.tuning.fast_path;
            let new = Caster::new(&*self.host, lane.source, devices, fast, self.mic.clone())?;
            self.casters.lock().unwrap().push(new);
        }
        *l.give.lock().unwrap() = Some((lane.source, tx.clone()));
        if let Some(c) = self.casters.lock().unwrap().iter().find(|c| c.source == lane.source) {
            c.add(tx);
        }
        self.asks.lock().unwrap().retain(|a| a.peer != l.peer.id || a.source.is_none());
        Ok(())
    }

    fn arrange_take(&self, l: &Arc<Link>, lane: Option<&Lane>, c: &Config) -> Result<()> {
        let Some(lane) = lane else {
            l.rx.lock().unwrap().queue = None;
            // Outside the lock: closing waits for the sound thread.
            let old = self.speakers.lock().unwrap().remove(&l.session);
            drop(old);
            return Ok(());
        };
        self.set_sound(l, c);
        let tuning = l.fit(lane.tuning);
        l.shared.tune(&tuning);
        let device = if lane.source == Source::Mic { c.mic_speaker.as_ref() } else { None };
        let device = device.or(c.speaker.as_ref()).cloned();
        let fast = lane.tuning.fast_path;
        let keep = self.speakers.lock().unwrap().get(&l.session).is_some_and(|s| {
            s.source == lane.source && s.fast == fast && s.device == device && !s.stream.lost()
        });
        l.rx.lock().unwrap().resend = tuning.resend;
        if keep {
            return Ok(());
        }
        let old = self.speakers.lock().unwrap().remove(&l.session);
        drop(old);
        let (tx, rx) = queue();
        let mut rx = Some(rx);
        let stream = self.host.speaker(device.as_deref(), fast, &mut |rate| {
            let rx = rx.take().context("asked twice")?;
            let mut p = Playout::new(l.shared.clone(), rx, rate)?;
            Ok(Box::new(move |out, speaker| p.play(out, speaker)))
        })?;
        l.rx.lock().unwrap().queue = Some(tx);
        self.speakers
            .lock()
            .unwrap()
            .insert(l.session, Speaker { stream, source: lane.source, fast, device });
        Ok(())
    }

    fn holes(&self, l: &Link) -> [u64; 3] {
        let speaker = self.speakers.lock().unwrap().get(&l.session).map_or(0, |s| s.stream.holes());
        let source = l.give.lock().unwrap().as_ref().map(|g| g.0);
        let casters = self.casters.lock().unwrap();
        let ear = casters.iter().find(|c| Some(c.source) == source).map_or(0, |c| c.holes());
        [l.shared.glitches.load(Relaxed), speaker, ear]
    }

    /// With another preset, numbers start over.
    fn count_anew(&self, l: &Link, mut flow: Flow) {
        for lane in [&mut flow.give, &mut flow.take].into_iter().flatten() {
            lane.paused = false;
        }
        let was = self.holes(l);
        let mut c = l.count_from.lock().unwrap();
        if c.flow != flow {
            *c = CountFrom { flow, was };
            l.theirs.lock().unwrap().glitches = 0;
            l.past.lock().unwrap().clear();
        }
    }

    /// Things that depend on whether any sound flows at all.
    fn settle(&self) {
        let giving = self.casters.lock().unwrap().iter().any(|c| c.source.has_system());
        let mute = giving && self.config.lock().unwrap().mute_here;
        if self.muted.swap(mute, Relaxed) != mute {
            self.mute(mute);
        }
        let now = now_us();
        let testing =
            |l: &Arc<Link>| l.probe.lock().unwrap().as_ref().is_some_and(|p| now < p.until + 1_000_000);
        let sounds = !self.casters.lock().unwrap().is_empty() || !self.speakers.lock().unwrap().is_empty();
        let links = self.links();
        self.set_busy(if !sounds && !links.iter().any(testing) {
            Busy::No
        } else if !links.is_empty() && links.iter().all(|l| l.air.is_some()) {
            Busy::Bluetooth
        } else {
            Busy::Network
        });
    }

    fn set_busy(&self, busy: Busy) {
        if std::mem::replace(&mut *self.busy.lock().unwrap(), busy) != busy {
            #[cfg(windows)]
            {
                *self.calm.lock().unwrap() =
                    if busy == Busy::Network { crate::rt::calm::CalmWifi::new() } else { None };
            }
            self.host.busy(busy);
        }
        if busy == Busy::No && self.muted.swap(false, Relaxed) {
            self.mute(false);
        }
    }

    fn mute(&self, on: bool) {
        let stay = self.config.lock().unwrap().mute_after;
        if let Err(e) = self.host.mute(on, stay) {
            self.notice(format!("{e:#}"), true);
        }
    }

    /// Write to files for as long as the person wants, also over a connection that breaks and comes
    /// back. One for each direction, so that each can be used on its own.
    fn record(self: &Arc<Self>, l: &Arc<Link>) -> Result<()> {
        let (peer, name) = (l.peer.id.clone(), l.peer.name.clone());
        let mut all = self.recordings.lock().unwrap();
        if all.contains_key(&peer) {
            return Ok(());
        }
        let (stop, seconds) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicU32::new(0)));
        let thread = {
            let (e, peer, stop, seconds) = (self.clone(), peer.clone(), stop.clone(), seconds.clone());
            thread::Builder::new().name("record".into()).spawn(move || {
                let r = e.write_down(&peer, &name, &stop, &seconds);
                e.recordings.lock().unwrap().remove(&peer);
                match r {
                    Ok(files) if files.is_empty() => {
                        e.notice("Nothing played, so nothing was recorded", false)
                    }
                    Ok(files) => e.notice(format!("Saved: {}", files.join(" and ")), false),
                    Err(x) => e.notice(format!("Cannot record: {x:#}"), true),
                }
            })?
        };
        all.insert(peer, Recording { stop, seconds, thread });
        Ok(())
    }

    /// Gives the places of the files.
    fn write_down(
        &self,
        peer: &str,
        name: &str,
        stop: &AtomicBool,
        seconds: &AtomicU32,
    ) -> Result<Vec<String>> {
        let what = [format!("from {}", plain(name)), format!("to {}", plain(name))];
        let mut tracks = [Track::default(), Track::default()];
        let mut link: Option<Arc<Link>> = None;
        let (mut alone, mut last) = (0, false);
        let done = loop {
            // Once more after the end, for what is still on its way.
            let r = link.iter().try_for_each(|l| {
                let taps = [&l.shared.tap, &l.given];
                tracks.iter_mut().zip(taps).zip(&what).try_for_each(|((t, tap), what)| {
                    let before = t.files.len();
                    t.take(tap, || self.host.record(what))?;
                    // The one before is full.
                    if before > 0 && t.files.len() > before {
                        self.host.recorded(&t.files[before - 1]);
                    }
                    Ok(())
                })
            });
            seconds.store(tracks.iter().map(Track::seconds).max().unwrap_or(0), Relaxed);
            if r.is_err() || last {
                break r;
            }
            last = stop.load(Relaxed) || self.stop.load(Relaxed);
            let now = self.link(peer);
            if now.as_ref().map(|l| l.session) != link.as_ref().map(|l| l.session) {
                if let Some(l) = &now {
                    l.shared.tap.open();
                    l.given.open();
                    let _ = l.say(&Ctl::Recording { on: true });
                }
                link = now;
            }
            // It may be back in a moment.
            let hope = self.want.lock().unwrap().as_ref().is_some_and(|w| w.id.as_deref() == Some(peer));
            alone = if link.is_some() || hope { 0 } else { alone + 1 };
            last |= alone > 30;
            if !last {
                thread::park_timeout(Duration::from_millis(100));
            }
        };
        if let Some(l) = &link {
            l.shared.tap.close();
            l.given.close();
            let _ = l.say(&Ctl::Recording { on: false });
        }
        for t in &mut tracks {
            t.finish();
            t.files.last().iter().for_each(|f| self.host.recorded(f));
        }
        done.map(|()| tracks.into_iter().flat_map(|t| t.files).collect())
    }

    /// Two notes left, then two right.
    fn chime(&self) -> Result<()> {
        let device = self.config().speaker;
        let mut n = 0u32;
        let stream = self.host.speaker(device.as_deref(), true, &mut |rate| {
            Ok(Box::new(move |out, _| {
                for f in out.as_chunks_mut::<2>().0 {
                    let t = n as f32 / rate as f32;
                    n += 1;
                    let i = (t / 0.22) as usize;
                    let Some(hz) = [659.25, 880., 659.25, 1108.73f32].get(i) else {
                        *f = [0.; 2];
                        continue;
                    };
                    let t = t - i as f32 * 0.22;
                    let v =
                        (t * 300.).min(1.) * (-t * 14.).exp() * (t * hz * std::f32::consts::TAU).sin() * 0.4;
                    *f = if i < 2 { [v, v * 0.05] } else { [v * 0.05, v] };
                }
            }))
        })?;
        thread::sleep(Duration::from_millis(1300));
        drop(stream);
        Ok(())
    }

    // ---- The connection test

    /// Send test packets, and collect theirs meanwhile. Returns at once.
    fn probe(self: &Arc<Self>, l: &Arc<Link>, ms: u32, every_us: u32, size: u16) {
        let until = now_us() + ms as i64 * 1000;
        *l.probe.lock().unwrap() =
            Some(Probe { got: vec![], until, sent: None, theirs: None, complete: false });
        // Without sound Wi-Fi naps between packets, and the test would measure the naps.
        self.settle();
        let l = l.clone();
        self.run("probe", move |e| {
            crate::rt::urgent();
            let start = now_us();
            let n = ms * 1000 / every_us;
            let mut b = vec![0u8; size.max(16) as usize];
            b[0] = PROBE;
            for i in 0..n {
                let at = start + (i as i64 + 1) * every_us as i64;
                let wait = at - now_us();
                if wait > 0 {
                    thread::sleep(Duration::from_micros(wait as u64));
                }
                b[1..5].copy_from_slice(&i.to_le_bytes());
                b[5..13].copy_from_slice(&now_us().to_le_bytes());
                l.send(&b);
                if l.closed.load(Relaxed) {
                    return;
                }
            }
            // The last ones may still be on their way.
            thread::sleep(Duration::from_millis(400));
            let got = {
                let mut p = l.probe.lock().unwrap();
                let Some(p) = p.as_mut() else { return };
                p.sent = Some(n);
                let least = p.got.iter().map(|g| g.1).min().unwrap_or(0);
                p.until = 0;
                p.got.iter().map(|g| (g.0, ((g.1 - least) / 100) as u32)).collect::<Vec<_>>()
            };
            let mut parts = got.chunks(3000).peekable();
            let mut part = parts.next().unwrap_or_default();
            loop {
                let next = parts.next();
                let _ = l.say(&Ctl::Probed { sent: n, more: next.is_some(), got: part.to_vec() });
                let Some(p) = next else { break };
                part = p;
            }
            e.settle();
        });
    }

    fn test(self: &Arc<Self>, l: &Arc<Link>, seconds: u32) -> Result<()> {
        let view = TestView { peer: l.peer.id.clone(), name: l.peer.name.clone(), ..Default::default() };
        {
            let mut t = self.test.lock().unwrap();
            if t.as_ref().is_some_and(|t| t.done.is_none()) {
                return Ok(());
            }
            *t = Some(view);
        }
        let ms = seconds * 1000;
        l.say(&Ctl::Probe { ms, every_us: EVERY_US, size: SIZE })?;
        self.probe(l, ms, EVERY_US, SIZE);
        let start = now_us();
        let (sent, got, theirs) = loop {
            thread::sleep(Duration::from_millis(60));
            let passed = (now_us() - start) as f32 / 1000.;
            if let Some(t) = &mut *self.test.lock().unwrap() {
                t.progress = (passed / (ms as f32 + 700.)).min(0.99);
            } else {
                return Ok(());
            }
            if let Some(p) = &*l.probe.lock().unwrap()
                && let (Some(sent), Some(theirs), true) = (p.sent, &p.theirs, p.complete)
            {
                break (sent, p.got.clone(), theirs.clone());
            }
            if l.closed.load(Relaxed) || passed > ms as f32 + 6000. {
                *self.test.lock().unwrap() = None;
                bail!("The connection broke during the test");
            }
        };
        *l.probe.lock().unwrap() = None;
        let down = Trace::new(theirs.0, &got);
        let up: Vec<(u32, i64)> = theirs.1.iter().map(|g| (g.0, g.1 as i64 * 100)).collect();
        let up = Trace::new(sent, &up);
        let rtt = l.rtt_us.load(Relaxed);
        let presets: Vec<Verdict> = all_of(&self.config().own)
            .iter()
            .map(|(id, name, t)| {
                let t = &l.fit(*t);
                let (a, b) = (down.judge(id, name, t, rtt), up.judge(id, name, t, rtt));
                if (a.score, -a.delay_ms) < (b.score, -b.delay_ms) { a } else { b }
            })
            .collect();
        let done = TestResult {
            rtt_ms: rtt as f32 / 1000.,
            down: down.measure(),
            up: up.measure(),
            best: best(&presets).map(|v| v.preset.clone()),
            presets,
        };
        if let Some(t) = &mut *self.test.lock().unwrap() {
            (t.progress, t.done) = (1., Some(done));
        }
        Ok(())
    }

    // ---- What runs all the time

    fn hear_sound(&self) {
        crate::rt::urgent();
        let _ = self.udp.set_read_timeout(Some(Duration::from_millis(500)));
        let mut b = [0u8; 2048];
        while !self.stop.load(Relaxed) {
            // Windows reports here that an earlier packet was refused. That is not an end.
            let Ok((n, from)) = self.udp.recv_from(&mut b) else { continue };
            let came = now_us();
            let Some(session) = b.get(..4).filter(|_| n > 12) else { continue };
            let session = u32::from_le_bytes(session.try_into().expect("four bytes"));
            let link = self.links.read().unwrap().iter().find(|l| l.session == session).cloned();
            if let Some(l) = link {
                l.receive(&b[..n], Some(from), came);
            }
        }
    }

    fn call_out(&self, to: &[SocketAddr], ask: bool) {
        let want = self.want.lock().unwrap().as_ref().and_then(|w| w.id.clone());
        let c = Call {
            zr: 1,
            id: self.id.clone(),
            name: self.my_name(),
            kind: self.about.1,
            os: self.about.2.clone(),
            port: self.port,
            ask,
            want,
            laptop: self.laptop,
        };
        let b = serde_json::to_vec(&c).unwrap_or_default();
        for a in to {
            let _ = self.finder.send_to(&b, a);
        }
    }

    fn hear_calls(self: &Arc<Self>) {
        let _ = self.finder.set_read_timeout(Some(Duration::from_millis(500)));
        let mut b = [0u8; 1500];
        while !self.stop.load(Relaxed) {
            let Ok((n, from)) = self.finder.recv_from(&mut b) else { continue };
            let Ok(c) = serde_json::from_slice::<Call>(&b[..n]) else { continue };
            if c.zr != 1 || c.id == self.id || c.id.len() != 16 {
                continue;
            }
            let visible = self.config.lock().unwrap().visible;
            if c.ask && visible {
                self.call_out(&[from], false);
            }
            let at = SocketAddr::new(from.ip(), c.port);
            {
                let mut found = self.found.lock().unwrap();
                if found.len() > 200 && !found.contains_key(&c.id) {
                    continue;
                }
                let f = found.entry(c.id.clone()).or_insert_with(|| Found {
                    id: c.id.clone(),
                    name: String::new(),
                    kind: c.kind,
                    laptop: c.laptop,
                    os: String::new(),
                    roads: vec![],
                    online: true,
                    friend: false,
                    auto: false,
                    linked: false,
                    seen: vec![],
                });
                f.name = c.name.chars().take(60).collect();
                (f.kind, f.laptop, f.os) = (c.kind, c.laptop, c.os);
                f.seen.retain(|s| s.0 != at);
                f.seen.push((at, now_us()));
            }
            // It cannot reach us, so we call it.
            let asked = || self.asks.lock().unwrap().iter().any(|a| a.peer == c.id);
            if c.want.as_deref() == Some(&*self.id) && self.link(&c.id).is_none() && visible && !asked() {
                let mut want = self.want.lock().unwrap();
                if want.is_none() {
                    *want = Some(Want {
                        id: Some(c.id.clone()),
                        name: c.name,
                        // It knows what should flow, and says so once connected.
                        way: Way::default(),
                        addrs: vec![at],
                        blue: None,
                        key: None,
                        token: None,
                        until: now_us() + 5_000_000,
                        next: 0,
                        busy: false,
                        again: true,
                        back: true,
                        held: false,
                        step: "Calling back",
                        code: None,
                        why: None,
                    });
                    drop(want);
                    self.try_want();
                }
            }
        }
    }

    /// Pings, and what keeps a phone's Wi-Fi awake.
    fn beat(&self) {
        crate::rt::urgent();
        let mut pinged = 0;
        while !self.stop.load(Relaxed) {
            let links = self.links();
            let now = now_us();
            let ping = now - pinged > 400_000;
            if ping {
                pinged = now;
            }
            let mut wait = if links.is_empty() { 200 } else { 100 };
            for l in links {
                if ping {
                    l.ping();
                }
                l.tell();
                // Only a phone dozes, and only while it receives and has nothing to say itself.
                if self.about.1 != Kind::Pc && l.give.lock().unwrap().is_none() && !l.inline.load(Relaxed) {
                    let every = l.flow.lock().unwrap().1.take.as_ref().map_or(0, |t| t.tuning.wake_ms);
                    if every > 0 && l.shared.playing.load(Relaxed) {
                        wait = wait.min(every as u64);
                        l.wake();
                    }
                }
            }
            thread::sleep(Duration::from_millis(wait));
        }
    }

    fn tick(self: &Arc<Self>) {
        let mut round = 0u32;
        let mut before: HashMap<u32, (u64, u64, u64, u64)> = HashMap::new();
        // Not at once: a network may just be on its way too.
        self.news_at.store(now_us() + 10_000_000, Relaxed);
        while !self.stop.load(Relaxed) {
            self.try_want();
            // Quick while someone looks for a device, seldom when all is well.
            let eager = self.want.lock().unwrap().is_some()
                || (self.watched.load(Relaxed) && self.links.read().unwrap().is_empty());
            // A phone also goes from door to door, as some hotspots do not pass on what is meant for
            // everybody. Not a computer: a company's network may take that for a break-in.
            if eager && self.about.1 != Kind::Pc {
                let nets = self.nets.lock().unwrap().clone();
                let doors = doors(&nets, round, self.find_port);
                if !doors.is_empty() {
                    self.call_out(&doors, true);
                }
            }
            if round.is_multiple_of(if eager { 3 } else { 20 }) {
                let nets = nets();
                let c = self.config();
                let met = c.friends.iter().filter_map(|f| f.addr.as_ref()?.parse::<SocketAddr>().ok());
                let met = met.filter_map(|a| match a.ip() {
                    IpAddr::V4(ip) => Some(ip),
                    _ => None,
                });
                let direct = met.chain(self.host.gateways()).collect::<Vec<_>>();
                if c.visible || eager {
                    self.call_out(&targets(&nets, direct, self.find_port), true);
                }
                *self.nets.lock().unwrap() = nets;
                self.auto(&c);
            }
            if round.is_multiple_of(2) {
                before.retain(|s, _| self.links.read().unwrap().iter().any(|l| l.session == *s));
                for l in self.links() {
                    self.look_after(&l, before.entry(l.session).or_default());
                }
            }
            if now_us() > self.news_at.load(Relaxed) && self.config.lock().unwrap().updates {
                self.news_at.store(now_us() + 24 * 3_600_000_000, Relaxed);
                self.run("news", |e| e.look_for_news());
            }
            round = round.wrapping_add(1);
            thread::sleep(Duration::from_millis(500));
        }
    }

    /// Tells the others when a battery is fuller or emptier than before.
    fn look_at_power(&self) {
        let may = self.config.lock().unwrap().batteries;
        let power = if may { self.host.power().sane() } else { Power::default() };
        if std::mem::replace(&mut *self.power.lock().unwrap(), power.clone()) != power {
            for l in self.links() {
                let _ = l.say(&Ctl::Power { power: power.clone() });
            }
        }
    }

    fn look_at_bluetooth(&self) {
        while !self.stop.load(Relaxed) {
            let now = self.host.blue();
            *self.blue.lock().unwrap() = now;
            self.look_at_power();
            // Seldom when nobody looks, but the door has to be opened again after Bluetooth was off.
            let rounds = if self.watched.load(Relaxed) { 8 } else { 40 };
            for _ in 0..rounds {
                thread::sleep(Duration::from_millis(250));
                if self.stop.load(Relaxed) || rounds == 40 && self.watched.load(Relaxed) {
                    break;
                }
            }
        }
    }

    fn look_for_news(self: &Arc<Self>) {
        let Some(answer) = self.host.fetch(news::ASK) else {
            // No internet now, as just after the computer started.
            return self.news_at.store(now_us() + 3_600_000_000, Relaxed);
        };
        let Some(new) = news::newer(&answer, env!("CARGO_PKG_VERSION")) else { return };
        // Said once. After that it stands in the settings.
        if self.config().told != new {
            self.notice(format!("zrStream {new} is out. You find it in the settings"), false);
            self.edit(|c| c.told.clone_from(&new));
        }
        *self.update.lock().unwrap() = Some(new);
    }

    /// Connect by itself to a friend that is here.
    fn auto(self: &Arc<Self>, c: &Config) {
        if self.want.lock().unwrap().is_some() {
            return;
        }
        for f in c.friends.iter().filter(|f| f.auto && f.way != Way::default()) {
            let here = self
                .found
                .lock()
                .unwrap()
                .get(&f.id)
                .is_some_and(|d| d.seen.iter().any(|s| now_us() - s.1 < 5_000_000));
            if here && self.link(&f.id).is_none() && !self.left.lock().unwrap().contains(&f.id) {
                return self.want(Some(f.id.clone()), f.name.clone(), f.way, vec![], None, None, 8);
            }
        }
    }

    /// Once a second for every link: numbers, repairs, and a sign of life.
    fn look_after(self: &Arc<Self>, l: &Arc<Link>, was: &mut (u64, u64, u64, u64)) {
        let s = &l.shared;
        let (expected, gaps) = {
            let rx = l.rx.lock().unwrap();
            (rx.expected, rx.gaps)
        };
        let (sent, got) = (l.count.sent.load(Relaxed), l.count.got.load(Relaxed));
        l.rate.0.store(((sent - was.0) * 8 / 1000) as u32, Relaxed);
        l.rate.1.store(((got - was.1) * 8 / 1000) as u32, Relaxed);
        let loss = 100. * (gaps - was.3.min(gaps)) as f32 / (expected - was.2.min(expected)).max(1) as f32;
        *was = (sent, got, expected, gaps);
        let ms = |a: &AtomicI64| a.load(Relaxed) as f32 / 1000.;
        let taking = self.speakers.lock().unwrap().contains_key(&l.session);
        // Holes made by the speaker's system are heard like those of the network.
        let holes = self.holes(l);
        let glitches = {
            let c = l.count_from.lock().unwrap();
            c.since(0, holes[0]) + c.since(1, holes[1])
        };
        let playing = taking && s.playing.load(Relaxed);
        let r = Report {
            playing,
            delay_ms: if s.synced.load(Relaxed) { (ms(&s.delay_us) + ms(&s.speaker_us)).max(0.) } else { 0. },
            held_ms: ms(&s.held_us).max(0.),
            jitter_ms: ms(&s.jitter_us),
            loss: loss.min(100.),
            glitches,
        };
        *l.mine.lock().unwrap() = r;
        let _ = l.say(&Ctl::Report(r));
        let shown = if playing { r } else { *l.theirs.lock().unwrap() };
        if shown.playing {
            let mut p = l.past.lock().unwrap();
            if p.len() >= 60 {
                p.remove(0);
            }
            p.push(shown.delay_ms);
        }
        // Pings go over UDP. When none comes back, use the connection that does work.
        let now = now_us();
        let silent = now - l.pong_at.load(Relaxed).max(l.since);
        if !l.inline.load(Relaxed) && silent > 3_500_000 {
            l.inline.store(true, Relaxed);
            let _ = l.say(&Ctl::Inline);
        }
        // What did not open may do so later: another app had it, or the system was not ready.
        let again = l.stuck.load(Relaxed) > 0 && l.stuck.fetch_add(1, Relaxed) >= 3;
        // Unplugged, or another one became the default.
        let lost_speaker = self.speakers.lock().unwrap().get(&l.session).is_some_and(|s| s.stream.lost());
        let source = l.give.lock().unwrap().as_ref().map(|g| g.0);
        let lost_ear = source.is_some_and(|s| {
            let casters = self.casters.lock().unwrap();
            casters.iter().find(|c| c.source == s).is_none_or(|c| c.lost())
        });
        if lost_speaker || lost_ear || again {
            if lost_ear {
                let _one = self.arranging.lock().unwrap();
                self.close_casters(|c| c.lost());
            }
            self.arrange(l);
            // The sound may come out of another speaker now, such as headphones just plugged in.
            if lost_ear && self.muted.load(Relaxed) {
                self.mute(true);
            }
        }
    }

    // ---- What the screen shows

    pub fn snapshot(&self) -> Snapshot {
        let now = now_us();
        let nets = self.nets.lock().unwrap().clone();
        let c = self.config();
        let links = self.links();
        let mut devices: Vec<Found> = {
            let mut found = self.found.lock().unwrap();
            // Seldom called when not eager, so do not give up on one too soon.
            for f in found.values_mut() {
                f.seen.retain(|s| now - s.1 < 25_000_000);
            }
            found.retain(|_, f| !f.seen.is_empty());
            found.values().cloned().collect()
        };
        for f in &c.friends {
            if !devices.iter().any(|d| d.id == f.id) {
                devices.push(Found {
                    id: f.id.clone(),
                    name: f.name.clone(),
                    kind: f.kind,
                    laptop: f.laptop,
                    os: String::new(),
                    roads: vec![],
                    online: false,
                    friend: true,
                    auto: f.auto,
                    linked: false,
                    seen: vec![],
                });
            }
        }
        for d in &mut devices {
            d.roads = d.seen.iter().map(|s| (road_to(s.0.ip(), &nets), s.0.ip().to_string())).collect();
            d.roads.sort();
            d.roads.dedup();
            d.linked = links.iter().any(|l| l.peer.id == d.id);
            if let Some(f) = c.friend(&d.id) {
                (d.friend, d.auto) = (true, f.auto);
            }
        }
        devices.sort_by(|a, b| {
            let rank = |d: &Found| (!d.linked, !d.online, !d.friend);
            rank(a).cmp(&rank(b)).then_with(|| a.name.cmp(&b.name))
        });
        Snapshot {
            me: Me {
                id: self.id.clone(),
                name: self.my_name(),
                kind: self.about.1,
                laptop: self.laptop,
                power: self.power.lock().unwrap().clone(),
                port: self.port,
                link: self.link_text(&nets),
            },
            devices,
            links: links.iter().map(|l| self.view(l, &nets, &c, now)).collect(),
            asks: self.asks.lock().unwrap().clone(),
            notices: self.notices.lock().unwrap().clone(),
            calling: self.want.lock().unwrap().as_ref().map(|w| Calling {
                id: w.id.clone(),
                name: w.name.clone(),
                step: w.step,
                code: w.code.clone(),
            }),
            test: self.test.lock().unwrap().clone(),
            blue: self.blue.lock().unwrap().clone(),
            update: self.update.lock().unwrap().clone().filter(|_| c.updates),
            revised: self.revised.load(Relaxed),
            nets,
        }
    }

    /// What the code to scan says: where we are, who we are, and that whoever scans it may come in.
    fn link_text(&self, nets: &[Net]) -> String {
        let at: Vec<String> = nets.iter().take(4).map(|n| n.ip.to_string()).collect();
        let name: String = self
            .my_name()
            .bytes()
            .map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") })
            .collect();
        let (key, token) = (hex(&self.public), &self.token);
        format!("zrstream://connect?h={}&p={}&k={key}&t={token}&n={name}", at.join(","), self.port)
    }

    fn view(&self, l: &Link, nets: &[Net], c: &Config, now: i64) -> LinkView {
        let mut flow = l.flow.lock().unwrap().1.clone();
        // What really goes over it.
        for lane in [&mut flow.give, &mut flow.take].into_iter().flatten() {
            lane.tuning = l.fit(lane.tuning);
        }
        let to = *l.to.lock().unwrap();
        let paused = |f: &Flow| [&f.give, &f.take].into_iter().flatten().any(|l| l.paused);
        let tx = l.give.lock().unwrap().as_ref().map(|g| g.1.now());
        let mut theirs = *l.theirs.lock().unwrap();
        // What was missing already when it was heard here.
        theirs.glitches += l.count_from.lock().unwrap().since(2, self.holes(l)[2]);
        LinkView {
            peer: l.peer.id.clone(),
            name: l.peer.name.clone(),
            kind: l.peer.kind,
            laptop: l.peer.laptop,
            os: l.peer.os.clone(),
            road: if l.air.is_some() { Road::Bluetooth } else { road_to(to.ip(), nets) },
            addr: l.air.as_ref().map_or_else(|| to.ip().to_string(), |a| a.addr.clone()),
            inline: l.inline.load(Relaxed),
            seconds: (now - l.since) / 1_000_000,
            paused: paused(&flow),
            give: flow.give.map(|lane| LaneView {
                lane,
                report: theirs,
                kbps: l.rate.0.load(Relaxed) as f32,
                now: tx,
            }),
            take: flow.take.map(|lane| LaneView {
                lane,
                report: *l.mine.lock().unwrap(),
                kbps: l.rate.1.load(Relaxed) as f32,
                now: None,
            }),
            rtt_ms: l.rtt_us.load(Relaxed) as f32 / 1000.,
            volume: self.volume_of(&l.peer.id, c),
            their_volume: *l.their_volume.lock().unwrap(),
            their_sound: l.their_sound.lock().unwrap().clone(),
            power: if c.batteries { l.their_power.lock().unwrap().clone() } else { Power::default() },
            trouble: l.trouble.lock().unwrap().clone(),
            past: l.past.lock().unwrap().clone(),
            recording: self.recordings.lock().unwrap().get(&l.peer.id).map(|r| r.seconds.load(Relaxed)),
            recorded: l.recorded.load(Relaxed),
        }
    }

    /// The sound to draw for a link: what comes in, else what goes out. Loudness left and right.
    pub fn meters(&self, peer: &str, bands: &mut [f32]) -> [f32; 2] {
        let Some(l) = self.link(peer) else {
            bands.fill(0.);
            return [0.; 2];
        };
        let draw = |m: &Meter, bands: &mut [f32]| {
            m.bands(bands);
            m.peaks()
        };
        if self.speakers.lock().unwrap().contains_key(&l.session) {
            return draw(&l.shared.meter, bands);
        }
        let source = l.give.lock().unwrap().as_ref().map(|g| g.0);
        let casters = self.casters.lock().unwrap();
        match source.and_then(|s| casters.iter().find(|c| c.source == s)) {
            Some(c) => draw(&c.meter, bands),
            None => {
                bands.fill(0.);
                [0.; 2]
            }
        }
    }
}

#[derive(Debug)]
struct Refused(String);
impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Refused {}

/// Bluetooth has no such addresses.
const NOWHERE: SocketAddr = SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 0);

fn ready(s: &Stream) -> Result<()> {
    let s = match s {
        Stream::Net(s) => s,
        Stream::Blue(b) => {
            // The line is slow at first.
            s.read_timeout(Duration::from_secs(10))?;
            let _ = b.set_write_timeout(Some(Duration::from_secs(5)));
            // The less the system takes at once, the less has to be played too late.
            let _ = b.set_send_buffer_size(1 << 13);
            return Ok(());
        }
    };
    s.set_nodelay(true)?;
    s.set_read_timeout(Some(Duration::from_secs(6)))?;
    s.set_write_timeout(Some(Duration::from_secs(3)))?;
    let _ = socket2::SockRef::from(s).set_send_buffer_size(1 << 16);
    Ok(())
}

struct Place {
    addrs: Vec<SocketAddr>,
    key: Option<Vec<u8>>,
    token: Option<String>,
    name: Option<String>,
}

/// An address as typed, or what a scanned code says.
fn parse_link(s: &str) -> Option<Place> {
    let s = s.trim();
    let Some((_, q)) = s.split_once("://connect?") else {
        let usual = |ip: IpAddr| SocketAddr::new(ip, crate::wire::PORT);
        let at = s.parse().or_else(|_| s.parse().map(usual)).ok()?;
        return Some(Place { addrs: vec![at], key: None, token: None, name: None });
    };
    let get = |k: &str| q.split('&').find_map(|p| p.strip_prefix(k)?.strip_prefix('='));
    let port: u16 = get("p")?.parse().ok()?;
    let addrs: Vec<SocketAddr> =
        get("h")?.split(',').filter_map(|h| Some(SocketAddr::new(h.parse().ok()?, port))).collect();
    let name = get("n").map(|n| {
        let mut out = vec![];
        let mut b = n.bytes();
        while let Some(c) = b.next() {
            let code = |a: Option<u8>| a.and_then(|a| (a as char).to_digit(16));
            out.push(match c {
                b'%' => (code(b.next()).unwrap_or(2) * 16 + code(b.next()).unwrap_or(0)) as u8,
                c => c,
            });
        }
        String::from_utf8_lossy(&out).into_owned()
    });
    if addrs.is_empty() {
        return None;
    }
    Some(Place { addrs, key: get("k").and_then(unhex), token: get("t").map(str::to_owned), name })
}
