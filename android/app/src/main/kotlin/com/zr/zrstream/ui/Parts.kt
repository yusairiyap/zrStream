package com.zr.zrstream.ui

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.RestartAlt
import androidx.compose.material3.Icon
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.zr.zrstream.Core
import com.zr.zrstream.Hub
import kotlin.math.floor
import kotlin.math.roundToInt
import kotlinx.coroutines.launch

/** Short words at the bottom of the screen. */
object Talk {
    val host = SnackbarHostState()
    fun say(text: String) {
        Hub.scope.launch { host.showSnackbar(text, withDismissAction = true) }
    }
}

/** A small tap to feel, if the person likes that. */
@Composable
fun rememberTap(): () -> Unit {
    val h = LocalHapticFeedback.current
    return { if (Hub.look.haptics) h.performHapticFeedback(HapticFeedbackType.SegmentTick) }
}

/** Rounder when touched or chosen, as Material 3 Expressive likes it. */
@Composable
fun morph(on: Boolean, pressed: Boolean, rest: Dp = 18.dp, chosen: Dp = 28.dp): RoundedCornerShape {
    val r by animateDpAsState(if (pressed) 10.dp else if (on) chosen else rest, MaterialTheme.motionScheme.fastSpatialSpec(), label = "corner")
    return RoundedCornerShape(r.coerceAtLeast(0.dp))
}

/** Something to pick, that changes shape and colour with it. */
@Composable
fun Pick(
    on: Boolean, onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true, rest: Dp = 18.dp, chosen: Dp = 28.dp,
    color: Color = MaterialTheme.colorScheme.surfaceContainer, kind: Role = Role.RadioButton, hold: (() -> Unit)? = null, content: @Composable ColumnScope.() -> Unit,
) {
    val touch = remember { MutableInteractionSource() }
    val pressed by touch.collectIsPressedAsState()
    val c = MaterialTheme.colorScheme
    val back by animateColorAsState(if (on) c.primary else color, MaterialTheme.motionScheme.defaultEffectsSpec(), label = "back")
    val ink by animateColorAsState(if (on) c.onPrimary else c.onSurface, MaterialTheme.motionScheme.defaultEffectsSpec(), label = "ink")
    val tap = rememberTap()
    Column(
        modifier.clip(morph(on, pressed, rest, chosen)).background(back)
            .combinedClickable(
                touch, null, enabled, onLongClickLabel = hold?.let { "Rename or remove" },
                onLongClick = hold, hapticFeedbackEnabled = Hub.look.haptics,
            ) { tap(); onClick() }.semantics { role = kind; selected = on },
    ) {
        CompositionLocalProvider(LocalContentColor provides if (enabled) ink else ink.copy(alpha = 0.4f)) { content() }
    }
}

