package com.zr.zrstream.ui

import android.Manifest
import android.os.Build
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.OpenInNew
import androidx.compose.material.icons.rounded.Animation
import androidx.compose.material.icons.rounded.Apps
import androidx.compose.material.icons.rounded.Autorenew
import androidx.compose.material.icons.rounded.BarChart
import androidx.compose.material.icons.rounded.BatteryChargingFull
import androidx.compose.material.icons.rounded.BatteryStd
import androidx.compose.material.icons.rounded.Bolt
import androidx.compose.material.icons.rounded.BrightnessAuto
import androidx.compose.material.icons.rounded.Category
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.Checklist
import androidx.compose.material.icons.rounded.Contrast
import androidx.compose.material.icons.rounded.DarkMode
import androidx.compose.material.icons.rounded.Delete
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.Flag
import androidx.compose.material.icons.rounded.FormatPaint
import androidx.compose.material.icons.rounded.GraphicEq
import androidx.compose.material.icons.rounded.Headphones
import androidx.compose.material.icons.rounded.Hearing
import androidx.compose.material.icons.rounded.HorizontalRule
import androidx.compose.material.icons.rounded.Info
import androidx.compose.material.icons.rounded.LightMode
import androidx.compose.material.icons.rounded.NewReleases
import androidx.compose.material.icons.rounded.NightsStay
import androidx.compose.material.icons.rounded.NotificationsActive
import androidx.compose.material.icons.rounded.Palette
import androidx.compose.material.icons.rounded.Percent
import androidx.compose.material.icons.rounded.PictureInPicture
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.RadioButtonUnchecked
import androidx.compose.material.icons.rounded.Security
import androidx.compose.material.icons.rounded.Speed
import androidx.compose.material.icons.rounded.TouchApp
import androidx.compose.material.icons.rounded.Update
import androidx.compose.material.icons.rounded.VerifiedUser
import androidx.compose.material.icons.rounded.Vibration
import androidx.compose.material.icons.rounded.ViewAgenda
import androidx.compose.material.icons.rounded.Visibility
import androidx.compose.material.icons.rounded.ZoomOutMap
import androidx.compose.material3.Button
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import com.zr.zrstream.BuildConfig
import com.zr.zrstream.Cells
import com.zr.zrstream.Floating
import com.zr.zrstream.Gate
import com.zr.zrstream.Hub
import com.zr.zrstream.Kind
import com.zr.zrstream.Level
import com.zr.zrstream.Mood
import com.zr.zrstream.NumbersView
import com.zr.zrstream.Overlay
import com.zr.zrstream.Part
import com.zr.zrstream.Tint
import com.zr.zrstream.Visual
import com.zr.zrstream.Whose
import com.zr.zrstream.about
import com.zr.zrstream.mine
import kotlin.math.roundToInt

const val PROJECT = "https://github.com/yusairiyap/zrStream"

