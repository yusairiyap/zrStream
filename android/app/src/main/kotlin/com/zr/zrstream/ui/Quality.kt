package com.zr.zrstream.ui

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.TrendingDown
import androidx.compose.material.icons.rounded.Album
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.AutoFixHigh
import androidx.compose.material.icons.rounded.Block
import androidx.compose.material.icons.rounded.Bolt
import androidx.compose.material.icons.rounded.Compress
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.Diamond
import androidx.compose.material.icons.rounded.FastForward
import androidx.compose.material.icons.rounded.GraphicEq
import androidx.compose.material.icons.rounded.Headphones
import androidx.compose.material.icons.rounded.HourglassBottom
import androidx.compose.material.icons.rounded.HourglassFull
import androidx.compose.material.icons.rounded.Inventory2
import androidx.compose.material.icons.rounded.Layers
import androidx.compose.material.icons.rounded.Memory
import androidx.compose.material.icons.rounded.Mic
import androidx.compose.material.icons.rounded.MusicNote
import androidx.compose.material.icons.rounded.NetworkCheck
import androidx.compose.material.icons.rounded.Replay
import androidx.compose.material.icons.rounded.Schedule
import androidx.compose.material.icons.rounded.Shield
import androidx.compose.material.icons.rounded.Speed
import androidx.compose.material.icons.rounded.Timer
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material.icons.rounded.Wifi
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.layoutId
import androidx.compose.ui.unit.dp
import com.zr.zrstream.Codec
import com.zr.zrstream.Hub
import com.zr.zrstream.Level
import com.zr.zrstream.Mode
import com.zr.zrstream.Part
import com.zr.zrstream.Tuning
import com.zr.zrstream.mine
import kotlin.math.pow
import kotlin.math.roundToInt
import kotlin.math.sqrt

