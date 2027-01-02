package com.zr.zrstream.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Bluetooth
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.zr.zrstream.Bluetooth
import com.zr.zrstream.Gate
import com.zr.zrstream.Hub
import com.zr.zrstream.Paired
import com.zr.zrstream.Radio
import com.zr.zrstream.Road
import com.zr.zrstream.about
import com.zr.zrstream.mine

/** Sound without any network, to or from a device that Android is paired with. */
@Composable
fun OverBluetooth(gate: Gate) {
    val blue = Hub.snap.blue
    val on = blue.radio == Radio.ON
    val line = when (blue.radio) {
        Radio.NONE -> "This phone has no Bluetooth"
        Radio.OFF -> "Bluetooth is off"
        Radio.ASK -> "Android asks first, once: zrStream wants to use the devices this phone is paired with"
        Radio.ON -> if (blue.paired.isEmpty()) "Pair this phone with the PC first, in Android's settings" else "Only sound, without Wi-Fi. Good for music. Open zrStream on the PC, then pick it"
    }
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(line.mine.about(Hub.other), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Each(if (on) blue.paired else emptyList(), { it.addr }) { PairedLine(it, gate) }
        when (blue.radio) {
            Radio.NONE -> Unit
            Radio.OFF -> FilledTonalButton({ gate.bluetooth() }) { ButtonFace(Icons.Rounded.Bluetooth, "Turn it on") }
            Radio.ASK -> FilledTonalButton(gate.nearby() ?: {}) { ButtonFace(Icons.Rounded.Check, "Allow") }
            Radio.ON -> FilledTonalButton({ gate.bluetooth() }) { ButtonFace(Icons.Rounded.Add, "Pair another one") }
        }
    }
}

/** How to let Android allow what Bluetooth needs, or nothing if it does already. */
@Composable
fun Gate.nearby(): (() -> Unit)? {
    val app = LocalContext.current
    if (Hub.snap.blue.radio != Radio.ASK) return null
    return {
        ask(Bluetooth.need) {
            // Android asks twice at most, and then says no by itself.
            if (!Bluetooth.allowed(app)) Talk.say("Allow \u201cNearby devices\u201d for zrStream in Android's settings")
        }
    }
}

@Composable
private fun PairedLine(p: Paired, gate: Gate) {
    val c = MaterialTheme.colorScheme
    val link = Hub.snap.links.find { it.road == Road.BLUETOOTH && it.addr == p.addr }
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp)).background(tint(if (link != null) c.primaryContainer else c.surfaceContainerHigh))
            .clickable { if (link != null) Hub.picked = link.peer else gate.pass(Hub.look.mode.way) { Hub.bluetooth(p.addr) } }
            .padding(14.dp),
        Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
    ) {
        Icon(iconOf(p.kind, p.laptop), null, Modifier.size(22.dp))
        Text(p.name, Modifier.weight(1f), style = MaterialTheme.typography.titleSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Beside(link != null) { Icon(Icons.Rounded.Check, "Connected", tint = c.primary) }
    }
}
