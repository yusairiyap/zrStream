package com.zr.zrstream.ui

import android.Manifest
import android.os.Build
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowForward
import androidx.compose.material.icons.automirrored.rounded.ShowChart
import androidx.compose.material.icons.rounded.Album
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.BatterySaver
import androidx.compose.material.icons.rounded.BatteryStd
import androidx.compose.material.icons.rounded.Bluetooth
import androidx.compose.material.icons.rounded.Bolt
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.CloudOff
import androidx.compose.material.icons.rounded.CloudUpload
import androidx.compose.material.icons.rounded.Delete
import androidx.compose.material.icons.rounded.DesktopWindows
import androidx.compose.material.icons.rounded.Devices
import androidx.compose.material.icons.rounded.DoneAll
import androidx.compose.material.icons.rounded.Edit
import androidx.compose.material.icons.rounded.FiberManualRecord
import androidx.compose.material.icons.rounded.GraphicEq
import androidx.compose.material.icons.rounded.Headphones
import androidx.compose.material.icons.rounded.HeadsetMic
import androidx.compose.material.icons.rounded.HeartBroken
import androidx.compose.material.icons.rounded.HourglassBottom
import androidx.compose.material.icons.rounded.Keyboard
import androidx.compose.material.icons.rounded.LaptopWindows
import androidx.compose.material.icons.rounded.LinkOff
import androidx.compose.material.icons.rounded.LocationOn
import androidx.compose.material.icons.rounded.Mic
import androidx.compose.material.icons.rounded.MicOff
import androidx.compose.material.icons.rounded.Movie
import androidx.compose.material.icons.rounded.MusicNote
import androidx.compose.material.icons.rounded.Pause
import androidx.compose.material.icons.rounded.PhoneAndroid
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.QrCode2
import androidx.compose.material.icons.rounded.QrCodeScanner
import androidx.compose.material.icons.rounded.Replay
import androidx.compose.material.icons.rounded.Router
import androidx.compose.material.icons.rounded.Schedule
import androidx.compose.material.icons.rounded.SettingsVoice
import androidx.compose.material.icons.rounded.Shield
import androidx.compose.material.icons.rounded.SkipNext
import androidx.compose.material.icons.rounded.SkipPrevious
import androidx.compose.material.icons.rounded.SportsEsports
import androidx.compose.material.icons.rounded.Stop
import androidx.compose.material.icons.rounded.SwapVert
import androidx.compose.material.icons.rounded.TabletAndroid
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material.icons.rounded.Usb
import androidx.compose.material.icons.rounded.Videocam
import androidx.compose.material.icons.rounded.VolumeUp
import androidx.compose.material.icons.rounded.WifiTethering
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.FilledIconToggleButton
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.FilledTonalIconButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.ToggleButton
import androidx.compose.material3.ToggleButtonDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.movableContentOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.layoutId
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.zr.zrstream.Found
import com.zr.zrstream.Gate
import com.zr.zrstream.Hub
import com.zr.zrstream.Kind
import com.zr.zrstream.Level
import com.zr.zrstream.LinkView
import com.zr.zrstream.Mode
import com.zr.zrstream.OwnWifi
import com.zr.zrstream.Part
import com.zr.zrstream.Source
import com.zr.zrstream.Way
import com.zr.zrstream.line
import com.zr.zrstream.mine
import kotlin.math.roundToInt

fun iconOf(k: Kind, laptop: Boolean = false) = when (k) {
    Kind.PHONE -> Icons.Rounded.PhoneAndroid
    Kind.TABLET -> Icons.Rounded.TabletAndroid
    Kind.PC -> if (laptop) Icons.Rounded.LaptopWindows else Icons.Rounded.DesktopWindows
}

fun iconOf(m: Mode) = when (m) {
    Mode.HEAR -> Icons.Rounded.Headphones
    Mode.MIC -> Icons.Rounded.Mic
    Mode.PLAY -> Icons.Rounded.CloudUpload
    Mode.HEADSET -> Icons.Rounded.HeadsetMic
    Mode.ROOM -> Icons.Rounded.SettingsVoice
    Mode.LEND -> Icons.Rounded.SettingsVoice
}

