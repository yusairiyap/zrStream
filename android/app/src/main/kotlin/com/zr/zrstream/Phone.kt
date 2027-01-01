package com.zr.zrstream

import android.Manifest
import android.annotation.SuppressLint
import android.content.ContentValues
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
import android.os.Environment
import android.os.ParcelFileDescriptor
import android.os.PowerManager
import android.os.Process
import android.provider.MediaStore
import android.util.Log
import android.view.KeyEvent
import java.io.IOException
import java.net.HttpURLConnection
import java.net.Inet4Address
import java.net.URL
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.time.LocalDateTime
import java.time.format.DateTimeFormatter
import java.util.concurrent.ConcurrentHashMap
import kotlin.math.abs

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

    init {
        Capture.audio = audio
    }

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
    override fun busy(on: Boolean, wifi: Boolean) {
        // Over Bluetooth alone, a Wi-Fi that is kept awake would only take air from it.
        if (wifi) locks.forEach { it.acquire() } else locks.forEach { if (it.isHeld) it.release() }
        if (on) awake.acquire() else if (awake.isHeld) awake.release()
    }

    override fun blue() = Bluetooth.look(app)

    override fun power() = json.encodeToString(Power.serializer(), Batteries.look(app))

    override fun blueCall(addr: String) = Bluetooth.call(app, addr)

    /** Files that are being written to. */
    private val files = ConcurrentHashMap<String, ParcelFileDescriptor>()

    override fun record(what: String): String {
        val now = LocalDateTime.now().format(DateTimeFormatter.ofPattern("yyyy-MM-dd HH.mm.ss"))
        val place = "${Environment.DIRECTORY_MUSIC}/zrStream/$now $what.wav"
        val about = ContentValues().apply {
            put(MediaStore.Audio.Media.DISPLAY_NAME, place.substringAfterLast('/'))
            put(MediaStore.Audio.Media.MIME_TYPE, "audio/x-wav")
            put(MediaStore.Audio.Media.RELATIVE_PATH, place.substringBeforeLast('/'))
        }
        val to = MediaStore.Audio.Media.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY)
        val at = app.contentResolver.insert(to, about) ?: return ""
        // To read as well, so that it is the file itself, in which one can go back to the start.
        val file = app.contentResolver.openFileDescriptor(at, "rw") ?: return ""
        files[place] = file
        return "${file.dup().detachFd()} $place"
    }

    /** Closing this one is what makes Android look at how long it is. */
    override fun recorded(place: String) {
        files.remove(place)?.close()
    }

    override fun fetch(url: String): String {
        val c = URL(url).openConnection() as HttpURLConnection
        return try {
            c.connectTimeout = 10_000
            c.readTimeout = 10_000
            c.setRequestProperty("User-Agent", "zrStream")
            if (c.responseCode == 200) c.inputStream.bufferedReader().readText() else ""
        } catch (_: IOException) {
            ""
        } finally {
            c.disconnect()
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

    /** The core wants to hear it, whether or not that is possible now. */
    @Volatile private var wanted = false

    @Synchronized fun allow(p: MediaProjection) {
        p.registerCallback(
            object : MediaProjection.Callback() {
                override fun onStop() = ended(p)
            },
            null,
        )
        projection = p
        // Android had stopped it, and here it is again.
        if (wanted) begin(p)
    }

    /** Android shows a sign for as long as this is kept, so let go when nobody listens. */
    @Synchronized fun release() {
        val p = projection
        projection = null
        p?.stop()
    }

    /** Not by us: newer Androids stop it when the screen locks, and the person can at any time. */
    @Synchronized private fun ended(p: MediaProjection) {
        if (projection !== p) return
        projection = null
        thread = null
        if (wanted) Core.unheard("Android stopped sharing the sound, which it may do when the screen locks. Choose it again on this phone".mine)
    }

    @Synchronized fun start() {
        wanted = true
        projection?.let(::begin)
    }

    @Synchronized fun stop() {
        wanted = false
        thread = null
    }

    private fun begin(p: MediaProjection) {
        val t = Thread({ record(p) }, "zr-capture")
        thread = t
        t.start()
    }

    @SuppressLint("MissingPermission") // Checked in mayCapture.
    private fun record(p: MediaProjection) {
        Process.setThreadPriority(Process.THREAD_PRIORITY_URGENT_AUDIO)
        val me = Thread.currentThread()
        var from = opened(p, me) ?: return
        val sound = ByteBuffer.allocateDirect(FRAMES * 8).order(ByteOrder.nativeOrder())
        val floats = sound.asFloatBuffer()
        // If it was stopped before, that is over.
        Core.unheard("")
        Log.i("zrStream", "capture: open")
        var silent = 0
        var broken = 0
        var reads = 0
        var peak = 0f
        var told = false
        try {
            while (thread === me) {
                sound.clear()
                val n = from.read(sound, FRAMES * 8)
                if (n < 0) {
                    // Android rearranges its sound, for instance when another app starts to play.
                    Log.w("zrStream", "capture: read $n")
                    if (++broken > TRIES) {
                        if (thread === me) Core.unheard(REFUSED)
                        break
                    }
                    from.release()
                    Thread.sleep(100)
                    from = opened(p, me) ?: return
                    continue
                }
                broken = 0
                Core.heard(sound, n / 8)
                for (i in 0 until n / 4) peak = maxOf(peak, abs(floats.get(i)))
                if (++reads % 400 == 0) {
                    Log.d("zrStream", "capture: $reads reads, peak $peak")
                    peak = 0f
                }
                if ((0 until n / 4).any { abs(floats.get(it)) > 1e-5f }) {
                    silent = 0
                    if (told) Core.unheard("")
                    told = false
                } else if (++silent % PATIENCE == 0 && !told && playing()) {
                    Core.unheard("The app that plays keeps its sound to itself. Spotify and most video services do. Try another app")
                    told = true
                }
            }
        } finally {
            from.release()
        }
    }

    /** Right after the yes, a busy phone may not be ready for it yet. */
    private fun opened(p: MediaProjection, me: Thread): AudioRecord? {
        for (again in 1..TRIES) {
            if (thread !== me) return null
            open(p)?.let { return it }
            Thread.sleep(400)
        }
        if (thread === me) Core.unheard(REFUSED)
        return null
    }

    private fun open(p: MediaProjection): AudioRecord? {
        val r = runCatching { recorder(p) }.onFailure { Log.w("zrStream", "capture", it) }.getOrNull() ?: return null
        runCatching { r.startRecording() }.onFailure { Log.w("zrStream", "capture", it) }
        if (r.recordingState == AudioRecord.RECORDSTATE_RECORDING) return r
        Log.w("zrStream", "capture: state ${r.state}, recording ${r.recordingState}")
        r.release()
        return null
    }

    @SuppressLint("MissingPermission")
    private fun recorder(p: MediaProjection): AudioRecord {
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
        return AudioRecord.Builder().setAudioPlaybackCaptureConfig(what).setAudioFormat(format)
            .setBufferSizeInBytes(maxOf(least, FRAMES * 8 * 4)).build()
    }

    /** Whether another app plays. Ours counts too, so then nobody can tell. */
    private fun playing() = Hub.snap.links.none { it.take != null } && audio?.isMusicActive == true

    var audio: AudioManager? = null

    /** Five milliseconds. */
    private const val FRAMES = 240

    /** Four seconds of nothing is no pause in a song. */
    private const val PATIENCE = 800

    private const val TRIES = 8

    private const val REFUSED = "Android does not let zrStream hear what plays. Disconnect and try once more"
}
