//! What the whole window looks at: the engine, a fresh picture of it, and the settings.

use crate::float::Float;
use crate::osd::Osd;
use crate::ui::*;
use serde_json::json;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Instant;
use zrstream_core::dsp::SoundConfig;
use zrstream_core::engine::{Command, Engine, LinkView, Snapshot};
use zrstream_core::host::Devices;
use zrstream_core::model::{Kind, Level, Source, Way};
use zrstream_core::store::Config;

struct Handle(Entity<Hub>);
impl Global for Handle {}

pub fn hub(cx: &App) -> Entity<Hub> {
    cx.global::<Handle>().0.clone()
}

pub fn look(cx: &App) -> &Look {
    &cx.global::<Handle>().0.read(cx).look
}

pub fn config(cx: &App) -> &Config {
    &cx.global::<Handle>().0.read(cx).config
}

pub fn level(cx: &App) -> Level {
    config(cx).level
}

/// Change settings: saved, and followed by running sound at once.
pub fn edit(cx: &mut App, f: impl FnOnce(&mut Config)) {
    hub(cx).update(cx, |h, cx| {
        h.engine.edit(f);
        h.config = h.engine.config();
        cx.notify();
    });
}

/// The equaliser, balance and all that where the sound is heard: here, or on the other device.
pub fn sound(cx: &App) -> SoundConfig {
    let h = hub(cx);
    let h = h.read(cx);
    h.link().and_then(|l| l.sound_there()).unwrap_or(&h.config.sound).clone()
}

pub fn sound_there(cx: &App) -> bool {
    hub(cx).read(cx).link().is_some_and(|l| l.sound_there().is_some())
}

pub fn edit_sound(cx: &mut App, f: impl FnOnce(&mut SoundConfig)) {
    let mut s = sound(cx);
    f(&mut s);
    if !sound_there(cx) {
        return edit(cx, |c| c.sound = s);
    }
    hub(cx).update(cx, |h, cx| {
        let Some(peer) = h.link().map(|l| l.peer.clone()) else { return };
        // The next change may come before the next picture.
        if let Some(l) = h.snap.links.iter_mut().find(|l| l.peer == peer) {
            l.their_sound = Some(s.clone());
        }
        h.engine.send(Command::TheirSound { peer, sound: s });
        cx.notify();
    });
}

pub fn edit_look(cx: &mut App, f: impl FnOnce(&mut Look)) {
    let l = hub(cx).update(cx, |h, cx| {
        f(&mut h.look);
        let v = h.look.to_json();
        h.engine.edit(|c| {
            c.look.insert("pc".into(), v);
        });
        h.config = h.engine.config();
        cx.notify();
        h.look.clone()
    });
    crate::theme::apply(&l, cx);
}

/// Words about the other device, written for a phone. Before one is connected it can be anything.
pub fn their(text: &str, cx: &App) -> SharedString {
    let h = hub(cx);
    let h = h.read(cx);
    match h.link().map(|l| l.kind) {
        None => reword(text, "other device", "Other device"),
        Some(Kind::Tablet) => reword(text, "tablet", "Tablet"),
        Some(Kind::Pc) => reword(text, "other PC", "Other PC"),
        Some(Kind::Phone) => text.into(),
    }
    .into()
}

fn reword(text: &str, small: &str, big: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find("hone") {
        let (start, first) = match rest[..i].chars().next_back() {
            Some(c @ ('p' | 'P')) => (i - 1, c),
            _ => (i, ' '),
        };
        // A microphone stays one, and so do headphones.
        let alone = first != ' ' && !rest[..start].ends_with(char::is_alphabetic);
        if alone {
            out += &rest[..start];
            out += if first == 'P' { big } else { small };
        } else {
            out += &rest[..i + 4];
        }
        rest = &rest[i + 4..];
    }
    out + rest
}

