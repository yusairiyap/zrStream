package com.zr.zrstream.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Cable
import androidx.compose.material.icons.rounded.Public
import androidx.compose.material.icons.rounded.Usb
import androidx.compose.material.icons.rounded.Wifi
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.zr.zrstream.mine
import com.zr.zrstream.Core
import com.zr.zrstream.Hub
import com.zr.zrstream.Kind
import com.zr.zrstream.LinkView
import com.zr.zrstream.Mode
import com.zr.zrstream.Road
import com.zr.zrstream.Visual
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.pow
import kotlin.math.sin

private const val BANDS = 24

fun roadOf(r: Road): Pair<ImageVector, String> = when (r) {
    Road.ADB -> Icons.Rounded.Usb to "USB cable"
    Road.USB -> Icons.Rounded.Usb to "USB network"
    Road.CABLE -> Icons.Rounded.Cable to "Wired"
    Road.WIFI -> Icons.Rounded.Wifi to "Wi-Fi"
    Road.VPN -> Icons.Rounded.Public to "VPN or far away"
}

/** How loud each band is, and the time that moves the waves. Only read while drawing. */
class Pulse {
    val bands = FloatArray(BANDS)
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
        if (!moves || !(live || calling)) {
            if (live && (show || !Core.there)) p.pose()
            p.time += 0.001f
            return@LaunchedEffect
        }
        val new = FloatArray(BANDS)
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
fun Stage(modifier: Modifier = Modifier, high: Dp = 172.dp, show: Boolean = false) {
    val link = Hub.link
    val calling = Hub.snap.calling
    val look = Hub.look
    val c = MaterialTheme.colorScheme
    val signs = LocalSigns.current
    val mode = if (link != null) Mode.of(link) else look.mode
    val out = mode?.way?.give != null
    val into = mode?.way?.take != null
    val live = show || link != null && !link.paused
    val pulse = rememberPulse(link, calling != null, look.motion && look.visual != Visual.CALM, show)
    val other = link?.kind ?: Kind.PC
    val me = Hub.snap.me

    Column(modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
        if (!show) Headline(link, mode)
        Canvas(Modifier.fillMaxWidth().padding(top = 10.dp).height(high)) {
            pulse.time // Draw again when it moves on.
            val idle = c.onSurfaceVariant.copy(alpha = 0.4f)
            val tone = if (!live) idle else if (into) signs.incoming else c.primary
            val frame = c.outlineVariant
            val left = if (other == Kind.PC) monitor(frame, c.surfaceContainerLowest) else handset(frame, c.surfaceContainerLowest, 0f, if (other == Kind.TABLET) 0.75f else 0.48f)
            val right = handset(frame, c.surfaceContainerLowest, 1f, if (me.kind == Kind.TABLET) 0.75f else 0.48f)
            val bands = pulse.bands
            for (s in listOf(left, right)) screen(s.deflate(size.height * 0.05f), bands, look.visual, pulse.time, tone, c.onSurfaceVariant.copy(alpha = 0.14f), live)
            val gap = 10.dp.toPx()
            val between = Rect(left.right + gap, size.height * 0.12f, right.left - gap, size.height * 0.82f)
            val level = if (calling != null) 0.5f else if (live) (bands.average().toFloat() * 1.5f).coerceAtMost(1f) else 0f
            val still = !(live || calling != null)
            val ways = buildList {
                if (into || !out) add((if (still) frame else signs.incoming) to 1f)
                if (out) add((if (still) frame else c.primary) to -1f)
            }
            ways.forEachIndexed { i, (color, flow) ->
                val part = between.height / ways.size
                stream(Rect(between.left, between.top + i * part, between.right, between.top + (i + 1) * part), level, pulse.time, flow, color, still || look.visual == Visual.CALM)
            }
        }
        Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
            Name(link?.name ?: calling?.name ?: "Your computer", TextAlign.Start)
            Name(me.name.ifEmpty { "This phone".mine }, TextAlign.End)
        }
    }
}

@Composable
private fun Name(text: String, align: TextAlign) = Box(Modifier) {
    Text(
        text, Modifier.padding(top = 6.dp), style = MaterialTheme.typography.labelLarge,
        maxLines = 1, overflow = TextOverflow.Ellipsis, textAlign = align,
    )
}

