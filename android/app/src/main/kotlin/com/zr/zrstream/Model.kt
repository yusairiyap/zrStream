package com.zr.zrstream

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNamingStrategy

// The same shapes as in crates/core: model.rs, store.rs, dsp.rs and engine.rs.

val json = Json {
    namingStrategy = JsonNamingStrategy.SnakeCase
    ignoreUnknownKeys = true
    coerceInputValues = true
    encodeDefaults = true
}

@Serializable
enum class Codec(/** The most samples of it that fit a packet. */ val longest: Int) {
    @SerialName("opus") OPUS(960), @SerialName("pcm16") PCM16(240), @SerialName("pcm24") PCM24(120)
}

@Serializable enum class Source { @SerialName("system") SYSTEM, @SerialName("mic") MIC, @SerialName("both") BOTH }

@Serializable enum class Kind { @SerialName("phone") PHONE, @SerialName("tablet") TABLET, @SerialName("pc") PC }

@Serializable enum class Level { @SerialName("basic") BASIC, @SerialName("more") MORE, @SerialName("power") POWER }

@Serializable
enum class Road {
    @SerialName("adb") ADB, @SerialName("usb") USB, @SerialName("cable") CABLE, @SerialName("wifi") WIFI, @SerialName("vpn") VPN,
    @SerialName("bluetooth") BLUETOOTH
}

@Serializable
data class Tuning(
    val codec: Codec = Codec.OPUS, val kbps: Int = 256, val stereo: Boolean = true, val frame: Int = 480,
    val autoBuffer: Boolean = true, val bufferMs: Int = 15, val maxMs: Int = 250, val onTime: Int = 998,
    val copies: Int = 0, val resend: Boolean = true, val adapt: Boolean = true, val quick: Boolean = false,
    val wakeMs: Int = 20, val fastPath: Boolean = true, val effort: Int = 6,
) {
    /** What it takes from the network, in kbit/s. */
    val traffic: Int
        get() {
            val channels = if (stereo) 2 else 1
            val sound = when (codec) {
                Codec.OPUS -> kbps * (1 + copies)
                Codec.PCM16 -> 48 * 16 * channels
                Codec.PCM24 -> 48 * 24 * channels
            }
            return sound + 78 * 8 * (48000 / frame) / 1000
        }
}

@Serializable data class Preset(val id: String, val name: String, val line: String, val tuning: Tuning)

@Serializable data class Own(val id: String, val name: String, val tuning: Tuning)

@Serializable data class Way(val give: Source? = null, val take: Source? = null)

@Serializable data class Lane(val source: Source, val preset: String = "", val name: String = "", val tuning: Tuning = Tuning(), val paused: Boolean = false)

@Serializable
data class Friend(
    val id: String, val name: String = "", val kind: Kind = Kind.PC, val laptop: Boolean = false, val mayListen: Boolean = false,
    val auto: Boolean = false, val way: Way = Way(), val volume: Float? = null, val addr: String? = null,
    val blue: String? = null,
)

@Serializable
data class SoundConfig(
    val volume: Float = 1f, val balance: Float = 0f, val mono: Boolean = false,
    val eqOn: Boolean = false, val eq: List<Float> = List(10) { 0f },
)

@Serializable
data class MicConfig(
    val gainDb: Float = 0f, val denoise: Boolean = true, val gateOn: Boolean = false,
    val gateDb: Float = -50f, val muted: Boolean = false,
)

@Serializable
data class Config(
    val name: String = "", val level: Level = Level.BASIC, val music: String = "auto", val voice: String = "voice",
    val own: List<Own> = emptyList(), val sound: SoundConfig = SoundConfig(), val mic: MicConfig = MicConfig(),
    val speaker: String? = null, val microphone: String? = null, val capture: String? = null,
    val micSpeaker: String? = null, val muteHere: Boolean = false, val muteAfter: Boolean = false, val visible: Boolean = true,
    val reconnect: Boolean = true, val port: Int = 47801, val friends: List<Friend> = emptyList(),
    val updates: Boolean = true, val batteries: Boolean = true, val told: String = "",
    val look: Map<String, JsonElement> = emptyMap(),
)

@Serializable data class Battery(val percent: Int = 0, val charging: Boolean = false)

/** What a device is heard through, such as earbuds. Not all of them say how full they are. */
@Serializable data class Worn(val name: String = "", val percent: Int? = null)