fun iconOfPreset(id: String) = when (id) {
    "auto" -> Icons.Rounded.AutoAwesome
    "game" -> Icons.Rounded.SportsEsports
    "movie" -> Icons.Rounded.Movie
    "hifi" -> Icons.Rounded.MusicNote
    "voice" -> Icons.Rounded.Mic
    "solid" -> Icons.Rounded.Shield
    "saver" -> Icons.Rounded.BatterySaver
    else -> Icons.Rounded.Edit
}

fun iconOf(p: Part) = when (p) {
    Part.PRESET -> Icons.Rounded.Tune
    Part.GLITCHES -> Icons.Rounded.HeartBroken
    Part.HELD -> Icons.Rounded.HourglassBottom
    Part.JITTER -> Icons.Rounded.GraphicEq
    Part.LOST -> Icons.Rounded.CloudOff
    Part.RATE -> Icons.Rounded.SwapVert
    Part.NAME -> Icons.Rounded.Devices
    Part.BATTERY -> Icons.Rounded.BatteryStd
    Part.GRAPH -> Icons.AutoMirrored.Rounded.ShowChart
}

@Composable
fun Home(gate: Gate) {
    val link = Hub.link
    Pane(modifier = Modifier.layoutId(ACROSS)) { Stage(high = if (LocalWide.current) 250.dp else 172.dp, gate = gate) }
    // At the top until something is connected, and it moves there and back in one piece.
    val devices = remember { movableContentOf { Devices(gate) } }
    if (link == null) devices()
    Show(link) { Controls(it) }
    Modes(gate)
    Presets((link?.let { Mode.of(it) } ?: Hub.look.mode).voice)
    Show(link.takeIf { Hub.config.level >= Level.MORE }) { Numbers(it) }
    if (link != null) devices()
}

// ---- What to do

@Composable
private fun Modes(gate: Gate) {
    val link = Hub.link
    val now = if (link != null) Mode.of(link) else Hub.look.mode
    val shown = Mode.entries.filter { !it.rare || it == now || Hub.config.level == Level.POWER }
    val later = remember { movableContentOf<Modifier> { Later(it) } }
    Column(Modifier.glide(), Arrangement.spacedBy(8.dp)) {
        for (pair in shown.chunked(2)) {
            Row(Modifier.height(IntrinsicSize.Min), Arrangement.spacedBy(8.dp)) {
                for (m in pair) {
                    Tile(m.title, m.line(), iconOf(m), m == now, Modifier.weight(1f).fillMaxHeight().arrive()) {
                        Hub.editLook { copy(mode = m) }
                        if (link != null) gate.pass(m.way) { Hub.way(link.peer, m) }
                    }
                }
                if (pair.size == 1) later(Modifier.weight(1f).fillMaxHeight().glide())
            }
        }
        if (shown.size % 2 == 0) later(Modifier.fillMaxWidth().glide())
    }
}

@Composable
private fun Tile(title: String, line: String, icon: ImageVector, on: Boolean, modifier: Modifier, onClick: () -> Unit) {
    Pick(on, onClick, modifier) {
        Column(Modifier.padding(14.dp), Arrangement.spacedBy(3.dp)) {
            Icon(icon, null, Modifier.size(24.dp))
            Text(title, Modifier.padding(top = 4.dp), style = MaterialTheme.typography.titleSmall)
            Text(line, Modifier.alpha(0.8f), style = MaterialTheme.typography.bodySmall)
        }
    }
}

/** Pictures come later. See the roadmap. */
@Composable
private fun Later(modifier: Modifier) {
    val c = MaterialTheme.colorScheme
    Column(
        modifier.alpha(0.55f).clip(RoundedCornerShape(18.dp)).border(1.dp, c.outlineVariant, RoundedCornerShape(18.dp)).padding(14.dp),
        Arrangement.spacedBy(3.dp),
    ) {
        Icon(Icons.Rounded.Videocam, null, Modifier.size(24.dp))
        Text("Video", Modifier.padding(top = 4.dp), style = MaterialTheme.typography.titleSmall)
        Text("On the roadmap", style = MaterialTheme.typography.bodySmall)
    }
}

