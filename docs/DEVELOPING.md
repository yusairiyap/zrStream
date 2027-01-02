# Developing

`CLAUDE.md` has the map and the commands. This is how to build it, and try it without devices.

## Build

**PC, on Windows:** [Rust](https://rustup.rs) and the Visual Studio C++ build tools with a Windows SDK and CMake (for Opus). Then:

```
cargo run --release -p zrstream
```

**Android, on any system:** JDK 21, the Android SDK with the NDK version named in `android/app/build.gradle.kts`, `cargo install cargo-ndk`, and the Rust targets `aarch64-linux-android armv7-linux-androideabi x86_64-linux-android`. Then, in `android`:

```
./gradlew installDebug -Pabis=arm64-v8a
```

`-Pabis` builds for one kind of processor only, which is quicker. On Linux `tools/setup.sh` installs all of this.

## Without a phone, or without a PC

Two builds with made-up speakers and microphones:

```
cargo run -p zrstream --features demo
cargo run -p zrstream-core --features demo --example pretend -- "Pixel 10" phone 127.0.0.1 play
```

The first is the PC app playing a tune that does not exist. The second pretends to be a phone and calls it. Start it second. It says yes to every question, and takes `play`, `mic`, `hear`, `headset` or `none`. With `pc` instead of `phone` it is a PC for the Android app to find.

`ZRSTREAM_HOME=folder` gives the PC app its own settings, for a fresh start or a second copy.

`ZRSTREAM_ENHANCED=1` makes the demo pretend that Windows' audio enhancements are on, for the notice about them.

`ZRSTREAM_BLUETOOTH=1` makes it pretend that two devices are paired. Calling them leads nowhere. The real line is tried in `crates/core/tests/two_devices.rs`, with one that is made up.

## A PC that stays silent

```
zrstream.exe --try-sound sound.txt   # with something else playing, or: zrstream.exe --hum
```

It plays a quiet tone six times, listens to what the PC plays, and writes down what it heard. Then it goes quiet, turns the volume, starts another program, and says what still came out of the speaker. It also turns the speaker's audio enhancements off and back on, and says what Windows tells about them. CI runs it on Windows with a virtual cable.

## Tests

- `crates/core/src/playout_tests.rs` plays minutes of made-up network, with jitter, loss, hiccups and clocks that drift, and listens for clicks.
- `crates/core/tests/two_devices.rs` runs whole engines against each other.
- `crates/pc/src/window_tests.rs` clicks through the real window without showing it.
- `android/app/src/test` opens every screen on a phone, a tiny phone and a tablet, and changes things while they are still moving. `SHOTS=folder` saves pictures.
- `tools/phone-test.sh` runs the finished APK on an emulator. `android/tone` is an app for it that only hums, so there is something to send, with or without permission to be heard. CI keeps its pictures under *Artifacts*, `phone-test`.
- `tools/release-test.sh` tries what publishes a release, with a stand-in for GitHub.

## Signing the APK

Android only installs an update that has the same signature as the app that is there. Without a key of your own, CI signs with a throwaway one and every update means uninstalling first. Make a key once:

```
keytool -genkeypair -v -keystore release.jks -alias zrstream -keyalg RSA -keysize 4096 -validity 10000
```

Keep the file and its password somewhere safe, for a lost key cannot be replaced. Then add four secrets on GitHub, under *Settings, Secrets and variables, Actions*:

| Secret | What |
| --- | --- |
| `ANDROID_KEYSTORE_BASE64` | the file as text: `base64 -w0 release.jks` |
| `ANDROID_KEYSTORE_PASSWORD` | its password |
| `ANDROID_KEY_ALIAS` | `zrstream` |
| `ANDROID_KEY_PASSWORD` | the password of the key, usually the same |
