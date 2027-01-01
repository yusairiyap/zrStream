package com.zr.zrstream.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Bolt
import androidx.compose.material.icons.rounded.Headphones
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.zr.zrstream.Power
import com.zr.zrstream.Worn

/**
 * The battery of one device, and within it what it is heard through, with theirs. [ask]: Android has
 * to allow it first, and this is how.
 */
@Composable
fun Batteries(p: Power, icon: ImageVector, ask: (() -> Unit)? = null) {
    val c = MaterialTheme.colorScheme
    if (p.none) return Spacer(Modifier)
    BoxWithConstraints(Modifier.padding(top = 10.dp).widthIn(max = 220.dp)) {
        val roomy = maxWidth >= 200.dp
        Column(
            Modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp)).background(tint(c.surfaceContainerHigh)).padding(6.dp),
            Arrangement.spacedBy(6.dp),
        ) {
            if (p.battery != null) {
                Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 4.dp), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
                    Icon(icon, null, Modifier.size(16.dp), c.onSurfaceVariant)
                    val words = if (p.battery.charging) "Charging" else "Battery"
                    Text(if (roomy) words else "", Modifier.weight(1f), c.onSurfaceVariant, style = MaterialTheme.typography.labelMedium, maxLines = 1)
                    Full(p.battery.percent, p.battery.charging)
                }
            }
            for (w in p.worn) Hanging(w, p.battery != null, roomy, ask.takeIf { w.percent == null })
        }
    }
}

/** What someone wears, hanging on the device above if its battery is [below] that. */
@Composable
private fun Hanging(w: Worn, below: Boolean, roomy: Boolean, ask: (() -> Unit)?) {
    val c = MaterialTheme.colorScheme
    Column(
        Modifier.fillMaxWidth().then(if (below) Modifier.hangs(15.dp, 24.dp) else Modifier).clip(RoundedCornerShape(12.dp))
            .background(tint(c.surfaceContainerHighest)).then(if (ask != null) Modifier.clickable(onClick = ask) else Modifier)
            .padding(horizontal = 8.dp, vertical = 6.dp),
        Arrangement.spacedBy(3.dp),
    ) {
        Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
            if (roomy || w.percent == null) Icon(Icons.Rounded.Headphones, null, Modifier.size(16.dp), c.onSurfaceVariant)
            Text(w.name, Modifier.weight(1f), style = MaterialTheme.typography.labelMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (roomy && w.percent != null) Full(w.percent, false)
        }
        // Below each other, or there would be no room for the name.
        if (!roomy && w.percent != null) {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                Icon(Icons.Rounded.Headphones, null, Modifier.size(16.dp), c.onSurfaceVariant)
                Full(w.percent, false)
            }
        }
        if (ask != null) Text("Tap to show its battery. Android asks for \u201cNearby devices\u201d", style = MaterialTheme.typography.labelSmall, color = c.primary)
    }
}

/** Moved in by [to], with a line at [x] from what it belongs to above. */
@Composable
fun Modifier.hangs(x: Dp, to: Dp): Modifier {
    val color = MaterialTheme.colorScheme.outline.copy(alpha = 0.6f)
    return drawBehind {
        val (left, right) = x.toPx() to to.toPx()
        val y = size.height / 2
        val r = 6.dp.toPx()
        val path = Path().apply {
            moveTo(left, -6.dp.toPx())
            lineTo(left, y - r)
            quadraticTo(left, y, left + r, y)
            lineTo(right, y)
        }
        drawPath(path, color, style = Stroke(1.5f.dp.toPx()))
    }.padding(start = to)
}

/** A small battery, as full as the real one, and how full that is in words. */
@Composable
private fun Full(percent: Int, charging: Boolean) {
    val c = MaterialTheme.colorScheme
    val signs = LocalSigns.current
    val color = tint(if (charging) signs.good else if (percent <= 15) c.error else if (percent <= 30) signs.warn else c.onSurface)
    Row(horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically) {
        if (charging) Icon(Icons.Rounded.Bolt, "Charging", Modifier.size(14.dp), signs.good)
        Canvas(Modifier.size(24.dp, 12.dp)) {
            val line = 1.2f.dp.toPx()
            val body = Size(size.width - 2.5f.dp.toPx(), size.height)
            val edge = c.onSurfaceVariant
            drawRoundRect(edge, Offset(line / 2, line / 2), Size(body.width - line, body.height - line), CornerRadius(3.5f.dp.toPx()), Stroke(line))
            val gap = line + 1.5f.dp.toPx()
            val room = body.width - gap * 2
            drawRoundRect(color, Offset(gap, gap), Size(room * percent.coerceIn(6, 100) / 100, body.height - gap * 2), CornerRadius(1.5f.dp.toPx()))
            val nub = Size(1.5f.dp.toPx(), body.height * 0.4f)
            drawRoundRect(edge, Offset(size.width - nub.width, (size.height - nub.height) / 2), nub, CornerRadius(nub.width / 2))
        }
        Text("$percent%", style = MaterialTheme.typography.labelMedium, color = c.onSurface)
    }
}
