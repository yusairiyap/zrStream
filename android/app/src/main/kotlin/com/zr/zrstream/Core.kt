package com.zr.zrstream

import java.nio.ByteBuffer

/** The Rust core. See crates/android. Everything but [start] is quick. */
object Core {
    /** What the core asks of Android. Called from threads of its own. */
    interface Host {
        fun mayRecord(): Boolean
        fun mayCapture(): Boolean

        /** Start or stop handing what the phone plays to [heard]. */
        fun capture(on: Boolean)
        fun key(name: String)
        fun gateways(): String
        fun devices(): String
        fun busy(on: Boolean)
        fun mute(on: Boolean)

        /** A new file for a recording: its descriptor, a space, and the place to show. Nothing if there is none. */
        fun record(what: String): String

        /** All of it is written. */
        fun recorded(place: String)

        /** What this address on the internet says, or nothing. */
        fun fetch(url: String): String
    }

    /** False in tests and previews, where there is no library to load. */
    val there = runCatching { System.loadLibrary("zrstream_android") }.isSuccess

    external fun start(dir: String, name: String, tablet: Boolean, os: String, host: Host): String
    external fun send(command: String)
    external fun snapshot(): String
    external fun config(): String
    external fun setConfig(json: String)
    external fun presets(): String
    external fun devices(): String
    external fun meters(peer: String, bands: FloatArray)
    external fun echo(cancel: Boolean)

    /** A code to scan: a line for each row, `#` where it is dark. */
    external fun code(text: String): String

    /** Why nothing is [heard], or nothing if all is well. */
    external fun unheard(why: String)
    external fun heard(sound: ByteBuffer, frames: Int)
}