@Composable
fun SettingsPage(gate: Gate) {
    val c = Hub.config
    val l = Hub.look
    val lv = c.level
    Show(Hub.update) { v ->
        Pane {
            val web = LocalUriHandler.current
            Line("zrStream $v is out", "Install it over the old one. All settings stay", icon = Icons.Rounded.NewReleases) { Button({ web.openUri("$PROJECT/releases/latest") }) { ButtonFace(Icons.Rounded.Download, "Update") } }
        }
    }
    Pane("Look", Icons.Rounded.Palette) {
        Choice(listOf(Mood.SYSTEM to "System", Mood.LIGHT to "Light", Mood.DARK to "Dark", Mood.BLACK to "Black"), l.mood, icon = { when (it) { Mood.SYSTEM -> Icons.Rounded.BrightnessAuto; Mood.LIGHT -> Icons.Rounded.LightMode; Mood.DARK -> Icons.Rounded.DarkMode; Mood.BLACK -> Icons.Rounded.NightsStay } }) { Hub.editLook { copy(mood = it) } }
        Colours(l.accent)
        // Without motion there is nothing to draw it as, only whether it is there.
        Line("Sound as", if (l.motion) "" else "Motion is off, so nothing moves there", icon = Icons.Rounded.GraphicEq)
        Choice(listOf(Visual.WAVES to "Waves", Visual.BARS to "Bars", Visual.DOTS to "Dots", Visual.CALM to "Still"), l.visual, Modifier.alpha(if (l.motion) 1f else 0.5f), enabled = l.motion, icon = { when (it) { Visual.WAVES -> Icons.Rounded.GraphicEq; Visual.BARS -> Icons.Rounded.BarChart; Visual.DOTS -> Icons.Rounded.Apps; Visual.CALM -> Icons.Rounded.HorizontalRule } }) { Hub.editLook { copy(visual = it) } }
        Show(lv >= Level.MORE) {
            Head(Icons.Rounded.FormatPaint, "Background")
            Backgrounds(l.base.ifEmpty { if (l.accent == YOU) YOU else INK }, l.mood == Mood.BLACK)
            Flip("Motion", "Off saves a little power. Home then only shows whether there is sound", l.motion, icon = Icons.Rounded.Animation) { Hub.editLook { copy(motion = it) } }
            Flip("Small taps to feel", "", l.haptics, icon = Icons.Rounded.Vibration) { Hub.editLook { copy(haptics = it) } }
            Flip("Keep the screen on", "While connected", l.screenOn, icon = Icons.Rounded.LightMode) { Hub.editLook { copy(screenOn = it) } }
        }
    }
    Pane("This phone".mine, iconOf(Hub.me.kind)) {
        var name by remember { mutableStateOf(c.name) }
        OutlinedTextField(name, { v -> name = v.take(40); Hub.edit { copy(name = v.take(40)) } }, Modifier.fillMaxWidth(), label = { Text("Name that others see") }, placeholder = { Text(Hub.me.name) }, singleLine = true)
        Flip("Let others find it", "Off: only by address or code", c.visible, icon = Icons.Rounded.Visibility) { Hub.edit { copy(visible = it) } }
        Flip("Reconnect", "When the connection breaks", c.reconnect, icon = Icons.Rounded.Autorenew) { Hub.edit { copy(reconnect = it) } }
        Show(lv >= Level.MORE) {
            Stack {
                Flip("Batteries", "Devices show each other how full they are, and the earbuds on them", c.batteries, icon = Icons.Rounded.BatteryStd) { Hub.edit { copy(batteries = it) } }
                // Without it there is only their name.
                Show(gate.nearby().takeIf { c.batteries }) { allow ->
                    Line("Battery of your earbuds", "Android tells it once \u201cNearby devices\u201d is allowed", icon = Icons.Rounded.Headphones) {
                        Button(allow) { ButtonFace(Icons.Rounded.Check, "Allow") }
                    }
                }
            }
        }
        Flip("Stay ready", "Your other devices can connect while the app is closed", l.stay, icon = Icons.Rounded.NotificationsActive) { on ->
            val need = if (Build.VERSION.SDK_INT >= 33) listOf(Manifest.permission.POST_NOTIFICATIONS) else emptyList()
            gate.ask(need) {
                Hub.editLook { copy(stay = on) }
                Hub.follower?.invoke(Hub.snap)
            }
        }
        Show(lv == Level.POWER) {
            Each(Hub.snap.nets, { it.name + it.ip }) { n -> Line(roadOf(n.road).second, "${n.ip}:${Hub.me.port}", icon = roadOf(n.road).first) }
        }
    }
    FloatingNumbers(gate)
    Show(c.friends.isNotEmpty()) {
        Pane("Known devices", Icons.Rounded.VerifiedUser) {
            Each(c.friends, { it.id }) { f ->
                Line(f.name.ifEmpty { f.id }, if (lv == Level.POWER) f.id else "", icon = iconOf(f.kind, f.laptop)) { TextButton({ Hub.forget(f.id) }) { ButtonFace(Icons.Rounded.Delete, "Forget") } }
                Show(lv >= Level.MORE) {
                    Box(Modifier.hangs(11.dp, 34.dp)) {
                        Flip("May listen without asking", "To this phone and its microphone".mine, f.mayListen, icon = Icons.Rounded.Hearing) { on ->
                            Hub.edit { copy(friends = friends.map { if (it.id == f.id) it.copy(mayListen = on) else it }) }
                        }
                    }
                }
            }
        }
    }
    Pane("About", Icons.Rounded.Info) {
        val web = LocalUriHandler.current
        Line("zrStream ${BuildConfig.VERSION_NAME}", "Free, no account, no ads. Your sound never leaves your network", icon = Icons.Rounded.Info) { FilledTonalButton({ web.openUri(PROJECT) }) { ButtonFace(Icons.AutoMirrored.Rounded.OpenInNew, "Project") } }
        Flip("Updates of zrStream", "Releases only. Asks GitHub once a day, and tells it nothing about you", c.updates, icon = Icons.Rounded.Update) { Hub.edit { copy(updates = it) } }
        Line("First steps", "The welcome from the start", icon = Icons.Rounded.Flag) { FilledTonalButton({ Hub.editLook { copy(welcomed = false) } }) { ButtonFace(Icons.Rounded.PlayArrow, "Show") } }
    }
}

