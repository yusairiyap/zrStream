//! What is remembered between starts: one JSON file.

use crate::crypt::{hex, id_of, new_key, unhex};
use crate::dsp::{MicConfig, SoundConfig};
use crate::model::{CUSTOM, Kind, Lane, Level, Source, Tuning, Way, preset};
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
    /// It may switch this device's microphone or sound on without asking.
    pub may_listen: bool,
    /// Connect as soon as it is there.
    pub auto: bool,
    /// What was used last.
    pub way: Way,
    pub volume: Option<f32>,
    /// Where it was last.
    pub addr: Option<String>,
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
    pub visible: bool,
    /// Try again when the connection breaks.
    pub reconnect: bool,
    pub port: u16,
    pub friends: Vec<Friend>,
    /// Ask once a day whether there is a newer version.
    pub updates: bool,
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
            visible: true,
            reconnect: true,
            port: crate::wire::PORT,
            friends: vec![],
            updates: true,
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

    /// The lane for a source, tuned as the person likes it.
    pub fn lane(&self, source: Source) -> Lane {
        let id = if source == Source::Mic { &self.voice } else { &self.music };
        Lane { source, preset: id.clone(), tuning: self.tuning(id), paused: false }
    }

    pub fn friend(&self, id: &str) -> Option<&Friend> {
        self.friends.iter().find(|f| f.id == id)
    }

    pub fn friend_mut(&mut self, id: &str) -> Option<&mut Friend> {
        self.friends.iter_mut().find(|f| f.id == id)
    }

    /// The person's own version of a preset, made when there is none yet.
    pub fn make_own(&mut self, from: &str) -> String {
        if let Some(o) = self.own.iter().find(|o| o.id == from) {
            return o.id.clone();
        }
        let tuning = self.tuning(from);
        let mut n = self.own.len() + 1;
        while self.own.iter().any(|o| o.id == format!("{CUSTOM}-{n}")) {
            n += 1;
        }
        let id = format!("{CUSTOM}-{n}");
        let name = preset(from).map_or("Mine".into(), |p| format!("My {}", p.name.to_lowercase()));
        self.own.push(Own { id: id.clone(), name, tuning });
        id
    }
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
        // Only a few fields, as an older version might have written.
        let old: Config = serde_json::from_str(r#"{"name":"x","sound":{"volume":0.5}}"#).unwrap();
        assert_eq!((old.sound.volume, old.visible), (0.5, true));
        fs::remove_dir_all(&dir).unwrap();
    }
}