/** The batteries of a device: its own, and those of what is connected to it. */
@Serializable
data class Power(val battery: Battery? = null, val worn: List<Worn> = emptyList()) {
    val none get() = battery == null && worn.isEmpty()
}

@Serializable data class Me(val id: String = "", val name: String = "", val kind: Kind = Kind.PHONE, val laptop: Boolean = false, val power: Power = Power(), val port: Int = 0, val link: String = "")

@Serializable data class Net(val name: String, val ip: String, val mask: String = "", val road: Road = Road.WIFI)

@Serializable
data class Found(
    val id: String, val name: String, val kind: Kind, val laptop: Boolean = false, val os: String = "", val roads: List<List<String>> = emptyList(),
    val online: Boolean = false, val friend: Boolean = false, val auto: Boolean = false, val linked: Boolean = false,
) {
    val road: Road? get() = roads.firstOrNull()?.firstOrNull()?.let { r -> Road.entries.find { it.name.equals(r, true) } }
}

@Serializable
data class Report(
    val playing: Boolean = false, val delayMs: Float = 0f, val heldMs: Float = 0f, val jitterMs: Float = 0f,
    val loss: Float = 0f, val glitches: Long = 0,
)

@Serializable data class LaneView(val lane: Lane, val report: Report = Report(), val kbps: Float = 0f, val now: List<Int>? = null)

@Serializable
data class LinkView(
    val peer: String, val name: String, val kind: Kind = Kind.PC, val laptop: Boolean = false, val os: String = "", val road: Road = Road.WIFI,
    val addr: String = "", val inline: Boolean = false, val seconds: Long = 0, val give: LaneView? = null,
    val take: LaneView? = null, val paused: Boolean = false, val rttMs: Float = 0f, val volume: Float = 1f,
    val theirVolume: Float? = null, val theirSound: SoundConfig? = null, val power: Power = Power(), val trouble: String? = null, val past: List<Float> = emptyList(),
    /** Seconds of it that are in a file by now, if it is recorded. */
    val recording: Int? = null, val recorded: Boolean = false,
) {
    /** Some microphone is on its way, this one or theirs. */
    val voice: Boolean get() = listOf(give, take).any { it != null && it.lane.source != Source.SYSTEM }

    /** Their equaliser and so on, if what is heard is heard over there. Then changing ours would do nothing. */
    val soundThere: SoundConfig? get() = theirSound.takeIf { give != null && (give.lane.source != Source.MIC || take == null) }

    /** The direction whose numbers are worth showing: what is heard here, or else over there. */
    val main: LaneView? get() = take?.takeIf { it.report.playing } ?: give ?: take
}

@Serializable data class Calling(val id: String? = null, val name: String, val step: String, val code: String? = null)

@Serializable
data class Ask(val id: Int, val name: String, val kind: Kind, val peer: String, val code: String? = null, val source: Source? = null)

@Serializable data class Notice(val id: Int, val text: String, val bad: Boolean)

@Serializable
data class Measured(
    val loss: Float = 0f, val middle: Float = 0f, val most: Float = 0f, val worst: Float = 0f, val line: List<Float> = emptyList(),
)

@Serializable data class Verdict(val preset: String, val name: String, val score: Int, val delayMs: Float, val dropouts: Float)

@Serializable
data class TestResult(
    val rttMs: Float = 0f, val down: Measured = Measured(), val up: Measured = Measured(),
    val presets: List<Verdict> = emptyList(), val best: String? = null,
)

@Serializable data class TestView(val peer: String = "", val name: String = "", val progress: Float = 0f, val done: TestResult? = null)

@Serializable enum class Radio { @SerialName("none") NONE, @SerialName("off") OFF, @SerialName("ask") ASK, @SerialName("on") ON }

@Serializable data class Paired(val addr: String, val name: String, val kind: Kind = Kind.PC, val laptop: Boolean = false)

@Serializable data class Blue(val radio: Radio = Radio.NONE, val paired: List<Paired> = emptyList())

@Serializable
data class Snapshot(
    val me: Me = Me(), val nets: List<Net> = emptyList(), val devices: List<Found> = emptyList(),
    val links: List<LinkView> = emptyList(), val asks: List<Ask> = emptyList(), val notices: List<Notice> = emptyList(),
    val calling: Calling? = null, val test: TestView? = null, val blue: Blue = Blue(), val update: String? = null,
    /** Goes up when another device changed the settings here. */
    val revised: Int = 0,
)

