package com.zr.zrstream.ui

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Equalizer
import androidx.compose.material.icons.rounded.Mic
import androidx.compose.material.icons.rounded.Speaker
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.zr.zrstream.about
import com.zr.zrstream.mine
import com.zr.zrstream.Device
import com.zr.zrstream.Hub
import com.zr.zrstream.Level
import com.zr.zrstream.MicConfig
import kotlin.math.abs
import kotlin.math.roundToInt

/** Name and gains, the same as on the computer. */
private val CURVES = listOf(
    "Flat" to listOf(0f, 0f, 0f, 0f, 0f, 0f, 0f, 0f, 0f, 0f),
    "Bass" to listOf(6f, 5.5f, 4f, 2f, 0f, 0f, 0f, 0f, 0f, 0f),
    "Clear" to listOf(-1f, -1f, 0f, 0f, 0f, 1f, 2.5f, 3.5f, 4f, 4f),
    "Voices" to listOf(-6f, -4f, -2f, 1f, 3f, 4f, 4f, 2f, 0f, -2f),
    "Late night" to listOf(-5f, -4f, -2f, 0f, 1.5f, 2f, 2f, 1f, 0f, -1f),
    "Small speaker" to listOf(-9f, -5f, 3f, 4f, 1f, 0f, 1f, 2f, 3f, 2f),
)
private val HERTZ = listOf("31", "62", "125", "250", "500", "1k", "2k", "4k", "8k", "16k")

