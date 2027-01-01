package com.zr.zrstream.ui

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.VolumeUp
import androidx.compose.material.icons.rounded.Bluetooth
import androidx.compose.material.icons.rounded.Cable
import androidx.compose.material.icons.rounded.Headphones
import androidx.compose.material.icons.rounded.Mic
import androidx.compose.material.icons.rounded.MusicNote
import androidx.compose.material.icons.rounded.Public
import androidx.compose.material.icons.rounded.Usb
import androidx.compose.material.icons.rounded.Wifi
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.VectorPainter
import androidx.compose.ui.graphics.vector.rememberVectorPainter
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.zr.zrstream.Core
import com.zr.zrstream.Gate
import com.zr.zrstream.Hub
import com.zr.zrstream.Kind
import com.zr.zrstream.LinkView
import com.zr.zrstream.Mode
import com.zr.zrstream.Road
import com.zr.zrstream.Source
import com.zr.zrstream.Visual
import com.zr.zrstream.about
import com.zr.zrstream.mine
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.pow
import kotlin.math.roundToInt
import kotlin.math.sin
import kotlinx.coroutines.delay

private const val BANDS = 24

fun roadOf(r: Road): Pair<ImageVector, String> = when (r) {
    Road.ADB -> Icons.Rounded.Usb to "USB cable"
    Road.USB -> Icons.Rounded.Usb to "USB network"
    Road.CABLE -> Icons.Rounded.Cable to "Wired"
    Road.WIFI -> Icons.Rounded.Wifi to "Wi-Fi"
    Road.VPN -> Icons.Rounded.Public to "VPN or far away"
    Road.BLUETOOTH -> Icons.Rounded.Bluetooth to "Bluetooth"
}

/** How loud each band is, and the time that moves the waves. Only read while drawing. */
class Pulse {
    val bands = FloatArray(BANDS)

    /** Whether there is sound, for a picture that stands still. */
    var sound by mutableStateOf(false)
    var time by mutableFloatStateOf(0f)

    /** Made-up sound, to show what this is about. */
    fun pose() {
        for (i in bands.indices) {
            val x = i / BANDS.toFloat()
            bands[i] = (0.66f - 0.36f * x + 0.24f * sin(x * 19f + time * 2.3f) + 0.11f * cos(x * 47f - time * 3.1f)).coerceIn(0.08f, 0.95f)
        }
    }
}

@Composable
private fun rememberPulse(l: LinkView?, calling: Boolean, moves: Boolean, show: Boolean): Pulse {
    val p = remember { Pulse() }
    val live = show || l != null && !l.paused
    LaunchedEffect(l?.peer, live, calling, moves) {
        if (!live) p.bands.fill(0f)
        val new = FloatArray(BANDS)
        if (!moves || !(live || calling)) {
            p.time += 0.001f
            p.sound = live && (show || !Core.there)
            // A pause between two words is no silence yet.
            var quiet = 6
            while (live && !show && Core.there && l != null) {
                Core.meters(l.peer, new)
                quiet = if (new.any { it > 0.04f }) 0 else quiet + 1
                p.sound = quiet < 6
                delay(250)
            }
            return@LaunchedEffect
        }
        var last = 0L
        while (true) withFrameNanos { now ->
            // Thirty pictures a second are plenty, and leave the battery alone.
            if (now - last < 30_000_000) return@withFrameNanos
            if (show) {
                p.pose()
            } else if (live) {
                if (Core.there && l != null) Core.meters(l.peer, new)
                // Up at once, down slowly, as the eye likes it.
                for (i in new.indices) p.bands[i] = if (new[i] > p.bands[i]) p.bands[i] + (new[i] - p.bands[i]) * 0.7f else maxOf(p.bands[i] - 0.045f, new[i])
            }
            p.time += if (last == 0L) 0f else ((now - last) / 1e9f).coerceAtMost(0.1f)
            last = now
        }
    }
    return p
}