@Serializable data class Device(val id: String, val name: String, val default: Boolean = false, val cable: Boolean = false)

@Serializable data class Devices(val speakers: List<Device> = emptyList(), val microphones: List<Device> = emptyList())

@Serializable enum class Mood { SYSTEM, LIGHT, DARK, BLACK }

@Serializable enum class Visual { WAVES, BARS, DOTS, CALM }

/** What may stand with the delay in the floating numbers. */
@Serializable
enum class Part(val title: String) {
    PRESET("Preset"), GLITCHES("Dropouts"), HELD("Held back"), JITTER("Jitter"), LOST("Lost"), RATE("Traffic"), NAME("Device"), BATTERY("Battery"), GRAPH("Graph")
}

/** How a battery is shown in the floating numbers. */
@Serializable enum class Cells { BOTH, PERCENT, ICON }

/** Whose battery: the other device's, of the earbuds on it, this one's, and of the earbuds here. */
@Serializable enum class Whose { THERE, WORN, HERE, MINE }

/** What colour the delay has. By itself it says how long it is. */
@Serializable enum class Tint { DELAY, ACCENT, WHITE }

/** The numbers on top of other apps. */
@Serializable
data class Floating(
    val on: Boolean = false,
    /** Where, as a share of the room there is. */
    val x: Float = 0.95f, val y: Float = 0.06f,
    val size: Float = 1f,
    /** How dark it is behind them. */
    val back: Float = 0.6f,
    val tint: Tint = Tint.DELAY,
    /** All in one line. */
    val flat: Boolean = false,
    val parts: List<Part> = emptyList(),
    val cells: Cells = Cells.BOTH,
    val whose: List<Whose> = listOf(Whose.THERE, Whose.WORN, Whose.MINE),
    /** The presets to go through with a tap. */
    val quick: List<String> = listOf("auto", "game", "hifi", "solid"),
    /** Touches are for the app below. */
    val through: Boolean = false,
)

/** Settings only this app has. The core keeps them along with the others. */
@Serializable
data class Look(
    val mood: Mood = Mood.SYSTEM,
    /** An accent's name, or "You" for the colours of the wallpaper. */
    val accent: String = "Ember",
    /** What the greys lean towards, by name, or "You". Nothing: what goes with the accent. */
    val base: String = "",
    val visual: Visual = Visual.WAVES, val motion: Boolean = true, val haptics: Boolean = true,
    val mode: Mode = Mode.HEAR,
    /** Stay in the notifications, so others can connect while the app is closed. */
    val stay: Boolean = false,
    /** Hold the sound while another app plays or the phone rings. */
    val giveWay: Boolean = false,
    val screenOn: Boolean = false,
    /** Take the phone's own loudspeaker out of its microphone. */
    val echo: Boolean = false,
    /** The first steps are done, or skipped. */
    val welcomed: Boolean = false,
    val floating: Floating = Floating(),
)

/** What to do, seen from this device. The words are for a PC, see `about` in Hub.kt. */
@Serializable
enum class Mode(val title: String, val line: String, val way: Way) {
    HEAR("Listen here", "Plays the PC's sound", Way(take = Source.SYSTEM)),
    MIC("Be its mic", "Speak here, heard there", Way(give = Source.MIC)),
    PLAY("Play there", "This phone's sound on the PC", Way(give = Source.SYSTEM)),
    HEADSET("Headset", "Hear the PC and speak to it", Way(give = Source.MIC, take = Source.SYSTEM)),
    ROOM("Use its mic", "Hear the room the PC is in", Way(take = Source.MIC)),

    /** The other end of [HEADSET], for when two phones are connected. */
    LEND("Headset there", "Plays this phone, speaks to it", Way(give = Source.SYSTEM, take = Source.MIC)),
    ;

    /** Not among the first choices. */
    val rare get() = this == ROOM || this == LEND

    /** Which of the two presets counts. */
    val voice get() = this == MIC || this == ROOM

    companion object {
        fun of(l: LinkView): Mode? = entries.find { it.way == Way(l.give?.lane?.source, l.take?.lane?.source) }
    }
}
