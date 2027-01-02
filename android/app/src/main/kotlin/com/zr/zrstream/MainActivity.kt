package com.zr.zrstream

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.media.AudioManager
import android.media.projection.MediaProjectionConfig
import android.media.projection.MediaProjectionManager
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts.RequestMultiplePermissions
import androidx.activity.result.contract.ActivityResultContracts.StartActivityForResult
import androidx.core.net.toUri
import com.google.mlkit.vision.barcode.common.Barcode
import com.google.mlkit.vision.codescanner.GmsBarcodeScannerOptions
import com.google.mlkit.vision.codescanner.GmsBarcodeScanning
import com.zr.zrstream.ui.App
import com.zr.zrstream.ui.Talk

class MainActivity : ComponentActivity(), Gate {
    private var waiting: ((Boolean) -> Unit)? = null
    private val permissions = registerForActivityResult(RequestMultiplePermissions()) { got ->
        waiting?.also { waiting = null }?.invoke(got.all { it.value })
    }
    private val consent = registerForActivityResult(StartActivityForResult()) { r ->
        val then = waiting.also { waiting = null }
        val data = r.data
        if (r.resultCode != Activity.RESULT_OK || data == null) {
            then?.invoke(false)
        } else {
            // Android wants the notification to be there first.
            StreamService.capture(applicationContext) {
                val got = runCatching { getSystemService(MediaProjectionManager::class.java).getMediaProjection(r.resultCode, data) }.getOrNull()
                got?.let(Capture::allow)
                then?.invoke(got != null)
            }
        }
    }

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        enableEdgeToEdge()
        volumeControlStream = AudioManager.STREAM_MUSIC
        setContent { App(this) }
        if (state == null) take(intent)
    }

    override fun onNewIntent(i: Intent) {
        super.onNewIntent(i)
        take(i)
    }

    override fun onStart() {
        super.onStart()
        Hub.watched = true
        Hub.mayFloat = Overlay.may(this)
        Overlay.follow(applicationContext, Hub.snap)
        Hub.lookForDevices()
        StreamService.here?.show(Hub.snap, force = true)
    }

    override fun onStop() {
        Hub.watched = false
        Overlay.follow(applicationContext, Hub.snap)
        super.onStop()
    }

    /** A scanned code, or the quick settings. */
    private fun take(i: Intent?) {
        val at = i?.data?.toString()
        if (at?.startsWith("zrstream://") == true) return open(at)
        if (i?.action == LAST) {
            val f = Hub.config.friends.lastOrNull() ?: return
            val mode = Mode.entries.find { it.way == f.way } ?: Hub.look.mode
            pass(mode.way) { if (f.blue != null) Hub.bluetooth(f.blue, mode) else Hub.connect(f.id, mode) }
        }
    }

    private fun open(at: String) = pass(Hub.look.mode.way) { Hub.open(at) }

    override fun scan() {
        val cannot = { Talk.say("This phone cannot scan here. Use its camera app, or type the address.".mine) }
        val o = GmsBarcodeScannerOptions.Builder().setBarcodeFormats(Barcode.FORMAT_QR_CODE).enableAutoZoom().build()
        // Google's part of it is not on every device.
        val scan = runCatching { GmsBarcodeScanning.getClient(this, o).startScan() }.getOrNull() ?: return cannot()
        scan
            .addOnSuccessListener { c ->
                val text = c.rawValue.orEmpty()
                if (text.startsWith("zrstream://")) open(text) else Talk.say("That is not zrStream's code. On a PC it is on the left, elsewhere under \u201cMy code\u201d.")
            }
            .addOnFailureListener { cannot() }
    }

    override fun pass(way: Way, then: () -> Unit) {
        val give = way.give
        val need = buildList {
            if (give != null) add(Manifest.permission.RECORD_AUDIO)
            if (Build.VERSION.SDK_INT >= 33) add(Manifest.permission.POST_NOTIFICATIONS)
        }
        ask(need) {
            when {
                give == null -> then()
                !allowed(Manifest.permission.RECORD_AUDIO) ->
                    Talk.say("Android needs a yes to the microphone for this, also for sending what the phone plays.".mine)
                give == Source.MIC || Capture.projection != null -> then()
                else -> capture(then)
            }
        }
    }

    /** Continues either way: not everything asked for is needed. */
    override fun ask(need: List<String>, then: () -> Unit) {
        val missing = need.filter { !allowed(it) }
        if (missing.isEmpty()) return then()
        waiting = { then() }
        permissions.launch(missing.toTypedArray())
    }

    private fun capture(then: () -> Unit) {
        waiting = { yes -> if (yes) then() else Talk.say("Without that yes, Android does not let anyone hear what the phone plays.".mine) }
        val m = getSystemService(MediaProjectionManager::class.java)
        consent.launch(
            // The whole screen, as a single app would mean only that app's sound. No picture is taken.
            if (Build.VERSION.SDK_INT >= 34) {
                m.createScreenCaptureIntent(MediaProjectionConfig.createConfigForDefaultDisplay())
            } else {
                m.createScreenCaptureIntent()
            },
        )
    }

    override fun onTop() {
        val i = Intent(Settings.ACTION_MANAGE_OVERLAY_PERMISSION, "package:$packageName".toUri())
        runCatching { startActivity(i) }.onFailure { Talk.say("Look for \u201cDisplay over other apps\u201d in Android's settings.") }
    }

    override fun bluetooth() {
        runCatching { startActivity(Intent(Settings.ACTION_BLUETOOTH_SETTINGS)) }.onFailure { Talk.say("Look for Bluetooth in Android's settings.") }
    }

    override fun keepOn(on: Boolean) {
        if (on) window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON) else window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
    }

    companion object {
        const val LAST = "com.zr.zrstream.LAST"
    }
}

/** Everything that needs a yes from Android, or a window. */
interface Gate {
    /** Get what this way needs, then go on. */
    fun pass(way: Way, then: () -> Unit)
    fun ask(need: List<String>, then: () -> Unit)
    fun scan()
    fun keepOn(on: Boolean)

    /** Where Android lets the person allow us to be on top of other apps. */
    fun onTop()

    /** Where Android turns Bluetooth on and pairs devices. */
    fun bluetooth()

    /** For tests and previews. */
    object Open : Gate {
        override fun pass(way: Way, then: () -> Unit) = then()
        override fun ask(need: List<String>, then: () -> Unit) = then()
        override fun scan() = Unit
        override fun keepOn(on: Boolean) = Unit
        override fun onTop() = Unit
        override fun bluetooth() = Unit
    }
}