/** The picture in the middle: the other device, this one, and the sound between them. With [show] it plays by itself. */
@Composable
fun Stage(modifier: Modifier = Modifier, high: Dp = 172.dp, show: Boolean = false, gate: Gate? = null) {
    val link = Hub.link
    val calling = Hub.calling
    val look = Hub.look
    val c = MaterialTheme.colorScheme
    val signs = LocalSigns.current
    val mode = if (link != null) Mode.of(link) else look.mode
    val out = mode?.way?.give != null
    val into = mode?.way?.take != null
    val live = show || link != null && !link.paused
    // What only changes now and then must not look like something that got stuck.
    val calm = !signs.motion || look.visual == Visual.CALM
    val pulse = rememberPulse(link, calling != null, !calm, show)
    val heard by animateFloatAsState(if (live && pulse.sound) 1f else 0f, MaterialTheme.motionScheme.slowEffectsSpec(), label = "heard")
    // Where the sound is made, and where it is heard.
    val made = if ((mode?.way?.give ?: mode?.way?.take) in listOf(Source.MIC, Source.BOTH)) Icons.Rounded.Mic else Icons.Rounded.MusicNote
    val here = rememberVectorPainter(if (out && into) Icons.Rounded.Headphones else if (out) made else Icons.AutoMirrored.Rounded.VolumeUp)
    val there = rememberVectorPainter(if (out && into) Icons.Rounded.Headphones else if (out) Icons.AutoMirrored.Rounded.VolumeUp else made)
    // Nobody yet: something between a phone and a screen, which then grows into what it is.
    val other = Hub.other ?: Kind.TABLET
    val me = Hub.me

    // Lines come, go and change colour instead of being there at once.
    val m = MaterialTheme.motionScheme
    val awake by animateFloatAsState(if (live || calling != null) 1f else 0f, m.slowEffectsSpec(), label = "awake")
    val lit by animateFloatAsState(if (live) 1f else 0f, m.slowEffectsSpec(), label = "lit")
    val inward by animateFloatAsState(if (into || !out) 1f else 0f, m.defaultEffectsSpec(), label = "in")
    val outward by animateFloatAsState(if (out) 1f else 0f, m.defaultEffectsSpec(), label = "out")
    // The chosen colour. Only when sound runs both ways at once, the way in needs another one.
    val inbound by animateColorAsState(if (into && out) signs.incoming else c.primary, m.slowEffectsSpec(), label = "inbound")

    // One kind of device grows into the other.
    val theirs = Shape.of(other, Hub.laptop)
    val mine = Shape.of(me.kind)
    val desk by animateFloatAsState(theirs.desk, m.slowEffectsSpec(), label = "desk")
    val slim by animateFloatAsState(theirs.slim, m.slowEffectsSpec(), label = "slim")
    val lap by animateFloatAsState(theirs.lap, m.slowEffectsSpec(), label = "lap")
    val left = Shape(desk, slim, lap)

    BoxWithConstraints(modifier.fillMaxWidth()) {
        // Air at both ends, and on a wide screen the two do not stand worlds apart.
        val span = minOf(maxWidth - 24.dp, high * 2.9f)
        Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
            if (!show) Headline(link, mode)
            Canvas(Modifier.width(span).padding(top = 10.dp).height(high)) {
                pulse.time // Draw again when it moves on.
                val idle = c.onSurfaceVariant.copy(alpha = 0.4f)
                val ink = lerp(idle, c.primary, lit)
                val frame = c.outlineVariant
                val left = device(left, 0f, frame, c.surfaceContainerLowest)
                val right = device(mine, 1f, frame, c.surfaceContainerLowest)
                val bands = pulse.bands
                if (calm) {
                    if (live) for ((s, icon) in listOf(left to there, right to here)) sign(s, icon, heard, c.primary, c.onSurfaceVariant)
                } else for (s in listOf(left, right)) screen(s.deflate(size.height * 0.05f), bands, look.visual, pulse.time, ink, c.onSurfaceVariant.copy(alpha = 0.14f), live)
                val gap = 10.dp.toPx()
                val between = Rect(left.right + gap + left.width * KEYS * lap, size.height * 0.12f, right.left - gap, size.height * 0.82f)
                val level = if (calling != null) 0.5f else if (live) (bands.average().toFloat() * 1.5f).coerceAtMost(1f) else 0f
                val still = awake < 0.02f
                val all = (inward + outward).coerceAtLeast(0.01f)
                var top = between.top
                for ((color, flow, share) in listOf(Triple(inbound, 1f, inward), Triple(c.primary, -1f, outward))) {
                    if (share < 0.01f) continue
                    val high = between.height * share / all
                    val line = lerp(frame, if (calm && live) lerp(idle, color, heard) else color, awake)
                    stream(Rect(between.left, top, between.right, top + high), level, pulse.time, flow, line.copy(alpha = line.alpha * share), awake, still || calm)
                    top += high
                }
            }
            Under(left.wide(high, span) / 2, span - mine.wide(high, span) / 2, span) {
                Name(link?.name ?: calling?.name ?: "Other device")
                Name(me.name.ifEmpty { "This phone".mine })
            }
            // Of this one only beside the other: alone, Android shows it anyway.
            Show(link?.takeIf { !show && !(it.power.none && me.power.none) }) { l ->
                Under(left.wide(high, span) / 2, span - mine.wide(high, span) / 2, span) {
                    Box { Batteries(l.power, iconOf(l.kind, l.laptop)) }
                    Box { Batteries(me.power, iconOf(me.kind), gate?.nearby()) }
                }
            }
        }
    }
}

