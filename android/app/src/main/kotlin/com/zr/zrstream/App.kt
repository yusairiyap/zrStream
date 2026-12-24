package com.zr.zrstream

import android.app.Application
import android.net.wifi.WifiManager

class App : Application() {
    override fun onCreate() {
        super.onCreate()
        // Without this, Android throws away calls to all devices, and nobody finds the phone.
        getSystemService(WifiManager::class.java).createMulticastLock("zrStream:find").apply {
            setReferenceCounted(false)
            acquire()
        }
        Hub.start(this)
        Hub.follower = { StreamService.follow(this, it) }
    }
}