/** The delay when sound flows, and words when it does not. */
@Composable
private fun Headline(link: LinkView?, mode: Mode?) {
    val c = MaterialTheme.colorScheme
    val signs = LocalSigns.current
    val calling = Hub.snap.calling
    val r = link?.main?.report
    Box(Modifier.fillMaxWidth().heightIn(min = 52.dp), Alignment.Center) {
        if (link != null && !link.paused && link.trouble == null && r != null && r.playing && r.delayMs > 0) {
            Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween, Alignment.CenterVertically) {
                Row(verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    val color = if (r.delayMs < 45) signs.good else if (r.delayMs < 120) signs.warn else c.onSurface
                    Text(ms(r.delayMs), style = MaterialTheme.typography.displayMedium, color = color)
                    Text("ms delay", Modifier.padding(bottom = 7.dp), style = MaterialTheme.typography.bodyMedium, color = c.onSurfaceVariant)
                }
                val (icon, name) = roadOf(link.road)
                Tag(if (link.inline && link.road != Road.ADB) "$name, TCP" else name, if (link.inline && link.road != Road.ADB) signs.warn else c.onSurfaceVariant, icon)
            }
            return@Box
        }
        val words = when {
            link != null && link.paused -> "Paused"
            link?.trouble != null -> link.trouble
            link != null && mode == null -> "Connected. Choose what to do"
            link != null -> "Waiting for sound"
            calling?.code != null -> null
            calling != null -> "${calling.step} ${calling.name}…"
            else -> "Pick your computer below"
        }
        if (words == null) {
            Column(horizontalAlignment = Alignment.CenterHorizontally) {
                Text(calling?.code.orEmpty(), style = MaterialTheme.typography.headlineLarge, color = c.primary)
                Text("${calling?.step}. It shows the same code", style = MaterialTheme.typography.bodySmall, color = c.onSurfaceVariant)
            }
        } else {
            Text(words, style = MaterialTheme.typography.titleMedium, textAlign = TextAlign.Center)
        }
    }
}

/** The computer at the left. Gives back where its screen is. */
private fun DrawScope.monitor(frame: Color, glass: Color): Rect {
    val h = size.height * 0.74f
    val w = minOf(h * 1.55f, size.width * 0.5f)
    val at = Rect(0f, size.height * 0.04f, w, size.height * 0.04f + h)
    val neck = Size(w * 0.18f, size.height * 0.1f)
    drawRect(frame, Offset(at.center.x - neck.width / 2, at.bottom), neck)
    val foot = Size(w * 0.44f, size.height * 0.04f)
    drawRoundRect(frame, Offset(at.center.x - foot.width / 2, at.bottom + neck.height), foot, CornerRadius(foot.height))
    device(at, frame, glass, 14.dp.toPx())
    return at
}

/** A phone or tablet, at the left or right end. */
private fun DrawScope.handset(frame: Color, glass: Color, side: Float, ratio: Float): Rect {
    val h = size.height * 0.96f
    val w = minOf(h * ratio, size.width * 0.42f)
    val at = Rect(Offset((size.width - w) * side, (size.height - h) / 2), Size(w, h))
    device(at, frame, glass, 20.dp.toPx())
    val lens = Size(w * 0.24f, 3.dp.toPx())
    drawRoundRect(frame, Offset(at.center.x - lens.width / 2, at.top + 9.dp.toPx()), lens, CornerRadius(lens.height))
    return Rect(at.left, at.top + 10.dp.toPx(), at.right, at.bottom)
}

private fun DrawScope.device(at: Rect, frame: Color, glass: Color, round: Float) {
    val edge = 4.dp.toPx()
    drawRoundRect(frame, at.topLeft, at.size, CornerRadius(round))
    val inner = at.deflate(edge)
    drawRoundRect(glass, inner.topLeft, inner.size, CornerRadius(round - edge))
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

/** Strands of sound on their way. [flow] 1 goes right, -1 left. */
private fun DrawScope.stream(at: Rect, level: Float, time: Float, flow: Float, color: Color, still: Boolean) {
    if (at.width < 8) return
    val mid = at.center.y
    for (s in 0 until 3) {
        val path = Path()
        val points = 36
        for (i in 0..points) {
            val t = i / points.toFloat()
            val ends = sin(t * PI.toFloat()).coerceAtLeast(0f).pow(0.8f)
            val phase = t * (1.3f + s * 0.4f) * 2 * PI.toFloat() - flow * time * (3.2f + s * 0.9f) + s * 1.3f
            val tall = if (still) 0f else at.height * 0.42f * (0.12f + 0.88f * level)
            val p = Offset(at.left + t * at.width, mid + sin(phase) * tall * ends * (1f - s * 0.2f))
            if (i == 0) path.moveTo(p.x, p.y) else path.lineTo(p.x, p.y)
        }
        drawPath(path, color.copy(alpha = color.alpha * floatArrayOf(1f, 0.55f, 0.3f)[s]), style = Stroke((3.2f - s * 0.8f).dp.toPx(), cap = StrokeCap.Round))
        if (still) return
    }
    for (d in 0 until 3) {
        val t = (time * 0.35f + d / 3f) % 1f
        val x = if (flow > 0) t else 1 - t
        drawCircle(color, (3.5f * sin(t * PI.toFloat()) + 0.5f).dp.toPx(), Offset(at.left + x * at.width, mid))
    }
}