@Composable
fun Presets(voice: Boolean, modifier: Modifier = Modifier) {
    val c = Hub.config
    val now = if (voice) c.voice else c.music
    val all = Hub.presets.map { it.id to it.name } + c.own.map { it.id to it.name }
    val row = rememberLazyListState()
    // The chosen one may be past the edge.
    LaunchedEffect(now) { row.animateScrollToItem((all.indexOfFirst { it.first == now } - 1).coerceAtLeast(0)) }
    LazyRow(modifier.fillMaxWidth().glide(), row, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        items(all, { it.first }) { (id, name) ->
            var menu by remember { mutableStateOf(false) }
            var naming by remember { mutableStateOf(false) }
            Box(Modifier.animateItem()) {
                val own = c.own.any { it.id == id }
                Pick(id == now, { Hub.choose(id, voice) }, rest = 22.dp, chosen = 14.dp, hold = if (own) ({ menu = true }) else null) {
                    Row(Modifier.padding(horizontal = 14.dp, vertical = 11.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                        Icon(iconOfPreset(id), null, Modifier.size(18.dp))
                        Text(name, style = MaterialTheme.typography.labelLarge, maxLines = 1)
                    }
                }
                DropdownMenu(menu, { menu = false }) {
                    DropdownMenuItem({ Text("Rename") }, { menu = false; naming = true }, leadingIcon = { Icon(Icons.Rounded.Edit, null) })
                    DropdownMenuItem({ Text("Remove") }, { menu = false; Hub.remove(id) }, leadingIcon = { Icon(Icons.Rounded.Delete, null) })
                }
            }
            if (naming) Rename(name) { new ->
                naming = false
                if (!new.isNullOrBlank()) Hub.rename(id, new.trim())
            }
        }
    }
}

@Composable
private fun Rename(now: String, done: (String?) -> Unit) {
    var name by remember { mutableStateOf(now) }
    AlertDialog(
        { done(null) }, title = { Text("What should it be called?") },
        text = {
            OutlinedTextField(
                name, { name = it.take(24) }, singleLine = true,
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done), keyboardActions = KeyboardActions { done(name) },
            )
        },
        confirmButton = { Button({ done(name) }) { ButtonFace(Icons.Rounded.Check, "Save") } }, dismissButton = { TextButton({ done(null) }) { ButtonFace(Icons.Rounded.Close, "Cancel") } },
    )
}

// ---- While connected

@Composable
private fun Controls(l: LinkView) {
    val hears = l.take != null
    val tap = rememberTap()
    Pane {
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally), Alignment.CenterVertically) {
            val media = l.take?.lane?.source == Source.SYSTEM
            Beside(media) { FilledTonalIconButton({ tap(); Hub.key(l.peer, "previous") }) { Icon(Icons.Rounded.SkipPrevious, "Previous on ${l.name}") } }
            // A square while it plays, round when it waits.
            FilledIconToggleButton(
                !l.paused, { tap(); Hub.pause(l.peer, !l.paused) }, IconButtonDefaults.toggleableShapes(),
                Modifier.size(width = 104.dp, height = 60.dp),
                // The one button that matters stays one when it waits.
                colors = MaterialTheme.colorScheme.let { IconButtonDefaults.filledIconToggleButtonColors(it.primary, it.onPrimary, checkedContainerColor = it.primary, checkedContentColor = it.onPrimary) },
            ) {
                Swap(l.paused) { Icon(if (it) Icons.Rounded.PlayArrow else Icons.Rounded.Pause, if (it) "Go on" else "Pause", Modifier.size(32.dp)) }
            }
            Beside(media) { FilledTonalIconButton({ tap(); Hub.key(l.peer, "next") }) { Icon(Icons.Rounded.SkipNext, "Next on ${l.name}") } }
            FilledTonalIconButton({ tap(); Hub.disconnect(l.peer) }) { Icon(Icons.Rounded.LinkOff, "Disconnect") }
        }
        val more = Hub.config.level >= Level.MORE
        Show(l.voice || more || l.recording != null) {
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally)) {
                Beside(l.voice) {
                    val muted = Hub.config.mic.muted
                    Turn(muted, if (muted) Icons.Rounded.MicOff else Icons.Rounded.Mic, if (muted) "Muted" else "Mute mic") {
                        Hub.edit { copy(mic = mic.copy(muted = !muted)) }
                    }
                }
                Beside(more || l.recording != null) {
                    val n = l.recording
                    Turn(n != null, if (n == null) Icons.Rounded.FiberManualRecord else Icons.Rounded.Stop, if (n == null) "Record" else "%d:%02d".format(n / 60, n % 60)) {
                        Hub.record(l.peer, n == null)
                    }
                }
            }
        }
        Show(l.recorded) { Tag("${l.name} records this", MaterialTheme.colorScheme.error, Icons.Rounded.FiberManualRecord) }
        Show(hears) { Loudness(Icons.Rounded.VolumeUp, if (l.give != null) "Volume here" else "Volume", l.volume, 1.5f) { Hub.volume(l.peer, it) } }
        Show(l.give != null) { Loudness(iconOf(l.kind, l.laptop), if (hears) "Volume there" else "Volume", l.theirVolume ?: 1f, 1f) { Hub.theirVolume(l.peer, it) } }
    }
}

