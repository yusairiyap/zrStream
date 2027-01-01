package com.zr.zrstream.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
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
import androidx.compose.ui.unit.dp
import com.zr.zrstream.Power

/** The batteries of two devices beside each other, each below its own in the picture. */
@Composable
fun Batteries(left: Power, leftIcon: ImageVector, right: Power, rightIcon: ImageVector) =
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp), Alignment.Top) {
        for ((p, icon) in listOf(left to leftIcon, right to rightIcon)) {
            Box(Modifier.weight(1f), Alignment.TopCenter) { if (!p.none) Batteries(p, icon) }
        }
    }

/** The battery of one device, and within it what it is heard through, with theirs. */
@Composable
private fun Batteries(p: Power, icon: ImageVector) {
    val c = MaterialTheme.colorScheme
    Column(
        Modifier.widthIn(max = 220.dp).fillMaxWidth().clip(RoundedCornerShape(18.dp)).background(tint(c.surfaceContainerHigh)).padding(6.dp),
        Arrangement.spacedBy(6.dp),
    ) {
        if (p.battery != null) {
            Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 4.dp), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
                Icon(icon, null, Modifier.size(16.dp), c.onSurfaceVariant)
                Spacer(Modifier.weight(1f))
                Full(p.battery.percent, p.battery.charging)
            }
        }
        for (w in p.worn) {
            val line = c.outline.copy(alpha = 0.6f)
            // A line from the device to what hangs on it.
            val hook = if (p.battery == null) Modifier else Modifier.drawBehind {
                val x = 15.dp.toPx()
                val y = size.height / 2
                val r = 6.dp.toPx()
                val path = Path().apply {
                    moveTo(x, -6.dp.toPx())
                    lineTo(x, y - r)
                    quadraticTo(x, y, x + r, y)
                    lineTo(24.dp.toPx(), y)
                }
                drawPath(path, line, style = Stroke(1.5f.dp.toPx()))
            }.padding(start = 24.dp)
            // Below each other, or there would be no room for the name.
            Column(
                Modifier.fillMaxWidth().then(hook).clip(RoundedCornerShape(12.dp)).background(tint(c.surfaceContainerHighest)).padding(horizontal = 8.dp, vertical = 6.dp),
                Arrangement.spacedBy(3.dp),
            ) {
                Text(w.name, style = MaterialTheme.typography.labelMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                    Icon(Icons.Rounded.Headphones, null, Modifier.size(16.dp), c.onSurfaceVariant)
                    if (w.percent != null) Full(w.percent, false)
                }
            }
        }
    }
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
