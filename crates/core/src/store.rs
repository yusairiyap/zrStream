//! What is remembered between starts: one JSON file.

use crate::crypt::{hex, id_of, new_key, unhex};
use crate::dsp::{MicConfig, SoundConfig};
use crate::model::{CUSTOM, Kind, Lane, Level, PRESETS, Source, Tuning, Way, preset};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// A tuning the person made.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Own {
    pub id: String,
    pub name: String,
    pub tuning: Tuning,
}

/// A device that was let in once.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Friend {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub laptop: bool,
    /// It may switch this device's microphone or sound on without asking.
    pub may_listen: bool,
    /// Connect as soon as it is there.
    pub auto: bool,
    /// What was used last.
    pub way: Way,
    pub volume: Option<f32>,
    /// Where it was last.
    pub addr: Option<String>,
    /// Its Bluetooth address, if that is how it was connected last.
    pub blue: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Empty is the device's own name.
    pub name: String,
    /// Not shown to anyone.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub key: String,
    pub level: Level,
    /// The preset for what devices play, and the one for microphones.
    pub music: String,
    pub voice: String,
    pub own: Vec<Own>,
    pub sound: SoundConfig,
    pub mic: MicConfig,
    /// Device names, or none for what the system uses.
    pub speaker: Option<String>,
    pub microphone: Option<String>,
    /// The speaker whose sound is sent.
    pub capture: Option<String>,
    /// Where a phone's microphone is played, such as a virtual cable.
    pub mic_speaker: Option<String>,
    /// Silence the speakers here while their sound goes elsewhere.
    pub mute_here: bool,
    /// And leave them silent afterwards.
    pub mute_after: bool,
    pub visible: bool,
    /// Try again when the connection breaks.
    pub reconnect: bool,
    pub port: u16,
    pub friends: Vec<Friend>,
    /// Ask once a day whether there is a newer version.
    pub updates: bool,
    /// Devices show each other how full their batteries are, and those of earbuds.
    pub batteries: bool,
    /// The one the person was told about.
    pub told: String,
    /// Belongs to the apps: colours, motion and so on.
    pub look: BTreeMap<String, serde_json::Value>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            name: String::new(),
            key: String::new(),
            level: Level::Basic,
            music: "auto".into(),
            voice: "voice".into(),
            own: vec![],
            sound: SoundConfig::default(),
            mic: MicConfig::default(),
            speaker: None,
            microphone: None,
            capture: None,
            mic_speaker: None,
            mute_here: false,
            mute_after: false,
            visible: true,
            reconnect: true,
            port: crate::wire::PORT,
            friends: vec![],
            updates: true,
            batteries: true,
            told: String::new(),
            look: BTreeMap::new(),
        }
    }
}

impl Config {
    pub fn tuning(&self, id: &str) -> Tuning {
        let own = self.own.iter().find(|o| o.id == id).map(|o| o.tuning);
        own.or(preset(id).map(|p| p.tuning)).unwrap_or_default().sane()
    }

    /// What a setting of this preset goes back to: the preset it was made from, as its name says,
    /// or the usual one.
    pub fn origin(&self, id: &str, voice: bool) -> Tuning {
        let name = self.own.iter().find(|o| o.id == id).map(|o| o.name.to_lowercase());
        let from = name.and_then(|n| PRESETS.iter().find(|p| n == format!("my {}", p.name.to_lowercase())));
        let usual = if voice { "voice" } else { "auto" };
        from.or(preset(id)).or(preset(usual)).map(|p| p.tuning).unwrap_or_default()
    }

    /// The lane for a source, tuned as the person likes it.
    pub fn lane(&self, source: Source) -> Lane {
        let id = if source == Source::Mic { &self.voice } else { &self.music };
        let name = self.own.iter().find(|o| o.id == *id).map(|o| o.name.clone()).unwrap_or_default();
        Lane { source, preset: id.clone(), name, tuning: self.tuning(id), paused: false }
    }