/** A few options in a row, joined together. */
@Composable
fun <T> Choice(options: List<Pair<T, String>>, now: T, modifier: Modifier = Modifier, wide: Boolean = true, enabled: Boolean = true, icon: ((T) -> ImageVector)? = null, onPick: (T) -> Unit) {
    Row(modifier.then(if (wide) Modifier.fillMaxWidth() else Modifier), Arrangement.spacedBy(3.dp)) {
        for ((v, name) in options) {
            Pick(
                v == now, { onPick(v) }, if (wide) Modifier.weight(1f) else Modifier, enabled, rest = 10.dp, chosen = 22.dp,
                color = MaterialTheme.colorScheme.surfaceContainerHigh,
            ) {
                // Above the word: beside it four of them would not fit on a phone.
                if (icon != null) Icon(icon(v), null, Modifier.align(Alignment.CenterHorizontally).padding(top = 9.dp).size(20.dp))
                Text(
                    name, Modifier.align(Alignment.CenterHorizontally).padding(horizontal = if (icon == null) 12.dp else 6.dp).padding(top = if (icon == null) 10.dp else 3.dp, bottom = if (icon == null) 10.dp else 8.dp),
                    style = MaterialTheme.typography.labelLarge, maxLines = 1, overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

/** Any of these, in as many rows as it takes. */
@Composable
fun <T> Several(options: List<Pair<T, String>>, now: List<T>, icon: ((T) -> ImageVector)? = null, onChange: (List<T>) -> Unit) {
    FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        for ((v, name) in options) {
            Pick(
                v in now, { onChange(if (v in now) now - v else now + v) }, rest = 10.dp, chosen = 18.dp,
                color = MaterialTheme.colorScheme.surfaceContainerHigh, kind = Role.Checkbox,
            ) {
                Row(Modifier.padding(horizontal = 14.dp, vertical = 8.dp), Arrangement.spacedBy(7.dp), Alignment.CenterVertically) {
                    if (icon != null) Icon(icon(v), null, Modifier.size(17.dp))
                    Text(name, style = MaterialTheme.typography.labelLarge, maxLines = 1)
                }
            }
        }
    }
}

@Composable
fun Pane(title: String? = null, icon: ImageVector? = null, modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    Stack(
        modifier.fillMaxWidth().glide().clip(RoundedCornerShape(24.dp)).background(MaterialTheme.colorScheme.surfaceContainer)
            // While the pane still grows, what is in it has its full size already.
            .wrapContentHeight(Alignment.Top, true).padding(16.dp),
    ) {
        if (title != null) {
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
                if (icon != null) Icon(icon, null, Modifier.size(20.dp), MaterialTheme.colorScheme.primary)
                Text(title, style = MaterialTheme.typography.titleMedium)
            }
        }
        content()
    }
}

/** A setting: its name, what it does, and something to change it with. */
@Composable
fun Line(name: String, help: String = "", modifier: Modifier = Modifier, icon: ImageVector? = null, end: @Composable RowScope.() -> Unit = {}) {
    Row(modifier.fillMaxWidth().heightIn(min = 44.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
        if (icon != null) Icon(icon, null, Modifier.size(22.dp), MaterialTheme.colorScheme.onSurfaceVariant)
        Column(Modifier.weight(1f)) {
            Text(name, style = MaterialTheme.typography.bodyLarge)
            if (help.isNotEmpty()) Text(help, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        end()
    }
}

/** The name of what is below it. */
@Composable
fun Head(icon: ImageVector, name: String) = Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
    Icon(icon, null, Modifier.size(22.dp), MaterialTheme.colorScheme.onSurfaceVariant)
    Text(name, style = MaterialTheme.typography.bodyLarge)
}

@Composable
fun Flip(name: String, help: String, on: Boolean, enabled: Boolean = true, icon: ImageVector? = null, onChange: (Boolean) -> Unit) {
    val tap = rememberTap()
    Line(name, help, Modifier.clip(RoundedCornerShape(12.dp)).clickable(enabled, role = Role.Switch) { tap(); onChange(!on) }, icon) {
        Switch(on, null, enabled = enabled)
    }
}

/**
 * Shows the value while it moves, and tells about it when the finger is lifted, unless it is [live]. With a [usual]
 * value there is a way back to it.
 */
@Composable
fun Knob(
    name: String, value: Float, range: ClosedFloatingPointRange<Float>, text: (Float) -> String, help: String = "",
    live: Boolean = false, usual: Float? = null, icon: ImageVector? = null, onChange: (Float) -> Unit,
) {
    var held by remember { mutableStateOf<Float?>(null) }
    // Runs to a value set elsewhere, follows a finger at once.
    val m = MaterialTheme.motionScheme
    val moved by animateFloatAsState(held ?: value, if (held == null) m.defaultEffectsSpec() else snap(), label = name)
    val v = held ?: moved
    Column {
        // As high as the way back, so that nothing moves when that comes.
        Row(Modifier.heightIn(min = if (usual == null) 0.dp else 32.dp), verticalAlignment = Alignment.CenterVertically) {
            if (icon != null) Icon(icon, null, Modifier.padding(end = 12.dp).size(22.dp), MaterialTheme.colorScheme.onSurfaceVariant)
            Text(name, Modifier.weight(1f), style = MaterialTheme.typography.bodyLarge)
            // By what it says: a slider never stops at exactly the same place.
            Beside(usual != null && text(value) != text(usual)) {
                val tap = rememberTap()
                Icon(
                    Icons.Rounded.RestartAlt, "Reset $name",
                    Modifier.padding(end = 8.dp).size(32.dp).clip(CircleShape).background(MaterialTheme.colorScheme.surfaceContainerHighest)
                        .clickable(role = Role.Button) { tap(); usual?.let(onChange) }.padding(7.dp),
                    MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            Text(text(v), style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.primary)
        }
        if (help.isNotEmpty()) Text(help, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Slider(
            v.coerceIn(range), { held = it; if (live) onChange(it) }, Modifier.semantics { contentDescription = name },
            onValueChangeFinished = { held?.let(onChange); held = null }, valueRange = range,
        )
    }
}

@Composable
fun Dot(icon: ImageVector, back: Color, ink: Color, modifier: Modifier = Modifier, size: Dp = 44.dp) {
    Box(Modifier.size(size).clip(CircleShape).then(modifier).background(back), Alignment.Center) { Icon(icon, null, Modifier.size(size * 0.5f), ink) }
}

@Composable
fun Tag(text: String, color: Color, icon: ImageVector? = null) {
    Row(
        Modifier.clip(CircleShape).background(color.copy(alpha = 0.16f)).padding(horizontal = 10.dp, vertical = 4.dp),
        Arrangement.spacedBy(5.dp), Alignment.CenterVertically,
    ) {
        if (icon != null) Icon(icon, null, Modifier.size(13.dp), color)
        Text(text, style = MaterialTheme.typography.labelMedium, color = color, maxLines = 1)
    }
}

fun ms(v: Float) = if (v < 10) "${(v * 10).roundToInt() / 10f}" else "${v.roundToInt()}"

fun rate(kbps: Float) = if (kbps >= 1000) "${(kbps / 100).roundToInt() / 10f} Mbit/s" else "${kbps.roundToInt()} kbit/s"

/** A code to scan, always dark on light, or many cameras do not see it. */
@Composable
fun Code(text: String, modifier: Modifier = Modifier) {
    val rows = remember(text) { if (Core.there) Core.code(text).lines() else emptyList() }
    Squares(rows, modifier)
}

@Composable
fun Squares(rows: List<String>, modifier: Modifier = Modifier) {
    Canvas(modifier.size(208.dp).clip(RoundedCornerShape(16.dp)).background(Color.White).padding(16.dp).semantics { contentDescription = "A code to scan" }) {
        // Whole pixels, so that no light lines show between the squares.
        val side = floor(size.width / rows.size.coerceAtLeast(1))
        val edge = (size.width - side * rows.size) / 2
        rows.forEachIndexed { y, row ->
            row.forEachIndexed { x, c -> if (c == '#') drawRect(Color.Black, Offset(edge + x * side, edge + y * side), Size(side, side)) }
        }
    }
}