pub fn send(cx: &App, c: Command) {
    hub(cx).read(cx).engine.send(c);
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Mood {
    #[default]
    System,
    Light,
    Dark,
}

/// How sound is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Visual {
    #[default]
    Waves,
    Bars,
    Dots,
    Calm,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub mood: Mood,
    pub accent: String,
    pub base: String,
    pub frosted: bool,
    pub animations: bool,
    pub scale: f32,
    /// Go on beside the clock when the window is closed.
    pub tray: bool,
    pub visual: Visual,
    pub mode: Mode,
    pub seen_welcome: bool,
    /// The devices are to be seen on Home.
    pub pane: bool,
    /// The way to connect whose steps are to be seen.
    pub by: By,
    /// Do not say again that the enhancements of Windows can add a crackle.
    pub crackle_known: bool,
    /// Turn the enhancements of Windows off while a device is connected.
    pub plain: bool,
    /// Shortcuts that work everywhere, by what they do. See keys.rs.
    pub keys: BTreeMap<String, String>,
    pub float: Float,
    pub osd: Osd,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            mood: Mood::System,
            accent: "Ember".into(),
            base: "Ink".into(),
            frosted: false,
            animations: true,
            scale: 1.,
            tray: false,
            visual: Visual::Waves,
            mode: Mode::Play,
            seen_welcome: false,
            pane: true,
            by: By::Wifi,
            crackle_known: false,
            plain: false,
            keys: BTreeMap::new(),
            float: Float::default(),
            osd: Osd::default(),
        }
    }
}

const MOODS: [Mood; 3] = [Mood::System, Mood::Light, Mood::Dark];
pub const VISUALS: [Visual; 4] = [Visual::Waves, Visual::Bars, Visual::Dots, Visual::Calm];

impl Look {
    fn to_json(&self) -> serde_json::Value {
        let at = |i: Option<usize>| i.unwrap_or(0);
        json!({
            "mood": at(MOODS.iter().position(|m| *m == self.mood)),
            "accent": self.accent, "base": self.base, "frosted": self.frosted,
            "animations": self.animations, "scale": self.scale, "tray": self.tray,
            "visual": at(VISUALS.iter().position(|m| *m == self.visual)),
            "mode": at(MODES.iter().position(|m| *m == self.mode)),
            "seen_welcome": self.seen_welcome, "pane": self.pane,
            "by": at(BYS.iter().position(|b| *b == self.by)),
            "crackle_known": self.crackle_known, "plain": self.plain, "keys": self.keys,
            "float": self.float.to_json(), "osd": self.osd.to_json(),
        })
    }

    pub fn of(c: &Config) -> Self {
        let mut l = Self::default();
        let Some(v) = c.look.get("pc") else { return l };
        let text = |k: &str, d: &mut String| v[k].as_str().map(|s| *d = s.into());
        let flag = |k: &str, d: &mut bool| v[k].as_bool().map(|b| *d = b);
        let index = |k: &str| v[k].as_u64().unwrap_or(0) as usize;
        text("accent", &mut l.accent);
        text("base", &mut l.base);
        flag("frosted", &mut l.frosted);
        flag("animations", &mut l.animations);
        flag("tray", &mut l.tray);
        flag("seen_welcome", &mut l.seen_welcome);
        flag("pane", &mut l.pane);
        flag("crackle_known", &mut l.crackle_known);
        flag("plain", &mut l.plain);
        l.keys = serde_json::from_value(v["keys"].clone()).unwrap_or_default();
        l.float = Float::of(&v["float"]);
        l.osd = Osd::of(&v["osd"]);
        l.scale = v["scale"].as_f64().map_or(1., |s| (s as f32).clamp(0.8, 1.6));
        l.mood = MOODS.get(index("mood")).copied().unwrap_or_default();
        l.visual = VISUALS.get(index("visual")).copied().unwrap_or_default();
        l.by = BYS.get(index("by")).copied().unwrap_or(By::Wifi);
        l.mode = MODES.get(index("mode")).copied().unwrap_or(Mode::Play);
        l
    }
}

/// A way to connect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    /// Any network, also a wired one.
    Wifi,
    Bluetooth,
    Cable,
}

pub const BYS: [By; 3] = [By::Wifi, By::Bluetooth, By::Cable];

impl By {
    pub fn face(self) -> (&'static str, IconName, &'static str) {
        match self {
            By::Wifi => ("by-wifi", IconName::Wifi, "Wi-Fi"),
            By::Bluetooth => ("by-bluetooth", IconName::Bluetooth, "Bluetooth"),
            By::Cable => ("by-cable", IconName::Usb, "Cable"),
        }
    }

    /// What it is good for.
    pub fn line(self) -> &'static str {
        match self {
            By::Wifi => "Little delay and the best sound. Good for most things.",
            By::Bluetooth => "Needs no network. More delay, so best for music.",
            By::Cable => "The steadiest of all. Good for games.",
        }
    }
}

