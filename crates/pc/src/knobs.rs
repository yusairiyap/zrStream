//! Sliders that show and change one setting each.

use crate::hub::{config, edit, edit_sound, hub, sound};
use crate::ui::*;
use std::collections::HashMap;
use zrstream_core::dsp::SoundConfig;
use zrstream_core::model::Tuning;
use zrstream_core::store::Config;

type Get = Rc<dyn Fn(&Config) -> f32>;
type Set = Rc<dyn Fn(f32, &mut App)>;

pub struct Knob {
    pub state: Entity<SliderState>,
    get: Get,
    set: Set,
    /// What it goes back to.
    usual: Get,
}

pub struct Knobs {
    all: HashMap<&'static str, Knob>,
    /// Quality settings are for microphones, or for all other sound.
    pub voice: bool,
}

/// Which preset is being tuned.
pub fn tuned(c: &Config, voice: bool) -> &String {
    if voice { &c.voice } else { &c.music }
}

/// Change the tuning in use. A built-in preset stays as it is: the person gets their own copy.
pub fn retune(c: &mut Config, voice: bool, f: impl FnOnce(&mut Tuning)) {
    let id = c.make_own(&tuned(c, voice).clone());
    if voice {
        c.voice.clone_from(&id);
    } else {
        c.music.clone_from(&id);
    }
    if let Some(o) = c.own.iter_mut().find(|o| o.id == id) {
        f(&mut o.tuning);
        o.tuning = o.tuning.sane();
    }
}

impl Knobs {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut k = Self { all: HashMap::new(), voice: false };
        k.add_sound("balance", (-1., 1., 0.05), |s| s.balance, |s, v| s.balance = v, cx);
        k.add("mic_gain", (-10., 30., 1.), |c| c.mic.gain_db, |c, v| c.mic.gain_db = v, cx);
        k.add("gate", (-70., -20., 1.), |c| c.mic.gate_db, |c, v| c.mic.gate_db = v, cx);
        const EQ: [&str; 10] = ["eq0", "eq1", "eq2", "eq3", "eq4", "eq5", "eq6", "eq7", "eq8", "eq9"];
        for (i, id) in EQ.into_iter().enumerate() {
            k.add_sound(
                id,
                (-12., 12., 0.5),
                move |s| s.eq[i],
                move |s, v| {
                    s.eq[i] = v;
                    s.eq_on = true;
                },
                cx,
            );
        }
        type T = (&'static str, (f32, f32, f32), fn(&Tuning) -> f32, fn(&mut Tuning, f32));
        let tunings: [T; 6] = [
            ("kbps", (32., 510., 2.), |t| t.kbps as f32, |t, v| t.kbps = v as u32),
            ("buffer", (0., 400., 1.), |t| t.buffer_ms as f32, |t, v| t.buffer_ms = v as u32),
            ("max", (20., 1500., 10.), |t| t.max_ms as f32, |t, v| t.max_ms = v as u32),
            ("on_time", (900., 999., 1.), |t| t.on_time as f32, |t, v| t.on_time = v as u32),
            ("wake", (0., 100., 5.), |t| t.wake_ms as f32, |t, v| t.wake_ms = v as u32),
            ("effort", (0., 10., 1.), |t| t.effort as f32, |t, v| t.effort = v as u8),
        ];
        for (id, range, get, set) in tunings {
            for voice in [false, true] {
                let id = if voice { voiced(id) } else { id };
                k.put(
                    id,
                    range,
                    move |c| get(&c.tuning(tuned(c, voice))),
                    move |c| get(&c.origin(tuned(c, voice), voice)),
                    move |v, cx| edit(cx, |c| retune(c, voice, |t| set(t, v))),
                    cx,
                );
            }
        }
        // Another preset, or a change from the phone, moves the sliders.
        cx.observe_in(&hub(cx), window, |k, h, window, cx| {
            // Where it is heard, which may be over there.
            let c = Config { sound: sound(cx), ..h.read(cx).config.clone() };
            for k in k.all.values() {
                let v = (k.get)(&c);
                if (k.state.read(cx).value().start() - v).abs() > 1e-3 {
                    k.state.update(cx, |s, cx| s.set_value(v, window, cx));
                }
            }
            cx.notify();
        })
        .detach();
        k
    }

    fn add(
        &mut self,
        id: &'static str,
        range: (f32, f32, f32),
        get: impl Fn(&Config) -> f32 + 'static,
        set: impl Fn(&mut Config, f32) + 'static,
        cx: &mut Context<Self>,
    ) {
        let usual = get(&Config::default());
        self.put(id, range, get, move |_| usual, move |v, cx| edit(cx, |c| set(c, v)), cx);
    }

    /// Part of what is heard, here or over there.
    fn add_sound(
        &mut self,
        id: &'static str,
        range: (f32, f32, f32),
        get: impl Fn(&SoundConfig) -> f32 + 'static,
        set: impl Fn(&mut SoundConfig, f32) + 'static,
        cx: &mut Context<Self>,
    ) {
        let usual = get(&SoundConfig::default());
        let get = move |c: &Config| get(&c.sound);
        self.put(id, range, get, move |_| usual, move |v, cx| edit_sound(cx, |s| set(s, v)), cx);
    }

    fn put(
        &mut self,
        id: &'static str,
        (min, max, step): (f32, f32, f32),
        get: impl Fn(&Config) -> f32 + 'static,
        usual: impl Fn(&Config) -> f32 + 'static,
        set: impl Fn(f32, &mut App) + 'static,
        cx: &mut Context<Self>,
    ) {
        let now = get(config(cx));
        let state = cx.new(|_| SliderState::new().min(min).max(max).step(step).default_value(now));
        let set: Set = Rc::new(set);
        let on = set.clone();
        cx.subscribe(&state, move |_, _, e: &SliderEvent, cx| {
            if let SliderEvent::Change(v) = e {
                let (v, set) = (v.start(), on.clone());
                cx.defer(move |cx| set(v, cx));
            }
        })
        .detach();
        self.all.insert(id, Knob { state, get: Rc::new(get), set, usual: Rc::new(usual) });
    }

    fn id(&self, id: &'static str) -> &'static str {
        if self.voice { self.all.get(voiced(id)).map_or(id, |_| voiced(id)) } else { id }
    }

    pub fn slider(&self, id: &'static str) -> Slider {
        Slider::new(&self.all[self.id(id)].state)
    }

    /// The slider, and before it a way back once it was moved.
    pub fn line(&self, id: &'static str, wide: f32, cx: &App) -> Div {
        let id = self.id(id);
        let k = &self.all[id];
        let c = Config { sound: sound(cx), ..config(cx).clone() };
        let (usual, set) = ((k.usual)(&c), k.set.clone());
        let moved = ((k.get)(&c) - usual).abs() > 1e-3;
        h_flex()
            .gap_2()
            .child(reset(id, moved, cx, move |_, cx| set(usual, cx)))
            .child(div().w(rems(wide)).child(Slider::new(&k.state)))
    }
}

/// The same setting for the microphone.
fn voiced(id: &'static str) -> &'static str {
    match id {
        "kbps" => "v_kbps",
        "buffer" => "v_buffer",
        "max" => "v_max",
        "on_time" => "v_on_time",
        "wake" => "v_wake",
        "effort" => "v_effort",
        other => other,
    }
}
