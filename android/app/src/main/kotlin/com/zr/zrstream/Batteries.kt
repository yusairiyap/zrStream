package com.zr.zrstream

import android.annotation.SuppressLint
import android.bluetooth.BluetoothDevice
import android.bluetooth.BluetoothManager
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.media.AudioDeviceInfo
import android.media.AudioManager
import android.os.BatteryManager
import android.os.Build

/** How full this device is, and the earbuds, headphones or speaker it plays through. */
@SuppressLint("MissingPermission") // Looked at first, and without it there is only the name.
object Batteries {
    @SuppressLint("InlinedApi") // Older ones just never have these.
    private val WIRELESS = listOf(
        AudioDeviceInfo.TYPE_BLUETOOTH_A2DP, AudioDeviceInfo.TYPE_BLE_HEADSET, AudioDeviceInfo.TYPE_BLE_SPEAKER, AudioDeviceInfo.TYPE_HEARING_AID,
    )

    fun look(app: Context) = Power(own(app), worn(app))

    private fun own(app: Context): Battery? {
        // Android keeps the last word on it for whoever asks.
        val b = app.registerReceiver(null, IntentFilter(Intent.ACTION_BATTERY_CHANGED)) ?: return null
        val now = b.getIntExtra(BatteryManager.EXTRA_LEVEL, -1)
        val full = b.getIntExtra(BatteryManager.EXTRA_SCALE, -1)
        if (now < 0 || full <= 0 || !b.getBooleanExtra(BatteryManager.EXTRA_PRESENT, true)) return null
        return Battery((now * 100 / full).coerceIn(0, 100), b.getIntExtra(BatteryManager.EXTRA_PLUGGED, 0) != 0)
    }

    private fun worn(app: Context): List<Worn> {
        val all = app.getSystemService(AudioManager::class.java).getDevices(AudioManager.GET_DEVICES_OUTPUTS).filter { it.type in WIRELESS }
        if (all.isEmpty()) return emptyList()
        val paired = if (!Bluetooth.allowed(app)) {
            emptySet()
        } else {
            runCatching { app.getSystemService(BluetoothManager::class.java)?.adapter?.bondedDevices }.getOrNull().orEmpty()
        }
        return all.map { d ->
            val name = d.productName?.toString().orEmpty()
            val from = paired.find { p -> p.address == d.address } ?: paired.find { p -> name.isNotEmpty() && name in listOf(p.name, nickname(p)) }
            Worn(from?.let(::nickname) ?: name, from?.let(::fullness))
        }.filter { it.name.isNotBlank() }.distinctBy { it.name }
    }

    /** What the person calls it, or else its own name. */
    private fun nickname(d: BluetoothDevice): String? = (if (Build.VERSION.SDK_INT >= 30) d.alias else null) ?: d.name

    /**
     * Android knows this and shows it in its settings, but has no official way to ask. Where this one
     * is gone, there is no number. Of a pair of earbuds it is one number for both.
     */
    private fun fullness(d: BluetoothDevice): Int? =
        runCatching { d.javaClass.getMethod("getBatteryLevel").invoke(d) as? Int }.getOrNull()?.takeIf { it in 0..100 }
}
