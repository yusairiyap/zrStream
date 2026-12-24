package com.zr.zrstream

import android.Manifest
import android.annotation.SuppressLint
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.graphics.drawable.Icon
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.media.MediaMetadata
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.os.Build
import android.os.Bundle
import android.os.IBinder

/**
 * Keeps sound going while the app is closed, with buttons in the notifications, on the lock
 * screen, on headphones and on the watch.
 */
class StreamService : Service() {
    private lateinit var session: MediaSession
    private lateinit var audio: AudioManager
    private var focus: AudioFocusRequest? = null
    private var yielded = false
    private var shown = ""

    override fun onBind(i: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        here = this
        audio = getSystemService(AudioManager::class.java)
        getSystemService(NotificationManager::class.java).createNotificationChannel(
            NotificationChannel(CHANNEL, "Sound", NotificationManager.IMPORTANCE_LOW).apply {
                description = "What is connected, with pause and disconnect"
                setShowBadge(false)
            },
        )
        session = MediaSession(this, "zrStream").apply {
            setCallback(
                object : MediaSession.Callback() {
                    override fun onPlay() = hold(false)
                    override fun onPause() = hold(true)
                    override fun onStop() = all { Hub.disconnect(it.peer) }
                    override fun onSkipToNext() = skip("next")
                    override fun onSkipToPrevious() = skip("previous")
                    override fun onCustomAction(action: String, extras: Bundle?) = onStop()
                },
            )
        }
        show(Hub.snap, force = true)
    }

    override fun onStartCommand(i: Intent?, flags: Int, id: Int): Int {
        when (i?.action) {
            PAUSE -> hold(true)
            PLAY -> hold(false)
            NEXT -> skip("next")
            PREVIOUS -> skip("previous")
            LEAVE -> {
                all { Hub.disconnect(it.peer) }
                Hub.send("stop")
                if (Hub.look.stay) Hub.editLook { copy(stay = false) }
            }
            else -> {
                show(Hub.snap, force = true)
                // What it was started for may be over already.
                follow(this, Hub.snap)
            }
        }
        return START_NOT_STICKY
    }

    override fun onDestroy() {
        here = null
        focus?.let { audio.abandonAudioFocusRequest(it) }
        session.release()
        super.onDestroy()
    }

    private fun all(f: (LinkView) -> Unit) = Hub.snap.links.forEach(f)

    /** Only to who plays for us. Two phones would otherwise pass the same key back and forth. */
    private fun skip(key: String) = all { if (it.take?.lane?.source == Source.SYSTEM) Hub.key(it.peer, key) }

    private fun hold(on: Boolean) = all { Hub.pause(it.peer, on) }

    fun show(s: Snapshot, force: Boolean = false) {
        val l = s.links.firstOrNull()
        val ask = s.asks.firstOrNull()
        val title = when {
            ask != null -> ask.name
            s.links.size > 1 -> "${s.links.size} devices"
            l != null -> l.name
            s.calling != null -> s.calling.name
            else -> "Ready for others"
        }
        val text = when {
            ask != null -> "Has a question. Tap to answer"
            l != null && l.paused -> "Paused"
            l?.trouble != null -> l.trouble
            l != null -> Mode.of(l)?.title(l.kind) ?: "Connected"
            s.calling != null -> s.calling.step
            else -> "They can connect to this phone".mine
        }
        val paused = l?.paused == true
        val media = l?.take?.lane?.source == Source.SYSTEM
        val types = types(s)
        val now = "$title|$text|$paused|$media|$types"
        if (now == shown && !force) return
        shown = now
        yieldTo(l != null && !paused && Hub.look.giveWay)

        session.isActive = l != null
        session.setMetadata(
            MediaMetadata.Builder().putString(MediaMetadata.METADATA_KEY_TITLE, title)
                .putString(MediaMetadata.METADATA_KEY_ARTIST, text).build(),
        )
        val state = PlaybackState.Builder()
            .setState(if (paused) PlaybackState.STATE_PAUSED else PlaybackState.STATE_PLAYING, PlaybackState.PLAYBACK_POSITION_UNKNOWN, 1f)
            .setActions(
                PlaybackState.ACTION_PLAY or PlaybackState.ACTION_PAUSE or PlaybackState.ACTION_PLAY_PAUSE or PlaybackState.ACTION_STOP or
                    if (media) PlaybackState.ACTION_SKIP_TO_NEXT or PlaybackState.ACTION_SKIP_TO_PREVIOUS else 0L,
            )
            .addCustomAction("leave", "Disconnect", R.drawable.ic_close)
        session.setPlaybackState(state.build())

        val open = PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        val n = Notification.Builder(this, CHANNEL).setSmallIcon(R.drawable.ic_wave).setContentTitle(title).setContentText(text)
            .setContentIntent(open).setOngoing(true).setOnlyAlertOnce(true).setVisibility(Notification.VISIBILITY_PUBLIC)
            .setForegroundServiceBehavior31()
        if (l != null) {
            if (media) n.addAction(button(PREVIOUS, "Previous", R.drawable.ic_previous))
            n.addAction(if (paused) button(PLAY, "Go on", R.drawable.ic_play) else button(PAUSE, "Pause", R.drawable.ic_pause))
            if (media) n.addAction(button(NEXT, "Next", R.drawable.ic_next))
            val compact = if (media) intArrayOf(0, 1, 2) else intArrayOf(0, 1)
            n.addAction(button(LEAVE, "Disconnect", R.drawable.ic_close))
            n.setStyle(Notification.MediaStyle().setMediaSession(session.sessionToken).setShowActionsInCompactView(*compact))
        } else {
            n.addAction(button(LEAVE, "Stop", R.drawable.ic_close))
        }
        try {
            startForeground(1, n.build(), types)
        } catch (e: RuntimeException) {
            // From the background Android refuses the microphone. Sound that comes in still may.
            runCatching { startForeground(1, n.build(), QUIET) }
        }
    }

