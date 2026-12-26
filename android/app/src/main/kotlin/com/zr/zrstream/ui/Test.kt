package com.zr.zrstream.ui

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ShowChart
import androidx.compose.material.icons.rounded.BarChart
import androidx.compose.material.icons.rounded.Bolt
import androidx.compose.material.icons.rounded.Checklist
import androidx.compose.material.icons.rounded.CloudOff
import androidx.compose.material.icons.rounded.HourglassBottom
import androidx.compose.material.icons.rounded.HourglassFull
import androidx.compose.material.icons.rounded.Movie
import androidx.compose.material.icons.rounded.MusicNote
import androidx.compose.material.icons.rounded.NetworkCheck
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Repeat
import androidx.compose.material.icons.rounded.Replay
import androidx.compose.material.icons.rounded.Speed
import androidx.compose.material.icons.rounded.SportsEsports
import androidx.compose.material.icons.rounded.Timer
import androidx.compose.material3.Button
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearWavyProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.layoutId
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.zr.zrstream.Hub
import com.zr.zrstream.Level
import com.zr.zrstream.Measured
import com.zr.zrstream.Mode
import com.zr.zrstream.TestResult
import kotlin.math.ceil
import kotlin.math.roundToInt

@Composable
fun Test() {
    val link = Hub.link
    val test = Hub.snap.test
    var seconds by rememberSaveable { mutableIntStateOf(10) }
    Pane("Test the connection", Icons.Rounded.NetworkCheck, Modifier.layoutId(ACROSS)) {
        Text(
            "Sends packets like those of real sound both ways, then plays what arrived back against every preset. You see which one holds, and how quick it is. Nothing needs to play.",
            style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        val running = test?.takeIf { it.done == null }
        Show(running) { t ->
            Text("Testing the way to ${t.name}…", style = MaterialTheme.typography.titleSmall)
            val far by animateFloatAsState(t.progress, MaterialTheme.motionScheme.slowEffectsSpec(), label = "progress")
            LinearWavyProgressIndicator({ far }, Modifier.fillMaxWidth())
        }
        Show(running == null && link == null) { Text("Connect to a device first.", style = MaterialTheme.typography.titleSmall) }
        Show(link.takeIf { running == null }) { l ->
            Choice(listOf(5 to "Quick, 5 s", 10 to "10 s", 45 to "Long, 45 s"), seconds, icon = { when (it) { 5 -> Icons.Rounded.Bolt; 10 -> Icons.Rounded.Timer; else -> Icons.Rounded.HourglassFull } }) { seconds = it }
            Button({ Hub.test(l.peer, seconds) }, Modifier.fillMaxWidth().height(56.dp)) { Icon(if (test?.done != null) Icons.Rounded.Replay else Icons.Rounded.PlayArrow, null, Modifier.padding(end = 8.dp).size(24.dp)); Text(if (test?.done != null) "Test again" else "Start", style = MaterialTheme.typography.titleMedium) }
        }
    }
    val done = test?.done
    Show(done) { Verdict(it) }
    Show(done) { Compared(it) }
    Show(done) { Quick(it) }
    Show(done) { InTime(it) }
    Show(done) { Arrived(it) }
}

@Composable
private fun colorOf(score: Int): Color {
    val s = LocalSigns.current
    return if (score >= 90) s.good else if (score >= 60) s.warn else MaterialTheme.colorScheme.error
}

private fun chosen(voice: Boolean) = if (voice) Hub.config.voice else Hub.config.music

private fun voice() = (Hub.link?.let { Mode.of(it) } ?: Hub.look.mode).voice

@Composable
private fun Verdict(r: TestResult) {
    val voice = voice()
    val now = chosen(voice)
    val mine = r.presets.find { it.preset == now }
    val best = r.presets.find { it.preset == r.best }
    val c = MaterialTheme.colorScheme
    if (mine != null) {
        val color = tint(colorOf(mine.score))
        Column(
            Modifier.fillMaxWidth().glide().clip(RoundedCornerShape(24.dp)).background(color.copy(alpha = 0.14f)).padding(18.dp),
            Arrangement.spacedBy(12.dp),
        ) {
            Row(horizontalArrangement = Arrangement.spacedBy(18.dp), verticalAlignment = Alignment.CenterVertically) {
                Ring(mine.score, color)
                Column(Modifier.weight(1f), Arrangement.spacedBy(4.dp)) {
                    val word = if (mine.score >= 97) "Perfect" else if (mine.score >= 90) "Good" else if (mine.score >= 60) "Some dropouts" else "Many dropouts"
                    Text(word, style = MaterialTheme.typography.headlineSmall)
                    Text("${mine.name}, about ${ms(mine.delayMs)} ms", style = MaterialTheme.typography.bodyMedium, color = c.onSurfaceVariant)
                    Show(best?.takeIf { it.preset != now }) { b ->
                        Button({ Hub.choose(b.preset, voice) }, Modifier.padding(top = 6.dp)) { ButtonFace(iconOfPreset(b.preset), "Use ${b.name}") }
                    }
                }
            }
            Row {
                Cell(Icons.Rounded.Repeat, "Round trip", "${ms(r.rttMs)} ms")
                Cell(Icons.Rounded.CloudOff, "Lost", "${(maxOf(r.down.loss, r.up.loss) * 10).roundToInt() / 10f} %")
                Cell(Icons.Rounded.HourglassBottom, "Latest", "${ms(maxOf(r.down.worst, r.up.worst))} ms")
            }
        }
    }
}

@Composable
private fun RowScope.Cell(icon: ImageVector, name: String, value: String) {
    val c = MaterialTheme.colorScheme
    Column(Modifier.weight(1f), horizontalAlignment = Alignment.CenterHorizontally) {
        Row(horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically) {
            Icon(icon, null, Modifier.size(13.dp), c.onSurfaceVariant)
            Text(name, style = MaterialTheme.typography.labelSmall, color = c.onSurfaceVariant, maxLines = 1)
        }
        Text(value, style = MaterialTheme.typography.titleSmall, maxLines = 1)
    }
}

@Composable
private fun Compared(r: TestResult) {
    val now = chosen(voice())
    val c = MaterialTheme.colorScheme
    Pane("Every preset on this connection", Icons.Rounded.Checklist) {
        for (v in r.presets) {
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
                Icon(iconOfPreset(v.preset), null, Modifier.size(18.dp), if (v.preset == now) c.primary else c.onSurfaceVariant)
                Text(v.name, Modifier.width(92.dp), style = MaterialTheme.typography.bodyMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Meter(grown((v.score / 100f).coerceAtLeast(0.02f)), colorOf(v.score), Modifier.weight(1f))
                Column(Modifier.width(58.dp), horizontalAlignment = Alignment.End) {
                    Text("${ms(v.delayMs)} ms", style = MaterialTheme.typography.labelMedium)
                    Show(Hub.config.level == Level.POWER) { Text("${(v.dropouts * 10).roundToInt() / 10f}/min", style = MaterialTheme.typography.labelSmall, color = c.onSurfaceVariant) }
                }
            }
        }
    }
}

@Composable
private fun Arrived(r: TestResult) {
    val c = MaterialTheme.colorScheme
    Pane("How packets arrived", Icons.Rounded.BarChart) {
        Text("From the start of the test to its end. Tall ones came late, red ones never did.", style = MaterialTheme.typography.bodySmall, color = c.onSurfaceVariant)
        Trace("To here", r.down, LocalSigns.current.incoming)
        Trace("From here", r.up, c.primary)
    }
}

/** Up to where a delay suits games, and films, in ms. */
private const val GAMES = 45f
private const val FILMS = 120f

/** Every preset on one line of time, above what that delay is good for. */
@Composable
private fun Quick(r: TestResult) {
    val now = chosen(voice())
    val c = MaterialTheme.colorScheme
    val all = r.presets.sortedBy { it.delayMs }
    val most = maxOf(160f, (all.lastOrNull()?.delayMs ?: 0f) * 1.12f)
    Pane("How quick each preset is", Icons.Rounded.Speed) {
        Text("Further left is quicker. Green ones hold on this connection, the others drop out.", style = MaterialTheme.typography.bodySmall, color = c.onSurfaceVariant)
        BoxWithConstraints(Modifier.fillMaxWidth()) {
            val sign = 28.dp
            // Those too close to each other stand higher.
            val rows = mutableListOf<Float>()
            val spots = all.map { v ->
                val x = (maxWidth.value * v.delayMs / most).coerceIn(sign.value / 2, maxWidth.value - sign.value / 2)
                val row = rows.indexOfFirst { x - it >= sign.value + 2 }.takeIf { it >= 0 } ?: rows.size
                if (row == rows.size) rows.add(x) else rows[row] = x
                Triple(v, x, row)
            }
            Row(Modifier.fillMaxWidth().height((maxOf(2, rows.size) * 31 + 30).dp).clip(RoundedCornerShape(14.dp))) {
                Zone(Icons.Rounded.SportsEsports, "Games", GAMES / most, 0.05f)
                Zone(Icons.Rounded.Movie, "Films", (FILMS - GAMES) / most, 0.1f)
                Zone(Icons.Rounded.MusicNote, "Music", (most - FILMS) / most, 0.15f)
            }
            for ((v, x, row) in spots) {
                val color = colorOf(v.score)
                Box(
                    Modifier.align(Alignment.BottomStart).offset((x - sign.value / 2).dp, -(26 + row * 31).dp).size(sign).clip(CircleShape)
                        .background(c.surfaceContainer).background(color.copy(alpha = 0.25f))
                        .border(2.dp, if (v.preset == now) c.primary else Color.Transparent, CircleShape),
                    Alignment.Center,
                ) { Icon(iconOfPreset(v.preset), "${v.name}, ${ms(v.delayMs)} ms", Modifier.size(16.dp), color) }
            }
        }
        BoxWithConstraints(Modifier.fillMaxWidth()) {
            for (at in listOf(GAMES, FILMS)) {
                Text("${at.roundToInt()} ms", Modifier.offset(maxWidth * (at / most) - 24.dp).width(48.dp), style = MaterialTheme.typography.labelSmall, color = c.onSurfaceVariant, textAlign = TextAlign.Center, maxLines = 1)
            }
        }
    }
}

@Composable
private fun RowScope.Zone(icon: ImageVector, name: String, share: Float, shade: Float) {
    val c = MaterialTheme.colorScheme.onSurfaceVariant
    BoxWithConstraints(Modifier.weight(share).fillMaxHeight().background(c.copy(alpha = shade)).padding(bottom = 5.dp), Alignment.BottomCenter) {
        Row(horizontalArrangement = Arrangement.spacedBy(3.dp), verticalAlignment = Alignment.CenterVertically) {
            if (this@BoxWithConstraints.maxWidth > 64.dp) Icon(icon, null, Modifier.size(12.dp), c)
            Text(name, style = MaterialTheme.typography.labelSmall, color = c, maxLines = 1, softWrap = false)
        }
    }
}

/** How much of the test was complete after each bit of time. */
@Composable
private fun InTime(r: TestResult) {
    val c = MaterialTheme.colorScheme
    // To where nearly all are there. Single late ones would squeeze the rest to a line.
    val most = maxOf(r.down.most, r.up.most)
    val span = ceil(maxOf(8f, minOf(most * 2.5f, maxOf(r.down.worst, r.up.worst))))
    val lines = listOf(r.down.line to LocalSigns.current.incoming, r.up.line to c.primary)
    val far = grown(1f)
    Pane("How long to wait for packets", Icons.AutoMirrored.Rounded.ShowChart) {
        Text(
            "How much of the test was complete after that time. The steeper it climbs, the steadier the network. ${ms(most)} ms are enough for 95 of 100 packets.",
            style = MaterialTheme.typography.bodySmall, color = c.onSurfaceVariant,
        )
        Row(Modifier.height(112.dp), Arrangement.spacedBy(8.dp)) {
            Column(Modifier.fillMaxHeight(), Arrangement.SpaceBetween, Alignment.End) {
                for (t in listOf("100 %", "50 %", "0 %")) Text(t, style = MaterialTheme.typography.labelSmall, color = c.onSurfaceVariant)
            }
            Canvas(Modifier.weight(1f).fillMaxHeight().padding(vertical = 7.dp)) {
                for (y in listOf(0f, 0.5f, 1f)) drawLine(c.outlineVariant, Offset(0f, size.height * y), Offset(size.width, size.height * y), 1.dp.toPx())
                clipRect(top = -4.dp.toPx(), right = size.width * far, bottom = size.height + 4.dp.toPx()) {
                    for ((line, color) in lines) {
                        val path = Path()
                        for (i in 0..STEPS) {
                            val by = span * i / STEPS
                            // Below 0 are the lost ones: they never come.
                            val y = size.height * (1 - line.count { it in 0f..by } / maxOf(1, line.size).toFloat())
                            if (i == 0) path.moveTo(0f, y) else path.lineTo(size.width * i / STEPS, y)
                        }
                        drawPath(path, color, style = Stroke(2.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round))
                    }
                }
            }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(14.dp), verticalAlignment = Alignment.CenterVertically) {
            for ((name, color) in listOf("To here" to lines[0].second, "From here" to lines[1].second)) {
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                    Box(Modifier.size(14.dp, 3.dp).clip(CircleShape).background(color))
                    Text(name, style = MaterialTheme.typography.labelSmall, color = c.onSurfaceVariant)
                }
            }
            Text("0 to ${span.roundToInt()} ms late", Modifier.weight(1f), style = MaterialTheme.typography.labelSmall, color = c.onSurfaceVariant, textAlign = TextAlign.End)
        }
    }
}

