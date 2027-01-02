# How it works

What makes sound over Wi-Fi stutter, and what zrStream does about each.

| The problem | What happens here |
| --- | --- |
| **Packets arrive unevenly.** Mostly after 2 ms, sometimes after 40. | The buffer is as long as *your* network needs for nearly every packet (99.8 % with Auto), measured all the time. Calm network, short delay. After a hole it holds back more for a while, so the next one like it is not heard. |
| **Two clocks never agree.** A PC and a phone drift apart by some milliseconds a minute, until a buffer runs dry or over. | The clocks are compared all the time, and sound plays up to 0.2 % faster or slower to stay in step. Nobody hears it. |
| **Packets get lost.** | There is often time to ask for it again. If not, Opus makes up what was likely there, and a longer gap fades instead of clicking. Rock solid also sends every packet twice. |
| **After a hiccup the delay stays.** | It is worked off by playing up to 0.4 % faster, which is not heard. Only Gaming and Voice, where delay matters most, also take out tiny pieces where the wave fits itself: quiet music would give those away. |
| **Some speakers take a lot at once,** 20 or 40 ms, and then nothing for a while. | That is measured as well, and held back on top. |
| **The network is too busy.** | Quality gives way at once and comes back slowly. |
| **Phones let their Wi-Fi nap** between packets. | Tiny packets keep it awake, and Android is asked for its low-latency mode. Battery saver leaves both out. |
| **Windows looks for other networks** about once a minute, which can stop everything for up to 150 ms. | It is asked not to while sound flows. Drivers may ignore that. |
| **Other traffic goes first.** | Packets are marked as voice, which has a fast lane on Wi-Fi. |
| **The system's mixer adds delay.** | On Android sound takes AAudio's quick path, and grows its own buffer only if the phone cannot keep up. On Windows the sound thread is urgent. |
| **Soft ticks in quiet music.** Windows hands over the sound of programs at any rate one asks for, but changing it is done badly, and nothing says so. | It is asked for at the rate the speaker runs at, and changed here, with a filter of 32 to 63 neighbours. |
| **Tiny holes in what Windows hands over.** Now and then a block of what programs play has a few samples of silence in the middle, 8 of 480 in the recording this was found in. It ticks. The PC's own speaker does not have it: it comes with taking the sound. | `mend.rs` looks for a sudden stretch of pure zeros in the midst of sound and draws the wave on across it. |
| **Silence put in between.** The way to hear what programs play runs on the computer's clock, not the speaker's. Where that one is slower, others measured about 30 ms of silence every one to three minutes, without a word from Windows and with nothing lost. | `mend.rs` holds back silence that starts in the midst of sound for up to 45 ms. If the sound then goes on where it was, the silence is taken out. If not, it was meant to be there. |
| **A soft crackle that stays.** On one PC, a laptop with Realtek speakers and THX effects, quiet music crackled softly at every preset, with no dropouts counted and all of the above in place. With *Audio enhancements* set to Off for that speaker in Windows it was gone, and so it was when listening at the speaker, but then with its effects in the sound. Why Windows does this is not known, nor how many PCs do it. | The app says so when the enhancements are on while it sends what all programs play, and can turn them off while a device is connected. It asks first, puts them back as they were, also after a crash, and leaves alone what someone changes by hand meanwhile. Programs may not write this switch where it is kept, so it goes the way Windows' own sound settings go, `IPolicyConfig`, which needs no administrator. If Windows refuses, the app opens the right page of its settings. `effects.rs` finds out whether they are on: from the switch, and on Windows 11 from the effects that run. What it cannot tell for sure counts as off. |
| **Sound made for another speaker.** A laptop's THX or Dolby and the tuning of its small speakers come along when you listen at the speaker. | On Windows 11 it is taken from the programs, before all that. Older versions, and a speaker you pick under *Sound to send*, are listened to at the speaker. |

UDP carries the sound, because TCP stops everything to wait for one lost packet. Where a network blocks UDP, or over a cable with USB debugging, the same packets travel over TCP.

## The delay you see

The number on screen runs from the moment sound was captured to the moment it is handed to the speaker, both ends' buffers included as far as the system reports them. What comes after, such as Bluetooth headphones, is not in it.

It is roughly: packet length (10 ms with Auto, 2.5 with Gaming) + the way there + what is held back + the speaker's own buffer. Between two programs on one Linux computer, with made-up speakers, that is about 30 to 40 ms. Real Wi-Fi adds what it needs. Run the test to know yours.

## Presets