private fun iconOf(w: Whose) = when (w) {
    Whose.THERE -> iconOf(Hub.other ?: Kind.PC, Hub.laptop)
    Whose.HERE -> iconOf(Hub.me.kind)
    Whose.WORN, Whose.MINE -> Icons.Rounded.Headphones
}

/** The delay on top of other apps. */
@Composable
private fun FloatingNumbers(gate: Gate) {
    val f = Hub.look.floating
    val lv = Hub.config.level
    fun set(change: Floating.() -> Floating) = Hub.editLook { copy(floating = floating.change()) }
    Pane("Floating numbers", Icons.Rounded.Speed) {
        Flip("Show the delay on top", "Over every app, also games", f.on, icon = Icons.Rounded.PictureInPicture) { on ->
            set { copy(on = on) }
            if (on && !Hub.mayFloat) gate.onTop()
        }
        Show(f.on && !Hub.mayFloat) {
            Line("Android has to allow it", "If the switch there does not work: App info, the three dots, Allow restricted settings", icon = Icons.Rounded.Security) {
                Button({ gate.onTop() }) { ButtonFace(Icons.Rounded.Check, "Allow") }
            }
        }
        Show(f.on) {
            Stack {
                // As it will look, on something bright and something dark.
                Box(
                    Modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp))
                        .background(Brush.linearGradient(listOf(Color(0xFF7FA7C9), Color(0xFF2B3A4E)))).padding(18.dp),
                    Alignment.Center,
                ) {
                    val said = Overlay.say(LocalContext.current, f)
                    AndroidView(::NumbersView, Modifier.glide(), { it.show(said, f) })
                }
                val usual = Floating()
                val share = { v: Float -> "${(v * 100).roundToInt()} %" }
                Knob("Size", f.size, 0.3f..2.5f, share, live = true, usual = usual.size, icon = Icons.Rounded.ZoomOutMap) { v -> set { copy(size = v) } }
                Show(lv >= Level.MORE) {
                    Stack {
                        Head(Icons.Rounded.Checklist, "Also show")
                        Several(Part.entries.map { it to it.title }, f.parts, ::iconOf) { set { copy(parts = it) } }
                        Show(Part.BATTERY in f.parts) {
                            Stack {
                                Head(Icons.Rounded.BatteryStd, "Batteries of")
                                val names = mapOf(Whose.THERE to "the PC".about(Hub.other).replaceFirstChar(Char::uppercase), Whose.WORN to "Its earbuds", Whose.HERE to "This phone".mine, Whose.MINE to "Earbuds here")
                                Several(Whose.entries.map { it to names.getValue(it) }, f.whose, { iconOf(it) }) { set { copy(whose = it) } }
                                Head(Icons.Rounded.BatteryChargingFull, "Battery as")
                                Choice(listOf(Cells.BOTH to "Both", Cells.PERCENT to "Percent", Cells.ICON to "Icon"), f.cells, icon = { when (it) { Cells.BOTH -> Icons.Rounded.BatteryChargingFull; Cells.PERCENT -> Icons.Rounded.Percent; Cells.ICON -> Icons.Rounded.BatteryStd } }) { set { copy(cells = it) } }
                            }
                        }
                        Line("Quick presets", "Tap the numbers to go through these", icon = Icons.Rounded.Bolt)
                        Several((Hub.presets.map { it.id } + Hub.config.own.map { it.id }).map { it to Hub.nameOf(it) }, f.quick, ::iconOfPreset) { set { copy(quick = it) } }
                        Flip("Let touches through", "Off: drag to move them, tap for the next preset", f.through, icon = Icons.Rounded.TouchApp) { set { copy(through = it) } }
                        Head(Icons.Rounded.Palette, "Colour")
                        Choice(listOf(Tint.DELAY to "By delay", Tint.ACCENT to "Accent", Tint.WHITE to "White"), f.tint, icon = { when (it) { Tint.DELAY -> Icons.Rounded.Speed; Tint.ACCENT -> Icons.Rounded.Palette; Tint.WHITE -> Icons.Rounded.RadioButtonUnchecked } }) { set { copy(tint = it) } }
                    }
                }
                Show(lv == Level.POWER) {
                    Stack {
                        Head(Icons.Rounded.Category, "Shape")
                        Choice(listOf(false to "Stacked", true to "One line"), f.flat, icon = { if (it) Icons.Rounded.HorizontalRule else Icons.Rounded.ViewAgenda }) { set { copy(flat = it) } }
                        Knob("Dark behind it", f.back, 0f..1f, share, live = true, usual = usual.back, icon = Icons.Rounded.Contrast) { v -> set { copy(back = v) } }
                    }
                }
            }
        }
    }
}