@Composable
private fun Name(text: String) = Swap(text, at = Alignment.TopCenter) {
    Text(
        it, Modifier.padding(top = 6.dp), style = MaterialTheme.typography.labelLarge,
        maxLines = 1, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.Center,
    )
}

/** Two things, each in the middle under its device, but never past the edge. */
@Composable
private fun Under(left: Dp, right: Dp, span: Dp, content: @Composable () -> Unit) = Layout(content, Modifier.fillMaxWidth()) { all, room ->
    val most = room.maxWidth / 2 - 6.dp.roundToPx()
    val names = all.map { it.measure(Constraints(maxWidth = most)) }
    val start = (room.maxWidth - span.roundToPx()) / 2
    layout(room.maxWidth, names.maxOf { it.height }) {
        names.zip(listOf(left, right)).forEach { (n, at) ->
            n.place((start + at.roundToPx() - n.width / 2).coerceIn(0, room.maxWidth - n.width), 0)
        }
    }
}

/** How far the keyboard of a laptop sticks out at each side, as a share of its screen. */
private const val KEYS = 0.07f

/**
 * How a device is drawn. [desk]: 1 stands on a desk, 0 is held in a hand. [slim]: how wide it is for its height.
 * [lap]: 1 stands on its own keyboard, 0 on a foot.
 */
private data class Shape(val desk: Float, val slim: Float, val lap: Float = 0f) {
    val tall get() = 0.96f + (0.74f - 0.96f) * desk

    fun wide(high: Dp, span: Dp) = minOf(high * tall * slim, span * (0.42f + 0.08f * desk))

    companion object {
        fun of(k: Kind, laptop: Boolean = false) = when (k) {
            Kind.PC -> Shape(1f, if (laptop) 1.7f else 1.55f, if (laptop) 1f else 0f)
            Kind.TABLET -> Shape(0f, 0.75f)
            Kind.PHONE -> Shape(0f, 0.48f)
        }
    }
}

/** What stands above the picture. */
private sealed interface Head {
    data class Delay(val ms: Float, val road: Road, val inline: Boolean) : Head
    data class Code(val code: String, val step: String) : Head
    data class Words(val text: String, val waits: Boolean) : Head
}

/** The delay when sound flows, and words when it does not. */
@Composable
private fun Headline(link: LinkView?, mode: Mode?) {
    val c = MaterialTheme.colorScheme
    val signs = LocalSigns.current
    val calling = Hub.calling
    val r = link?.main?.report
    val head = when {
        link != null && link.paused -> Head.Words("Paused", false)
        link?.trouble != null -> Head.Words(link.trouble, false)
        link != null && r != null && r.playing && r.delayMs > 0 -> Head.Delay(r.delayMs, link.road, link.inline)
        link != null && mode == null -> Head.Words("Connected. Choose what to do", false)
        link != null -> Head.Words("Waiting for sound", true)
        calling?.code != null -> Head.Code(calling.code, calling.step)
        calling != null -> Head.Words("${calling.step} ${calling.name}", true)
        else -> Head.Words("Pick a device below", false)
    }
    // Another delay is the same headline, other words are not.
    Swap(head, Modifier.fillMaxWidth(), Alignment.Center, { if (it is Head.Words) it.text else it::class }) { h ->
        Box(Modifier.fillMaxWidth().heightIn(min = 56.dp), Alignment.Center) {
            when (h) {
                is Head.Delay -> Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween, Alignment.CenterVertically) {
                    Row(verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        val m = MaterialTheme.motionScheme
                        val color by animateColorAsState(if (h.ms < 45) signs.good else if (h.ms < 120) signs.warn else c.onSurface, m.slowEffectsSpec(), label = "delay")
                        // Counts up from nothing when sound starts, and runs along after that.
                        val run = remember { Animatable(if (signs.motion) 0f else h.ms) }
                        // Not all the time: that cannot be read, and a screen reader never gets to speak.
                        val latest by rememberUpdatedState(h.ms)
                        LaunchedEffect(Unit) {
                            while (true) {
                                run.animateTo(latest, m.slowEffectsSpec())
                                delay(2000)
                            }
                        }
                        Text(if (run.isRunning) "${run.value.roundToInt()}" else ms(run.value), style = MaterialTheme.typography.displayMedium, color = color)
                        Text("ms delay", Modifier.padding(bottom = 7.dp), style = MaterialTheme.typography.bodyMedium, color = c.onSurfaceVariant)
                    }
                    val (icon, name) = roadOf(h.road)
                    val slow = h.inline && h.road != Road.ADB && h.road != Road.BLUETOOTH
                    Tag(if (slow) "$name, TCP" else name, if (slow) signs.warn else c.onSurfaceVariant, icon)
                }
                is Head.Code -> Column(horizontalAlignment = Alignment.CenterHorizontally) {
                    Text(h.code, style = MaterialTheme.typography.headlineLarge, color = c.primary)
                    Text("${h.step}. It shows the same code", style = MaterialTheme.typography.bodySmall, color = c.onSurfaceVariant)
                }
                is Head.Words -> Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(h.text, Modifier.weight(1f, false), style = MaterialTheme.typography.titleMedium, textAlign = TextAlign.Center)
                    if (h.waits) Waiting()
                }
            }
        }
    }
}

