package com.zr.zrstream

import android.Manifest
import android.annotation.SuppressLint
import android.content.Context
import android.content.pm.PackageManager
import android.media.AudioAttributes
import android.media.AudioDeviceInfo
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioPlaybackCaptureConfiguration
import android.media.AudioRecord
import android.media.projection.MediaProjection
import android.net.ConnectivityManager
import android.net.wifi.WifiManager
import android.os.PowerManager
import android.os.Process
import android.view.KeyEvent
import java.net.Inet4Address
import java.nio.ByteBuffer
import java.nio.ByteOrder

/** What the core needs from Android. */
class Phone(private val app: Context) : Core.Host {
    private val audio = app.getSystemService(AudioManager::class.java)
    private val wifi = app.getSystemService(WifiManager::class.java)

    @Suppress("DEPRECATION") // The quick one works only on screen, the old one in the pocket as well.
    private val locks = listOf(WifiManager.WIFI_MODE_FULL_LOW_LATENCY, WifiManager.WIFI_MODE_FULL_HIGH_PERF).map {
        wifi.createWifiLock(it, "zrStream:sound").apply { setReferenceCounted(false) }
    }
    private val awake = app.getSystemService(PowerManager::class.java)
        .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "zrStream:sound").apply { setReferenceCounted(false) }

    override fun mayRecord() = app.allowed(Manifest.permission.RECORD_AUDIO)

    override fun mayCapture() = Capture.projection != null && mayRecord()

    override fun capture(on: Boolean) = if (on) Capture.start() else Capture.stop()

    override fun key(name: String) {
        val volume = when (name) {
            "Louder" -> AudioManager.ADJUST_RAISE
            "Quieter" -> AudioManager.ADJUST_LOWER
            "Mute" -> AudioManager.ADJUST_TOGGLE_MUTE
            else -> null
        }
        if (volume != null) return audio.adjustStreamVolume(AudioManager.STREAM_MUSIC, volume, AudioManager.FLAG_SHOW_UI)
        val code = when (name) {
            "Next" -> KeyEvent.KEYCODE_MEDIA_NEXT
            "Previous" -> KeyEvent.KEYCODE_MEDIA_PREVIOUS
            else -> KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE
        }
        for (action in listOf(KeyEvent.ACTION_DOWN, KeyEvent.ACTION_UP)) audio.dispatchMediaKeyEvent(KeyEvent(action, code))
    }

    /** The router, or the phone that is one: worth asking directly, as hotspots don't pass on calls to all. */
    override fun gateways(): String {
        val net = app.getSystemService(ConnectivityManager::class.java)
        @Suppress("DEPRECATION")
        val routes = net.allNetworks.mapNotNull { net.getLinkProperties(it) }.flatMap { it.routes }
        return routes.mapNotNull { it.gateway as? Inet4Address }.filter { !it.isAnyLocalAddress }
            .mapNotNull { it.hostAddress }.distinct().joinToString(",")
    }

    override fun devices(): String {
        fun list(which: Int) = audio.getDevices(which).mapNotNull { d -> nameOf(d)?.let { Device("${d.id}", it) } }.distinctBy { it.name }
        return json.encodeToString(
            Devices.serializer(),
            Devices(list(AudioManager.GET_DEVICES_OUTPUTS), list(AudioManager.GET_DEVICES_INPUTS)),
        )
    }

    private fun nameOf(d: AudioDeviceInfo): String? = when (d.type) {
        AudioDeviceInfo.TYPE_BUILTIN_SPEAKER -> "Phone speaker".mine
        AudioDeviceInfo.TYPE_BUILTIN_EARPIECE -> "Earpiece"
        AudioDeviceInfo.TYPE_BUILTIN_MIC -> "Phone microphone".mine
        AudioDeviceInfo.TYPE_WIRED_HEADSET, AudioDeviceInfo.TYPE_WIRED_HEADPHONES -> "Wired headphones"
        AudioDeviceInfo.TYPE_USB_HEADSET, AudioDeviceInfo.TYPE_USB_DEVICE -> "USB: ${d.productName}"
        AudioDeviceInfo.TYPE_BLUETOOTH_A2DP, AudioDeviceInfo.TYPE_BLUETOOTH_SCO,
        AudioDeviceInfo.TYPE_BLE_HEADSET, AudioDeviceInfo.TYPE_BLE_SPEAKER,
        -> "Bluetooth: ${d.productName}"
        AudioDeviceInfo.TYPE_HDMI -> "HDMI"
        else -> null
    }

    @SuppressLint("WakelockTimeout") // It is let go as soon as no sound flows.
    override fun busy(on: Boolean) {
        if (on) {
            locks.forEach { it.acquire() }
            awake.acquire()
        } else {
            locks.forEach { if (it.isHeld) it.release() }
            if (awake.isHeld) awake.release()
        }
    }

    override fun mute(on: Boolean) = audio.adjustStreamVolume(
        AudioManager.STREAM_MUSIC, if (on) AudioManager.ADJUST_MUTE else AudioManager.ADJUST_UNMUTE, 0,
    )
}