| | Sound | Packets | Held back | |
| --- | --- | --- | --- | --- |
| Auto | Opus 256 | 10 ms | follows, from 15 ms | |
| Gaming | Opus 160 | 2.5 ms | follows, from 2 ms | accepts a rare hole |
| Movies | Opus 256 | 10 ms | follows, from 30 ms | |
| Hi-Fi | PCM 24 bit, 2.3 Mbit/s | 2.5 ms | follows, from 100 ms | nothing is left out, and the phone's own sound effects |
| Voice | Opus 64, mono | 10 ms | follows, from 8 ms | |
| Rock solid | Opus 128 | 20 ms | follows, from 180 ms | every packet twice, and the phone's own sound effects |
| Battery saver | Opus 96 | 20 ms | follows, from 140 ms | the Wi-Fi may nap, and the phone's own sound effects |

**The phone's own sound effects** are Dolby, its equaliser and whatever else it does for music. Android leaves them out on its quick path to the speaker, so there everything sounds thinner than in other apps. The usual path has them and takes about 0.1 s longer. It is a switch under Quality.

What comes out is meant to be what went in: nothing is bent as long as nothing was made louder here, and the speed that keeps two clocks in step is changed so slowly, with so fine a filter, that a test tone stays clean up to 16 kHz (`true_tests.rs`).

Both devices show the same preset. Whoever changes it changes it for the connection, and one you made yourself comes along with its name. The equaliser, balance and *One channel* belong to the device that plays, and can be set from either end.

At level Power you can fix the buffer at any length, and set everything else.

## The test

For 5, 10 or 45 seconds both sides send packets like those of real sound. Each side then plays what arrived, with the exact times, through the same rules as real sound once for every preset. So one test tells how all seven would have done: the delay, and the holes per minute. It suggests the quickest of those that hold.

## Finding and trusting

- Devices call on UDP 47800 on every network they are on, and also ask the router's address and where they last saw each other. The connection is TCP and UDP 47801.
- Some hotspots lose what is meant for everybody. So while a phone or tablet looks for others, it also asks its neighbours on Wi-Fi one by one, all of them in four seconds, then rests.
- If a PC's firewall keeps the phone out, the PC calls the phone instead.
- Every device makes a key pair once. Connections use Noise (XX, X25519, ChaCha20-Poly1305), and each sound packet is sealed. The first time, both screens show a six-digit code made from that handshake. A scanned code has the PC's key in it, so it needs no question.
- No sound goes to the internet. There is no server. Once a day the app asks GitHub for the number of the newest version, unless that is switched off.

## Over Bluetooth

Two paired devices can have a line of their own (RFCOMM), and everything goes over that: the same handshake, the same packets, both ways at once, between any two of them. No network is needed.

- **There is less room.** In practice some hundred kbit/s to about 1.5 Mbit/s, shared with headphones and with Wi-Fi on 2.4 GHz. So every preset becomes Opus with at most 320 kbit/s in packets of 10 ms or more, and holds back at least 30 ms. The numbers on screen are the real ones.
- **Nothing gets lost, only late.** The system takes whatever it is given and may hold seconds of it. So the other side says about 30 times a second how much has arrived, and once something is on its way for more than a quarter of a second, new sound is left out until that is over. The other side counts it as lost, and quality gives way.
- **The Wi-Fi rests** while sound goes over Bluetooth alone, as both share an antenna in most phones.
- **Android asks once** for *Nearby devices*, which is the right to talk to what is paired. zrStream does not search for devices.

## Recording

The threads that carry the sound only copy it into memory that is set aside for this, and never wait. Another thread writes it down, as WAV: 16 bit, 48 kHz, about 11 MB a minute. It is taken before the loudness and the equaliser here, so a quiet evening is no quiet recording. The start of the file is kept right every second, so it plays even if the app was cut off. When a connection breaks and comes back, the same file goes on.

## Choices, and why

- **One engine for both ends.** Timing is the whole product. Written once, tested once, in a language without pauses for cleaning up memory.
- **Kotlin and Compose for the Android screens**, because that is what is native there. No sound passes through Kotlin.
- **GPUI for the PC**: drawn by the graphics card, no browser inside, one file.
- **Opus** at 192 kbit/s is hard to tell from the original, costs 5 ms, and can hide losses. PCM is there for those who want every bit.
- **Not the usual Bluetooth sound** (A2DP): its own buffers are 100 ms and more, Android does not let an app be a Bluetooth speaker, and Windows can only take it in. The line described above goes both ways.