/** Three dots that hop one after the other. */
@Composable
private fun Waiting() {
    val c = MaterialTheme.colorScheme.primary
    val t = if (LocalSigns.current.motion) {
        rememberInfiniteTransition("waiting").animateFloat(0f, 1f, infiniteRepeatable(tween(1100, easing = LinearEasing)), "hop")
    } else {
        null
    }
    Canvas(Modifier.size(width = 26.dp, height = 16.dp)) {
        for (i in 0..2) {
            val up = t?.let { maxOf(0f, sin((it.value - i * 0.14f) * 2 * PI.toFloat())) } ?: 0f
            drawCircle(c.copy(alpha = 0.45f + 0.55f * up), 2.6.dp.toPx(), Offset((4 + 9 * i).dp.toPx(), size.height * 0.68f - up * 5.dp.toPx()))
        }
    }
}

/** A device at the left or right end. Gives back where its screen is. */
private fun DrawScope.device(s: Shape, side: Float, frame: Color, glass: Color): Rect {
    // The keyboard sticks out at both sides of the screen.
    val all = s.wide(size.height.toDp(), size.width.toDp()).toPx()
    val w = all / (1 + 2 * KEYS * s.lap)
    val h = size.height * s.tall
    val at = Rect(Offset((size.width - all) * side + (all - w) / 2, size.height * (0.02f + 0.02f * s.desk)), Size(w, h))
    if (s.desk > 0.01f) {
        val keys = frame.copy(alpha = frame.alpha * s.desk * s.lap)
        val slab = Rect(at.center.x - all / 2, at.bottom, at.center.x + all / 2, at.bottom + size.height * 0.055f)
        val (top, low) = CornerRadius(2.dp.toPx()) to CornerRadius(slab.height * 0.9f)
        drawPath(Path().apply { addRoundRect(RoundRect(slab, top, top, low, low)) }, keys)
        val stand = frame.copy(alpha = frame.alpha * s.desk * (1 - s.lap))
        val neck = Size(w * 0.18f, size.height * 0.1f)
        drawRect(stand, Offset(at.center.x - neck.width / 2, at.bottom), neck)
        val foot = Size(w * 0.44f, size.height * 0.04f)
        drawRoundRect(stand, Offset(at.center.x - foot.width / 2, at.bottom + neck.height), foot, CornerRadius(foot.height))
    }
    val round = (20 - 6 * s.desk).dp.toPx()
    val edge = 4.dp.toPx()
    drawRoundRect(frame, at.topLeft, at.size, CornerRadius(round))
    val inner = at.deflate(edge)
    drawRoundRect(glass, inner.topLeft, inner.size, CornerRadius(round - edge))
    val held = 1 - s.desk
    val lens = Size(w * 0.24f, 3.dp.toPx())
    drawRoundRect(frame.copy(alpha = frame.alpha * held), Offset(at.center.x - lens.width / 2, at.top + 9.dp.toPx()), lens, CornerRadius(lens.height))
    return Rect(at.left, at.top + (10 * held).dp.toPx(), at.right, at.bottom)
}