/// What the person wants to do, seen from this computer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// This computer's sound on the phone.
    Play,
    /// The phone as a microphone.
    Mic,
    /// The phone's sound here.
    Hear,
    /// Both: hear on the phone and speak into it.
    Headset,
    /// This computer's microphone on the phone.
    Talk,
}

pub const MODES: [Mode; 5] = [Mode::Play, Mode::Mic, Mode::Hear, Mode::Headset, Mode::Talk];

impl Mode {
    pub fn way(self) -> Way {
        let (give, take) = match self {
            Mode::Play => (Some(Source::System), None),
            Mode::Mic => (None, Some(Source::Mic)),
            Mode::Hear => (None, Some(Source::System)),
            Mode::Headset => (Some(Source::System), Some(Source::Mic)),
            Mode::Talk => (Some(Source::Mic), None),
        };
        Way { give, take }
    }

    pub fn of(l: &LinkView) -> Option<Mode> {
        let s = |l: &Option<zrstream_core::engine::LaneView>| l.as_ref().map(|l| l.lane.source);
        let w = Way { give: s(&l.give), take: s(&l.take) };
        MODES.into_iter().find(|m| m.way() == w)
    }

    pub fn name(self) -> &'static str {
        match self {
            Mode::Play => "Play there",
            Mode::Mic => "Use its mic",
            Mode::Hear => "Listen here",
            Mode::Headset => "Headset",
            Mode::Talk => "Be its mic",
        }
    }

    pub fn line(self) -> &'static str {
        match self {
            Mode::Play => "Hear this computer on the phone",
            Mode::Mic => "Speak into the phone",
            Mode::Hear => "Hear the phone on this computer",
            Mode::Headset => "Hear and speak on the phone",
            Mode::Talk => "Hear this room on the phone",
        }
    }

    pub fn icon(self) -> IconName {
        match self {
            Mode::Play => IconName::Speaker,
            Mode::Mic => IconName::Mic,
            Mode::Hear => IconName::Volume2,
            Mode::Headset => IconName::Headphones,
            Mode::Talk => IconName::Radio,
        }
    }

    pub fn has_mic(self) -> bool {
        self.way().take == Some(Source::Mic)
    }
}

pub fn kind_icon(k: Kind, laptop: bool) -> IconName {
    match k {
        Kind::Pc if laptop => IconName::Laptop,
        Kind::Phone => IconName::Smartphone,
        Kind::Tablet => IconName::Tablet,
        Kind::Pc => IconName::Monitor,
    }
}

/// Of this computer.
pub fn own_icon(cx: &App) -> IconName {
    kind_icon(Kind::Pc, hub(cx).read(cx).snap.me.laptop)
}

/// So long a device may be gone before it counts as disconnected, see `Hub::wants_plain`.
const BACK_SOON: Duration = Duration::from_secs(5);

pub struct Hub {
    pub engine: Arc<Engine>,
    pub snap: Snapshot,
    seen: String,
    pub config: Config,
    pub look: Look,
    pub devices: Devices,
    /// The system works on what programs play, see effects.rs.
    pub enhanced: bool,
    /// Windows does not let us turn that off.
    pub stubborn: bool,
    /// When someone was connected last.
    company: Option<Instant>,
    /// The device on the stage, when more than one is connected.
    pub picked: Option<String>,
    /// Looking for a phone on the cable, and what came of it.
    pub cable: Option<Result<(), String>>,
    /// The shortcut whose new keys are to be pressed now.
    pub pressing: Option<&'static str>,
    /// Shortcuts that another program has already.
    pub refused: Vec<String>,
    /// The settings are open, where the floating numbers are arranged.
    pub arranging: bool,
}

impl Hub {
    pub fn link(&self) -> Option<&LinkView> {
        let all = &self.snap.links;
        all.iter().find(|l| Some(&l.peer) == self.picked.as_ref()).or(all.first())
    }

    /// What all programs play is on its way to someone, so what the system does to it matters.
    fn sends_programs(&self) -> bool {
        self.config.capture.is_none() && self.snap.links.iter().any(|l| !l.paused && hears_us(l))
    }

