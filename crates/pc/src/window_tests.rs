//! The whole window, driven without ever being shown.

use crate::hub::{self, Mode, config, hub, look};
use crate::shell::{Page, Shell};
use gpui_kit::base::Root;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext, px, size};
use std::sync::Arc;
use zrstream_core::demo::Demo;
use zrstream_core::engine::{Command, Engine};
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
