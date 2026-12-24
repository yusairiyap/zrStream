package com.zr.zrstream.ui

import android.content.Intent
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.Devices
import androidx.compose.material.icons.rounded.QrCode2
import androidx.compose.material.icons.rounded.QrCodeScanner
import androidx.compose.material.icons.rounded.Share
import androidx.compose.material3.Button
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.zr.zrstream.Gate
import com.zr.zrstream.Hub
import com.zr.zrstream.Level
import com.zr.zrstream.Mode
import com.zr.zrstream.line
import com.zr.zrstream.mine
import com.zr.zrstream.title

private const val STEPS = 4

/** The first start: from nothing to sound in three taps, with the other device found along the way. */
@Composable
fun Welcome(gate: Gate, first: Int = 0) {
    var step by rememberSaveable { mutableIntStateOf(first) }
    val done = { Hub.editLook { copy(welcomed = true) } }
    BackHandler(step > 0) { step-- }
    // Whoever connects from the other side has nothing left to do here.
    LaunchedEffect(Hub.link != null) { if (Hub.link != null && step < 3) step = 3 }
    val m = MaterialTheme.motionScheme
    Column(Modifier.fillMaxSize().safeDrawingPadding().padding(20.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween, Alignment.CenterVertically) {
            Dots(step)
            Box(Modifier.height(48.dp)) { Beside(step < 3) { TextButton(done) { Text("Skip") } } }
        }
        AnimatedContent(
            step, Modifier.weight(1f).widthIn(max = 560.dp),
            transitionSpec = {
                val way = if (targetState > initialState) 1 else -1
                (slideInHorizontally(m.defaultSpatialSpec()) { it / 4 * way } + fadeIn(m.defaultEffectsSpec())) togetherWith
                    (slideOutHorizontally(m.defaultSpatialSpec()) { -it / 4 * way } + fadeOut(m.fastEffectsSpec()))
            },
            label = "step",
        ) { s ->
            when (s) {
                0 -> Step("Your PC and your phone, one sound".mine, "Hear the computer on this phone, or make the phone its microphone. Free, without ads, and nothing leaves your network.".mine + " It works between phones and tablets too.", "Let's go", { step = 1 }) {
                    Pane { Stage(high = 210.dp, show = true) }
                }
                1 -> Step("What first?", "You can switch at any time.", "Next", { step = 2 }) {
                    for (mode in Mode.entries.filter { !it.rare }) Wish(mode)
                }
                2 -> Find(gate)
                else -> Step("It works", "How much would you like to see? Basic is enough for most.", "Done", done) {
                    Pane { Stage(high = 170.dp) }
                    Amount(Level.BASIC, "Basic", "Pick a preset, press play")
                    Amount(Level.MORE, "More", "Equaliser, delay, bitrate, live numbers")
                    Amount(Level.POWER, "Power", "Every knob there is")
                }
            }
        }
    }
}

@Composable
private fun Dots(step: Int) {
    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        for (i in 0 until STEPS) {
            val w by animateDpAsState(if (i == step) 28.dp else 8.dp, MaterialTheme.motionScheme.defaultSpatialSpec(), label = "dot")
            Box(Modifier.width(w.coerceAtLeast(1.dp)).height(8.dp).clip(CircleShape).background(tint(if (i <= step) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.surfaceContainerHighest)))
        }
    }
}

@Composable
private fun Step(title: String, text: String, button: String?, onNext: () -> Unit, content: @Composable ColumnScope.() -> Unit) {
    Column(Modifier.fillMaxSize()) {
        Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(vertical = 12.dp), Arrangement.spacedBy(10.dp, Alignment.CenterVertically)) {
            Text(title, style = MaterialTheme.typography.headlineLarge)
            Text(text, Modifier.padding(bottom = 10.dp), style = MaterialTheme.typography.bodyLarge, color = MaterialTheme.colorScheme.onSurfaceVariant)
            content()
        }
        if (button != null) Button(onNext, Modifier.fillMaxWidth().height(60.dp)) { Text(button, style = MaterialTheme.typography.titleMedium) }
    }
}