    /// Use the preset the other device chose, so both show the same. One that a person made comes
    /// along with it.
    pub fn adopt(&mut self, lane: &Lane) {
        let id = &lane.preset;
        if *id == self.lane(lane.source).preset
            && self.lane(lane.source) == (Lane { paused: false, ..lane.clone() })
        {
            return;
        }
        if preset(id).is_none() {
            if !id.starts_with(CUSTOM) || id.len() > 40 {
                return;
            }
            let name: String = lane.name.chars().take(24).collect();
            if let Some(o) = self.own.iter_mut().find(|o| o.id == *id) {
                o.tuning = lane.tuning;
                if !name.is_empty() {
                    o.name = name;
                }
            } else if self.own.len() < 50 {
                let name = if name.is_empty() { "Mine".into() } else { name };
                // Both devices made one out of the same preset. The newer one takes its place.
                if let Some(old) = self.own.iter().rposition(|o| o.name == name && is_usual(&name)) {
                    let old = self.own.remove(old).id;
                    self.instead(&old, id);
                }
                self.own.push(Own { id: id.clone(), name, tuning: lane.tuning });
            } else {
                return;
            }
        }
        let mine = if lane.source == Source::Mic { &mut self.voice } else { &mut self.music };
        mine.clone_from(id);
    }

    /// Whatever used the first preset uses the second.
    fn instead(&mut self, old: &str, new: &str) {
        for used in [&mut self.music, &mut self.voice] {
            if used == old {
                *used = new.into();
            }
        }
    }

    /// Without this preset, which may be in use.
    pub fn remove_own(&mut self, id: &str) {
        self.own.retain(|o| o.id != id);
        for (used, usual) in [(&mut self.music, "auto"), (&mut self.voice, "voice")] {
            if used == id {
                *used = usual.into();
            }
        }
    }

    /// Names that count up are the same on two devices, but mean something else on each.
    fn name_apart(&mut self) {
        for i in 0..self.own.len() {
            let o = &mut self.own[i];
            let n = o.id.strip_prefix(CUSTOM).and_then(|n| n.strip_prefix('-')).unwrap_or_default();
            if n.len() < 4 && n.parse::<u32>().is_ok() {
                let new = new_id();
                let old = std::mem::replace(&mut o.id, new.clone());
                self.instead(&old, &new);
            }
        }
    }

    pub fn friend(&self, id: &str) -> Option<&Friend> {
        self.friends.iter().find(|f| f.id == id)
    }

    pub fn friend_mut(&mut self, id: &str) -> Option<&mut Friend> {
        self.friends.iter_mut().find(|f| f.id == id)
    }

    /// The person's own version of a preset, starting out the same. There is one of each: starting
    /// anew from a preset takes the place of the last one, unless that got a name of its own.
    pub fn make_own(&mut self, from: &str) -> String {
        if let Some(o) = self.own.iter().find(|o| o.id == from) {
            return o.id.clone();
        }
        let tuning = self.tuning(from);
        let name = preset(from).map_or("Mine".into(), |p| usual_name(p.name));
        if let Some(o) = self.own.iter_mut().rfind(|o| o.name == name) {
            o.tuning = tuning;
            return o.id.clone();
        }
        let id = new_id();
        self.own.push(Own { id: id.clone(), name, tuning });
        id
    }
}

/// What someone's version of a preset is called at first.
fn usual_name(of: &str) -> String {
    format!("My {}", of.to_lowercase())
}

fn is_usual(name: &str) -> bool {
    PRESETS.iter().any(|p| usual_name(p.name) == name)
}

/// For a preset someone made. No other device has the same one.
fn new_id() -> String {
    format!("{CUSTOM}-{}", hex(&crate::crypt::random::<4>()))
}

pub struct Store {
    file: PathBuf,
}

