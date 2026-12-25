package com.zr.tone

import android.app.Activity
import android.content.Intent
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioTrack
import android.os.Bundle
import kotlin.math.PI
import kotlin.math.sin

/** Hums. With `--ez private true` it does not let others hear that, as Spotify does. */
class Tone : Activity() {
    private var track: AudioTrack? = null

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        hum(intent)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        hum(intent)
    }

    private fun hum(i: Intent) {
        track?.release()
        val policy = if (i.getBooleanExtra("private", false)) AudioAttributes.ALLOW_CAPTURE_BY_NONE else AudioAttributes.ALLOW_CAPTURE_BY_ALL
        // One second of 440 Hz, which fits itself when repeated.
        val wave = ShortArray(RATE) { (sin(it * 440 * 2 * PI / RATE) * 16_000).toInt().toShort() }
        track = AudioTrack.Builder()
            .setAudioAttributes(AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setAllowedCapturePolicy(policy).build())
            .setAudioFormat(
                AudioFormat.Builder().setSampleRate(RATE).setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                    .setChannelMask(AudioFormat.CHANNEL_OUT_MONO).build(),
            )
            .setTransferMode(AudioTrack.MODE_STATIC).setBufferSizeInBytes(RATE * 2).build().apply {
                write(wave, 0, wave.size)
                setLoopPoints(0, RATE, -1)
                play()
            }
    }

    private companion object {
        const val RATE = 48_000
    }
}