@Composable
fun Sound() {
    val c = Hub.config
    // Of the device that plays, or changing it would do nothing.
    val s = Hub.sound
    val there = Hub.soundThere
    val whose = { what: String -> if (there) "$what on the PC".about(Hub.other) else what }
    val lv = c.level
    LaunchedEffect(Unit) { Hub.lookForDevices() }
    Pane("Equaliser", Icons.Rounded.Equalizer) {
        FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            for ((name, gains) in CURVES) {
                val on = if (name == "Flat") !s.eqOn || s.eq.all { it == 0f } else s.eqOn && s.eq == gains
                Pick(on, { Hub.editSound { copy(eq = gains, eqOn = name != "Flat") } }, rest = 20.dp, chosen = 12.dp, color = MaterialTheme.colorScheme.surfaceContainerHigh) {
                    Text(name, Modifier.padding(horizontal = 14.dp, vertical = 9.dp), style = MaterialTheme.typography.labelLarge)
                }
            }
        }
        Show(lv >= Level.MORE) {
            Curve(if (s.eqOn) s.eq else CURVES[0].second) { Hub.editSound { copy(eq = it, eqOn = true) } }
            Text(if (there) "Draw your own with a finger. For the PC, as that is where it plays now.".about(Hub.other) else "Draw your own with a finger. For what plays on this phone.".mine, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
    Pane("Speaker", Icons.Rounded.Speaker) {
        Show(lv >= Level.MORE) {
            DevicePick("Plays on", Hub.devices.speakers, c.speaker) { id -> Hub.edit { copy(speaker = id) } }
            Knob(whose("Balance"), s.balance, -1f..1f, { if (abs(it) < 0.05f) "Middle" else if (it < 0) "Left ${(-it * 100).roundToInt()} %" else "Right ${(it * 100).roundToInt()} %" }, usual = 0f) { v ->
                Hub.editSound { copy(balance = if (abs(v) < 0.05f) 0f else v) }
            }
            Flip(whose("One channel"), "The same on both sides, for a single earbud", s.mono) { Hub.editSound { copy(mono = it) } }
        }
        Flip("Give way to other apps", "Pause for a call, or when another app plays", Hub.look.giveWay) { Hub.editLook { copy(giveWay = it) } }
        Line("Test sound", "Two notes left, two right") {
            FilledTonalButton({ Hub.chime(null) }) { Text("Here") }
            val link = Hub.link
            Beside(link != null) { FilledTonalButton({ link?.let { Hub.chime(it.peer) } }) { Text("There") } }
        }
    }
    Pane("Microphone", Icons.Rounded.Mic) {
        val m = c.mic
        Flip("Muted", "Stays connected, but sends silence", m.muted) { Hub.edit { copy(mic = mic.copy(muted = it)) } }
        Flip("Take out noise", "Fans, keys and traffic. Adds 10 ms", m.denoise) { Hub.edit { copy(mic = mic.copy(denoise = it)) } }
        Show(lv >= Level.MORE) {
            Knob("Louder", m.gainDb, -12f..24f, { "${if (it > 0) "+" else ""}${it.roundToInt()} dB" }, usual = 0f) { v -> Hub.edit { copy(mic = mic.copy(gainDb = v.roundToInt().toFloat())) } }
            Flip("Take out this phone's speaker".mine, "For a headset without headphones. A little slower", Hub.look.echo) { on ->
                Hub.editLook { copy(echo = on) }
                // It counts when the microphone opens.
                Hub.link?.takeIf { it.give != null }?.let {
                    Hub.pause(it.peer, true)
                    Hub.pause(it.peer, false)
                }
            }
        }
        Show(lv == Level.POWER) {
            Flip("Silence between words", "Below ${m.gateDb.roundToInt()} dB nothing is sent", m.gateOn) { Hub.edit { copy(mic = mic.copy(gateOn = it)) } }
            Show(m.gateOn) { Knob("Silence below", m.gateDb, -80f..-20f, { "${it.roundToInt()} dB" }, usual = MicConfig().gateDb) { v -> Hub.edit { copy(mic = mic.copy(gateDb = v.roundToInt().toFloat())) } } }
            DevicePick("Listens with", Hub.devices.microphones, c.microphone) { id -> Hub.edit { copy(microphone = id) } }
        }
    }
    Show(lv >= Level.MORE) {
        Pane {
            Flip("Quiet here while sending", "Mutes this phone while its sound plays elsewhere. A few phones then send silence".mine, c.muteHere) { Hub.edit { copy(muteHere = it) } }
        }
    }
}

@Composable
private fun DevicePick(name: String, all: List<Device>, now: String?, onPick: (String?) -> Unit) {
    var open by remember { mutableStateOf(false) }
    Line(name) {
        Box {
            FilledTonalButton({ open = true }) {
                Text(all.find { it.id == now }?.name ?: "Automatic", maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            DropdownMenu(open, { open = false }) {
                DropdownMenuItem({ Text("Automatic") }, { open = false; onPick(null) })
                for (d in all) DropdownMenuItem({ Text(d.name) }, { open = false; onPick(d.id) })
            }
        }
    }
}

/** Ten points to pull up and down, with a smooth line through them. */
@Composable
private fun Curve(gains: List<Float>, onChange: (List<Float>) -> Unit) {
    var held by remember { mutableStateOf<List<Float>?>(null) }
    val now by rememberUpdatedState(gains)
    val m = MaterialTheme.motionScheme
    // Bends into a curve that is picked, follows a finger at once.
    val shown = (held ?: gains).map { animateFloatAsState(it, if (held == null) m.defaultSpatialSpec() else snap(), label = "gain").value }
    val c = MaterialTheme.colorScheme
    val tap = rememberTap()
    fun pull(at: Offset, w: Int, h: Int) {
        val i = (at.x / w * 10).toInt().coerceIn(0, 9)
        val g = ((0.5f - at.y / h) * 24f).roundToInt().coerceIn(-12, 12).toFloat()
        val old = held ?: now
        if (old[i] != g) {
            tap()
            held = old.toMutableList().also { it[i] = g }
        }
    }
    Canvas(
        Modifier.fillMaxWidth().height(150.dp).semantics { contentDescription = "Equaliser curve" }
            .pointerInput(Unit) {
                detectTapGestures { pull(it, size.width, size.height); held?.let(onChange); held = null }
            }
            .pointerInput(Unit) {
                detectDragGestures(onDragEnd = { held?.let(onChange); held = null }, onDragCancel = { held = null }) { change, _ ->
                    change.consume()
                    pull(change.position, size.width, size.height)
                }
            },
    ) {
        val step = size.width / 10
        fun at(i: Int) = Offset(step * (i + 0.5f), size.height * (0.5f - shown[i] / 24f * 0.92f))
        for (i in 0 until 10) drawLine(c.outlineVariant.copy(alpha = 0.5f), Offset(at(i).x, 0f), Offset(at(i).x, size.height), 1.dp.toPx())
        drawLine(c.outlineVariant, Offset(0f, size.height / 2), Offset(size.width, size.height / 2), 1.dp.toPx())
        val line = Path().apply {
            moveTo(0f, at(0).y)
            lineTo(at(0).x, at(0).y)
            for (i in 1 until 10) {
                val (a, b) = at(i - 1) to at(i)
                cubicTo((a.x + b.x) / 2, a.y, (a.x + b.x) / 2, b.y, b.x, b.y)
            }
            lineTo(size.width, at(9).y)
        }
        val under = Path().apply {
            addPath(line)
            lineTo(size.width, size.height)
            lineTo(0f, size.height)
            close()
        }
        drawPath(under, Brush.verticalGradient(listOf(c.primary.copy(alpha = 0.32f), c.primary.copy(alpha = 0.02f))))
        drawPath(line, c.primary, style = Stroke(3.dp.toPx(), cap = StrokeCap.Round))
        for (i in 0 until 10) {
            drawCircle(c.primary, 7.dp.toPx(), at(i))
            drawCircle(c.surfaceContainer, 3.5.dp.toPx(), at(i))
        }
    }
    Row(Modifier.fillMaxWidth()) {
        for (h in HERTZ) Text(h, Modifier.weight(1f), style = MaterialTheme.typography.labelSmall, color = c.onSurfaceVariant, textAlign = TextAlign.Center)
    }
}
