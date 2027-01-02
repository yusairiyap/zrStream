//! The whole window, driven without ever being shown.

use crate::hub::{self, By, Mode, Visual, config, hub, look};
use crate::shell::{Page, Shell};
use gpui_kit::base::Root;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext, px, size};
use std::sync::Arc;
use zrstream_core::blue::{Blue, Paired, Radio};
use zrstream_core::demo::Demo;
use zrstream_core::engine::{Command, Engine, Snapshot, TestResult, TestView};
use zrstream_core::linktest::{Measured, Verdict};
use zrstream_core::model::{Kind, Level};

/// A window on its own data folder, on a computer that does not really make sound.
pub fn open(name: &str, cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<Shell>) {
    open_with(name, 840., cx)
}

fn open_with(name: &str, high: f32, cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<Shell>) {
    let dir = std::env::temp_dir().join(format!("zrstream-window-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let host = Demo { name: "Desk".into(), kind: Kind::Pc, os: "Test".into() };
    let engine = Engine::start_at(&dir, Arc::new(host), 0).unwrap();
    cx.update(|cx| {
        gpui_kit::init(cx);
        hub::init(engine, cx);
        hub::edit_look(cx, |l| (l.animations, l.seen_welcome) = (false, true));
    });
    let mut shell = None;
    let w = cx.open_window(size(px(1240.), px(high)), |window, cx| {
        let s = cx.new(|cx| Shell::new(window, cx));
        shell = Some(s.clone());
        Root::new(s, window, cx)
    });
    cx.run_until_parked();
    (w.into(), shell.unwrap())
}

fn click(w: AnyWindowHandle, id: &'static str, cx: &mut TestAppContext) {
    cx.update_window(w, |_, window, cx| {
        window.render_frame(cx);
        window.click(id, cx);
    })
    .unwrap();
    cx.run_until_parked();
}

#[gpui_kit::test]
fn every_page_shows_at_every_level(cx: &mut TestAppContext) {
    let (w, shell) = open("pages", cx);
    for level in [Level::Basic, Level::More, Level::Power] {
        cx.update(|cx| hub::edit(cx, |c| c.level = level));
        for (name, page) in [
            ("Sound", Page::Sound),
            ("Quality", Page::Quality),
            ("Test", Page::Test),
            ("Settings", Page::Settings),
            ("Home", Page::Home),
        ] {
            click(w, name, cx);
            cx.read(|cx| assert_eq!(shell.read(cx).page, page));
        }
    }
}

#[gpui_kit::test]
fn what_to_do_and_the_preset_are_remembered(cx: &mut TestAppContext) {
    let (w, _) = open("modes", cx);
    click(w, "Headset", cx);
    click(w, "Home", cx);
    cx.update_window(w, |_, window, cx| {
        window.render_frame(cx);
        window.click(gpui_kit::SharedString::from("preset-game"), cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert_eq!(look(cx).mode, Mode::Headset);
        assert_eq!(config(cx).music, "game");
        // As it will be read at the next start.
        assert_eq!(hub::Look::of(&hub(cx).read(cx).engine.config()).mode, Mode::Headset);
    });
    // The video tile is a promise, not a button.
    let video = cx.update_window(w, |_, window, _| window.try_find("video").is_some());
    assert!(!video.unwrap());
}

#[gpui_kit::test]
fn turning_a_knob_makes_a_preset_of_ones_own(cx: &mut TestAppContext) {
    let (w, _) = open("knobs", cx);
    cx.update(|cx| {
        hub::edit(cx, |c| c.level = Level::Power);
        hub::edit(cx, |c| crate::knobs::retune(c, false, |t| t.kbps = 96));
    });
    click(w, "Quality", cx);
    cx.read(|cx| {
        let c = config(cx);
        assert_eq!(c.own.len(), 1);
        assert_eq!((c.music.as_str(), c.own[0].tuning.kbps), (c.own[0].id.as_str(), 96));
    });
    // Back to what it was made from, and then there is nothing to put back.
    let shown = |cx: &mut TestAppContext| {
        let find = |window: &mut gpui_kit::Window| window.try_find("reset-kbps").is_some();
        cx.update_window(w, |_, window, cx| (window.render_frame(cx), find(window)).1).unwrap()
    };
    assert!(shown(cx));
    click(w, "reset-kbps", cx);
    cx.read(|cx| assert_eq!(config(cx).own[0].tuning.kbps, 256));
    assert!(!shown(cx));
}

#[gpui_kit::test]
fn a_shortcut_is_set_by_pressing_it(cx: &mut TestAppContext) {
    // High enough to see all of the settings.
    let (w, _) = open_with("keys", 2000., cx);
    cx.update(|cx| hub::edit(cx, |c| c.level = Level::More));
    click(w, "Settings", cx);
    let set = |id: &'static str, keys: &'static str, cx: &mut TestAppContext| {
        cx.update_window(w, |_, window, cx| {
            window.render_frame(cx);
            window.click(gpui_kit::SharedString::from(id), cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.read(|cx| assert!(hub(cx).read(cx).pressing.is_some()));
        cx.update_window(w, |_, window, cx| {
            window.render_frame(cx);
            window.press(keys, cx);
        })
        .unwrap();
        cx.run_until_parked();
    };
    let keys = |cx: &mut TestAppContext| {
        cx.read(|cx| (look(cx).keys.clone().into_iter().collect::<Vec<_>>(), hub(cx).read(cx).pressing))
    };
    let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
    // A letter alone is not enough, so it goes on waiting.
    set("keys-mic", "m", cx);
    assert_eq!(keys(cx), (vec![], Some("mic")));
    cx.update_window(w, |_, window, cx| window.press("ctrl-alt-m", cx)).unwrap();
    cx.run_until_parked();
    assert_eq!(keys(cx), (vec![pair("mic", "ctrl+alt+m")], None));
    set("keys-pause", "escape", cx);
    assert_eq!(keys(cx), (vec![pair("mic", "ctrl+alt+m")], None));
    // The same keys do one thing only: the last one they were given.
    set("keys-pause", "ctrl-alt-m", cx);
    assert_eq!(keys(cx), (vec![pair("pause", "ctrl+alt+m")], None));
    cx.update_window(w, |_, window, cx| crate::keys::run(crate::keys::Act::Mic, window, cx)).unwrap();
    cx.read(|cx| assert!(config(cx).mic.muted));
}

#[gpui_kit::test]
fn the_welcome_leads_to_the_app(cx: &mut TestAppContext) {
    let (w, shell) = open("welcome", cx);
    cx.update(|cx| hub::edit_look(cx, |l| l.seen_welcome = false));
    cx.run_until_parked();
    click(w, "Use its mic", cx);
    click(w, "next", cx);
    cx.read(|cx| {
        assert_eq!((look(cx).mode, shell.read(cx).step), (Mode::Mic, 1));
        assert!(!look(cx).seen_welcome);
    });
    // Nobody is here to connect to, and that must not lock anyone out.
    click(w, "skip", cx);
    cx.read(|cx| assert!(look(cx).seen_welcome));
    click(w, "Sound", cx);
    cx.read(|cx| assert_eq!(shell.read(cx).page, Page::Sound));
}

#[gpui_kit::test]
fn a_connected_phone_shows_everywhere_and_can_be_let_go(cx: &mut TestAppContext) {
    let (w, _) = open("linked", cx);
    let engine = cx.read(|cx| hub(cx).read(cx).engine.clone());
    let dir = std::env::temp_dir().join(format!("zrstream-window-phone-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let host = Demo { name: "Phone".into(), kind: Kind::Phone, os: "Test".into() };
    let phone = Engine::start_at(&dir, Arc::new(host), 0).unwrap();
    let wait = |linked: bool| {
        for _ in 0..200 {
            let s = engine.snapshot();
            // With sound the most is on the screen.
            if s.links.is_empty() != linked && (!linked || s.links[0].give.is_some()) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("waited too long for {linked}");
    };
    let at = engine.snapshot().me.link.replace("?h=", "?h=127.0.0.1,");
    // It writes to a file as long as the button is lit.
    let recording = |on: bool| {
        for _ in 0..200 {
            if engine.snapshot().links.first().is_some_and(|l| l.recording.is_some() == on) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("waited too long for recording: {on}");
    };
    for id in ["leave", "face"] {
        phone.send(Command::Open { at: at.clone(), way: Mode::Play.way().turned() });
        wait(true);
        for level in [Level::Basic, Level::Power] {
            for animations in [false, true] {
                cx.update(|cx| {
                    hub(cx).update(cx, |h, cx| {
                        h.snap = engine.snapshot();
                        cx.notify();
                    });
                    hub::edit(cx, |c| c.level = level);
                    hub::edit_look(cx, |l| l.animations = animations);
                });
                for page in ["Sound", "Test", "Home"] {
                    click(w, page, cx);
                }
            }
        }
        cx.update(|cx| hub::edit_look(cx, |l| l.animations = false));
        for on in [true, false] {
            click(w, "record", cx);
            recording(on);
            cx.update(|cx| hub(cx).update(cx, |h, _| h.snap = engine.snapshot()));
        }
        click(w, id, cx);
        wait(false);
    }
    phone.shut();
}

#[gpui_kit::test]
fn floating_numbers_are_arranged_as_one_likes(cx: &mut TestAppContext) {
    let (w, _) = open_with("float", 2000., cx);
    cx.update(|cx| hub::edit(cx, |c| c.level = Level::More));
    click(w, "Settings", cx);
    cx.update(|cx| crate::hub::edit_look(cx, |l| l.float.on = true));
    cx.run_until_parked();
    for id in ["float-graph", "float-held", "float-graph"] {
        cx.update_window(w, |_, window, cx| {
            window.render_frame(cx);
            window.click(gpui_kit::SharedString::from(id), cx);
        })
        .unwrap();
        cx.run_until_parked();
    }
    cx.update_window(w, |_, window, cx| {
        window.render_frame(cx);
        window.click(("float-place", 4usize), cx);
    })
    .unwrap();
    // As it will be read at the next start.
    let f = cx.read(|cx| hub::Look::of(&hub(cx).read(cx).engine.config()).float);
    assert_eq!((f.on, f.parts, f.place), (true, vec!["held".to_owned()], 4));
    cx.update_window(w, |_, window, cx| crate::keys::run(crate::keys::Act::Float, window, cx)).unwrap();
    cx.read(|cx| assert!(!look(cx).float.on));
}

#[gpui_kit::test]
fn an_own_preset_is_renamed_and_removed_with_a_right_click(cx: &mut TestAppContext) {
    let (w, shell) = open("own", cx);
    let id = cx.update(|cx| {
        hub::edit(cx, |c| crate::knobs::retune(c, false, |t| t.kbps = 96));
        config(cx).own[0].id.clone()
    });
    let chip = gpui_kit::SharedString::from(format!("preset-{id}"));
    let menu = |key: &str, cx: &mut TestAppContext| {
        cx.update_window(w, |_, window, cx| {
            window.render_frame(cx);
            window.right_click(chip.clone(), cx);
        })
        .unwrap();
        cx.run_until_parked();
        // Down to it, and then this one.
        for k in key.split(' ') {
            cx.update_window(w, |_, window, cx| {
                window.render_frame(cx);
                window.press(k, cx);
            })
            .unwrap();
            cx.run_until_parked();
        }
    };
    menu("down enter", cx);
    cx.read(|cx| assert_eq!(shell.read(cx).renaming.as_ref(), Some(&id)));
    for k in ["ctrl-a", "C", "a", "r", "enter"] {
        cx.update_window(w, |_, window, cx| {
            window.render_frame(cx);
            if k.len() == 1 { window.input(k, cx) } else { window.press(k, cx) }
        })
        .unwrap();
        cx.run_until_parked();
    }
    cx.read(|cx| {
        assert_eq!((config(cx).own[0].name.as_str(), shell.read(cx).renaming.is_none()), ("Car", true));
    });
    menu("down down enter", cx);
    cx.read(|cx| assert_eq!((config(cx).own.len(), config(cx).music.as_str()), (0, "auto")));
}

/// A phone that hears this computer, for as long as it is kept.
fn listener(name: &str, cx: &mut TestAppContext) -> Arc<Engine> {
    let engine = cx.read(|cx| hub(cx).read(cx).engine.clone());
    let dir = std::env::temp_dir().join(format!("zrstream-window-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let host = Demo { name: "Phone".into(), kind: Kind::Phone, os: "Test".into() };
    let phone = Engine::start_at(&dir, Arc::new(host), 0).unwrap();
    let at = engine.snapshot().me.link.replace("?h=", "?h=127.0.0.1,");
    phone.send(Command::Open { at, way: Mode::Play.way().turned() });
    refreshed(cx, |s| s.links.first().is_some_and(|l| l.give.is_some()));
    phone
}

/// Waits until the engine is so, and shows it.
fn refreshed(cx: &mut TestAppContext, so: impl Fn(&Snapshot) -> bool) {
    let engine = cx.read(|cx| hub(cx).read(cx).engine.clone());
    for _ in 0..200 {
        let s = engine.snapshot();
        if so(&s) {
            cx.update(|cx| {
                hub(cx).update(cx, |h, cx| {
                    h.snap = s;
                    cx.notify();
                })
            });
            return cx.run_until_parked();
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    panic!("waited too long");
}

fn enhanced(on: bool, cx: &mut TestAppContext) {
    cx.update(|cx| {
        hub(cx).update(cx, |h, cx| {
            h.enhanced = on;
            cx.notify();
        })
    });
}

fn stubborn(on: bool, cx: &mut TestAppContext) {
    cx.update(|cx| {
        hub(cx).update(cx, |h, cx| {
            h.stubborn = on;
            cx.notify();
        })
    });
}

#[gpui_kit::test]
fn enhancements_are_off_only_while_someone_is_connected(cx: &mut TestAppContext) {
    let (w, _) = open("plain", cx);
    let start = std::time::Instant::now();
    let wanted = |at: u64, cx: &mut TestAppContext| {
        let now = start + std::time::Duration::from_secs(at);
        cx.update(|cx| hub(cx).update(cx, |h, _| h.wants_plain(now)))
    };
    cx.update(|cx| hub::edit(cx, |c| c.level = Level::More));
    click(w, "Sound", cx);
    let phone = listener("plain-phone", cx);
    assert!(!wanted(0, cx), "only when asked for");
    click(w, "plain", cx);
    assert!(wanted(1, cx));
    // As it will be read at the next start.
    cx.read(|cx| assert!(hub::Look::of(&hub(cx).read(cx).engine.config()).plain));
    let peer = cx.read(|cx| hub(cx).read(cx).snap.links[0].peer.clone());
    cx.update(|cx| hub::send(cx, Command::Disconnect { peer }));
    refreshed(cx, |s| s.links.is_empty());
    // A connection that only broke for a moment changes nothing.
    assert!(wanted(3, cx));
    assert!(!wanted(7, cx));
    phone.shut();
}

#[gpui_kit::test]
fn batteries_are_shown_below_the_devices(cx: &mut TestAppContext) {
    let (w, _) = open("batteries", cx);
    let worn = |cx: &mut TestAppContext| {
        let find = |window: &mut gpui_kit::Window| window.try_find(("worn", 0usize)).is_some();
        cx.update_window(w, |_, window, cx| (window.render_frame(cx), find(window)).1).unwrap()
    };
    assert!(!worn(cx));
    let phone = listener("batteries-phone", cx);
    let empty = |s: &Snapshot| s.links.first().is_some_and(|l| l.power.is_empty());
    refreshed(cx, |s| !s.links.is_empty() && !empty(s));
    assert!(worn(cx));
    let lines = |whose: &[&str], cx: &mut TestAppContext| {
        let whose = whose.iter().map(|w| w.to_string()).collect();
        let f = crate::float::Float { whose, ..Default::default() };
        cx.read(|cx| {
            let s = &hub(cx).read(cx).snap;
            crate::float::batteries(&f, &s.links[0], &s.me.power).len()
        })
    };
    // This computer has none.
    assert_eq!(["there", "worn", "here"].map(|w| lines(&[w], cx)), [1, 1, 0]);
    assert_eq!((lines(&["there", "worn"], cx), lines(&[], cx)), (2, 0));
    cx.update(|cx| hub::edit(cx, |c| c.batteries = false));
    refreshed(cx, empty);
    assert!(!worn(cx));
    phone.shut();
}

#[gpui_kit::test]
fn a_crackle_is_told_about_only_when_there_can_be_one(cx: &mut TestAppContext) {
    let (w, _) = open("crackle", cx);
    // On both pages the same.
    let shown = |cx: &mut TestAppContext| {
        let [home, sound] = ["Home", "Sound"].map(|page| {
            click(w, page, cx);
            let find = |window: &mut gpui_kit::Window| window.try_find("crackle-known").is_some();
            cx.update_window(w, |_, window, cx| (window.render_frame(cx), find(window)).1).unwrap()
        });
        assert_eq!(home, sound);
        home
    };
    enhanced(true, cx);
    assert!(!shown(cx), "nobody hears this computer");
    let phone = listener("crackle-phone", cx);
    for level in [Level::Basic, Level::More, Level::Power] {
        cx.update(|cx| hub::edit(cx, |c| c.level = level));
        assert!(shown(cx), "{level:?}");
    }
    // It leaves by itself, and comes with another speaker.
    enhanced(false, cx);
    assert!(!shown(cx), "off, none there, or not known");
    enhanced(true, cx);
    assert!(shown(cx));
    cx.update(|cx| hub::edit(cx, |c| c.capture = Some("Speakers (Realtek Audio)".into())));
    assert!(!shown(cx), "one speaker was chosen");
    cx.update(|cx| hub::edit(cx, |c| c.capture = None));
    let peer = cx.read(|cx| hub(cx).read(cx).snap.links[0].peer.clone());
    for on in [true, false] {
        cx.update(|cx| hub::send(cx, Command::Pause { peer: peer.clone(), on }));
        refreshed(cx, |s| s.links.first().is_some_and(|l| l.paused == on && (on || l.give.is_some())));
        assert_eq!(shown(cx), !on, "paused: {on}");
    }
    click(w, "plain-now", cx);
    assert!(!shown(cx), "it is being done");
    // Windows may say no. Then it is up to the person.
    stubborn(true, cx);
    assert!(shown(cx));
    click(w, "enhancements", cx);
    assert!(cx.opened_url().unwrap().starts_with("ms-settings:sound"));
    assert!(shown(cx), "looking there is no answer yet");

    click(w, "crackle-known", cx);
    assert!(!shown(cx));
    // As it will be read at the next start.
    cx.read(|cx| assert!(hub::Look::of(&hub(cx).read(cx).engine.config()).crackle_known));
    phone.shut();
}

/// A finished connection test, with all that can go wrong in it.
fn tested(cx: &mut TestAppContext) {
    let way = |line: Vec<f32>| Measured { loss: 2., middle: 1., most: 9., worst: 80., line };
    let verdict = |(i, p): (usize, &zrstream_core::model::Preset)| Verdict {
        preset: p.id.into(),
        name: p.name.into(),
        score: (i * 16) as u32,
        delay_ms: 20. + i as f32 * 5.,
        dropouts: 999.,
    };
    let done = TestResult {
        rtt_ms: 3.,
        down: way((0..120).map(|i| if i % 9 == 0 { -1. } else { i as f32 }).collect()),
        // Nothing at all came back.
        up: way(vec![]),
        presets: zrstream_core::model::PRESETS.iter().enumerate().map(verdict).collect(),
        best: Some("solid".into()),
    };
    cx.update(|cx| {
        hub(cx).update(cx, |h, cx| {
            h.snap.test = Some(TestView { done: Some(done), ..Default::default() });
            cx.notify();
        })
    });
    cx.run_until_parked();
}

#[gpui_kit::test]
fn the_devices_can_be_put_away(cx: &mut TestAppContext) {
    let (w, shell) = open("pane", cx);
    let there = |cx: &mut TestAppContext| {
        let find = |window: &mut gpui_kit::Window| window.try_find("by-cable").is_some();
        cx.update_window(w, |_, window, cx| (window.render_frame(cx), find(window)).1).unwrap()
    };
    // Beside the page, and in a small window among the rest.
    for (wide, aside) in [(1240., true), (700., false)] {
        cx.simulate_window_resize(w, size(px(wide), px(1200.)));
        assert!(there(cx));
        cx.read(|cx| assert_eq!(shell.read(cx).room.aside, aside));
        let page = |cx: &mut TestAppContext| cx.read(|cx| shell.read(cx).room.page);
        let before = page(cx);
        click(w, "pane-hide", cx);
        assert!(!there(cx));
        assert_eq!(page(cx) > before, aside, "the page takes the room");
        // As it will be read at the next start.
        cx.read(|cx| assert!(!hub::Look::of(&hub(cx).read(cx).engine.config()).pane));
        click(w, "pane-show", cx);
        assert!(there(cx));
    }
}

#[gpui_kit::test]
fn without_motion_there_is_nothing_to_draw_sound_as(cx: &mut TestAppContext) {
    let (w, _) = open_with("still", 2000., cx);
    click(w, "Settings", cx);
    let pick = |i: usize, cx: &mut TestAppContext| {
        cx.update_window(w, |_, window, cx| {
            window.render_frame(cx);
            window.click(("visual", i), cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.read(|cx| look(cx).visual)
    };
    cx.update(|cx| hub::edit_look(cx, |l| l.animations = true));
    assert_eq!(pick(1, cx), Visual::Bars);
    cx.update(|cx| hub::edit_look(cx, |l| l.animations = false));
    assert_eq!(pick(2, cx), Visual::Bars, "kept for when motion is on again");
}

/// Waits until what moves is where it goes.
fn settled(w: gpui_kit::AnyWindowHandle, cx: &mut TestAppContext) {
    cx.update_window(w, |_, window, cx| window.render_frame(cx)).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(350));
    cx.update_window(w, |_, window, cx| window.render_frame(cx)).unwrap();
}

/// As if Windows was paired with these.
fn paired(radio: Radio, names: &[&str], cx: &mut TestAppContext) {
    let one = |(i, n): (usize, &&str)| Paired {
        addr: format!("00:00:00:00:00:0{i}"),
        name: (*n).into(),
        kind: Kind::Phone,
        laptop: false,
    };
    let blue = Blue { radio, paired: names.iter().enumerate().map(one).collect() };
    cx.update(|cx| {
        hub(cx).update(cx, |h, cx| {
            h.snap.blue = blue;
            cx.notify();
        })
    });
    cx.run_until_parked();
}

#[gpui_kit::test]
fn each_way_to_connect_has_its_own_steps(cx: &mut TestAppContext) {
    let (w, _) = open("ways", cx);
    let there = |id: &'static str, cx: &mut TestAppContext| {
        let find = |window: &mut gpui_kit::Window| window.try_find(id).is_some();
        cx.update_window(w, |_, window, cx| (window.render_frame(cx), find(window)).1).unwrap()
    };
    assert!(there("address", cx) && !there("cable", cx) && !there("pair", cx));
    click(w, "address", cx);
    assert!(there("open", cx));
    click(w, "address", cx);
    assert!(!there("open", cx));
    click(w, "by-cable", cx);
    assert!(there("cable", cx) && !there("address", cx));
    // As it will be read at the next start.
    cx.read(|cx| assert_eq!(hub::Look::of(&hub(cx).read(cx).engine.config()).by, By::Cable));

    assert!(!there("by-bluetooth", cx), "a system without it does not offer it");
    cx.update(|cx| hub::edit_look(cx, |l| l.by = By::Bluetooth));
    assert!(there("address", cx), "nor stays there");
    paired(Radio::Off, &[], cx);
    click(w, "by-bluetooth", cx);
    assert!(!there("pair", cx) && !there("address", cx));
    click(w, "bluetooth-on", cx);
    assert_eq!(cx.opened_url().as_deref(), Some("ms-settings:bluetooth"));
    paired(Radio::On, &[], cx);
    assert!(there("pair", cx) && !there("bluetooth-on", cx));
}

#[gpui_kit::test]
fn the_ways_to_connect_make_room_once_one_is_used(cx: &mut TestAppContext) {
    let (w, shell) = open("more", cx);
    let there = |id: &'static str, cx: &mut TestAppContext| {
        let find = |window: &mut gpui_kit::Window| window.try_find(id).is_some();
        cx.update_window(w, |_, window, cx| (window.render_frame(cx), find(window)).1).unwrap()
    };
    assert!(there("by-wifi", cx) && !there("connect-more", cx));
    let phone = listener("more-phone", cx);
    settled(w, cx);
    assert!(!there("by-wifi", cx) && there("connect-more", cx));
    // Still known, so that it opens as far as it needs.
    cx.read(|cx| assert!(shell.read(cx).tall.get() > 200.));
    click(w, "connect-more", cx);
    settled(w, cx);
    assert!(there("by-wifi", cx));
    click(w, "connect-more", cx);
    settled(w, cx);
    assert!(!there("by-wifi", cx));
    phone.shut();
    refreshed(cx, |s| s.links.is_empty() && s.devices.iter().all(|d| !d.linked));
    settled(w, cx);
    assert!(there("by-wifi", cx) && !there("connect-more", cx));
}

#[gpui_kit::test]
fn paired_devices_are_shown_and_called(cx: &mut TestAppContext) {
    let (w, _) = open("bluetooth", cx);
    paired(Radio::On, &["Pixel 10", "Galaxy Tab"], cx);
    click(w, "by-bluetooth", cx);
    click(w, "paired-00:00:00:00:00:01", cx);
    // This computer has none, so there is an answer at once.
    let said = (0..100).find_map(|_| {
        std::thread::sleep(std::time::Duration::from_millis(30));
        let s: Snapshot = cx.read(|cx| hub(cx).read(cx).engine.snapshot());
        s.notices.first().map(|n| n.text.clone())
    });
    assert!(said.as_ref().is_some_and(|s| s.contains("no Bluetooth")), "{said:?}");
}

/// From a small one at the edge of the screen to a large screen.
#[gpui_kit::test]
fn it_fits_any_size(cx: &mut TestAppContext) {
    let (w, shell) = open("sizes", cx);
    cx.update(|cx| {
        hub::edit(cx, |c| {
            c.level = Level::Power;
            c.mute_here = true;
        });
        hub::edit_look(cx, |l| (l.float.on, l.osd.on) = (true, true));
    });
    // With all there can be: a phone that listens, and the notice about a crackle.
    let phone = listener("sizes-phone", cx);
    enhanced(true, cx);
    stubborn(true, cx);
    tested(cx);
    paired(Radio::On, &["A phone with a name that is far too long for the pane it is in"], cx);
    click(w, "connect-more", cx);
    settled(w, cx);
    click(w, "by-bluetooth", cx);
    let mut seen = vec![];
    for (wide, high) in [(400., 460.), (640., 900.), (860., 560.), (1240., 840.), (1920., 1080.)] {
        cx.simulate_window_resize(w, size(px(wide), px(high)));
        for page in ["Sound", "Quality", "Test", "Settings", "Home"] {
            click(w, page, cx);
            let inside = |id: &'static str, cx: &mut TestAppContext| {
                let b = cx.update_window(w, |_, window, _| window.find(id).bounds()).unwrap();
                let fits = b.left() >= px(0.) && b.right() <= px(wide) && b.size.width > px(20.);
                assert!(fits, "{id} at {wide}: {b:?}");
                b
            };
            for other in ["Home", "Settings"] {
                inside(other, cx);
            }
            if page == "Home" {
                let all = ["Play there", "Use its mic", "Listen here", "Headset", "Be its mic"];
                let tiles = all.map(|id| inside(id, cx));
                // Wide enough for the longest word on them.
                assert!(tiles.iter().all(|t| t.size.width >= px(120.)), "{tiles:?}");
                inside("paired-00:00:00:00:00:00", cx);
                // The phone's earbuds, below it in the picture.
                let b = cx.update_window(w, |_, window, _| window.find(("worn", 0usize)).bounds()).unwrap();
                assert!(b.left() >= px(0.) && b.right() <= px(wide) && b.size.width > px(60.), "{b:?}");
                inside("connect-more", cx);
                for way in ["by-wifi", "by-bluetooth", "by-cable"] {
                    inside(way, cx);
                }
            }
            if ["Home", "Sound"].contains(&page) {
                for button in ["plain-now", "enhancements"] {
                    cx.update(|cx| hub::edit_look(cx, |l| l.plain = button == "enhancements"));
                    settled(w, cx);
                    inside(button, cx);
                    inside("crackle-known", cx);
                }
            }
            if page == "Test" {
                inside("take", cx);
            }
            if page == "Settings" {
                inside("float", cx);
            }
        }
        let r = cx.read(|cx| shell.read(cx).room);
        seen.push((r.narrow, r.aside, r.columns));
    }
    phone.shut();
    assert_eq!(
        seen,
        [(true, false, 1), (true, false, 1), (false, false, 1), (false, true, 1), (false, true, 2)]
    );
}
