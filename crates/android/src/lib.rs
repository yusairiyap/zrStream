//! The core as Android sees it: `Core.kt` calls in with JSON, and sound goes straight between
//! the core and AAudio without passing through Kotlin.
#![cfg(target_os = "android")]

mod sound;

use anyhow::Context;
use jni::objects::{GlobalRef, JByteBuffer, JClass, JFloatArray, JObject, JString, JValue};
use jni::sys::{jboolean, jint, jstring};
use jni::{JNIEnv, JavaVM};
use std::fs::File;
use std::net::Ipv4Addr;
use std::os::fd::{FromRawFd, OwnedFd, RawFd};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};
use zrstream_core::blue::{Blue, Paired, Radio};
use zrstream_core::dsp::BANDS;
use zrstream_core::engine::Engine;
use zrstream_core::host::{
    Busy, Devices, Ear, Enter, Host, Listen, MakeListen, MakeRender, NeedsYes, Running,
};
use zrstream_core::model::{Kind, PRESETS, Power};
use zrstream_core::wire::MediaKey;

static ENGINE: OnceLock<Arc<Engine>> = OnceLock::new();
/// Who takes what the phone plays. Kotlin records it, as only it may.
static EAR: Mutex<Option<Listen>> = Mutex::new(None);
/// Who called over Bluetooth goes in here.
static DOOR: OnceLock<Enter> = OnceLock::new();
/// Let the phone take out its own loudspeaker from the microphone. Takes longer.
static ECHO: AtomicBool = AtomicBool::new(false);

struct Phone {
    about: (String, Kind, String),
    vm: JavaVM,
    /// `Core.Host` in Kotlin.
    host: GlobalRef,
}

impl Phone {
    fn call<T>(&self, f: impl FnOnce(&mut JNIEnv, &JObject) -> jni::errors::Result<T>) -> Option<T> {
        let mut env = self.vm.attach_current_thread_as_daemon().ok()?;
        // Threads of ours never go back to Java, so nothing else would free these.
        let r = env.with_local_frame(8, |env| f(env, self.host.as_obj()));
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_describe();
            let _ = env.exception_clear();
        }
        r.ok()
    }

    fn yes(&self, method: &str) -> bool {
        self.call(|e, h| e.call_method(h, method, "()Z", &[])?.z()).unwrap_or(false)
    }

    fn tell(&self, method: &str, on: bool) {
        self.call(|e, h| e.call_method(h, method, "(Z)V", &[JValue::Bool(on as jboolean)])?.v());
    }

    /// Hand over a text and get one back.
    fn trade(&self, method: &str, what: &str) -> String {
        let text = self.call(|e, h| {
            let what = e.new_string(what)?;
            let sig = "(Ljava/lang/String;)Ljava/lang/String;";
            let s: JString = e.call_method(h, method, sig, &[JValue::Object(&what)])?.l()?.into();
            Ok(e.get_string(&s)?.into())
        });
        text.unwrap_or_default()
    }

    fn say(&self, method: &str, what: &str) {
        self.call(|e, h| {
            let s = e.new_string(what)?;
            e.call_method(h, method, "(Ljava/lang/String;)V", &[JValue::Object(&s)])?.v()
        });
    }

    fn ask(&self, method: &str) -> String {
        let text = self.call(|e, h| {
            let s: JString = e.call_method(h, method, "()Ljava/lang/String;", &[])?.l()?.into();
            Ok(e.get_string(&s)?.into())
        });
        text.unwrap_or_default()
    }
}

/// The phone's own sound, for as long as this is kept.
struct Capture(Arc<Phone>);

impl Running for Capture {
    fn lost(&self) -> bool {
        false
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.0.tell("capture", false);
        *EAR.lock().unwrap() = None;
    }
}

struct Android(Arc<Phone>);

impl Host for Android {
    fn about(&self) -> (String, Kind, String) {
        self.0.about.clone()
    }

    fn devices(&self) -> Devices {
        serde_json::from_str::<serde_json::Value>(&self.0.ask("devices"))
            .map(|v| sound::devices(&v))
            .unwrap_or_default()
    }

    fn speaker(
        &self,
        device: Option<&str>,
        fast: bool,
        make: MakeRender,
    ) -> anyhow::Result<Box<dyn Running>> {
        sound::speaker(device, fast, make)
    }

