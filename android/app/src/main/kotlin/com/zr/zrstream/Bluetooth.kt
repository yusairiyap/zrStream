package com.zr.zrstream

import android.Manifest
import android.annotation.SuppressLint
import android.bluetooth.BluetoothAdapter
import android.bluetooth.BluetoothDevice
import android.bluetooth.BluetoothManager
import android.bluetooth.BluetoothSocket
import android.content.Context
import android.os.Build
import android.os.ParcelFileDescriptor
import android.os.Process
import android.system.Os
import android.system.OsConstants
import java.io.FileInputStream
import java.io.FileOutputStream
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import java.util.UUID
import java.util.concurrent.atomic.AtomicInteger
import kotlin.concurrent.thread
import kotlinx.serialization.json.add
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

/**
 * A line to a paired device, for sound without any network. Only Java can open one, so what flows
 * goes through a pair of sockets, whose other end the core has. See crates/core/src/blue.rs.
 */
@SuppressLint("MissingPermission") // Looked at first, and taken away meanwhile it is only one that fails.
object Bluetooth {
    /** The same as `blue::SERVICE` in the core. */
    private val SERVICE = UUID.fromString("7a725374-7265-616d-0001-626c75657a72")

    /** What Android wants a yes for. Older ones do not ask. */
    val need = if (Build.VERSION.SDK_INT >= 31) listOf(Manifest.permission.BLUETOOTH_CONNECT) else emptyList()

    fun allowed(app: Context) = need.all { app.allowed(it) }

    private var door: Thread? = null

    private fun adapter(app: Context): BluetoothAdapter? = app.getSystemService(BluetoothManager::class.java)?.adapter

    /** How it is now, and who it is paired with. Opens the door for calls, if there is none. */
    fun look(app: Context): String {
        val a = adapter(app)
        val radio = when {
            a == null -> "none"
            !allowed(app) -> "ask"
            !a.isEnabled -> "off"
            else -> "on"
        }
        val paired = if (radio != "on" || a == null) emptyList() else runCatching { a.bondedDevices.orEmpty().toList() }.getOrDefault(emptyList())
        if (radio == "on" && a != null && door?.isAlive != true) door = thread(name = "bluetooth door") { wait(a) }
        return buildJsonObject {
            put("radio", radio)
            put(
                "paired",
                buildJsonArray {
                    for (d in paired) {
                        // Those have no such lines.
                        if (d.type == BluetoothDevice.DEVICE_TYPE_LE) continue
                        add(buildJsonArray { add(d.address); add(d.name.orEmpty()); add(d.bluetoothClass?.deviceClass ?: 0) })
                    }
                },
            )
        }.toString()
    }

    /** Until Bluetooth is switched off, or something else goes wrong. Then [look] starts anew. */
    private fun wait(a: BluetoothAdapter) {
        runCatching {
            a.listenUsingRfcommWithServiceRecord("zrStream", SERVICE).use { s ->
                while (true) {
                    val guest = s.accept()
                    Core.enter(carry(guest), guest.remoteDevice.address)
                }
            }
        }
    }

    /** Call a paired device. Gives the number of the core's end, or `!` and why not. */
    fun call(app: Context, addr: String): String {
        val a = adapter(app) ?: return "!this device has no Bluetooth"
        val s = runCatching { a.getRemoteDevice(addr).createRfcommSocketToServiceRecord(SERVICE) }.getOrNull() ?: return "!Android does not allow it"
        return try {
            s.connect()
            "${carry(s)}"
        } catch (_: IOException) {
            runCatching { s.close() }
            "!zrStream does not answer there. Is it open, near, and Bluetooth on?"
        } catch (_: SecurityException) {
            "!Android does not allow it"
        }
    }

    private fun carry(s: BluetoothSocket): Int {
        val (ours, core) = ParcelFileDescriptor.createSocketPair()
        val left = AtomicInteger(2)
        fun way(from: InputStream, to: OutputStream) = thread(name = "bluetooth") {
            Process.setThreadPriority(Process.THREAD_PRIORITY_URGENT_AUDIO)
            val b = ByteArray(2048)
            runCatching {
                while (true) {
                    val n = from.read(b)
                    if (n < 0) break
                    to.write(b, 0, n)
                }
            }
            // One end is gone, so the other goes too. Closing alone would leave who reads there waiting.
            runCatching { Os.shutdown(ours.fileDescriptor, OsConstants.SHUT_RDWR) }
            runCatching { s.close() }
            if (left.decrementAndGet() == 0) ours.close()
        }
        way(s.inputStream, FileOutputStream(ours.fileDescriptor))
        way(FileInputStream(ours.fileDescriptor), s.outputStream)
        return core.detachFd()
    }
}