/** On or off, and worth noticing when it is on. */
@Composable
private fun Turn(on: Boolean, icon: ImageVector, text: String, onClick: () -> Unit) {
    val tap = rememberTap()
    val c = MaterialTheme.colorScheme
    ToggleButton(
        on, { tap(); onClick() },
        colors = ToggleButtonDefaults.colors(
            containerColor = c.secondaryContainer, contentColor = c.onSecondaryContainer,
            checkedContainerColor = c.errorContainer, checkedContentColor = c.onErrorContainer,
        ),
    ) { ButtonFace(icon, text) }
}

@Composable
private fun Loudness(icon: ImageVector, name: String, v: Float, most: Float, set: (Float) -> Unit) {
    Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
        Icon(icon, null, Modifier.size(22.dp), MaterialTheme.colorScheme.onSurfaceVariant)
        Box(Modifier.weight(1f)) { Knob(name, v, 0f..most, { "${(it * 100).roundToInt()} %" }, live = true, onChange = set) }
    }
}

@Composable
private fun Numbers(l: LinkView) {
    val m = l.main ?: return
    val r = m.report
    val all = buildList {
        add(iconOf(Part.HELD) to "Held back" to "${ms(r.heldMs)} ms")
        add(iconOf(Part.JITTER) to "Jitter" to "${ms(r.jitterMs)} ms")
        add(iconOf(Part.LOST) to "Lost" to "${(r.loss * 10).roundToInt() / 10f} %")
        add(iconOf(Part.GLITCHES) to "Dropouts" to "${r.glitches}")
        add(iconOf(Part.RATE) to "Traffic" to rate(m.kbps))
        add(Icons.Rounded.Replay to "Round trip" to "${ms(l.rttMs)} ms")
        if (Hub.config.level == Level.POWER) {
            val t = m.lane.tuning
            val (kbps, copies) = m.now ?: listOf(t.kbps, t.copies)
            val codec = when (t.codec) {
                com.zr.zrstream.Codec.OPUS -> "Opus $kbps" + if (copies > 0) " x${copies + 1}" else ""
                com.zr.zrstream.Codec.PCM16 -> "PCM 16"
                com.zr.zrstream.Codec.PCM24 -> "PCM 24"
            }
            add(Icons.Rounded.Album to "Codec" to "$codec, ${"%.1f".format(java.util.Locale.ROOT, t.frame / 48f).removeSuffix(".0")} ms")
            add(Icons.Rounded.LocationOn to "Address" to l.addr)
            add(Icons.Rounded.Schedule to "Connected" to "${l.seconds / 60} min")
        }
    }
    Pane {
        Each(all.chunked(3), { it.first().first.second }) { row ->
            Row {
                for ((face, v) in row) {
                    val (icon, name) = face
                    Column(Modifier.weight(1f)) {
                        Row(horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically) {
                            Icon(icon, null, Modifier.size(13.dp), MaterialTheme.colorScheme.onSurfaceVariant)
                            Text(name, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1)
                        }
                        Text(v, style = MaterialTheme.typography.titleSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                }
            }
        }
        Show(l.past.takeIf { it.size > 2 }) { Spark(it, Modifier.fillMaxWidth().height(40.dp)) }
    }
}

// ---- Who to connect to

@Composable
private fun Devices(gate: Gate) {
    val list = Hub.snap.devices.filter { it.online || it.linked || Hub.config.level >= Level.MORE }
    var address by rememberSaveable { mutableStateOf(false) }
    var cable by rememberSaveable { mutableStateOf(false) }
    var code by rememberSaveable { mutableStateOf(false) }
    var blue by rememberSaveable { mutableStateOf(false) }
    val more = Hub.config.level >= Level.MORE
    Pane("Devices", Icons.Rounded.Router) {
        Each(list, { it.id }) { DeviceLine(it, gate) }
        val calling = Hub.calling
        Show(calling) { c ->
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                LoadingIndicator(Modifier.size(40.dp))
                Text("${c.step} ${c.name}…", Modifier.weight(1f))
                TextButton({ Hub.send("stop") }) { ButtonFace(Icons.Rounded.Close, "Stop") }
            }
        }
        Show(calling == null && list.none { it.online }) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                LoadingIndicator(Modifier.size(40.dp))
                Text(
                    "Looking for other devices. Open zrStream there, on the same Wi-Fi or on this phone's hotspot. Or take Bluetooth.".mine,
                    Modifier.weight(1f), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            FilledTonalButton({ gate.scan() }) { ButtonFace(Icons.Rounded.QrCodeScanner, "Scan code") }
            FilledTonalButton({ code = !code; address = false; cable = false; blue = false }) { ButtonFace(Icons.Rounded.QrCode2, "My code") }
            FilledTonalButton({ address = !address; cable = false; code = false; blue = false }) { ButtonFace(Icons.Rounded.Keyboard, "Address") }
            FilledTonalButton({ cable = !cable; address = false; code = false; blue = false }) { ButtonFace(Icons.Rounded.Usb, "Cable") }
            FilledTonalButton({ blue = !blue; address = false; code = false; cable = false }) { ButtonFace(Icons.Rounded.Bluetooth, "Bluetooth") }
        }
        Show(blue) { OverBluetooth(gate) }
        Show(code) { MyCode() }
        Show(address) { Address(gate) }
        Show(cable) {
            Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Text("A cable to a computer is the steadiest way, and there are two:", style = MaterialTheme.typography.bodyMedium)
                Text(
                    "1. Turn on USB tethering in Android's hotspot settings. The computer then shows up here.\n" +
                        "2. With USB debugging on, click \u201cUSB cable\u201d in the computer's window.",
                    style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        Show(more) { DirectWifi(gate) }
    }
}

@Composable
fun ButtonFace(icon: ImageVector, text: String) {
    Icon(icon, null, Modifier.size(18.dp))
    Text(text, Modifier.padding(start = 8.dp))
}

@Composable
private fun DeviceLine(d: Found, gate: Gate) {
    val c = MaterialTheme.colorScheme
    val more = Hub.config.level >= Level.MORE
    val state = when {
        d.linked -> "Connected"
        d.online -> d.road?.let { roadOf(it).second } ?: "Ready"
        else -> "Not here now"
    }
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp)).background(tint(if (d.linked) c.primaryContainer else c.surfaceContainerHigh))
            .clickable {
                if (d.linked) Hub.picked = d.id else gate.pass(Hub.look.mode.way) { Hub.connect(d.id) }
            }.padding(10.dp),
        Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
    ) {
        Dot(
            iconOf(d.kind, d.laptop), tint(if (d.linked) c.primary else c.surfaceContainerHighest), tint(if (d.linked) c.onPrimary else c.onSurface),
            if (d.linked) Modifier.clickable(onClickLabel = "Disconnect") { Hub.disconnect(d.id) } else Modifier,
        )
        Column(Modifier.weight(1f).alpha(if (d.online || d.linked) 1f else 0.6f)) {
            Text(d.name.ifEmpty { d.id }, style = MaterialTheme.typography.titleSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Swap(state) { Text(it, style = MaterialTheme.typography.bodySmall, color = tint(if (d.linked) c.primary else c.onSurfaceVariant)) }
        }
        Beside(more && d.friend) {
            IconButton({ Hub.edit { copy(friends = friends.map { if (it.id == d.id) it.copy(auto = !d.auto) else it }) } }) {
                Icon(Icons.Rounded.Bolt, if (d.auto) "Connects by itself. Stop that" else "Connect by itself", tint = tint(if (d.auto) c.primary else c.onSurfaceVariant.copy(alpha = 0.5f)))
            }
        }
        Beside(d.linked) {
            IconButton({ Hub.disconnect(d.id) }) { Icon(Icons.Rounded.LinkOff, "Disconnect ${d.name}") }
        }
    }
}

@Composable
private fun Address(gate: Gate) {
    var text by rememberSaveable { mutableStateOf("") }
    val open = { if (text.isNotBlank()) gate.pass(Hub.look.mode.way) { Hub.open(text) } }
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        OutlinedTextField(
            text, { text = it }, Modifier.weight(1f), placeholder = { Text("192.168.1.20") }, singleLine = true, shape = RoundedCornerShape(16.dp),
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, imeAction = ImeAction.Go), keyboardActions = KeyboardActions { open() },
        )
        Button({ open() }) { ButtonFace(Icons.AutoMirrored.Rounded.ArrowForward, "Go") }
    }
}

