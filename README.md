<p align="center"><img src="docs/banner.png" alt="zrStream on a PC and on two phones: sound on its way both ways, and the connection test"></p>

<p align="center">
  <a href="https://github.com/yusairiyap/zrStream/releases/latest/download/zrStream.exe"><b>Download for Windows</b></a>
  &nbsp;·&nbsp;
  <a href="https://github.com/yusairiyap/zrStream/releases/latest/download/zrStream.apk"><b>Download for Android</b></a>
  &nbsp;·&nbsp; no account &nbsp;·&nbsp; no ads &nbsp;·&nbsp; free and MIT licensed
</p>

# zrStream

Sound between your devices, in any mix of PCs, phones and tablets. Hear one on another, use one as the microphone of another, or do both at once and call it a **wireless headset**. With as little delay as your network allows.

## Start in a minute

1. Open `zrStream.exe` on the PC. It asks what you want to do and shows two codes.
2. Scan the first with your phone to get the app, and the second to connect.
3. Play something.

After that they find each other by themselves.

## What you can do

- 🎧 **Four ways, one tap each.** Listen here, play there, be its microphone, or headset: both together.
- 🔁 **Phone to phone, too.** Or phone to tablet, either way round, without a PC. Scan the code of one with the other, even without a router: *More* has a Wi-Fi of its own.
- 📱 **Several devices at once.** One PC on many phones, or many PCs on one phone, each with its own volume and pause.
- 🎚️ **Presets that mean something.** Auto, Gaming, Movies, Hi-Fi, Voice, Rock solid and Battery saver. Move any slider and it becomes your own, with a name you choose.
- 🧪 **A test that gives you an answer.** It sends packets like those of real sound, plays back what arrived against *every* preset, and says which one holds on your network, and how quick it is.
- 🙋 **As simple or as deep as you like.** *Basic* is one button. *More* adds the useful parts. *Power* has every knob: codec, bitrate, packet size, buffer, spare copies, Wi-Fi wake-ups.
- 🎤 **A microphone people can stand.** Noise removal by a small neural network, a gate, and gain.
- 🎼 **Ten-band equaliser**, balance, mono, and a limiter so that loud does not mean broken.
- ⏯️ **Controls where you look.** Notification, lock screen, headphone buttons and a quick settings tile. The phone's keys play and skip on the PC.
- ⏺️ **Record it.** One button writes what comes in and what goes out to your music folder, each to a file of its own.
- 🎯 **Floating numbers** on top of every app, also games: the delay, and what else you want to see. Tap them for the next preset.
- ⌨️ **Shortcuts on the PC** that work in any program, also in a game: pause, mute the microphone, next preset, record, open the window. It can start with Windows, out of sight, and show a volume panel of its own.
- 🎨 **Yours to look at.** Light, dark or black, seven accents or your wallpaper's colours, a background to go with it, and sound drawn as waves, bars, dots or not at all.
- 🔒 **Yours alone.** Always encrypted, straight from device to device. A new one shows the same code on both screens before it gets in.

Several devices, unlimited time, sound quality, buffer settings, notification controls and noise removal are all in the free version, because there is no other one.

## Ways to connect

| | |
| --- | --- |
| **Same Wi-Fi** | The usual one. 5 or 6 GHz is best, with the PC on a cable if you can. |
| **The phone's hotspot** | No router in between. |
| **A Wi-Fi just for this** | The Android app makes one and shows its name and password. |
| **USB tethering** | A cable that acts as a network. Steady and quick. |
| **USB debugging** | A cable and no network at all. Needs Android's `adb` on the PC. |
| **Bluetooth** | No network at all, for sound only. Pair the two devices once, then pick *Bluetooth* on either of them. More delay than Wi-Fi, so better for music than for games. |
| **LAN or VPN** | Type the address. |

The PC app asks which one you want, Wi-Fi, Bluetooth or cable, and shows only its steps.

## How it stays smooth

Wi-Fi delivers packets unevenly, and no two devices count seconds alike. zrStream measures both all the time. It holds back just as much sound as your network needs, plays a hair faster or slower to stay in step, asks again for what got lost while there is time, and fades over what never came. The engine is Rust on both sides, and on Android sound goes straight to the hardware's quick path. The details are in [docs/HOW-IT-WORKS.md](docs/HOW-IT-WORKS.md).

## Good to know

- **The phone as a microphone in Discord, Teams or OBS** needs a virtual cable on Windows, such as the free [VB-CABLE](https://vb-audio.com/Cable/). zrStream finds it and says what to choose.
- **Bluetooth headphones on the phone add their own delay**, often 100 to 200 ms. For games use wired ones or the phone's speaker.
- **Over Bluetooth** every preset is compressed (Opus, up to 320 kbit/s), Hi-Fi too, as the line has no room for more. zrStream has to be open on both devices, and on Android it needs a yes to *Nearby devices* once. Bluetooth headphones on the same phone share the air with it, so use its speaker or a cable then.
- **Batteries of earbuds** are shown when they tell Android, and as one number for both. Android wants a yes to *Nearby devices* for it, as for Bluetooth. A PC tells its own only if it is a laptop.
- **A soft crackle in quiet music from the PC?** Windows' *Audio enhancements* can add one. Press *Turn them off* where the app says so, or switch on *Audio enhancements off while connected* under *Sound*: they come back when the device disconnects.
- **Playing the phone on the PC** needs Android's yes each time, and some apps, such as Spotify and those with protected video, do not allow it. The app says so when that happens. For Spotify, play it on the PC and use the phone as the remote.
- **Your sound never leaves your network.** The one thing that asks the internet is the notice about new versions: once a day, GitHub, and nothing about you. It can be switched off.
- **The exe is not signed yet**, so Windows may ask whether you trust it: *More info*, then *Run anyway*. A virus scanner may be wary of it for the same reason. Every build is scanned with Microsoft Defender, and the result stands in its log. Windows' firewall may ask too: allow private networks, and public ones if you use a hotspot, as Windows often takes that for one.
- **A device is not in the list?** Some hotspots and guest networks keep devices apart, and so can a VPN. *Address* on Home still works on many of them, otherwise use a cable or the phone's own Wi-Fi.
- **This is the first version.** The engine is tested by machine on made-up networks and on an emulated phone, and has not met many real ones. If yours misbehaves, [say so](https://github.com/yusairiyap/zrStream/issues) and add the result of the test.

Windows 10 or 11, Android 10 or newer.

## Next

Video is on the roadmap and has a tile on Home that does nothing yet. Linux builds, macOS and iPhone come after it. See [docs/ROADMAP.md](docs/ROADMAP.md).

## Contributing

Start with [CLAUDE.md](CLAUDE.md). It maps the code for people as well as AI assistants. Building and trying things without real devices is in [docs/DEVELOPING.md](docs/DEVELOPING.md), and what changed is in [CHANGELOG.md](CHANGELOG.md).

MIT licensed. The bundled font (Figtree) is under the SIL Open Font License. Sound is packed with [Opus](https://opus-codec.org) and cleaned with [RNNoise](https://jmvalin.ca/demo/rnnoise/), in the Rust version [nnnoiseless](https://github.com/jneem/nnnoiseless).
