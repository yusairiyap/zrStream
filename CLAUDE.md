# zrStream

Sound between PCs, phones and tablets, both ways and in any pair. One engine in Rust, a PC app in Rust with GPUI (`gpui-kit`), an Android app in Kotlin with Compose (Material 3 Expressive). The name is written zrStream.

Goals, in order: sound without holes, little delay, easy to start with, everything adjustable, small and light. When they clash, the earlier one wins.

## Map

```
crates/core     the engine, no UI and no real devices. Both apps are thin around it.
  engine.rs       Engine: commands in, a Snapshot out. Connecting, pairing, reconnecting, lanes.
  link.rs         one connection, and the sound that comes in over it
  send.rs         a microphone or the system's sound -> packets for each listener, bitrate that gives way
  playout.rs      packets in, smooth sound out. How the app sounds is decided here. aim.rs: how much to hold back
  resample.rs codec.rs dsp.rs   speed and rate; Opus and PCM; equaliser, limiter, noise removal, gate
  mend.rs         closes the holes Windows makes in what programs play
  record.rs       what flows into files: Tap (from the sound threads, without waiting) and WAV
  news.rs         whether there is a newer version
  linktest.rs     the connection test: replays what arrived against every preset
  model.rs        Tuning, the seven PRESETS, Way (what flows where), Road (Wi-Fi, USB, ...), Kind
  blue.rs         sound over Bluetooth: its line, what waits to be written, and what is left out when the line is slow
  wire.rs crypt.rs clock.rs find.rs   packet formats; Noise and codes; the other clock; finding devices
  rt.rs           urgent threads, Wi-Fi priority, no background scans on Windows
  store.rs        Config: one JSON file, damaged parts fall back to their default
  host.rs         the Host trait: what an app gives the engine (speaker, microphone, questions, keys)
  demo.rs         a Host without devices (feature `demo`)
crates/pc       the Windows app
  hub.rs          Hub: engine + Snapshot + Look. Views read it and call `send`, `edit`, `edit_look`. Mode = the big choices.
  shell.rs        the window and all pages; stage.rs the picture; welcome.rs the first start; knobs.rs sliders
  sound.rs apps.rs quiet.rs win.rs adb.rs tray.rs   cpal and loopback; what programs play, before the speaker's effects; silent speakers whose volume is the other device's; Windows only parts; USB debugging; the icon by the clock, starting with Windows
  blue.rs         Windows' Bluetooth: paired devices, calling them and being called
  effects.rs      whether Windows' audio enhancements are on, as they can crackle, and off while connected
  keys.rs         shortcuts that work in any program
  float.rs osd.rs   the floating numbers and the volume panel, over games. pane.rs: the small windows they are, drawn without GPUI
  theme.rs ui.rs frost.rs   Skin has all colours; small helpers and all that moves, `Shelves` puts cards in columns
crates/android  the same engine for the phone: lib.rs is JNI (JSON in and out), sound.rs is AAudio
android         the Kotlin app
  Core.kt Model.kt   the JNI side, and Kotlin copies of the core's JSON shapes
  Hub.kt          what every screen reads; `String.mine` says tablet instead of phone
  Floating.kt     the floating numbers, over other apps
  Phone.kt StreamService.kt Tile.kt OwnWifi.kt Bluetooth.kt Batteries.kt   Core.Host and playback capture; notification and media keys; quick tile; own Wi-Fi; lines to paired devices; how full this one and its earbuds are
  MainActivity.kt    permissions and code scanning, behind the Gate interface so tests can stand in
  ui/             one file per page, Parts.kt for shared pieces, Stage.kt for the picture, Motion.kt for all that moves
  ../tone         a test app that only hums, for tools/phone-test.sh
vendor/gpui_renderer_d3d11   gpui's Windows renderer, changed to use less memory (see its README)
tools           setup.sh, gw (Gradle, short output), phone-test.sh, pictures.sh, release.sh (publishes, for CI) and release-test.sh
docs            HOW-IT-WORKS (why it is built so), DEVELOPING (trying it without devices), ROADMAP
```

## Run and check

```
tools/setup.sh                        once in a new cloud session. Needs dl.google.com allowed
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
tools/release-test.sh                 publishing, with a stand-in for GitHub
cargo test --workspace                about 10 s once built
cargo clippy -p zrstream --target x86_64-pc-windows-gnu -- -D warnings     the Windows parts, from Linux
tools/gw -PnoCore :app:testDebugUnitTest    Kotlin and every screen, without building Rust
tools/gw :app:assembleRelease         the APK, with the engine for three processors
tools/pictures.sh                     real pictures of both apps, and docs/banner.png
```

