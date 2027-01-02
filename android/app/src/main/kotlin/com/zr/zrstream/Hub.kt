package com.zr.zrstream

import android.content.Context
import android.os.Build
import android.provider.Settings
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.decodeFromJsonElement
import kotlinx.serialization.json.encodeToJsonElement
import kotlinx.serialization.json.put
import kotlin.random.Random

private val PHONE = Regex("\\b([Pp])hone(s?)\\b")

/** Words about this device, which may be a tablet. */
val String.mine: String
    get() = if (Hub.me.kind != Kind.TABLET) this else PHONE.replace(this) { (if (it.groupValues[1] == "P") "Tablet" else "tablet") + it.groupValues[2] }

private val THE_PC = Regex("\\bthe PC\\b")

/** Words about the other device, which are written for a PC. Comes after [mine], or a tablet's "other phone" is lost. */
fun String.about(other: Kind?): String {
    val name = when {
        other == Kind.PC -> return this
        other == null -> "other device"
        else -> (if (other == Hub.me.kind) "other " else "") + if (other == Kind.TABLET) "tablet" else "phone"
    }
    return THE_PC.replace(this, "the $name")
}

fun Mode.line(other: Kind? = Hub.other) = line.mine.about(other)

/** What the whole app looks at: a fresh picture of the core, and the settings. */
object Hub {
    val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    var snap by mutableStateOf(Snapshot())
    var config by mutableStateOf(Config())
        private set
    var devices by mutableStateOf(Devices())
    var presets by mutableStateOf(emptyList<Preset>())
    var broken by mutableStateOf<String?>(null)
        private set

    /** The device on the stage, when more than one is connected. */
    var picked by mutableStateOf<String?>(null)
    val link by derivedStateOf { snap.links.find { it.peer == picked } ?: snap.links.firstOrNull() }

    // Parts of it on their own. Who reads these is not drawn again for every number in the picture.
    val me by derivedStateOf { snap.me }
    val calling by derivedStateOf { snap.calling }
    val notices by derivedStateOf { snap.notices }
    val update by derivedStateOf { snap.update }

    /** Only whether, which changes far less often than [link]. */
    val linked by derivedStateOf { link != null }

    /** The question to answer now. On its own, or its window would be set up again for every number that changes. */
    val ask: Ask? by derivedStateOf { snap.asks.firstOrNull() }

    /** What the other one is, once there is one. Before that it can be anything. */
    val other: Kind? by derivedStateOf {
        val calling = snap.calling?.id?.let { id -> snap.devices.find { it.id == id } }
        link?.kind ?: calling?.kind
    }

    /** It is a PC to carry around. */
    val laptop by derivedStateOf {
        link?.laptop ?: snap.calling?.id?.let { id -> snap.devices.find { it.id == id } }?.laptop ?: false
    }
    val look by derivedStateOf {
        config.look["android"]?.let { runCatching { json.decodeFromJsonElement<Look>(it) }.getOrNull() } ?: Look()
    }

    /** The app is on screen. */
    var watched = false
        set(v) {
            field = v
            if (Core.there) send("watch") { put("on", v) }
            hurry()
        }
    private val nudge = Channel<Unit>(Channel.CONFLATED)
    private var started = false

    /** Android allows us to be on top of other apps. */
    var mayFloat by mutableStateOf(false)

    /** Told about every change, also while the app is not on screen. */
    var follower: ((Snapshot) -> Unit)? = null

    fun start(app: Context) {
        if (started || !Core.there) return
        started = true
        val name = Settings.Global.getString(app.contentResolver, Settings.Global.DEVICE_NAME) ?: Build.MODEL
        // Where Android itself draws the line.
        val tablet = app.resources.configuration.smallestScreenWidthDp >= 600
        val why = Core.start(app.filesDir.path, name, tablet, "Android ${Build.VERSION.RELEASE}", Phone(app))
        broken = why.ifEmpty { null }
        presets = json.decodeFromString(Core.presets())
        config = json.decodeFromString(Core.config())
        Core.echo(look.echo)
        lookForDevices()
        scope.launch { follow() }
    }

    private suspend fun follow() {
        var seen = ""
        while (true) {
            val new = withContext(Dispatchers.Default) {
                val s = Core.snapshot()
                if (s == seen) null else json.decodeFromString<Snapshot>(s).also { seen = s }
            }
            if (new != null) {
                val was = snap
                snap = new
                // Connecting writes to the settings too.
                if (was.links.size != new.links.size || was.revised != new.revised) reload()
                follower?.invoke(new)
            }
            val calm = new == null && snap.links.isEmpty() && snap.calling == null
            withTimeoutOrNull(if (watched) (if (calm) 300 else 120) else 1000) { nudge.receive() }
        }
    }

    /** Look again now rather than in a moment. */
    fun hurry() = nudge.trySend(Unit)

    fun reload() {
        if (Core.there) config = json.decodeFromString(Core.config())
    }

    fun lookForDevices() = scope.launch {
        if (Core.there) devices = withContext(Dispatchers.Default) { json.decodeFromString(Core.devices()) }
    }

    fun send(what: String, more: JsonObjectBuilder.() -> Unit = {}) {
        if (!Core.there) return
        Core.send(buildJsonObject { put("do", what); more() }.toString())
        scope.launch {
            kotlinx.coroutines.delay(40)
            hurry()
        }
    }

    /** Change settings: saved, and followed by running sound at once. */
    fun edit(f: Config.() -> Config) {
        config = config.f()
        if (Core.there) Core.setConfig(json.encodeToString(Config.serializer(), config))
    }