    /// Worth saying that the enhancements of Windows can add a crackle.
    pub fn may_crackle(&self) -> bool {
        // Once they are to be off, only if Windows refuses.
        let left_to_say = !self.look.plain || self.stubborn;
        self.enhanced && !self.look.crackle_known && left_to_say && self.sends_programs()
    }

    /// Whether the enhancements of Windows are to be off now. Every change of them interrupts the sound
    /// for a moment, so not for a connection that breaks and is back at once.
    pub fn wants_plain(&mut self, now: Instant) -> bool {
        if !self.snap.links.is_empty() {
            self.company = Some(now);
        }
        self.look.plain && self.company.is_some_and(|t| now - t < BACK_SOON)
    }

    /// The device whose loudness this computer's volume shows while it is quiet here.
    #[cfg(windows)]
    fn hearer(&self) -> Option<&LinkView> {
        self.link().filter(|l| hears_us(l)).or_else(|| self.snap.links.iter().find(|l| hears_us(l)))
    }

    /// Take a new picture, and say whether anything changed.
    pub fn refresh(&mut self) -> bool {
        self.snap = self.engine.snapshot();
        let now = serde_json::to_string(&self.snap).unwrap_or_default();
        let new = now != self.seen;
        self.seen = now;
        let config = self.engine.config();
        let changed = config != self.config;
        self.config = config;
        new || changed
    }
}

pub fn init(engine: Arc<Engine>, cx: &mut App) {
    let config = engine.config();
    let look = Look::of(&config);
    crate::theme::init(&look, cx);
    let h = cx.new(|_| Hub {
        snap: engine.snapshot(),
        seen: String::new(),
        devices: Devices::default(),
        enhanced: false,
        stubborn: false,
        company: None,
        engine,
        config,
        look,
        picked: None,
        cable: None,
        pressing: None,
        refused: vec![],
        arranging: false,
    });
    cx.set_global(Handle(h));
}

/// While this computer is quiet, its volume is that of the devices that play its sound.
#[cfg(windows)]
fn pass_on_volume(cx: &mut App) {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    crate::quiet::on_turn(tx);
    cx.spawn(async move |cx| {
        while let Some(turn) = rx.recv().await {
            cx.update(|cx| {
                hub(cx).update(cx, |h, cx| {
                    let shown = h.hearer().map(|l| l.peer.clone());
                    for l in h.snap.links.iter_mut().filter(|l| hears_us(l)) {
                        // Several keep their difference.
                        let was = l.their_volume.unwrap_or(1.);
                        let v = if Some(&l.peer) == shown.as_ref() { turn.to } else { was + turn.by };
                        let v = v.clamp(0., 1.);
                        // The next turn may come before the next picture.
                        l.their_volume = Some(v);
                        h.engine.send(Command::TheirVolume { peer: l.peer.clone(), v });
                    }
                    cx.notify();
                })
            });
        }
    })
    .detach();
}

fn hears_us(l: &LinkView) -> bool {
    l.give.as_ref().is_some_and(|g| g.lane.source.has_system())
}

/// Look at the engine several times a second. Not in tests, where time stands still.
pub fn follow(cx: &mut App) {
    #[cfg(windows)]
    pass_on_volume(cx);
    cx.spawn(async move |cx| {
        loop {
            cx.update(|cx| {
                hub(cx).update(cx, |h, cx| {
                    if h.refresh() {
                        cx.notify();
                    }
                    #[cfg(windows)]
                    crate::quiet::STAY.store(h.config.mute_after, std::sync::atomic::Ordering::Relaxed);
                    #[cfg(windows)]
                    if let Some(l) = h.hearer() {
                        crate::osd::other(&l.name);
                        crate::quiet::show(l.their_volume.unwrap_or(1.));
                    }
                })
            });
            cx.background_executor().timer(Duration::from_millis(120)).await;
        }
    })
    .detach();
    look_for_devices(cx);
    look_for_enhancements(cx);
    keep_plain(cx);
}

/// The enhancements of Windows are off while someone is connected, if that is wanted.
fn keep_plain(cx: &mut App) {
    cx.spawn(async move |cx| {
        loop {
            let (e, on) =
                cx.update(|cx| hub(cx).update(cx, |h, _| (h.engine.clone(), h.wants_plain(Instant::now()))));
            let fine = cx.background_executor().spawn(async move { e.plain(on) }).await;
            cx.update(|cx| {
                hub(cx).update(cx, |h, cx| {
                    if on && h.stubborn == fine {
                        h.stubborn = !fine;
                        cx.notify();
                    }
                })
            });
            cx.background_executor().timer(Duration::from_millis(300)).await;
        }
    })
    .detach();
}