CI does these, builds the exe on Windows, and runs the finished APK on an emulator that exchanges sound with a pretend PC (`tools/phone-test.sh`).

## Rules

- **The sound thread never waits.** Nothing in `Playout::fill`, `Ear`s or what they call may lock, allocate, log or touch files. Settings and meters cross over in atomics, packets in a queue.
- Time is handed in, never read, in `playout.rs` and `aim.rs`, so tests run minutes of network in a moment. A change to how sound is held back needs a test in `playout_tests.rs`.
- The engine knows no UI and no system. What differs per system goes behind `Host`.
- Changing what goes over the wire: keep reading what older versions send (`serde(default)`), or raise the prologue in `crypt.rs` and the major version.
- Changing a type in the snapshot, config or presets: change `Model.kt` too, then write the fixture again: `cargo run -q -p zrstream-core --features demo --example shapes > android/app/src/test/resources/shapes.json`. `ShapesTest` fails on a field Kotlin does not know.
- Both apps have the same pages, names, levels (Basic, More, Power) and accents. Change one, change the other.
- A new option belongs to a level. Basic stays: connect, pick a mode, pick a preset, volume. The floating numbers and the volume panel are on every level, each level with more to set: Basic only where they are and how large.
- Texts are short, plain and say what happens. On Android, words about this device go through `.mine`, words about the other one say "the PC" and go through `.about(kind)` or `Mode.line()`; on the PC they say "the phone" and go through `their()`. Until one is connected both make that "the other device": nothing takes for granted what it is. Names of modes fit any device. Never "phone" on a tablet.
- Every setting, choice and button has an icon, the same meaning in both apps. On the PC a new `IconName` also goes into `icon_assets!` in `main.rs`. Leave it out only where there is no room.
- The PC window may have any size: `Room` in `shell.rs` decides what goes where, `it_fits_any_size` checks it.
- Nothing jumps. Android: `Show`, `Each`, `Swap`, `Beside` and `Modifier.glide()` from `Motion.kt` instead of a bare `if`, and `Steps` for one screen after another, where back slides to the one before. The pages of the app are beside each other: no back handler there, Android closes the app. PC, from `ui.rs`: a page is `Shelves` of keyed `card`s, which come, glide and unfold by themselves, as `row`s do. A choice has `Spots` with one `mark` that moves, not a background of its own; `turn` for colours, `reveal` and `glide` for the rest. The app opens in a wave: `arrive` there, `rememberOpening` on Android. Sizes never on a spring: it overshoots below zero and crashes. All of it obeys the Motion switch, and without it the picture on Home is a still sign.
- Windows: `sound.rs` opens devices through `host()` and `opened()`, never cpal directly. Drivers with effects are picky about threads. What is clickable in the title bar needs `.occlude()`, or Windows takes the click.
- When there is no sound, the app says why, on both sides: `Engine::unheard`, `Ctl::Trouble`.
- GPUI: text in a flex row needs `.flex_1().min_w_0()` or it is cut off instead of wrapped.
- No new dependency for what a few lines do. Look at the size of the APK and the exe when adding one.
- Comments say why, in plain words. No comment that repeats the code.
- No secrets, private data or AI attribution anywhere: not in code, commits, pull requests or releases. No `Co-Authored-By` for an assistant.

## Recipes

- **A new setting for sound:** field in `Tuning` (`model.rs`) with a default, use it in `send.rs` or `playout.rs`, slider in `knobs.rs` + `shell.rs`, the same in `ui/Quality.kt`, fixture.
- **What a preset is over Bluetooth:** `Tuning::over_bluetooth` in `model.rs`, for all of them. Both ends do the same, and what is chosen stays as it is.
- **A new preset:** one entry in `PRESETS`, an icon in both apps. The test includes it by itself.
- **A new kind of connection:** a `Road` in `model.rs`, how to recognise it in `find.rs`, name and icon in both apps.
- **Pull requests:** titled `GIT#n - <changes>`, with `.github/pull_request_template.md` filled in, and a line in `CHANGELOG.md`.
- **A release:** version in the root `Cargo.toml` (the Android app reads it from there), a `## x.y.z` part in `CHANGELOG.md`, merge, then push the tag `vx.y.z`, or make a release with that new tag on GitHub's release page. CI adds `zrStream.exe` and `zrStream.apk`, and the changelog's part if the release has no text. Until both files are there the apps do not announce it (`news.rs`). The welcome's code and the README link to those names.

## Not there yet

See `docs/ROADMAP.md`. Video is a tile on Home that says so, on purpose, and nothing in the settings: do not build it unasked. iPhone and macOS are on hold.