    fn listen(
        &self,
        ear: Ear,
        device: Option<&str>,
        fast: bool,
        make: MakeListen,
    ) -> anyhow::Result<Box<dyn Running>> {
        match ear {
            Ear::Mic if self.0.yes("mayRecord") => sound::microphone(device, fast, ECHO.load(Relaxed), make),
            Ear::System if self.0.yes("mayCapture") => {
                *EAR.lock().unwrap() = Some(make(48_000));
                let c = Capture(self.0.clone());
                self.0.tell("capture", true);
                Ok(Box::new(c))
            }
            _ => Err(NeedsYes.into()),
        }
    }

    fn key(&self, key: MediaKey) {
        self.0.say("key", &format!("{key:?}"));
    }

    fn gateways(&self) -> Vec<Ipv4Addr> {
        self.0.ask("gateways").split(',').filter_map(|a| a.parse().ok()).collect()
    }

    fn busy(&self, how: Busy) {
        let how = [how != Busy::No, how == Busy::Network].map(|b| JValue::Bool(b as jboolean));
        self.0.call(|e, h| e.call_method(h, "busy", "(ZZ)V", &how)?.v());
    }

    fn blue(&self) -> Blue {
        #[derive(serde::Deserialize)]
        struct Said {
            radio: Radio,
            paired: Vec<(String, String, u32)>,
        }
        let Ok(s) = serde_json::from_str::<Said>(&self.0.ask("blue")) else { return Blue::default() };
        let mut paired: Vec<_> = s.paired.into_iter().filter_map(|(a, n, c)| Paired::new(a, n, c)).collect();
        paired.sort_by(|a, b| a.name.cmp(&b.name));
        Blue { radio: s.radio, paired }
    }

    fn power(&self) -> Power {
        serde_json::from_str(&self.0.ask("power")).unwrap_or_default()
    }

    fn blue_door(&self, enter: Enter) {
        let _ = DOOR.set(enter);
    }

    fn blue_call(&self, addr: &str) -> anyhow::Result<socket2::Socket> {
        let said = self.0.trade("blueCall", addr);
        let Ok(fd) = said.parse::<RawFd>() else {
            anyhow::bail!("{}", said.strip_prefix('!').unwrap_or("Android could not do it"));
        };
        // SAFETY: Kotlin made this one for us and does not use it itself.
        Ok(unsafe { OwnedFd::from_raw_fd(fd) }.into())
    }

    fn mute(&self, on: bool, stay: bool) -> anyhow::Result<()> {
        if on || !stay {
            self.0.tell("mute", on);
        }
        Ok(())
    }

    fn record(&self, what: &str) -> anyhow::Result<(File, String)> {
        let made = self.0.trade("record", what);
        let (fd, place) = made.split_once(' ').context("Android does not give it a file")?;
        // SAFETY: Kotlin made this one for us and does not use it itself.
        Ok((unsafe { File::from_raw_fd(fd.parse()?) }, place.to_owned()))
    }

    fn recorded(&self, place: &str) {
        self.0.say("recorded", place);
    }

    fn fetch(&self, url: &str) -> Option<String> {
        Some(self.0.trade("fetch", url)).filter(|s| !s.is_empty())
    }
}

fn text(env: &mut JNIEnv, s: &JString) -> String {
    env.get_string(s).map(Into::into).unwrap_or_default()
}

fn give(env: &mut JNIEnv, s: String) -> jstring {
    env.new_string(s).map_or(std::ptr::null_mut(), |s| s.into_raw())
}