/** For another phone or tablet to scan. A PC finds us by itself. */
@Composable
fun MyCode() = Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterHorizontally) {
    Code(Hub.me.link)
    Text(
        "Scan it with zrStream or the camera of the other device, and they are connected", Modifier.widthIn(max = 300.dp),
        style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant, textAlign = TextAlign.Center,
    )
}

/** Without a router: the other device joins a Wi-Fi made here. */
@Composable
private fun DirectWifi(gate: Gate) {
    val context = LocalContext.current
    val name = OwnWifi.name
    Line(
        "Direct Wi-Fi",
        OwnWifi.trouble ?: if (name == null) "No router, no detour. The other device joins this phone".mine else "Join this Wi-Fi on the other device, then come back",
    ) {
        FilledTonalButton({
            if (name != null) {
                OwnWifi.stop()
            } else {
                gate.ask(listOf(if (Build.VERSION.SDK_INT >= 33) Manifest.permission.NEARBY_WIFI_DEVICES else Manifest.permission.ACCESS_FINE_LOCATION)) { OwnWifi.start(context) }
            }
        }) { ButtonFace(Icons.Rounded.WifiTethering, if (name == null) "Start" else "Stop") }
    }
    Show(name) { n ->
        Column(Modifier.clip(RoundedCornerShape(16.dp)).background(MaterialTheme.colorScheme.primaryContainer).padding(14.dp).fillMaxWidth()) {
            Text(n, style = MaterialTheme.typography.titleMedium)
            Text("Password: ${OwnWifi.password}", style = MaterialTheme.typography.bodyLarge)
            Box(Modifier.fillMaxWidth().padding(top = 10.dp), Alignment.Center) { Code(OwnWifi.code(n)) }
            Text("The camera of a phone or tablet joins with this code", Modifier.fillMaxWidth().padding(top = 8.dp), style = MaterialTheme.typography.bodySmall, textAlign = TextAlign.Center)
        }
    }
}

