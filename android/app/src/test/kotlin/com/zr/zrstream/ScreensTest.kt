package com.zr.zrstream

import android.accessibilityservice.AccessibilityServiceInfo
import android.graphics.Bitmap
import android.os.Looper
import android.view.Window
import android.view.accessibility.AccessibilityManager
import androidx.activity.BackEventCompat
import androidx.activity.OnBackPressedDispatcher
import androidx.activity.compose.LocalActivity
import androidx.activity.compose.LocalOnBackPressedDispatcherOwner
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onLast
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTouchInput
import androidx.core.view.WindowCompat
import com.zr.zrstream.ui.ACCENTS
import com.zr.zrstream.ui.App
import com.zr.zrstream.ui.BASES
import com.zr.zrstream.ui.Page
import com.zr.zrstream.ui.schemeOf
import java.io.File
import java.time.Duration
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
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

    /** Room for all buttons, also while a recording runs and the microphone is muted. */
    @Test fun recording() {
        Hub.snap = Hub.snap.copy(links = Hub.snap.links.map { it.copy(recording = 754, recorded = true) }, update = "0.2.0")
        look(Level.MORE) { copy(welcomed = true, motion = false) }
        Hub.edit { copy(mic = mic.copy(muted = true)) }
        rule.setContent { App(Gate.Open, Page.HOME) }
        shot("recording")
        for (words in listOf("12:34", "Muted", "Studio PC records this")) rule.onNodeWithText(words).assertExists()
        rule.onNodeWithText("Muted").performClick()
        rule.onNodeWithText("Mute mic").assertExists()
        assertFalse(Hub.config.mic.muted)
    }

    @Test fun aNewVersion() {
        Hub.snap = Hub.snap.copy(update = "0.2.0")
        page(Page.SETTINGS, Level.BASIC, "update")
        rule.onNodeWithText("zrStream 0.2.0 is out").assertExists()
        rule.onNodeWithText("Update").assertExists()
        rule.onNodeWithText("Updates of zrStream").assertExists()
    }

    @Test fun sound() = page(Page.SOUND, Level.POWER, "sound")

    /** What plays on the PC is set for the PC. */
    @Test fun soundOverThere() {
        val s = Shapes.read<Snapshot>("connected")
        val l = s.links.single()
        val there = SoundConfig(balance = 0.5f, mono = true)
        Hub.snap = s.copy(links = listOf(l.copy(give = l.take, take = null, theirSound = there)))
        assertEquals(there, Hub.sound)
        Hub.editSound { copy(balance = 0f) }
        assertEquals(SoundConfig(mono = true) to SoundConfig(), Hub.sound to Hub.config.sound)
        Hub.snap = s
        assertEquals(Hub.config.sound, Hub.sound)
    }

    /** A slider that was moved has a way back, and only then. */
    @Test fun wayBack() {
        look(Level.POWER) { copy(welcomed = true, motion = false) }
        Hub.edit { copy(music = "solid", sound = SoundConfig(balance = -0.4f)) }
        val usual = Hub.tuning("solid").bufferMs
        Hub.retune(false) { copy(bufferMs = 200) }
        var page by mutableStateOf(Page.SOUND)
        rule.setContent { key(page) { App(Gate.Open, page) } }
        rule.onNodeWithContentDescription("Reset Balance").performScrollTo()
        shot("way-back")
        rule.onNodeWithContentDescription("Reset Balance").performClick()
        rule.onNodeWithContentDescription("Reset Balance").assertDoesNotExist()
        assertEquals(0f, Hub.config.sound.balance)
        page = Page.QUALITY
        rule.onNodeWithContentDescription("Reset At least").performScrollTo().performClick()
        assertEquals(usual, Hub.tuning(Hub.config.music).bufferMs)
        rule.onNodeWithContentDescription("Reset Bitrate").assertDoesNotExist()
    }

    /** Held for a moment, it can be renamed and removed. */
    @Test fun ownPreset() {
        look(Level.MORE) { copy(welcomed = true, motion = false) }
        Hub.edit { copy(own = emptyList(), music = "auto") }
        Hub.retune(false) { copy(kbps = 96) }
        rule.setContent { App(Gate.Open, Page.QUALITY) }
        rule.onNodeWithText("My auto").performTouchInput { longClick() }
        // The dialog for that has a cursor, and with one Robolectric never comes to rest.
        rule.onNodeWithText("Rename").assertExists()
        rule.onNodeWithText("Remove").assertExists()
        Hub.rename(Hub.config.music, "Car")
        assertEquals("Car", Hub.config.own.single().name)
        rule.onNodeWithText("Car").performTouchInput { longClick() }
        shot("own-preset")
        rule.onNodeWithText("Remove").performClick()
        assertEquals("auto" to 0, Hub.config.music to Hub.config.own.size)
    }

    /** Whatever is chosen, words stay easy to read on it. */
    @Test fun backgrounds() {
        fun apart(a: Color, b: Color): Float {
            val (x, y) = a.luminance() to b.luminance()
            return (maxOf(x, y) + 0.05f) / (minOf(x, y) + 0.05f)
        }
        for (dark in listOf(true, false)) for ((name) in BASES) for (a in ACCENTS) {
            val s = schemeOf(if (dark) a.second else a.third, dark, name)
            for (on in listOf(s.background, s.surfaceContainer, s.surfaceContainerHigh, s.surfaceContainerHighest)) {
                assertTrue("$name $dark", apart(s.onSurface, on) > 7 && apart(s.onSurfaceVariant, on) > 3.5f)
            }
        }
        look(Level.MORE) { copy(welcomed = true, motion = false, mood = Mood.DARK) }
        rule.setContent { App(Gate.Open, Page.SETTINGS) }
        rule.onNodeWithContentDescription("Background Moss").performScrollTo().performClick()
        assertEquals("Moss", Hub.look.base)
        shot("background")
    }

    @Test fun quality() = page(Page.QUALITY, Level.POWER, "quality")

    @Test fun test() = page(Page.TEST, Level.MORE, "test") { copy(mood = Mood.DARK) }

    /** The rest of it, further down. */
    @Test fun testBelow() {
        page(Page.TEST, Level.MORE, "test-top")
        rule.onNodeWithText("How packets arrived").performScrollTo()
        shot("test-below")
    }

    /** Without motion there is nothing to draw it as, and what was chosen is kept. */
    @Test fun soundAsNeedsMotion() {
        look { copy(welcomed = true, motion = false) }
        rule.setContent { App(Gate.Open, Page.SETTINGS) }
        rule.onNodeWithText("Bars").performScrollTo().performClick()
        assertEquals(Visual.WAVES, Hub.look.visual)
        look { copy(welcomed = true, motion = true) }
        rule.onNodeWithText("Bars").performClick()
        assertEquals(Visual.BARS, Hub.look.visual)
    }

    /** Opening, all is there in the end, and in between not yet. */
    @Test fun opening() {
        look { copy(welcomed = true, motion = true) }
        rule.mainClock.autoAdvance = false
        rule.setContent { App(Gate.Open, Page.HOME) }
        fun picture() = rule.onRoot().captureToImage().asAndroidBitmap().let { b -> IntArray(b.width) { b.getPixel(it, b.height * 3 / 4) }.toSet().size }
        rule.mainClock.advanceTimeBy(100)
        val early = picture()
        rule.mainClock.advanceTimeBy(2000)
        assertTrue(picture() > early)
    }

    @Test fun settings() = page(Page.SETTINGS, Level.POWER, "settings") { copy(mood = Mood.BLACK, accent = "Orchid") }

    /** All of it, and that it says what was chosen. */
    @Test fun floatingNumbers() {
        look(Level.POWER) { copy(welcomed = true, motion = false, floating = Floating(on = true, parts = listOf(Part.GLITCHES, Part.GRAPH))) }
        Hub.mayFloat = true
        rule.setContent { App(Gate.Open, Page.SETTINGS) }
        rule.onNodeWithText("Show the delay on top").performScrollTo()
        rule.onNodeWithText("Shape").performScrollTo()
        shot("floating")
        rule.onNodeWithText("One line").performScrollTo().performClick()
        rule.onNodeWithText("Quick presets").performScrollTo()
        shot("floating-line")
        rule.onNodeWithText("Jitter").performScrollTo().performClick()
        assertEquals(listOf(Part.GLITCHES, Part.GRAPH, Part.JITTER), Hub.look.floating.parts)
        assertTrue(Hub.look.floating.flat)
        // Basic has it too, but not all there is to set.
        Hub.edit { copy(level = Level.BASIC) }
        rule.onNodeWithText("Show the delay on top").performScrollTo()
        rule.onNodeWithText("Size").assertExists()
        rule.onNodeWithText("Quick presets").assertDoesNotExist()
        shot("floating-basic")
    }

    /** The laptop's battery, this phone's, and the earbuds on it. */
    @Test fun batteries() {
        val s = connected()
        val l = s.links.first().copy(laptop = true, power = Power(Battery(71, true)))
        Hub.snap = s.copy(links = listOf(l))
        page(Page.HOME, Level.BASIC, "batteries")
        for (t in listOf("71%", "82%", "Galaxy Buds3 Pro", "64%")) rule.onNodeWithText(t).assertExists()
        fun floating(l: LinkView, f: Floating = Floating()) = f.copy(parts = listOf(Part.BATTERY)).say(l, 0, false, "Auto", false).lines
        val laptop = SaidLine("Laptop", "71 %", Battery(71, true))
        assertEquals(listOf(laptop, SaidLine("Galaxy Buds3 Pro", "64 %", Battery(64))), floating(l))
        assertEquals(listOf(laptop.copy(value = "")), floating(l, Floating(cells = Cells.ICON, whose = listOf(Whose.THERE))))
        assertEquals(listOf(SaidLine("This phone", "82 %")), floating(l, Floating(cells = Cells.PERCENT, whose = listOf(Whose.HERE))))
        // Nothing known is said as such.
        Hub.snap = s.copy(links = listOf(l.copy(power = Power())), me = s.me.copy(power = Power()))
        rule.waitForIdle()
        rule.onNodeWithText("82%").assertDoesNotExist()
        assertEquals(listOf(SaidLine("Battery", "\u2013")), floating(Hub.snap.links.first()))
    }

    /** Android has to allow it first, and Home says so until then. */
    @Robo(qualifiers = "w1280dp-h800dp-land-xhdpi")
    @Test fun batteryOfEarbudsNeedsAYes() {
        val s = connected()
        val me = s.me.copy(name = "Galaxy Tab", kind = Kind.TABLET, power = Power(Battery(85), listOf(Worn("Xtreme Pro 8"))))
        val l = s.links.first().copy(laptop = true, power = Power(Battery(75, true)))
        Hub.snap = s.copy(me = me, links = listOf(l), blue = Blue(Radio.ASK))
        page(Page.HOME, Level.POWER, "tablet-batteries") { copy(mood = Mood.DARK) }
        rule.onNodeWithText("Tap to show", substring = true).assertExists()
        rule.onNodeWithText("Charging").assertExists()
        noPhone()
        Hub.snap = Hub.snap.copy(blue = Blue(Radio.ON))
        rule.waitForIdle()
        rule.onNodeWithText("Tap to show", substring = true).assertDoesNotExist()
    }

    /** Which batteries, and what they look like. */
    @Test fun floatingBatteries() {
        look(Level.MORE) { copy(welcomed = true, motion = false, floating = Floating(on = true, parts = listOf(Part.BATTERY))) }
        Hub.mayFloat = true
        rule.setContent { App(Gate.Open, Page.SETTINGS) }
        rule.onNodeWithText("Quick presets").performScrollTo()
        shot("floating-battery")
        rule.onNodeWithText("Percent").performScrollTo().performClick()
        rule.onNodeWithText("Its earbuds").performScrollTo().performClick()
        assertEquals(Cells.PERCENT to listOf(Whose.THERE, Whose.MINE), Hub.look.floating.run { cells to whose })
    }

    /** A tap goes round the presets that were chosen for it. */
    @Test fun quickPresets() {
        look { copy(floating = Floating(quick = listOf("solid", "game", "gone"))) }
        Hub.edit { copy(music = "hifi") }
        val seen = (1..3).map { Hub.nextPreset().let { Hub.config.music } }
        assertEquals(listOf("game", "solid", "game"), seen)
        look { copy(floating = Floating(quick = emptyList())) }
        Hub.nextPreset()
    }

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

    /** Whatever Bluetooth is up to, there is a way on. */
    @Test fun overBluetooth() {
        val full = connected()
        Hub.snap = Snapshot(me = full.me, blue = full.blue)
        page(Page.HOME, Level.BASIC, "bluetooth-closed")
        rule.onNodeWithText("Travel laptop").assertDoesNotExist()
        rule.onNodeWithText("Bluetooth").performScrollTo().performClick()
        rule.onNodeWithText("Travel laptop").performScrollTo()
        shot("bluetooth")
        for ((radio, words) in listOf(Radio.ASK to "Allow", Radio.OFF to "Turn it on", Radio.ON to "Pair another one")) {
            Hub.snap = Hub.snap.copy(blue = Blue(radio))
            rule.waitForIdle()
            rule.onNodeWithText(words).assertExists()
        }
        // Connected like that, it says so.
        val l = full.links.single().copy(road = Road.BLUETOOTH, addr = full.blue.paired[1].addr, inline = true)
        Hub.snap = full.copy(links = listOf(l))
        shot("bluetooth-connected")
        rule.onNodeWithText("Bluetooth, TCP").assertDoesNotExist()
        rule.onNodeWithContentDescription("Connected").assertExists()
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
        rule.onNodeWithText("Plays the tablet's sound").assertExists()
        // The tablet hears this phone and speaks to it, which this phone would not pick by itself.
        Hub.snap = Hub.snap.copy(links = listOf(l.copy(give = l.give?.copy(lane = Lane(Source.SYSTEM)), take = l.take?.copy(lane = Lane(Source.MIC)))))
        shot("with-tablet-back")
        rule.onNodeWithText("Headset there").assertExists()
        noPc()
        Hub.snap = Hub.snap.copy(links = listOf(l.copy(name = "Pixel 8", kind = Kind.PHONE)))
        shot("with-phone")
        rule.onNodeWithText("Plays the other phone's sound").assertExists()
        noPc()
    }

    @Test fun aLaptopLooksLikeOne() {
        val s = connected()
        Hub.snap = s.copy(links = s.links.map { it.copy(laptop = true) })
        page(Page.HOME, Level.BASIC, "laptop")
    }

    @Test fun nobodyKnowsYetWhichOne() {
        val some = connected().devices.first().copy(linked = false, online = true)
        Hub.snap = Snapshot(me = Hub.snap.me, devices = listOf(some.copy(id = "a", kind = Kind.PC), some.copy(id = "b", kind = Kind.TABLET)))
        page(Page.HOME, Level.BASIC, "several")
        rule.onNodeWithText("Plays the other device's sound").assertExists()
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

    /** Pages are beside each other: back leaves the app from any of them, which Android does and shows by itself. */
    @Test fun backLeavesFromEveryPage() {
        val back = gestures(Page.SOUND)
        for (p in listOf("Sound", "Quality", "Test", "Settings", "Home")) {
            rule.onAllNodesWithText(p).onLast().performClick()
            rule.mainClock.advanceTimeBy(1000)
            assertFalse(p, back().hasEnabledCallbacks())
        }
    }

    /** In the welcome, back slides to the step before, under the finger or by itself. */
    @Test fun backInTheWelcome() {
        Hub.snap = Snapshot(me = Hub.snap.me)
        look { copy(welcomed = false, motion = true) }
        val back = gestures(Page.HOME)
        assertFalse(back().hasEnabledCallbacks())
        for (t in listOf("Let's go", "Next")) {
            rule.onNodeWithText(t).performClick()
            rule.mainClock.advanceTimeBy(1000)
        }
        val third = "Not on it yet?"
        fun left(t: String) = rule.onNodeWithText(t).fetchSemanticsNode().positionInRoot.x
        val home = left(third)
        fun pull() = (1..10).forEach { i ->
            rule.runOnUiThread { if (i == 1) back().dispatchOnBackStarted(finger(0f)) else back().dispatchOnBackProgressed(finger(i / 10f)) }
            rule.mainClock.advanceTimeBy(16)
        }
        pull()
        assertTrue(left(third) > home + 100 && left("What first?") < home)
        film("back-welcome")
        rule.runOnUiThread { back().dispatchOnBackCancelled() }
        rule.mainClock.advanceTimeBy(300)
        assertEquals(home, left(third), 1f)
        rule.onNodeWithText("What first?").assertDoesNotExist()
        pull()
        rule.runOnUiThread { back().onBackPressed() }
        // Quick once the finger lets go.
        var took = 0
        while (rule.onAllNodesWithText(third).fetchSemanticsNodes().isNotEmpty()) {
            rule.mainClock.advanceTimeBy(16)
            took += 16
            assertTrue("still there after $took ms", took < 300)
        }
        rule.onNodeWithText("What first?").assertExists()
        // A tap on back, without a gesture.
        rule.runOnUiThread { back().onBackPressed() }
        rule.mainClock.advanceTimeBy(100)
        film("back-tapped")
        rule.mainClock.advanceTimeBy(300)
        rule.onNodeWithText("Let's go").assertExists()
        rule.onNodeWithText("What first?").assertDoesNotExist()
        assertFalse(back().hasEnabledCallbacks())
    }

    /** The clock and battery at the top stay readable, and one look fades into the other. */
    @Test fun lightAndDark() {
        look { copy(welcomed = true, motion = true, mood = Mood.DARK) }
        var window: Window? = null
        rule.mainClock.autoAdvance = false
        rule.setContent {
            window = LocalActivity.current!!.window
            App(Gate.Open)
        }
        rule.mainClock.advanceTimeBy(1000)
        fun darkIcons() = WindowCompat.getInsetsController(window!!, window!!.decorView).run { isAppearanceLightStatusBars && isAppearanceLightNavigationBars }
        fun light() = rule.onRoot().captureToImage().asAndroidBitmap().getPixel(3, 3).let { android.graphics.Color.red(it) }
        assertFalse(darkIcons())
        val from = light()
        look { copy(welcomed = true, motion = true, mood = Mood.LIGHT) }
        val seen = (0 until 60).map {
            // The picture of the old look comes from another thread.
            Thread.sleep(5)
            rule.mainClock.advanceTimeBy(16)
            if (it % 6 == 0) film("fade-$it")
            light()
        }
        assertTrue(darkIcons())
        assertTrue("$from $seen", from < 40 && seen.last() > 230 && seen.count { it in 60..200 } > 3)
        assertTrue("never back: $seen", seen.zipWithNext().all { (a, b) -> b >= a })
    }

    /**
     * Without animations the screen is still for more than a second at a time, also while numbers
     * come in. Screen readers want that, and `uiautomator` on an emulator waits for it.
     */
    @Test fun restsBetweenNumbers() {
        val am = shadowOf(RuntimeEnvironment.getApplication().getSystemService(AccessibilityManager::class.java))
        am.setEnabledAccessibilityServiceList(listOf(AccessibilityServiceInfo()))
        am.setEnabled(true)
        val full = connected()
        val link = full.links.first()
        Hub.snap = Snapshot(me = full.me)
        look { copy(welcomed = false, motion = false) }
        rule.mainClock.autoAdvance = false
        rule.setContent { App(Gate.Open) }
        rule.mainClock.advanceTimeBy(500)
        val ask = Shapes.read<Snapshot>("asks").asks.first().copy(source = Source.MIC, code = null)
        fun run(asks: List<Ask>): List<Int> = (0 until 60).map { i ->
            fun moved(l: LaneView?) = l?.copy(kbps = 100f + i, report = l.report.copy(delayMs = 60f + i * 7 % 30, jitterMs = i / 3f))
            val now = full.copy(links = listOf(link.copy(seconds = link.seconds + i / 8, rttMs = 1f + i, give = moved(link.give), take = moved(link.take))), asks = asks)
            // All of it new, as it comes from the engine.
            Hub.snap = json.decodeFromString(json.encodeToString(Snapshot.serializer(), now))
            val before = am.sentAccessibilityEvents.size
            rule.mainClock.advanceTimeBy(120)
            shadowOf(Looper.getMainLooper()).idleFor(Duration.ofMillis(120))
            am.sentAccessibilityEvents.size - before
        }
        for (asks in listOf(emptyList(), listOf(ask), listOf(ask.copy(id = 99, source = Source.SYSTEM)))) {
            // The first second is for getting there.
            val said = run(asks).drop(10)
            assertTrue("never rests: $said", said.windowed(20).all { it.windowed(9).any { w -> w.sum() == 0 } })
        }
    }

    private fun finger(at: Float) = BackEventCompat(at * 300, 900f, at, BackEventCompat.EDGE_LEFT)

    private fun gestures(p: Page): () -> OnBackPressedDispatcher {
        rule.mainClock.autoAdvance = false
        if (p != Page.HOME) look(Level.POWER) { copy(welcomed = true, motion = true) }
        var d: OnBackPressedDispatcher? = null
        rule.setContent {
            d = LocalOnBackPressedDispatcherOwner.current!!.onBackPressedDispatcher
            App(Gate.Open, p)
        }
        rule.mainClock.advanceTimeBy(1000)
        return { d!! }
    }

    private fun film(name: String) {
        if (System.getenv("SHOTS") != null) shot(name)
    }
}