/// Starts the engine once for the whole process. Gives back what went wrong, or an empty text.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_zr_zrstream_Core_start(
    mut env: JNIEnv,
    _: JClass,
    dir: JString,
    name: JString,
    tablet: jboolean,
    os: JString,
    host: JObject,
) -> jstring {
    if ENGINE.get().is_some() {
        return give(&mut env, String::new());
    }
    let kind = if tablet != 0 { Kind::Tablet } else { Kind::Phone };
    let about = (text(&mut env, &name), kind, text(&mut env, &os));
    let dir = PathBuf::from(text(&mut env, &dir));
    let start = || -> anyhow::Result<()> {
        let phone = Phone { about, vm: env.get_java_vm()?, host: env.new_global_ref(host)? };
        let e = Engine::start(&dir, Arc::new(Android(Arc::new(phone))))?;
        let _ = ENGINE.set(e);
        Ok(())
    };
    let why = start().err().map(|e| format!("{e:#}")).unwrap_or_default();
    give(&mut env, why)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_zr_zrstream_Core_send(mut env: JNIEnv, _: JClass, command: JString) {
    if let (Some(e), Ok(c)) = (ENGINE.get(), serde_json::from_str(&text(&mut env, &command))) {
        e.send(c);
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_zr_zrstream_Core_snapshot(mut env: JNIEnv, _: JClass) -> jstring {
    let s = ENGINE.get().and_then(|e| serde_json::to_string(&e.snapshot()).ok()).unwrap_or_default();
    give(&mut env, s)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_zr_zrstream_Core_config(mut env: JNIEnv, _: JClass) -> jstring {
    let c = ENGINE.get().map(|e| e.config()).unwrap_or_default();
    // The key stays in here.
    let c = zrstream_core::store::Config { key: String::new(), ..c };
    give(&mut env, serde_json::to_string(&c).unwrap_or_default())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_zr_zrstream_Core_setConfig(mut env: JNIEnv, _: JClass, json: JString) {
    if let Some(e) = ENGINE.get() {
        let _ = e.set_config(&text(&mut env, &json));
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_zr_zrstream_Core_presets(mut env: JNIEnv, _: JClass) -> jstring {
    give(&mut env, serde_json::to_string(&PRESETS).unwrap_or_default())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_zr_zrstream_Core_devices(mut env: JNIEnv, _: JClass) -> jstring {
    let d = ENGINE.get().map(|e| e.devices()).unwrap_or_default();
    give(&mut env, serde_json::to_string(&d).unwrap_or_default())
}

/// Fills in how loud each band is, 0 to 1.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_zr_zrstream_Core_meters(
    mut env: JNIEnv,
    _: JClass,
    peer: JString,
    bands: JFloatArray,
) {
    let peer = text(&mut env, &peer);
    let mut b = [0f32; 64];
    let n = env.get_array_length(&bands).unwrap_or(0).clamp(0, 64) as usize;
    if let Some(e) = ENGINE.get() {
        e.meters(&peer, &mut b[..n]);
    }
    let _ = env.set_float_array_region(&bands, 0, &b[..n]);
}

/// Frequencies of the equaliser.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_zr_zrstream_Core_bands(env: JNIEnv, _: JClass, to: JFloatArray) {
    let _ = env.set_float_array_region(&to, 0, &BANDS);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_zr_zrstream_Core_echo(_: JNIEnv, _: JClass, cancel: jboolean) {
    ECHO.store(cancel != 0, Relaxed);
}

/// A code to scan: a line for each row, `#` where it is dark.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_zr_zrstream_Core_code(mut env: JNIEnv, _: JClass, what: JString) -> jstring {
    let what = text(&mut env, &what);
    let rows = qrcode::QrCode::with_error_correction_level(what, qrcode::EcLevel::L).map(|q| {
        let row = |r: &[qrcode::Color]| r.iter().map(|c| c.select('#', ' ')).collect::<String>();
        q.to_colors().chunks(q.width()).map(row).collect::<Vec<_>>().join("\n")
    });
    give(&mut env, rows.unwrap_or_default())
}

/// Why what the phone plays cannot be heard. Empty when it can.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_zr_zrstream_Core_unheard(mut env: JNIEnv, _: JClass, why: JString) {
    let why = text(&mut env, &why);
    if let Some(e) = ENGINE.get() {
        e.unheard(why);
    }
}

/// Sound the phone plays: a direct buffer with this many stereo frames of floats.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_zr_zrstream_Core_heard(
    env: JNIEnv,
    _: JClass,
    buffer: JByteBuffer,
    frames: jint,
) {
    let (Ok(at), Ok(size)) =
        (env.get_direct_buffer_address(&buffer), env.get_direct_buffer_capacity(&buffer))
    else {
        return;
    };
    let n = (frames.max(0) as usize * 2).min(size / 4);
    if at.is_null() || !(at as usize).is_multiple_of(4) {
        return;
    }
    // SAFETY: a direct buffer of at least `n` floats, that Kotlin leaves alone until this returns.
    let sound = unsafe { std::slice::from_raw_parts(at.cast::<f32>(), n) };
    if let Some(to) = &mut *EAR.lock().unwrap() {
        to(sound);
    }
}

/// Someone called over Bluetooth, and this is our end of the line.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_zr_zrstream_Core_enter(mut env: JNIEnv, _: JClass, fd: jint, addr: JString) {
    // SAFETY: Kotlin made this one for us and does not use it itself.
    let s = unsafe { OwnedFd::from_raw_fd(fd) };
    let addr = text(&mut env, &addr);
    if let Some(enter) = DOOR.get() {
        enter(s.into(), addr);
    }
}