// ---- Questions

@Composable
fun Questions(gate: Gate) {
    val a = Hub.ask ?: return
    val source = a.source
    val title = when (source) {
        null -> "Let ${a.name} in?"
        Source.MIC -> "Let ${a.name} hear this microphone?"
        Source.SYSTEM -> "Send this phone's sound to".mine + " ${a.name}?"
        Source.BOTH -> "Let ${a.name} hear " + "this phone and its microphone?".mine
    }
    val text = if (source == null) "Say yes only if it shows the same code. You are asked once for each device." else "Android asks once more after this."
    fun yes(always: Boolean) = gate.pass(Way(give = source)) { Hub.answer(a.id, true, always) }
    AlertDialog(
        { Hub.answer(a.id, false) },
        icon = { Icon(iconOf(a.kind), null) }, title = { Text(title) },
        text = {
            Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(12.dp)) {
                a.code?.let { Text(it, style = MaterialTheme.typography.displaySmall, color = MaterialTheme.colorScheme.primary) }
                Text(text, Modifier.widthIn(max = 320.dp))
            }
        },
        confirmButton = { Button({ yes(false) }) { ButtonFace(Icons.Rounded.Check, "Yes") } },
        dismissButton = {
            Row {
                if (source != null) TextButton({ yes(true) }) { ButtonFace(Icons.Rounded.DoneAll, "Always") }
                TextButton({ Hub.answer(a.id, false) }) { ButtonFace(Icons.Rounded.Close, "No") }
            }
        },
    )
}