    private fun types(s: Snapshot): Int {
        var t = QUIET
        val gives = s.links.mapNotNull { it.give?.lane?.source }
        if (Build.VERSION.SDK_INT >= 30 && allowed(Manifest.permission.RECORD_AUDIO) && gives.any { it != Source.SYSTEM }) {
            t = t or ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE
        }
        if (capturing) t = t or ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION
        return t
    }

    private fun Notification.Builder.setForegroundServiceBehavior31() = apply {
        if (Build.VERSION.SDK_INT >= 31) setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE)
    }

    private fun button(action: String, label: String, icon: Int): Notification.Action {
        val i = Intent(this, StreamService::class.java).setAction(action)
        val p = PendingIntent.getService(this, 0, i, PendingIntent.FLAG_IMMUTABLE)
        return Notification.Action.Builder(Icon.createWithResource(this, icon), label, p).build()
    }

    /** Pause when a call or another player comes, if the person wants that. */
    private fun yieldTo(on: Boolean) {
        if (!on) {
            if (yielded) return
            focus?.let { audio.abandonAudioFocusRequest(it) }
            focus = null
            return
        }
        if (focus != null) return
        val f = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
            .setAudioAttributes(AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_MUSIC).build())
            .setOnAudioFocusChangeListener { change ->
                when (change) {
                    AudioManager.AUDIOFOCUS_LOSS_TRANSIENT -> {
                        yielded = true
                        hold(true)
                    }
                    AudioManager.AUDIOFOCUS_LOSS -> {
                        focus = null
                        hold(true)
                    }
                    AudioManager.AUDIOFOCUS_GAIN -> if (yielded) {
                        yielded = false
                        hold(false)
                    }
                }
            }.build()
        focus = f
        audio.requestAudioFocus(f)
    }

    companion object {
        private const val CHANNEL = "sound"
        private const val PAUSE = "pause"
        private const val PLAY = "play"
        private const val NEXT = "next"
        private const val PREVIOUS = "previous"
        private const val LEAVE = "leave"

        /** What Android always allows. */
        private const val QUIET =
            ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK or ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE

        @SuppressLint("StaticFieldLeak") // Cleared when it ends.
        var here: StreamService? = null
            private set

        /** The person said yes to sending what the phone plays. Android wants the service to say so first. */
        private var capturing = false

        fun capture(app: Context, then: () -> Unit) {
            capturing = true
            val s = here
            if (s != null) s.show(Hub.snap, force = true) else app.startForegroundService(Intent(app, StreamService::class.java))
            // The service starts on this thread a moment later.
            android.os.Handler(app.mainLooper).postDelayed(then, if (s != null) 0 else 250)
        }

        private var gave = false

        fun follow(app: Context, s: Snapshot) {
            val gives = s.links.any { it.give?.lane?.source?.let { g -> g != Source.MIC } == true }
            // Nobody hears the phone any more, so Android's sign for it can go.
            if (gave && !gives) {
                capturing = false
                Capture.release()
            }
            gave = gives
            val needed = s.links.isNotEmpty() || s.calling != null || capturing || Hub.look.stay
            val service = here
            when {
                !needed && service != null -> {
                    service.stopForeground(STOP_FOREGROUND_REMOVE)
                    service.stopSelf()
                }
                needed && service != null -> service.show(s)
                // Not allowed from the background, and not needed there: nothing runs then.
                needed -> runCatching { app.startForegroundService(Intent(app, StreamService::class.java)) }
            }
        }
    }
}
