package com.zr.zrstream

import android.annotation.SuppressLint
import android.content.Context
import android.net.wifi.WifiManager
import android.os.Build
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue

/**
 * A Wi-Fi made by the phone, for where there is none or the router is slow. It has no internet,
 * and sound goes straight from one device to the other.
 */
object OwnWifi {
    var name by mutableStateOf<String?>(null)
        private set
    var password by mutableStateOf("")
        private set
    var trouble by mutableStateOf<String?>(null)
        private set
    private var held: WifiManager.LocalOnlyHotspotReservation? = null

    @SuppressLint("MissingPermission") // Asked for before.
    fun start(app: Context) {
        trouble = null
        val wifi = app.applicationContext.getSystemService(WifiManager::class.java)
        val back = object : WifiManager.LocalOnlyHotspotCallback() {
            override fun onStarted(r: WifiManager.LocalOnlyHotspotReservation) {
                held = r
                if (Build.VERSION.SDK_INT >= 30) {
                    val c = r.softApConfiguration
                    @Suppress("DEPRECATION")
                    val ssid = if (Build.VERSION.SDK_INT >= 33) c.wifiSsid?.toString()?.trim('"') else c.ssid
                    password = c.passphrase.orEmpty()
                    name = ssid ?: "zrStream"
                } else {
                    @Suppress("DEPRECATION")
                    r.wifiConfiguration.let {
                        password = it?.preSharedKey.orEmpty()
                        name = it?.SSID ?: "zrStream"
                    }
                }
                Hub.hurry()
            }

            override fun onStopped() = end()

            override fun onFailed(reason: Int) {
                end()
                trouble = if (reason == ERROR_INCOMPATIBLE_MODE) "Turn the phone's own hotspot off first, or simply use that".mine else "Android could not start it"
            }
        }
        runCatching { wifi.startLocalOnlyHotspot(back, null) }.onFailure { trouble = "Android asks for the permission and for Wi-Fi and location to be on" }
    }

    /** What the camera of a phone understands. */
    fun code(name: String): String {
        fun safe(s: String) = s.replace(Regex("""[\\;,:"]""")) { "\\" + it.value }
        return "WIFI:T:WPA;S:${safe(name)};P:${safe(password)};;"
    }

    fun stop() {
        held?.close()
        end()
    }

    private fun end() {
        held = null
        name = null
    }
}