/// Every now and then, and only while the answer matters. Someone may be changing it right now.
fn look_for_enhancements(cx: &mut App) {
    cx.spawn(async move |cx| {
        loop {
            let ask = cx.update(|cx| {
                let h = hub(cx).read(cx);
                (h.sends_programs() && !h.look.crackle_known).then(|| h.engine.clone())
            });
            if let Some(e) = ask {
                let on = cx.background_executor().spawn(async move { e.enhanced() }).await;
                cx.update(|cx| {
                    hub(cx).update(cx, |h, cx| {
                        if h.enhanced != on {
                            h.enhanced = on;
                            cx.notify();
                        }
                    })
                });
            }
            cx.background_executor().timer(Duration::from_secs(2)).await;
        }
    })
    .detach();
}

/// Asking for speakers takes a while on some computers.
pub fn look_for_devices(cx: &mut App) {
    let e = hub(cx).read(cx).engine.clone();
    cx.spawn(async move |cx| {
        let d = cx.background_executor().spawn(async move { e.devices() }).await;
        cx.update(|cx| {
            hub(cx).update(cx, |h, cx| {
                if h.devices != d {
                    h.devices = d;
                    cx.notify();
                }
            })
        });
    })
    .detach();
}

/// Do this with the device on the stage, or have it ready for the next one.
pub fn choose(m: Mode, cx: &mut App) {
    edit_look(cx, |l| l.mode = m);
    if m.has_mic() {
        find_cable(cx);
    }
    if let Some(peer) = hub(cx).read(cx).link().map(|l| l.peer.clone()) {
        send(cx, Command::Way { peer, way: m.way() });
    }
}

/// Whether the quality settings that count now are those for microphones.
pub fn for_voice(cx: &App) -> bool {
    let link = hub(cx).read(cx).link().map(Mode::of);
    matches!(link.unwrap_or(Some(look(cx).mode)), Some(Mode::Mic | Mode::Talk))
}

/// The phone's microphone belongs in a virtual cable, if there is one, so other apps can use it.
fn find_cable(cx: &mut App) {
    if config(cx).mic_speaker.is_none()
        && let Some(d) = hub(cx).read(cx).devices.speakers.iter().find(|d| d.cable)
    {
        let id = d.id.clone();
        edit(cx, |c| c.mic_speaker = Some(id));
    }
}

pub fn connect(id: String, cx: &mut App) {
    let way = look(cx).mode.way();
    if look(cx).mode.has_mic() {
        find_cable(cx);
    }
    hub(cx).update(cx, |h, _| h.picked = Some(id.clone()));
    send(cx, Command::Connect { id, way });
}

/// Call a paired device, for sound over Bluetooth instead of a network.
pub fn bluetooth(addr: String, cx: &mut App) {
    let mode = look(cx).mode;
    if mode.has_mic() {
        find_cable(cx);
    }
    send(cx, Command::Bluetooth { addr, way: mode.way() });
}

/// Find the phone on the cable, and connect through that.
pub fn use_cable(cx: &mut App) {
    hub(cx).update(cx, |h, cx| {
        h.cable = Some(Ok(()));
        cx.notify();
    });
    let way = look(cx).mode.way();
    cx.spawn(async move |cx| {
        let r = cx.background_executor().spawn(async { crate::adb::bridge() }).await;
        cx.update(|cx| {
            hub(cx).update(cx, |h, cx| {
                h.cable = match r {
                    Ok(at) => {
                        h.engine.send(Command::Open { at, way });
                        None
                    }
                    Err(e) => Some(Err(format!("{e:#}"))),
                };
                cx.notify();
            })
        });
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::reword;

    #[test]
    fn a_tablet_is_not_called_a_phone() {
        let r = |t| reword(t, "tablet", "Tablet");
        assert_eq!(r("Phone here"), "Tablet here");
        assert_eq!(r("The phone's microphone and headphones"), "The tablet's microphone and headphones");
        assert_eq!(reword("On the phone", "other PC", "Other PC"), "On the other PC");
        assert_eq!(r("honey, no telephone"), "honey, no telephone");
    }
}
