package com.zr.zrstream

import android.annotation.SuppressLint
import android.app.PendingIntent
import android.content.Intent
import android.os.Build
import android.service.quicksettings.TileService

/** In the quick settings: connects to the device used last, and lets go again. */
class Tile : TileService() {
    override fun onStartListening() = paint()

    private fun paint() {
        val t = qsTile ?: return
        val l = Hub.link
        t.state = if (l != null) android.service.quicksettings.Tile.STATE_ACTIVE else android.service.quicksettings.Tile.STATE_INACTIVE
        t.subtitle = l?.name ?: Hub.config.friends.lastOrNull()?.name ?: "Not connected"
        t.updateTile()
    }

    @SuppressLint("StartActivityAndCollapseDeprecated")
    override fun onClick() {
        val l = Hub.link
        if (l != null) {
            Hub.disconnect(l.peer)
            return
        }
        // Through the app, as only something on screen may start a microphone.
        val i = Intent(this, MainActivity::class.java).setAction(MainActivity.LAST).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        if (Build.VERSION.SDK_INT >= 34) {
            startActivityAndCollapse(PendingIntent.getActivity(this, 1, i, PendingIntent.FLAG_IMMUTABLE))
        } else {
            @Suppress("DEPRECATION")
            startActivityAndCollapse(i)
        }
    }
}
