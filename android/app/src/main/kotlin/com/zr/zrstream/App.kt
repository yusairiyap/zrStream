package com.zr.zrstream

import android.app.Application
import android.net.wifi.WifiManager
import androidx.annotation.Keep

class App : Application() {
    /**
     * Without this, Android throws away calls to all devices. It ends when nothing refers to it any
     * more, and a field that is only written to would not be in the finished app.
     */
    @Keep private lateinit var hearing: WifiManager.MulticastLock

    override fun onCreate() {
        super.onCreate()
        hearing = getSystemService(WifiManager::class.java).createMulticastLock("zrStream:find").apply {
            setReferenceCounted(false)
            acquire()
        }
        Hub.start(this)
        Hub.follower = {
            StreamService.follow(this, it)
            Overlay.follow(this, it)
        }
    }
}
