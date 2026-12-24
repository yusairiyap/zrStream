package com.zr.zrstream

import android.graphics.Bitmap
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.performClick
import androidx.compose.ui.graphics.asAndroidBitmap
import com.zr.zrstream.ui.App
import com.zr.zrstream.ui.Page
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config as Robo
import org.robolectric.annotation.GraphicsMode

/**
 * Opens every screen without a phone. With `SHOTS=folder` in the environment it saves pictures,
 * which is also where those in the README come from.
 */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Robo(sdk = [36], qualifiers = "w411dp-h891dp-xxhdpi")
class ScreensTest {
    @get:Rule val rule = createComposeRule()

    @Before fun fill() {
        Hub.presets = Shapes.read("presets")
        Hub.snap = connected()
        look { copy(welcomed = true, motion = false) }
    }

    /** As it would be at home. */
    private fun connected(): Snapshot {
        val s = Shapes.read<Snapshot>("connected")
        return s.copy(links = s.links.map { it.copy(road = Road.WIFI, inline = false, addr = "192.168.1.20") })
    }

    private fun look(level: Level = Level.BASIC, f: Look.() -> Look) {
        Hub.edit { Shapes.read<Config>("config").copy(level = level) }
        Hub.editLook(f)
    }

    private fun shot(name: String) {
        rule.waitForIdle()
        val image = rule.onRoot().captureToImage().asAndroidBitmap()
        val to = System.getenv("SHOTS") ?: return
        File(to, "$name.png").outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    private fun page(p: Page, level: Level, name: String, f: Look.() -> Look = { this }) {
        look(level) { copy(welcomed = true, motion = false).f() }
        rule.setContent { App(Gate.Open, p) }
        shot(name)
    }

    @Test fun home() = page(Page.HOME, Level.BASIC, "home")

    @Test fun homeDark() = page(Page.HOME, Level.MORE, "home-dark") { copy(mood = Mood.DARK) }

    @Test fun sound() = page(Page.SOUND, Level.POWER, "sound")

    @Test fun quality() = page(Page.QUALITY, Level.POWER, "quality")

    @Test fun test() = page(Page.TEST, Level.MORE, "test") { copy(mood = Mood.DARK) }

    @Test fun settings() = page(Page.SETTINGS, Level.POWER, "settings") { copy(mood = Mood.BLACK, accent = "Orchid") }

    @Robo(qualifiers = "w1280dp-h800dp-land-xhdpi")
    @Test fun tablet() {
        Hub.snap = Hub.snap.copy(me = Hub.snap.me.copy(name = "Galaxy Tab", kind = Kind.TABLET))
        page(Page.HOME, Level.MORE, "tablet") { copy(accent = "Lagoon") }
        noPhone()
    }

    @Robo(qualifiers = "w1280dp-h800dp-land-xhdpi")
    @Test fun tabletSound() {
        Hub.snap = Hub.snap.copy(me = Hub.snap.me.copy(kind = Kind.TABLET))
        page(Page.SOUND, Level.POWER, "tablet-sound") { copy(mood = Mood.DARK) }
        noPhone()
    }

    @Robo(qualifiers = "w1280dp-h800dp-land-xhdpi")
    @Test fun tabletSettings() {
        Hub.snap = Hub.snap.copy(me = Hub.snap.me.copy(kind = Kind.TABLET))
        page(Page.SETTINGS, Level.POWER, "tablet-settings")
        rule.onNodeWithText("This tablet").assertExists()
        noPhone()
    }

    /** A tablet does not call itself a phone. */
    private fun noPhone() {
        assertEquals(emptyList<String>(), texts().filter { Regex("\\b[Pp]hones?\\b").containsMatchIn(it) })
    }

    // As small as phones get.
    @Robo(qualifiers = "w320dp-h568dp-xhdpi")
    @Test fun tiny() = page(Page.HOME, Level.POWER, "tiny")

    @Test fun nobodyThere() {
        Hub.snap = Snapshot(me = Hub.snap.me)
        page(Page.HOME, Level.BASIC, "alone")
    }

    @Test fun aQuestion() {
        Hub.snap = Shapes.read("asks")
        page(Page.HOME, Level.BASIC, "question")
    }

    @Test fun theWelcomeLeadsToTheApp() {
        Hub.snap = Snapshot(me = Hub.snap.me)
        look { copy(motion = false) }
        rule.setContent { App(Gate.Open) }
        shot("welcome-1")
        rule.onNodeWithText("Let's go").performClick()
        shot("welcome-2")
        rule.onNodeWithText("Be its mic").performClick()
        rule.onNodeWithText("Next").performClick()
        shot("welcome-3")
        assertEquals(Mode.MIC, Hub.look.mode)
        // The computer connects, and the welcome goes on by itself.
        Hub.snap = connected()
        shot("welcome-4")
        rule.onNodeWithText("Done").performClick()
        rule.onNodeWithText("Devices").assertExists()
        assertEquals(true, Hub.look.welcomed)
    }

    /** Two phones, or a phone and a tablet: nobody is called a PC. */
    @Test fun phoneAndTablet() {
        val s = connected()
        val l = s.links.first().copy(name = "Galaxy Tab", kind = Kind.TABLET, os = "Android 16")
        Hub.snap = s.copy(links = listOf(l), devices = s.devices.take(1).map { it.copy(id = l.peer, name = l.name, kind = Kind.TABLET, linked = true, online = true) })
        page(Page.HOME, Level.BASIC, "with-tablet")
        rule.onNodeWithText("Hear the tablet").assertExists()
        // The tablet hears this phone and speaks to it, which this phone would not pick by itself.
        Hub.snap = Hub.snap.copy(links = listOf(l.copy(give = l.give?.copy(lane = Lane(Source.SYSTEM)), take = l.take?.copy(lane = Lane(Source.MIC)))))
        shot("with-tablet-back")
        rule.onNodeWithText("Headset there").assertExists()
        noPc()
        Hub.snap = Hub.snap.copy(links = listOf(l.copy(name = "Pixel 8", kind = Kind.PHONE)))
        shot("with-phone")
        rule.onNodeWithText("Hear the other phone").assertExists()
        noPc()
    }

    @Test fun nobodyKnowsYetWhichOne() {
        val some = connected().devices.first().copy(linked = false, online = true)
        Hub.snap = Snapshot(me = Hub.snap.me, devices = listOf(some.copy(id = "a", kind = Kind.PC), some.copy(id = "b", kind = Kind.TABLET)))
        page(Page.HOME, Level.BASIC, "several")
        rule.onNodeWithText("Hear the other device").assertExists()
    }

    private fun texts() = rule.onAllNodes(SemanticsMatcher.keyIsDefined(SemanticsProperties.Text), useUnmergedTree = true).fetchSemanticsNodes()
        .flatMap { n -> n.config[SemanticsProperties.Text].map { it.text } }

    private fun noPc() = assertEquals(emptyList<String>(), texts().filter { Regex("PC|[Cc]omputer").containsMatchIn(it) })

    /** With everything moving, as people have it: things come, go and trade places, and end up where they belong. */
    @Test fun moving() {
        rule.mainClock.autoAdvance = false
        val full = connected()
        val link = full.links.first()
        fun quiet(l: LaneView?) = l?.copy(report = Report())
        val waiting = full.copy(links = listOf(link.copy(give = quiet(link.give), take = quiet(link.take))))
        look { copy(welcomed = true, motion = true) }
        Hub.snap = Snapshot(me = full.me)
        rule.setContent { App(Gate.Open) }
        var step = 0
        fun then(now: Snapshot, change: () -> Unit = {}) {
            Hub.snap = now
            change()
            step++
            repeat(40) {
                rule.mainClock.advanceTimeBy(48)
                if (it in intArrayOf(1, 3, 6, 39)) film("moving-$step-$it")
            }
        }
        then(waiting)
        rule.onNodeWithText("Waiting for sound").assertExists()
        then(full)
        rule.onNodeWithText("Waiting for sound").assertDoesNotExist()
        rule.onNodeWithText("ms delay").assertExists()
        then(full) { look(Level.POWER) { copy(welcomed = true, motion = true) } }
        then(full.copy(links = listOf(link.copy(paused = true))))
        rule.onNodeWithText("Paused").assertExists()
        fun places() = listOf("Devices", "Mode", "Auto").mapNotNull { t ->
            rule.onAllNodes(hasText(t)).fetchSemanticsNodes().firstOrNull()?.positionInRoot
        }
        val moved = places()
        look(Level.POWER) { copy(welcomed = true, motion = false) }
        rule.mainClock.advanceTimeBy(500)
        assertEquals(places(), moved)
        then(Snapshot(me = full.me)) { look { copy(welcomed = true, motion = true) } }
        rule.onNodeWithText("Paused").assertDoesNotExist()
        // Changed again before it is done.
        val all = listOf(waiting, full, Snapshot(me = full.me), Shapes.read("asks"), full.copy(links = listOf(link.copy(trouble = "No sound"))))
        for (i in 0 until 60) {
            Hub.snap = all[i * 7 % all.size]
            look(Level.entries[i % 3]) { copy(welcomed = true, motion = true) }
            repeat(1 + i % 5) { rule.mainClock.advanceTimeBy(32) }
            if (i % 12 == 5) rule.onNodeWithText(listOf("Sound", "Quality", "Test", "Settings", "Home")[i / 12]).performClick()
        }
    }

    private fun film(name: String) {
        if (System.getenv("SHOTS") != null) shot(name)
    }
}