impl Store {
    /// The settings, with a key made on the first start.
    pub fn open(dir: &Path) -> Result<(Self, Config)> {
        fs::create_dir_all(dir).with_context(|| format!("make {}", dir.display()))?;
        let s = Self { file: dir.join("zrstream.json") };
        let mut c: Config = match fs::read(&s.file) {
            Ok(b) => serde_json::from_slice(&b).unwrap_or_else(|_| {
                // Do not lose what could not be read.
                let _ = fs::rename(&s.file, s.file.with_extension("broken.json"));
                Config::default()
            }),
            Err(_) => Config::default(),
        };
        c.name_apart();
        if unhex(&c.key).is_none_or(|k| k.len() != 64) {
            let (private, public) = new_key();
            c.key = hex(&private) + &hex(&public);
            s.save(&c)?;
        }
        Ok((s, c))
    }

    pub fn save(&self, c: &Config) -> Result<()> {
        // A full disk or a crash must not leave half a file.
        let new = self.file.with_extension("new");
        let mut open = fs::OpenOptions::new();
        open.write(true).create(true).truncate(true);
        // The key in it is this device's identity.
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
        let mut f = open.open(&new)?;
        std::io::Write::write_all(&mut f, &serde_json::to_vec_pretty(c)?)?;
        drop(f);
        fs::rename(&new, &self.file)?;
        Ok(())
    }
}

/// Private key, public key and id.
pub fn identity(c: &Config) -> (Vec<u8>, Vec<u8>, String) {
    let k = unhex(&c.key).unwrap_or_default();
    let (private, public) = k.split_at(32.min(k.len()));
    (private.to_vec(), public.to_vec(), id_of(public))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_keeps_who_it_is_and_reads_old_files() {
        let dir = std::env::temp_dir().join(format!("zrstream-store-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let (s, mut c) = Store::open(&dir).unwrap();
        let id = identity(&c).2;
        c.music = c.make_own("game");
        c.own[0].tuning.buffer_ms = 9;
        s.save(&c).unwrap();
        let again = Store::open(&dir).unwrap().1;
        assert_eq!((identity(&again).2, again.lane(Source::System).tuning.buffer_ms), (id, 9));
        let from = |id: &str| crate::model::preset(id).unwrap().tuning;
        assert_eq!((c.origin(&c.music, false), c.origin("hifi", false)), (from("game"), from("hifi")));
        c.own[0].name = "For the car".into();
        assert_eq!((c.origin(&c.music, false), c.origin(&c.music, true)), (from("auto"), from("voice")));
        // Another device's preset comes along, and goes along with its changes.
        let mut other = Config::default();
        other.adopt(&again.lane(Source::System));
        assert_eq!(other.lane(Source::System), again.lane(Source::System));
        assert_eq!(other.own[0].name, "My gaming");
        other.adopt(&Config::default().lane(Source::System));
        assert_eq!((&*other.music, other.own.len()), ("auto", 1));
        // One of each, whichever device it was made on, until it gets a name.
        let mut c = Config::default();
        c.music = c.make_own("game");
        c.own[0].tuning.buffer_ms = 9;
        c.voice = c.music.clone();
        assert_eq!((c.make_own("game"), c.own[0].tuning), (c.own[0].id.clone(), from("game")));
        c.adopt(&again.lane(Source::System));
        assert_eq!((c.own.len(), &c.music, &c.voice), (1, &again.music, &again.music));
        c.own[0].name = "For the car".into();
        assert!(c.make_own("game") != c.music && c.own.len() == 2);
        c.remove_own(&again.music);
        assert_eq!((&*c.music, &*c.voice, c.own.len()), ("auto", "voice", 1));
        // Two devices counted up on their own.
        let mut old = Config { music: "custom-1".into(), ..Config::default() };
        old.own.push(Own { id: "custom-1".into(), name: "x".into(), tuning: Tuning::default() });
        old.name_apart();
        assert!(old.music == old.own[0].id && old.music.len() > 10, "{}", old.music);
        // Only a few fields, as an older version might have written.
        let old: Config = serde_json::from_str(r#"{"name":"x","sound":{"volume":0.5}}"#).unwrap();
        assert_eq!((old.sound.volume, old.visible), (0.5, true));
        fs::remove_dir_all(&dir).unwrap();
    }
}
