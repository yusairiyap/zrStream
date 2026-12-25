package com.zr.zrstream

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.decodeFromJsonElement
import kotlinx.serialization.json.jsonObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** What the core really says, see crates/core/examples/shapes.rs. */
object Shapes {
    val all: JsonObject = json.parseToJsonElement(javaClass.getResource("/shapes.json")!!.readText()).jsonObject

    // In tests a field that only one side knows is a mistake.
    val strict = Json(json) { ignoreUnknownKeys = false }

    inline fun <reified T> read(what: String): T = strict.decodeFromJsonElement(all.getValue(what))
}

class ShapesTest {
    @Test fun theCoreIsUnderstood() {
        val s = Shapes.read<Snapshot>("connected")
        val l = s.links.single()
        assertEquals(Mode.HEADSET, Mode.of(l))
        assertEquals("Studio PC", l.name)
        assertTrue(l.main!!.report.playing)
        assertEquals(7, s.test!!.done!!.presets.size)
        assertEquals(7, Shapes.read<Snapshot>("asks").asks.single().code!!.length)
        assertTrue(Shapes.read<Snapshot>("calling").calling!!.code!!.isNotEmpty())
        Shapes.read<Devices>("devices")
    }

    @Test fun settingsGoBackAsTheyCame() {
        val c = Shapes.read<Config>("config")
        assertEquals(Shapes.all["config"], json.encodeToJsonElement(Config.serializer(), c))
    }

    @Test fun trafficIsTheSameAsInTheCore() {
        // 10 ms packets of 256 kbit/s, and 78 bytes around each.
        assertEquals(256 + 78 * 8 * 100 / 1000, Shapes.read<List<Preset>>("presets").first().tuning.traffic)
    }

    @Test fun aKnobMakesAPresetOfOnesOwn() {
        Hub.presets = Shapes.read("presets")
        Hub.edit { Config() }
        Hub.retune(false) { copy(kbps = 96) }
        Hub.retune(false) { copy(stereo = false) }
        val c = Hub.config
        assertEquals(c.own.single().id, c.music)
        assertTrue(c.music, c.music.matches(Regex("custom-[0-9a-f]{8}")))
        assertEquals("voice", c.voice)
        assertEquals("My auto", c.own.single().name)
        assertEquals(96 to false, c.own.single().tuning.let { it.kbps to it.stereo })
        // From the same preset once more: it takes the place of the last one, until that has a name.
        Hub.edit { copy(music = "auto") }
        Hub.retune(false) { copy(kbps = 64) }
        assertEquals(c.own.single().id, Hub.config.own.single().id)
        assertEquals(64 to true, Hub.config.own.single().tuning.let { it.kbps to it.stereo })
        Hub.rename(c.music, "Car")
        Hub.edit { copy(music = "auto") }
        Hub.retune(false) { copy(kbps = 48) }
        assertEquals(listOf("Car", "My auto"), Hub.config.own.map { it.name })
        Hub.remove(Hub.config.music)
        assertEquals("auto" to 1, Hub.config.music to Hub.config.own.size)
    }
}