@Composable
private fun Wish(m: Mode) {
    Pick(Hub.look.mode == m, { Hub.editLook { copy(mode = m) } }, Modifier.fillMaxWidth(), rest = 20.dp) {
        Row(Modifier.padding(16.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
            Icon(iconOf(m), null, Modifier.size(28.dp))
            Column {
                Text(m.title(), style = MaterialTheme.typography.titleMedium)
                Text(m.line(), style = MaterialTheme.typography.bodyMedium)
            }
        }
    }
}

@Composable
private fun Amount(l: Level, name: String, line: String) {
    Pick(Hub.config.level == l, { Hub.edit { copy(level = l) } }, Modifier.fillMaxWidth(), rest = 20.dp) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 13.dp), Arrangement.SpaceBetween, Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text(name, style = MaterialTheme.typography.titleMedium)
                Text(line, style = MaterialTheme.typography.bodyMedium)
            }
            Beside(Hub.config.level == l) { Icon(Icons.Rounded.Check, null) }
        }
    }
}

/** Get the other half, and connect. Devices show up by themselves. */
@Composable
private fun Find(gate: Gate) {
    val context = LocalContext.current
    val c = MaterialTheme.colorScheme
    val calling = Hub.snap.calling
    val here = Hub.snap.devices.filter { it.online }
    var mine by rememberSaveable { mutableStateOf(false) }
    var get by rememberSaveable { mutableStateOf(false) }
    Step("Now the other device", "A PC, a phone or a tablet. Open zrStream there, on the same Wi-Fi. It shows up here by itself.", null, {}) {
        Pane {
            Show(calling) { calling ->
                Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterHorizontally) {
                    if (calling.code != null) {
                        Text(calling.code, style = MaterialTheme.typography.displayMedium, color = c.primary)
                        Text("Say yes on ${calling.name}, if it shows the same code", textAlign = TextAlign.Center)
                    } else {
                        LoadingIndicator(Modifier.size(64.dp))
                        Text("${calling.step} ${calling.name}…")
                    }
                    TextButton({ Hub.send("stop") }) { Text("Stop") }
                }
            }
            Show(calling == null && here.isEmpty()) {
                Row(horizontalArrangement = Arrangement.spacedBy(16.dp), verticalAlignment = Alignment.CenterVertically) {
                    LoadingIndicator(Modifier.size(56.dp))
                    Text("Looking for other devices…", style = MaterialTheme.typography.titleMedium)
                }
            }
            Each(if (calling == null) here else emptyList(), { it.id }) { d ->
                Button({ gate.pass(Hub.look.mode.way) { Hub.connect(d.id) } }, Modifier.fillMaxWidth().height(64.dp)) {
                    Icon(iconOf(d.kind), null, Modifier.size(24.dp))
                    Text("Connect to ${d.name}", Modifier.padding(start = 12.dp), style = MaterialTheme.typography.titleMedium, maxLines = 1)
                }
            }
        }
        Pane("Not on it yet?", Icons.Rounded.Devices) {
            Text("Get it from github.com/yusairiyap/zrStream/releases: zrStream.exe for a PC, zrStream.apk for a phone or tablet.", style = MaterialTheme.typography.bodyMedium, color = c.onSurfaceVariant)
            Show(get) { Box(Modifier.fillMaxWidth(), Alignment.Center) { Code("$PROJECT/releases/latest/download/zrStream.apk") } }
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) { FilledTonalButton({
                val i = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, "$PROJECT/releases/latest")
                context.startActivity(Intent.createChooser(i, null))
            }) { ButtonFace(Icons.Rounded.Share, "Send me the link") }
                FilledTonalButton({ get = !get }) { ButtonFace(Icons.Rounded.QrCode2, "Code for a phone") }
            }
        }
        Pane("It does not show up?", Icons.Rounded.QrCodeScanner) {
            Text("One scans the code of the other. A PC shows it in its window. That also works across networks that hide devices from each other.", style = MaterialTheme.typography.bodyMedium, color = c.onSurfaceVariant)
            Show(mine) { MyCode() }
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                FilledTonalButton({ gate.scan() }) { ButtonFace(Icons.Rounded.QrCodeScanner, "Scan code") }
                FilledTonalButton({ mine = !mine }) { ButtonFace(Icons.Rounded.QrCode2, "My code") }
            }
        }
    }
}