fun Context.allowed(permission: String) = checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED

/** What the phone itself plays, once the person has said yes to Android's question. */
object Capture {
    @Volatile var projection: MediaProjection? = null
        private set

    @Volatile private var thread: Thread? = null

    fun allow(p: MediaProjection) {
        p.registerCallback(
            object : MediaProjection.Callback() {
                override fun onStop() {
                    stop()
                    projection = null
                }
            },
            null,
        )
        projection = p
    }

    /** Android shows a sign for as long as this is kept, so let go when nobody listens. */
    fun release() {
        projection?.stop()
        projection = null
    }

    @SuppressLint("MissingPermission") // Checked in mayCapture.
    fun start() {
        val p = projection ?: return
        stop()
        val t = Thread({ record(p) }, "zr-capture")
        thread = t
        t.start()
    }

    fun stop() {
        thread = null
    }

    @SuppressLint("MissingPermission")
    private fun record(p: MediaProjection) {
        Process.setThreadPriority(Process.THREAD_PRIORITY_URGENT_AUDIO)
        val what = AudioPlaybackCaptureConfiguration.Builder(p)
            .addMatchingUsage(AudioAttributes.USAGE_MEDIA)
            .addMatchingUsage(AudioAttributes.USAGE_GAME)
            .addMatchingUsage(AudioAttributes.USAGE_UNKNOWN)
            // Or what comes from the other device would go straight back.
            .excludeUid(Process.myUid())
            .build()
        val format = AudioFormat.Builder().setSampleRate(48_000)
            .setChannelMask(AudioFormat.CHANNEL_IN_STEREO).setEncoding(AudioFormat.ENCODING_PCM_FLOAT).build()
        val least = AudioRecord.getMinBufferSize(48_000, AudioFormat.CHANNEL_IN_STEREO, AudioFormat.ENCODING_PCM_FLOAT)
        val from = runCatching {
            AudioRecord.Builder().setAudioPlaybackCaptureConfig(what).setAudioFormat(format)
                .setBufferSizeInBytes(maxOf(least, FRAMES * 8 * 4)).build()
        }.getOrNull() ?: return
        val me = Thread.currentThread()
        val sound = ByteBuffer.allocateDirect(FRAMES * 8).order(ByteOrder.nativeOrder())
        try {
            from.startRecording()
            while (thread === me) {
                sound.clear()
                val n = from.read(sound, FRAMES * 8)
                if (n < 0) break
                Core.heard(sound, n / 8)
            }
        } catch (_: IllegalStateException) {
            // Another app took it. The core notices the silence.
        } finally {
            from.release()
        }
    }

    /** Five milliseconds. */
    private const val FRAMES = 240
}