@Composable
fun Quality() {
    var voice by rememberSaveable { mutableStateOf((Hub.link?.let { Mode.of(it) } ?: Hub.look.mode).voice) }
    val c = Hub.config
    val id = if (voice) c.voice else c.music
    val t = Hub.tuning(id)
    val usual = Hub.origin(id, voice)
    val lv = c.level
    val set = { f: Tuning.() -> Tuning -> Hub.retune(voice, f) }

    Choice(listOf(false to "Music and all", true to "Microphones"), voice, Modifier.layoutId(ACROSS), icon = { if (it) Icons.Rounded.Mic else Icons.Rounded.MusicNote }) { voice = it }
    Presets(voice, Modifier.layoutId(ACROSS))
    Pane("What to expect", Icons.Rounded.Speed) { Expect(t) }
    Show(lv == Level.BASIC) {
        Pane {
            Line("A preset is all you need", "To turn every knob yourself, show more", icon = Icons.Rounded.AutoAwesome) {
                FilledTonalButton({ Hub.edit { copy(level = Level.MORE) } }) { ButtonFace(Icons.Rounded.Tune, "Show more") }
            }
        }
    }
    Show(lv > Level.BASIC) { Pane("Sound", Icons.Rounded.MusicNote) {
        Text("Opus is small and hard to tell from the original. PCM is the original.", style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Choice(listOf(Codec.OPUS to "Opus", Codec.PCM16 to "PCM 16", Codec.PCM24 to "PCM 24"), t.codec, icon = { when (it) { Codec.OPUS -> Icons.Rounded.Compress; Codec.PCM16 -> Icons.Rounded.Album; Codec.PCM24 -> Icons.Rounded.Diamond } }) { v ->
            // Uncompressed sound only fits in short packets.
            set { copy(codec = v, frame = minOf(frame, v.longest), copies = if (v == Codec.OPUS) copies else 0) }
        }
        Show(t.codec == Codec.OPUS) { Knob("Bitrate", t.kbps.toFloat(), 32f..510f, { "${it.roundToInt()} kbit/s" }, usual = usual.kbps.toFloat(), icon = Icons.Rounded.GraphicEq) { v -> set { copy(kbps = v.roundToInt()) } } }
        Flip("Stereo", "", t.stereo, icon = Icons.Rounded.Headphones) { set { copy(stereo = it) } }
        Show(!voice) {
            Flip("The phone's own sound effects".mine, "Dolby and its equaliser, as in other apps. Adds about 0.1 s", !t.fastPath, icon = Icons.Rounded.AutoFixHigh) { set { copy(fastPath = !it) } }
        }
    } }
    Show(lv > Level.BASIC) { Pane("Delay", Icons.Rounded.Timer) {
        Flip("Follow the network", "Holds back just enough, all the time", t.autoBuffer, icon = Icons.Rounded.NetworkCheck) { set { copy(autoBuffer = it) } }
        // More room for small numbers, where it matters.
        val bend = { v: Float -> (v * v * 400).roundToInt() }
        Knob(if (t.autoBuffer) "At least" else "Always", sqrt(t.bufferMs / 400f), 0f..1f, { "${bend(it)} ms" }, icon = Icons.Rounded.HourglassBottom, usual = sqrt(usual.bufferMs / 400f)) { v -> set { copy(bufferMs = bend(v), maxMs = maxOf(maxMs, bend(v))) } }
        Show(t.autoBuffer) { Knob("At most", t.maxMs.toFloat(), 20f..1500f, { "${it.roundToInt()} ms" }, usual = usual.maxMs.toFloat(), icon = Icons.Rounded.HourglassFull) { v -> set { copy(maxMs = maxOf(v.roundToInt(), bufferMs)) } } }
        Show(lv == Level.POWER) {
            Head(Icons.Rounded.Inventory2, "Packet")
            val sizes = listOf(120 to "2.5 ms", 240 to "5 ms", 480 to "10 ms", 960 to "20 ms").filter { it.first <= t.codec.longest }
            val why = when (t.codec) {
                Codec.OPUS -> "Short ones are quicker, long ones save power"
                Codec.PCM16 -> "Longer ones only fit with Opus"
                Codec.PCM24 -> "2.5 ms. Longer ones only fit with Opus or PCM 16"
            }
            Text(why, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            Show(sizes.size > 1) { Choice(sizes, t.frame) { set { copy(frame = it) } } }
            Knob("In time", t.onTime.toFloat(), 900f..999f, { "${it.roundToInt() / 10f} % of packets" }, "More means fewer dropouts and more delay", usual = usual.onTime.toFloat(), icon = Icons.Rounded.Schedule) { v -> set { copy(onTime = v.roundToInt()) } }
            Flip("Catch up quickly", "Cuts tiny pieces after a hiccup. Off: only plays a little faster", t.quick, icon = Icons.Rounded.FastForward) { set { copy(quick = it) } }
        }
    } }
    Show(lv == Level.POWER) {
        Pane("Bad networks", Icons.Rounded.Shield) {
            val opus = t.codec == Codec.OPUS
            Head(Icons.Rounded.ContentCopy, "Copies in every packet")
            Text(if (opus) "Repairs losses at once, for more traffic" else "None. PCM is too large for that, choose Opus to use it", style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            Show(opus) {
                Choice(listOf(0 to "None", 1 to "One", 2 to "Two"), t.copies, icon = { listOf(Icons.Rounded.Block, Icons.Rounded.ContentCopy, Icons.Rounded.Layers)[it] }) { set { copy(copies = it) } }
            }
            Flip("Ask again", "Costs nothing until something is lost", t.resend, icon = Icons.Rounded.Replay) { set { copy(resend = it) } }
            Flip("Give way", "Less quality and more copies while the network struggles", t.adapt, icon = Icons.AutoMirrored.Rounded.TrendingDown) { set { copy(adapt = it) } }
        }
    }
    Show(lv == Level.POWER) {
        Pane("Devices", Icons.Rounded.Memory) {
            Knob("Keep the Wi-Fi awake", t.wakeMs.toFloat(), 0f..100f, { if (it < 5) "Never" else "Every ${it.roundToInt()} ms" }, "Phones doze between packets, which costs up to 100 ms", usual = usual.wakeMs.toFloat(), icon = Icons.Rounded.Wifi) { v -> set { copy(wakeMs = if (v < 5) 0 else v.roundToInt()) } }
            Show(t.codec == Codec.OPUS) { Knob("Opus effort", t.effort.toFloat(), 0f..10f, { "${it.roundToInt()}" }, usual = usual.effort.toFloat(), icon = Icons.Rounded.Speed) { v -> set { copy(effort = v.roundToInt()) } } }
        }
    }
    val mine = c.own.any { it.id == id }
    Show(mine || lv > Level.BASIC) {
        Text(
            if (mine) "Your own preset. Hold it to rename or remove it." else "Change anything and it becomes your own preset.",
            Modifier.fillMaxWidth(), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

/** What a choice is about, in three bars. */
@Composable
private fun Expect(t: Tuning) {
    val c = MaterialTheme.colorScheme
    val signs = LocalSigns.current
    // The slower way to the speaker takes about 80 ms.
    val quick = 1 - sqrt((t.bufferMs + t.frame / 48f + if (t.fastPath) 0 else 80) / 250f)
    val nice = when (t.codec) {
        Codec.OPUS -> (t.kbps / 400f).pow(0.6f).coerceAtMost(0.92f)
        Codec.PCM16 -> 0.96f
        Codec.PCM24 -> 1f
    }
    val steady = sqrt(t.bufferMs / 150f).coerceAtMost(1f) * 0.6f + (t.onTime - 950) / 50f * 0.2f + t.copies * 0.1f + if (t.resend) 0.1f else 0f
    Bar(Icons.Rounded.Bolt, "Quick", quick, c.primary)
    Bar(Icons.Rounded.MusicNote, "Good sound", nice, signs.incoming)
    Bar(Icons.Rounded.Shield, "Steady", steady, signs.good)
    Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
        Icon(iconOf(Part.RATE), null, Modifier.padding(end = 10.dp).size(18.dp), c.onSurfaceVariant)
        Text("Traffic", Modifier.weight(1f), style = MaterialTheme.typography.bodyMedium, color = c.onSurfaceVariant)
        Text(rate(t.traffic.toFloat()), style = MaterialTheme.typography.labelLarge)
    }
}

@Composable
private fun Bar(icon: ImageVector, name: String, v: Float, color: Color) {
    val shown by animateFloatAsState(v.coerceIn(0.03f, 1f), MaterialTheme.motionScheme.slowSpatialSpec(), label = name)
    Row(verticalAlignment = Alignment.CenterVertically) {
        Icon(icon, null, Modifier.padding(end = 10.dp).size(18.dp), MaterialTheme.colorScheme.onSurfaceVariant)
        Text(name, Modifier.width(92.dp), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Meter(shown, color, Modifier.weight(1f))
    }
}

@Composable
fun Meter(v: Float, color: Color, modifier: Modifier = Modifier) {
    Box(modifier.height(10.dp).clip(CircleShape).background(MaterialTheme.colorScheme.surfaceContainerHighest)) {
        Column(Modifier.fillMaxWidth(v.coerceIn(0f, 1f)).height(10.dp).clip(CircleShape).background(color)) {}
    }
}