@Composable
private fun Colours(now: String) {
    val signs = LocalSigns.current
    val context = LocalContext.current
    FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        if (Build.VERSION.SDK_INT >= 31) {
            val you = remember(signs.dark) { (if (signs.dark) dynamicDarkColorScheme(context) else dynamicLightColorScheme(context)).primary }
            Swatch("Your wallpaper", you, now == YOU, star = true) { Hub.editLook { copy(accent = YOU) } }
        }
        for ((name, dark, light) in ACCENTS) Swatch(name, if (signs.dark) dark else light, now == name) { Hub.editLook { copy(accent = name) } }
    }
}

/** What the greys lean towards. */
@Composable
private fun Backgrounds(now: String, black: Boolean) {
    val dark = LocalSigns.current.dark
    val context = LocalContext.current
    FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        val pick = { name: String -> Hub.editLook { copy(base = name) } }
        if (Build.VERSION.SDK_INT >= 31) {
            val you = remember(dark) { (if (dark) dynamicDarkColorScheme(context) else dynamicLightColorScheme(context)).surfaceContainerHigh }
            Swatch("Background of your wallpaper", you, now == YOU, star = true, edge = true) { pick(YOU) }
        }
        for ((name, onDark, light) in BASES) Swatch("Background $name", if (dark) onDark else light, now == name, edge = true) { pick(name) }
    }
    Show(black) { Text("For the cards. What is behind them stays black.", style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant) }
}

/** [edge]: a line around it, for colours that are nearly those of the card. */
@Composable
private fun Swatch(name: String, color: Color, on: Boolean, star: Boolean = false, edge: Boolean = false, onClick: () -> Unit) {
    val tap = rememberTap()
    val c = MaterialTheme.colorScheme
    val ring = tint(if (!on) color.copy(alpha = 0f) else if (edge) c.primary else color)
    val inset by animateDpAsState(if (on) 6.dp else 4.dp, MaterialTheme.motionScheme.fastSpatialSpec(), label = "inset")
    Box(
        Modifier.size(42.dp).clip(CircleShape).border(2.5.dp, ring, CircleShape)
            .clickable { tap(); onClick() }.padding(inset.coerceAtLeast(0.dp)).clip(CircleShape).background(color)
            .then(if (edge) Modifier.border(1.dp, c.outline, CircleShape) else Modifier).semantics { contentDescription = name },
    ) {
        // The wallpaper's own colour looks like any other, so it gets a mark.
        if (star) Box(Modifier.padding(10.dp).size(10.dp).clip(CircleShape).background(if (edge) c.primary else c.surface))
    }
}