/** Bars, dots or a wave inside a screen. */
private fun DrawScope.screen(at: Rect, bands: FloatArray, v: Visual, time: Float, color: Color, faint: Color, live: Boolean) {
    val narrow = at.width < 90.dp.toPx()
    val n = if (narrow) BANDS / 2 else BANDS
    val step = at.width / n
    val wide = step * 0.6f
    for (i in 0 until n) {
        val b = if (!live) 0f else if (narrow) maxOf(bands[i * 2], bands[i * 2 + 1]) else bands[i]
        val x = at.left + i * step + (step - wide) / 2
        when (v) {
            Visual.DOTS -> {
                val rows = 9
                val side = minOf(wide, at.height / rows * 0.6f)
                for (d in 0 until rows) {
                    val on = live && d / rows.toFloat() < b
                    val y = at.bottom - (d + 0.7f) * at.height / rows
                    drawCircle(if (on) color.copy(alpha = 0.45f + 0.55f * d / rows) else faint, side / 2, Offset(x + wide / 2, y))
                }
            }
            Visual.BARS, Visual.CALM -> {
                val tall = maxOf(at.height * (0.02f + 0.96f * b), wide)
                drawRoundRect(color, Offset(x, at.bottom - tall), Size(wide, tall), CornerRadius(wide / 3))
            }
            Visual.WAVES -> {
                val tall = maxOf(at.height * (0.05f + 0.9f * b), wide)
                val sway = 0.75f + 0.25f * sin(time * 2f + i * 0.35f)
                drawRoundRect(color.copy(alpha = color.alpha * sway), Offset(x, at.center.y - tall / 2), Size(wide, tall), CornerRadius(wide / 2))
            }
        }
    }
}

/** Instead of that when nothing is to move: lit as long as there is sound. */
private fun DrawScope.sign(at: Rect, icon: VectorPainter, lit: Float, on: Color, off: Color) {
    val r = minOf(at.width, at.height) * 0.3f
    drawCircle(lerp(off.copy(alpha = 0.1f), on.copy(alpha = 0.22f), lit), r, at.center)
    translate(at.center.x - r * 0.55f, at.center.y - r * 0.55f) {
        with(icon) { draw(Size(r * 1.1f, r * 1.1f), colorFilter = ColorFilter.tint(lerp(off.copy(alpha = 0.6f), on, lit))) }
    }
}

/** Strands of sound on their way. [flow] 1 goes right, -1 left. */
private fun DrawScope.stream(at: Rect, level: Float, time: Float, flow: Float, color: Color, awake: Float, still: Boolean) {
    if (at.width < 8) return
    val mid = at.center.y
    for (s in 0 until 3) {
        val path = Path()
        val points = 36
        for (i in 0..points) {
            val t = i / points.toFloat()
            val ends = sin(t * PI.toFloat()).coerceAtLeast(0f).pow(0.8f)
            val phase = t * (1.3f + s * 0.4f) * 2 * PI.toFloat() - flow * time * (3.2f + s * 0.9f) + s * 1.3f
            val tall = if (still) 0f else at.height * 0.42f * (0.12f + 0.88f * level) * awake
            val p = Offset(at.left + t * at.width, mid + sin(phase) * tall * ends * (1f - s * 0.2f))
            if (i == 0) path.moveTo(p.x, p.y) else path.lineTo(p.x, p.y)
        }
        drawPath(path, color.copy(alpha = color.alpha * floatArrayOf(1f, 0.55f, 0.3f)[s]), style = Stroke((3.2f - s * 0.8f).dp.toPx(), cap = StrokeCap.Round))
        if (still) {
            // Which way it goes.
            if (awake > 0.02f) for (n in -1..1) {
                val r = 5.dp.toPx()
                val x = at.center.x + n * 11.dp.toPx() + flow * r / 2
                val head = Path().apply { moveTo(x - r * flow, mid - r); lineTo(x, mid); lineTo(x - r * flow, mid + r) }
                drawPath(head, color.copy(alpha = color.alpha * awake), style = Stroke(2.6f.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round))
            }
            return
        }
    }
    for (d in 0 until 3) {
        val t = (time * 0.35f + d / 3f) % 1f
        val x = if (flow > 0) t else 1 - t
        drawCircle(color, (3.5f * sin(t * PI.toFloat()) + 0.5f).dp.toPx(), Offset(at.left + x * at.width, mid))
    }
}