    /** The equaliser, balance and all that where the sound is heard: here, or on the other device. */
    val sound by derivedStateOf { link?.soundThere ?: config.sound }
    val soundThere by derivedStateOf { link?.soundThere != null }

    fun editSound(f: SoundConfig.() -> SoundConfig) {
        val l = link?.takeIf { it.soundThere != null } ?: return edit { copy(sound = sound.f()) }
        val s = sound.f()
        // The next change may come before the next picture.
        snap = snap.copy(links = snap.links.map { if (it.peer == l.peer) it.copy(theirSound = s) else it })
        send("their_sound") { put("peer", l.peer); put("sound", json.encodeToJsonElement(s)) }
    }

    fun editLook(f: Look.() -> Look) {
        val l = look.f()
        if (l.echo != look.echo && Core.there) Core.echo(l.echo)
        edit { copy(look = this.look + ("android" to json.encodeToJsonElement(l))) }
    }

    // ---- What can be done

    private fun JsonObjectBuilder.way(w: Way) = put("way", json.encodeToJsonElement(w))

    fun connect(id: String, mode: Mode = look.mode) {
        picked = id
        send("connect") { put("id", id); way(mode.way) }
    }

    /** Over Bluetooth instead of a network, to a paired device. */
    fun bluetooth(addr: String, mode: Mode = look.mode) = send("bluetooth") { put("addr", addr); way(mode.way) }

    fun open(at: String, mode: Mode = look.mode) = send("open") { put("at", at.trim()); way(mode.way) }

    fun way(peer: String, mode: Mode) = send("way") { put("peer", peer); way(mode.way) }

    fun pause(peer: String, on: Boolean) = send("pause") { put("peer", peer); put("on", on) }

    fun record(peer: String, on: Boolean) = send("record") { put("peer", peer); put("on", on) }

    fun disconnect(peer: String) = send("disconnect") { put("peer", peer) }

    fun answer(ask: Int, yes: Boolean, always: Boolean = false) =
        send("answer") { put("ask", ask); put("yes", yes); put("always", always) }

    fun volume(peer: String, v: Float) = send("volume") { put("peer", peer); put("v", v) }

    fun theirVolume(peer: String, v: Float) = send("their_volume") { put("peer", peer); put("v", v) }

    fun key(peer: String, key: String) = send("key") { put("peer", peer); put("key", key) }

    fun test(peer: String, seconds: Int) = send("test") { put("peer", peer); put("seconds", seconds) }

    fun chime(peer: String?) = send("chime") { put("peer", JsonPrimitive(peer)) }

    fun forget(id: String) {
        send("forget") { put("id", id) }
        scope.launch {
            kotlinx.coroutines.delay(200)
            reload()
        }
    }

    // ---- Presets

    fun tuning(id: String): Tuning =
        config.own.find { it.id == id }?.tuning ?: presets.find { it.id == id }?.tuning ?: presets.firstOrNull()?.tuning ?: Tuning()

    /** What a setting of this preset goes back to: the preset it was made from, as its name says, or the usual one. */
    fun origin(id: String, voice: Boolean): Tuning {
        val name = config.own.find { it.id == id }?.name?.lowercase()
        val from = presets.find { name == "my ${it.name.lowercase()}" } ?: presets.find { it.id == id }
        return (from ?: presets.find { it.id == if (voice) "voice" else "auto" })?.tuning ?: Tuning()
    }

    fun nameOf(id: String) = config.own.find { it.id == id }?.name ?: presets.find { it.id == id }?.name ?: "Auto"

    fun choose(id: String, voice: Boolean) = edit { if (voice) copy(voice = id) else copy(music = id) }

    /** Whether the quality settings that count now are those for microphones. */
    private val voiced get() = (link?.let { Mode.of(it) } ?: look.mode).voice

    /** The preset in use. */
    val presetNow get() = if (voiced) config.voice else config.music

    /** The one after it, among those chosen for that. One that is not among them leads to the first. */
    fun nextPreset() {
        val of = (presets.map { it.id } + config.own.map { it.id }).filter { it in look.floating.quick }
        val next = of.getOrNull((of.indexOf(presetNow) + 1) % of.size.coerceAtLeast(1)) ?: return
        if (next != presetNow) choose(next, voiced)
    }

    /** Turning a knob of a preset that came with the app makes a copy to change. */
    fun retune(voice: Boolean, f: Tuning.() -> Tuning) = edit {
        val id = if (voice) this.voice else music
        val mine = own.find { it.id == id }
        if (mine != null) {
            copy(own = own.map { if (it.id == id) it.copy(tuning = it.tuning.f()) else it })
        } else {
            // There is one of each: the last one made of this preset, unless it got a name of its own.
            val name = "My ${nameOf(id).lowercase()}"
            val old = own.lastOrNull { it.name == name }
            // No other device has the same one, as they give each other theirs.
            val made = Own(old?.id ?: "custom-%08x".format(Random.nextInt()), name, tuning(id).f())
            copy(own = if (old == null) own + made else own.map { if (it.id == old.id) made else it })
                .let { if (voice) it.copy(voice = made.id) else it.copy(music = made.id) }
        }
    }

    fun rename(id: String, name: String) = edit { copy(own = own.map { if (it.id == id) it.copy(name = name) else it }) }

    /** Without this preset, which may be in use. */
    fun remove(id: String) = edit {
        copy(own = own.filter { it.id != id }, music = if (music == id) "auto" else music, voice = if (voice == id) "voice" else voice)
    }
}