private const val STEPS = 48

@Composable
private fun Ring(score: Int, color: Color) {
    val far = grown(score / 100f)
    val track = MaterialTheme.colorScheme.surfaceContainerHighest
    Box(Modifier.size(104.dp), Alignment.Center) {
        Canvas(Modifier.size(104.dp).padding(6.dp)) {
            val pen = Stroke(11.dp.toPx(), cap = StrokeCap.Round)
            drawArc(track, 0f, 360f, false, style = pen)
            drawArc(color, -90f, 360f * far, false, style = pen)
        }
        Text("${(far * 100).roundToInt().coerceIn(0, 100)}", style = MaterialTheme.typography.headlineLarge, textAlign = TextAlign.Center)
    }
}

/** How late packets were over time. Lost ones are marks at the bottom. */
@Composable
private fun Trace(name: String, m: Measured, color: Color) {
    val c = MaterialTheme.colorScheme
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
            Text(name, style = MaterialTheme.typography.titleSmall)
            Text("${(m.loss * 10).roundToInt() / 10f} % lost, worst ${ms(m.worst)} ms", style = MaterialTheme.typography.bodySmall, color = c.onSurfaceVariant)
        }
        val bad = c.error
        Canvas(Modifier.fillMaxWidth().height(64.dp).clip(RoundedCornerShape(14.dp)).background(c.surfaceContainerHigh).padding(8.dp)) {
            val top = maxOf(10f, (m.line.maxOrNull() ?: 0f) * 1.1f)
            val step = size.width / maxOf(1, m.line.size)
            m.line.forEachIndexed { i, v ->
                val tall = if (v < 0) 5.dp.toPx() else maxOf(size.height * v / top, 2.dp.toPx())
                drawRoundRect(if (v < 0) bad else color, Offset(i * step, size.height - tall), Size(step * 0.7f, tall), CornerRadius(step * 0.35f))
            }
        }
    }
}

/** The delay of the last minute. */
@Composable
fun Spark(v: List<Float>, modifier: Modifier) {
    val color = MaterialTheme.colorScheme.primary
    Canvas(modifier) {
        val top = maxOf(20f, v.max()) * 1.25f
        val path = Path()
        v.forEachIndexed { i, y ->
            val x = size.width * i / (v.size - 1)
            val h = size.height * (1 - (y / top).coerceIn(0.02f, 1f))
            if (i == 0) path.moveTo(x, h) else path.lineTo(x, h)
        }
        drawPath(path, color, style = Stroke(2.5.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round))
    }
}
